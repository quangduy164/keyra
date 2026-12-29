// GNOME accelerators as shown to the user: '<Mod3>f' is Caps + F.
const NAMES = {Up: '↑', Down: '↓', Left: '←', Right: '→', space: 'Space'};
const MODS = {Mod3: 'Caps', Control: 'Ctrl', Primary: 'Ctrl', Alt: 'Alt', Shift: 'Shift',
    Super: 'Super'};

function split(accel) {
    const mods = [...accel.matchAll(/<([^>]+)>/g)].map(m => m[1]);
    return [mods, accel.replace(/<[^>]+>/g, '')];
}

export function keyName(accel = '') {
    const key = split(accel)[1];
    return NAMES[key] ?? (key.length === 1 ? key.toUpperCase() : key);
}

export function keyLabel(accel = '') {
    if (!accel)
        return '';
    return [...split(accel)[0].map(m => MODS[m] ?? m), keyName(accel)].join(' + ');
}

// Menu mnemonic: only a plain letter after Caps.
export function keyChar(accel = '') {
    const key = split(accel)[1];
    return /^[a-z]$/i.test(key) ? key.toLowerCase() : '';
}
