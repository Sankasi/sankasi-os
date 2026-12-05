#!/usr/bin/env bash
# TB5: running and pinned app icons in the bar; a click switches to the app or launches it.
#
# Setup: Files running (started here if needed), Terminal pinned but not running (a running one is closed first).
# 1. The bar layout (top-bar-layout.json, which carries app/running/pinned/active per app icon) has Files running and
#    Terminal pinned and not running.
# 2. Click Files' icon (x from `bx appicon files`, y = BAR_CENTRE_Y). Its window state on the compositor inspect socket
#    changes as the bar's rule says: focused window -> minimized; minimized -> restored and focused; unfocused -> focused. The
#    topbar-debug log names the action it sent. A second click flips it back (restore after minimize).
# 3. Click Terminal's icon: topbar-debug says "launched pinned", a Terminal window maps (inspect socket), and the layout
#    now shows Terminal running (the dot) and still pinned.
# Coordinator runs this on the test machine; never run it yourself.
#
# Outputs exactly: PASS TB5 <summary> or FAIL TB5 <reason> (with topbar-debug lines on FAIL)

set -uo pipefail
ROW="TB5"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
. "${SCRIPT_DIR}/bar-layout.sh"
test -f "$SCRIPT_DIR/app-debug.sh" && . "$SCRIPT_DIR/app-debug.sh"
app_debug_on topbar
app_debug_dump_on_fail

CLICK="${SCRIPT_DIR}/pc3-click.py"
SK_PRESS="/usr/local/bin/sk-press"
LOG="$HOME/.local/state/sankasi/topbar-debug.log"
STARTED=""
cleanup() { for p in $STARTED; do kill "$p" 2>/dev/null; done; pkill -x sankasi-terminal 2>/dev/null; app_debug_off; true; }
trap cleanup EXIT
fail() { echo "FAIL $ROW $1"; exit 1; }

[ -n "${WAYLAND_DISPLAY:-}" ] || fail "WAYLAND_DISPLAY not set"
[ -x "$SK_PRESS" ] || fail "sk-press not found at $SK_PRESS"
[ -f "$BAR_LAYOUT_FILE" ] || fail "bar layout file missing ($BAR_LAYOUT_FILE)"
command -v sankasi-files >/dev/null || fail "sankasi-files not installed"
command -v sankasi-terminal >/dev/null || fail "sankasi-terminal not installed"

# icon_state APP -> "running pinned active" (true/false words) from the layout file, or nothing
icon_state() {
    python3 -I -c "
import json, sys
for e in json.load(open(sys.argv[1])):
    if e['kind'] == 'appicon' and sys.argv[2] in e.get('app', '').lower():
        print(str(e.get('running')).lower(), str(e.get('pinned')).lower(), str(e.get('active')).lower()); break
" "$BAR_LAYOUT_FILE" "$1" 2>/dev/null
}
# win_state APP -> "focused minimized" of the first top-level window whose app_id contains APP, or "none"
win_state() {
    python3 -I -c "
import socket, json, os, sys
p = compositor_sock()
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM); s.settimeout(5); s.connect(p)
d = b''
while True:
    c = s.recv(65536)
    if not c: break
    d += c
for w in json.loads(d).get('windows', []):
    if w.get('kind') != 'popup' and sys.argv[1] in (w.get('app_id') or '').lower():
        print(str(w.get('focused')).lower(), str(w.get('minimized')).lower()); sys.exit(0)
print('none')
" "$1" 2>/dev/null
}
wait_for() { # command... -> 0 when it succeeds within 10 s
    local i
    for i in $(seq 1 40); do "$@" && return 0; sleep 0.25; done
    return 1
}
files_running() { [ "$(icon_state files | cut -d' ' -f1)" = true ]; }
term_stopped() { pgrep -x sankasi-terminal >/dev/null && return 1; [ "$(icon_state terminal | cut -d' ' -f1)" = false ]; }
term_running() { [ "$(icon_state terminal | cut -d' ' -f1)" = true ]; }

"$SK_PRESS" escape 2>/dev/null || true
pkill -x sankasi-terminal 2>/dev/null
if ! files_running; then
    sankasi-files >/dev/null 2>&1 &
    STARTED="$STARTED $!"
fi
wait_for files_running || fail "Files never showed as running in the bar layout (state: $(icon_state files))"
wait_for term_stopped || fail "Terminal is not 'pinned and not running' (layout: $(icon_state terminal); no appicon with 'terminal' means it is not pinned)"
[ "$(icon_state terminal | cut -d' ' -f2)" = true ] || fail "Terminal's icon is not pinned (layout: $(icon_state terminal))"

# ---- click Files
FX=$(bx appicon files) || exit 1
BEFORE=$(win_state files)
[ "$BEFORE" != none ] || fail "no Files window on the inspect socket"
: > "$LOG"
python3 -I "$CLICK" click "$FX" "$BAR_CENTRE_Y" || fail "sk-click failed at $FX,$BAR_CENTRE_Y"
sleep 1.2
AFTER=$(win_state files)
case "$BEFORE" in
    "true false") WANT="true true";;       # focused -> minimized
    *"true") WANT="true false";;           # minimized -> restored and focused
    *) WANT="true false";;                 # unfocused -> focused
esac
# a focused window that is minimized reads "true true" or "false true" depending on the compositor: accept minimized for the first case
if [ "$BEFORE" = "true false" ]; then
    echo "$AFTER" | grep " true$" >/dev/null || fail "clicking the focused Files icon did not minimize it (before '$BEFORE', after '$AFTER')"
else
    [ "$AFTER" = "true false" ] || fail "clicking Files' icon did not bring Files forward (before '$BEFORE', after '$AFTER', wanted '$WANT')"
fi
grep -a -q "action .* for window" "$LOG" || fail "the bar logged no action for the Files click (icon at x=$FX)"

# ---- click Files again: it flips back
python3 -I "$CLICK" click "$FX" "$BAR_CENTRE_Y" || fail "second sk-click failed"
sleep 1.2
AGAIN=$(win_state files)
[ "$AGAIN" != "$AFTER" ] || fail "a second click on the Files icon changed nothing (state stayed '$AFTER')"

# ---- click Terminal's pinned icon: it launches
TX=$(bx appicon terminal) || exit 1
: > "$LOG"
python3 -I "$CLICK" click "$TX" "$BAR_CENTRE_Y" || fail "sk-click failed at $TX,$BAR_CENTRE_Y"
wait_for term_running || fail "Terminal did not start within 10 s of clicking its pinned icon (layout: $(icon_state terminal); log: $(grep -a 'launched pinned\|not running' "$LOG" | tail -1))"
grep -a -q "launched pinned" "$LOG" || fail "the Terminal window appeared but the bar did not log a pinned launch"
[ "$(win_state terminal)" != none ] || fail "the layout shows Terminal running but the inspect socket has no Terminal window"
[ "$(icon_state terminal | cut -d' ' -f2)" = true ] || fail "Terminal lost its pin after launching (layout: $(icon_state terminal))"

# evidence: the bar with the launched Terminal's running dot (grim, 10 s limit)
SHOT_DIR="$HOME/Pictures/Screenshots"; mkdir -p "$SHOT_DIR"
SHOT="$SHOT_DIR/tb5-icons-$(date +%s).png"
timeout 10 grim "$SHOT" 2>/dev/null
[ -s "$SHOT" ] || fail "no screenshot was written (grim)"

echo "PASS $ROW Files click: '$BEFORE' -> '$AFTER' -> '$AGAIN'; the pinned Terminal icon launched it and it now shows running (pinned) ($SHOT)"
exit 0
