#!/usr/bin/env python3
"""sk-click.py — absolute pointer + key combo driver for PC3 (1920×1080).

Uses python3-evdev to create a uinput absolute-pointer device and inject
BTN_LEFT / BTN_RIGHT clicks at exact pixel coordinates. Also supports
modifier+key combos via a separate uinput keyboard device so the compositor
sees real input events on WAYLAND_DISPLAY=wayland-0.

Falls back to the compositor's input injection socket (if available) or
wlrctl/libinput-event when evdev is not installed or uinput is inaccessible.

Usage:
    sk-click.py move X Y            # move pointer to (X, Y), no click
    sk-click.py click X Y           # left-click at (X, Y)
    sk-click.py right-click X Y     # right-click at (X, Y)
    sk-click.py seq STEP [STEP...]  # keys held across steps on ONE keyboard device: down:alt up:alt tap:tab wait:300
                                     # (Alt+Tab, Tab, Shift+Tab, release Alt: `seq down:alt tap:tab tap:tab up:alt`)
    sk-click.py modclick X Y MOD[,MOD...] [HOLD_S]  # left-click at (X, Y) with the modifiers held (ctrl, shift, alt, super);
                                     # HOLD_S keeps the button down that long (a popup menu that closes on release stays
                                     # open while it is held: xterm's Ctrl+click menu)
    sk-click.py drag X1 Y1 X2 Y2 [MS] [DWELL_MS]  # press at (X1, Y1), move in steps over MS (default 400), release at (X2, Y2);
                                     # one device for the whole drag, so the button is held throughout.
                                     # DWELL_MS (BL5321) holds the button at (X2, Y2) that long before release, so a
                                     # capture taken while the pointer rests in a snap zone shows the snap preview
    sk-click.py key KEY [MOD...]    # press KEY with optional modifiers
                                     e.g. sk-click.py key a ctrl shift
    sk-click.py combo MOD+KEY       # shorthand: sk-click.py combo ctrl+a

Requires: python3-evdev (preferred), root (or CAP_SYS_ADMIN + uinput access).
Screen size is fixed at 1920×1080 for PC3.
"""

import os
import socket
import sys
import time

WIDTH = 1920
HEIGHT = 1080

# ---------------------------------------------------------------------------
# Fallback: compositor input injection socket
# ---------------------------------------------------------------------------

def click_via_compositor_socket(x: int, y: int, button: int) -> bool:
    """Send a click through the compositor's inspect/input socket if available."""
    import socket as _socket
    sock_path = os.environ.get(
        "SANKASI_INPUT_SOCKET",
        os.path.join(runtime_dir(), "input.sock"),
    )
    if not os.path.exists(sock_path):
        return False
    try:
        sock = _socket.socket(_socket.AF_UNIX, _socket.SOCK_STREAM)
        sock.settimeout(2.0)
        sock.connect(sock_path)
        msg = f"CLICK {x} {y} {button}\n".encode()
        sock.sendall(msg)
        resp = sock.recv(64)
        sock.close()
        return b"OK" in resp
    except Exception:
        return False


def click_via_wlrctl(x: int, y: int, button: int) -> bool:
    """Fallback: use wlrctl to move pointer and click."""
    import subprocess
    try:
        subprocess.run(["wlrctl", "pointer", "move", str(x), str(y)],
                       check=True, timeout=2)
        time.sleep(0.05)
        subprocess.run(["wlrctl", "pointer", "button", str(button), "press"],
                       check=True, timeout=2)
        time.sleep(0.05)
        subprocess.run(["wlrctl", "pointer", "button", str(button), "release"],
                       check=True, timeout=2)
        return True
    except (FileNotFoundError, subprocess.SubprocessError):
        return False


# ---------------------------------------------------------------------------
# Primary: python3-evdev uinput
# ---------------------------------------------------------------------------

try:
    import evdev
    from evdev import UInput
    from evdev import ecodes as e
    HAS_EVDEV = True
except ImportError:
    HAS_EVDEV = False

# Key name → evdev keycode mapping for common keys used in top-bar checks.
KEY_MAP = {}
MOD_MAP = {}

if HAS_EVDEV:
    KEY_MAP = {
        "a": e.KEY_A, "b": e.KEY_B, "c": e.KEY_C, "d": e.KEY_D, "e": e.KEY_E,
        "f": e.KEY_F, "g": e.KEY_G, "h": e.KEY_H, "i": e.KEY_I, "j": e.KEY_J,
        "k": e.KEY_K, "l": e.KEY_L, "m": e.KEY_M, "n": e.KEY_N, "o": e.KEY_O,
        "p": e.KEY_P, "q": e.KEY_Q, "r": e.KEY_R, "s": e.KEY_S, "t": e.KEY_T,
        "u": e.KEY_U, "v": e.KEY_V, "w": e.KEY_W, "x": e.KEY_X, "y": e.KEY_Y,
        "z": e.KEY_Z,
        "1": e.KEY_1, "2": e.KEY_2, "3": e.KEY_3, "4": e.KEY_4, "5": e.KEY_5,
        "6": e.KEY_6, "7": e.KEY_7, "8": e.KEY_8, "9": e.KEY_9, "0": e.KEY_0,
        "space": e.KEY_SPACE, "enter": e.KEY_ENTER, "return": e.KEY_ENTER,
        "tab": e.KEY_TAB, "escape": e.KEY_ESC, "esc": e.KEY_ESC,
        "backspace": e.KEY_BACKSPACE, "delete": e.KEY_DELETE,
        "up": e.KEY_UP, "down": e.KEY_DOWN, "left": e.KEY_LEFT, "right": e.KEY_RIGHT,
        "home": e.KEY_HOME, "end": e.KEY_END, "pageup": e.KEY_PAGEUP, "pagedown": e.KEY_PAGEDOWN,
        "f1": e.KEY_F1, "f2": e.KEY_F2, "f3": e.KEY_F3, "f4": e.KEY_F4,
        "f5": e.KEY_F5, "f6": e.KEY_F6, "f7": e.KEY_F7, "f8": e.KEY_F8,
        "f9": e.KEY_F9, "f10": e.KEY_F10, "f11": e.KEY_F11, "f12": e.KEY_F12,
        "print": e.KEY_SYSRQ, "sysrq": e.KEY_SYSRQ,
        "super": e.KEY_LEFTMETA, "meta": e.KEY_LEFTMETA,
        # the evdev-style names a script may use (the 26 Nov screen tour wrote down:leftalt and the step was refused: no switcher shot)
        "leftalt": e.KEY_LEFTALT, "rightalt": e.KEY_RIGHTALT, "leftctrl": e.KEY_LEFTCTRL, "rightctrl": e.KEY_RIGHTCTRL,
        "leftshift": e.KEY_LEFTSHIFT, "rightshift": e.KEY_RIGHTSHIFT, "leftmeta": e.KEY_LEFTMETA, "rightmeta": e.KEY_RIGHTMETA,
    }

    MOD_MAP = {
        "ctrl": e.KEY_LEFTCTRL, "control": e.KEY_LEFTCTRL,
        "shift": e.KEY_LEFTSHIFT,
        "alt": e.KEY_LEFTALT,
        "super": e.KEY_LEFTMETA, "meta": e.KEY_LEFTMETA,
    }


def make_pointer():
    """Create a uinput absolute-pointer device covering 1920×1080."""
    caps = {
        e.EV_ABS: [
            (e.ABS_X, evdev.AbsInfo(value=0, min=0, max=WIDTH - 1, fuzz=0, flat=0, resolution=0)),
            (e.ABS_Y, evdev.AbsInfo(value=0, min=0, max=HEIGHT - 1, fuzz=0, flat=0, resolution=0)),
        ],
        e.EV_KEY: [e.BTN_LEFT, e.BTN_RIGHT, e.BTN_MIDDLE],
    }
    ui = UInput(caps, name="sk-click-pointer", version=0x3)
    # The compositor learns of a hotplugged device through udev and opens it a moment later (seconds when its
    # main loop is busy composing). Events written before it has opened the node are lost, so the click never
    # reaches the top bar. Wait for the open, then park the pointer so the first real event is a move.
    time.sleep(float(os.environ.get("SK_CLICK_SETTLE", "2.5")))
    return ui


def make_keyboard():
    """Create a uinput keyboard device for key combos."""
    keys = list(KEY_MAP.values()) + list(MOD_MAP.values())
    caps = {e.EV_KEY: keys}
    ui = UInput(caps, name="sk-click-keyboard", version=0x3)
    time.sleep(float(os.environ.get("SK_CLICK_SETTLE", "2.5")))  # same hotplug race as the pointer
    return ui


def move_to(ptr, x, y):
    """Move the pointer to absolute (x, y). Clamps to screen bounds."""
    x = max(0, min(x, WIDTH - 1))
    y = max(0, min(y, HEIGHT - 1))
    if (x, y) == (0, 0):
        # a fresh uinput pointer starts at (0, 0): writing 0 again is no change and the kernel sends no event, so the compositor never
        # saw a move into the corner (26 Nov, WN7 hot corner: pointer stayed at 600,500). Leave the corner and come back.
        ptr.write(e.EV_ABS, e.ABS_X, 8)
        ptr.write(e.EV_ABS, e.ABS_Y, 8)
        ptr.syn()
        time.sleep(0.05)
    ptr.write(e.EV_ABS, e.ABS_X, x)
    ptr.write(e.EV_ABS, e.ABS_Y, y)
    ptr.syn()


def click_at(ptr, x, y, button=None):
    """Move to (x, y) and click the given button."""
    # BL5013: the default was e.BTN_LEFT, evaluated at import time — with evdev
    # missing (the test laptop) the module died with NameError before the wlrctl/socket
    # fallback could run and every injection failed with a traceback instead.
    if button is None:
        button = e.BTN_LEFT
    move_to(ptr, x, y)
    time.sleep(0.3)
    ptr.write(e.EV_KEY, button, 1)
    ptr.syn()
    time.sleep(0.05)
    ptr.write(e.EV_KEY, button, 0)
    ptr.syn()


def drag(ptr, x1, y1, x2, y2, ms=400, steps=20, dwell_ms=0):
    """Press BTN_LEFT at (x1, y1), move to (x2, y2) in `steps` steps over `ms` milliseconds, release.

    BL5321: `dwell_ms` holds the button down at (x2, y2) for that many milliseconds before the
    release. The snap preview only draws while the pointer is inside an edge zone, and with a
    uniform 20-step move the pointer is in the 32 px zone for just the last step (~ms/20): a grab
    scheduled anywhere else misses it. Dwelling at the endpoint keeps the preview up for a whole
    capture window instead of a 130 ms sliver.
    """
    move_to(ptr, x1, y1)
    time.sleep(0.3)
    ptr.write(e.EV_KEY, e.BTN_LEFT, 1)
    ptr.syn()
    time.sleep(0.15)
    for i in range(1, steps + 1):
        move_to(ptr, round(x1 + (x2 - x1) * i / steps), round(y1 + (y2 - y1) * i / steps))
        time.sleep(ms / 1000.0 / steps)
    if dwell_ms > 0:
        time.sleep(dwell_ms / 1000.0)
    time.sleep(0.15)
    ptr.write(e.EV_KEY, e.BTN_LEFT, 0)
    ptr.syn()


def send_key_combo(kbd, key_name, mod_names=None):
    """Press and release a key with optional modifiers."""
    if mod_names is None:
        mod_names = []
    key_code = KEY_MAP.get(key_name.lower())
    if key_code is None:
        print(f"FAIL: unknown key '{key_name}'", file=sys.stderr)
        sys.exit(1)
    mod_codes = []
    for m in mod_names:
        mc = MOD_MAP.get(m.lower())
        if mc is None:
            print(f"FAIL: unknown modifier '{m}'", file=sys.stderr)
            sys.exit(1)
        mod_codes.append(mc)

    for mc in mod_codes:
        kbd.write(e.EV_KEY, mc, 1)
        kbd.syn()
        time.sleep(0.01)
    kbd.write(e.EV_KEY, key_code, 1)
    kbd.syn()
    time.sleep(0.05)
    kbd.write(e.EV_KEY, key_code, 0)
    kbd.syn()
    for mc in reversed(mod_codes):
        kbd.write(e.EV_KEY, mc, 0)
        kbd.syn()
        time.sleep(0.01)


def fallback_click(x, y, button_code=272):
    """Try compositor socket, then wlrctl. Returns True on success."""
    if click_via_compositor_socket(x, y, button_code):
        return True
    if click_via_wlrctl(x, y, button_code):
        return True
    return False


# BL308: the test machine-wide input lock. Multiple builders run checks concurrently;
# without serialization their key/click sequences interleave and corrupt
# each other's state. Every sk-click invocation holds this lock for its
# entire duration so only one input sequence runs at a time.
# BL4863: the lock is PER-USER. The shared /tmp/pc3-input.lock was left
# root-owned on the test laptop and os.open(O_CREAT|O_RDWR) then failed with EACCES for
# the session user — every click and Tab of the tour was silently dropped
# (stderr swallowed by the callers) and all 9 bar-popover captures plus the
# focus-ring shot came out as the bare desktop. A per-uid path under /tmp
# cannot be blocked by another account's stale file; the shared path is
# still honoured through PC3_LOCK_PATH so cross-user serialization stays
# possible where it is wanted.
LOCK_PATH = os.environ.get("PC3_LOCK_PATH") or "/tmp/pc3-input.{}.lock".format(os.getuid())


def acquire_input_lock():
    """Block until the PC3-wide input lock is available, then hold it."""
    # a check script that sourced pc3-input-lock.sh already holds the lock (flock on a second open of the file
    # would wait for ourselves forever: TB10 hung 25 Nov); its children run under it
    if os.environ.get("_PC3_INPUT_LOCK_FD"):
        return None
    import fcntl as _fcntl
    try:
        fd = os.open(LOCK_PATH, os.O_CREAT | os.O_RDWR, 0o644)
    except PermissionError:
        # BL4863: a foreign-owned lock file must never silently kill injection again — say so and fall back to a
        # per-process path rather than failing with no input delivered.
        fallback = "/tmp/pc3-input.{}.{}.lock".format(os.getuid(), os.getpid())
        print("input lock {} is not writable (foreign owner): falling back to {}".format(LOCK_PATH, fallback), file=sys.stderr)
        fd = os.open(fallback, os.O_CREAT | os.O_RDWR, 0o644)
    print("waiting for PC3 input lock", file=sys.stderr)
    _fcntl.flock(fd, _fcntl.LOCK_EX)
    return fd


def release_input_lock(fd):
    """Release the PC3-wide input lock."""
    if fd is None:
        return
    import fcntl as _fcntl
    try:
        _fcntl.flock(fd, _fcntl.LOCK_UN)
        os.close(fd)
    except OSError:
        pass


def main():
    if len(sys.argv) < 2:
        print(__doc__)
        sys.exit(1)

    # BL308: hold the the test machine-wide input lock for the entire click/key sequence.
    lock_fd = acquire_input_lock()

    cmd = sys.argv[1].lower()

    if not HAS_EVDEV:
        # BL5013: say which command degrades and to what, once, instead of a
        # traceback (click_at's module-level default) or bare "FAIL" lines.
        if cmd not in ("click", "move"):
            print(f"sk-click.py: {cmd} needs python3-evdev (uinput); not installed on this host", file=sys.stderr)
            sys.exit(1)

    # BL5589: the pointer verbs go through the persistent pointer daemon when it runs: a uinput device created per click is not attached to the
    # seat (BL5149), and on a host where /dev/uinput is root-only (the the build host test VMs) the per-click device cannot be created at all.
    _dm = {"click": "CLICK {} {} 272", "move": "MOVE {} {}", "right-click": "RIGHTCLICK {} {}", "double-click": "DOUBLECLICK {} {}"}
    try:
        if cmd in _dm and len(sys.argv) == 4 and daemon_line(_dm[cmd].format(int(sys.argv[2]), int(sys.argv[3]))):
            sys.exit(0)
        if cmd == "drag" and len(sys.argv) in (6, 7, 8) and daemon_line("DRAG " + " ".join(sys.argv[2:])):
            sys.exit(0)
    except ValueError:
        pass

    if cmd == "move":
        if len(sys.argv) != 4:
            print("Usage: sk-click.py move X Y", file=sys.stderr)
            sys.exit(1)
        x, y = int(sys.argv[2]), int(sys.argv[3])
        if HAS_EVDEV:
            with make_pointer() as ptr:
                move_to(ptr, x, y)
        else:
            # No evdev: try wlrctl move only
            import subprocess
            try:
                subprocess.run(["wlrctl", "pointer", "move", str(x), str(y)],
                               check=True, timeout=2)
            except (FileNotFoundError, subprocess.SubprocessError):
                print("FAIL: no evdev and no wlrctl for move", file=sys.stderr)
                sys.exit(1)

    elif cmd == "click":
        if len(sys.argv) != 4:
            print("Usage: sk-click.py click X Y", file=sys.stderr)
            sys.exit(1)
        x, y = int(sys.argv[2]), int(sys.argv[3])
        if HAS_EVDEV:
            with make_pointer() as ptr:
                click_at(ptr, x, y, e.BTN_LEFT)
        elif not fallback_click(x, y, 272):
            print("FAIL: no input method available for click", file=sys.stderr)
            sys.exit(1)

    elif cmd == "seq":
        if len(sys.argv) < 3:
            print("Usage: sk-click.py seq down:KEY|up:KEY|tap:KEY|wait:MS ...", file=sys.stderr)
            sys.exit(1)
        if not HAS_EVDEV:
            print("FAIL: seq needs evdev", file=sys.stderr)
            sys.exit(1)
        names = {**KEY_MAP, **MOD_MAP}
        steps = []
        for st in sys.argv[2:]:
            verb, _, arg = st.partition(":")
            verb = verb.lower()
            if verb == "wait":
                steps.append((verb, int(arg)))
            elif verb in ("down", "up", "tap") and arg.lower() in names:
                steps.append((verb, names[arg.lower()]))
            else:
                print(f"FAIL: bad step '{st}'", file=sys.stderr)
                release_input_lock(lock_fd)
                sys.exit(1)
        with make_keyboard() as kbd:
            for verb, v in steps:
                if verb == "wait":
                    time.sleep(v / 1000.0)
                    continue
                if verb in ("down", "tap"):
                    kbd.write(e.EV_KEY, v, 1)
                    kbd.syn()
                    time.sleep(0.06)
                if verb in ("up", "tap"):
                    kbd.write(e.EV_KEY, v, 0)
                    kbd.syn()
                    time.sleep(0.06)
                time.sleep(0.12)

    elif cmd == "modclick":
        if len(sys.argv) not in (5, 6):
            print("Usage: sk-click.py modclick X Y MOD[,MOD...] [HOLD_S]", file=sys.stderr)
            sys.exit(1)
        hold_s = float(sys.argv[5]) if len(sys.argv) == 6 else 0.0
        if not HAS_EVDEV:
            print("FAIL: modclick needs evdev", file=sys.stderr)
            sys.exit(1)
        x, y = int(sys.argv[2]), int(sys.argv[3])
        mods = []
        for m in sys.argv[4].split(","):
            if m.lower() not in MOD_MAP:
                print(f"FAIL: unknown modifier '{m}'", file=sys.stderr)
                release_input_lock(lock_fd)
                sys.exit(1)
            mods.append(MOD_MAP[m.lower()])
        # one keyboard and one pointer, so the modifiers are held through the click
        with make_keyboard() as kbd, make_pointer() as ptr:
            move_to(ptr, x, y)
            time.sleep(0.3)
            for mc in mods:
                kbd.write(e.EV_KEY, mc, 1)
                kbd.syn()
                time.sleep(0.06)
            time.sleep(0.2)
            if hold_s > 0:
                move_to(ptr, x, y)
                time.sleep(0.3)
                ptr.write(e.EV_KEY, e.BTN_LEFT, 1)
                ptr.syn()
                time.sleep(hold_s)
                ptr.write(e.EV_KEY, e.BTN_LEFT, 0)
                ptr.syn()
            else:
                click_at(ptr, x, y)
            time.sleep(0.3)
            for mc in reversed(mods):
                kbd.write(e.EV_KEY, mc, 0)
                kbd.syn()
                time.sleep(0.06)

    elif cmd == "drag":
        if len(sys.argv) not in (6, 7, 8):
            print("Usage: sk-click.py drag X1 Y1 X2 Y2 [MS] [DWELL_MS]", file=sys.stderr)
            sys.exit(1)
        x1, y1, x2, y2 = (int(v) for v in sys.argv[2:6])
        ms = int(sys.argv[6]) if len(sys.argv) >= 7 else 400
        dwell = int(sys.argv[7]) if len(sys.argv) == 8 else 0
        if not HAS_EVDEV:
            print("FAIL: drag needs evdev", file=sys.stderr)
            sys.exit(1)
        with make_pointer() as ptr:
            drag(ptr, x1, y1, x2, y2, ms, dwell_ms=dwell)

    elif cmd in ("double-click", "doubleclick"):
        # the test machine 25 Nov: two separate `click` runs are ~2 s apart (device start-up), never a double-click.
        if len(sys.argv) != 4:
            print("Usage: sk-click.py double-click X Y", file=sys.stderr)
            sys.exit(1)
        x, y = int(sys.argv[2]), int(sys.argv[3])
        if not HAS_EVDEV:
            print("FAIL: double-click needs evdev", file=sys.stderr)
            sys.exit(1)
        with make_pointer() as ptr:
            click_at(ptr, x, y, e.BTN_LEFT)
            time.sleep(0.12)
            ptr.write(e.EV_KEY, e.BTN_LEFT, 1)
            ptr.syn()
            time.sleep(0.05)
            ptr.write(e.EV_KEY, e.BTN_LEFT, 0)
            ptr.syn()

    elif cmd in ("right-click", "rightclick"):
        if len(sys.argv) != 4:
            print("Usage: sk-click.py right-click X Y", file=sys.stderr)
            sys.exit(1)
        x, y = int(sys.argv[2]), int(sys.argv[3])
        if HAS_EVDEV:
            with make_pointer() as ptr:
                click_at(ptr, x, y, e.BTN_RIGHT)
        elif not fallback_click(x, y, 273):
            print("FAIL: no input method available for right-click", file=sys.stderr)
            sys.exit(1)

    elif cmd == "key":
        if len(sys.argv) < 3:
            print("Usage: sk-click.py key KEY [MOD...]", file=sys.stderr)
            sys.exit(1)
        if not HAS_EVDEV:
            print("FAIL: key combos require python3-evdev", file=sys.stderr)
            sys.exit(1)
        key_name = sys.argv[2]
        mods = sys.argv[3:]
        with make_keyboard() as kbd:
            send_key_combo(kbd, key_name, mods)

    elif cmd == "combo":
        if len(sys.argv) != 3:
            print("Usage: sk-click.py combo MOD+KEY (e.g. ctrl+a)", file=sys.stderr)
            sys.exit(1)
        if not HAS_EVDEV:
            print("FAIL: key combos require python3-evdev", file=sys.stderr)
            sys.exit(1)
        parts = sys.argv[2].split("+")
        if len(parts) < 2:
            print("FAIL: combo must be MOD+KEY (e.g. ctrl+a)", file=sys.stderr)
            sys.exit(1)
        key_name = parts[-1]
        mods = parts[:-1]
        with make_keyboard() as kbd:
            send_key_combo(kbd, key_name, mods)

    else:
        print(f"FAIL: unknown command '{cmd}'", file=sys.stderr)
        print("Commands: move, click, double-click, right-click, drag, seq, key, combo", file=sys.stderr)
        release_input_lock(lock_fd)
        sys.exit(1)

    # BL308: release the the test machine-wide input lock so the next check can proceed.
    release_input_lock(lock_fd)


# ---------------------------------------------------------------------------
# BL5149: pointer daemon — one persistent uinput pointer device created before
# the compositor starts, so libinput picks it up at seat0 enumeration time.
# Accepts CLICK/MOVE/DRAG requests on SK_CLICKD_SOCK (default /tmp/sk-clickd.sock).
# Without this, every click creates a new uinput device post-compositor-start
# that libinput ignores, so bar popover clicks silently fail.
# ---------------------------------------------------------------------------

CLICK_SOCK = os.environ.get("SK_CLICKD_SOCK", "/tmp/sk-clickd.sock")


def serve():
    """Pointer daemon: one persistent uinput pointer, answering click requests on CLICK_SOCK."""
    if not HAS_EVDEV:
        print("sk-click.py --serve needs python3-evdev", file=sys.stderr)
        sys.exit(1)
    ptr = make_pointer()
    try:
        os.unlink(CLICK_SOCK)
    except OSError:
        pass
    srv = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    srv.bind(CLICK_SOCK)
    uid = int(os.environ.get("SUDO_UID", "0"))
    gid = int(os.environ.get("SUDO_GID", "0"))
    os.chown(CLICK_SOCK, uid, gid)
    os.chmod(CLICK_SOCK, 0o660)
    srv.listen(5)
    print("sk-click.py: pointer daemon ready on " + CLICK_SOCK, flush=True)
    while True:
        conn, _ = srv.accept()
        try:
            line = conn.makefile().readline().strip()
            if line == "STOP":
                conn.sendall(b"OK\n")
                conn.close()
                break
            parts = line.split()
            cmd = parts[0].upper() if parts else ""
            if cmd == "CLICK" and len(parts) >= 4:
                x, y = int(parts[1]), int(parts[2])
                btn = int(parts[3]) if len(parts) > 3 else e.BTN_LEFT
                click_at(ptr, x, y, btn)
                conn.sendall(b"OK\n")
            elif cmd == "MOVE" and len(parts) >= 3:
                x, y = int(parts[1]), int(parts[2])
                move_to(ptr, x, y)
                conn.sendall(b"OK\n")
            elif cmd == "RIGHTCLICK" and len(parts) >= 3:
                x, y = int(parts[1]), int(parts[2])
                click_at(ptr, x, y, e.BTN_RIGHT)
                conn.sendall(b"OK\n")
            elif cmd == "DOUBLECLICK" and len(parts) >= 3:
                x, y = int(parts[1]), int(parts[2])
                click_at(ptr, x, y, e.BTN_LEFT)
                time.sleep(0.12)
                ptr.write(e.EV_KEY, e.BTN_LEFT, 1)
                ptr.syn()
                time.sleep(0.05)
                ptr.write(e.EV_KEY, e.BTN_LEFT, 0)
                ptr.syn()
                conn.sendall(b"OK\n")
            elif cmd == "DRAG" and len(parts) >= 5:
                x1, y1, x2, y2 = int(parts[1]), int(parts[2]), int(parts[3]), int(parts[4])
                ms = int(parts[5]) if len(parts) > 5 else 400
                # BL5321: optional dwell at the endpoint keeps the snap preview up across a grab
                dwell = int(parts[6]) if len(parts) > 6 else 0
                drag(ptr, x1, y1, x2, y2, ms, dwell_ms=dwell)
                conn.sendall(b"OK\n")
            else:
                conn.sendall(("ERR unknown command: {}\n".format(line)).encode())
        except Exception as ex:
            try:
                conn.sendall(("ERR {}\n".format(ex)).encode())
            except OSError:
                pass
        finally:
            try:
                conn.close()
            except OSError:
                pass
    ptr.close()
    try:
        os.unlink(CLICK_SOCK)
    except OSError:
        pass


def daemon_line(line):
    """Send one request line to the pointer daemon. True when it answered OK, False when there is no daemon or it refused."""
    import socket as _socket
    if not os.path.exists(CLICK_SOCK):
        return False
    try:
        sock = _socket.socket(_socket.AF_UNIX, _socket.SOCK_STREAM)
        sock.settimeout(30.0)
        sock.connect(CLICK_SOCK)
        sock.sendall((line + "\n").encode())
        resp = sock.recv(64)
        sock.close()
        return b"OK" in resp
    except Exception:
        return False


def click_via_daemon(x, y, button_code=272):
    """Send a click through the pointer daemon socket. Returns True on success."""
    import socket as _socket
    if not os.path.exists(CLICK_SOCK):
        return False
    try:
        sock = _socket.socket(_socket.AF_UNIX, _socket.SOCK_STREAM)
        sock.settimeout(5.0)
        sock.connect(CLICK_SOCK)
        msg = "CLICK {} {} {}\n".format(x, y, button_code).encode()
        sock.sendall(msg)
        resp = sock.recv(64)
        sock.close()
        return b"OK" in resp
    except Exception:
        return False


if "--serve" in sys.argv:
    serve()
    sys.exit(0)

if "--stop" in sys.argv:
    try:
        c = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        c.connect(CLICK_SOCK)
        c.sendall(b"STOP\n")
        c.makefile().readline()
        c.close()
    except OSError:
        pass
    sys.exit(0)


if __name__ == "__main__":
    main()