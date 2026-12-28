"""Exercise the real libxkbcommon keymap without changing desktop settings."""
import ctypes as c
import os
from pathlib import Path

os.environ.setdefault("XDG_CONFIG_HOME", str(Path(__file__).resolve().parent))
lib = c.CDLL("libxkbcommon.so.0")
ptr, num, string = c.c_void_p, c.c_uint, c.c_char_p


def api(name, result, *args):
    f = getattr(lib, "xkb_" + name)
    f.restype, f.argtypes = result, args
    return f


context = api("context_new", ptr, num)(0)
names = (string * 5)(b"evdev", b"pc105", b"us", None, b"keyra:caps")
mapping = api("keymap_new_from_names", ptr, ptr, ptr, num)(context, names, 0)
assert mapping
state = api("state_new", ptr, ptr)(mapping)
sym = api("state_key_get_one_sym", num, ptr, num)
update = api("state_update_key", num, ptr, num, num)
mods = api("state_serialize_mods", num, ptr, num)
keys = [25, 38, 39, 40, 41, 55, 43, 111, 116]
normal = list(b"wasdfvh") + [0xff52, 0xff54]
assert [sym(state, k) for k in keys] == normal
update(state, 66, 1)
assert mods(state, 8) == 32, mods(state, 8)
assert [sym(state, k) for k in keys] == normal
update(state, 66, 0)
assert mods(state, 8) == 0
for expected in (b"WASDFVH", b"wasdfvh"):
    update(state, 248, 1)
    update(state, 248, 0)
    assert [sym(state, k) for k in keys[:7]] == list(expected)
print("Caps modifier, ordinary WASD/V, virtual Caps Lock and release OK")
