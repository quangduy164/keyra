import Clutter from 'gi://Clutter';
import GLib from 'gi://GLib';
import St from 'gi://St';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';

import {scrollDelays, scrollWait} from './core.js';

export function scrollDelay(ms) {
    const index = Math.max(0, Math.round((ms - scrollWait) / 10));
    return scrollDelays[Math.min(index, scrollDelays.length - 1)];
}

export class Wheel {
    constructor(pointer) {
        this.pointer = pointer;
        this.pins = new WeakMap();
        this.defaults = new WeakMap();
    }

    pin(window, region) {
        if (this.isPinned(window, region))
            this.pins.delete(window);
        else
            this.pins.set(window, {...region, frame: window.get_frame_rect()});
    }

    isPinned(window, region) {
        const old = this.pins.get(window);
        return old && ['x', 'y', 'width', 'height'].every(k => Math.abs(region[k] - old[k]) <= 6);
    }

    remember(window, region) {
        this.defaults.set(window, {...region, frame: window.get_frame_rect(),
            until: GLib.get_monotonic_time() + 1500000});
    }

    region(window) {
        const frame = window.get_frame_rect();
        for (const map of [this.pins, this.defaults]) {
            const region = map.get(window);
            if (!region)
                continue;
            if (region.frame.width === frame.width && region.frame.height === frame.height &&
                (!region.until || GLib.get_monotonic_time() < region.until))
                return region;
            map.delete(window);
        }
        return null;
    }

    start(up, discover) {
        this.stop();
        const window = global.display.focus_window;
        if (!window)
            return;
        const r = window.get_frame_rect();
        let region = this.region(window);
        const [ox, oy] = global.get_pointer();
        const actor = window.get_compositor_private();
        const direction = up ? Clutter.ScrollDirection.UP : Clutter.ScrollDirection.DOWN;
        const step = () => {
            const [px, py] = global.get_pointer();
            const frame = window.get_frame_rect();
            if (Main.sessionMode.isLocked || Main.overview.visible ||
                window !== global.display.focus_window || Math.abs(px - ox) > 2 ||
                Math.abs(py - oy) > 2 || ['x', 'y', 'width', 'height'].some(k => frame[k] !== r[k]))
                return false;
            const x = r.x + Math.floor(region ? region.x + region.width / 2 : r.width / 2);
            const y = r.y + Math.floor(region ? region.y + region.height / 2 : r.height / 2);
            if (x < r.x || x >= r.x + r.width || y < r.y || y >= r.y + r.height)
                return false;
            let current = global.stage.get_actor_at_pos(Clutter.PickMode.REACTIVE, x, y);
            while (current && current !== actor)
                current = current.get_parent();
            if (!current)
                return false;
            const time = GLib.get_monotonic_time();
            this.pointer.notify_absolute_motion(time, x, y);
            this.pointer.notify_discrete_scroll(time, direction, Clutter.ScrollSource.WHEEL);
            this.pointer.notify_absolute_motion(time, ox, oy);
            return true;
        };
        const start = GLib.get_monotonic_time();
        const held = new St.Widget({can_focus: true});
        this.held = held;
        Main.uiGroup.add_child(held);
        let started = false;
        held.connect('key-release-event', (_widget, e) => {
            const k = e.get_key_symbol();
            if (k === Clutter.KEY_Up || k === Clutter.KEY_Down ||
                k === Clutter.KEY_ISO_Level5_Shift) {
                if (!started)
                    step();
                this.stop();
            }
            return Clutter.EVENT_STOP;
        });
        held.connect('key-press-event', () => {
            this.stop();
            return Clutter.EVENT_STOP;
        });
        held.connect('key-focus-out', () => this.stop());
        global.stage.set_key_focus(held);
        const repeat = () => {
            this.timer = 0;
            const [px, py, mods] = global.get_pointer();
            const elapsed = (GLib.get_monotonic_time() - start) / 1000;
            if (window !== global.display.focus_window || Main.sessionMode.isLocked || !this.held) {
                this.stop();
                return GLib.SOURCE_REMOVE;
            }
            const frame = window.get_frame_rect();
            if (!(mods & Clutter.ModifierType.MOD3_MASK) ||
                Math.abs(px - ox) > 2 || Math.abs(py - oy) > 2 ||
                ['x', 'y', 'width', 'height'].some(k => frame[k] !== r[k]) || !step()) {
                this.stop();
            } else {
                this.timer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, scrollDelay(elapsed), repeat);
            }
            return GLib.SOURCE_REMOVE;
        };
        const begin = () => {
            if (this.held !== held || started)
                return;
            started = true;
            if (this.timer)
                GLib.Source.remove(this.timer);
            this.timer = 0;
            region ??= this.region(window);
            if (!step())
                return this.stop();
            this.timer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, scrollWait, repeat);
        };
        if (region) {
            begin();
        } else {
            this.timer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 100, () => {
                this.timer = 0;
                begin();
                return GLib.SOURCE_REMOVE;
            });
            discover(window).then(begin, begin);
        }
    }

    stop() {
        const held = this.held;
        this.held = null;
        if (this.timer)
            GLib.Source.remove(this.timer);
        this.timer = 0;
        if (held && global.stage.get_key_focus() === held)
            global.stage.set_key_focus(null);
        held?.destroy();
    }
}
