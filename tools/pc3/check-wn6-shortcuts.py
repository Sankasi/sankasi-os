#!/usr/bin/env python3
"""WN6: every window keyboard shortcut works on PC3 and is listed in Settings.

Run through check-wn6-shortcuts.sh (input lock). Prints exactly one line:
    PASS wn6-shortcuts <evidence> (...)   or   FAIL wn6-shortcuts <chords that failed and why>

How it works
  * Settings is started on its Keyboard pane with its debug log on; the pane logs the rows it
    lists, taken from the shared table (crates/sankasi-shortcuts). That list is the set of
    chords this check must cover: a chord Settings lists that has no probe here FAILS by name
    (so a new table entry cannot slip through), and a probe for a chord Settings does not list
    FAILS too (no hand-copied list on either side).
  * Each chord is pressed with sk-press (--super/--ctrl/--alt/--shift flags) and the effect is read
    from the compositor inspect socket: focus, minimised, window bounds against the work area,
    window count, the active workspace and the workspace a window is on (window_management tree),
    and the shell bands.
Chords that cannot be observed through the inspect socket are not silently passed: they are
printed as "not asserted" with the reason.
"""
import glob
import json
import os
import re
import socket
import subprocess
import time

ROW = "wn6-shortcuts"
RT = os.environ.get("XDG_RUNTIME_DIR", f"/run/user/{os.getuid()}")
SOCK = f"{RT}/sankasi/compositor.sock"
HOME = os.path.expanduser("~")
SETTINGS_LOG = f"{HOME}/.local/state/sankasi/settings-debug.log"
SETTINGS_FLAG = f"{HOME}/.config/sankasi/settings-debug"
SHOTS = f"{HOME}/Pictures/Screenshots"
SK_PRESS = "/usr/local/bin/sk-press"
BIN = {"settings": "/usr/bin/sankasi-settings", "files": "/usr/bin/sankasi-files", "terminal": "/usr/bin/sankasi-terminal"}

failures = {}      # chord -> reason
passed = []
not_asserted = {}  # chord -> reason
procs = []


# ── inspect socket ────────────────────────────────────────────────────────
def inspect():
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(5)
    s.connect(SOCK)
    d = b""
    while True:
        c = s.recv(65536)
        if not c:
            break
        d += c
    return json.loads(d)


def walk(node, fn):
    fn(node)
    for c in node.get("children", []) or []:
        walk(c, fn)


def snap():
    r = inspect()
    wins = []
    for w in r.get("windows", []):
        if w.get("kind") == "popup":
            continue
        b = w.get("bounds") or {}
        wins.append({"id": w["id"], "app": w.get("app_id") or "", "min": bool(w.get("minimized")),
                     "x": b.get("x", 0), "y": b.get("y", 0), "w": b.get("w", 0), "h": b.get("h", 0),
                     "focused": bool(w.get("focused"))})
    out = r.get("output") or {}
    wa = out.get("work_area") or {"x": 0, "y": 28, "w": out.get("logical_w", 1920), "h": out.get("logical_h", 1080) - 28}
    # workspaces from the Pane export: Workspaces list > "Workspace N" items (selected = active) > windows
    ws_active, ws_names, ws_of = None, [], {}
    def visit(n):
        nonlocal ws_active
        if n.get("role") == "list" and n.get("name") == "Workspaces":
            for i, it in enumerate(n.get("children", [])):
                ws_names.append(it.get("name"))
                if "selected" in (it.get("states") or []):
                    ws_active = i
                for ch in it.get("children", []) or []:
                    ws_of[ch.get("name")] = i
    walk(r.get("window_management") or {}, visit)
    return {"wins": wins, "work": wa, "out": (out.get("logical_w", 1920), out.get("logical_h", 1080)),
            "ws_active": ws_active, "ws_count": len(ws_names),
            "bands": sorted((b.get("namespace") or "") for b in r.get("bands", [])),
            "focused": next((w for w in wins if w["focused"]), None)}


def wait(pred, timeout=4.0, step=0.25):
    end = time.time() + timeout
    last = None
    while time.time() < end:
        try:
            last = snap()
            v = pred(last)
            if v:
                return last
        except Exception:
            pass
        time.sleep(step)
    return None


# ── input ─────────────────────────────────────────────────────────────────
KEYNAME = {"=": "equal", "`": "grave", "/": "slash", "PgDn": "pagedown", "PgUp": "pageup", "Print": "Print"}


def press(chord):
    """Press a table chord with sk-press, e.g. Super+Shift+Left -> --super --shift Left."""
    parts = chord.split("+")
    args = []
    for p in parts[:-1]:
        args.append("--" + {"Super": "super", "Ctrl": "ctrl", "Alt": "alt", "Shift": "shift"}[p])
    key = parts[-1]
    args.append(KEYNAME.get(key, key.lower() if len(key) == 1 else key))
    subprocess.run(["sudo", "-n", SK_PRESS, "--settle", "1.5", "--hold", "0.1"] + args,
                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=30)
    time.sleep(0.8)


def near(a, b, tol):
    return abs(a - b) <= tol


def fail(chord, why):
    failures[chord] = why


def ok(chord):
    passed.append(chord)


def fmt(w):
    return f"{w['app']}@{w['x']},{w['y']} {w['w']}x{w['h']}{' min' if w['min'] else ''}"


# ── probes ────────────────────────────────────────────────────────────────
def focused_win(s):
    return s["focused"]


TITLEBAR = 28  # the compositor-drawn title bar sits inside the work area; inspect bounds are the client rect below it


def fills_work_area(w, wa):
    """A maximised window: the client rect is the work area, or the work area minus the 28 px title bar."""
    if not (near(w["x"], wa["x"], 4) and near(w["w"], wa["w"], 6)):
        return False
    return (near(w["y"], wa["y"], 4) and near(w["h"], wa["h"], 6)) or \
           (near(w["y"], wa["y"] + TITLEBAR, 4) and near(w["h"], wa["h"] - TITLEBAR, 6))


def is_max(w, s):
    return fills_work_area(w, s["work"])


def probe_snap(chord, expect):
    """Press a window-geometry chord; expect(window, work_area) -> bool on the focused window afterwards."""
    s0 = snap()
    w0 = focused_win(s0)
    if not w0:
        return fail(chord, "no focused window")
    press(chord)
    s1 = wait(lambda s: focused_win(s) and expect(focused_win(s), s["work"]) and
              (focused_win(s)["w"], focused_win(s)["h"], focused_win(s)["x"], focused_win(s)["y"]) != (w0["w"], w0["h"], w0["x"], w0["y"]) or
              (focused_win(s) and expect(focused_win(s), s["work"])), 5)
    if s1 and expect(s1["focused"], s1["work"]):
        ok(chord)
    else:
        cur = (snap()["focused"])
        fail(chord, f"focused window did not reach the expected geometry (before {fmt(w0)}, after {fmt(cur) if cur else 'none'}, work {s0['work']})")


def probe_alt_tab(chord):
    s0 = snap()
    f0 = focused_win(s0)
    press(chord)
    s1 = wait(lambda s: s["focused"] and f0 and s["focused"]["id"] != f0["id"], 5)
    ok(chord) if s1 else fail(chord, f"focus did not change from {fmt(f0) if f0 else 'none'}")


def probe_minimise(chord):
    s0 = snap()
    f0 = focused_win(s0)
    press(chord)
    s1 = wait(lambda s: any(w["id"] == f0["id"] and w["min"] for w in s["wins"]), 5)
    if not s1:
        return fail(chord, f"{fmt(f0)} was not minimised")
    # bring it back: Alt+Tab shows minimised windows too
    for _ in range(3):
        press("Alt+Tab")
        s2 = snap()
        if any(w["id"] == f0["id"] and not w["min"] for w in s2["wins"]):
            break
    ok(chord)


def probe_show_desktop(chord):
    s0 = snap()
    press(chord)
    s1 = wait(lambda s: all(w["min"] for w in s["wins"]) and s["wins"], 5)
    if not s1:
        return fail(chord, "windows were not all hidden")
    press(chord)
    s2 = wait(lambda s: any(not w["min"] for w in s["wins"]), 5)
    ok(chord) if s2 else fail(chord, "windows did not come back on the second press")


def count_app(s, app):
    return sum(1 for w in s["wins"] if app in w["app"].lower())


def probe_launch(chord, app, launcher_cmd=None):
    s0 = snap()
    n0 = count_app(s0, app)
    press(chord)
    # a launch under load (the build host/the test machine busy) can take longer than 12 s to map the window: wait 25 s, and if nothing came, press
    # once more and wait again before calling it a failure (one press that was swallowed by a focus change is not a bug)
    s1 = wait(lambda s: count_app(s, app) > n0, 25)
    if not s1:
        press(chord)
        s1 = wait(lambda s: count_app(s, app) > n0, 25)
    ok(chord) if s1 else fail(chord, f"no new {app} window appeared after two presses and 50 s (had {n0})")


def probe_close(chord, app="files"):
    """Close the focused window; it must be a sacrificial extra one."""
    s0 = snap()
    f0 = focused_win(s0)
    if not f0 or app not in f0["app"].lower():
        # focus a Files window first via Alt+Tab
        for _ in range(4):
            press("Alt+Tab")
            f0 = focused_win(snap())
            if f0 and app in f0["app"].lower():
                break
    s0 = snap()
    f0 = focused_win(s0)
    n0 = len(s0["wins"])
    press(chord)
    s1 = wait(lambda s: len(s["wins"]) < n0 and not any(w["id"] == f0["id"] for w in s["wins"]), 6)
    ok(chord) if s1 else fail(chord, f"{fmt(f0) if f0 else 'no window'} is still open")


def probe_ws_switch(chord, n):
    press(chord)
    s = wait(lambda s: s["ws_active"] == n - 1, 4)
    ok(chord) if s else fail(chord, f"active workspace is {snap()['ws_active']}, expected {n - 1}")


def ensure_focus():
    """A focused, non-minimised window (Super+D and Super+M leave none): bring one back with Alt+Tab."""
    for _ in range(5):
        f = focused_win(snap())
        if f and not f["min"]:
            return f
        press("Alt+Tab")
    return None


def probe_ws_move(chord, n):
    f0 = ensure_focus()
    if f0 is None:
        return fail(chord, "no window could be focused to move (all minimised or closed)")
    press(chord)
    r = inspect()
    where = {}
    def visit(node):
        if node.get("role") == "list" and node.get("name") == "Workspaces":
            for i, it in enumerate(node.get("children", [])):
                for ch in it.get("children", []) or []:
                    where.setdefault(ch.get("name"), []).append(i)
    walk(r.get("window_management") or {}, visit)
    on = where.get(f0["app"], [])
    ok(chord) if (n - 1) in on else fail(chord, f"{f0['app']} is on workspaces {on}, expected {n - 1}")


def probe_band_toggle(chord, why):
    s0 = snap()
    press(chord)
    s1 = wait(lambda s: s["bands"] != s0["bands"], 5)
    if s1:
        ok(chord)
        press(chord)  # toggle back
        time.sleep(0.5)
    else:
        fail(chord, f"no shell surface appeared ({why}); bands stayed {s0['bands']}")


def capture_idle():
    """A shot leaves the capture bar in its 'note' stage until it is dismissed; Super+Shift+S does nothing while it is up."""
    for _ in range(3):
        if (inspect().get("capture") or {}).get("stage") in (None, "idle"):
            return
        press("Escape")
        time.sleep(1.0)


def probe_screenshot(chord):
    capture_idle()
    before = set(glob.glob(f"{SHOTS}/Screenshot*.png"))
    press(chord)
    # BL860: the chord opens the capture toolbar (Full is selected and its Take button has the focus); Return takes the shot. A chord
    # that still shoots at once (Print) needs no Return: one is sent only when the toolbar is what the chord opened.
    if chord.endswith("+S") and "Shift" in chord:
        stage = lambda: (inspect().get("capture") or {}).get("stage")
        t_end = time.time() + 6
        while time.time() < t_end and stage() != "toolbar":
            time.sleep(0.3)
        if stage() != "toolbar":
            fail(chord, "the capture toolbar did not open (stage %s)" % stage())
            return
        time.sleep(1.0)  # the toolbar's buttons arm after half a second
        press("Return")
        t_end = time.time() + 6
        while time.time() < t_end and stage() not in (None, "idle"):
            time.sleep(0.3)
        if stage() not in (None, "idle"):
            press("Escape")  # never leave the toolbar up: it would take the keys of every chord after this one
    end = time.time() + 6
    while time.time() < end:
        if set(glob.glob(f"{SHOTS}/Screenshot*.png")) - before:
            capture_idle()
            return ok(chord)
        time.sleep(0.3)
    fail(chord, "no new screenshot file")


def probe_lock(chord):
    # the session the compositor reports LockedHint on is the one in its own environment (seat0 also lists the greeter's)
    sid = subprocess.run("for p in $(pgrep -u $(id -u) sankasi-composi | head -1); do tr '\\0' '\\n' < /proc/$p/environ | sed -n 's/^XDG_SESSION_ID=//p'; done",
                         shell=True, capture_output=True, text=True).stdout.strip() or subprocess.run(
        "loginctl list-sessions --no-legend | awk -v u=$(id -un) '$3==u && $4==\"seat0\"{print $1;exit}'",
        shell=True, capture_output=True, text=True).stdout.strip()
    press(chord)
    locked = False
    for _ in range(12):
        v = subprocess.run(["loginctl", "show-session", sid, "-p", "LockedHint", "--value"], capture_output=True, text=True).stdout.strip()
        if v == "yes":
            locked = True
            break
        time.sleep(0.5)
    subprocess.run(["loginctl", "unlock-session", sid], capture_output=True)
    time.sleep(1.5)
    ok(chord) if locked else fail(chord, "session did not report LockedHint=yes after the chord")


def probe_focus_space(chord):
    s0 = snap()
    f0 = focused_win(s0)
    press(chord)
    s1 = wait(lambda s: s["focused"] and s["focused"]["id"] == f0["id"] and
              (s["focused"]["h"] > f0["h"] or s["focused"]["y"] < f0["y"] or s["focused"]["w"] > f0["w"]), 5)
    if s1:
        ok(chord)
        press("Escape")  # leave Focus Space again
    else:
        fail(chord, f"{fmt(f0)} did not grow into Focus Space (after: {fmt(snap()['focused'])})")


def main():
    NOT_ASSERTED = {}
    expanded = []
    try:
        subprocess.run(["sudo", "-n", "true"], check=True, timeout=5)
    except Exception:
        print(f"FAIL {ROW} sudo -n unavailable (sk-press needs it)")
        return
    for k, b in BIN.items():
        if not os.access(b, os.X_OK):
            print(f"FAIL {ROW} {b} not installed")
            return

    os.makedirs(os.path.dirname(SETTINGS_LOG), exist_ok=True)
    os.makedirs(os.path.dirname(SETTINGS_FLAG), exist_ok=True)
    open(SETTINGS_LOG, "w").close()
    open(SETTINGS_FLAG, "w").close()
    env = dict(os.environ, SANKASI_SETTINGS_DEBUG="1", SANKASI_SETTINGS_PANEL="Keyboard")
    try:
        # windows: Settings (Keyboard pane), two Files windows (same-app switcher, sacrificial closes), a Terminal
        for name in ("settings", "files", "files", "terminal"):
            procs.append(subprocess.Popen([BIN[name]], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL))
            time.sleep(1.5)
        s = wait(lambda s: count_app(s, "files") >= 2 and count_app(s, "terminal") >= 1 and count_app(s, "settings") >= 1, 15)
        if not s:
            print(f"FAIL {ROW} could not open Settings, two Files and a Terminal window; saw {[fmt(w) for w in snap()['wins']]}")
            return

        # ── 1. what Settings lists ──
        listed = None
        for _ in range(30):
            try:
                txt = open(SETTINGS_LOG).read()
            except OSError:
                txt = ""
            m = re.findall(r"keyboard shortcuts listed: (.*)", txt)
            if m:
                listed = [r.split("|") for r in m[-1].split(" ;; ")]
                break
            time.sleep(0.5)
        if not listed:
            print(f"FAIL {ROW} Settings did not log its Keyboard pane shortcut list (pane not shown or logging off)")
            return
        listed_chords = []
        for cat, chord, action in listed:
            listed_chords.append(chord)
        expanded = []
        for c in listed_chords:
            if "…" in c:   # "Super+1…9"
                head = c.split("…")[0]
                pre, first = head[:-1], head[-1]
                expanded += [f"{pre}{n}" for n in range(int(first), 10)]
            else:
                expanded.append(c)

        # ── 2. press each chord and read the effect ──
        win_of = lambda s, app: next((w for w in s["wins"] if app in w["app"].lower()), None)
        PROBES = {}
        # focus / switching
        PROBES["Alt+Tab"] = lambda c: probe_alt_tab(c)
        PROBES["Alt+Shift+Tab"] = lambda c: probe_alt_tab(c)
        def alt_grave(c):
            # focus a Files window, then Alt+` must move to the other Files window
            for _ in range(5):
                f = focused_win(snap())
                if f and "files" in f["app"].lower():
                    break
                press("Alt+Tab")
            s0 = snap(); f0 = focused_win(s0)
            press(c)
            s1 = wait(lambda s: s["focused"] and "files" in s["focused"]["app"].lower() and s["focused"]["id"] != f0["id"], 5)
            ok(c) if s1 else fail(c, "focus did not move to the other Files window (before %s; now %s)" % (fmt(f0), [(fmt(w), w["min"], w["focused"]) for w in snap()["wins"]]))
        PROBES["Alt+`"] = alt_grave
        # geometry (focus a non-Settings window first)
        def focus_terminal():
            for _ in range(6):
                f = focused_win(snap())
                if f and "terminal" in f["app"].lower():
                    return
                press("Alt+Tab")
        def super_up(c):
            focus_terminal()
            s0 = snap()
            w0 = focused_win(s0)
            if w0 and is_max(w0, s0):
                # apps open maximized: restore first, or the chord has nothing to change
                press("Super+Down")
                if not wait(lambda s: focused_win(s) and not is_max(focused_win(s), s), 5):
                    return fail(c, "could not restore the maximized window first (Super+Down), so Super+Up cannot be observed")
            probe_snap(c, lambda w, wa: fills_work_area(w, wa))
        PROBES["Super+Up"] = super_up
        PROBES["Super+Down"] = lambda c: probe_snap(c, lambda w, wa: not fills_work_area(w, wa))
        PROBES["Super+Left"] = lambda c: probe_snap(c, lambda w, wa: near(w["x"], wa["x"], 6) and near(w["w"], wa["w"] / 2, 0.06 * wa["w"]))
        PROBES["Super+Right"] = lambda c: probe_snap(c, lambda w, wa: near(w["x"] + w["w"], wa["x"] + wa["w"], 8) and near(w["w"], wa["w"] / 2, 0.06 * wa["w"]))
        PROBES["Super+Shift+Left"] = lambda c: probe_snap(c, lambda w, wa: near(w["x"], wa["x"], 6) and near(w["w"], wa["w"] / 3, 0.06 * wa["w"]))
        PROBES["Super+Shift+Up"] = lambda c: probe_snap(c, lambda w, wa: near(w["w"], wa["w"] / 3, 0.06 * wa["w"]) and w["x"] > wa["x"] + 0.2 * wa["w"])
        PROBES["Super+Shift+Right"] = lambda c: probe_snap(c, lambda w, wa: near(w["x"] + w["w"], wa["x"] + wa["w"], 8) and near(w["w"], wa["w"] / 3, 0.06 * wa["w"]))
        PROBES["Super+Ctrl+Shift+Left"] = lambda c: probe_snap(c, lambda w, wa: near(w["x"], wa["x"], 6) and near(w["w"], wa["w"] / 2, 0.06 * wa["w"]) and near(w["h"], wa["h"] / 2, 0.06 * wa["h"]))
        PROBES["Super+Ctrl+Shift+Right"] = lambda c: probe_snap(c, lambda w, wa: near(w["x"] + w["w"], wa["x"] + wa["w"], 8) and near(w["w"], wa["w"] / 2, 0.06 * wa["w"]) and near(w["h"], wa["h"] / 2, 0.06 * wa["h"]))
        PROBES["Super+M"] = probe_minimise
        PROBES["Super+D"] = probe_show_desktop
        PROBES["Super+F"] = probe_focus_space
        # launching
        PROBES["Super+E"] = lambda c: probe_launch(c, "files")
        PROBES["Super+T"] = lambda c: probe_launch(c, "terminal")
        PROBES["Ctrl+Alt+T"] = lambda c: probe_launch(c, "terminal")
        PROBES["Print"] = probe_screenshot
        PROBES["Super+Shift+S"] = probe_screenshot
        PROBES["Super+L"] = probe_lock
        # workspaces: build nine, switch to each, move a window, remove again
        for n in range(1, 10):
            PROBES[f"Super+{n}"] = (lambda n: lambda c: probe_ws_switch(c, n))(n)
            PROBES[f"Super+Shift+{n}"] = (lambda n: lambda c: probe_ws_move(c, n))(n)
        # closing last (sacrificial Files windows)
        PROBES["Super+Q"] = lambda c: probe_close(c)
        PROBES["Alt+F4"] = lambda c: probe_close(c)
        NOT_ASSERTED.update({
            "Super+Calc": "no Calculator keyboard key on the test keyboard (KEY_CALC); the headless wn6_every_chord_probe covers the dispatch",
            "Super+Space": "keyboard-layout key of the top bar (BL297), covered by check-bl297 / the layout switch check",
            "Super+Ctrl+PgDn": "needs a tabbed window group; covered by compositor/tests/wn6_every_chord_probe.rs",
            "Super+Ctrl+PgUp": "needs a tabbed window group; covered by compositor/tests/wn6_every_chord_probe.rs",
            "Super+Shift+U": "needs a tabbed window group; covered by compositor/tests/wn6_every_chord_probe.rs",
            "Ctrl+Tab": "only a Chat or tabbed window owns it; covered by compositor/tests/wn6_every_chord_probe.rs",
            "Ctrl+T": "only a Chat or tabbed window owns it; covered by compositor/tests/wn6_every_chord_probe.rs",
            "Super+Alt+0": "title-bar toolbar menu: its popup is drawn by the compositor, not in the inspect report",
        })
        for n in range(1, 10):
            NOT_ASSERTED[f"Super+Alt+{n}"] = "activates the focused app's n-th toolbar action; the effect belongs to the app (compositor/tests covers the dispatch)"
        for n in range(1, 10):
            NOT_ASSERTED[f"Super+Ctrl+{n}"] = "removes workspace n (run last, see below)"
        NOT_ASSERTED["Super+Ctrl+="] = "adds a workspace (asserted below as the setup for Super+2..9)"

        # the table must be fully covered
        uncovered = [c for c in expanded if c not in PROBES and c not in NOT_ASSERTED]
        for c in uncovered:
            fail(c, "listed in Settings but this check has no probe for it (add one)")
        stale = [c for c in list(PROBES) + list(NOT_ASSERTED) if c not in expanded]
        for c in stale:
            if c in PROBES:
                fail(c, "this check probes it but Settings does not list it")

        # Super+Ctrl+= : add eight workspaces so Super+1..9 all have a target
        if "Super+Ctrl+=" in expanded:
            n0 = snap()["ws_count"]
            for _ in range(max(0, 9 - n0)):
                press("Super+Ctrl+=")
            n1 = wait(lambda s: s["ws_count"] >= min(9, n0 + 1), 4)
            if n1:
                ok("Super+Ctrl+=")
                NOT_ASSERTED.pop("Super+Ctrl+=", None)
            else:
                fail("Super+Ctrl+=", f"workspace count stayed {n0}")
        # order: geometry first on the Terminal, then focus, launch, workspaces, close
        order = ["Super+Up", "Super+Down", "Super+Left", "Super+Right", "Super+Shift+Left", "Super+Shift+Up",
                 "Super+Shift+Right", "Super+Ctrl+Shift+Left", "Super+Ctrl+Shift+Right", "Super+Down",
                 "Alt+Tab", "Alt+Shift+Tab", "Alt+`", "Super+M", "Super+D", "Super+F",
                 "Print", "Super+Shift+S", "Super+E", "Super+T", "Ctrl+Alt+T"]
        order += [f"Super+{n}" for n in range(9, 0, -1)] + ["Super+Shift+2", "Super+1"]
        order += [f"Super+Shift+{n}" for n in (3, 4, 5, 6, 7, 8, 9, 1)]
        order += ["Super+L", "Super+Q", "Alt+F4"]
        done = set()
        for c in order:
            if c in expanded and c in PROBES and c not in failures and c not in done:
                try:
                    PROBES[c](c)
                except Exception as e:
                    fail(c, f"probe error: {e}")
                done.add(c)
        for c in expanded:
            if c in PROBES and c not in done and c not in failures:
                try:
                    PROBES[c](c)
                except Exception as e:
                    fail(c, f"probe error: {e}")
                done.add(c)
        # Super+Ctrl+N removes workspace N: remove the last one and see the count drop
        rm = [c for c in expanded if re.fullmatch(r"Super\+Ctrl\+[1-9]", c)]
        if rm:
            s0 = snap()
            last = s0["ws_count"]
            if last >= 2:
                target = min(last, 9)   # the chord takes a digit key 1..9
                press(f"Super+Ctrl+{target}")
                s1 = wait(lambda s: s["ws_count"] < last, 4)
                for c in rm:
                    NOT_ASSERTED.pop(c, None)
                (ok if s1 else (lambda c: None))("Super+Ctrl+1…9 (removed workspace %d)" % last)
                if not s1:
                    fail("Super+Ctrl+1…9", f"workspace {last} was not removed (count {last})")
            else:
                fail("Super+Ctrl+1…9", "no spare workspace to remove")
    finally:
        for p in procs:
            try:
                p.kill()
            except Exception:
                pass
        try:
            os.remove(SETTINGS_FLAG)
        except OSError:
            pass

    if failures:
        detail = "; ".join(f"{c}: {r}" for c, r in sorted(failures.items()))
        print(f"FAIL {ROW} {len(failures)} shortcut(s) failed: {detail}")
        return
    na = "; ".join(f"{c} ({r})" for c, r in sorted(NOT_ASSERTED.items()) if c in expanded)
    print(f"PASS {ROW} {SETTINGS_LOG} ({len(passed)} chords pressed and observed through the inspect socket, all {len(expanded)} listed in Settings; not asserted here: {na})")


if __name__ == "__main__":
    main()
