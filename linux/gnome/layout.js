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
