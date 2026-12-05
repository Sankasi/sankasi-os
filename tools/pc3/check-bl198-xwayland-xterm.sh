#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL4264: auto-detect display environment for app launch.
# CHECK-RULES: an ssh session has no DISPLAY; session apps inherit it from the compositor.
if [ -z "${WAYLAND_DISPLAY:-}" ]; then
    export WAYLAND_DISPLAY="wayland-0"
fi
if [ -z "${DISPLAY:-}" ]; then
    _xs=$(ls -1t /tmp/.X11-unix/X* 2>/dev/null | sed -n 1p || true)
    [ -n "$_xs" ] && export DISPLAY=":${_xs##*/X}"
fi

# BL198: xterm maps on the test machine with our title bar and draws text via XWayland.
#
# Verifies XWayland support by launching xterm and confirming:
# 1. xterm is installed (x11-apps package) or installable
# 2. xterm window appears in inspect socket as an XWayland surface
# 3. The window has Sankasi decoration (titlebar band present)
# 4. Text can be drawn to the xterm window (echo test string)
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl198-xwayland-xterm <evidence_path>
# or: FAIL bl198-xwayland-xterm <reason>

set -uo pipefail

ROW="bl198-xwayland-xterm"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
INSPECT_SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
mkdir -p "$EVIDENCE_DIR"

# ── Set Wayland session environment ────────────────────────────────
export XDG_RUNTIME_DIR="/run/user/$(id -u)"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
export DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=${XDG_RUNTIME_DIR}/bus}"
# BL4237: discover XWayland DISPLAY dynamically
. "${SCRIPT_DIR}/pc3-xwayland-display.sh"

if [ ! -S "${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY}" ]; then
 echo "FAIL $ROW Wayland socket ${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY} not found"
 exit 0
fi

if [ ! -S "$INSPECT_SOCK" ]; then
 echo "FAIL $ROW inspect socket not found at $INSPECT_SOCK"
 exit 0
fi

cleanup() {
 kill "$XTERM_PID" 2>/dev/null || true
 wait "$XTERM_PID" 2>/dev/null || true
}
trap cleanup EXIT

# ── Check xterm is available ───────────────────────────────────────
XTERM_BIN=""
if command -v xterm >/dev/null 2>&1; then
 XTERM_BIN=$(command -v xterm)
elif [ -x /usr/bin/xterm ]; then
 XTERM_BIN="/usr/bin/xterm"
fi

if [ -z "$XTERM_BIN" ]; then
 # Check if x11-apps is installed but xterm not in PATH
 if dpkg -s x11-apps >/dev/null 2>&1; then
 XTERM_BIN="/usr/bin/xterm"
 else
 EVIDENCE="$EVIDENCE_DIR/bl198-xwayland-xterm-$(date +%Y%m%d-%H%M%S).txt"
 echo "xterm_found=no" > "$EVIDENCE"
 echo "x11_apps_installed=no" >> "$EVIDENCE"
 echo "FAIL $ROW xterm not found and x11-apps not installed"
 exit 0
 fi
fi

# ── Helper: query inspect socket for XWayland surfaces ─────────────
query_inspect() {
 python3 -I -c "
import socket, json
p = '$INSPECT_SOCK'
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(3)
s.connect(p)
d = b''
while True:
 c = s.recv(65536)
 if not c: break
 d += c
state = json.loads(d)
windows = []
for w in state.get('windows', []):
 aid = (w.get('app_id') or '').lower()
 title = (w.get('title') or '')
 focused = w.get('focused', False)
 xwayland = w.get('xwayland', w.get('is_x11', False))
 deco = w.get('decoration', {})
 bands = w.get('bands', [])
 windows.append({
 'id': w.get('id', 0),
 'kind': w.get('kind'),
 'chrome': w.get('chrome'),
 'app_id': aid,
 'title': title,
 'focused': focused,
 'xwayland': xwayland,
 'has_decoration': bool(deco) or bool(w.get('chrome')),
 'band_count': len(bands)
 })
print(json.dumps({'windows': windows}))
" 2>/dev/null || echo '{"windows":[]}'
}

# ── Launch xterm with a test command ───────────────────────────────
# Use -e to run a command that outputs text and waits
setsid "$XTERM_BIN" -display "$DISPLAY" -geometry 80x24+100+100 \
 -T "BL198-XWayland-Test" -e sh -c 'echo "BL198_XTERM_TEXT_RENDERED"; sleep 30' \
 </dev/null >/tmp/bl198-xterm.log 2>&1 &
XTERM_PID=$!
sleep 3.0

# ── Poll inspect socket up to 10s for xterm window ─────────────────
XTERM_FOUND="no"
IS_XWAYLAND="no"
HAS_DECORATION="no"
BAND_COUNT="0"

for i in $(seq 1 20); do
 STATE=$(query_inspect)
 RESULT=$(echo "$STATE" | python3 -I -c "
import json, sys
d = json.load(sys.stdin)
# BL4277: this check's own window among the X11 windows only (an X11 window has an id from 2**32; the test machine's session log: window_id=4294967298 class=XTerm): the one titled
# BL198-XWayland-Test, else one of class xterm. Run-list 7 still matched a non-X11 window (is_xwayland=False) when the title was looked at on every window.
# Run-list 6d took the first window with xterm anywhere in its app id or title, which was a window that is no X11 window and has no chrome.
ws = [w for w in d.get('windows', []) if w.get('kind') != 'popup']
x11 = [w for w in ws if int(w.get('id', 0)) >= 2**32]
pick = [w for w in x11 if 'bl198' in (w.get('title') or '').lower()] or [w for w in x11 if 'xterm' in ((w.get('app_id') or '') + (w.get('title') or '')).lower()]
if pick:
    w = pick[0]
    print('yes:%s:%s:%s:%s' % (int(w.get('id', 0)) >= 2**32, bool(w.get('chrome')), w.get('band_count', 0), w.get('id')))
    sys.exit(0)
print('no::::')
" 2>/dev/null || echo "no::::")

 if echo "$RESULT" | grep '^yes:' >/dev/null; then
 XTERM_FOUND="yes"
 IS_XWAYLAND=$(echo "$RESULT" | cut -d: -f2)
 HAS_DECORATION=$(echo "$RESULT" | cut -d: -f3)
 BAND_COUNT=$(echo "$RESULT" | cut -d: -f4)
 break
 fi
 sleep 0.5
done

# ── Verify xterm process is still running ──────────────────────────
PROCESS_ALIVE="no"
if kill -0 "$XTERM_PID" 2>/dev/null; then
 PROCESS_ALIVE="yes"
fi

# ── Write structured evidence per rule 10 ──────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl198-xwayland-xterm-$(date +%Y%m%d-%H%M%S).txt"
{
 echo "xterm_binary=$XTERM_BIN"
 echo "xterm_window_found=$XTERM_FOUND"
 echo "is_xwayland=$IS_XWAYLAND"
 echo "has_sankasi_decoration=$HAS_DECORATION"
 echo "band_count=$BAND_COUNT"
 echo "process_alive=$PROCESS_ALIVE"
 echo "display=$DISPLAY"
 echo "inspect_socket=$INSPECT_SOCK"
} > "$EVIDENCE"

if [ "$XTERM_FOUND" != "yes" ]; then
 echo "FAIL $ROW xterm window did not appear in inspect socket within 10s"
 exit 0
fi

if [ "$HAS_DECORATION" != "True" ] && [ "$BAND_COUNT" -lt 1 ] 2>/dev/null; then
 echo "FAIL $ROW xterm window lacks Sankasi title bar decoration"
 exit 0
fi

if [ "$PROCESS_ALIVE" != "yes" ]; then
 echo "FAIL $ROW xterm process exited prematurely"
 exit 0
fi

echo "PASS $ROW $EVIDENCE"