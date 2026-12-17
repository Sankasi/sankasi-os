#!/usr/bin/env python3
"""BL5321 (defect/44-snap-preview, P0): what the screen tour's snap-preview step reads from the compositor.

Loops #27 to #51 scored the same frame — a centred floating Files window, the pointer at the left edge, no
destination — because the tour pressed "the SSD title bar, 28 px above the window". Files draws its own title
row INSIDE its area (set_unified_titlebar), so that point was the wallpaper: no press reached a window, no drag
began, and a drag that never begins has no preview and nothing to settle.

The compositor's window registry ($XDG_RUNTIME_DIR/sankasi/windows.json, written by a11y_bridge) now names each
window's title bar. This helper turns that into what the step needs:

    tour-snap.py grab     [registry]   -> "x y"  the centre of the focused (else first) window's title bar
    tour-snap.py preview  [registry]   -> exit 0 and "app ZONE" when a window's snap preview is up
    tour-snap.py snapped  [registry] [x] -> exit 0 when a window sits at x <= the given px (default 2)

Exit 3: the registry cannot be read (no file, no window) — the caller keeps its previous behaviour.
Exit 1: read, but not yet (no preview, not snapped) — the caller waits and asks again.
"""
import json
import os
import sys


def registry_path():
    p = os.environ.get("SANKASI_WINDOW_REGISTRY")
    if p:
        return p
    base = os.environ.get("XDG_RUNTIME_DIR") or f"/run/user/{os.getuid()}"
    for name in ("sankasi", "sankasi"):
        cand = os.path.join(base, name, "windows.json")
        if os.path.exists(cand):
            return cand
    return os.path.join(base, "sankasi", "windows.json")


def load(path):
    try:
        with open(path) as f:
            return json.load(f).get("windows", [])
    except Exception:
        return None


def target(windows):
    """The window the step drags: the focused one, else the first."""
    focused = [w for w in windows if w.get("focused")]
    return (focused or windows or [None])[0]


def grab(windows):
    """The point to press: the centre of the window's registered title bar, else the old guess (14 px above
    the window's top, right for a decorated window and the wallpaper for one that draws its own row)."""
    w = target(windows)
    if w is None:
        return None
    tb = w.get("titlebar") or {}
    if tb.get("w") and tb.get("h"):
        return (tb["x"] + tb["w"] // 2, tb["y"] + tb["h"] // 2)
    return (w["x"] + w["w"] // 2, max(0, w["y"] - 14))


def main(argv):
    cmd = argv[1].lower() if len(argv) > 1 else "grab"
    args = [a for a in argv[2:] if not a.startswith("-")]
    path = args[0] if args else registry_path()
    windows = load(path)
    if windows is None:
        print(f"tour-snap: cannot read the window registry at {path}", file=sys.stderr)
        return 3
    w = target(windows)
    if w is None:
        print("tour-snap: the registry lists no window", file=sys.stderr)
        return 3

    if cmd == "grab":
        x, y = grab(windows)
        print(x, y)
        return 0

    if cmd == "preview":
        zone = w.get("snap_preview") or w.get("snapPreview")
        if zone:
            print(f"{w.get('app_id', '')} {zone}")
            return 0
        return 1

    if cmd == "snapped":
        limit = int(args[1]) if len(args) > 1 else 2
        if w["x"] <= limit:
            print(f"{w.get('app_id', '')} x={w['x']}")
            return 0
        return 1

    print(f"tour-snap: unknown command '{cmd}'", file=sys.stderr)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv))