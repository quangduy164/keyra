import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import Meta from 'gi://Meta';
import Shell from 'gi://Shell';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';

export class Launcher {
    constructor() {
        // Wayland clients cannot place themselves. Centre and focus the
        // launcher window as soon as it has a size.
        this.created = global.display.connect('window-created', (_display, window) => {
            if (!this.pid || window.get_pid() !== this.pid ||
                window.get_window_type() !== Meta.WindowType.NORMAL)
                return;
            const place = () => {
                const area = Main.layoutManager.getWorkAreaForMonitor(
                    global.display.get_current_monitor());
                const r = window.get_frame_rect();
                if (r.width > 0 && r.height > 0) {
                    window.move_frame(true, area.x + Math.round((area.width - r.width) / 2),
                        area.y + Math.round((area.height - r.height) / 2));
                }
            };
            window.connect('size-changed', place);
            window.connect('shown', () => {
                place();
                window.make_above();
                if (!Main.sessionMode.isLocked)
                    Main.activateWindow(window);
            });
        });
    }

    destroy() {
        this.close();
        global.display.disconnect(this.created);
        this.created = 0;
    }

    windows() {
        const tracker = Shell.WindowTracker.get_default();
        return global.display.get_tab_list(Meta.TabList.NORMAL_ALL, null)
            .filter(w => w.get_pid() !== this.pid)
            .map(w => [w.get_stable_sequence(), tracker.get_window_app(w)?.get_id(),
                w.get_title() ?? '', w.get_pid()]);
    }

    // mode 1 shows the search, 2 the shortcut editor.
    toggle(mode = 1) {
        if (this.proc && (this.hidden || mode === 2)) {
            if (this.idle)
                GLib.Source.remove(this.idle);
            this.idle = 0;
            this.hidden = false;
            this.show = mode;
            this.last = null;
            this.update();
            return;
        }
        if (this.proc) {
            this.close();
            return;
        }
        const flags = Gio.SubprocessFlags.STDIN_PIPE | Gio.SubprocessFlags.STDOUT_PIPE;
        const proc = Gio.Subprocess.new(['/usr/bin/keyra', 'launcher', '--shell'], flags);
        this.proc = proc;
        this.pid = Number(proc.get_identifier());
        const output = proc.get_stdin_pipe();
        this.show = mode;
        const update = this.update = () => {
            if (proc !== this.proc || this.hidden || this.writing)
                return GLib.SOURCE_CONTINUE;
            const data = JSON.stringify([this.show, this.windows()]) + '\n';
            this.show = 0;
            if (this.last !== data) {
                this.last = data;
                this.writing = true;
                output.write_all_async(new TextEncoder().encode(data), GLib.PRIORITY_DEFAULT,
                    null, (stream, res) => {
                        if (proc === this.proc)
                            this.writing = false;
                        try {
                            stream.write_all_finish(res);
                        } catch (e) {
                            if (proc === this.proc)
                                this.close();
                        }
                    });
            }
            return GLib.SOURCE_CONTINUE;
        };
        this.timer = GLib.timeout_add_seconds(GLib.PRIORITY_DEFAULT, 2, update);
        update();
        const input = new Gio.DataInputStream({base_stream: proc.get_stdout_pipe()});
        const read = () => input.read_line_async(GLib.PRIORITY_DEFAULT, null, (stream, res) => {
            if (proc !== this.proc)
                return;
            try {
                const [line] = stream.read_line_finish_utf8(res);
                if (!line || Main.sessionMode.isLocked)
                    return this.close(Boolean(line));
                const {focus, hidden} = JSON.parse(line);
                if (hidden) {
                    this.hidden = true;
                    this.last = null;
                    this.idle = GLib.timeout_add_seconds(GLib.PRIORITY_DEFAULT, 15, () => {
                        this.idle = 0;
                        this.close();
                        return GLib.SOURCE_REMOVE;
                    });
                } else if (focus) {
                    const w = global.display.get_tab_list(Meta.TabList.NORMAL_ALL, null)
                        .find(win => win.get_stable_sequence() === focus);
                    if (w)
                        Main.activateWindow(w);
                }
                read();
            } catch {
                this.close();
            }
        });
        read();
    }

    close(kill = true) {
        if (this.idle)
            GLib.Source.remove(this.idle);
        this.idle = 0;
        this.hidden = false;
        this.update = null;
        if (this.timer)
            GLib.Source.remove(this.timer);
        this.timer = 0;
        if (kill)
            this.proc?.force_exit();
        this.proc = null;
        this.last = null;
        this.writing = false;
    }
}
