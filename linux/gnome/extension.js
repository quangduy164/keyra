import Clutter from 'gi://Clutter';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import Meta from 'gi://Meta';
import Shell from 'gi://Shell';
import St from 'gi://St';
import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as PanelMenu from 'resource:///org/gnome/shell/ui/panelMenu.js';
import * as PopupMenu from 'resource:///org/gnome/shell/ui/popupMenu.js';
import {place, reconcile} from './layout.js';
import {keyChar, keyLabel, keyName} from './keys.js';
import {Launcher} from './launcher.js';
import {dragPixels, helpMs} from './core.js';
import {Selection} from './drag.js';
import {Wheel} from './scroll.js';
import {labels, mapPoints} from './labels.js';

function readReply(input) {
    return new Promise((resolve, reject) => {
        input.read_line_async(GLib.PRIORITY_DEFAULT, null, (stream, result) => {
            try {
                const [line] = stream.read_line_finish_utf8(result);
                if (!line)
                    throw new Error('AT-SPI helper stopped');
                resolve(JSON.parse(line));
            } catch (error) {
                reject(error);
            }
        });
    });
}

function onWindow(s) {
    if (Main.sessionMode.isLocked || Main.overview.visible ||
        global.display.focus_window !== s.window)
        return false;
    const r = s.window.get_frame_rect();
    return ['x', 'y', 'width', 'height'].every(k => r[k] === s.frame[k]);
}

export default class Keyra extends Extension {
    enable() {
        const seat = Clutter.get_default_backend().get_default_seat();
        this._device = seat.create_virtual_device(Clutter.InputDeviceType.POINTER_DEVICE);
        this._kbd = seat.create_virtual_device(Clutter.InputDeviceType.KEYBOARD_DEVICE);
        this._wheel = new Wheel(this._device);
        this._launcher = new Launcher();
        this._settings = this.getSettings('org.gnome.shell.extensions.keyra');
        this._sources = new Gio.Settings({schema_id: 'org.gnome.desktop.input-sources'});
        this._bindings = [];
        this._panel = new PanelMenu.Button(0, 'Keyra');
        this._icon = new St.Label({text: 'K', y_align: Clutter.ActorAlign.CENTER});
        this._panel.add_child(this._icon);
        Main.panel.addToStatusArea(this.uuid, this._panel);
        const menu = this._panel.menu;
        this._hyperItem = new PopupMenu.PopupSwitchMenuItem('Hyper', false);
        menu.addMenuItem(this._hyperItem);
        this._hyperItem.connect('toggled', (_item, state) => this._toggle(state));
        menu.addAction('Tìm ứng dụng và tệp', () => this._launcher.toggle());
        menu.addAction('Ctrl + Alt + Esc   ·   Khôi phục Caps Lock', () => this._restoreCaps());
        this._hintItem = menu.addAction('Chọn theo nhãn', () => this._start());
        menu.addAction('Phím tắt', () => this._launcher.toggle(2));
        menu.addAction('Thoát Keyra', () => {
            this._toggle(false);
            Gio.Subprocess.new(['/usr/bin/keyra', 'disable'], Gio.SubprocessFlags.NONE);
        });
        menu.actor.connect('key-press-event', (_widget, e) => {
            const key = String.fromCharCode(e.get_key_symbol()).toLowerCase();
            if (key === keyChar(this._accel('toggle')))
                this._toggle(!this._hyper);
            else if (key === keyChar(this._accel('hints')) && this._hyper)
                this._start();
            else if (key === 'q')
                Gio.Subprocess.new(['/usr/bin/keyra', 'disable'], Gio.SubprocessFlags.NONE);
            else
                return Clutter.EVENT_PROPAGATE;
            menu.close();
            return Clutter.EVENT_STOP;
        });
        this._settingsId = this._settings.connect('changed', (_s, name) => {
            if (['ready', 'hyper'].includes(name))
                this._configure();
            else if (name.startsWith('keyra-'))
                this._rebind();
        });
        this._rebind();
    }

    _accel(name) {
        return this._settings.get_strv('keyra-' + name)[0] ?? '';
    }

    // Shortcuts can change while running. Drop every binding and add them
    // again so Mutter and the labels agree with GSettings.
    _rebind() {
        for (const binding of this._bindings)
            Main.wm.removeKeybinding(binding);
        this._bindings = [];
        this._bind('emergency', () => this._restoreCaps());
        this._bind('launcher', () => this._launcher.toggle());
        this._bind('toggle', () => this._toggle(!this._hyper));
        this._hyperItem.label.text = 'Hyper   ·   ' + keyLabel(this._accel('toggle'));
        this._hintItem.label.text = 'Chọn theo nhãn   ·   ' + keyLabel(this._accel('hints'));
        this._configure();
        this._help?.destroy();
        this._help = null;
    }

    _bind(name, handler) {
        const id = 'keyra-' + name;
        if (this._bindings.includes(id))
            return;
        const action = Main.wm.addKeybinding(id, this._settings,
            Meta.KeyBindingFlags.IGNORE_AUTOREPEAT, Shell.ActionMode.NORMAL, () => {
                if (name !== 'hints')
                    this._cancelPreview();
                this._endDrag();
                this._used = true;
                this._help?.hide();
                this._wheel.stop();
                if (this._hyper || ['launcher', 'toggle', 'emergency'].includes(name)) {
                    this._stop();
                    handler();
                }
            });
        if (action !== Meta.KeyBindingAction.NONE)
            this._bindings.push(id);
        else
            console.warn('Keyra: accelerator unavailable: ' + name);
    }

    _tapCapsLock() {
        const time = GLib.get_monotonic_time();
        this._kbd.notify_keyval(time, Clutter.KEY_Caps_Lock, Clutter.KeyState.PRESSED);
        this._kbd.notify_keyval(time, Clutter.KEY_Caps_Lock, Clutter.KeyState.RELEASED);
    }

    _restoreCaps() {
        this._settings.set_boolean('hyper', false);
        this._settings.set_boolean('ready', false);
    }

    _toggle(value) {
        if (value && !this._settings.get_boolean('ready')) {
            Main.notify('Keyra', 'Chạy keyra caps-on trong Terminal để chuẩn bị bàn phím.');
            this._hyperItem.setToggleState(false);
            return;
        }
        this._settings.set_boolean('hyper', value);
    }

    _mapping(enabled) {
        const opts = this._sources.get_strv('xkb-options');
        if (opts.includes('keyra:caps') === enabled)
            return true;
        if (enabled && opts.some(opt => opt.includes('caps') || opt.startsWith('lv5:')))
            return false;
        return this._sources.set_strv('xkb-options', enabled
            ? [...opts, 'keyra:caps'] : opts.filter(opt => opt !== 'keyra:caps'));
    }

    _pointInWindow(window, x, y) {
        if (!window || window !== global.display.focus_window || Main.sessionMode.isLocked ||
            Main.overview.visible || !window.get_compositor_private())
            return false;
        const target = window.get_compositor_private();
        let actor = global.stage.get_actor_at_pos(Clutter.PickMode.REACTIVE, x, y);
        while (actor && actor !== target)
            actor = actor.get_parent();
        return actor === target;
    }

    _arm(x, y) {
        const window = global.display.focus_window;
        if (!this._pointInWindow(window, x, y) || window.get_pid() <= 0)
            return;
        const pointer = this._device;
        const now = () => GLib.get_monotonic_time();
        const drag = new Selection([x, y], {
            move: (px, py) => pointer.notify_absolute_motion(now(), px, py),
            press: () => pointer.notify_button(now(), 1, Clutter.ButtonState.PRESSED),
            release: () => pointer.notify_button(now(), 1, Clutter.ButtonState.RELEASED),
        }, dragPixels);
        drag.window = window;
        drag.frame = window.get_frame_rect();
        this._drag = drag;
    }

    _clearWorker() {
        if (this._idleTimer)
            GLib.Source.remove(this._idleTimer);
        this._idleTimer = 0;
        this._idleWorker?.proc.force_exit();
        this._idleWorker = null;
    }

    _cancelPreview() {
        const preview = this._preview;
        this._preview = null;
        if (!preview)
            return;
        if (preview.complete)
            this._releaseWorker(preview.worker);
        else
            preview.worker.proc.force_exit();
    }

    _prepareHints(window) {
        const preview = {window, frame: window.get_frame_rect(), worker: this._acquire(),
            started: GLib.get_monotonic_time()};
        this._preview = preview;
        preview.result = this._request(preview.worker, {pid: window.get_pid()}).then(data => {
            preview.complete = true;
            return data;
        }).catch(() => null);
    }

    _acquire() {
        const cached = this._idleWorker;
        this._idleWorker = null;
        this._clearWorker();
        if (cached)
            return cached;
        const proc = Gio.Subprocess.new(['/usr/bin/keyra', '--scan'],
            Gio.SubprocessFlags.STDIN_PIPE | Gio.SubprocessFlags.STDOUT_PIPE);
        return {proc, input: new Gio.DataInputStream({base_stream: proc.get_stdout_pipe()})};
    }

    _releaseWorker(worker) {
        this._clearWorker();
        this._idleWorker = worker;
        this._idleTimer = GLib.timeout_add_seconds(GLib.PRIORITY_DEFAULT, 8, () => {
            this._idleTimer = 0;
            this._clearWorker();
            return GLib.SOURCE_REMOVE;
        });
    }

    _request(worker, request) {
        // One pipe, one outstanding read. A click may follow a refresh probe.
        if ((request.pid && !request.drag) || request.index !== undefined)
            worker.cache = null;
        worker.queue = (worker.queue ?? Promise.resolve()).then(async () => {
            const out = worker.proc.get_stdin_pipe();
            out.write_all(new TextEncoder().encode(JSON.stringify(request) + '\n'), null);
            return readReply(worker.input);
        });
        return worker.queue;
    }

    async _probe(drag) {
        const rect = r => [r.x, r.y, r.width, r.height];
        const args = [...drag.origin, ...rect(drag.window.get_buffer_rect()), ...rect(drag.frame)];
        try {
            drag.worker = this._acquire();
            drag.args = {pid: drag.window.get_pid(), drag: args};
            const valid = await this._request(drag.worker, drag.args);
            if (this._drag === drag) {
                drag.ready = valid === true;
                drag.link = valid === 'link';
                if (!drag.link)
                    this._releaseWorker(drag.worker);
            }
        } catch (error) {
            if (this._drag === drag) {
                drag.worker?.proc.force_exit();
                console.error(error);
            }
        } finally {
            drag.checked = true;
            if (!drag.link)
                drag.worker = null;
            if (this._drag === drag && drag.released)
                this._finishSwipe(drag);
        }
    }

    async _selectLink(drag, position) {
        drag.pending = position;
        if (drag.busy)
            return;
        drag.busy = true;
        try {
            while (this._drag === drag && drag.pending && onWindow(drag)) {
                const select = drag.pending;
                drag.pending = null;
                if (!this._pointInWindow(drag.window, ...select))
                    break;
                await this._request(drag.worker, {...drag.args, select});
                drag.last = select;
                if (drag.pending?.[0] === select[0] && drag.pending?.[1] === select[1])
                    drag.pending = null;
            }
        } catch {
            if (this._drag === drag)
                this._endDrag();
        } finally {
            drag.busy = false;
            if (this._drag === drag && drag.released)
                this._endDrag();
        }
    }

    _finishSwipe(drag) {
        const [x, y, mods] = global.get_pointer();
        const [px, py] = drag.released;
        const m = Clutter.ModifierType;
        if (mods & (m.MOD3_MASK | m.CONTROL_MASK | m.MOD1_MASK | m.SHIFT_MASK |
            m.MOD4_MASK | m.BUTTON1_MASK | m.BUTTON2_MASK | m.BUTTON3_MASK) ||
            Math.max(Math.abs(x - px), Math.abs(y - py)) > 2 || !onWindow(drag) ||
            !this._pointInWindow(drag.window, ...drag.origin) ||
            !this._pointInWindow(drag.window, px, py))
            return this._endDrag();
        if (drag.link)
            return this._selectLink(drag, drag.released);
        drag.update(drag.released);
        this._endDrag();
    }

    _endDrag() {
        const drag = this._drag;
        this._drag = null;
        if (!drag)
            return;
        if (drag.expiry)
            GLib.Source.remove(drag.expiry);
        drag.worker?.proc.force_exit();
        drag.finish();
        if (drag.focus && global.stage.get_key_focus() === drag.focus)
            global.stage.set_key_focus(null);
        drag.focus?.destroy();
    }

    _tick() {
        const [x, y, mods] = global.get_pointer();
        const m = Clutter.ModifierType;
        const down = Boolean(mods & m.MOD3_MASK);
        const now = GLib.get_monotonic_time();
        const conflict = mods & (m.CONTROL_MASK | m.SHIFT_MASK | m.MOD1_MASK |
            m.MOD4_MASK | m.BUTTON2_MASK | m.BUTTON3_MASK) ||
            (!this._drag?.held && (mods & m.BUTTON1_MASK));
        if (conflict || Main.sessionMode.isLocked || Main.overview.visible ||
            this._session || (this._drag && !onWindow(this._drag))) {
            this._cancelPreview();
            this._endDrag();
            this._used = true;
        }
        if (!down) {
            this._cancelPreview();
            if (this._held && !this._used && !this._hyper)
                this._tapCapsLock();
            const drag = this._drag;
            if (drag && !drag.released) {
                if (!drag.held && drag.moved([x, y]) && (drag.worker || drag.ready || !drag.checked)) {
                    drag.released = [x, y];
                    drag.expiry = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 150, () => {
                        drag.expiry = 0;
                        if (this._drag === drag)
                            this._endDrag();
                        return GLib.SOURCE_REMOVE;
                    });
                    if (drag.checked)
                        this._finishSwipe(drag);
                    else if (!drag.worker)
                        this._probe(drag);
                } else {
                    this._endDrag();
                }
            }
            this._held = 0;
            this._used = false;
            this._help?.hide();
            return;
        }
        if (!this._held) {
            this._endDrag();
            this._held = now;
            if (!this._used && this._hyper)
                this._arm(x, y);
        }
        if (!this._hyper || this._used)
            return;
        const drag = this._drag;
        if (drag) {
            if (!drag.checked && !drag.worker && (drag.moved([x, y]) || now - this._held >= 20000))
                this._probe(drag);
            // Prepare one scan per stationary hold.
            if (drag.checked && !drag.prepared && !drag.held && !drag.moved([x, y]) &&
                now - this._held >= 160000) {
                drag.prepared = true;
                this._prepareHints(drag.window);
            }
            if (drag.link && (drag.last || drag.busy || drag.moved([x, y]))) {
                this._cancelPreview();
                this._help?.hide();
                if (drag.last?.[0] !== x || drag.last?.[1] !== y || drag.busy)
                    this._selectLink(drag, [x, y]);
                return;
            }
            if (!drag.held && drag.ready && drag.moved([x, y])) {
                this._cancelPreview();
                if (!this._pointInWindow(drag.window, ...drag.origin) ||
                    !this._pointInWindow(drag.window, x, y)) {
                    this._endDrag();
                    return;
                }
                drag.update([x, y]);
            }
            // Mutter resets stage key focus when it processes a mouse press.
            // Wait for the press before watching for an interrupting key.
            if (drag.held && !drag.focus && (mods & m.BUTTON1_MASK)) {
                drag.focus = new St.Widget({can_focus: true});
                Main.uiGroup.add_child(drag.focus);
                drag.focus.connect('key-press-event', () => {
                    this._used = true;
                    this._endDrag();
                    return Clutter.EVENT_STOP;
                });
                drag.focus.connect('key-focus-out', () => {
                    if (this._drag === drag)
                        this._endDrag();
                });
                global.stage.set_key_focus(drag.focus);
            }
            if (drag.held) {
                this._help?.hide();
                return;
            }
        }
        if (now - this._held >= helpMs * 1000 && !this._help?.visible)
            this._showHelp();
    }

    _regions(s, data) {
        const window = s.window;
        const buffer = window.get_buffer_rect();
        const [w, h, , panes, focus] = data;
        const regions = [];
        for (const [l, t, r, b] of panes) {
            const [p] = mapPoints([w, h, [[l + 26, t + 15]]], s.frame, buffer);
            if (!p || !this._pointInWindow(window, p.x, p.y))
                continue;
            const area = {x: p.x - 26 - s.frame.x, y: p.y - 15 - s.frame.y,
                width: r - l, height: b - t};
            const active = focus && focus[0] >= l && focus[0] < r && focus[1] >= t && focus[1] < b;
            regions.push({...p, area, active, pinned: this._wheel.isPinned(window, area)});
        }
        const best = regions.findLast(p => p.active) ?? regions.slice().sort((a, b) =>
            b.area.width * b.area.height - a.area.width * a.area.height)[0];
        if (best)
            this._wheel.remember(window, best.area);
        else
            this._wheel.defaults.delete(window);
        return regions;
    }

    _scroll(up) {
        this._wheel.start(up, async window => {
            const worker = this._acquire();
            const state = {window, frame: window.get_frame_rect()};
            let timeout = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 300, () => {
                timeout = 0;
                worker.proc.force_exit();
                return GLib.SOURCE_REMOVE;
            });
            try {
                const data = await this._request(worker, {pid: window.get_pid(), scroll: true});
                if (this._wheel && data && onWindow(state))
                    this._regions(state, data);
                if (this._wheel)
                    this._releaseWorker(worker);
                else
                    worker.proc.force_exit();
            } catch {
                worker.proc.force_exit();
            } finally {
                if (timeout)
                    GLib.Source.remove(timeout);
            }
        });
    }

    _configure() {
        this._stop();
        this._wheel.stop();
        this._clearHelp();
        this._clearWorker();
        this._endDrag();
        const ready = this._settings.get_boolean('ready');
        const mapped = ready && this._mapping(true);
        this._hyper = mapped && this._settings.get_boolean('hyper');
        if (!mapped)
            this._mapping(false);
        if (ready && !mapped)
            Main.notify('Keyra', 'Caps Lock đang dùng tùy chọn bàn phím "' +
                (this._sources.get_strv('xkb-options').find(opt => opt !== 'keyra:caps' &&
                    (opt.includes('caps') || opt.startsWith('lv5:'))) ?? '?') +
                '". Chạy keyra caps-clear trong Terminal để gỡ và dùng Caps cho Keyra.');
        this._icon.style = 'font-weight:bold; padding:0 6px; color:' +
            (this._hyper ? '#72adff;' : '#a0a0a0;');
        this._hyperItem.setToggleState(this._hyper);
        this._hintItem.setSensitive(this._hyper);
        for (const name of ['hints', 'up', 'down', 'cancel']) {
            const id = 'keyra-' + name;
            if (!this._hyper && this._bindings.includes(id)) {
                Main.wm.removeKeybinding(id);
                this._bindings = this._bindings.filter(b => b !== id);
            }
        }
        if (this._hyper) {
            this._bind('hints', () => this._start());
            this._bind('up', () => this._scroll(true));
            this._bind('down', () => this._scroll(false));
            this._bind('cancel', () => this._stop());
        }
        if (!mapped)
            return;
        this._idle = global.backend?.get_core_idle_monitor?.();
        this._watchCaps(24);
    }

    _watchCaps(interval) {
        this._poll = GLib.timeout_add(GLib.PRIORITY_DEFAULT, interval, () => {
            try {
                this._tick();
            } catch (error) {
                this._used = true;
                this._endDrag();
                console.error(error);
            }
            if (!this._held && this._idle && this._idle.get_idletime() > 3000) {
                this._poll = 0;
                this._wake = this._idle.add_user_active_watch(() => {
                    this._wake = 0;
                    this._watchCaps(1);
                });
                return GLib.SOURCE_REMOVE;
            }
            const next = this._held ? 12 : 24;
            if (interval === next)
                return GLib.SOURCE_CONTINUE;
            this._watchCaps(next);
            return GLib.SOURCE_REMOVE;
        });
    }

    _showHelp() {
        if (!this._help) {
            this._help = new St.Label({
                text: 'KEYRA     ' + keyLabel(this._accel('toggle')) + '   ·   Bật / tắt Hyper\n\n' +
                    keyName(this._accel('hints')) + '     Chọn nhãn       Vuốt     Bôi đen chữ       ' +
                    keyName(this._accel('up')) + ' ' + keyName(this._accel('down')) + '     Cuộn',
                style: 'background-color:#f5f6fa; color:#161d30; border-radius:15px;' +
                    'padding:20px 26px; font-size:15px; font-weight:bold;',
            });
            Main.uiGroup.add_child(this._help);
        }
        const area = Main.layoutManager.getWorkAreaForMonitor(global.display.get_current_monitor());
        this._help.show();
        this._help.set_position(Math.round(area.x + (area.width - this._help.width) / 2),
            area.y + area.height - this._help.height - 48);
    }

    _clearHelp() {
        this._cancelPreview();
        if (this._wake)
            this._idle.remove_watch(this._wake);
        this._wake = 0;
        if (this._poll)
            GLib.Source.remove(this._poll);
        this._poll = 0;
        this._held = 0;
        this._help?.destroy();
        this._help = null;
    }

    disable() {
        this._endDrag();
        this._settings.disconnect(this._settingsId);
        for (const binding of this._bindings)
            Main.wm.removeKeybinding(binding);
        this._clearHelp();
        this._wheel.stop();
        this._launcher.destroy();
        this._stop();
        this._clearWorker();
        this._mapping(false);
        this._panel.destroy();
        this._device = this._kbd = this._panel = this._wheel = this._launcher = null;
        this._settings = this._sources = null;
    }

    _release(s) {
        if (s.grab)
            Main.popModal(s.grab);
        s.grab = null;
        s.layer?.destroy();
        s.layer = null;
    }

    _stop(message = null) {
        const s = this._session;
        if (!s)
            return;
        this._session = null;
        this._release(s);
        if (s.timeout)
            GLib.Source.remove(s.timeout);
        if (s.timer)
            GLib.Source.remove(s.timer);
        if (s.reusable)
            this._releaseWorker(s.worker);
        else
            s.worker?.proc.force_exit();
        if (message)
            Main.notify('Keyra', message);
    }

    _after(s, ms, callback) {
        s.timer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, ms, () => {
            s.timer = 0;
            if (this._session === s)
                callback();
            return GLib.SOURCE_REMOVE;
        });
    }

    async _start() {
        this._endDrag();
        this._stop();
        const window = global.display.focus_window;
        if (!window || window.get_pid() <= 0)
            return;
        const s = {window, frame: window.get_frame_rect(), prefix: '', cursor: 0,
            started: GLib.get_monotonic_time(), early: [], capacity: 0};
        this._session = s;
        try {
            if (!this._capture(s))
                return this._stop();
            const preview = this._preview;
            const reuse = preview && onWindow(preview) &&
                GLib.get_monotonic_time() - preview.started < 750000;
            if (reuse) {
                this._preview = null;
                s.worker = preview.worker;
            } else {
                this._cancelPreview();
                s.worker = this._acquire();
            }
            s.timeout = GLib.timeout_add_seconds(GLib.PRIORITY_DEFAULT, 5, () => {
                s.timeout = 0;
                this._stop('Quá thời gian tìm nút.');
                return GLib.SOURCE_REMOVE;
            });
            const cache = s.worker.cache;
            const cached = !reuse && cache && onWindow(cache) &&
                s.started - cache.started < 1200000 &&
                await this._request(s.worker, {check: 0}) === false;
            if (this._session !== s)
                return;
            const data = cached ? cache.data : reuse
                ? await preview.result
                : await this._request(s.worker, {pid: window.get_pid()});
            if (data && !cached)
                s.worker.cache = {data, window, frame: s.frame, started: s.started};
            s.reusable = data !== null;
            if (this._session !== s)
                return;
            if (!onWindow(s))
                return this._stop();
            const points = this._points(s, data);
            if (!points.length)
                return this._stop('Không tìm thấy nút phù hợp. Kiểm tra hỗ trợ tiếp cận của ứng dụng.');
            GLib.Source.remove(s.timeout);
            s.timeout = GLib.timeout_add_seconds(GLib.PRIORITY_DEFAULT, 20, () => {
                s.timeout = 0;
                this._stop();
                return GLib.SOURCE_REMOVE;
            });
            this._show(s, points);
        } catch (error) {
            if (this._session === s) {
                console.error(error);
                this._stop('Không thể quét cửa sổ.');
            }
        }
    }

    _points(s, data) {
        const window = s.window;
        // Leave the keyboard grab intact. Only exclude our layer from picking.
        s.layer.reactive = false;
        try {
            const buffer = window.get_buffer_rect();
            const points = data ? mapPoints(data, s.frame, buffer)
                .filter(p => this._pointInWindow(window, p.x, p.y)) : [];
            if (data) {
                const regions = this._regions(s, data);
                points.unshift(...regions);
                points.length = Math.min(points.length, 400);
            }
            return points;
        } finally {
            s.layer.reactive = true;
        }
    }

    _show(s, points, previous = []) {
        const used = [];
        s.capacity = Math.max(s.capacity, points.length);
        const {items, prefix, removed} = reconcile(s.items ?? [], points, previous,
            labels(s.capacity), s.prefix);
        s.items = items;
        s.prefix = prefix;
        for (const {badge} of removed)
            badge.destroy();
        for (const item of items) {
            item.suffix = item.area ? (item.pinned ? ' ✓' : ' ↕') : '';
            if (!item.badge) {
                item.badge = new St.Label({text: item.code + item.suffix,
                    style: 'background-color: #ffe686; color: #141824; font-weight: bold; ' +
                        'font-size: 14px; border: 1px solid #141824; border-radius: 5px; padding: 2px 5px;'});
                if (item.area)
                    item.badge.style += 'background-color:#6942ce; color:white;';
                s.layer.add_child(item.badge);
            }
            const badge = item.badge;
            const [, width] = badge.get_preferred_width(-1);
            const [, height] = badge.get_preferred_height(width);
            const [x, y] = place(used, item, s.frame, width + 2, height + 2);
            if (Math.abs(badge.x - x) > 2 || Math.abs(badge.y - y) > 2)
                badge.set_position(x, y);
        }
        if (!s.early) {
            s.refreshing = false;
            this._resolve(s);
            if (s.layer)
                this._monitor(s);
            return;
        }
        const early = s.early;
        s.early = null;
        if (GLib.get_monotonic_time() - s.started < 500000) {
            for (const key of early) {
                if (this._session !== s || !s.layer)
                    break;
                this._key(s, key);
            }
        }
        if (s.layer)
            this._monitor(s);
    }

    _monitor(s) {
        this._after(s, 350, async () => {
            if (!onWindow(s))
                return this._stop();
            try {
                s.reusable = false;
                const changed = await this._request(s.worker, {check: s.cursor});
                if (this._session !== s || !s.layer)
                    return;
                s.reusable = true;
                if (changed) {
                    s.refreshing = true;
                    s.reusable = false;
                    const data = await this._request(s.worker,
                        {pid: s.window.get_pid(), refresh: true});
                    if (this._session !== s)
                        return;
                    if (!onWindow(s) || !data)
                        return this._stop();
                    const points = this._points(s, data);
                    if (!points.length)
                        return this._stop();
                    s.reusable = true;
                    s.cursor = 0;
                    return this._show(s, points, data[5]);
                }
                s.cursor += 8;
                this._monitor(s);
            } catch {
                if (this._session === s)
                    this._stop();
            }
        });
    }

    _capture(s) {
        s.layer = new St.Widget({reactive: false, can_focus: true,
            width: global.stage.width, height: global.stage.height,
            layout_manager: new Clutter.FixedLayout()});
        Main.uiGroup.add_child(s.layer);
        s.layer.connect('button-press-event', () => {
            this._stop();
            return Clutter.EVENT_STOP;
        });
        s.layer.connect('key-press-event', (_actor, event) => {
            const key = event.get_key_symbol();
            this._key(s, key);
            return Clutter.EVENT_STOP;
        });
        s.grab = Main.pushModal(s.layer);
        if (s.grab.get_seat_state() !== Clutter.GrabState.ALL)
            return false;
        return true;
    }

    _key(s, key) {
        if (key === Clutter.KEY_Escape) {
            const m = Clutter.ModifierType;
            const both = m.CONTROL_MASK | m.MOD1_MASK;
            if ((global.get_pointer()[2] & both) === both)
                this._restoreCaps();
            return this._stop();
        }
        if (s.early) {
            if (key === Clutter.KEY_BackSpace)
                s.early.length = 0;
            else if (s.early.length < 3 &&
                (key >= 65 && key <= 90 || key >= 97 && key <= 122))
                s.early.push(key);
            return;
        }
        if (key === Clutter.KEY_BackSpace)
            s.prefix = '';
        else if (key >= 65 && key <= 90 || key >= 97 && key <= 122)
            s.prefix += String.fromCharCode(key).toUpperCase();
        else
            return;
        this._resolve(s);
    }

    _resolve(s) {
        const match = s.items.find(item => item.code === s.prefix);
        if (match) {
            if (s.refreshing)
                return;
            if (match.area) {
                this._wheel.pin(s.window, match.area);
                return this._stop();
            }
            if (s.timer)
                GLib.Source.remove(s.timer);
            this._release(s);
            this._after(s, 40, () => this._move(s, match, 0));
            return;
        }
        if (!s.items.some(item => item.code.startsWith(s.prefix)))
            s.prefix = '';
        for (const {code, badge, suffix} of s.items) {
            const visible = code.startsWith(s.prefix);
            if (badge.visible !== visible)
                badge.visible = visible;
            const text = code.slice(s.prefix.length) + suffix;
            if (visible && badge.text !== text)
                badge.text = text;
        }
    }

    _move(s, item, attempt) {
        if (!onWindow(s))
            return this._stop();
        const m = Clutter.ModifierType;
        s.blocked = m.MOD3_MASK | m.MOD4_MASK | m.SUPER_MASK | m.CONTROL_MASK | m.MOD1_MASK |
            m.SHIFT_MASK | m.BUTTON1_MASK | m.BUTTON2_MASK | m.BUTTON3_MASK;
        if (global.get_pointer()[2] & s.blocked) {
            if (attempt >= 30)
                return this._stop('Thả phím bổ trợ rồi thử lại.');
            return this._after(s, 40, () => this._move(s, item, attempt + 1));
        }
        this._device.notify_absolute_motion(GLib.get_monotonic_time(), item.x, item.y);
        this._after(s, 65, () => this._click(s, item));
    }

    async _click(s, item) {
        try {
            if (!onWindow(s))
                return this._stop();
            s.reusable = false;
            const valid = await this._request(s.worker, {index: item.index});
            s.reusable = true;
            if (this._session !== s)
                return;
            const [x, y, mods] = global.get_pointer();
            let actor = global.stage.get_actor_at_pos(Clutter.PickMode.REACTIVE, x, y);
            const target = s.window.get_compositor_private();
            while (actor && actor !== target)
                actor = actor.get_parent();
            if (!valid || !actor || !onWindow(s) || mods & s.blocked ||
                Math.abs(x - item.x) > 1 || Math.abs(y - item.y) > 1)
                return this._stop('Không xác nhận được nút. Hãy quét lại.');
            const time = GLib.get_monotonic_time();
            this._device.notify_button(time, 1, Clutter.ButtonState.PRESSED);
            this._device.notify_button(time, 1, Clutter.ButtonState.RELEASED);
            this._stop();
        } catch (error) {
            if (this._session === s) {
                console.error(error);
                this._stop('Không thể xác nhận nút.');
            }
        }
    }
}
