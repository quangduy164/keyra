#!/usr/bin/python3
"""Keyra launcher. Window activation belongs to the GNOME compositor."""
import json
import os
from pathlib import Path
import sys
import subprocess

import gi

gi.require_version("Gtk", "3.0")
gi.require_version("Gdk", "3.0")
from gi.repository import Gdk, Gio, GLib, Gtk

ROOT = Path(os.environ.get("XDG_CONFIG_HOME", Path.home() / ".config")) / "keyra"
FILES = ROOT / "files.txt"
HISTORY = ROOT / "usage.tsv"
CORE = Path(os.environ.get("KEYRA_CORE", Path(__file__).with_name("keyra-linux")))


def lines(path):
    return path.read_text(encoding="utf-8-sig").splitlines() if path.is_file() else []


def save(path, data):
    ROOT.mkdir(mode=0o700, parents=True, exist_ok=True)
    GLib.file_set_contents(str(path), data.encode())


def history():
    if HISTORY.exists():
        return HISTORY.read_text(encoding="utf-8")
    # Import preview 3 on first use. Leave its JSON intact for rollback.
    try:
        old = json.loads((ROOT / "usage.json").read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return ""
    rows = []
    if isinstance(old, dict):
        for query, entries in old.items():
            if not isinstance(entries, dict):
                continue
            for key, pair in entries.items():
                if any(c in key + query for c in "\t\r\n"):
                    continue
                try:
                    score, at = pair
                    row = f"{int(at)}\t{float(score)}\t{key}"
                except (ValueError, TypeError, OverflowError):
                    continue
                rows.append(row + ("\t" + query if query else ""))
    return "\n".join(rows)


class Search:
    def __init__(self, apps):
        self.proc = subprocess.Popen([str(CORE)], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                     encoding="utf-8")
        self.request("init", apps=list(apps), aliases="\n".join(lines(ROOT / "aliases.txt")),
                     history=history())

    def request(self, op, **fields):
        message = json.dumps(dict(op=op, **fields), ensure_ascii=False)
        self.proc.stdin.write(message + "\n")
        self.proc.stdin.flush()
        reply = self.proc.stdout.readline()
        if not reply:
            raise OSError("Keyra search stopped")
        return json.loads(reply)

    def files(self, paths):
        self.request("files", files=[(key, Path(key).name) for key in paths])

    def close(self):
        self.proc.stdin.close()
        self.proc.stdout.close()
        self.proc.wait()


def running_window(key, windows, files):
    if key not in files:
        return next((ident for ident, app, _ in windows if app == key), None)
    # Require a title boundary: /tmp/report.txt.bak is not /tmp/report.txt.
    def matches(title, name):
        return title == name or title.startswith((name + " — ", name + " - ", name + " – "))
    for ident, _, title in windows:
        if matches(title, key):
            return ident
    name = Path(key).name
    hits = [ident for ident, _, title in windows if matches(title, name)]
    if len(hits) == 1 and sum(Path(f).name == name for f in files) == 1:
        return hits[0]
    return None


class Launcher(Gtk.Window):
    def __init__(self, shell):
        super().__init__(title="Keyra")
        self.shell = shell
        self.files = list(dict.fromkeys(lines(FILES)))
        self.apps = {a.get_id(): a for a in Gio.AppInfo.get_all() if a.should_show() and a.get_id()}
        self.core = Search((key, a.get_display_name()) for key, a in self.apps.items())
        self.core.files(self.files)
        self.connect("destroy", lambda *_: self.core.close())
        self.manage = False
        self.rows = []
        self.windows = []
        self.set_position(Gtk.WindowPosition.CENTER)
        self.set_default_size(620, 452)
        self.set_decorated(False)
        self.set_border_width(14)
        self.set_name("keyra")
        css = Gtk.CssProvider()
        css.load_from_data(b"""
            #keyra { background-color: #f5f6fa; border: 1px solid #c8cbd8; }
            #keyra entry { min-height: 38px; font-size: 16px; color: #161d30; background: white; }
            #keyra list { background: #f5f6fa; }
            #keyra row { color: #161d30; border-radius: 8px; padding: 1px 6px; }
            #keyra row:hover { background: #e8edf7; }
            #keyra row:selected { color: #1349a8; background: #dbe9ff; }
            #keyra #status { color: #515d75; font-size: 12px; }
            #keyra #logo { color: white; background: #2563eb; border-radius: 8px;
                           padding: 0 12px; font-weight: bold; font-size: 18px; }
        """)
        Gtk.StyleContext.add_provider_for_screen(self.get_screen(), css,
                                                 Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION)
        self.connect("destroy", lambda *_: Gtk.main_quit() if Gtk.main_level() else None)
        self.connect("key-press-event", self.on_key)
        box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=10)
        self.add(box)
        bar = Gtk.Box(spacing=8)
        box.pack_start(bar, False, False, 0)
        bar.add(Gtk.Label(label="K", name="logo"))
        self.search = Gtk.SearchEntry(placeholder_text="Tìm ứng dụng và tệp…")
        self.search.connect("changed", lambda *_: self.refresh())
        self.search.connect("key-press-event", self.on_key)
        bar.pack_start(self.search, True, True, 0)
        self.toggle = Gtk.Button(label="Quản lý tệp")
        self.toggle.connect("clicked", self.switch)
        bar.add(self.toggle)
        self.add_file = Gtk.Button(label="+ Thêm tệp")
        self.add_file.connect("clicked", self.choose)
        bar.add(self.add_file)
        self.list = Gtk.ListBox()
        self.list.set_activate_on_single_click(True)
        self.list.connect("row-activated", lambda _, row: self.activate_row(row, False))
        scroll = Gtk.ScrolledWindow()
        scroll.set_policy(Gtk.PolicyType.NEVER, Gtk.PolicyType.AUTOMATIC)
        scroll.add(self.list)
        self.scroll = scroll
        box.pack_start(scroll, True, True, 0)
        self.status = Gtk.Label(xalign=0, name="status")
        box.add(self.status)
        self.refresh()
        self.show_all()
        self.add_file.hide()
        self.search.grab_focus()
        if shell:
            GLib.io_add_watch(sys.stdin, GLib.PRIORITY_DEFAULT, GLib.IO_IN | GLib.IO_HUP, self.update)

    def update(self, *_):
        line = sys.stdin.readline()
        if not line:
            self.destroy()
            return False
        windows = json.loads(line)
        if self.windows != windows:
            self.windows = windows
            self.refresh(keep=True)
        return True

    def switch(self, *_):
        self.manage = not self.manage
        self.toggle.set_label("← Quay lại" if self.manage else "Quản lý tệp")
        self.add_file.set_visible(self.manage)
        self.search.set_text("")
        self.refresh()
        self.search.grab_focus()

    def choose(self, *_):
        dialog = Gtk.FileChooserDialog(title="Thêm tệp", transient_for=self,
                                       action=Gtk.FileChooserAction.OPEN)
        dialog.add_buttons("Hủy", Gtk.ResponseType.CANCEL, "Thêm", Gtk.ResponseType.OK)
        dialog.set_select_multiple(True)
        if dialog.run() == Gtk.ResponseType.OK:
            for path in dialog.get_filenames():
                if path not in self.files and "\n" not in path:
                    self.files.append(path)
            save(FILES, "\n".join(self.files))
            self.core.files(self.files)
        dialog.destroy()
        self.refresh()

    def remove(self, _, path):
        self.files.remove(path)
        save(FILES, "\n".join(self.files))
        self.core.files(self.files)
        save(HISTORY, self.core.request("forget", key=path))
        self.refresh()

    def running(self, key):
        return running_window(key, self.windows, self.files)

    def refresh(self, keep=False):
        row = self.list.get_selected_row()
        old = row.key if keep and row else None
        for child in self.list.get_children():
            child.destroy()
        self.rows = []
        for key in self.core.request("rank", query=self.search.get_text(), manage=self.manage):
            row = Gtk.ListBoxRow()
            row.key = key
            line = Gtk.Box(spacing=10, margin=7)
            row.add(line)
            app = self.apps.get(key)
            icon = app.get_icon() if app else Gio.content_type_get_icon(Gio.content_type_guess(key, None)[0])
            if icon:
                line.add(Gtk.Image.new_from_gicon(icon, Gtk.IconSize.LARGE_TOOLBAR))
            title = app.get_display_name() if app else (key if self.manage else Path(key).name)
            name = Gtk.Label(label=title, xalign=0, ellipsize=2)
            name.set_tooltip_text(key)
            line.pack_start(name, True, True, 0)
            if not app and not Path(key).is_file():
                line.add(Gtk.Label(label="Mất đường dẫn"))
            elif self.running(key) is not None:
                line.add(Gtk.Label(label="Đang mở"))
            if self.manage:
                remove = Gtk.Button(label="Gỡ")
                remove.connect("clicked", self.remove, key)
                line.add(remove)
            self.list.add(row)
            self.rows.append(row)
        self.list.show_all()
        if self.rows:
            self.list.select_row(next((r for r in self.rows if r.key == old), self.rows[0]))
        self.status.set_text("↑ ↓  Chọn     Enter  Mở     Ctrl + Enter  Mở mới     Esc  Đóng"
                             if self.rows else "Không có mục phù hợp")

    def on_key(self, widget, event):
        k = event.keyval
        if k == Gdk.KEY_Escape:
            self.switch() if self.manage else self.destroy()
            return True
        if widget != self.search:
            return False
        if not self.rows:
            return False
        row = self.list.get_selected_row() or self.rows[0]
        if k in (Gdk.KEY_Up, Gdk.KEY_Down):
            delta = 1 if k == Gdk.KEY_Down else -1
            row = self.rows[(row.get_index() + delta) % len(self.rows)]
            self.list.select_row(row)
            rect = row.get_allocation()
            self.scroll.get_vadjustment().clamp_page(rect.y, rect.y + rect.height)
            return True
        if k in (Gdk.KEY_Return, Gdk.KEY_KP_Enter):
            self.activate_row(row, bool(event.state & Gdk.ModifierType.CONTROL_MASK))
            return True
        return False

    def activate_row(self, row, fresh):
        key = row.key
        app = self.apps.get(key)
        ident = None if fresh else self.running(key)
        try:
            if ident is not None:
                print(json.dumps({"focus": ident}), flush=True)
            elif app:
                if fresh and hasattr(app, "list_actions") and "new-window" in app.list_actions():
                    app.launch_action("new-window", None)
                elif not app.launch([], None):
                    raise ValueError("Không mở được ứng dụng")
            else:
                if not Path(key).is_file():
                    raise ValueError("Mất đường dẫn")
                Gio.AppInfo.launch_default_for_uri(Path(key).as_uri(), None)
            save(HISTORY, self.core.request("record", query=self.search.get_text(), key=key))
            self.destroy()
        except (OSError, GLib.Error, ValueError) as exc:
            self.status.set_text(str(exc))


if __name__ == "__main__":
    Gtk.init([])
    launcher = Launcher("--shell" in sys.argv)
    Gtk.main()
