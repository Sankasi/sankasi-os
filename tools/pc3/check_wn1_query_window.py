"""BL194: Query focused window from PC3 inspect socket.

Called by check-wn1-titlebar.sh with one argument: the inspect socket path.

Prints JSON to stdout describing the focused window (or a candidate to
activate if none is focused).  On any error prints {"found": false}.
"""
import socket
import json
import sys

sock_path = sys.argv[1]

try:
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(10)
    s.connect(sock_path)
    d = b""
    while True:
        c = s.recv(65536)
        if not c:
            break
        d += c
    state = json.loads(d)
    # First try focused window; if none, pick first toplevel.
    for w in state.get("windows", []):
        if w.get("focused", False):
            geo = w.get("geometry", {})
            bands = w.get("bands", [])
            deco = w.get("decoration", {})
            print(json.dumps({
                "found": True,
                "app_id": (w.get("app_id") or ""),
                "title": (w.get("title") or ""),
                "x": geo.get("x", 0),
                "y": geo.get("y", 0),
                "w": geo.get("width", 0),
                "h": geo.get("height", 0),
                "band_count": len(bands),
                "has_deco": bool(deco),
                "titlebar_h": deco.get("titlebar_height", 0) if isinstance(deco, dict) else 0,
            }))
            sys.exit(0)
    # No focused window — return first toplevel so we can activate it.
    for w in state.get("windows", []):
        if w.get("kind", "") != "popup":
            print(json.dumps({"found": False, "activate_app_id": (w.get("app_id") or "")}))
            sys.exit(0)
    print(json.dumps({"found": False}))
except Exception as e:
    print(json.dumps({"found": False, "error": str(e)}))