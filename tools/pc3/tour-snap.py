#!/usr/bin/env python3
"""BL5321 (defect/44-snap-preview, P0): what the screen tour's snap-preview step reads from the compositor.

Loops #27 to #51 scored the same frame — a centred floating Files window, the pointer at the left edge, no
destination — because the tour pressed "the SSD title bar, 28 px above the window". Files draws its own title
row INSIDE its area (set_unified_titlebar), so that point was the wallpaper: no press reached a window, no drag
began, and a drag that never begins has no preview and nothing to settle.

Loops #84 to #89 scored a BARE DESKTOP with the pointer at the left edge and a launcher in the settled frame:
the step pressed Super+Down before dragging, and Super+Down on a window that is not maximised MINIMISES it
(compositor/src/windows/mod.rs, RestoreAction::Minimise), so there was no window left to drag; the drag then
pressed the wallpaper and the chord that followed had no focused window, which opens the launcher. The step now
asks this helper whether there is a window at all, and whether it fills the work area (the only case where
Super+Down restores instead of minimising), before it spends a capture on it.

The compositor's window registry ($XDG_RUNTIME_DIR/sankasi/windows.json, written by a11y_bridge) names each
window's title bar and the snap zone a drag is lighting. This helper turns that into what the step needs:

    tour-snap.py grab     [registry]      -> "x y"  the centre of the focused (else first) window's title bar
    tour-snap.py present  [registry]      -> exit 0 when a window is listed (there is something to drag)
    tour-snap.py fills    [registry] [w]  -> exit 0 when that window is as wide as the output (maximised)
    tour-snap.py preview  [registry]      -> exit 0 and "app ZONE" when a window's snap preview is up
    tour-snap.py snapped  [registry] [x]  -> exit 0 when a window sits at x <= the given px (default 2)
    tour-snap.py state    [registry]      -> one line of evidence for the run log: app, geometry, bar, zone

Exit 3: the registry cannot be read (no file, no window) — there is no window to act on.
Exit 1: read, but not yet (no preview, not snapped, not maximised) — the caller waits and asks again.
"""
import json
import os
import sys

#: the strip inside a window's top edge that carries its title row, logical px (ssd::TITLEBAR_HEIGHT is 28)
TITLE_ROW = 28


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
    """The point to press: the centre of the window's registered title bar.

    A registry without one (written before BL5321) falls back to the centre of the window's OWN top strip,
    never to a point above it: for a window that draws its row inside its geometry the strip above is the
    wallpaper, which is the press every loop up to #51 spent its capture on."""
    w = target(windows)
    if w is None:
        return None
    tb = w.get("titlebar") or {}
    if tb.get("w") and tb.get("h"):
        return (tb["x"] + tb["w"] // 2, tb["y"] + tb["h"] // 2)
    row = min(TITLE_ROW, int(w.get("h") or 0)) or TITLE_ROW
    return (w["x"] + w["w"] // 2, w["y"] + row // 2)


def zone(w):
    return w.get("snap_preview") or w.get("snapPreview")


def fills(w, out_w):
    """Whether the window is as wide as the output (within 4 px): maximised, so Super+Down restores it."""
    return int(w.get("w") or 0) >= out_w - 4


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

    if cmd == "present":
        print(f"{w.get('app_id', '')} {w.get('title', '')} at {w['x']},{w['y']} {w['w']}x{w['h']}")
        return 0

    if cmd == "fills":
        out_w = int(args[1]) if len(args) > 1 else 1920
        if fills(w, out_w):
            print(f"{w.get('app_id', '')} fills the work area ({w['w']} of {out_w})")
            return 0
        return 1

    if cmd == "preview":
        z = zone(w)
        if z:
            print(f"{w.get('app_id', '')} {z}")
            return 0
        return 1

    if cmd == "snapped":
        limit = int(args[1]) if len(args) > 1 else 2
        if w["x"] <= limit:
            print(f"{w.get('app_id', '')} x={w['x']}")
            return 0
        return 1

    if cmd == "state":
        tb = w.get("titlebar") or {}
        bar = f"{tb['x']},{tb['y']} {tb['w']}x{tb['h']}" + (" unified" if tb.get("unified") else "") if tb else "unreported"
        print(
            f"app={w.get('app_id', '')} title={w.get('title', '')} geom={w['x']},{w['y']} {w['w']}x{w['h']} "
            f"bar={bar} zone={zone(w) or '-'}"
        )
        return 0

    print(f"tour-snap: unknown command '{cmd}'", file=sys.stderr)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv))