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
assert.equal(drag.finish([6, 62]), true);
assert.equal(drag.finish([6, 62]), false);
assert.deepEqual(events, [[-50, 60], 'down', [-45, 61], 'up']);

for (const end of [null, [1, 1]]) {
    events.length = 0;
    const cancel = new Selection([0, 0], pointer, 5);
    cancel.ready = true;
    cancel.update([0, -5]);
    assert.equal(cancel.finish(end), false);
    assert.deepEqual(events, [[0, 0], 'down', [0, -5], 'up']);
}

const pending = new Selection([0, 0], pointer, 5);
events.length = 0;
pending.finish();
pending.ready = true;
pending.update([30, 50]);
assert.deepEqual(events, []);
console.log('Drag threshold, replay, cancellation, release and late result OK');
