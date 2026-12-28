import {labelGroups} from './core.js';

export function labels(count) {
    return labelGroups.find(group => group.length >= count).slice(0, count);
}

export function mapPoints([w, h, points], frame, buffer) {
    // GTK client decorations may include the shadow in AT-SPI coordinates.
    const rect = [buffer, frame].find(r =>
        Math.abs(w - r.width) <= 2 && Math.abs(h - r.height) <= 2);
    if (!rect)
        return [];
    return points.map(([x, y], index) => ({x: rect.x + x, y: rect.y + y, index}))
        .filter(({x, y}) => x >= frame.x && x < frame.x + frame.width &&
            y >= frame.y && y < frame.y + frame.height);
}
