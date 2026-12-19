#!/usr/bin/env python3
"""BL1818 follow-up: the tour's self-check reads the compositor's inspect report and prints one line:

    capture=<stage> tiles=<n> popups=<namespace,namespace | ->

`tiles` (BL1955) is the number of app tiles (list items) the launcher shows: 0 when it is not open. `stage` is the capture UI's stage (idle, toolbar, picking, countdown, ...). `popups` are the open bar popovers and the launcher
(every `sankasi-*` band except the top bar). Nothing is printed when the report cannot be read (a machine without the
socket): the tour then skips the check.
"""
import json
import os
import socket
import sys

# BL10035: TOUR_STATE_REPORT names a file to read as the inspect report: the screen tour's test runs the stand-in
# session's report through this shipped parser instead of a second, drifting copy of it. A live tour never sets it.
_REPORT_FILE = os.environ.get("TOUR_STATE_REPORT")

# BL4484: python3 -I excludes the script directory from sys.path, so runtime_dir
# must be found explicitly. Insert the script's own directory at the front.
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
# BL4627: a broken deployment (runtime_dir.py not deployed next to this script)
# must be loud: exit 2 with a stderr line, never a bare traceback that tstate()'s
# 2>/dev/null swallows — that silent skip is what left the test laptop loop 5b with 14
# closed-surface captures (every self-check looked like "no socket, skip").
try:
    from runtime_dir import compositor_sock
except ImportError as e:
    sys.stderr.write("tour-state: broken deployment: %s\n" % e)
    sys.exit(2)


def report(path):
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(5)
    s.connect(path)
    data = b""
    while True:
        chunk = s.recv(65536)
        if not chunk:
            break
        data += chunk
    return json.loads(data)


def count_items(node):
    """List items under a tree node (the launcher's app tiles)."""
    n = 0
    if isinstance(node, dict):
        role = "".join(c for c in str(node.get("role", "")).lower() if c.isalpha())
        n += 1 if role == "listitem" else 0
        n += sum(count_items(v) for v in node.values() if isinstance(v, (dict, list)))
    elif isinstance(node, list):
        n += sum(count_items(v) for v in node)
    return n


def popup_items(node):
    """Nodes the bar's tree gives to the open popover's entries: ids `popup-N` (a launcher tile or a search row)."""
    n = 0
    if isinstance(node, dict):
        key = str(node.get("id") or node.get("key") or "")
        n += 1 if key.startswith("popup-") else 0
        n += sum(popup_items(v) for v in node.values() if isinstance(v, (dict, list)))
    elif isinstance(node, list):
        n += sum(popup_items(v) for v in node)
    return n


def tiles(rep):
    """The app tiles the open launcher shows. The launcher is a popover of the top bar and its surface declares no tree of its own (the band
    says `undeclared`); its tiles are the `popup-N` entries of the bar's own tree (shell/top-bar-native/src/a11y.rs). A launcher band that
    does carry a tree of its own (a list item per tile) is counted too."""
    bands = rep.get("bands", [])
    if not any(b.get("namespace") == "sankasi-launcher" for b in bands):
        return 0
    own = sum(count_items((b.get("a11y") or {}).get("tree")) for b in bands if b.get("namespace") == "sankasi-launcher")
    bar = sum(popup_items((b.get("a11y") or {}).get("tree")) for b in bands if b.get("namespace") == "sankasi-top-bar")
    return own + bar




def overview_open(rep):
    """BL4723: whether the window overview is open — the inspect tree carries an
    `Overview` group (role group, name Overview, with a Windows list) only while
    it is up (compositor/src/shell/overview.rs a11y)."""
    # BL5589: the compositor now puts the Overview group under `window_management`; older reports carried it under `tree`
    tree = [rep.get("tree") or {}, rep.get("window_management") or {}]

    def find(node):
        if isinstance(node, dict):
            if str(node.get("role", "")).lower() == "group" and str(node.get("name", "")) == "Overview":
                return True
            return any(find(v) for v in node.values() if isinstance(v, (dict, list)))
        if isinstance(node, list):
            return any(find(v) for v in node)
        return False

    return find(tree)


def desk_state():
    """The compositor's desk-state.json (what the window manager did), asked for with a request file; {} when it does not answer."""
    import time
    d = os.path.join(os.environ.get("XDG_RUNTIME_DIR") or "/run/user/%d" % os.getuid(), "sankasi")
    req, res = os.path.join(d, "desk-state.request"), os.path.join(d, "desk-state.json")
    try:
        before = os.stat(res).st_mtime_ns if os.path.exists(res) else 0
        open(req, "w").close()
        for _ in range(20):
            time.sleep(0.1)
            if os.path.exists(res) and os.stat(res).st_mtime_ns != before:
                with open(res) as f:
                    return json.load(f)
    except (OSError, ValueError):
        pass
    return {}


def switcher_open(rep):
    """BL4798 (loop8/core-shell-switcher): whether the Alt+Tab window switcher is
    up — the inspect report carries a non-null `switcher` record (order + index)
    only while it is (compositor/src/desk_state.rs). The switcher is a
    compositor-drawn overlay, not a Wayland popup: waiting for a
    `sankasi-switcher` popup namespace never succeeds and the tour grabbed the
    bare desktop after releasing Alt."""
    sw = rep.get("switcher")
    if "switcher" not in rep:
        # BL5589: the inspect report no longer carries the switcher record; the compositor answers it in desk-state.json (a request file in
        # $XDG_RUNTIME_DIR/sankasi, honoured on a test machine: /etc/sankasi/test-input)
        sw = desk_state().get("switcher")
    return isinstance(sw, dict) and bool(sw.get("order"))


def soverlay_open(rep):
    """BL5048: whether the Super shortcut help overlay is up - the inspect report
    carries a non-null `shortcut_overlay` a11y tree only while it is
    (compositor/src/shortcut_overlay.rs). Like the switcher (BL4798) it is a
    compositor-drawn overlay, not a Wayland popup: waiting for a popup
    namespace never succeeds."""
    so = rep.get("shortcut_overlay")
    return isinstance(so, dict) and bool(so)


def picker_open(rep):
    """BL5430 fix: whether the lock screen user picker is open — the inspect
    report carries session_lock.picker_open=true only while the picker is
    visible (compositor/src/inspect.rs). The picker is a compositor-drawn
    overlay, not a Wayland popup: waiting for a popup namespace never
    succeeds and the tour captured the bare lock card instead."""
    sl = rep.get("session_lock")
    return isinstance(sl, dict) and bool(sl.get("picker_open"))


def visible_apps(rep):
    """BL9767: the application windows still on screen — the inspect report's
    `windows` entries that are neither popups (kind=popup, a transient surface)
    nor minimized. Show Desktop (Super+D) minimizes every one of them
    (compositor/src/windows/mod.rs show_desktop_toggle), so the desktop capture
    is bare only when this is 0. The pc5 audit's 00-desktop was almost entirely
    covered by an open Teams window because the tour grabbed the desktop without
    hiding the apps first."""
    n = 0
    for w in rep.get("windows", []):
        if not isinstance(w, dict):
            continue
        if w.get("kind") == "popup" or w.get("minimized"):
            continue
        n += 1
    return n


def line(rep):
    stage = (rep.get("capture") or {}).get("stage", "idle")
    popups = sorted({b.get("namespace", "") for b in rep.get("bands", []) if b.get("namespace", "").startswith("sankasi-") and b.get("namespace") != "sankasi-top-bar"})
    return "capture=%s tiles=%d overview=%d switcher=%d soverlay=%d picker=%d apps=%d popups=%s" % (stage, tiles(rep), 1 if overview_open(rep) else 0, 1 if switcher_open(rep) else 0, 1 if soverlay_open(rep) else 0, 1 if picker_open(rep) else 0, visible_apps(rep), ",".join(popups) if popups else "-")


if __name__ == "__main__":
    if _REPORT_FILE:
        try:
            with open(_REPORT_FILE) as f:
                print(line(json.load(f)))
        except (OSError, ValueError):
            # as on the socket path: nothing is printed when the report cannot be read, the checks skip
            pass
        sys.exit(0)
    sock = compositor_sock()
    try:
        print(line(report(sock)))
    except (OSError, ValueError):
        sys.exit(0)
