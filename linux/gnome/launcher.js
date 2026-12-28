import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import Meta from 'gi://Meta';
import Shell from 'gi://Shell';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';

export class Launcher {
    windows() {
        const tracker = Shell.WindowTracker.get_default();
        return global.display.get_tab_list(Meta.TabList.NORMAL_ALL, null)
            .filter(w => w.get_pid() !== this.pid)
            .map(w => [w.get_stable_sequence(), tracker.get_window_app(w)?.get_id(),
                w.get_title() ?? '', w.get_pid()]);
    }

    toggle() {
        if (this.proc && this.hidden) {
            GLib.Source.remove(this.idle);
            this.idle = 0;
            this.hidden = false;
            this.show = true;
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
        this.show = true;
        const update = this.update = () => {
            if (proc !== this.proc || this.hidden || this.writing)
                return GLib.SOURCE_CONTINUE;
            const data = JSON.stringify([this.show, this.windows()]) + '\n';
            this.show = false;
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
