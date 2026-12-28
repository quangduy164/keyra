"""Run in a graphical session; all changes go to a temporary directory."""
import tempfile
import json
import time
from pathlib import Path

import launcher as app

with tempfile.TemporaryDirectory() as tmp:
    app.ROOT = Path(tmp)
    app.FILES = app.ROOT / "files.txt"
    app.HISTORY = app.ROOT / "usage.tsv"
    (app.ROOT / "usage.json").write_text(json.dumps({"ch": {"chrome": [3, time.time()]}}))
    (app.ROOT / "aliases.txt").write_text("gc=Google Chrome")
    core = app.Search([("chrome", "Google Chrome"), ("chat", "ChatGPT"),
                       ("code", "Visual Studio Code"), ("vs", "Visual Studio")])
    try:
        for query, key in [("ch", "chrome"), ("vs", "code"), ("gc", "chrome"), ("chat", "chat")]:
            assert core.request("rank", query=query, manage=False)[0] == key
        app.save(app.HISTORY, core.request("forget", key="chrome"))
        assert core.request("rank", query="ch", manage=False)[0] == "chat"
    finally:
        core.close()
    target = app.ROOT / "Đề án.txt"
    target.write_text("original")
    app.FILES.write_text(str(target))
    app.Gtk.init([])
    window = app.Launcher(False)
    window.switch()
    window.search.set_text("de an")
    assert len(window.rows) == 1
    assert window.rows[0].key == str(target)
    app.save(app.HISTORY, window.core.request("record", query="de an", key=str(target)))
    assert str(target) + "\tde an" in app.history()
    window.windows = [(1, "editor", str(target) + ".bak - Editor")]
    assert window.running(str(target)) is None
    window.windows.append((2, "editor", str(target) + " — Editor"))
    assert window.running(str(target)) == 2
    window.remove(None, str(target))
    assert not window.rows and str(target) not in app.history()
    assert target.read_text() == "original"
    window.destroy()

print("Launcher: search, aliases, history, removal OK")
