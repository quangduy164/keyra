import {place, reconcile} from './gnome/layout.js';
import assert from 'node:assert/strict';
import {Selection} from './gnome/drag.js';

const events = [];
const pointer = {
    move: (x, y) => events.push([x, y]),
    press: () => events.push('down'),
    release: () => events.push('up'),
};

const drag = new Selection([-50, 60], pointer, 5);
assert.equal(drag.update([-40, 60]), false);
drag.ready = true;
assert.equal(drag.update([-46, 64]), false);
assert.deepEqual(events, []);
assert.equal(drag.update([-45, 61]), true);
drag.update([5, 62]);
drag.finish();
drag.finish();
assert.deepEqual(events, [[-50, 60], 'down', [-45, 61], 'up']);

events.length = 0;
const still = new Selection([0, 0], pointer, 5);
still.ready = true;
still.update([0, -4]);
still.finish();
assert.deepEqual(events, []);

const pending = new Selection([0, 0], pointer, 5);
events.length = 0;
pending.finish();
pending.ready = true;
pending.update([30, 50]);
assert.deepEqual(events, []);
console.log('Drag threshold, replay, no movement, single release and late result OK');

const used = [];
const frame = {x: -600, y: 10, width: 600, height: 300};
const point = Object.freeze({x: -5, y: 10});
assert.deepEqual(place(used, point, frame, 40, 24), [-40, 10]);
assert.deepEqual(place(used, point, frame, 40, 24), [-80, 10]);

// Release can arrive before the AT-SPI probe returns.
events.length = 0;
const quick = new Selection([40, 50], pointer, 5);
quick.released = [12, 51];
quick.ready = true;
quick.update(quick.released);
quick.finish();
assert.deepEqual(events, [[40, 50], 'down', [12, 51], 'up']);
console.log('Reverse swipe and bounded badge placement OK');

const old = [{index: 0, code: 'AA', badge: {}}, {index: 1, code: 'AS', badge: {}}];
const points = [{index: 0}, {index: 1}];
const moved = reconcile(old, points, [1, 0], ['AA', 'AS'], 'A');
assert.equal(moved.prefix, 'A');
assert.equal(moved.items[0].badge, old[1].badge);
assert.deepEqual(moved.items.map(item => item.code), ['AS', 'AA']);
for (const prefix of ['A', 'AA']) {
    const replaced = reconcile(old, points, [1, null], ['AA', 'AS'], prefix);
    assert.equal(replaced.prefix, '');
    assert.deepEqual(replaced.removed, [old[0]]);
}
console.log('Badge identity, reorder and stale prefix cancellation OK');

import {keyChar, keyLabel, keyName} from './gnome/keys.js';
assert.equal(keyLabel('<Mod3>f'), 'Caps + F');
assert.equal(keyLabel('<Mod3>Up'), 'Caps + ↑');
assert.equal(keyLabel('<Super>space'), 'Super + Space');
assert.equal(keyLabel('<Control><Alt>k'), 'Ctrl + Alt + K');
assert.equal(keyLabel(''), '');
assert.equal(keyName('<Mod3>F5'), 'F5');
assert.equal(keyChar('<Mod3>g'), 'g');
assert.equal(keyChar('<Mod3>Up'), '');
console.log('Shortcut labels OK');
