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
                w.get_title() ?? '']);
    }

    toggle() {
        if (this.proc) {
            this.close();
            return;
        }
        const flags = Gio.SubprocessFlags.STDIN_PIPE | Gio.SubprocessFlags.STDOUT_PIPE;
        const proc = Gio.Subprocess.new(['/usr/bin/python3', '/usr/share/keyra/launcher.py',
            '--shell'], flags);
        this.proc = proc;
        this.pid = Number(proc.get_identifier());
        const output = proc.get_stdin_pipe();
        const update = () => {
            if (proc !== this.proc || this.writing)
                return GLib.SOURCE_CONTINUE;
            const data = JSON.stringify(this.windows()) + '\n';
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
        input.read_line_async(GLib.PRIORITY_DEFAULT, null, (stream, res) => {
            if (proc !== this.proc)
                return;
            try {
                const [line] = stream.read_line_finish_utf8(res);
                if (line && !Main.sessionMode.isLocked) {
                    const {focus} = JSON.parse(line);
                    const w = global.display.get_tab_list(Meta.TabList.NORMAL_ALL, null)
                        .find(win => win.get_stable_sequence() === focus);
                    if (w)
                        Main.activateWindow(w);
                }
            } finally {
                this.close(false);
            }
        });
    }

    close(kill = true) {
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
