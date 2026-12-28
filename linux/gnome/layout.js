// Place badges independently from their immutable hit-test coordinates.
export function place(used, point, frame, width, height) {
    const clamp = (v, min, max) => Math.max(min, Math.min(v, max));
    const right = frame.x + frame.width - width;
    const bottom = frame.y + frame.height - height;
    const left = clamp(Math.round(point.x - width / 2), frame.x, right);
    const top = clamp(Math.round(point.y - height / 2), frame.y, bottom);
    for (const [dx, dy] of [[0, 0], [1, 0], [-1, 0], [0, 1], [0, -1],
        [1, 1], [-1, 1], [1, -1], [-1, -1]]) {
        const x = clamp(left + dx * width, frame.x, right);
        const y = clamp(top + dy * height, frame.y, bottom);
        if (used.every(r => x + width <= r.x || x >= r.x + r.width ||
            y + height <= r.y || y >= r.y + r.height)) {
            used.push({x, y, width, height});
            return [x, y];
        }
    }
    return [left, top];
}

// Keep codes by accessibility identity, not by the current visual order.
// If a prefix would include a replacement target, require a new keystroke.
export function reconcile(old, points, previous, pool, prefix) {
    const byIndex = new Map(old.filter(item => !item.area).map(item => [item.index, item]));
    const free = new Set(pool);
    const kept = new Set();
    const items = points.map(point => {
        const prior = point.area
            ? old.find(item => item.area && ['x', 'y', 'width', 'height']
                .every(k => item.area[k] === point.area[k]))
            : byIndex.get(previous[point.index]);
        if (!prior || !free.delete(prior.code))
            return {...point};
        kept.add(prior.code);
        return {...point, code: prior.code, badge: prior.badge};
    });
    const codes = free.values();
    for (const item of items)
        item.code ??= codes.next().value;
    if (prefix && [old, items].some(list => list.some(item =>
        item.code.startsWith(prefix) && !kept.has(item.code))))
        prefix = '';
    return {items, prefix, removed: old.filter(item => !kept.has(item.code))};
}
