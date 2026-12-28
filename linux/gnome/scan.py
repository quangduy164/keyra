"""AT-SPI worker. Only the current scan retains accessible objects."""
import json
import sys
import time

import gi

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi as A, GLib

R, S = A.Role, A.StateType
ACTIONS = {R.PUSH_BUTTON, R.TOGGLE_BUTTON, R.CHECK_BOX, R.RADIO_BUTTON,
           R.LINK, R.ENTRY, R.COMBO_BOX, R.PAGE_TAB, R.MENU_ITEM,
           R.CHECK_MENU_ITEM, R.RADIO_MENU_ITEM, R.MENU, R.LIST_ITEM}
PANES = {R.SCROLL_PANE, R.DOCUMENT_WEB, R.TREE_TABLE, R.LIST_BOX, R.TREE}


def children(node):
    for i in range(min(node.get_child_count(), 3000)):
        try:
            child = node.get_child_at_index(i)
            if child:
                yield child
        except GLib.Error:
            continue


def find_window(pid):
    frames = []
    for app in children(A.get_desktop(0)):
        try:
            if app.get_process_id() != pid:
                continue
            for frame in children(app):
                states = frame.get_state_set()
                if states.contains(S.ACTIVE):
                    return frame
                if states.contains(S.SHOWING):
                    frames.append(frame)
        except GLib.Error:
            continue
    return frames[0] if len(frames) == 1 else None


def geometry(node):
    r = node.get_extents(A.CoordType.WINDOW)
    return r.x, r.y, r.width, r.height


def enabled(node):
    state = node.get_state_set().contains
    return (state(S.SHOWING) and state(S.VISIBLE) and
            (state(S.ENABLED) or state(S.SENSITIVE)) and not state(S.DEFUNCT))


def text_at(frame, x, y, *bounds):
    """Check roles at the press point, without reading the text or clipboard."""
    _, _, width, height = geometry(frame)
    for left, top, w, h in (bounds[:4], bounds[4:]):
        if abs(width - w) <= 2 and abs(height - h) <= 2:
            x, y = x - left, y - top
            break
    else:
        return False
    if not (0 <= x < width and 0 <= y < height):
        return False

    node = frame
    for _ in range(32):
        child = node.get_accessible_at_point(x, y, A.CoordType.WINDOW)
        if not child or child == node:
            break
        node = child
    else:
        return False

    candidate = False
    for _ in range(32):
        if node == frame:
            return candidate
        if not node:
            break
        role = node.get_role()
        if role in (R.PASSWORD_TEXT, R.TERMINAL) or role in ACTIONS - {R.ENTRY, R.LIST_ITEM}:
            return False
        state = node.get_state_set().contains
        if (not candidate and state(S.SHOWING) and state(S.VISIBLE) and
                (role in (R.TEXT, R.ENTRY, R.PARAGRAPH, R.STATIC, R.HEADING) or
                 state(S.SELECTABLE_TEXT)) and "Text" in node.get_interfaces()):
            # GTK entries sometimes return -1 even inside the first glyph.
            candidate = (node.get_character_count() > 0 and
                         (state(S.EDITABLE) or state(S.SELECTABLE_TEXT) or
                          node.get_offset_at_point(x, y, A.CoordType.WINDOW) >= 0))
        node = node.get_parent()
    return False


def scan(frame):
    _, _, width, height = geometry(frame)
    found = {}
    panes = {}
    focus = None
    stack = [frame]
    deadline = time.monotonic() + 3
    for _ in range(6000):
        if not stack or len(found) >= 400 or time.monotonic() > deadline:
            break
        node = stack.pop()
        try:
            role = node.get_role()
            if role in PANES and node.get_state_set().contains(S.SHOWING):
                x, y, w, h = geometry(node)
                l, t, r, b = max(0, x), max(0, y), min(x + w, width), min(y + h, height)
                if r - l >= 100 and b - t >= 100:
                    panes.setdefault(((l + r) // 16, (t + b) // 16), [l, t, r, b])
            if role in ACTIONS or (role == R.TEXT and node.get_state_set().contains(S.EDITABLE)):
                if enabled(node):
                    rect = geometry(node)
                    x, y, w, h = rect
                    center = (x + w // 2, y + h // 2)
                    if (w > 0 and h > 0 and 0 <= center[0] < width and 0 <= center[1] < height
                            and hit_matches(frame, node, center)):
                        found[center] = (node, rect)
                        if node.get_state_set().contains(S.FOCUSED):
                            focus = center
            stack.extend(reversed(list(children(node))))
        except GLib.Error:
            continue
    points = sorted(found, key=lambda p: (p[1], p[0]))
    return [width, height, points, list(panes.values())[:32], focus], [found[p] for p in points]


def verify(frame, entry, point):
    node, rect = entry
    node.clear_cache()
    if not enabled(node) or geometry(node) != rect:
        return False
    return hit_matches(frame, node, point)


def hit_matches(frame, node, point):
    hit = frame
    for _ in range(32):
        child = hit.get_accessible_at_point(*point, A.CoordType.WINDOW)
        if not child or child == hit:
            break
        hit = child
    # A provider may return a label or icon inside the selected button.
    for _ in range(16):
        if hit == node:
            return True
        if not hit or hit.get_role() in ACTIONS:
            return False
        hit = hit.get_parent()
    return False


def worker():
    # Drain AT-SPI events between commands. A new scan always replaces the
    # previous references. Never reuse a hit test when actually clicking.
    frame = data = entries = None
    for line in sys.stdin:
        ctx = GLib.MainContext.default()
        while ctx.pending():
            ctx.iteration(False)
        request = json.loads(line)
        result = None
        try:
            if "pid" in request:
                frame = data = entries = None
                frame = find_window(request["pid"])
                if frame and "drag" in request:
                    result = text_at(frame, *request["drag"])
                elif frame:
                    data, entries = scan(frame)
                    result = data
            elif "index" in request and entries:
                i = request["index"]
                result = 0 <= i < len(entries) and verify(frame, entries[i], data[2][i])
        except GLib.Error:
            result = None
        print(json.dumps(result), flush=True)


def main():
    A.init()
    A.set_timeout(400, 1000)
    worker()


if __name__ == "__main__":
    main()
