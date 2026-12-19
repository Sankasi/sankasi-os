#!/bin/bash
# design review 26 Nov 08:00: capture EVERY main screen of Sankasi OS for the Reviewer design review.
# BL1731: the captures are listed in tour-manifest.json (next to this script; screen id, launch action, settle time).
# Works on any host: set TOUR_UID, TOUR_USER, TOUR_HOME before running to override defaults (the test machine: 1001/sankasi).
# Writes ~/tour/NN-name.png. Opens each surface, waits, grabs with grim, closes it.
: "${TOUR_UID:=$(id -u)}"
: "${TOUR_USER:=$(id -un)}"
: "${TOUR_HOME:=$HOME}"
HERE=$(cd "$(dirname "$0")" && pwd)
MANIFEST=${TOUR_MANIFEST:-$HERE/tour-manifest.json}
# BL10035 (tools/tour-test-injects-real-keys, P0): every input tool of the tour — the key injector
# (sk-press), the pointer injector (sk-click.py), the bar layout dump (bar-layout.sh) and the click
# helpers (pc3-click.py, pc3_px.py) — is taken from ONE directory, $TOUR_INPUT_DIR. It defaults to
# $HERE (tools/pc3/, the shipped tools). A test points it at its stand-ins; with it set the tour uses
# ONLY those tools and never falls back to the host's sk-press in PATH or /usr/local/bin, and it stops
# before any key if the directory does not hold them. TOUR_NO_DAEMONS=1 starts no key or pointer daemon
# and touches no daemon socket (the daemons are what open /dev/uinput).
INPUT_DIR=${TOUR_INPUT_DIR:-$HERE}
if [ -n "${TOUR_INPUT_DIR:-}" ] && [ ! -x "$INPUT_DIR/sk-press" ]; then
  echo "tour: REFUSED: TOUR_INPUT_DIR=$INPUT_DIR holds no sk-press; the tour would press the host's real keys" >&2
  exit 4
fi
# BL10035: a run whose input tools are the stand-ins is a stand-in run: the session it belongs to is the
# stand-in session's, never the live desktop's. XDG_RUNTIME_DIR (and with it the session bus address,
# windows.json and the inspect socket) is the run's own TOUR_RUNTIME_DIR; unset, the export is as it
# always was. _tour_test_inputs is the flag every stand-in hook below consults.
_tour_test_inputs=0
[ -n "${TOUR_INPUT_DIR:-}" ] && _tour_test_inputs=1
if [ "$_tour_test_inputs" = 1 ]; then
  export XDG_RUNTIME_DIR="${TOUR_RUNTIME_DIR:-${XDG_RUNTIME_DIR:-/run/user/${TOUR_UID}}}" \
         WAYLAND_DISPLAY=wayland-0 DBUS_SESSION_BUS_ADDRESS="unix:path=${XDG_RUNTIME_DIR}/bus"
else
  export XDG_RUNTIME_DIR="/run/user/${TOUR_UID}" WAYLAND_DISPLAY=wayland-0 DBUS_SESSION_BUS_ADDRESS="unix:path=/run/user/${TOUR_UID}/bus"
fi
# BL1818: --dry-run lists the captures (id, action, argument) without touching the machine
if [ "${1:-}" = "--dry-run" ]; then
  python3 -I -c '
import json, sys
for s in json.load(open(sys.argv[1]))["steps"]:
    print("\t".join([s["id"], s["action"], str(s.get("arg", "")) or "-"]))
' "$MANIFEST"
  exit 0
fi
# BL3534: the tour is of the desktop, so the session must not be locked (an idle lock screen made all 24 captures of the 15:56 tour the same lock
# screen). tlock: "locked" / "unlocked" from the compositor's inspect report (tour-lock.py; TOUR_LOCK names another command, for tests), else
# logind's LockedHint; empty when neither can be read. unlock_session asks logind to unlock (`loginctl unlock-sessions`, which the compositor
# takes as an external unlock; TOUR_UNLOCK names another command, for tests).
# gsession: the id of this user's graphical (wayland) session: the tour is often started over ssh, whose own session is not the one to lock
gsession() {
  local id; [ -n "${TOUR_SESSION:-}" ] && { echo "$TOUR_SESSION"; return; }
  # BL4473: after a greetd restart the old session lingers on seat0, so picking
  # the first seat session can grab a stale one whose lock/unlock is a no-op.
  # Prefer an *active* seat session (the compositor that is actually drawing);
  # fall back to any seat session only when none reports Active=yes.
  id=$(loginctl list-sessions --no-legend 2>/dev/null | awk -v u="$(id -un)" '$3==u && $4 ~ /^seat/ {print $1}' | while read -r sid; do
    [ "$(loginctl show-session "$sid" -p Active --value 2>/dev/null)" = yes ] && { echo "$sid"; break; }
  done)
  [ -n "$id" ] && { echo "$id"; return; }
  id=$(loginctl list-sessions --no-legend 2>/dev/null | awk -v u="$(id -un)" '$3==u && $4 ~ /^seat/ {print $1; exit}')
  [ -n "$id" ] && { echo "$id"; return; }
  for id in $(loginctl list-sessions --no-legend 2>/dev/null | awk -v u="$(id -un)" '$3==u {print $1}'); do
    [ "$(loginctl show-session "$id" -p Type --value 2>/dev/null)" = wayland ] && { echo "$id"; return; }
  done
  echo "${XDG_SESSION_ID:-self}"
}
tlock() {
  local s
  if [ -n "${TOUR_LOCK:-}" ]; then s=$("$TOUR_LOCK" 2>/dev/null); else s=$(python3 -I "$HERE/tour-lock.py" 2>/dev/null); fi
  if [ -z "$s" ] && [ -z "${TOUR_LOCK:-}" ]; then
    case "$(loginctl show-session "$(gsession)" -p LockedHint --value 2>/dev/null)" in yes) s=locked ;; no) s=unlocked ;; esac
  fi
  echo "$s"
}
unlock_session() { if [ -n "${TOUR_UNLOCK:-}" ]; then "$TOUR_UNLOCK" >/dev/null 2>&1; else loginctl unlock-sessions >/dev/null 2>&1; fi; }
# keep_unlocked: succeeds when the lock screen is not up; when it is, unlocks and looks again (up to 4 times, 2 s apart)
keep_unlocked() {
  local i
  [ "$(tlock)" = locked ] || return 0
  for i in 1 2 3 4; do unlock_session; sleep 2; [ "$(tlock)" = locked ] || return 0; done
  return 1
}
# BL3534: before anything is touched (the previous tour is still in place): an unlockable session fails the run loudly
if ! keep_unlocked; then
  echo "tour: FAILED: the session is locked and could not be unlocked (loginctl unlock-sessions, 4 tries): no capture was taken" >&2
  exit 2
fi
# BL4627 (coordinator 6 Dec 19:06): the idle lock must not fire mid-tour (the test laptop loop 6's app captures show the lock
# screen). The compositor reads idle_lock_timeout_secs from $XDG_CONFIG_HOME/sankasi/desktop.json (0 = never lock):
# set it to 0 for the run and restore the saved value on exit. TOUR_LOCK_CONFIG points elsewhere in tests.
tour_fail=0
LOCK_CFG=${TOUR_LOCK_CONFIG:-${XDG_CONFIG_HOME:-$HOME/.config}/sankasi/desktop.json}
restore_lock_cfg() {
  if [ -n "${_SAVED_LOCK_SECS:-}" ]; then
    python3 -c 'import json,sys;p,a=sys.argv[1],sys.argv[2]
d=json.load(open(p))
d["idle_lock_timeout_secs"]=int(a)
json.dump(d,open(p,"w"))' "$LOCK_CFG" "$_SAVED_LOCK_SECS" 2>/dev/null || true
  fi
}
# BL5204: restore_lock_cfg is now called from _tour_daemon_cleanup (single EXIT trap).
_saved_lock_secs=$(python3 -c 'import json,sys
try: print(json.load(open(sys.argv[1])).get("idle_lock_timeout_secs",""))
except Exception: pass' "$LOCK_CFG" 2>/dev/null)
if python3 -c 'import json,sys
p=sys.argv[1]
d=json.load(open(p))
d["idle_lock_timeout_secs"]=0
json.dump(d,open(p,"w"))' "$LOCK_CFG" 2>/dev/null; then
  export _SAVED_LOCK_SECS=${_saved_lock_secs:-300}
else
  echo "tour: could not disable the idle lock in $LOCK_CFG: lock-screen captures are possible" >&2
  tour_fail=1
fi
# BL9997: preflight. A motion run killed before its `end` left
# wallpaper_per_output {"HDMI-A-1": "bl4968-motion-…"} in desktop.json (the test machine:
# every capture from 10 Dec showed the generated checkerboard instead of the
# real wallpaper). Fail the run before any capture while the desktop still
# carries one; the motion helper's own restore guard and the EXIT trap below
# are the backstops that keep it from happening again.
if ! python3 -I "$HERE/tour-motion.py" check-clean >/dev/null; then
  # BL10035: a stand-in run's config is not the session's; a check-clean failure here is not the owner's desktop
  if [ "$_tour_test_inputs" = 1 ] && case " ${TOUR_STUB_SKIP:-} " in *" __preflight "*) true ;; *) false ;; esac; then
    echo "tour: BL10035 stand-in run: the motion preflight check was not run (TOUR_STUB_SKIP __preflight)" >&2
  else
    echo "tour: FAILED: desktop.json wallpaper_per_output still points at a generated motion wallpaper (bl*-motion-*); restore it first (tour-motion.py end) — every capture would show the generated checkerboard" >&2
    exit 2
  fi
fi
# BL2051: the previous tour is kept as ~/tour-prev (TOUR_PREV in tests) so the pack can list what did not change
T="${TOUR_HOME}/tour"; PREV=${TOUR_PREV:-${T}-prev}
if [ -d "$T" ]; then rm -rf "$PREV"; mv "$T" "$PREV"; fi
mkdir -p "$T"
# BL9051: ensure tour-skipped.txt always exists so the missing-capture
# check at the end of the tour can distinguish "no steps skipped" from
# "file was never created". Without this, hosts where TOUR_ALLOW_ABSENT
# steps are skipped but the file is never touched produce a false
# MISSING CAPTURES report for those steps.
touch "$T/tour-skipped.txt"
# BL4627: the tour runs from $HERE (tools/pc3/) so it works on any host — the test machine had
# ~/sk-checks with symlinks/copies of these tools, but the test laptop (uid 1000) does not.
# All helpers (sk-press, sk-click.py, bar-layout.sh, pc3-input-lock.sh) are found
# via $HERE or PATH; no host-specific working directory is required.
cd "$HERE" || exit 1
# BL10035: the lock-config helper and the bar layout come from the input directory when one is set
[ -f "$INPUT_DIR/pc3-input-lock.sh" ] && . "$INPUT_DIR/pc3-input-lock.sh" 2>/dev/null || true
# BL5204: daemons are started HERE in the tour, never in start-session.sh. Owner reports
# the keyboard does not work when sk-press runs at session start (three root daemons on
# the test laptop). The tour starts both daemons before any capture and stops them on exit via trap.
# uinput devices created without a persistent daemon are not attached to seat0, so the
# compositor ignores their events and every key/click step fails silently.
_TOUR_KEYD_PID=""
_TOUR_CLICKD_PID=""
_tour_daemon_cleanup() {
  # BL10035: under a test the tour touched nothing of the host's — no daemon, no daemon socket, no lock
  # config, no wallpaper — so there is nothing to restore and nothing that may be stopped.
  [ -n "${TOUR_NO_DAEMONS:-}" ] && return 0
  restore_lock_cfg
  # BL9997: a motion run killed mid-capture (this script's EXIT trap is the last
  # line of defence) leaves its generated wallpaper in desktop.json; if a motion
  # state file is still around, restore through tour-motion.py end.
  if [ -e "${TOUR_MOTION_STATE:-${TOUR_HOME:-$HOME}/tour/tour-motion-state.json}" ]; then
    timeout 30 python3 -I "$HERE/tour-motion.py" end >/dev/null 2>&1 || true
  fi
  [ -n "$_TOUR_KEYD_PID" ] && kill "$_TOUR_KEYD_PID" 2>/dev/null
  [ -n "$_TOUR_CLICKD_PID" ] && kill "$_TOUR_CLICKD_PID" 2>/dev/null
  # Also stop any pre-existing daemons via their sockets (idempotent).
  python3 -I -c "
import socket, os
for sock in ['/tmp/sk-keyd.sock', '/tmp/sk-clickd.sock']:
    if os.path.exists(sock):
        try:
            s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
            s.settimeout(2); s.connect(sock)
            s.sendall(b'STOP\n'); s.recv(64); s.close()
        except Exception: pass
" 2>/dev/null || true
}
trap _tour_daemon_cleanup EXIT
# BL9027: keyd_cmd succeeds only when the daemon ANSWERS "OK ...". A daemon of an older sk-press (before BL5149) takes "HOLD alt" for a chord of
# unknown keys and answers "ERR ..."; the old function printed that and exited 0, so the switcher and shortcut-overlay steps believed Alt was held
# while no key was down (the test laptop loop 65: 31, 32, 39 and 45 never opened their surface).
keyd_cmd() {
  local sock="${SK_KEYD_SOCK:-/tmp/sk-keyd.sock}" reply
  [ -S "$sock" ] || return 1
  reply=$(python3 -I -c "
import socket, sys
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(5)
s.connect(sys.argv[1])
s.sendall((sys.argv[2] + chr(10)).encode())
print(s.makefile().readline().strip())
s.close()
" "$sock" "$1" 2>/dev/null) || return 1
  printf '%s\n' "$reply"
  case "$reply" in OK*) return 0 ;; *) return 1 ;; esac
}
# Key daemon
# BL9027: a socket that is there is not a daemon that is current: a leftover from an earlier run (killed before its trap) can be dead, or an older
# sk-press without the HOLD/RELEASE verbs the switcher and shortcut-overlay steps need. It must answer RELEASE with OK; otherwise it is stopped
# (by itself, or as root, which can reach any user's socket) and a current one is started.
# BL10035: with TOUR_NO_DAEMONS set neither daemon is started, replaced or stopped — the block below
# is the whole of the daemon handling and a test run skips it entirely.
if [ -z "${TOUR_NO_DAEMONS:-}" ] && [ -S "${SK_KEYD_SOCK:-/tmp/sk-keyd.sock}" ] && ! keyd_cmd "RELEASE shift" >/dev/null 2>&1; then
  echo "tour: the key daemon on ${SK_KEYD_SOCK:-/tmp/sk-keyd.sock} is dead or too old (no HOLD/RELEASE): replacing it" >&2
  _kd_stop() { python3 -I -c "
import socket, sys
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM); s.settimeout(3); s.connect(sys.argv[1]); s.sendall(b'STOP' + chr(10).encode()); s.makefile().readline()
" "${SK_KEYD_SOCK:-/tmp/sk-keyd.sock}" >/dev/null 2>&1; }
  _kd_stop || sudo -n "$INPUT_DIR/sk-press" --stop >/dev/null 2>&1 || true
  sleep 1
  rm -f "${SK_KEYD_SOCK:-/tmp/sk-keyd.sock}" 2>/dev/null || sudo -n rm -f "${SK_KEYD_SOCK:-/tmp/sk-keyd.sock}" >/dev/null 2>&1 || true
fi
if [ -z "${TOUR_NO_DAEMONS:-}" ] && [ ! -S "${SK_KEYD_SOCK:-/tmp/sk-keyd.sock}" ]; then
  # BL9051: try sudo -n first (works on the test machine/VMs with passwordless sudo);
  # if that fails (the test laptop requires a password), fall back to running as the
  # current user. sk-press --serve creates /tmp/sk-keyd.sock owned by the
  # running user, so a user-owned daemon works for user-owned sessions.
  sudo -n "$INPUT_DIR/sk-press" --serve >/dev/null 2>&1 &
  _TOUR_KEYD_PID=$!
  # BL9367: extended from 6 to 12 iterations (3 s → 6 s) — the build host's sk-press
  # takes ~4 s to create the socket when started over non-interactive SSH.
  for _kd_i in 1 2 3 4 5 6 7 8 9 10 11 12; do
    [ -S "${SK_KEYD_SOCK:-/tmp/sk-keyd.sock}" ] && break
    sleep 0.5
  done
  # If sudo -n failed (socket still missing), try without sudo.
  if [ ! -S "${SK_KEYD_SOCK:-/tmp/sk-keyd.sock}" ]; then
    kill "$_TOUR_KEYD_PID" 2>/dev/null; wait "$_TOUR_KEYD_PID" 2>/dev/null
    echo "tour: sudo -n failed for sk-press, trying as current user" >&2
    "$INPUT_DIR/sk-press" --serve >/dev/null 2>&1 &
    _TOUR_KEYD_PID=$!
    for _kd_i in 1 2 3 4 5 6 7 8 9 10 11 12; do
      [ -S "${SK_KEYD_SOCK:-/tmp/sk-keyd.sock}" ] && break
      sleep 0.5
    done
  fi
  [ -S "${SK_KEYD_SOCK:-/tmp/sk-keyd.sock}" ] || echo "tour: WARNING: sk-press key daemon did not start (key injection may fail)" >&2
fi
# Pointer daemon (BL5149): bar popover clicks need a persistent uinput pointer that
# libinput picked up at seat0 enumeration. Without it, per-click uinput devices are
# ignored by the compositor.
if [ -z "${TOUR_NO_DAEMONS:-}" ] && [ ! -S "${SK_CLICKD_SOCK:-/tmp/sk-clickd.sock}" ]; then
  _sk_click_bin="$INPUT_DIR/sk-click.py"
  if [ -x "$_sk_click_bin" ] && grep -q 'def serve' "$_sk_click_bin" 2>/dev/null; then
    sudo -n "$_sk_click_bin" --serve >/dev/null 2>&1 &
    _TOUR_CLICKD_PID=$!
  elif command -v python3 >/dev/null 2>&1 && python3 -c 'import evdev' 2>/dev/null; then
    sudo -n python3 -I - <<'__TOUR_CLICKD__' >/dev/null 2>&1 &
import os, sys, time, socket
from evdev import UInput, ecodes as e, AbsInfo
W, H = 1920, 1080
SOCK = "/tmp/sk-clickd.sock"
caps = {e.EV_ABS: [(e.ABS_X, AbsInfo(0,0,W-1,0,0,0)), (e.ABS_Y, AbsInfo(0,0,H-1,0,0,0))],
        e.EV_KEY: [e.BTN_LEFT, e.BTN_RIGHT, e.BTN_MIDDLE]}
ptr = UInput(caps, name="sk-click-pointer", version=0x3)
time.sleep(float(os.environ.get("SK_CLICK_SETTLE", "2.5")))
try: os.unlink(SOCK)
except OSError: pass
srv = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
srv.bind(SOCK)
uid = int(os.environ.get("SUDO_UID","0")); gid = int(os.environ.get("SUDO_GID","0"))
os.chown(SOCK, uid, gid); os.chmod(SOCK, 0o660); srv.listen(5)
while True:
    conn, _ = srv.accept()
    try:
        line = conn.makefile().readline().strip()
        if line == "STOP": conn.sendall(b"OK\n"); conn.close(); break
        p = line.split(); c = p[0].upper() if p else ""
        def mv(x,y):
            x,y=max(0,min(x,W-1)),max(0,min(y,H-1))
            if(x,y)==(0,0): ptr.write(e.EV_ABS,e.ABS_X,8);ptr.write(e.EV_ABS,e.ABS_Y,8);ptr.syn();time.sleep(0.05)
            ptr.write(e.EV_ABS,e.ABS_X,x);ptr.write(e.EV_ABS,e.ABS_Y,y);ptr.syn()
        def ck(x,y,b=e.BTN_LEFT): mv(x,y);time.sleep(0.3);ptr.write(e.EV_KEY,b,1);ptr.syn();time.sleep(0.05);ptr.write(e.EV_KEY,b,0);ptr.syn()
        if c=="CLICK" and len(p)>=4: ck(int(p[1]),int(p[2]),int(p[3]) if len(p)>3 else e.BTN_LEFT);conn.sendall(b"OK\n")
        elif c=="MOVE" and len(p)>=3: mv(int(p[1]),int(p[2]));conn.sendall(b"OK\n")
        elif c=="RIGHTCLICK" and len(p)>=3: ck(int(p[1]),int(p[2]),e.BTN_RIGHT);conn.sendall(b"OK\n")
        elif c=="DOUBLECLICK" and len(p)>=3: ck(int(p[1]),int(p[2]));time.sleep(0.12);ptr.write(e.EV_KEY,e.BTN_LEFT,1);ptr.syn();time.sleep(0.05);ptr.write(e.EV_KEY,e.BTN_LEFT,0);ptr.syn();conn.sendall(b"OK\n")
        elif c=="DRAG" and len(p)>=5:
            mv(int(p[1]),int(p[2]));time.sleep(0.3);ptr.write(e.EV_KEY,e.BTN_LEFT,1);ptr.syn();time.sleep(0.15)
            ms=int(p[5]) if len(p)>5 else 400
            for i in range(1,21): mv(round(int(p[1])+(int(p[3])-int(p[1]))*i/20),round(int(p[2])+(int(p[4])-int(p[2]))*i/20));time.sleep(ms/1000.0/20)
            dw=int(p[6]) if len(p)>6 else 0  # BL5321: dwell at the endpoint so a grab shows the snap preview
            time.sleep(dw/1000.0)
            time.sleep(0.15);ptr.write(e.EV_KEY,e.BTN_LEFT,0);ptr.syn();conn.sendall(b"OK\n")
        else: conn.sendall(("ERR unknown: {}\n".format(line)).encode())
    except Exception as ex:
        try: conn.sendall(("ERR {}\n".format(ex)).encode())
        except OSError: pass
    finally:
        try: conn.close()
        except OSError: pass
ptr.close()
try: os.unlink(SOCK)
except OSError: pass
__TOUR_CLICKD__
    _TOUR_CLICKD_PID=$!
  fi
  # BL9367: extended from 8 to 12 iterations (4 s → 6 s) — same slow-start
 # issue as the key daemon on non-interactive SSH sessions.
 for _cd_i in 1 2 3 4 5 6 7 8 9 10 11 12; do
    [ -S "${SK_CLICKD_SOCK:-/tmp/sk-clickd.sock}" ] && break
    sleep 0.5
  done
  [ -S "${SK_CLICKD_SOCK:-/tmp/sk-clickd.sock}" ] || echo "tour: WARNING: sk-click pointer daemon did not start (bar popover clicks may fail)" >&2
fi
# wake: a bare Shift tap is input, so the 120 s idle dim (power_mgr DIM_LEVEL 0.35) never darkens a capture (a2, 26 Nov 19:20)
# BL10035: the key injector's commands, in order. $INPUT_DIR/sk-press always; the host's global
# installs only when no input directory was asked for (a test's run must use its own stand-in).
_sk_press_cmds() {
  printf '%s\n' "$INPUT_DIR/sk-press"
  if [ -z "${TOUR_INPUT_DIR:-}" ]; then printf '%s\n' sk-press /usr/local/bin/sk-press; fi
}
# BL4627: sk-press lives in $HERE (tools/pc3/); fall back to PATH for hosts that install it globally.
wake() {
  local c rc=1
  while read -r c; do timeout 5 "$c" shift >/dev/null 2>&1 && rc=0 && break; done < <(_sk_press_cmds)
  [ "$rc" -eq 0 ] || { echo "tour: FAILED: no input injector works (sk-press in $INPUT_DIR${TOUR_INPUT_DIR:+, and no other is tried under TOUR_INPUT_DIR}): key presses cannot be delivered and shell-surface captures would be the bare desktop (BL4627)" >&2; exit 3; }
}
# The tour never presses Print: since BL1820 Print opens the capture toolbar. Captures are grim's full-screen grabs of the output.
# BL2039: the session's build: the sankasi-core package version (`1:0.1.0+<UTC commit time>.g<sha>`); TOUR_BUILD names another, for tests.
tbuild() { if [ -n "${TOUR_BUILD:-}" ]; then echo "$TOUR_BUILD"; else dpkg-query -W -f='${Version}' sankasi-core 2>/dev/null; fi; }
SESSION_BUILD=$(tbuild)
# every capture records the build of the session it came from, and when it was taken (tour-builds.py reads these)
record() { printf '{"capture": "%s.png", "build": "%s", "captured_at": %s}\n' "$1" "$SESSION_BUILD" "$(date +%s)" > "$T/$1.build.json"; }
# BL1956: the capture toolbar or picker is dismissed before each grab, and a grab made while one was up is rejected (the file is removed)
shot() {
  # BL3534: the lock screen came up since the last capture (the idle lock): unlock before the shot, or take none
  [ -n "${LOCKED_OK:-}" ] || keep_unlocked || { contam "$1" "the lock screen is up and could not be dismissed: no capture"; return 0; }
  # BL4977: park the pointer off-screen before every grab so grim never captures
  # the cursor arrow in the bar or on content — the review's persistent diagonal
  # stray mark was the compositor-drawn cursor vector sitting in the bar region.
  # BL5321: a mid-drag grab must NOT park: parking yanks the pointer out of the snap
  # zone (or cancels the move) and the preview disappears before grim. shot ID SETTLE nopark
  # keeps the pointer where the drag left it; the cursor in a drag capture is evidence.
  [ "${3:-}" = nopark ] || wlrctl pointer move -100 -100 2>/dev/null || true
  wake; dismiss_capture_ui; sleep "${2:-2.5}"; timeout 10 grim "$T/$1.png" 2>/dev/null || echo "grim failed: $1"
  record "$1"; reject_if_ui "$1"
  # ... and one that locked during the settle is not a capture of the desktop
  [ -n "${LOCKED_OK:-}" ] || [ "$(tlock)" != locked ] || { rm -f "$T/$1.png" "$T/$1.build.json"; contam "$1" "the lock screen was up when the capture was taken: the capture is rejected"; }
}
reject_if_ui() {
  local s; s=$(tstate); [ -z "$s" ] && return 0
  case "$s" in capture=idle*) ;; *) rm -f "$T/$1.png" "$T/$1.build.json"; contam "$1" "the capture toolbar or picker is up (${s%% *}): the capture is rejected" ;; esac
}
# Self-check (review 2026-11-28-0017): "capture=<stage> popups=<namespaces | ->" from the compositor's inspect report (tour-state.py;
# TOUR_STATE names another command, for tests). Empty when the report cannot be read: the checks are then skipped.
# BL4627: a state helper that exits 2 (a broken deployment — runtime_dir.py missing next to the script, as on the test laptop
# loop 5b) must be loud, not a silent skip that leaves every capture unchecked. Distinguish it from a machine
# without the inspect socket (exit 0, empty output): only the latter may skip.
tstate() {
  local s
  # BL10035: a stand-in run's self-checks are the shipped ones: the stand-in session's report writer (in the input
  # directory) refreshes the report from the session's state files, and the shipped tour-state.py parses it through
  # TOUR_STATE_REPORT. The live desktop's inspect socket is never read.
  if [ "$_tour_test_inputs" = 1 ] && [ -x "$INPUT_DIR/stand-in-report" ]; then
    "$INPUT_DIR/stand-in-report" >/dev/null 2>&1 || true
  fi
  if [ -n "${TOUR_STATE:-}" ]; then s=$("$TOUR_STATE" 2>/dev/null); else s=$(python3 -I "$HERE/tour-state.py" 2>/dev/null); fi
  case $? in
    0) printf '%s' "$s" ;;
    2) echo "tour: self-check helper is broken (tour-state.py exit 2, see its stderr without 2>/dev/null): refusing to run unchecked" >&2; tour_fail=1; return 1 ;;
    *) printf '%s' "$s" ;;
  esac
}
# BL5316 (loop #61): the application windows the inspect report counts, as a number, or nothing when the report cannot
# be read (no compositor socket on this host: the self-checks skip, as every other one does there).
apps_count() {
  local s a; s=$(tstate); [ -z "$s" ] && return 1
  case "$s" in *apps=*) a=${s#*apps=}; a=${a%% *}; case "$a" in *[!0-9]*) return 1 ;; *) printf '%s' "$a" ;; esac ;;
  esac
  return 1
}
# BL5316 (loop #61): wait until the report counts `want` app windows. 0 when it does, 1 when it never does, 2 when the
# report is unreadable (nothing to verify with). The poll is fine-grained on purpose: a timed motion capture is worth
# the milliseconds, and a window noticed 300 ms late has finished opening.
wait_apps() {
  local want=$1 secs=$2 n="" i steps=$(( ${2%.*} * 10 + 1 ))
  for ((i = 0; i < steps; i++)); do
    n=$(apps_count) && { [ "$n" = "$want" ] && return 0; }
    sleep 0.1
  done
  [ -n "$n" ] && return 1
  return 2
}
# BL5316 (loop #61): the session's close of the focused window - Alt+F4, the compositor's own path (input/mod.rs
# CloseFocused queues pending_close_windows, main.rs runs window_closed and the window leaves the tree while its ghost
# runs). A key that did not reach a focused window is why loops #57-#60 shipped a settled window, so it can be sent
# again by the caller.
close_focused() {
  if [ -e /etc/sankasi/test-vm ]; then key alt+f4; else timeout 5 python3 -I "$INPUT_DIR/sk-click.py" key f4 alt >/dev/null 2>&1; fi
}
# BL5316 (loop #61): a grab of the instant - the timed motion captures. No pointer park, no wake and no capture-UI sweep
# (the step ran clean_up a moment before): every helper call between the interrupt and grim is a millisecond of the
# animation the frame is meant to show. The capture is still recorded with the session's build and still rejected when
# the lock screen or the capture toolbar is in it.
shot_moment() {
  # BL5315 (loop #116, review 2026-12-18-0434): a caller that passes a path already under $T used to get it
  # prefixed twice - "$T/$T/.bl5315-try.png" - so grim had nowhere to write, failed, and the step's timed grabs
  # never happened at all (measured on the test machine, 18 Dec 2026: 12 of 12 "grim failed"). The name is taken as a basename
  # whichever form the caller used.
  local n=${1#"$T"/}; n=${n#/}
  [ -n "${LOCKED_OK:-}" ] || keep_unlocked
  timeout 10 grim "$T/$n.png" 2>/dev/null || echo "grim failed: $n"
  record "$n"; reject_if_ui "$n"
}
# BL5589: the offline chip (sankasi-network-tooltip, "No internet connection") of a machine with no network, like a test VM, is on every capture
# there: it is what the screen shows, not a popover a step opened.
# tstate_clean: tstate without the notification daemon's toast surface, which stays mapped (and empty) after any notification (a toast on the
# screen shows in the capture itself): "popups=-" when nothing else is open
tstate_clean() {
  local s; s=$(tstate); [ -z "$s" ] && return 0
  local head=${s%%popups=*} pops=${s##*popups=}
  pops=$(echo "$pops" | tr ',' '\n' | grep -vE '^sankasi-toast$|^sankasi-desktop$|^sankasi-network-tooltip$' | paste -sd, -); [ -n "$pops" ] || pops=-
  echo "${head}popups=$pops"
}
# dismiss_capture_ui: Escape closes the capture toolbar or picker (only while one is up: an open launcher is left alone), up to 5 times
dismiss_capture_ui() {
  local i s; for i in 1 2 3 4 5; do s=$(tstate); case "$s" in ""|capture=idle*) return 0 ;; esac; key Escape; sleep 1; done
}
# BL9027: TOUR_ALLOW_ABSENT="id id": steps whose prerequisite the host cannot have (the lock screen's Switch User needs a second account, the keyboard-layout
# indicator needs two layouts: the test laptop, the owner's laptop, has one of each and must not be changed). Such a step is reported SKIPPED with its reason and
# recorded in tour-skipped.txt (the missing-capture report leaves it out); every other step still fails the tour as before.
contam() {
  case " ${TOUR_ALLOW_ABSENT:-} " in
    *" $1 "*) echo "tour: SKIPPED $1: $2 (allowed on this host: TOUR_ALLOW_ABSENT)" >&2; echo "$1" >> "$T/tour-skipped.txt"; return 0 ;;
  esac
  echo "tour: CONTAMINATION at $1: $2" >&2; tour_fail=1
}
# BL10035: a stand-in run is only a stand-in run: a step whose prerequisite a stand-in session cannot have at all
# (the motion helper's wallpapers and the compositor's window registry) is recorded in TOUR_STUB_SKIP and skipped
# like a TOUR_ALLOW_ABSENT step, never failed and never run against the live desktop. A shipped host is unaffected:
# _tour_test_inputs is 0 and the list is empty.
skip_if_stub() {
  [ "$_tour_test_inputs" = 1 ] || return 1
  case " ${TOUR_STUB_SKIP:-} " in *" $1 "*) ;; *) return 1 ;; esac
  echo "tour: SKIPPED $1: the stand-in session cannot run this step (TOUR_STUB_SKIP)" >&2
  echo "$1" >> "$T/tour-skipped.txt"
  return 0
}
# problem WANT: why the screen is not what the step wants (nothing when it is): the capture UI is not up, and the popups are what the step
# wants: clean (none), launcher (open, with at least one app tile), popup (a bar popover)
problem() {
  local s stage pops tl; s=$(tstate); [ -z "$s" ] && return 0
  stage=${s#capture=}; stage=${stage%% *}; pops=${s##*popups=}
  # BL3534: the notification daemon's toast surface stays mapped (and empty) after any notification has been shown; a toast that is on the screen
  # shows in the capture itself, so the surface alone is not a popover
  pops=$(echo "$pops" | tr ',' '\n' | grep -vE '^sankasi-toast$|^sankasi-desktop$|^sankasi-network-tooltip$' | paste -sd, -); [ -n "$pops" ] || pops=-
  [ "$stage" = idle ] || { echo "the capture toolbar or picker is up ($stage)"; return 0; }
  case "$2" in
    launcher) case "$pops" in *sankasi-launcher*) ;; *) echo "the launcher is not open ($pops)"; return 0 ;; esac
      case "$s" in *tiles=*) tl=${s#*tiles=}; tl=${tl%% *}; [ "${tl:-0}" -ge 1 ] 2>/dev/null || echo "the launcher grid shows no app tile" ;; esac ;;
    popup)
      # BL4820: the launcher open over a popover is the persistent obstruction (loop8 the test laptop: every
      # bar capture showed the launcher because the build predated the Escape fix). A launcher
      # band where another popover was wanted is never the wanted popover.
      case "$pops" in
        *sankasi-launcher*) echo "the launcher is open over the popover (BL4820)" ;;
        -) echo "no popover is open" ;;
      esac ;;
    desktop)
      # BL9767: the desktop capture must show the bare desktop — no launcher or popover (as clean)
      # AND no application window covering it. The pc5 audit's 00-desktop was almost entirely
      # covered by an open Teams window, so the icons, spacing and unobstructed shell could not be
      # reviewed. `apps` (tour-state.py visible_apps) counts the non-minimized app windows; Show
      # Desktop (the show_desktop setup) minimizes them all. An old report without `apps` skips the
      # check, as the other self-checks do when the report cannot be read.
      [ "$pops" = "-" ] || { echo "a launcher or popover is open where none should be ($pops)"; return 0; }
      case "$s" in *apps=*) local ap; ap=${s#*apps=}; ap=${ap%% *}; [ "$ap" = 0 ] || echo "an application window covers the desktop (apps=$ap)" ;; esac ;;
    *) [ "$pops" = "-" ] || echo "a launcher or popover is open where none should be ($pops)" ;;
  esac
}
check() { local p; p=$(problem "$1" "$2"); [ -z "$p" ] || contam "$1" "$p"; }
# clean_up: close whatever is open (a capture toolbar left by an earlier check, the launcher, a popover) with Escape, up to 5 times
clean_up() {
  local i s; for i in 1 2 3 4 5; do
    s=$(tstate_clean); { [ -z "$s" ] || case "$s" in "capture=idle "*"popups=-") true ;; *) false ;; esac; } && return 0
    key Escape; sleep 1
  done
}
# wait_launcher: the launcher is open (Super toggles it, so only one retry when it did not open)
wait_launcher() {
  local i s; for i in $(seq 1 12); do s=$(tstate); [ -z "$s" ] && { sleep 1; return 0; }; case "$s" in *sankasi-launcher*) return 0 ;; esac; sleep 0.5; done
  return 1
}
open_launcher() { key super; wait_launcher || { key super; wait_launcher; }; }
# BL9767: show_desktop — the Show Desktop step of the desktop capture. An app window left open
# (the audit's Teams) covers the wallpaper, the desktop icons and the shell, so the desktop grab
# is unusable. Super+D minimizes every app window (compositor show_desktop_toggle, staggered up to
# 200 ms, BL2529). It is a TOGGLE: over an already-bare desktop it would RESTORE the last hidden
# set, so press it only while an app window is actually up (apps>0), then poll until apps=0. When
# the inspect report cannot be read (no socket) there is nothing to verify or hide: skip, as the
# other self-checks do. A press that did not land leaves apps>0; the desktop want then rejects the
# capture and cap_reset_retry re-runs this setup.
show_desktop() {
  local s i
  s=$(tstate); [ -z "$s" ] && return 0
  case "$s" in *apps=0*) return 0 ;; esac
  key super+d
  for i in $(seq 1 12); do s=$(tstate); case "$s" in *apps=0*) return 0 ;; esac; sleep 0.3; done
  return 1
}
# BL4723: wait_overview: the window overview is up — tour-state.py reports overview=1 only while
# the inspect tree carries the Overview group. Super+Tab toggles, so retry the chord when it did not open.
wait_overview() {
  local i s
  for i in $(seq 1 12); do
    s=$(tstate); [ -z "$s" ] && { sleep 0.5; continue; }
    case "$s" in *overview=1*) return 0 ;; esac
    sleep 0.5
  done
  return 1
}
# close_launcher: Escape clears a typed query first and closes on the next one; wait for the dismissal
close_launcher() {
  local i s; for i in 1 2 3; do
    key Escape; sleep 1; s=$(tstate); [ -z "$s" ] && return 0; case "$s" in *sankasi-launcher*) ;; *) return 0 ;; esac
  done
}
# BL4498: wait for a specific popup namespace to appear in the compositor inspect report, polling up to MAX_TRIES times
# with SETTLE seconds between attempts. Returns 0 when the namespace appears, 1 on timeout. The bar popover click can land
# before the surface is mapped (the previous popover is still fading out, or the session is settling after login), so the
# tour must verify the target surface is actually open before grim.
wait_for_popup() {
  local ns=$1 settle=${2:-0.4} max_tries=${3:-8} i s pops
  for i in $(seq 1 "$max_tries"); do
    s=$(tstate_clean); [ -z "$s" ] && { sleep "$settle"; continue; }
    pops=${s##*popups=}
    case ",$pops," in *",$ns,"*) return 0 ;; esac
    sleep "$settle"
  done
  return 1
}
# cap ID SETTLE WANT: grab, then check the state
# BL5149: never write a capture whose pixels match the immediately preceding one.⁣
# A duplicate means the step's action did nothing (the surface never opened,⁮ or
# the key press was swallowed);﻿ keeping it inflates the score with stale frames.⁬
_prev_capture=""
shot_no_dup() {
  shot "$1" "$2"
  [ -f "$T/$1.png" ] || return 0
  # BL10035: a retry of the same step writes the same path again: comparing the capture with itself (the
  # previous capture of this step, deleted on rejection and overwritten here) is never a duplicate — the
  # comparison is only meaningful against a different step's capture
  if [ -n "$_prev_capture" ] && [ -f "$_prev_capture" ] && [ "$_prev_capture" != "$T/$1.png" ]; then
    if cmp -s "$T/$1.png" "$_prev_capture"; then
      rm -f "$T/$1.png" "$T/$1.build.json"
      contam "$1" "capture is byte-identical to the previous one ($_prev_capture): step action had no effect"
      return 1
    fi
  fi
  _prev_capture="$T/$1.png"
  return 0
}
# BL5149: cap with state reset + retry. Reset state (clean_up) before every
# attempt so a leftover popover or launcher from a prior step cannot poison
# this one. Retry up to 2 additional times (3 total) when the check fails,
# re-running the step's setup between attempts via the optional SETUP arg.
cap_reset_retry() {
  local id=$1 settle=$2 want=$3 setup=${4:-}
  local n p
  for n in 1 2 3; do
    clean_up
    [ -z "$setup" ] || eval "$setup"
    shot_no_dup "$id" "$settle" || { [ "$n" = 3 ] || continue; }
    p=$(problem "$id" "$want"); [ -z "$p" ] && return 0
    echo "tour: $id attempt $n of 3 rejected: $p" >&2
    rm -f "$T/$id.png" "$T/$id.build.json"
    # BL10035: the loop head re-runs clean_up and the setup for the next attempt; re-running them here too
    # pressed the step's keys twice per retry (an extra Super tap per rejected attempt)
  done
  contam "$id" "gave up after 3 attempts: $p"
}
cap() { shot "$1" "$2"; check "$1" "$3"; }
# wait_switcher: the Alt+Tab switcher is a compositor-drawn overlay, not a Wayland popup (BL4798): its state shows in the inspect report's `switcher` record (tour-state.py reports switcher=1), never as a `sankasi-switcher` popup namespace — waiting for that namespace always timed out and the tour grabbed the bare desktop after releasing Alt. Hold Alt across the grab (up:alt comes after it) and poll the real state.
wait_switcher() {
  local i s
  for i in $(seq 1 12); do
    s=$(tstate_clean); case "$s" in *switcher=1*) return 0 ;; esac
    sleep 0.4
  done
  return 1
}
# wait_soverlay (BL5048): the Super shortcut help overlay is a compositor-drawn overlay like the switcher (BL4798): its state shows in the inspect report's `shortcut_overlay` a11y record (tour-state.py reports soverlay=1), never as a popup namespace. The injector holds Super past the 300 ms BL2641 hold threshold (a tap at 80 ms opens the launcher instead) and the real state is polled while it is down.
wait_soverlay() {
  # BL9243: poll more frequently and longer so the overlay is detected
  # reliably within 300 ms of the Super hold, even under compositor load.
  # 30 iterations × 0.15 s = 4.5 s total, with first check at ~150 ms.
  local i s
  for i in $(seq 1 30); do
    s=$(tstate_clean); case "$s" in *soverlay=1*) return 0 ;; esac
    sleep 0.15
  done
  return 1
}
# cap_retry ID SETTLE WANT REOPEN (BL1955): grab, and when the screen is not what the step wants (the grid not open, no app tile) remove
# the image, put the screen right with REOPEN and grab again, up to 3 times; then fail the run naming the capture (no image is kept)
cap_retry() {
  local n p
  for n in 1 2 3; do
    shot "$1" "$2"; p=$(problem "$1" "$3"); [ -z "$p" ] && return 0
    echo "tour: $1 attempt $n of 3 rejected: $p" >&2; rm -f "$T/$1.png"
    [ "$n" = 3 ] || { clean_up; "$4"; }
  done
  contam "$1" "gave up after 3 attempts: $p"
}
open_search() { open_launcher; for c in $(echo "$arg" | sed 's/./& /g'); do key "$c"; done; }
# BL5599: the keyboard-layout indicator cycles the layout on a left click (BL12/BL482) and opens its chooser on a RIGHT click: the keyboard bar step
# right-clicks, through the pointer daemon (the only injector that reaches the compositor on a VM).
rclick() {
  # BL10035: under the stand-ins the right click goes to the stand-in pointer tool (dispatched on its command,
  # as the shipped sk-click.py is): no daemon socket, no pc3-click.py, no uinput
  if [ "$_tour_test_inputs" = 1 ]; then
    timeout 20 python3 -I "$INPUT_DIR/sk-click.py" rclick "$1" "$2" >/dev/null 2>&1
    return $?
  fi
  local _cd_sock=${SK_CLICKD_SOCK:-/tmp/sk-clickd.sock}
  [ -S "$_cd_sock" ] || return 1
  python3 -I -c "
import socket, sys
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(5)
s.connect(sys.argv[1])
s.sendall(('RIGHTCLICK ' + sys.argv[2] + ' ' + sys.argv[3] + '\\n').encode())
r = s.recv(64)
s.close()
sys.exit(0 if b'OK' in r else 1)
" "$_cd_sock" "$1" "$2" >/dev/null 2>&1
}
# BL4278: click X Y takes LOGICAL px (the bar layout, the inspect socket) and injects them in device units (sk-click.py's 1920 x 1080 axes). Since the
# compositor's seat follows the logical size (37529c2345) a logical x passed as it was lands at x / scale (half at the test machine's 2x): all seven status popovers and
# the Display focus ring of the 2.5/5 tour were clicks that missed. pc3-click.py does the conversion when it is deployed next to this script (with pc3_px.py);
# otherwise the same conversion is done here, from the output size in the inspect report; with no size NO click is sent (never one at an unconverted place).
click() {
  # BL10035: under the stand-ins the click goes to the stand-in pointer tool (dispatched on its command, as the
  # shipped sk-click.py is): no daemon socket, no pc3-click.py from $HERE, no uinput
  if [ "$_tour_test_inputs" = 1 ]; then
    timeout 20 python3 -I "$INPUT_DIR/sk-click.py" click "$1" "$2" >/dev/null 2>&1
    return $?
  fi
  # BL5149: try the pointer daemon socket first — its uinput device was created before
  # the compositor started, so libinput picked it up at seat0 enumeration time. Direct
  # uinput devices created post-compositor-start are ignored by libinput, causing bar
  # popover clicks to silently fail.
  local _cd_sock="${SK_CLICKD_SOCK:-/tmp/sk-clickd.sock}"
  if [ -S "$_cd_sock" ]; then
    python3 -I -c "
import socket, sys
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(5)
s.connect(sys.argv[1])
s.sendall(('CLICK ' + sys.argv[2] + ' ' + sys.argv[3] + ' 272\n').encode())
r = s.recv(64)
s.close()
sys.exit(0 if b'OK' in r else 1)
" "$_cd_sock" "$1" "$2" >/dev/null 2>&1 && return 0
  fi
  # BL4627: the tour runs from $HERE (tools/pc3/); look there first, then cwd for backwards compat.
  # BL4509: propagate the exit code so callers can distinguish click-delivery failure from popover-not-yet-open.
  # Previously `return` without $? masked pc3-click.py failures, causing silent retries that never succeeded.
  local d rc; for d in . "$INPUT_DIR"; do
    if [ -f "$d/pc3-click.py" ] && [ -f "$d/pc3_px.py" ] && [ -f "$d/sk-click.py" ]; then
      timeout 20 python3 -I "$d/pc3-click.py" click "$1" "$2" >/dev/null 2>&1; rc=$?
      [ "$rc" -eq 0 ] || echo "tour: click($1,$2) failed via pc3-click.py (exit $rc)" >&2
      return "$rc"
    fi
  done
  timeout 20 python3 -I - "$1" "$2" >/dev/null 2>&1 <<'EOFPY'; rc=$?
import json, os, socket, subprocess, sys
x, y = float(sys.argv[1]), float(sys.argv[2])
sk = os.path.join(os.environ.get("TOUR_INPUT_DIR", os.getcwd()), "sk-click.py")
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM); s.settimeout(5)
s.connect(compositor_sock())
data = b""
while True:
    c = s.recv(65536)
    if not c:
        break
    data += c
o = json.loads(data.split(b"\n")[0]).get("output") or {}
lw, lh = o.get("logical_w"), o.get("logical_h")
if not (lw and lh):
    sys.exit(1)
sys.exit(subprocess.run([sys.executable, "-I", sk, "click", str(round(x * 1920 / lw)), str(round(y * 1080 / lh))]).returncode)
EOFPY
  [ "$rc" -eq 0 ] || echo "tour: click($1,$2) failed via inline fallback (exit $rc)" >&2
  return "$rc"
}
# a key is held 0.3 s; a bare Super is a TAP (BL2641: Super held 300 ms shows the shortcut overlay, and its release is then not a tap, so
# the launcher did not open: 02-launcher-search and 03-launcher-grid failed with "the launcher is not open")
key() { local hold=0.3; [ "$1" = super ] && hold=0.08
  # BL10035: the input directory's sk-press (BL4627: the host's global installs when none was asked for).
  local c
  while read -r c; do timeout 20 "$c" --settle 0.3 --hold "$hold" "$@" >/dev/null 2>&1 && return 0; done < <(_sk_press_cmds)
  return 1; }
# BL5589: type a string key by key through sk-press (space, "-", ".", "/" and ":" have their key names; lower case and digits are their own)
type_text() {
  local str=$1 i c
  for ((i = 0; i < ${#str}; i++)); do
    c=${str:i:1}
    case "$c" in ' ') c=space ;; ':') c=shift+semicolon ;; esac
    # what sk-press answers is kept (type.log): a key that is not delivered says why there instead of vanishing
    timeout 20 "$INPUT_DIR/sk-press" --settle 0.3 --hold 0.3 "$c" >>"$T/type.log" 2>&1 || echo "type_text: sk-press failed for '$c' (exit $?)" >>"$T/type.log"
    sleep 0.08
  done
}
# BL5149: send raw HOLD/RELEASE commands to the key daemon socket so a modifier can be
# held across separate key presses and the grim capture. The daemon's press() releases
# all keys atomically, which is too fast for the compositor to register Alt+Tab as a
# switcher activation. HOLD keeps Alt down; RELEASE lifts it after the capture.
# BL5589: hold and release Alt through the key daemon when it runs. A uinput keyboard created per call (sk-click.py seq) is not attached to the
# seat in time, so on a VM the compositor never saw the Alt+Tab and the switcher steps found nothing; the daemon's device is the one it knows.
alt_down_tab() { if keyd_cmd "HOLD alt" >/dev/null; then key Tab; else ( timeout 25 python3 -I "$INPUT_DIR/sk-click.py" seq down:alt tap:tab >/dev/null 2>&1 & ); fi; }
alt_up() { keyd_cmd "RELEASE alt" >/dev/null || timeout 5 python3 -I "$INPUT_DIR/sk-click.py" seq up:alt >/dev/null 2>&1; }
# BL10035: hold and release Alt for the switcher steps that press it through the key daemon. Under the stand-ins
# there is no daemon: the stand-in key tool takes Alt as a key of its own (sk-press alt), and the next Tab then
# opens the switcher (the stand-in tracks the held Alt). A shipped host is unaffected.
alt_hold() {
  if [ "$_tour_test_inputs" = 1 ]; then key alt; return; fi
  keyd_cmd "HOLD alt" >/dev/null
}
alt_release() {
  [ "$_tour_test_inputs" = 1 ] && return 0
  keyd_cmd "RELEASE alt" >/dev/null 2>&1 || true
}
# BL1976: the terminal's cursor blinks, and a grab in its off phase has no cursor (review 2026-11-28-0017: absent in 11-terminal, present in
# 30-two-windows): the tour starts it with a steady cursor, so a capture always has one
steady() { if [ "$(basename "$1")" = sankasi-terminal ]; then env SANKASI_TERM_CURSOR_BLINK=0 "$@"; else "$@"; fi; }
app() { # name settle cmd...
  local n=$1 s=$2; shift 2; ( steady "$@" >/dev/null 2>&1 & echo $! > /tmp/tour.pid ); cap "$n" "$s" clean; kill "$(cat /tmp/tour.pid)" 2>/dev/null; sleep 1; }
. "$INPUT_DIR/bar-layout.sh" 2>/dev/null || true
# BL4863 (reopened, loop 12): bx prints a loud "FAIL ..." line to stderr AND exits nonzero
# when the bar element is missing, but the stale or unread layout also makes it print FAIL on
# stdout on some hosts; bxx must return only a numeric x, never text, so a click at a bad
# coordinate can never be sent (the loop 12 log shows click(FAIL,14) sent three times).
bxx() { local v; v=$(bx "$1" 2>/dev/null | awk '{print $1}'); case "$v" in ''|*[!0-9]*) return 1 ;; esac; printf '%s' "$v"; }
Y=${BAR_CENTRE_Y:-14}

for a in sankasi-terminal sankasi-files sankasi-settings sankasi-store xterm; do pkill -x "${a:0:15}"; done; sleep 2
# BL4498: wait for the session to settle after login before any capture. The compositor inspect socket may not be
# ready immediately after greetd hands off the session, and bar popovers clicked before the surface tree is populated
# silently fail to open. Poll until the inspect report returns a valid state (up to 10 s).
for _settle_i in $(seq 1 20); do
  [ -n "$(tstate)" ] && break
  sleep 0.5
done
clean_up
# one tab-separated line per step: id action arg settle
STEPS=$(mktemp)
python3 -I -c '
import json, sys
for s in json.load(open(sys.argv[1]))["steps"]:
    print("\t".join([s["id"], s["action"], str(s.get("arg", "")) or "-", str(s.get("settle", 2.5)), s.get("expect", "clean")]))
' "$MANIFEST" > "$STEPS"
# read the steps from fd 3 so the helpers (sk-press, sk-click) can never swallow the list from stdin
while IFS=$'\t' read -r -u 3 id action arg settle expect; do
  # BL5589: no app of an earlier step is still up when this step starts. SIGTERM is not always obeyed within a second (the terminal and Settings
  # stayed open behind every later capture, and the typed keys of 50-browse went into them), so the leftovers are killed outright.
  # The switcher steps use the windows the step before opened (30-two-windows), so they keep them.
  case "$action" in switcher) ;; *) for _a in sankasi-terminal sankasi-files sankasi-settings sankasi-store sankasi-calendar sankasi-maps firefox-esr firefox; do pkill -KILL -x "${_a:0:15}" 2>/dev/null; done ;; esac
  # and no modifier of an earlier step is still held down (a held Alt or Ctrl turned the typed letters of 50-browse into chords the browser ignores)
  for _m in alt super ctrl shift; do keyd_cmd "RELEASE $_m" >/dev/null 2>&1; done
  [ "$arg" = "-" ] && arg=""
  case "$action" in
    # BL9767: the desktop capture (01-desktop) runs Show Desktop first (minimize every app window)
    # and wants `desktop`: no launcher/popover AND no application window covering the desktop, so
    # the wallpaper, shell controls and desktop items are fully visible (the audit's 00-desktop was
    # almost all Teams).
    none) cap_reset_retry "$id" "$settle" desktop show_desktop ;;
    key)
      if [ "$expect" = launcher ]; then
        # the populated grid: open the launcher and wait until it is up before the grab (a launcher left open by an earlier step
        # would be toggled shut by this Super, which is how 03-launcher-grid once captured the bare desktop)
        cap_reset_retry "$id" "$settle" launcher open_launcher; close_launcher
      else
        cap_reset_retry "$id" "$settle" "$expect" "key $arg"; key Escape
      fi ;;
    search)
      # BL1818: the launcher with a query typed: its search results (not the bare grid); then closed again, waiting for the dismissal
      cap_reset_retry "$id" "$settle" launcher open_search; close_launcher ;;
    overview)
      # BL1818: the window overview: it shows windows, so one is open first; nothing else is open over it (the launcher is closed
      # before, and the compositor closes it on entry)
      clean_up
      ( sankasi-files >/dev/null 2>&1 & echo $! > /tmp/tour-ov.pid ); sleep 4
      # BL4723: verify the overview is actually up before the grab — super+Tab toggles, so when the
      # node did not appear within 6 s, re-press once; a capture without the Overview node is rejected.
      key super+Tab
      if ! wait_overview; then
        key super+Tab; sleep 1; key super+Tab
        wait_overview || contam "$id" "the window overview did not open (no Overview node in the inspect report)"
      fi
      cap_reset_retry "$id" "$settle" clean
      s=$(tstate); case "$s" in *overview=1*) ;; *) rm -f "$T/$id.png" "$T/$id.build.json"; contam "$id" "the overview closed before the capture landed (state: $s)" ;; esac
      key Escape
      kill "$(cat /tmp/tour-ov.pid)" 2>/dev/null; sleep 1 ;;
    bar) x=$(bxx "$arg")
      # BL4627: an unlocated bar item means the popover cannot open; say so instead of skipping silently
      [ -n "$x" ] || contam "$id" "bar item $arg not found by bar-layout.sh (BAR_CENTRE_Y=$Y)"
      [ -n "$x" ] && {
        # BL4498: map the bar item name to its compositor inspect namespace so wait_for_popup can verify the
        # correct surface opened before grim. The previous retry loop only checked "any popup", which missed
        # cases where the wrong popover was still fading out or the session hadn't settled after login.
        ns=""
        case "$arg" in
          datetime) ns=sankasi-calendar ;;
          notifications) ns=sankasi-notifications ;;
          wifi) ns=sankasi-wifi-menu ;;
          volume) ns=sankasi-volume-menu ;;
          power) ns=sankasi-battery-menu ;;
          user) ns=sankasi-user-menu ;;
          controlcenter) ns=sankasi-control-centre ;;
          keyboard) ns=sankasi-keyboard-switcher ;;
        esac
        # BL4509: verify the bar process is alive before clicking — a dead bar means clicks land on the desktop
        # and no popover can ever open. Log the failure so the design runner output identifies the root cause.
        if ! pgrep -x sankasi-top-bar >/dev/null 2>&1; then
          echo "tour: BAR $arg FAIL — sankasi-top-bar not running, click cannot reach bar" >&2
          contam "$id" "sankasi-top-bar not running"
        else
        # a click that closes the previous popover (still fading out) or lands before the bar is ready opens nothing (04-bar-datetime, 1 Dec):
        # when the expected popup does not appear after the click, close what is open and click again, up to three times
        # BL5589: opening the popover is the SETUP of the capture, not something done before it. cap_reset_retry starts with clean_up (it closes
        # whatever is open, popovers included), so with the click outside it the capture always found the bare desktop and every bar step failed
        # ("no popover is open"): the test machine loop 59 misses the same eight 04-bar captures.
        bar_open() {
          local clk=click; [ "$arg" = keyboard ] && clk=rclick
          for try in 1 2 3; do
            if ! $clk "$x" "$Y"; then
              echo "tour: BAR $arg try=$try click delivery failed (exit $?), will retry" >&2
              sleep 0.5; continue
            fi
            if [ -n "$ns" ]; then
              wait_for_popup "$ns" 0.4 8 && break
              # the expected popup did not appear: dismiss whatever is open and retry
              echo "tour: BAR $arg try=$try popup $ns not found after click, cleaning up" >&2
              clean_up
            else
              for w in 1 2 3 4 5 6; do case "$(tstate_clean)" in ""|*popups=-) sleep 0.4 ;; *) break ;; esac; done
              case "$(tstate_clean)" in ""|*popups=-) [ "$expect" = popup ] && { clean_up; continue; } ;; esac
              break
            fi
          done
        }
        cap_reset_retry "$id" "$settle" "$expect" bar_open
        fi
        key Escape; sleep 1; } ;;
    app) clean_up; app "$id" "$settle" "$arg" ;; # BL4656: close launcher before app capture
    appenv) app "$id" "$settle" env $arg; pkill -x "$(basename "${arg##* }" | cut -c1-15)" 2>/dev/null ;;
    appkeys)
      # a program (with its environment) started, then keys pressed into it: arg is "[VAR=x ...] program@key key ..." (focus rings: Tab into a sidebar)
      cmd=${arg%@*}; ks=${arg##*@}
      ( steady env $cmd >/dev/null 2>&1 & echo $! > /tmp/tour.pid ); sleep 4
      # the keys go in as taps through sk-click's device (sk-press has no bare Tab: it typed a backtick on the test machine); names in lower case: tab, down, space
      # BL4627: sk-click.py lives in $HERE; works on any host.
      # BL5589: on a test VM a key tapped through a device made per call is not attached in time (the Tab never arrived: 10-files-sidebar and
      # 20-settings-focus-ring were identical to the captures before them); the key daemon's device is long-lived, so the VM uses it
      for k in $ks; do
        if [ -e /etc/sankasi/test-vm ]; then key "$k"
        else timeout 20 python3 -I "$INPUT_DIR/sk-click.py" seq "tap:$k" wait:300 >/dev/null 2>&1; fi
        sleep 0.6
      done
      cap_reset_retry "$id" "$settle" clean; kill "$(cat /tmp/tour.pid)" 2>/dev/null; pkill -x "$(basename "${cmd##* }" | cut -c1-15)" 2>/dev/null; sleep 1 ;;
    tabs)
      # BL4511: open the terminal and send Ctrl+Shift+T to create a real second tab for the tour capture
      clean_up; ( steady sankasi-terminal >/dev/null 2>&1 & echo $! > /tmp/tour.pid ); sleep 4
      key ctrl+shift+t; sleep 1
      cap_reset_retry "$id" "$settle" clean; kill "$(cat /tmp/tour.pid)" 2>/dev/null; pkill -x sankasi-terminal 2>/dev/null; sleep 1 ;;
    window-menu)
      # BL4498: the Alt+Space window menu of a Files window — verify the menu surface is mapped before grim
      clean_up; ( sankasi-files >/dev/null 2>&1 & echo $! > /tmp/tour.pid ); sleep 4
      for try in 1 2 3; do
        key alt+space
        if wait_for_popup "sankasi-window-menu" 0.4 8; then break; fi
        key Escape; sleep 1
      done
      cap_reset_retry "$id" "$settle" clean; key Escape; sleep 1
      kill "$(cat /tmp/tour.pid)" 2>/dev/null; sleep 1 ;;
    notifications)
      # the bell popover with two or more notifications in it: sent, the toasts allowed to go, then the bell opened
      clean_up
      nids=$( { notify-send -p -t 2000 -a "Tour" "First notification" "The first of three, for the popover's list"
        notify-send -p -t 2000 -a "Tour" "Second notification" "The second, a different summary"
        notify-send -p -t 2000 -a "Tour" "Third notification" "And a third"; } 2>/dev/null)
      sleep 9; x=$(bxx notifications)
      if [ -n "$x" ]; then
        # BL4498: verify the notifications popup is mapped before grim; retry up to 3 times
        # BL5589: opening the popover is the SETUP of the capture (cap_reset_retry starts with clean_up, which closes whatever is open, so
        # a popover opened before it was closed again and the step saw "no popover is open")
        bell_open() {
          for try in 1 2 3; do
            click "$x" "$Y"
            if wait_for_popup "sankasi-notifications" 0.4 8; then break; fi
            clean_up
          done
        }
        cap_reset_retry "$id" "$settle" popup bell_open; key Escape; sleep 1; clean_up
        # the notifications are closed again (their toasts, and the entries of this step), so the next captures show the desktop as it is
        for n in $nids; do gdbus call --session --dest org.freedesktop.Notifications --object-path /org/freedesktop/Notifications --method org.freedesktop.Notifications.CloseNotification "$n" >/dev/null 2>&1; done; sleep 2
      else contam "$id" "the bell is not on the bar"; fi ;;
    lock)
      # the lock screen with its Switch User button (a session with two or more accounts): locked, captured under the lock, left locked for lock-picker
      if [ "$(getent passwd | awk -F: '$3>=1000 && $3<60000 && $7 !~ /(nologin|false)$/' | wc -l)" -lt 2 ]; then contam "$id" "fewer than two accounts can log in: the lock screen has no Switch User button"; continue; fi
      clean_up; loginctl lock-session "$(gsession)" >/dev/null 2>&1
      for i in 1 2 3 4 5 6 7 8 9 10; do [ "$(tlock)" = locked ] && break; sleep 1; done
      if [ "$(tlock)" != locked ]; then contam "$id" "the session did not lock"; continue; fi
      sleep 2; LOCKED_OK=1 shot "$id" "$settle"; unset LOCKED_OK ;;
    lock-picker)
      # BL5430 fix: Tab from the password field to Switch User, Enter: the user
      # picker; poll tstate for picker=1 (session_lock.picker_open from the
      # compositor inspect report) before capturing so we never grab the bare
      # lock card. Then unlock the session whatever happened.
      if [ "$(tlock)" != locked ]; then contam "$id" "the lock screen is not up: no user picker to capture"; continue; fi
      key Tab; sleep 0.5; key Return
      # Poll for picker=1 in tstate (up to 5 seconds, matching PICKER_FADE_MS + settle).
      _picker_ok=0
      for _try in 1 2 3 4 5 6 7 8 9 10; do
        case "$(tstate_clean)" in *picker=1*) _picker_ok=1; break ;; esac
        sleep 0.5
      done
      if [ "$_picker_ok" -ne 1 ]; then contam "$id" "the user picker did not open (picker=1 never reported in tstate)"; key Escape; sleep 1; keep_unlocked || contam "$id" "the session could not be unlocked after the user picker"; continue; fi
      LOCKED_OK=1 shot "$id" "$settle"; unset LOCKED_OK
      key Escape; sleep 1
      keep_unlocked || contam "$id" "the session could not be unlocked after the user picker" ;;
    switcher-files)
      # BL4498: two Files windows — the switcher must be verifiably open before grim (BL4798: it is a
      # compositor-drawn overlay, so the real inspect state is polled, not a popup namespace)
      clean_up; ( sankasi-files >/dev/null 2>&1 & echo $! > /tmp/t1 ); sleep 3; ( sankasi-files >/dev/null 2>&1 & echo $! > /tmp/t2 ); sleep 4
      keep_unlocked || contam "$id" "the lock screen is up and could not be dismissed"
      # BL5149: hold Alt via keyd_cmd so it stays down across Tab and the grim capture.
      for try in 1 2 3; do
        alt_hold; sleep 0.1; key tab; sleep 0.3
        if wait_switcher; then break; fi
        alt_release; key Escape; sleep 1
      done
      if ! wait_switcher; then alt_release; rm -f "$T/$id.png" "$T/$id.build.json"; contam "$id" "the window switcher did not open (switcher=1 never reported)"; kill "$(cat /tmp/t1)" "$(cat /tmp/t2)" 2>/dev/null; continue; fi
      timeout 10 grim "$T/$id.png"; record "$id"; reject_if_ui "$id"
      case "$(tstate_clean)" in *switcher=1*) ;; *) contam "$id" "the switcher closed before the capture landed" ;; esac
      alt_release; sleep 0.5
      key Escape; sleep 1
      [ "$(tlock)" != locked ] || { rm -f "$T/$id.png" "$T/$id.build.json"; contam "$id" "the lock screen was up when the capture was taken: the capture is rejected"; }
      sleep 4
      kill "$(cat /tmp/t1)" "$(cat /tmp/t2)" 2>/dev/null; sleep 1 ;;
    alt-tab-three)
      # BL5134 (loop26/alt-tab-switcher): three windows open so the Alt+Tab switcher has
      # enough cards to show cycling order; the glass panel with large app icons and window
      # titles is verified by the bl5134 render test. Hold Alt across the grab (BL4798).
      # BL5134 follow-up (loop 34): the step previously failed because apps launched via
      # SSH did not create Wayland surfaces the compositor tracked — windows.json stayed
      # empty and wait_switcher never saw switcher=1. Fix: poll windows.json until at
      # least 3 windows appear before attempting Alt+Tab, and do not suppress stderr so
      # launch failures are visible in the tour log.
      clean_up
      # BL5134/BL5149 fix (loop 34): apps launched via SSH intermittently panic
      # with NoCompositor due to a Wayland session race. Launch one at a time,
      # verify each creates a window before launching the next, and retry up to
      # 3 times per app. Use apps known to work from SSH sessions.
      # BL5589: three of the apps this machine has (the VM image has no calendar or maps; a missing app is not a window that failed to open)
      _apps=$(for _a in sankasi-files sankasi-terminal sankasi-settings sankasi-store sankasi-calendar sankasi-maps; do command -v "$_a" >/dev/null 2>&1 && echo "$_a"; done | head -3 | tr '\n' ' ')
      _pids="" _idx=0
      for _app in $_apps; do
        _ok=0
        for _retry in 1 2 3; do
          ( $_app 2>&1 & echo $! > /tmp/t$((_idx+1)) )
          sleep 3
          _wc=$(python3 -I -c "import json; print(len(json.load(open('$XDG_RUNTIME_DIR/sankasi/windows.json')).get('windows',[])))" 2>/dev/null || echo 0)
          if [ "$_wc" -gt "$_idx" ]; then _ok=1; break; fi
          kill "$(cat /tmp/t$((_idx+1)))" 2>/dev/null; sleep 1
          echo "tour: $_app attempt $_retry failed ($_wc windows), retrying..." >&2
        done
        if [ "$_ok" -ne 1 ]; then
          contam "$id" "$_app failed to create a window after 3 attempts ($_wc windows)"
          for _k in 1 2 3; do kill "$(cat /tmp/t$_k 2>/dev/null)" 2>/dev/null; done
          continue 2
        fi
        _pids="$_pids $(cat /tmp/t$((_idx+1)))"
        _idx=$((_idx + 1))
      done
      # Verify at least 2 windows are mapped (minimum for Alt+Tab to activate)
      _wc=$(python3 -I -c "import json; print(len(json.load(open('$XDG_RUNTIME_DIR/sankasi/windows.json')).get('windows',[])))" 2>/dev/null || echo 0)
      if [ "$_wc" -lt 2 ]; then
        contam "$id" "only $_wc windows mapped after launches (need >=2 for Alt+Tab)"
        for _k in 1 2 3; do kill "$(cat /tmp/t$_k 2>/dev/null)" 2>/dev/null; done
        continue
      fi
      keep_unlocked || contam "$id" "the lock screen is up and could not be dismissed"
      # BL5149: hold Alt via keyd_cmd so it stays down across Tab and the grim capture.
      # The daemon's press() releases all keys atomically, which is too fast for the
      # compositor to register as a switcher activation.
      for try in 1 2 3 4 5; do
        alt_hold; sleep 0.1; key tab; sleep 0.3
        if wait_switcher; then break; fi
        alt_release; key Escape; sleep 2
      done
      if ! wait_switcher; then alt_release; rm -f "$T/$id.png" "$T/$id.build.json"; contam "$id" "the window switcher did not open (switcher=1 never reported)"; kill "$(cat /tmp/t1)" "$(cat /tmp/t2)" "$(cat /tmp/t3)" 2>/dev/null; continue; fi
      # BL5134 follow-up (loop 33): dismiss_capture_ui sends key Escape which closes
      # the Alt+Tab switcher before grim captures. Only wake the screen here; do NOT
      # call dismiss_capture_ui or any other function that injects keys while Alt is held.
      wake; sleep 0.5
      timeout 10 grim "$T/$id.png" || echo "grim failed: $id" >&2; record "$id"; reject_if_ui "$id"
      case "$(tstate_clean)" in *switcher=1*) ;; *) contam "$id" "the switcher closed before the capture landed" ;; esac
      alt_release; sleep 0.5
      key Escape; sleep 1
      [ "$(tlock)" != locked ] || { rm -f "$T/$id.png" "$T/$id.build.json"; contam "$id" "the lock screen was up when the capture was taken: the capture is rejected"; }
      sleep 4
      kill "$(cat /tmp/t1)" "$(cat /tmp/t2)" "$(cat /tmp/t3)" 2>/dev/null; sleep 1 ;;
    soverlay)
      # BL9964 (review0714/invoked-overlays-blank): invoke with the Super+/ chord (BL4903), a single tap,
      # instead of holding Super past the 300 ms threshold through the key daemon. Loops 96-148 never
      # reported soverlay=1 on the test machine/the test laptop ("the shortcut overlay did not open") - the daemon's HOLD is the
      # fragile part (the test laptop: "key daemon ... dead or too old"). The chord shows the overlay at once and it
      # now STAYS up until Escape (BL9964 compositor fix: the chord's Super release no longer starts the
      # fade-out), so nothing has to be held across the grab. The old hold path stays as a fallback.
      clean_up
      keep_unlocked || contam "$id" "the lock screen is up and could not be dismissed"
      held=0; opened=0
      for try in 1 2 3; do
        key super+slash
        if wait_soverlay; then opened=1; break; fi
        key Escape; sleep 1
      done
      if [ "$opened" != 1 ]; then
        # BL5048 fallback: Super held past the 300 ms BL2641 threshold, held across the grab like the switcher's Alt
        for try in 1 2; do
          keyd_cmd "HOLD super" >/dev/null || timeout 25 "$INPUT_DIR/sk-press" --settle 0.3 --hold 1.0 super >/dev/null 2>&1
          held=1
          if wait_soverlay; then opened=1; break; fi
          keyd_cmd "RELEASE super" >/dev/null; held=0; key Escape; sleep 1
        done
      fi
      if [ "$opened" != 1 ]; then rm -f "$T/$id.png" "$T/$id.build.json"; contam "$id" "the shortcut overlay did not open (soverlay=1 never reported: the Super+/ chord and the 300 ms hold both failed)"; continue; fi
      # BL9819: soverlay=1 means the state machine set shown_at, but the overlay is still INVISIBLE at that
      # instant - its fade-in runs 360 ms (BL3200 FADE_IN, compositor/src/shortcut_overlay.rs). Wait out the
      # fade (plus a margin) before the grab so the capture shows the full overlay, not opacity ~0.
      sleep 0.6
      case "$(tstate_clean)" in *soverlay=1*) ;; *) [ "$held" = 1 ] && keyd_cmd "RELEASE super" >/dev/null; contam "$id" "the shortcut overlay closed during the fade-in wait"; continue ;; esac
      timeout 10 grim "$T/$id.png"; record "$id"; reject_if_ui "$id"
      case "$(tstate_clean)" in *soverlay=1*) ;; *) [ "$held" = 1 ] && keyd_cmd "RELEASE super" >/dev/null; contam "$id" "the shortcut overlay closed before the capture landed" ;; esac
      [ "$held" = 1 ] && keyd_cmd "RELEASE super" >/dev/null
      key Escape; sleep 0.5
      key Escape; sleep 1
      [ "$(tlock)" != locked ] || { rm -f "$T/$id.png" "$T/$id.build.json"; contam "$id" "the lock screen was up when the capture was taken: the capture is rejected"; }
      sleep 1 ;;
    settings) app "$id" "$settle" env SANKASI_SETTINGS_PANEL="$arg" sankasi-settings ;;
    two-windows)
      # two windows, snapped side by side (apps open maximized)
      ( sankasi-files >/dev/null 2>&1 & echo $! > /tmp/t1 ); ( steady sankasi-terminal >/dev/null 2>&1 & echo $! > /tmp/t2 ); sleep 4
      key super+left; sleep 1; key alt+tab; sleep 1; key super+right; sleep 1.5
      cap_reset_retry "$id" "$settle" clean ;;
    switcher)
      # BL4498 / BL4798: verify the switcher overlay is up before grim (the real state, not a popup namespace), and hold Alt across the grab.
      keep_unlocked || contam "$id" "the lock screen is up and could not be dismissed"
      for try in 1 2 3; do
        # BL4627: sk-click.py lives in $HERE; works on any host. The injector HOLDS Alt (no up:alt here); it is released after the capture.
        alt_down_tab
        if wait_switcher; then break; fi
        key Escape; sleep 1
      done
      if ! wait_switcher; then alt_up; contam "$id" "the window switcher did not open (switcher=1 never reported)"; continue; fi
      timeout 10 grim "$T/$id.png"; record "$id"; reject_if_ui "$id"
      case "$(tstate_clean)" in *switcher=1*) ;; *) contam "$id" "the switcher closed before the capture landed" ;; esac
      alt_up; sleep 0.5
      key Escape; sleep 1
      [ "$(tlock)" != locked ] || { rm -f "$T/$id.png" "$T/$id.build.json"; contam "$id" "the lock screen was up when the capture was taken: the capture is rejected"; }
      sleep 4
      kill "$(cat /tmp/t1)" "$(cat /tmp/t2)" 2>/dev/null ;;
    motion-float)
      # BL10035: a stand-in session has no compositor motion to capture; the step is skipped, never run
      if skip_if_stub "$id"; then continue; fi
      # BL4968: a floating window over a detailed installed wallpaper (tour-motion.py
      # installs the wallpapers and records the original desktop.json). The window is
      # left un-snapped (no tiling chord), so the capture shows parallax and shimmer.
      timeout 30 python3 -I "$HERE/tour-motion.py" begin >/dev/null 2>&1 \
        || { contam "$id" "tour-motion begin failed (wallpapers not installed)"; continue; }
      clean_up; ( sankasi-files >/dev/null 2>&1 & echo $! > /tmp/t1 ); sleep 4
      cap_reset_retry "$id" "$settle" clean
      kill "$(cat /tmp/t1)" 2>/dev/null; sleep 1
      timeout 30 python3 -I "$HERE/tour-motion.py" end >/dev/null 2>&1 \
        || contam "$id" "tour-motion end failed (desktop.json not restored)" ;;
    motion-mid)
      # BL10035: a stand-in session has no compositor motion to capture; the step is skipped, never run
      if skip_if_stub "$id"; then continue; fi
      # BL4968: a wallpaper change grabbed mid-fade (the 220 ms dissolve): wallpapers
      # installed, B applied, grab immediately after the change is observed, then again
      # once the fade has settled. Two captures from one step pair; the second is taken
      # here as <id>-settled and both must exist (tour-unique sees distinct pixels).
      timeout 30 python3 -I "$HERE/tour-motion.py" begin >/dev/null 2>&1 \
        || { contam "$id" "tour-motion begin failed"; continue; }
      clean_up
      timeout 30 python3 -I "$HERE/tour-motion.py" swap >/dev/null 2>&1 \
        || { contam "$id" "tour-motion swap failed (no transition started)"; timeout 30 python3 -I "$HERE/tour-motion.py" end >/dev/null 2>&1; continue; }
      shot "$id" "$settle"
      timeout 30 python3 -I "$HERE/tour-motion.py" settled >/dev/null 2>&1 \
        || contam "$id" "the fade did not settle"
      shot "$id-settled" 1
      # BL5149 (loop50/motion-mid-duplicate): after the settled shot, wallpaper B
      # is displayed. The old code did `reduce on` then `swap`, but swap waits for
      # wallpaper B which is already shown — so it returned immediately with no
      # visual change and the reduced capture was byte-identical to settled.
      # Fix: swap back to wallpaper A first (under reduce_motion), so the reduced
      # capture shows a visually distinct wallpaper from the settled (B) capture.
      timeout 30 python3 -I "$HERE/tour-motion.py" reduce on >/dev/null 2>&1
      timeout 30 python3 -I "$HERE/tour-motion.py" swap-to 0 >/dev/null 2>&1 \
        || contam "$id" "the reduced-motion swap-to-A failed"
      shot "$id-reduced" "$settle"
      timeout 30 python3 -I "$HERE/tour-motion.py" end >/dev/null 2>&1 \
        || contam "$id" "tour-motion end failed (desktop.json not restored)" ;;
    motion-reduced)
      # BL10035: a stand-in session has no compositor motion to capture; the step is skipped, never run
      if skip_if_stub "$id"; then continue; fi
      # BL4968: the reduced-motion state: motion set on, the desktop captured with a
      # floating window over the installed wallpaper (no fade left running).
      timeout 30 python3 -I "$HERE/tour-motion.py" begin >/dev/null 2>&1 \
        || { contam "$id" "tour-motion begin failed"; continue; }
      timeout 30 python3 -I "$HERE/tour-motion.py" reduce on >/dev/null 2>&1 \
        || contam "$id" "reduce_motion did not stick"
      clean_up; ( sankasi-files >/dev/null 2>&1 & echo $! > /tmp/t1 ); sleep 4
      cap_reset_retry "$id" "$settle" clean
      kill "$(cat /tmp/t1)" 2>/dev/null; sleep 1
      timeout 30 python3 -I "$HERE/tour-motion.py" reduce off >/dev/null 2>&1
      timeout 30 python3 -I "$HERE/tour-motion.py" end >/dev/null 2>&1 \
        || contam "$id" "tour-motion end failed (desktop.json not restored)" ;;
    motion-window)
      # BL10035: a stand-in session has no compositor motion to capture; the step is skipped, never run
      if skip_if_stub "$id"; then continue; fi
      # BL5063: timed window-transition captures (look-and-feel section 9 tokens).
      # arg open: a window grabbed ~120 ms into its 360 ms open fade, then settled.
      # arg interrupt: the open interrupted by a close at ~180 ms; the mid-close
      #   frame (the 80 ms close token) is grabbed, so a reviewer can see the pose
      #   the interrupt starts from and that it lands cleanly.
      # arg reduced: reduce_motion on (tour-motion.py), the open is immediate; a
      #   grab right after launch and a settled frame show both endpoints.
      # BL5317 (loop #90, review 2026-12-17-0606, screen 42: "no visual evidence ... that reduced motion was enabled or
      #   that duration became zero"): while the state is live the step reads the inspect report and writes the evidence
      #   file beside the capture (tour-motion-evidence.py): the reduced sources, the registry's 0 ms and every window's
      #   open/close plan; the step fails when the report does not say so.
      clean_up
      case "$arg" in
        open)
          # BL5315 (reviews 2026-12-17-1859 / -2046 / -2139 / -2208 / -2242, screens 26/27 2-3/5: "Byte-identical to the
          # settled capture. Opening timing, easing and intermediate rendering cannot be judged"): the step launched Files,
          # slept 120 ms, grabbed blind and compared nothing, and on every host of those loops the frame was the settled
          # window. The step now takes a bare desktop and a settled reference of the very window first, launches Files
          # again, and grabs the instant the compositor's report says the open is part way through (tour-open-probe.py:
          # elapsed, progress, opacity, scale). A host with no inspect socket (/etc/sankasi/test-input off: the review
          # hosts) has no report to read; there the frame itself is measured - brighter than the bare desktop and clearly
          # short of the settled window - as BL5316's interrupt step measures its moment. A frame that is neither is not
          # a capture of the opening: the step fails and ships no open capture.
          # bl5315_pose: "elapsed opacity scale" of a Files window's open as the report says it now, empty when there is none
          bl5315_pose() {
            timeout 0.9 python3 -I "$HERE/tour-open-probe.py" probe /dev/null "${TOUR_OPEN_PROBE_APP:-sankasi-files}" 2>/dev/null \
              | sed -n 's|^wrote /dev/null: .*open [0-9.]* ms: \([0-9.]*\) ms in, opacity \([0-9.e+-]*\), scale \([0-9.e+-]*\)$|\1 \2 \3|p'
          }
          # bl5315_bright <png>: mean grey of a frame, 0-255 (ImageMagick; nothing when it cannot read the frame).
          # Reported beside the measurements only: it is NOT a gate. BL5315 loop #116 (review 2026-12-18-0434, screen
          # 40 2/5: "the requested settled Files endpoint is missing"): measured on the test machine, 18 Dec 2026, a dark Files
          # window over the dark ribbon wallpaper puts the frame's mean grey at 37.5 against the bare desktop's 38.0 -
          # half a level - while 2242 of 5184 coarse cells change. The old gate ("the reference must be at least 8 grey
          # levels brighter than the desktop") therefore called a successful launch a failed one on any host whose
          # window is not brighter than its wallpaper, and shipped nothing but the failure strips. The wallpaper, not
          # the window, decides the sign of a mean grey.
          bl5315_bright() { convert "$1" -colorspace Gray -resize 96x54! -depth 8 -format "%[fx:int(255*mean+0.5)]" info: 2>/dev/null; }
          # bl5315_extent <desk> <frame> <ref>: how far the frame sits from each end, from the pixels of all three
          # (tour-window-proof.py extent): "window cells_desk=2242 bbox=... cells_ref=4 levels=61". No sign anywhere.
          bl5315_extent() { timeout 30 python3 -I "$HERE/tour-window-proof.py" extent "$1" "$2" "$3" 2>/dev/null; }
          # bl5315_field <extent-line> <key>: the value of one key=.. field of that line, empty when the key is absent
          bl5315_field() { sed -n "s/.*\b$2=\([^ ]*\).*/\1/p" <<< "$1" | head -1; }
          # BL5315 (loop #113, review 2026-12-18-0122, screen 40 2/5: "It cannot demonstrate a populated, settled
          # opening endpoint. ... It does not establish whether launch failed, capture timing failed or the window was
          # subsequently closed"): the review reads PNGs only, and the settled capture it received was the bare
          # desktop with nothing beside it saying why. Every capture this step ships now carries a readable
          # multi-line caption strip beside it (BL5317 loop #110's drawing, tour-open-probe.py strip); the settled
          # capture is proved to show the window at rest - the report's window count, or the frame's brightness
          # against the bare desktop and the settled reference - and a step that ships none says on the strip
          # whether the launch, the capture timing or the window itself failed.
          # bl5315_caption <capture-base> <text>: the strip beside a capture of this step (a failure still reads)
          bl5315_caption() {
            timeout 10 python3 -I "$HERE/tour-open-probe.py" strip "$T/$1.caption.png" "$2" >/dev/null 2>&1 \
              || echo "tour: MOTION-WINDOW open: no caption strip written for $1" >&2
          }
          # BL5621 (defect/40-motion-window-open-caption, review 2026-12-18-0247, screen 40 item 26 1/5: "This provides
          # no product transition to assess. It establishes a failed launch attempt in the test record, without
          # establishing its cause"): a strip that only says the launch failed leaves the review with a fact and no
          # reason. The step now records what the launched process itself said (its output, and its exit status and
          # age when it ended) and what the compositor's report says about windows right now (tour-open-probe.py
          # windows), and names the cause: an app that exited, an app still running whose window never mapped, or a
          # window that mapped somewhere the frame cannot see.
          # bl5621_cause <log> <t0 ms>: the cause of a launch that produced no window, in one sentence
          bl5621_cause() {
            local log=$1 t0=$2 now st lived words rep total files first
            now=$(date +%s%3N)
            st=$(sed -n 's/^exit=\([0-9]*\) at [0-9]* ms$/\1/p' "$log" 2>/dev/null | tail -1)
            lived=$(sed -n 's/^exit=[0-9]* at \([0-9]*\) ms$/\1/p' "$log" 2>/dev/null | tail -1)
            if [ -n "$st" ]; then
              now_words="the Files process ended $lived ms after the launch with exit status $st"
            else
              now_words="the Files process was still running $(( now - t0 )) ms after the launch"
            fi
            words=$(grep -v '^exit=' "$log" 2>/dev/null | tail -2 | paste -sd' ' - | cut -c1-160)
            rep=$(timeout 5 python3 -I "$HERE/tour-open-probe.py" windows 2>/dev/null)
            first=${rep%% *}
            if [ -z "$rep" ]; then
              printf '%s. The compositor report could not be read, so the process and the frames are all that could be checked.' "$now_words"
            elif [ "$first" = no-report ]; then
              printf '%s. The compositor report could not be read (%s), so the process and the frames are all that could be checked.' "$now_words" "${rep#no-report }"
            else
              total=$(printf '%s\n' "$rep" | sed -n 's/^windows \([0-9]*\) files .*/\1/p')
              files=$(printf '%s\n' "$rep" | sed -n 's/^windows [0-9]* files \([0-9]*\)$/\1/p')
              if [ -n "$files" ] && [ "$files" -ge 1 ]; then
                printf '%s. A Files window is up - the report lists %s window(s), %s of them Files - so the window mapped somewhere this grab cannot see (another output, or off-screen): the frame is the desktop, not a failed launch.' "$now_words" "$total" "$files"
              elif [ -n "$total" ] && [ "$total" -ge 1 ]; then
                printf '%s. The report lists %s window(s), none of them Files: the launch never mapped a Files window.' "$now_words" "$total"
              else
                printf '%s. The report lists no application window at all: the launch never mapped one.' "$now_words"
              fi
            fi
            if [ -n "$words" ]; then printf ' Its own words: %s.' "$words"; fi
            return 0
          }
          keep_unlocked
          # BL5315 (loop #116): only a report that COUNTS a window is a window already up. The wait answers 2 when the
          # report cannot be read at all - no inspect socket, every review host - and that used to read as a window:
          # the step contaminated itself on every run of a review host, so a run that shipped both captures still
          # failed the tour (measured on the test machine, 18 Dec 2026). Nothing is claimed there; the step goes on.
          wait_apps 0 3; w_apps=$?
          if [ "$w_apps" -eq 1 ]; then
            contam "$id" "an application window is already up before the open: the capture would not show an opening"
          fi
          # the two ends: the bare desktop, and a settled reference of the same window - proved from the pixels of the
          # frame against the desktop (tour-window-proof.py extent), which has no sign and so works whatever the
          # wallpaper. BL5315 loop #115's retry: one launch that leaves no window over the desktop is tried again
          # (bounded), after clearing any instance left of the last, so one transient holder cannot condemn the step.
          # the output is woken before the step's own grabs: a blanked output (dpms_timeout_secs) renders nothing, and
          # a screencopy of a stopped compositor is a copy of the last frame - measured on the test machine, 18 Dec 2026: two grabs
          # of an idle, blanked output were byte-identical minutes apart, so the reference and the opening could never
          # differ from the bare desktop however the launch went. wake presses a bare modifier and nothing else.
          wake
          timeout 10 grim "$T/.bl5315-desk.png" 2>/dev/null
          b_desk=$(bl5315_bright "$T/.bl5315-desk.png")
          ref_tries=0; r_ref=; r_verdict=; cause=
          # BL5621: every reference attempt records what the launched process itself said - its output, and its exit
          # status with the age it ended at - so a failure can name its cause; the last attempt's log is the one read
          ref_t0=
          while :; do
            ref_tries=$(( ref_tries + 1 ))
            # a half-dead instance of the same app absorbs a new launch and maps nothing (BL9781's single instance),
            # so every attempt starts from no instance at all
            pkill -KILL -x sankasi-files 2>/dev/null; sleep 1; wake
            : > "$T/.bl5621-ref.log"; ref_t0=$(date +%s%3N)
            ( steady sankasi-files >"$T/.bl5621-ref.log" 2>&1; printf 'exit=%s at %s ms\n' "$?" "$(( $(date +%s%3N) - ref_t0 ))" >> "$T/.bl5621-ref.log" ) & echo $! > /tmp/t1
            wait_apps 1 2 >/dev/null   # bounded: a host with no inspect report waits it out instead of 8 s
            sleep 1.5
            timeout 10 grim "$T/.bl5315-ref.png" 2>/dev/null
            kill "$(cat /tmp/t1)" 2>/dev/null; pkill -x sankasi-files 2>/dev/null; sleep 1.2
            # the reference against itself: cells_desk is how much of the frame the window covers
            r_ref=$(bl5315_extent "$T/.bl5315-desk.png" "$T/.bl5315-ref.png" "$T/.bl5315-ref.png")
            r_verdict=${r_ref%% *}
            [ "$r_verdict" = window ] && break
            [ "$ref_tries" -ge 3 ] && break
          done
          b_ref=$(bl5315_bright "$T/.bl5315-ref.png")
          opened=; pose=; launch_failed=; first_sight=; fd=; fr=; how=; grab_ms=
          if [ "${r_verdict:-}" != window ]; then
            launch_failed=1
            # BL5621: the cause is read before the log it comes from is removed
            cause=$(bl5621_cause "$T/.bl5621-ref.log" "$ref_t0")
            contam "$id" "the settled reference showed no Files window over the bare desktop after $ref_tries launch attempt(s) (${r_verdict:-unreadable}; $(bl5315_field "$r_ref" cells_desk) of 5184 coarse cells differ from the bare desktop, mean grey ${b_ref:-unreadable} against the bare ${b_desk:-unreadable}): $cause. The step cannot tell an opening from either end, so it ships none"
          else
            # how much of the frame the window covers when it is at rest, and how long one grab costs here: a part-way
            # frame is one away from BOTH ends by a margin that is a share of that coverage, never a grey difference
            span=$(bl5315_field "$r_ref" cells_desk)
            # the opening: launch again; the report first (12 probes over ~4 s), else a frame measured part way
            : > "$T/.bl5621-open.log"; bl5621_open_t0=$(date +%s%3N)
            ( steady sankasi-files >"$T/.bl5621-open.log" 2>&1; printf 'exit=%s at %s ms\n' "$?" "$(( $(date +%s%3N) - bl5621_open_t0 ))" >> "$T/.bl5621-open.log" ) & echo $! > /tmp/t1
            for _ in 1 2 3 4 5 6 7 8 9 10 11 12; do
              wait_apps 1 0.2 >/dev/null
              pose=$(bl5315_pose)
              if [ -n "$pose" ]; then opened=1; how=report; break; fi
              g0=$(date +%s%N 2>/dev/null); shot_moment ".bl5315-try"; g1=$(date +%s%N 2>/dev/null)
              [ -z "$grab_ms" ] && [ -n "$g0" ] && [ -n "$g1" ] && grab_ms=$(( (g1 - g0) / 1000000 ))
              r_try=$(bl5315_extent "$T/.bl5315-desk.png" "$T/.bl5315-try.png" "$T/.bl5315-ref.png")
              td=$(bl5315_field "$r_try" cells_desk); tr=$(bl5315_field "$r_try" cells_ref)
              if [ -n "$td" ] && [ "$td" -ge 300 ]; then
                if [ -n "$tr" ] && [ $(( tr * 10 )) -ge "$span" ]; then
                  # away from the desktop AND away from the settled window: the open is part way on this frame
                  opened=1; how=frame; break
                fi
                # on the frame but still at the settled pose: the window's first sight. Kept as the best available
                # evidence of the opening when no grab ever landed inside the animation.
                if [ -z "$first_sight" ]; then
                  if cp "$T/.bl5315-try.png" "$T/.bl5315-first.png" 2>/dev/null; then
                    first_sight=1; fd=$td; fr=$tr
                    rm -f "$T/.bl5315-first.png.build.json"
                  fi
                fi
              fi
              rm -f "$T/.bl5315-try.png" "$T/.bl5315-try.png.build.json"
            done
            # a launch whose first sight is the settled pose is not a failed launch: the open is simply shorter than
            # this host's grab. Ship the first sight as the opening, said as it is (BL5315 loop #116).
            if [ -z "$opened" ] && [ -n "$first_sight" ]; then
              opened=1; how=first
              if cp "$T/.bl5315-first.png" "$T/$id.png" 2>/dev/null; then
                rm -f "$T/.bl5315-first.png" "$T/.bl5315-first.png.build.json"; record "$id"
              else
                opened=; how=
              fi
            fi
          fi
          if [ -n "$opened" ] && [ "$how" != first ]; then
            # the grab follows the read: the instant the report said the open was part way, or the frame measured part way
            shot_moment "$id"
          fi
          if [ -n "$opened" ]; then
            # the shipped frame itself is measured (BL5315 loop #113): the read and the grab are two moments apart, so
            # the frame that ships is measured, not assumed. BL5315 loop #116: measured against both ends in coarse
            # cells, never against a mean grey - on a host whose window is not brighter than its wallpaper the grey
            # difference is half a level and the old test rejected a good frame.
            b_open=$(bl5315_bright "$T/$id.png" 2>/dev/null)
            r_open=$(bl5315_extent "$T/.bl5315-desk.png" "$T/$id.png" "$T/.bl5315-ref.png")
            od=$(bl5315_field "$r_open" cells_desk); orf=$(bl5315_field "$r_open" cells_ref)
            # the frame must carry the window; and unless it is the window's first sight (the case where the host's
            # grab is slower than the open) it must still be away from the settled window, so a late grab cannot
            # ship as the opening
            if [ "${r_open%% *}" != window ] || { [ "$how" != first ] && { [ -z "$orf" ] || [ $(( orf * 10 )) -lt "$span" ]; }; }; then
              rm -f "$T/$id.png" "$T/$id.build.json"
              cause=$(bl5621_cause "$T/.bl5621-open.log" "$bl5621_open_t0")
              bl5315_caption "$id" "No open capture shipped: the frame grabbed at the pose carried no Files window (${r_open%% *}: ${od:-unreadable} of 5184 coarse cells differ from the bare desktop, ${orf:-0} still differ from the settled window of ${span} cells, mean grey ${b_open:-unreadable} against the bare ${b_desk:-unreadable}). Capture timing failed. Cause: $cause."
              opened=
              contam "$id" "the shipped open frame was not the opening: none is shipped"
            else
              # the caption strip beside the open capture: what the frame is, and where the pose was read from
              if [ -n "$pose" ]; then
                bl5315_caption "$id" "Opening frame: the Files window part way through its open.
Compositor report: $pose ms in (elapsed, opacity, scale).
Launch: the window came up and the report read the open part way."
              elif [ "$how" = frame ]; then
                bl5315_caption "$id" "Opening frame: the Files window part way through its open.
No inspect report on this host, so the frame is measured: ${od} of 5184 coarse cells differ from the bare desktop - the window is on the frame - and ${orf} of them still differ from the settled window of the same app, so the open had not finished when the grab landed.
Launch: the window came up."
              elif [ "$how" = first ]; then
                bl5315_caption "$id" "Opening frame: the Files window at its first sight, already at its final pose.
Measured: ${od} of 5184 coarse cells differ from the bare desktop - the window is on the frame, populated - and ${orf} still differ from the settled window, so nothing changed after the window appeared. One full-screen grab costs about ${grab_ms:-unknown} ms on this host against a 360 ms open, so no grab landed inside the animation: this frame is the opening as this host can capture it, not a missed intermediate frame.
Launch: the window came up."
              else
                bl5315_caption "$id" "Opening frame: the Files window part way through its open.
No inspect report on this host: the shipped frame is measured against the bare desktop and the settled window (${od} and ${orf} of 5184 coarse cells).
Launch: the window came up."
              fi
            fi
          else
            rm -f "$T/$id.png" "$T/$id.build.json" "$T/.bl5315-first.png" "$T/.bl5315-first.png.build.json"
            if [ -n "$launch_failed" ]; then
              cause=$(bl5621_cause "$T/.bl5621-ref.log" "$ref_t0")
              bl5315_caption "$id" "No open capture shipped: launch failed - the Files window never came up over the bare desktop in $ref_tries attempt(s). Cause: $cause."
            else
              cause=$(bl5621_cause "$T/.bl5621-open.log" "$bl5621_open_t0")
              bl5315_caption "$id" "No open capture shipped: capture timing failed - the window was up (the settled reference shows it) but no frame was ever part way through its open (12 grabs). Cause: $cause."
            fi
            contam "$id" "no Files window was ever part way through its open (12 grabs): the open capture would be the settled window, so none is shipped"
          fi
          # the settled end of the same window, as the review's pair — proved, not assumed (BL5315 loop #113):
          # BL5622 (defect/40-motion-window-open-settled-caption, review 2026-12-18-0247, screen 40 item 27 1/5:
          # "Its 'content drawn' description conflicts with the accompanying image, which visibly contains no Files
          # window. A mean-grey statistic cannot validate window presence or correct content"): the strip used to
          # claim "content drawn" on the strength of a mean grey and of the report's window count, and the review
          # received that strip beside a frame of the bare desktop. The claim is now read off the pixels of the
          # frame itself (tour-window-proof.py): the bare desktop, this frame and the settled reference of the same
          # window say whether a window is on the frame, where it sits and whether anything is drawn inside it. A
          # frame the proof cannot place ships nothing, whatever the report counted.
          wait_apps 1 4 >/dev/null; sleep 1.5
          shot "$id-settled" 0
          b_settled=$(bl5315_bright "$T/$id-settled.png" 2>/dev/null)
          n_after=$(apps_count 2>/dev/null) || n_after=
          proof=
          if [ -z "$launch_failed" ]; then
            proof=$(timeout 30 python3 -I "$HERE/tour-window-proof.py" content \
              "$T/.bl5315-desk.png" "$T/$id-settled.png" "$T/.bl5315-ref.png" 2>/dev/null)
          fi
          p_verdict=${proof%% *}; p_cells=; p_bbox=; p_levels=; p_placed=
          for kv in $proof; do
            k=${kv%%=*}; v=${kv#*=}
            [ "$k" != "$kv" ] || continue
            if [ "$k" = cells ]; then p_cells=$v
            elif [ "$k" = bbox ]; then p_bbox=$v
            elif [ "$k" = levels ]; then p_levels=$v
            elif [ "$k" = placed ]; then p_placed=$v
            fi
          done
          settled_ok=
          if [ -n "$launch_failed" ]; then
            why="launch failed: the settled reference showed no Files window over the desktop in $ref_tries attempt(s) ($(bl5315_field "$r_ref" cells_desk) of 5184 coarse cells differ from the bare desktop, mean grey ${b_ref:-unreadable} against the bare ${b_desk:-unreadable}), so this frame is not the settled end of an open. Cause: $cause."
          elif [ "$p_verdict" = window ]; then
            settled_ok=1
          elif [ "$p_verdict" = missing ]; then
            why="the frame is the bare desktop: $p_cells of 5184 coarse cells differ from it, so no Files window is on the frame (mean grey $b_settled against the bare $b_desk proves nothing)"
          elif [ "$p_verdict" = flat ]; then
            why="the frame changed over the desktop ($p_cells cells in $p_bbox) but nothing is drawn inside that region ($p_levels grey levels): no window content is on the frame"
          elif [ "$p_verdict" = scatter ]; then
            why="the frame's changed cells ($p_cells) are spread thin over the whole frame: there is no single window region on it"
          elif [ "$p_verdict" = misplaced ]; then
            why="the frame's changed region is not where the settled reference's window sits ($p_placed cells of $p_cells lie inside the reference window's box): the window is not on this frame"
          elif [ "$p_verdict" = noref ]; then
            why="the settled reference showed no Files window either, so there is no window to place the frame against"
          elif [ "$p_verdict" = unreadable ]; then
            why="the settled frame or the bare desktop could not be read (no ImageMagick, or a corrupt capture): nothing can be proved about it, and a mean grey cannot say whether a window is on it"
          else
            why="the settled frame could not be proved against the desktop (the proof tool returned nothing)"
          fi
          if [ -z "$settled_ok" ]; then
            # name which end failed, on the strip and in the tour log
            rm -f "$T/$id-settled.png" "$T/$id-settled.build.json"
            bl5315_caption "$id-settled" "No settled capture shipped: $why."
            contam "$id-settled" "$why: the settled capture would not show the Files window at rest, so none is shipped"
          else
            bl5315_caption "$id-settled" "Settled endpoint: the Files window at rest, proved from the frame.
Not the desktop: $p_cells of 5184 coarse cells differ from the bare desktop, in the region $p_bbox - the same place the settled reference's window sits ($p_placed of those cells lie inside the reference window's own box).
Drawn: $p_levels grey levels inside that region, so the toolbar, the file rows and the icons are on the frame - not an empty window and not the desktop.
${n_after:+Report: $n_after application window(s) up at the capture.}"
          fi
          kill "$(cat /tmp/t1)" 2>/dev/null; sleep 0.5
          # the pair must not be the same picture: an open capture identical to the settled one shipped nothing
          if [ -n "$opened" ] && cmp -s "$T/$id.png" "$T/$id-settled.png"; then
            contam "$id" "the open capture is byte-identical to the settled capture: the frame was taken after the open, not in it"
          fi
          # on a host with a report, the pose the open was at is written beside the capture
          if [ -n "$pose" ]; then
            python3 -I "$HERE/tour-open-probe.py" probe "$T/$id.evidence.json" "${TOUR_OPEN_PROBE_APP:-sankasi-files}" >/dev/null 2>&1 \
              || contam "$id" "the open was read part way but no evidence file of the pose could be written"
          fi
          rm -f "$T/.bl5315-desk.png" "$T/.bl5315-ref.png" "$T/.bl5315-try.png" "$T/.bl5315-try.png.build.json" \
                "$T/.bl5315-first.png" "$T/.bl5315-first.png.build.json" \
                "$T/.bl5621-ref.log" "$T/.bl5621-open.log"
          kill "$(cat /tmp/t1)" 2>/dev/null ;;
        interrupt)
          # BL5316: send Alt+F4 through the compositor to trigger a proper
          # xdg_toplevel close that interrupts the open animation mid-flight.
          # kill -TERM only terminates the client process without notifying
          # the compositor's motion system, producing a frame identical to
          # the open state. Alt+F4 goes through input/mod.rs CloseFocused and
          # queues pending_close_windows, which reverses the open spring.
          #
          # BL5316 (loop #68, review 2026-12-17-0112, screen 41 scored 2/5: "The filename does not demonstrate
          # successful interruption handling; position, scale, opacity continuity and velocity cannot be
          # established here"): the capture was a settled, fully opaque maximized Files - within 3000 pixels of
          # the previous step's settled frame and byte-identical to the reduced-motion capture beside it. Measured
          # on the test machine, 17 Dec 2026, why:
          #   - the compositor's inspect socket is not bound there (/etc/sankasi/test-input is off), so tour-state.py
          #     says nothing and every wait_apps self-check answered "no report": `wait_apps 1 6` polled for 8 s and
          #     then fell through to a blind grab of a window that had long since settled;
          #   - a close that landed while the window was still opening was dropped by the compositor (a window takes
          #     focus when the workspace shows it, ~400 ms after it maps, so CloseFocused found nothing focused):
          #     measured, an Alt+F4 120 ms after the window appeared left it up for 4 s, the same key 1.2 s later
          #     closed it. The compositor side is fixed with the row (input's CloseFocused now reaches a window that
          #     is opening); this step now proves its own frame instead of trusting a sleep.
          # The step takes a settled reference of the very same window first, then launches it again, cuts the open
          # short with the tour's own key path, grabs the moment and compares it with the reference and the desktop:
          # a frame that is the settled window, or the bare desktop, is a step that proved nothing and fails.
          bl5316_bright() { convert "$1" -colorspace Gray -resize 96x54! -depth 8 -format "%[fx:int(255*mean+0.5)]" info: 2>/dev/null; }
          bl5316_dir="$T/.bl5316-interrupt"
          rm -rf "$bl5316_dir"; mkdir -p "$bl5316_dir"
          keep_unlocked
          if ! command -v convert >/dev/null 2>&1; then
            contam "$id" "this host has no ImageMagick convert: the step cannot tell a part-way frame from a settled window, so it ships none"
          else
            clean_up; pkill -x sankasi-files 2>/dev/null; sleep 0.6
            # the desktop the window will be over, and a settled reference of the same window: the endpoint the
            # interrupted frame has to be told apart from
            timeout 10 grim "$bl5316_dir/desk.png" 2>/dev/null
            ( steady sankasi-files >/dev/null 2>&1 & echo $! > /tmp/t1 )
            wait_apps 1 2 >/dev/null   # bounded: a host with no inspect report waits it out instead of 8 s
            sleep 1.5
            timeout 10 grim "$bl5316_dir/ref.png" 2>/dev/null
            kill "$(cat /tmp/t1)" 2>/dev/null; pkill -x sankasi-files 2>/dev/null; sleep 1.2
            b_desk=$(bl5316_bright "$bl5316_dir/desk.png"); b_ref=$(bl5316_bright "$bl5316_dir/ref.png")
            if [ -z "$b_desk" ] || [ -z "$b_ref" ]; then
              contam "$id" "the reference frames could not be read: the step cannot tell an interrupted window from a settled one"
            elif [ $(( b_ref - b_desk )) -lt 8 ]; then
              contam "$id" "the settled reference is no brighter than the desktop ($b_ref against $b_desk): the window never came up, so there was no open to interrupt"
            else
              # the interruption: launch again and cut the open short. sk-press through key() is the tour's own path
              # (~0.5 s on the test machine); sk-click.py's 2.5 s settle would land after the reversal is over.
              ( steady sankasi-files >/dev/null 2>&1 & echo $! > /tmp/t1 )
              wait_apps 1 2 >/dev/null
              sleep 0.12
              key alt+f4
              # the grab of the moment: no pointer park and no settle sleep, both of which cost the instant
              shot_moment "$id"
              # the frame is a part-way state, not an endpoint: brighter than the desktop by a wide margin (the
              # window is on it) and clearly short of the settled window (the reversal has started)
              b_moment=$(bl5316_bright "$T/$id.png" 2>/dev/null)
              span=$(( b_ref - b_desk ))
              if [ -z "$b_moment" ]; then
                contam "$id" "the moment frame could not be read (grim failed or the capture was rejected)"
              elif [ $(( b_moment - b_desk )) -lt $(( span / 5 )) ]; then
                contam "$id" "the captured frame is the desktop, not a window in motion (brightness $b_moment against $b_desk bare and $b_ref settled): the close never landed"
              elif [ $(( b_moment - b_desk )) -gt $(( span * 3 / 4 )) ]; then
                contam "$id" "the captured frame is the settled window, not an interrupted one (brightness $b_moment against $b_ref settled): the close did not reverse the open"
              else
                # and the close landed: the window leaves the report as its ghost starts (MO12) where there is one;
                # where there is none the screen is the desktop again once the reversal is over
                wait_apps 0 4 || { close_focused; wait_apps 0 4 \
                  || { # no inspect report on this host: the screen says it - once the reversal is over the window is
                       # gone and the frame is the desktop again
                       sleep 2.5; timeout 10 grim "$bl5316_dir/after.png" 2>/dev/null
                       b_after=$(bl5316_bright "$bl5316_dir/after.png" 2>/dev/null)
                       if [ -n "$b_after" ] && [ $(( b_after - b_desk )) -gt $(( span / 5 )) ]; then
                         contam "$id" "the close never landed: the Files window is still up 4 s after Alt+F4 (the frame is still $(( b_after - b_desk )) of $span above the desktop), so the capture is not an interruption"
                       fi; } }
              fi
            fi
          fi
          rm -rf "$bl5316_dir"
          sleep 1; kill "$(cat /tmp/t1)" 2>/dev/null; pkill -x sankasi-files 2>/dev/null ;;
        reduced)
          # BL5620 (defect/42-motion-window-reduced-caption, review 2026-12-18-1143, loop #12, screen 42 item 27:
          # "Reports reduceMotion enabled and a Files window at rest. The caption appropriately limits its claims:
          # opening was not measured, and closing was not captured. Pixel differences support the presence of a window,
          # not instantaneous presentation. Motion: verify successful open and close sequences with temporal evidence"):
          # a still frame cannot carry a duration, so the open is no longer read off a frame's brightness. Both halves
          # of the sequence are measured from the compositor's own animation trace - the frames it composed while this
          # window opened and closed - and the capture, the frame after the close, and the evidence file stay as the
          # pixels and the state they are, each proved from its own source.
          # bl5620_bright <png>: mean grey of a frame, 0-255 (ImageMagick; nothing when it cannot read the frame)
          bl5620_bright() { convert "$1" -colorspace Gray -resize 96x54! -depth 8 -format "%[fx:int(255*mean+0.5)]" info: 2>/dev/null; }
          # bl5620_cells <a> <b>: how many of the 5184 coarse cells differ (empty when it cannot compare)
          bl5620_cells() { compare -metric AE \( "$1" -colorspace Gray -resize 96x54! \) \( "$2" -colorspace Gray -resize 96x54! \) null: 2>&1 | awk '{print $1}'; }
          timeout 30 python3 -I "$HERE/tour-motion.py" reduce on >/dev/null 2>&1             || contam "$id" "reduce_motion did not stick"
          # the state the running compositor itself says it is in: the frames below are drawn in that state, not in a file
          rm_now=$(timeout 20 python3 -I "$HERE/tour-motion-evidence.py" report-reduced 2>/dev/null)
          if [ "$rm_now" = on ]; then
            state_line="Reduce motion: on - the desktop.json switch read back from the file the compositor reads, and the running compositor's own report saying the same."
          elif [ -n "$rm_now" ]; then
            state_line="Reduce motion: the running compositor's report says ${rm_now}, so the state these frames were drawn in is not the reduced one."
            contam "$id" "the running compositor reports reduce motion as ${rm_now}: the frames were not drawn in the reduced state"
          else
            state_line="Reduce motion: on - the desktop.json switch, read back from the file the compositor reads. This host serves no inspect report to read, so the switch is all the capture proves."
          fi
          timeout 10 grim "$T/.bl5620-desk.png" 2>/dev/null
          b_desk=$(bl5620_bright "$T/.bl5620-desk.png")
          ( steady sankasi-files >/dev/null 2>&1 & echo $! > /tmp/t1 )
          # BL5317 (reviews 2026-12-17-1401 and -1453, screen 42: "Reduced-motion behaviour is unverified"): the step used to
          # fire the window and sleep a fixed 4 s, so on a slow VM the grab landed after the window had settled. The launch
          # is grabbed in a tight loop (up to 12 grabs over ~6 s) and the first frame with the window on it is kept: the
          # capture's own first sight of the window, beside the trace's account of the same moment.
          first=; b_first=
          for i in $(seq 1 12); do
            shot_moment "$T/.bl5620-g$i"
            b=$(bl5620_bright "$T/.bl5620-g$i.png")
            if [ -n "$b" ] && [ -n "$b_desk" ] && [ $(( b - b_desk )) -ge 8 ]; then
              first="$T/.bl5620-g$i.png"; b_first=$b
              break
            fi
            rm -f "$T/.bl5620-g$i.png" "$T/.bl5620-g$i.png.build.json"
          done
          wait_apps 1 8 || echo "tour: MOTION-WINDOW $arg: the report never counted the Files window; the grab is taken anyway" >&2
          # the window's id while it is up: a window the step closed is gone from the report's window list, but its
          # frames stay on the trace, and the close's reads follow it by id
          wid=$(timeout 20 python3 -I "$HERE/tour-motion-evidence.py" id "$T/.bl5620-id" sankasi-files 2>/dev/null)
          timeout 15 python3 -I "$HERE/tour-motion-evidence.py" evidence "$T/$id.evidence.json" \
            || contam "$id" "neither the inspect report nor desktop.json proves reduce_motion is on with a 0 ms window open: no evidence that the capture is the reduced state"
          sleep 1; shot "$id" 0
          b_settled=$(bl5620_bright "$T/$id.png")
          # the open's own frames, as the compositor composed them: the trace is read with the window up and settled
          timeout 25 python3 -I "$HERE/tour-motion-evidence.py" trace "$T/.bl5620-trace-open.json" sankasi-files >/dev/null 2>&1 \
            || contam "$id" "the inspect report's animation trace could not be read: nothing was measured of the open"
          # the mark: the trace's newest frame before the key goes down, so the close's read counts only what came after
          mark=$(timeout 15 python3 -I "$HERE/tour-motion-evidence.py" trace-ms "$T/.bl5620-trace-open.json" 2>/dev/null)
          ov_line=$(timeout 20 python3 -I "$HERE/tour-motion-evidence.py" verdict "$T/.bl5620-trace-open.json" 2>/dev/null)
          ov=${ov_line%% *}; od=${ov_line#"$ov"}; od=${od# }
          # the close: the session's own Alt+F4 (BL5316: the compositor's path - the window leaves the tree while its
          # ghost runs, and under reduce motion there is no ghost to run), then the same trace read again
          close_focused
          n_after=$(timeout 25 python3 -I "$HERE/tour-motion-evidence.py" apps "$T/.bl5620-apps" 2>/dev/null) || n_after=
          if [ -n "$n_after" ]; then
            [ "$n_after" = 0 ] || contam "$id" "the window is still up after Alt+F4 (the report counts $n_after): the close did not land"
          else
            wait_apps 0 4 || contam "$id" "the window is still up after Alt+F4 and the report cannot be read to check"
          fi
          timeout 10 grim "$T/.bl5620-after.png" 2>/dev/null
          b_after=$(bl5620_bright "$T/.bl5620-after.png")
          cells_after=$(bl5620_cells "$T/.bl5620-desk.png" "$T/.bl5620-after.png")
          timeout 25 python3 -I "$HERE/tour-motion-evidence.py" trace "$T/.bl5620-trace.json" sankasi-files \
            --from "$T/.bl5620-trace-open.json" --ids "${wid:-}" >/dev/null 2>&1 || true
          if [ -n "$mark" ]; then
            cv_line=$(timeout 20 python3 -I "$HERE/tour-motion-evidence.py" verdict "$T/.bl5620-trace.json" --since "$mark" 2>/dev/null)
          else
            cv_line=$(timeout 20 python3 -I "$HERE/tour-motion-evidence.py" verdict "$T/.bl5620-trace.json" 2>/dev/null)
          fi
          cv=${cv_line%% *}; cd=${cv_line#"$cv"}; cd=${cd# }
          # the open's line, from the trace the compositor itself wrote
          if [ "$ov" = cut ]; then
            open_line="The open was cut, measured from the compositor's own animation trace: ${od:-the trace says nothing was drawn of it}."
          elif [ "$ov" = animated ]; then
            open_line="The open was NOT cut: ${od:-the trace carries part-way frames of it}."
            contam "$id" "reduce_motion did not cut the open: the compositor traced ${od:-part-way frames of the open}"
          else
            open_line="The open was not measured on this host: ${od:-the trace could not be read}, so nothing is claimed here about how the window opened."
            # a verdict that could not be decided is a failure of the measurement; no-open is not - a host with no
            # inspect report has nothing to measure, and the capture ships with the honest line above (the content
            # proof below still rejects a frame that is not the window)
            [ "$ov" = unclear ] && contam "$id" "the open under reduce motion could not be decided: $od"
          fi
          # the close's line, from the same trace read after the key
          if [ "$cv" = cut ]; then
            close_line="The close was cut too: the window left the tree on Alt+F4 and the compositor traced nothing of it afterwards (${cd:-nothing was drawn after the mark}). The frame after the close is the bare desktop again${cells_after:+ - $cells_after of 5184 coarse cells differ from it, grey $b_after against the bare $b_desk}, so nothing faded out."
          elif [ "$cv" = animated ]; then
            close_line="The close was NOT cut: ${cd:-the trace carries frames of the close}."
            contam "$id" "reduce_motion did not cut the close: the compositor traced ${cd:-frames of the close}"
          else
            close_line="Closing was not measured on this host: ${cd:-the trace could not be read after the close}, so nothing is claimed about how the window closed."
            [ "$cv" = unclear ] && contam "$id" "the close under reduce motion could not be decided: $cd"
          fi
          # the capture's own content, proved from the frame's pixels (BL5622's proof tool), not asserted
          sp=
          if [ -n "$b_desk" ]; then
            sp=$(timeout 30 python3 -I "$HERE/tour-window-proof.py" content "$T/.bl5620-desk.png" "$T/$id.png" 2>/dev/null)
          fi
          sp_verdict=${sp%% *}
          sp_cells=; sp_levels=
          for kv in $sp; do
            k=${kv%%=*}; v=${kv#*=}
            [ "$k" != "$kv" ] || continue
            if [ "$k" = cells ]; then sp_cells=$v
            elif [ "$k" = levels ]; then sp_levels=$v
            fi
          done
          if [ "$sp_verdict" = window ]; then
            content_line="This capture: the Files window at rest, proved from the frame - $sp_cells of 5184 coarse cells differ from the bare desktop and $sp_levels grey levels are drawn inside that region."
          elif [ "$sp_verdict" = missing ]; then
            content_line="This capture is not the window: the frame is the bare desktop ($sp_cells of 5184 coarse cells differ from it)."
            contam "$id" "the reduced capture is the bare desktop: no Files window is on the frame"
            rm -f "$T/$id.png" "$T/$id.build.json"
          elif [ -n "$sp" ]; then
            content_line="This capture could not be proved to show the Files window ($sp_verdict): the bare desktop is $b_desk and the frame $b_settled, and nothing else about it can be read."
            contam "$id" "the reduced capture could not be proved to show the Files window ($sp_verdict)"
          else
            content_line="This capture could not be proved at all: the bare desktop could not be read (no ImageMagick on this host), so no claim is made about what is in the frame."
          fi
          # BL5317: the same proof as a strip beside the capture (`<id>.caption.png`), because a still image cannot
          # carry JSON. BL5620: one claim per line, in sentence case, and every line is a claim that was measured -
          # the state the frames were drawn in, the open's and the close's verdicts from the compositor's own trace,
          # and the frame's own content proved from its pixels.
          timeout 10 python3 -I "$HERE/tour-motion-evidence.py" strip "$T/$id.caption.png" \
            "$state_line
$open_line
$close_line
$content_line" \
            || timeout 10 python3 -I "$HERE/tour-motion-evidence.py" caption "$T/$id" "@" 2>/dev/null \
            || echo "tour: MOTION-WINDOW $arg: no caption strip written; the evidence file carries the proof" >&2
          rm -f "$T/.bl5620-desk.png" "$T/.bl5620-after.png" "$T"/.bl5620-g*.png "$T"/.bl5620-g*.png.build.json \
            "$T/.bl5620-id" "$T/.bl5620-apps" "$T/.bl5620-trace-open.json" "$T/.bl5620-trace.json"
          kill "$(cat /tmp/t1)" 2>/dev/null
          timeout 30 python3 -I "$HERE/tour-motion.py" reduce off >/dev/null 2>&1 ;;
        *) echo "unknown motion-window arg: $arg" >&2 ;;
      esac
      sleep 1 ;;
    motion-popover)
      # BL10035: a stand-in session has no compositor motion to capture; the step is skipped, never run
      if skip_if_stub "$id"; then continue; fi
      # BL5063: a bar popover grabbed mid-fade (~50 ms into the 140 ms fast token),
      # then a settled frame; the pair lets a review score the open transition.
      # BL5320 VERIFY FAIL fix: the popover must actually open before capturing.
      # The previous code clicked and shot immediately without verifying the
      # popover appeared, producing pixel-identical opening/settled captures.
      # Now uses wait_for_popup with retry (matching the regular bar step) so
      # the mid-fade and settled shots show a real open popover.
      x=$(bxx "$arg")
      [ -n "$x" ] || { contam "$id" "bar item $arg not found by bar-layout.sh"; continue; }
      ns=""
      case "$arg" in
        datetime) ns=sankasi-calendar ;;
        notifications) ns=sankasi-notifications ;;
        wifi) ns=sankasi-wifi-menu ;;
        volume) ns=sankasi-volume-menu ;;
        power) ns=sankasi-battery-menu ;;
        user) ns=sankasi-user-menu ;;
        controlcenter) ns=sankasi-control-centre ;;
        keyboard) ns=sankasi-keyboard-switcher ;;
      esac
      clean_up
      # BL9964 (review0714/invoked-overlays-blank): the settled capture of loop 69 showed the bare
      # desktop (the click never opened the popover and the step captured anyway). Require the popup
      # surface to be up before either shot; a step that never opens its surface fails the tour with a
      # reason instead of shipping a blank PNG for review to score as a defect.
      opened=0
      for try in 1 2 3; do
        if ! click "$x" "$Y"; then
          echo "tour: MOTION-POPOVER $arg try=$try click delivery failed (exit $?), will retry" >&2
          sleep 0.5; continue
        fi
        if [ -n "$ns" ]; then
          if wait_for_popup "$ns" 0.4 8; then opened=1; break; fi
          echo "tour: MOTION-POPOVER $arg try=$try popup $ns not found after click, cleaning up" >&2
          clean_up
        else
          opened=1; break
        fi
      done
      if [ -n "$ns" ] && [ "$opened" != 1 ]; then
        key Escape; sleep 0.5
        rm -f "$T/$id.png" "$T/$id-settled.png" "$T/$id.build.json" "$T/$id-settled.build.json"
        contam "$id" "popover $ns never opened after 3 clicks on $arg: no surface to capture"
        continue
      fi
      shot "$id" 0
      sleep 2; shot "$id-settled" 0
      # BL9964: the settled frame must still show the popover (it stays up until dismissed)
      if [ -n "$ns" ] && ! wait_for_popup "$ns" 0.2 3; then
        rm -f "$T/$id.png" "$T/$id-settled.png" "$T/$id.build.json" "$T/$id-settled.build.json"
        contam "$id" "popover $ns closed before the settled capture landed"
        continue
      fi
      key Escape; sleep 1 ;;
    snap-preview)
      # BL10035: a stand-in session has no compositor motion to capture; the step is skipped, never run
      if skip_if_stub "$id"; then continue; fi
      # BL5046: the snap preview captured mid-drag (a window dragged toward the left edge shows the
      # destination before release) and a settled frame after the release, where the window has snapped to
      # the half. The drag runs in the background so the grab lands while the button is held.
      #
      # BL5321 loop #89 (review 2026-12-17-2046, 1/5: "Snap preview cannot be assessed. Capture timing and
      # interaction failure cannot be distinguished"): the two captures showed a BARE DESKTOP with the
      # pointer at the left edge and, settled, the launcher grid. Both are interaction failures the step
      # caused itself. It pressed Super+Down before dragging, and Super+Down on a window that is not
      # maximised MINIMISES it (compositor/src/windows/mod.rs, RestoreAction::Minimise), so the window was
      # gone before the drag began; the drag then pressed the wallpaper at a guessed point, and the chord
      # that followed had no focused window, which opens the launcher. The step now proves there is a
      # window to drag before it spends a capture on one, un-maximises only a window that fills the work
      # area, and names the reason in the run log when there is nothing to capture.
      clean_up
      _reg="$XDG_RUNTIME_DIR/sankasi/windows.json"
      # 1. a window to drag: launch Files and wait for the registry to name it, relaunching once. The old
      #    poll counted windows.json entries with a fixed 4 s sleep first and never said what it found.
      _win=0
      for _launch in 1 2; do
        ( steady sankasi-files >/dev/null 2>&1 & echo $! > /tmp/t1 )
        for _sw in $(seq 1 40); do
          python3 -I "$HERE/tour-snap.py" present "$_reg" >/dev/null 2>&1 && { _win=1; break; }
          sleep 0.5
        done
        [ "$_win" = 1 ] && break
        echo "snap-preview: launch $_launch put no window in the registry; relaunching" >&2
        pkill -x sankasi-files 2>/dev/null; sleep 1
      done
      if [ "$_win" != 1 ]; then
        rm -f "$T/$id.png" "$T/$id-settled.png" "$T/$id.build.json" "$T/$id-settled.build.json"
        contam "$id" "no Files window ever appeared in the window registry (launched twice, 0 windows): the capture would be a drag with nothing to drag — an interaction failure, not capture timing"
        kill "$(cat /tmp/t1)" 2>/dev/null
        continue
      fi
      echo "snap-preview: before the drag: $(python3 -I "$HERE/tour-snap.py" state "$_reg" 2>/dev/null)" >&2
      # 2. un-maximise only a window that fills the work area: that is the one case Super+Down restores.
      #    On a normal floating window it minimises (BL5321 loop #89), which is how the desktop went bare.
      if python3 -I "$HERE/tour-snap.py" fills "$_reg" 1920 >/dev/null 2>&1; then
        key super+down; sleep 1
        python3 -I "$HERE/tour-snap.py" present "$_reg" >/dev/null 2>&1 \
          || { rm -f "$T/$id.png" "$T/$id-settled.png"; contam "$id" "Super+Down minimised the window instead of restoring it: no window left to drag"; kill "$(cat /tmp/t1)" 2>/dev/null; continue; }
        echo "snap-preview: restored from maximised: $(python3 -I "$HERE/tour-snap.py" state "$_reg" 2>/dev/null)" >&2
      fi
      # 3. the drag: up to three attempts, each reading the point the registry names FRESH (the window may
      #    have moved since the last release), and the grab waits for the compositor to REPORT the
      #    destination (the registry's snap_preview) rather than guessing a time inside the dwell. There is
      #    no guessed grab point any more: a registry that names no window means there is nothing to drag.
      _pv=0
      for _try in 1 2 3; do
        _grab=$(python3 -I "$HERE/tour-snap.py" grab "$_reg" 2>/dev/null) || _grab=""
        if [ -z "$_grab" ]; then
          echo "snap-preview: attempt $_try found no window in the registry; the window went away mid-step" >&2
          sleep 1
          continue
        fi
        set -- $_grab; _gx=${1:-960}; _gy=${2:-80}
        echo "snap-preview: attempt $_try dragging from ($_gx, $_gy) to (16, 540)" >&2
        # the endpoint x=16 lands within the 32 px left-edge snap zone, and the 6000 ms DWELL holds the
        # button there before release: with a uniform 20-step move the pointer is in the zone only for the
        # last step (~130 ms), so any fixed grab time missed the preview.
        ( timeout 30 python3 -I "$INPUT_DIR/sk-click.py" drag "$_gx" "$_gy" 16 540 2600 6000 >/dev/null 2>&1 & echo $! > /tmp/t2 )
        for _i in $(seq 1 25); do
          if python3 -I "$HERE/tour-snap.py" preview "$_reg" >/dev/null 2>&1; then _pv=1; break; fi
          sleep 0.2
        done
        [ "$_pv" = 1 ] && break
        echo "snap-preview: attempt $_try lit no destination; waiting for that drag to end" >&2
        _pid=$(cat /tmp/t2 2>/dev/null)
        [ -n "$_pid" ] && while kill -0 "$_pid" 2>/dev/null; do sleep 0.5; done
        sleep 1
      done
      [ "$_pv" = 1 ] || echo "snap-preview: three drags lit no destination (the registry never reported a snap zone); the mid-drag frame shows the fallback state" >&2
      shot "$id" 0 nopark   # the pointer is NOT parked: it stays in the zone, as evidence of the drag
      # 4. the settled frame: the window in its half. The release is ~8.5 s after the drag started; the poll
      #    waits for the window to sit at the left edge (up to 6 s) so the frame is the snapped result.
      sleep 2; _sn=0
      for _i in $(seq 1 30); do
        if python3 -I "$HERE/tour-snap.py" snapped "$_reg" 2 >/dev/null 2>&1; then _sn=1; break; fi
        sleep 0.2
      done
      if [ "$_sn" != 1 ]; then
        # BL9964 (review0714/invoked-overlays-blank): when the release never snapped the window, the chord
        # does (a tap - reliable in the two-windows step every loop). It is sent only while a window is
        # focused: Super with no focused window opens the launcher, which is what the settled capture showed
        # in loops #84 to #89. The decision is taken BEFORE the grab, so the settled frame is shot once.
        key super+left; sleep 1
        for _i in $(seq 1 15); do
          if python3 -I "$HERE/tour-snap.py" snapped "$_reg" 2 >/dev/null 2>&1; then _sn=1; break; fi
          sleep 0.2
        done
        [ "$_sn" = 1 ] || echo "snap-preview: neither the release nor Super+Left put the window in the left half; the settled capture shows the fallback state" >&2
      fi
      key Escape; sleep 0.5   # no overlay (launcher, overview) may sit over the settled frame
      shot "$id-settled" 0
      kill "$(cat /tmp/t1)" 2>/dev/null
      sleep 1 ;;
    browse-url)
      # BL5205: open a browser, type a URL into the address bar with real key events through the compositor, press Enter, wait for the page,
      # capture.
      # BL5589: the page is served by the tour itself on 127.0.0.1 (tour-web.py), so no host needs a network (a test VM has none on purpose). The
      # compositor's inspect report does not carry Firefox's own window, so the proof is the server's log: a request for "/" from Firefox
      # exists only if the typed address reached the browser, was fetched and loaded. arg is the page's name (example.com) shown to the reader.
      if ! command -v firefox >/dev/null 2>&1 && ! command -v firefox-esr >/dev/null 2>&1; then
        echo "tour: SKIPPED $id: no web browser is installed on this host" >&2
        echo "$id" >> "$T/tour-skipped.txt"; continue
      fi
      _ff=$(command -v firefox 2>/dev/null || command -v firefox-esr)
      clean_up
      # no browser of an earlier run may still be up: its window would pass for this one and hold the profile
      pkill -x firefox-esr 2>/dev/null; pkill -x firefox 2>/dev/null; sleep 3
      _wport=8765; _wlog="$T/tour-web.log"; rm -f "$_wlog"
      fuser -k "$_wport/tcp" >/dev/null 2>&1; sleep 1   # a server left from an earlier run would keep the port and write to another log
      ( python3 -I "$HERE/tour-web.py" "$_wport" "$_wlog" >/dev/null 2>&1 & echo $! > /tmp/tour-web.pid )
      # a clean profile that skips the first-run pages, so the window is the browser and nothing else
      _prof="$T/ff-profile"; rm -rf "$_prof"; mkdir -p "$_prof"
      printf '%s\n' 'user_pref("browser.shell.checkDefaultBrowser", false);' 'user_pref("browser.aboutwelcome.enabled", false);' \
        'user_pref("startup.homepage_welcome_url", "");' 'user_pref("startup.homepage_welcome_url.additional", "");' \
        'user_pref("browser.startup.homepage_override.mstone", "ignore");' 'user_pref("datareporting.policy.dataSubmissionEnabled", false);' \
        'user_pref("toolkit.telemetry.reportingpolicy.firstRun", false);' 'user_pref("browser.startup.page", 0);' 'user_pref("datareporting.policy.firstRunURL", "");' > "$_prof/user.js"
      # BL5617 (loop #44/#46, review 2026-12-15-1741/2054 #45, 1/5): the capture showed Firefox up — frame, title, window
      # controls — and nothing else: no toolbar, no address field, no page, only the wallpaper's blur inside the window.
      # The typed address went to a window that had drawn nothing, the server log stayed empty, and the -failure capture
      # was the blank window itself. Three changes: the tour waits until the browser has DRAWN (its own pixels, measured
      # against the desktop capture of this run's 01-desktop with tour-window-blank.py) before the first click and
      # re-clicks while it is blank; a still-blank window after the retry gets a notify-send toast naming the address,
      # what failed and the next step, so the capture carries an explicit failure and a recovery action instead of a blank
      # window; and after the GET the capture is held until the window's pixels differ from the wallpaper, so the success
      # capture shows the page, not a blank window.
      _blank_script="$HERE/tour-window-blank.py"; _desk_ref="$T/01-desktop.png"
      # the window area in logical px (right two thirds of a 1920 x 1080 screen, below the 28 px bar: the address bar's row)
      _bregion="640 40 1900 1000"
      _ffblank() { # $1 = image: exit 0 when the window area still shows the wallpaper, 1 when it is drawn, 2 when not measured
        local o
        o=$(python3 -I "$_blank_script" "$1" "$_desk_ref" $_bregion 2>/dev/null) || { echo NO_CHECKER; return 2; }
        case "$o" in BLANK*) return 0 ;; DRAWN*) return 1 ;; *) echo NO_CHECKER; return 2 ;; esac
      }
      ( MOZ_ENABLE_WAYLAND=1 "$_ff" --no-remote --profile "$_prof" about:blank >/dev/null 2>&1 & echo $! > /tmp/tour-ff.pid )
      _fw=0
      for _i in $(seq 1 40); do
        if grep -qi 'firefox' "$XDG_RUNTIME_DIR/sankasi/windows.json" 2>/dev/null; then _fw=1; break; fi
        sleep 1
      done
      if [ "$_fw" != 1 ]; then
        contam "$id" "the browser did not open a window within 40 s"
        kill "$(cat /tmp/tour-ff.pid)" "$(cat /tmp/tour-web.pid)" 2>/dev/null; continue
      fi
      # BL5617: the browser has drawn when its window area stops being the wallpaper. Without the desktop reference
      # (no 01-desktop in this run's directory) the old fixed wait is the fallback.
      _ffchrome() { # 0 drawn, 1 still blank after the tries, 2 not measured (fall back to the fixed wait)
        local n o
        [ -f "$_desk_ref" ] || return 2
        for n in $(seq 1 "${TOUR_BROWSER_CHROME_TRIES:-8}"); do
          shot "$id-chrome-probe" 0 >/dev/null 2>&1
          if [ ! -f "$T/$id-chrome-probe.png" ]; then rm -f "$T/$id-chrome-probe.png"; return 2; fi
          _ffblank "$T/$id-chrome-probe.png"; o=$?
          rm -f "$T/$id-chrome-probe.png" "$T/$id-chrome-probe.build.json"
          [ "$o" = 1 ] && return 0
          [ "$o" = 2 ] && return 2
          sleep "${TOUR_BROWSER_WAIT:-30}"
        done
        return 1
      }
      _ffchrome; _chrome=$?; _cwait="${TOUR_BROWSER_WAIT:-30}"   # the verdict is the exit status, not stdout
      case $_chrome in
        0) ;;  # drawn: click at once
        1) echo "tour: $id: the browser window was still blank (only the wallpaper inside) after $((_cwait * 8)) s" >&2 ;;
        *) sleep "$_cwait" ;;  # the old fixed wait: not measured
      esac
      # a click in the address bar gives it the keyboard focus (Ctrl+L alone did not reach a browser that was not yet focused); the address is
      # then typed key by key ("." is KEY_DOT, ":" is Shift+;)
      # a tap of each modifier first: a modifier the compositor still counts as held from an earlier step (the Alt of 45-alt-tab) would turn
      # every typed letter into a chord the browser ignores; a tap sends the release it may be missing
      for _m in alt shift ctrl super; do key "$_m"; done
      # BL5617 (loop #42, defect/50-browse-failure): a bare Super tap IS the launcher toggle — key() taps Super
      # for 0.08 s on purpose precisely because that is what opens the launcher (BL2641) — so releasing a stuck
      # super opened the launcher right before the address was typed, and the keys went to its search field:
      # Firefox never saw the address, the tour-web log stayed empty, and the failure capture showed the
      # launcher's empty grid over the browser (review 2026-12-15-1434 #45). The taps stay (they release stuck
      # chords); the launcher the super tap opens is closed before the first key, and re-checked after the
      # address-bar click in case the click let it come back.
      _lstate=$(tstate); case "$_lstate" in *sankasi-launcher*) close_launcher ;; esac
      click 960 128; sleep 1
      _lstate=$(tstate); case "$_lstate" in *sankasi-launcher*) close_launcher ;; esac
      type_text "localhost:$_wport"
      sleep 1
      key Return
      # BL5617: did the address reach the browser? The log is the proof. When the window measured blank after the first
      # wait the address-bar click and the typing are repeated once (loop #44's window had drawn nothing, so the click
      # landed on wallpaper); when it was drawn or unmeasured the old single wait stands.
      _typed_ok() {
        local n
        for n in $(seq 1 40); do grep -q 'GET / .*[Ff]irefox' "$_wlog" 2>/dev/null && return 0; sleep 1; done
        return 1
      }
      typed_ok=0
      if _typed_ok; then
        typed_ok=1
      else
        sleep "$_cwait"
        _typed_ok && typed_ok=1
      fi
      if [ "$typed_ok" != 1 ] && [ "$_chrome" = 1 ]; then
        echo "tour: $id: re-clicking the address bar and re-typing (the window was blank after the first attempt)" >&2
        _lstate=$(tstate); case "$_lstate" in *sankasi-launcher*) close_launcher ;; esac
        click 960 128; sleep 1
        _lstate=$(tstate); case "$_lstate" in *sankasi-launcher*) close_launcher ;; esac
        type_text "localhost:$_wport"
        key Return
        _typed_ok && typed_ok=1
      fi
      if [ "$typed_ok" != 1 ]; then
        { echo "state: $(tstate)"; python3 -I -c "import json,sys; d=json.load(open(sys.argv[1])); print([(w.get('app_id'),w.get('title'),w.get('focused')) for w in d.get('windows',[])])" "$XDG_RUNTIME_DIR/sankasi/windows.json"; } >>"$T/type.log" 2>&1
        # BL5617 (loop #44): the capture must not be a blank window with no explanation. An explicit, readable toast on
        # the screen — the address that was typed, what failed, and the next step — is part of the capture itself.
        notify-send -a "Tour" -t 30000 "Browser did not load localhost:$_wport" \
          "The address typed into $_ff was not requested: click the address bar, type localhost:$_wport and press Enter." >/dev/null 2>&1
        sleep 2
        # BL5617: the failure capture must show the browser the address was typed into. A launcher up at the grab
        # (re-opened by a late key, or by the tour itself) hides the page and proves nothing (loop #42).
        _lstate=$(tstate); case "$_lstate" in *sankasi-launcher*) close_launcher; sleep 1 ;; esac
        shot "$id-failure" 0   # what the screen showed when it failed (an extra capture only on failure)
        contam "$id" "browse-url: the page was never requested after the address was typed (the server log has no request from Firefox): the typed address did not reach the browser or the page did not load"
        # BL5617: the last try — the browser is restarted straight at the address, so a retried run's own capture can
        # end on the loaded page rather than on the blank window the loop-#44 review scored 1/5.
        kill "$(cat /tmp/tour-ff.pid)" 2>/dev/null
        ( MOZ_ENABLE_WAYLAND=1 "$_ff" --no-remote --profile "$_prof" "localhost:$_wport" >/dev/null 2>&1 & echo $! > /tmp/tour-ff.pid )
        _fw=0
        for _i in $(seq 1 40); do
          if grep -qi 'firefox' "$XDG_RUNTIME_DIR/sankasi/windows.json" 2>/dev/null; then _fw=1; break; fi
          sleep 1
        done
        _typed_ok && echo "tour: $id: the second browser (opened straight at localhost:$_wport) loaded the page" >&2
        kill "$(cat /tmp/tour-ff.pid)" "$(cat /tmp/tour-web.pid)" 2>/dev/null; continue
      fi
      # BL5617: after the GET, hold the capture until the window's pixels are the page's, not the wallpaper's (the VM's
      # browser can answer the request and still show nothing for a while); one more address-bar pass, then capture.
      if [ -f "$_desk_ref" ]; then
        _ffpaint() {
          local n o
          for n in $(seq 1 15); do
            shot "$id-paint-probe" 0 >/dev/null 2>&1
            [ -f "$T/$id-paint-probe.png" ] || { rm -f "$T/$id-paint-probe.png"; return 2; }
            _ffblank "$T/$id-paint-probe.png"; o=$?
            rm -f "$T/$id-paint-probe.png" "$T/$id-paint-probe.build.json"
            [ "$o" = 1 ] && return 0
            [ "$o" = 2 ] && return 2
            sleep 1
          done
          return 1
        }
        _ffpaint
        case $? in
          1) echo "tour: $id: the page loaded but the window stayed blank: one more address-bar pass" >&2
             _lstate=$(tstate); case "$_lstate" in *sankasi-launcher*) close_launcher ;; esac
             click 960 128; sleep 1; type_text "localhost:$_wport"; key Return
             _ffpaint >/dev/null 2>&1 || true ;;
        esac
      fi
      sleep "$settle"
      cap_reset_retry "$id" "$settle" clean
      kill "$(cat /tmp/tour-ff.pid)" "$(cat /tmp/tour-web.pid)" 2>/dev/null; pkill -x firefox-esr 2>/dev/null; pkill -x firefox 2>/dev/null; sleep 2 ;;
    typing-proof)
      # BL5205: type into launcher search and Terminal to prove keyboard works end-to-end.
      # Launcher: open, type "typed-ok", verify it appears in inspect report, capture.
      # Terminal: open, type "echo typed-ok", press Enter, verify the output line
      # "typed-ok" appears in the inspect report, then capture.
      # BL5589: the report is read through tour-report.py (the compositor's inspect socket path of the other helpers, not a guessed one),
      # and "-" is a key sk-press knows (KEY_MINUS): both failed on every host before.
      clean_up
      # --- Launcher typing proof ---
      open_launcher; sleep 1
      for c in t y p e d - o k; do key "$c"; sleep 0.08; done
      sleep 1
      ltyp_ok=0
      for _li in $(seq 1 10); do
        if python3 -I "$HERE/tour-report.py" has "typed-ok" 2>/dev/null; then ltyp_ok=1; break; fi
        sleep 0.5
      done
      # the typed text is what is in the report now: the launcher is cleared again by Escape so the terminal proof starts from none
      if [ "$ltyp_ok" = 1 ]; then shot "$id-launcher" 1.5; fi
      close_launcher
      if [ "$ltyp_ok" != 1 ]; then
        contam "$id" "launcher typing proof failed: 'typed-ok' did not appear in inspect report"
        continue
      fi
      # --- Terminal typing proof ---
      clean_up
      if ! command -v sankasi-terminal >/dev/null 2>&1; then
        echo "tour: SKIPPED the terminal half of $id: sankasi-terminal is not installed on this host" >&2
        cap_reset_retry "$id" "$settle" clean
        continue
      fi
      ( steady sankasi-terminal >/dev/null 2>&1 & echo $! > /tmp/tour.pid ); sleep 4
      # BL5205 reopen fix v2: snapshot the inspect report BEFORE typing so we can
      # prove "typed-ok" appears as NEW output after Enter, not as the typed command
      # text itself (which would match even if Enter never executed).
      # the terminal's text is not in the compositor report either, so the proof is what the typed command does: it creates a file
      # (it exists only if every key reached the shell and Enter ran the command)
      rm -f /tmp/tour-typed-ok
      type_text "touch /tmp/tour-typed-ok"
      key Return; sleep 2
      ttyp_ok=0
      for _tti in $(seq 1 10); do
        if [ -e /tmp/tour-typed-ok ]; then ttyp_ok=1; break; fi
        sleep 0.5
      done
      if [ "$ttyp_ok" != 1 ]; then
        contam "$id" "terminal typing proof failed: the typed command did not run (/tmp/tour-typed-ok was not created)"
        kill "$(cat /tmp/tour.pid)" 2>/dev/null; pkill -x sankasi-terminal 2>/dev/null
        continue
      fi
      rm -f /tmp/tour-typed-ok
      # Capture with terminal showing the verified output
      cap_reset_retry "$id" "$settle" clean
      kill "$(cat /tmp/tour.pid)" 2>/dev/null; pkill -x sankasi-terminal 2>/dev/null; sleep 1 ;;
    *) echo "unknown tour action: $action ($id)" >&2 ;;
  esac
done 3< "$STEPS"
rm -f "$STEPS"
# BL3534: the tour ends as it began: unlocked, with the desktop clean (nothing open)
keep_unlocked || { echo "tour: FAILED: the session is locked at the end of the tour and could not be unlocked" >&2; tour_fail=1; }
clean_up
for a in sankasi-terminal sankasi-files sankasi-settings sankasi-store xterm; do pkill -x "${a:0:15}"; done
ls "$T" | wc -l
# BL1818: a capture that duplicates another one (a step whose action did nothing) fails the tour
python3 -I "$HERE/tour-unique.py" "$T" || { echo "tour: DUPLICATE CAPTURES (a step did nothing): see above" >&2; tour_fail=1; }
# BL2039: the review's build (TOUR_EXPECT_BUILD, the one under review) against every capture's own record; the session's own build when unset
python3 -I "$HERE/tour-builds.py" "$T" --build "${TOUR_EXPECT_BUILD:-$SESSION_BUILD}" || { echo "tour: STALE CAPTURES (not from the build under review): see above" >&2; tour_fail=1; }
# BL2051: the captures whose pixels below the bar equal the previous tour's, marked unchanged (written to unchanged.txt, shown here)
if [ -d "$PREV" ]; then python3 -I "$HERE/tour-unchanged.py" "$T" "$PREV" | tee "$T/unchanged.txt"; fi
# BL4627: shell-surface proof — the launcher, overview, popover, window-menu and
# switcher captures must exist and must differ from the bare desktop (01-desktop).
# Loop 5b on the test laptop shipped 14 captures that were all the bare desktop: the input
# injector had failed silently. tour_shell_proof.py compares pixels and fails loudly.
if python3 -I "$HERE/tour_shell_proof.py" "$T" ${TOUR_SKIP_SHELL_PROOF:+--allow-unreadable}; then :; else
  echo "tour: FAILED: shell surfaces not proven open (see above)" >&2; tour_fail=1;
fi
# BL5149: loud missing-step report — list every manifest step whose capture is
# absent from $T so a partial tour never silently inflates the UI score.
_missing_steps=""
while IFS=$'\t' read -r mid _ _ _ _; do
  [ -f "$T/$mid.png" ] || { [ -f "$T/tour-skipped.txt" ] && grep -qx "$mid" "$T/tour-skipped.txt"; } || _missing_steps="$_missing_steps $mid"
done < <(python3 -I -c '
import json, sys
for s in json.load(open(sys.argv[1]))["steps"]:
    print("\t".join([s["id"], s["action"], str(s.get("arg", "")) or "-", str(s.get("settle", 2.5)), s.get("expect", "clean")]))
' "$MANIFEST")
if [ -n "$_missing_steps" ]; then
  echo "tour: MISSING CAPTURES:${_missing_steps}" >&2
  tour_fail=1
fi
[ "$tour_fail" = 0 ] || { echo "tour: FAILED (contaminated or duplicate captures)" >&2; exit 1; }
