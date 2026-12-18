#!/usr/bin/env python3
"""SC8 on PC3 (see check-sc8-greeter-recovery.sh). Prints exactly one line: PASS/FAIL sc8-greeter-recovery ...

  1. the user's compositor gets SIGABRT; a new one must appear (the session script respawns it) for crashes 1 and 2, the
     session.log must say "compositor crashed (exit 134, N/3 ...), respawning";
  2. the third SIGABRT hits the limit: the log says "returning to greeter", the user's seat0 session ends;
  3. the greeter appears (sankasi-greeter, or agreety on a text-greeter config), greetd is active, and a screenshot of the
     screen is not one flat colour (not a black screen); the screenshot, greetd journal, loginctl and ps output are evidence;
  4. back in: autologin (greetd restarted, it runs [initial_session] again) or, without autologin, PC3_PASS typed into the
     greeter; a NEW seat0 session starts and its compositor is up with an inspect socket and a top bar. If that did not work
     it tries once more; PC3 is left logged in either way if possible.
"""
import os
import re
import subprocess
import sys
import time

ROW = "sc8-greeter-recovery"
USER = os.environ.get("USER") or "sankasi"
PASS = os.environ.get("PC3_PASS", "")
UID = os.getuid()
SK_PRESS = "/usr/local/bin/sk-press"
RT = f"/run/user/{UID}"
SOCK = f"{RT}/sankasi/compositor.sock"
LOG = os.path.expanduser("~/.local/state/sankasi/session.log")
EVID = os.path.expanduser("~/.local/state/sankasi/evidence/sc8-greeter")
os.makedirs(EVID, exist_ok=True)

SYMBOLS = {" ": "space", "/": "slash", "-": "minus", ".": "dot", ",": "comma", "=": "equal", ";": "semicolon",
           "'": "apostrophe", "`": "grave", "\\": "backslash", "[": "leftbrace", "]": "rightbrace"}
SHIFTED = {"_": "minus", "+": "equal", ":": "semicolon", '"': "apostrophe", "~": "grave", "|": "backslash",
           "<": "comma", ">": "dot", "?": "slash", "{": "leftbrace", "}": "rightbrace",
           "!": "1", "@": "2", "#": "3", "$": "4", "%": "5", "^": "6", "&": "7", "*": "8", "(": "9", ")": "0"}
T0 = time.time()
notes = []


def sh(cmd, timeout=60):
    try:
        return subprocess.run(cmd, shell=True, capture_output=True, text=True, timeout=timeout).stdout
    except Exception:
        return ""


def key_args(text):
    args = []
    for ch in text:
        if ch.isalpha() and ch.isascii():
            args += (["--shift", ch.lower()] if ch.isupper() else [ch])
        elif ch.isdigit():
            args.append(ch)
        elif ch in SYMBOLS:
            args.append(SYMBOLS[ch])
        elif ch in SHIFTED:
            args += ["--shift", SHIFTED[ch]]
        else:
            return None
    return args


def type_text(text, enter=True):
    a = key_args(text)
    if a is None:
        return False
    subprocess.run(["sudo", "-n", SK_PRESS, "--settle", "1.5", "--hold", "0.2"] + a + (["Return"] if enter else []),
                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=120)
    return True


def wait_for(pred, timeout, step=0.4):
    end = time.time() + timeout
    while time.time() < end:
        try:
            v = pred()
            if v:
                return v
        except Exception:
            pass
        time.sleep(step)
    return None


def compositors():
    out = sh(f"ps -u {UID} -o pid=,comm= | awk '$2 ~ /^sankasi-composi/ {{print $1}}'")
    return [int(x) for x in out.split()]


def sessions():
    return sh(f"loginctl list-sessions --no-legend | awk '$3==\"{USER}\" && $4==\"seat0\" {{print $1}}'").split()


def log_since(pos):
    try:
        with open(LOG, "rb") as f:
            f.seek(pos)
            return f.read().decode("utf-8", "replace")
    except OSError:
        return ""


def log_size():
    try:
        return os.path.getsize(LOG)
    except OSError:
        return 0


def greeter_up():
    # the GRAPHICAL greeter: sankasi-greeter (agreety is the text greeter and does not count)
    return bool(sh("ps -eo pid=,comm= | awk '$2 ~ /^sankasi-greeter/ {print $1}'").split())


def journal(since):
    return sh(f"journalctl -u greetd --no-pager --since '@{int(since)}' -o cat 2>/dev/null")


def greeter_screenshot(path):
    """A shot of the greeter's screen: grim on the greeter user's Wayland socket (best effort). Returns (path|None, why)."""
    sock = None
    # the greeter's compositor (another user's sankasi-compositor): its own environment says where its socket is
    for line in sh("ps -eo pid=,user=,comm= | awk '$3 ~ /^sankasi-composi/ {print $1, $2}'").splitlines():
        pid, user = (line.split() + ["", ""])[:2]
        if user and user != USER and pid:
            env = sh(f"sudo -n cat /proc/{pid}/environ 2>/dev/null | tr '\\0' '\\n'")
            rt = re.search(r"^XDG_RUNTIME_DIR=(.+)$", env, re.MULTILINE)
            wl = re.search(r"^WAYLAND_DISPLAY=(.+)$", env, re.MULTILINE)
            if rt:
                sock = (rt.group(1), wl.group(1) if wl else "wayland-0", user)
                break
    for d in ([] if sock else sh("ls -d /run/user/*/ 2>/dev/null").split()):
        uid = d.rstrip("/").split("/")[-1]
        if uid.isdigit() and int(uid) != UID:
            for s in sh(f"ls {d} 2>/dev/null").split():
                if s.startswith("wayland-") and not s.endswith(".lock"):
                    sock = (d.rstrip("/"), s, uid)
    drm = f"{path}-drm.png"
    # The greeter's compositor has no screencopy, so read what is on the screen from DRM scanout (sk-shot's fallback, root): the
    # user's own socket is hidden from it by pointing XDG_RUNTIME_DIR at nothing.
    # sk-shot asks the compositor's ai-control socket first (in XDG_RUNTIME_DIR: the greeter's, when we know it), DRM scanout second
    grt = sock[0] if sock else "/nonexistent"
    r0 = subprocess.run(f"sudo -n env XDG_RUNTIME_DIR={grt} /usr/local/bin/sk-shot '{drm}'", shell=True,
                        capture_output=True, text=True, timeout=90)
    if os.path.exists(drm) and os.path.getsize(drm) > 0:
        return drm, ""
    why0 = (r0.stderr or r0.stdout).strip().replace("\n", " ")[-200:]
    save_evidence("sk-shot-error.txt", (r0.stderr or "") + (r0.stdout or ""))
    if not sock:
        return None, f"DRM scanout shot failed ({why0}) and no Wayland socket of another user (the greeter's) under /run/user"
    rt, name, uid = sock
    user = uid if not uid.isdigit() else (sh(f"getent passwd {uid} | cut -d: -f1").strip() or uid)
    tmp = f"/tmp/sc8-greeter-{os.getpid()}.ppm"   # the greeter's user cannot write into this user's evidence directory
    r = subprocess.run(f"sudo -n -u '{user}' env XDG_RUNTIME_DIR={rt} WAYLAND_DISPLAY={name} grim -t ppm '{tmp}'",
                       shell=True, capture_output=True, text=True, timeout=30)
    if not os.path.exists(tmp):
        return None, f"DRM scanout shot failed ({why0}); grim as {user} on {rt}/{name}: {(r.stderr or r.stdout).strip()[:100]}"
    sh(f"cp '{tmp}' '{path}.ppm'; sudo -n rm -f '{tmp}'")
    sh(f"grim -h >/dev/null 2>&1; (command -v convert >/dev/null && convert '{path}.ppm' '{path}.png') 2>/dev/null")
    return path + ".ppm", ""


def login_look(get, w, h):
    """BL10025: the login window's layout, as a pixel reader `get(x, y) -> (r, g, b)` sees it: there is no blue button any more. White ink in the
    middle of the top (the large clock) with none beside it, and white ink in the middle of the bottom edge (Sleep, Restart, Shut Down) with none
    at its left. Returns (found, the four shares of white)."""
    def white(x0, y0, x1, y1):
        n = t = 0
        for y in range(int(y0 * h), int(y1 * h), max(1, h // 540)):
            for x in range(int(x0 * w), int(x1 * w), max(1, w // 960)):
                t += 1
                n += min(get(x, y)[:3]) >= 240
        return n / max(t, 1)
    clock, beside = white(0.34, 0.08, 0.66, 0.24), white(0.10, 0.08, 0.28, 0.24)
    row, left = white(0.36, 0.90, 0.64, 0.995), white(0.14, 0.90, 0.28, 0.995)
    return (0.02 < clock < 0.5 and beside < 0.002 and 0.0015 < row < 0.2 and left < 0.002), (clock, beside, row, left)


def login_ui_visible(ppm):
    """True when the greeter's login form is on the screen: the clock and the bottom row of BL10025, or the blue `Log In` button of the builds
    before it (the accent, about 240 x 40 px). A greeter that has only drawn its wallpaper has neither."""
    try:
        d = open(ppm, "rb").read()
        parts = d.split(b"\n", 3)
        w, h = (int(x) for x in parts[1].split())
        body = parts[3]
    except (OSError, ValueError, IndexError):
        return False
    if len(body) >= w * h * 3 and login_look(lambda x, y: body[(y * w + x) * 3:(y * w + x) * 3 + 3], w, h)[0]:
        return True
    n = 0
    for y in range(h // 3, h, 5):
        row = body[y * w * 3:(y + 1) * w * 3]
        for x in range(0, w * 3, 15):
            r, g, b = row[x], row[x + 1], row[x + 2]
            if abs(r - 53) < 24 and abs(g - 105) < 24 and abs(b - 189) < 24:
                n += 1
    return n > 150


def not_flat(ppm):
    """True when the PPM has more than one colour (a black screen is one flat colour)."""
    if ppm.endswith(".png"):
        # a flat-colour 1920x1080 PNG is a few KB; a greeter (card, wordmark, fields) is far larger
        return os.path.getsize(ppm) > 12000
    try:
        d = open(ppm, "rb").read()
        parts = d.split(b"\n", 3)
        body = parts[3] if len(parts) > 3 else b""
        seen = set()
        for i in range(0, len(body) - 2, 3 * 97):
            seen.add(body[i:i + 3])
            if len(seen) > 8:
                return True
        return len(seen) > 1
    except OSError:
        return False


def save_evidence(name, text):
    with open(os.path.join(EVID, name), "w") as f:
        f.write(text)


def finish(msg):
    print(msg)
    sys.exit(0)


def greetd_config_path():
    """The config greetd really loads: the --config of its unit (Sankasi's drop-in), else the package default."""
    m = re.search(r"--config\s+(\S+)", sh("systemctl cat greetd 2>/dev/null"))
    return m.group(1) if m else "/etc/greetd/config.toml"


def greetd_config():
    try:
        return open(greetd_config_path()).read()
    except OSError:
        return ""


def default_session_command():
    m = re.search(r"\[default_session\][^\[]*?command\s*=\s*\"([^\"]*)\"", greetd_config(), re.DOTALL)
    return m.group(1) if m else ""


def autologin_configured():
    return "[initial_session]" in greetd_config()


def login_again():
    """Back into a session: greetd's autologin (restart greetd: it runs [initial_session] again), else the password."""
    if autologin_configured():
        # greetd runs [initial_session] once per run: its runfile says it already did, so remove it before restarting
        subprocess.run(["sudo", "-n", "rm", "-f", "/run/greetd.run", "/run/greetd.run_once"], capture_output=True, timeout=30)
        subprocess.run(["sudo", "-n", "systemctl", "restart", "greetd"], capture_output=True, timeout=60)
        return "autologin"
    if PASS and greeter_up():
        type_text(PASS)
        return "password"
    return None


def cleanup_stale(keep):
    """End what the run left behind: the user's seat0 sessions other than `keep` (closing leftovers of the crashed one and any older
    one) and every greeter session (the greeter is gone once the desktop is back). The session of the ssh login has no seat: kept."""
    ended = []
    for line in sh("loginctl list-sessions --no-legend").splitlines():
        f = line.split()
        if len(f) < 4:
            continue
        sid, user, seat = f[0], f[2], f[3]
        if seat != "seat0":
            continue
        if (user == USER and sid not in keep) or (user != USER and "greeter" in sh(f"loginctl show-session {sid} -p Class")):
            subprocess.run(["sudo", "-n", "loginctl", "terminate-session", sid], capture_output=True, timeout=30)
            ended.append(sid)
    return ended


def stale_sessions():
    """Sessions of the user that are only closing (leftovers of the crashed one)."""
    out = []
    for sid in sessions():
        if "closing" in sh(f"loginctl show-session {sid} -p State"):
            out.append(sid)
    return out


def recover():
    """Leave PC3 logged in if possible."""
    if [x for x in sessions() if x not in stale_sessions()]:
        return
    for attempt in (1, 2):
        login_again()
        if wait_for(lambda: [x for x in sessions() if x not in stale_sessions()] and compositors() and os.path.exists(SOCK), 75):
            return


def save_greeter_evidence():
    """What the greeter side looked like: its processes and everything the greeter user's processes logged since the run began."""
    save_evidence("ps-greeter-user.txt", sh("ps -u _greetd -o pid,etimes,comm,args"))
    full = sh(f"sudo -n journalctl _UID=102 --since '@{int(T0)}' --no-pager -o short 2>&1")
    save_evidence("journal-greeter-user.txt", full[-60000:])
    # the lines that matter without the audio-stack noise
    keep = [l for l in full.splitlines() if re.search(r"greeter|compositor|panic|ERROR|WARN|GREETER|Wayland|wayland", l) and "wireplumber" not in l]
    save_evidence("journal-greeter-user-key-lines.txt", "\n".join(keep[-200:]))
    for pid in sh("ps -u _greetd -o pid=,comm= | awk '$2 ~ /^sankasi-greeter$|^sankasi-composi/ {print $1}'").split():
        save_evidence(f"proc-{pid}.txt", sh(f"echo wchan: $(sudo -n cat /proc/{pid}/wchan 2>&1); sudo -n ls -l /proc/{pid}/fd 2>&1 | head -40; sudo -n cat /proc/{pid}/status 2>&1 | grep -E 'State|Threads'"))


def fail(reason):
    save_greeter_evidence()
    save_evidence("greetd-journal.txt", journal(T0))
    save_evidence("loginctl.txt", sh("loginctl list-sessions --no-legend"))
    recover()
    finish(f"FAIL {ROW} {reason}; {' '.join(notes)}; evidence {EVID}")


def main():
    if os.environ.get("SC8_GREETER") != "1":
        finish(f"FAIL {ROW} SC8_GREETER=1 is required (this check crashes the compositor and ends the graphical session)")
    if not autologin_configured() and not PASS:
        finish(f"FAIL {ROW} PC3 has no autologin and PC3_PASS is not set: the check could not log back in")
    before = sessions()
    if not before:
        finish(f"FAIL {ROW} {USER} has no seat0 session to crash")
    # tell whoever watches the test machine that the compositor crashes below are on purpose (they looked like a crash loop to a14)
    try:
        with open("/tmp/pc3-notes", "a") as f:
            f.write(f"{time.strftime('%H:%M:%S')} pc1-a1 SC8 check: 3x SIGABRT to the compositor ON PURPOSE (crash-limit test), session returns via greeter and autologin, about 3 minutes\n")
    except OSError:
        pass
    pos0 = log_size()
    cmd = default_session_command()
    if "sankasi-greeter" not in cmd:
        finish(f"FAIL {ROW} greetd's default_session on PC3 is '{cmd}', not the graphical greeter (sankasi-greeter-session): "
               f"a crash would land on a text login; PC3's {greetd_config_path()} differs from the one the deb ships "
               f"(image/greetd/sankasi.toml); nothing was crashed")

    # 1-2. three crashes within the 60 s window
    for n in (1, 2, 3):
        pids = compositors()
        if not pids:
            fail(f"crash {n}: no compositor to crash")
        subprocess.run(["kill", "-ABRT", str(pids[0])], capture_output=True)
        notes.append(f"SIGABRT {n} to pid {pids[0]}")
        if n < 3:
            new = wait_for(lambda: [p for p in compositors() if p != pids[0]], 40)
            if not new:
                fail(f"after crash {n} the session script did not respawn the compositor")
            want = f"{n}/3"
            if not wait_for(lambda: re.search(r"compositor crashed \(exit \d+, " + want, log_since(pos0)), 10):
                fail(f"crash {n} was not logged as a respawn ({want}) in session.log")
    if not wait_for(lambda: "returning to greeter" in log_since(pos0), 30):
        fail("after the third crash session.log has no 'returning to greeter' line")
    notes.append("limit reached, log says returning to greeter")
    if not wait_for(lambda: all(x not in sessions() or x in stale_sessions() for x in before), 30):
        fail("the user's session did not end after the crash limit")

    # 3. the greeter, not a black screen
    if not wait_for(greeter_up, 45):
        fail("no greeter process (sankasi-greeter or agreety) after the session ended")
    notes.append("greeter running")
    # the greeter's compositor and the `sankasi-greeter` shell script run before the login form is drawn (and the greeter's own
    # SANKASI_GREETER_READY goes to the tty, not the journal): poll the screen until the form is on it
    t_greeter = time.time()
    state = sh("systemctl is-active greetd").strip()
    if state != "active":
        fail(f"greetd is '{state}', not active, after the crash limit")
    shot, why = None, ""
    ready = False
    while time.time() - t_greeter < 90:
        shot, why = greeter_screenshot(os.path.join(EVID, "greeter"))
        if shot and login_ui_visible(shot):
            ready = True
            break
        time.sleep(3.0)
    if ready:
        notes.append(f"the login form was on the greeter's screen {time.time() - t_greeter:.0f} s after the greeter process appeared")
    else:
        notes.append("no login form on the greeter's screen in 90 s")
    if shot:
        if not not_flat(shot):
            fail("the greeter's screen is one flat colour (black screen)")
        notes.append(f"greeter screenshot {shot}")
    else:
        notes.append(f"no greeter screenshot ({why})")
    if not ready:
        save_evidence("greetd-journal.txt", journal(T0))
        fail("the greeter process runs but never logged its ready line: no login form (see greeter.ppm and the greetd journal)")
    save_evidence("greetd-journal.txt", journal(T0))
    save_evidence("loginctl.txt", sh("loginctl list-sessions --no-legend"))
    save_evidence("session-log-tail.txt", log_since(pos0)[-6000:])
    save_evidence("ps.txt", sh("ps -eo pid,user,comm,args | grep -E 'greet|compositor|sankasi-run' | grep -v grep"))

    # 4. log back in (autologin through a greetd restart, or the password typed into the greeter)
    how = login_again()
    if how is None:
        fail("no way back in: no autologin and no PC3_PASS")
    new = wait_for(lambda: sorted(set(sessions()) - set(before)), 60)
    new = [x for x in (new or []) if x not in stale_sessions()]
    if not new:
        fail(f"logging back in by {how} did not start a new session")
    notes.append(f"logged back in by {how}")
    keep = set(new)
    if not wait_for(lambda: compositors() and os.path.exists(SOCK), 60):
        fail("the new session has no compositor with an inspect socket")
    bar = wait_for(lambda: "TopBar" in sh(f"python3 -I -c \"import socket;s=socket.socket(socket.AF_UNIX);s.settimeout(5);s.connect('{SOCK}');d=b''\nwhile True:\n c=s.recv(65536)\n if not c: break\n d+=c\nprint(d.decode('utf8','replace'))\""), 45)
    if not bar:
        fail("the new session's inspect report has no top bar")
    time.sleep(2.0)
    ended = cleanup_stale(keep)
    left = [x for x in sessions() if x not in keep]
    if left:
        notes.append(f"old sessions still listed after cleanup: {left}")
    else:
        notes.append(f"stale sessions ended: {ended or 'none left'}")
    finish(f"PASS {ROW} {EVID} ({'; '.join(notes)}; logged back in as session {new[0]} with compositor and top bar)")


try:
    main()
except SystemExit:
    raise
except Exception as e:  # never leave the test machine at the greeter because of a bug in the check
    recover()
    finish(f"FAIL {ROW} check error: {e!r}")
