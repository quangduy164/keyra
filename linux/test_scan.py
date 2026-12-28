"""Run in a Linux GUI session with python3-gi and gir1.2-gtk-3.0."""
import json
import os
from pathlib import Path
import subprocess
import sys

import gi

gi.require_version("Gtk", "3.0")
from gi.repository import Gtk, GLib
from gnome import scan


def check_overlap():
    # Both controls report SHOWING; only the top one receives the pointer.
    class Button:
        def __init__(self, width):
            self.width = width

        def get_extents(self, _):
            return SimpleNamespace(x=0, y=0, width=self.width, height=40)

        def get_role(self):
            return scan.R.PUSH_BUTTON

        def get_state_set(self):
            return self

        def contains(self, state):
            return state in (scan.S.ENABLED, scan.S.SHOWING, scan.S.VISIBLE)

        def get_child_count(self):
            return 0

        def get_accessible_at_point(self, *_):
            return None

    from types import SimpleNamespace
    buttons = [Button(100), Button(180)]
    frame = SimpleNamespace(get_role=lambda: scan.R.FRAME,
                            get_extents=lambda _: SimpleNamespace(x=0, y=0, width=300, height=100),
                            get_child_count=lambda: 2,
                            get_child_at_index=buttons.__getitem__,
                            get_accessible_at_point=lambda *_: buttons[1])
    data, entries = scan.scan(frame)
    assert data[2] == [(90, 20)] and entries[0][0] is buttons[1]


check_overlap()

window = Gtk.Window(title="Keyra GTK test")
window.set_decorated(False)
box = Gtk.Fixed()
button = Gtk.Button(label="Button")
entry = Gtk.Entry()
entry.set_text("Keyra test")
password = Gtk.Entry(visibility=False)
password.set_text("placeholder")
box.put(button, 20, 20)
box.put(entry, 20, 100)
box.put(password, 20, 150)
window.add(box)
window.set_default_size(360, 200)
window.show_all()
passed = False


proc = subprocess.Popen([sys.executable, str(Path(__file__).parent / "gnome/scan.py")],
                        stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
stream = GLib.IOChannel.unix_new(proc.stdout.fileno())


def request(**fields):
    print(json.dumps(fields), file=proc.stdin, flush=True)


def test(moved=False):
    request(pid=os.getpid())

    def response(*_):
        global passed
        try:
            result = json.loads(proc.stdout.readline())
            assert result is not moved, result
            if moved:
                passed = True
                Gtk.main_quit()
            else:
                GLib.timeout_add(50, test, True)
        except Exception:
            Gtk.main_quit()
            raise
        return False

    def select():
        GLib.io_add_watch(stream, GLib.PRIORITY_DEFAULT, GLib.IO_IN, response)
        request(index=0)
        return False

    def ready(*_):
        try:
            result = json.loads(proc.stdout.readline())
            print(result)
            assert result and len(result[2]) == 2
            if moved:
                box.move(button, 70, 20)
            GLib.timeout_add(100, select)
        except Exception:
            Gtk.main_quit()
            raise
        return False

    GLib.io_add_watch(stream, GLib.PRIORITY_DEFAULT, GLib.IO_IN, ready)
    return False


def probe(index=0):
    cases = [(entry, True), (button, False), (password, False)]
    if index == len(cases):
        return test()
    widget, expected = cases[index]
    r = widget.get_allocation()
    w, h = window.get_size()
    bounds = [-400, 20, w, h]
    args = [-400 + r.x + 16, 20 + r.y + r.height // 2, *bounds, *bounds]
    request(pid=os.getpid(), drag=args)

    def done(*_):
        result = json.loads(proc.stdout.readline())
        print("drag", index, result)
        if result is not expected:
            Gtk.main_quit()
            raise AssertionError((index, result))
        GLib.idle_add(probe, index + 1)
        return False

    GLib.io_add_watch(stream, GLib.PRIORITY_DEFAULT, GLib.IO_IN, done)
    return False


GLib.timeout_add(600, probe)
GLib.timeout_add_seconds(12, Gtk.main_quit)
Gtk.main()
proc.stdin.close()
assert proc.wait(timeout=3) == 0
assert passed
