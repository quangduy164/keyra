"""Test the extracted package with memory-only GNOME settings."""
import os
from pathlib import Path
import runpy
import sys
import tempfile
from unittest.mock import patch


with tempfile.TemporaryDirectory() as tmp:
    os.environ.update(GSETTINGS_BACKEND="memory", XDG_CONFIG_HOME=tmp)
    cli = runpy.run_path(str(Path(sys.argv[1]) / "usr/bin/keyra"))
    wm = cli["Gio"].Settings.new("org.gnome.desktop.wm.keybindings")
    key = "switch-input-source"
    original = ["<Super>space", "<Alt>space"]
    wm.set_strv(key, original)
    sources = cli["sources"]
    sources.set_strv("xkb-options", ["caps:super", "compose:ralt"])
    cli["main"](["caps-off"])
    assert sources.get_strv("xkb-options") == ["caps:super", "compose:ralt"]
    with patch("subprocess.call", return_value=1):
        assert cli["main"](["enable"]) == 1
        assert wm.get_strv(key) == original
        assert not cli["settings"].get_boolean("restore-space")
    with patch("subprocess.call", return_value=0), patch.object(cli["Gio"], "bus_get_sync") as bus:
        bus.return_value.call_sync.return_value.unpack.return_value = ({"state": 3},)
        try:
            cli["main"](["enable"])
        except SystemExit:
            pass
        else:
            raise AssertionError("failed extension reported as active")
        assert wm.get_strv(key) == original
        bus.return_value.call_sync.return_value.unpack.return_value = ({"state": 1},)
        assert cli["main"](["enable"]) == 0
        assert wm.get_strv(key) == ["<Alt>space"]
        assert cli["main"](["disable"]) == 0
        assert wm.get_strv(key) == original
print("Shortcut rollback, extension state and custom Caps mapping OK")
