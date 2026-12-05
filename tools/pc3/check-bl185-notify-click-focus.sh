#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL185: Clicking a notification or its action focuses/opens the sending app.
#
# Standalone the test machine measured verification per CHECK-RULES.md.
# 1. Launch xterm as the "sending app" (known app_id, easy to detect focus).
# 2. Send a notification via notify-send with an action button.
# 3. Wait for the toast to appear in the inspect socket.
# 4. Click the notification toast (or its action button) via sk-click.
# 5. Assert that xterm is now the focused window in the inspect report.
#
# PASS only when the behaviour itself is observed (Rule 10, 13).
# Outputs exactly: PASS bl185-notify-click-focus <evidence_path>
# or: FAIL bl185-notify-click-focus <reason>

set -euo pipefail

ROW="bl185-notify-click-focus"
SK_PRESS="/usr/local/bin/sk-press"
SCREENSHOTS_DIR="$HOME/Pictures/Screenshots"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$SCREENSHOTS_DIR" "$EVIDENCE_DIR"

# ── Set Wayland session environment for plain-ssh execution ────────
export XDG_RUNTIME_DIR="/run/user/$(id -u)"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
# BL4237: discover XWayland DISPLAY dynamically
. "${SCRIPT_DIR}/pc3-xwayland-display.sh"
export DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=${XDG_RUNTIME_DIR}/bus}"

if [ ! -S "${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY}" ]; then
    echo "FAIL $ROW Wayland socket ${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY} not found"
    exit 0
fi

if [ ! -x "$SK_PRESS" ]; then
    echo "FAIL $ROW sk-press not found at $SK_PRESS"
    exit 0
fi

cleanup() {
    kill "$XTERM_PID" 2>/dev/null || true
    wait "$XTERM_PID" 2>/dev/null || true
}
trap cleanup EXIT

# Query inspect socket for window state.
inspect_query() {
    timeout 5 python3 -I -c "
import socket, sys, os
sock = os.environ.get('INSPECT_SOCK', '$SOCK_PATH')
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(4.0)
try:
    s.connect(sock)
    data = b''
    while True:
        chunk = s.recv(65536)
        if not chunk: break
        data += chunk
    s.close()
    sys.stdout.buffer.write(data)
except Exception as e:
    print(f'inspect error: {e}', file=sys.stderr)
    sys.exit(1)
" 2>/dev/null || echo ""
}

# Find the focused window's app_id from inspect JSON.
get_focused_app() {
    local json="$1"
    [ -z "$json" ] && { echo ""; return; }
    python3 -I -c "
import json, sys
try:
    data = json.loads(sys.stdin.read())
except:
    print(''); sys.exit(0)
for w in data.get('windows', []):
    if w.get('focused'):
        print((w.get('app_id') or ''))
        sys.exit(0)
print('')
" <<< "$json" 2>/dev/null || echo ""
}

# Find notification toast bounds from inspect JSON.
get_notification_bounds() {
    local json="$1"
    [ -z "$json" ] && { echo ""; return; }
    python3 -I -c "
import json, sys
try:
    data = json.loads(sys.stdin.read())
except:
    print(''); sys.exit(0)
# BL4185 / BL4240: the toast is the layer band 'sankasi-toast' (mapped at all times, 580,28 380x368 at idle on the test machine): its first card is at the band's top
for b in data.get('bands', []):
    if b.get('namespace') == 'sankasi-toast':
        bb = b.get('bounds') or {}
        if bb.get('w', 0) > 0 and bb.get('h', 0) > 0:
            print('%d,%d' % (bb['x'] + bb['w'] // 2, bb['y'] + 40))  # (no double quotes in here: this is inside bash's double-quoted -c string)
            sys.exit(0)
for w in data.get('windows', []):
    aid = (w.get('app_id') or '').lower()
    kind = w.get('kind', '').lower()
    title = (w.get('title') or '').lower()
    # Notification toasts may be identified by app_id containing 'notification',
    # or kind='popup' with notification-related content.
    if 'notification' in aid or 'notification' in title or \
       ('popup' in kind and ('notify' in aid or 'toast' in aid)):
        bounds = w.get('bounds', {})
        x = bounds.get('x', 0)
        y = bounds.get('y', 0)
        bw = bounds.get('w', 0)
        bh = bounds.get('h', 0)
        if bw > 0 and bh > 0:
            # Click centre of the toast.
            cx = x + bw // 2
            cy = y + bh // 2
            print(f'{cx},{cy}')
            sys.exit(0)
# Fallback: look for any popup near the top-right (typical toast position).
for w in data.get('windows', []):
    kind = w.get('kind', '').lower()
    bounds = w.get('bounds', {})
    x = bounds.get('x', 0)
    y = bounds.get('y', 0)
    bw = bounds.get('w', 0)
    bh = bounds.get('h', 0)
    if 'popup' in kind and bw > 100 and bh > 30 and y < 200 and x > 1000:
        cx = x + bw // 2
        cy = y + bh // 2
        print(f'{cx},{cy}')
        sys.exit(0)
print('')
" <<< "$json" 2>/dev/null || echo ""
}

# ── Step 1: Launch xterm as the "sending app" ─────────────────────────────
XTERM_BIN=""
for candidate in /usr/bin/xterm /usr/local/bin/xterm; do
    if [ -x "$candidate" ]; then
        XTERM_BIN="$candidate"
        break
    fi
done

if [ -z "$XTERM_BIN" ]; then
    echo "FAIL $ROW xterm not found (needed as the notification-sending app)"
    exit 0
fi

"$XTERM_BIN" -e "sleep 300" &
XTERM_PID=$!
sleep 2

# Verify xterm window appeared.
INSPECT_XTERM="$(inspect_query)"
XTERM_APP=$(get_focused_app "$INSPECT_XTERM")
echo "$ROW: xterm launched, focused app_id=$XTERM_APP"

# ── Step 2: Focus something else so we can detect focus change ────────────
# Press Super_L to open launcher (shifts focus away from xterm).
sudo -n "$SK_PRESS" Super_L 2>/dev/null || true
sleep 0.5
sudo -n "$SK_PRESS" Escape 2>/dev/null || true
sleep 1.0

INSPECT_BEFORE="$(inspect_query)"
FOCUSED_BEFORE=$(get_focused_app "$INSPECT_BEFORE")
echo "$ROW: focused app before notification click: $FOCUSED_BEFORE"

# BL4240: with Do Not Disturb in force the daemon shows no toast to click (pc3-dnd.sh turns it off for the run and restores it)
. "${SCRIPT_DIR}/pc3-dnd.sh"
pc3_dnd_off

# ── Step 3: Send a notification with an action ────────────────────────────
# Timestamps of every step from here to the click (the test machine 3 Dec 08:15: 36 s passed between the send and the press, which the toast did not outlive).
ts() { echo "$ROW: t=$(date -u +%H:%M:%S.%N | cut -c1-12) $*"; }
T0=$(date +%s.%N)
ts "send"
# notify-send BLOCKS while a notification it sent with an action (-A) is open (libnotify 0.8: it waits for the action or the close and prints the action name), so
# the old call returned only when the toast timed out and the click came after it (the test machine 3 Dec: sent :09, toast closed :39, press :45). It runs in the background here,
# and the toast lives 20 s (a toast lasts 5 s by default, and the toast SURFACE stays mapped with an empty buffer after it, so a late click lands on nothing).
notify-send \
    -t 20000 \
    -a "xterm" \
    -u normal \
    -i dialog-information \
    -A "open=Open App" \
    "BL185 Test" \
    "Click this notification to focus xterm." >"${EVIDENCE_DIR}/bl185-notify-send.txt" 2>&1 &
NOTIFY_PID=$!
ts "sent (notify-send pid $NOTIFY_PID running in the background)"
trap 'kill "$NOTIFY_PID" 2>/dev/null || true; cleanup' EXIT
sleep 1

# ── Step 4: Find and click the notification toast ─────────────────────────
INSPECT_TOAST="$(inspect_query)"
ts "inspect report read"
echo "$INSPECT_TOAST" > "${EVIDENCE_DIR}/bl185-inspect-toast.json"

TOAST_COORDS=$(get_notification_bounds "$INSPECT_TOAST")
echo "$ROW: notification toast coords: $TOAST_COORDS"

if [ -z "$TOAST_COORDS" ]; then
    # Try taking a screenshot and looking for the toast visually.
    BEFORE_COUNT=$(ls -1 "$SCREENSHOTS_DIR"/Screenshot*.png 2>/dev/null | wc -l || echo 0)
    timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true
    NEWEST=""
    for _i in $(seq 1 50); do
        CUR=$(ls -1 "$SCREENSHOTS_DIR"/Screenshot*.png 2>/dev/null | wc -l || echo 0)
        if [ "$CUR" -gt "$BEFORE_COUNT" ]; then
            NEWEST=$(ls -1t "$SCREENSHOTS_DIR"/Screenshot*.png 2>/dev/null | sed -n 1p)
            break
        fi
        sleep 0.1
    done
    if [ -n "$NEWEST" ]; then
        cp "$NEWEST" "${EVIDENCE_DIR}/bl185-toast-screenshot.png" 2>/dev/null || true
    fi
    echo "FAIL $ROW notification toast not found in inspect socket; evidence=${EVIDENCE_DIR}/bl185-inspect-toast.json"
    exit 0
fi

# Click the toast.
TX=$(echo "$TOAST_COORDS" | cut -d, -f1)
TY=$(echo "$TOAST_COORDS" | cut -d, -f2)
# BL4275: the bounds are logical px; the old call had no "click" subcommand and no scale
. "${SCRIPT_DIR}/pc3-px.sh"
# one conversion (each px_* call reads the inspect report again), then the click at once
CLICK_DEVICE=$(px_device "$TX" "$TY")
ts "clicking the toast at logical ($TX,$TY) = device $CLICK_DEVICE, $(awk -v a="$(date +%s.%N)" -v b="$T0" 'BEGIN{printf "%.1f", a-b}') s after the send"
python3 -I "$PX_INJECT" click $CLICK_DEVICE 2>/dev/null || true
ts "clicked"
sleep 2

# ── Step 5: Assert xterm is now focused ───────────────────────────────────
INSPECT_AFTER="$(inspect_query)"
echo "$INSPECT_AFTER" > "${EVIDENCE_DIR}/bl185-inspect-after-click.json"

FOCUSED_AFTER=$(get_focused_app "$INSPECT_AFTER")
echo "$ROW: focused app after notification click: $FOCUSED_AFTER"

EVIDENCE="$EVIDENCE_DIR/bl185-notify-click-focus-$(date +%Y%m%d-%H%M%S).txt"
cat > "$EVIDENCE" <<EOF
xterm_binary=$XTERM_BIN
focused_before=$FOCUSED_BEFORE
focused_after=$FOCUSED_AFTER
toast_coords=$TOAST_COORDS
inspect_toast=${EVIDENCE_DIR}/bl185-inspect-toast.json
inspect_after=${EVIDENCE_DIR}/bl185-inspect-after-click.json
EOF

# Check if xterm (or a related app_id) is now focused.
if echo "$FOCUSED_AFTER" | grep -iE 'xterm|terminal' >/dev/null; then
    echo "PASS $ROW $EVIDENCE"
else
    echo "FAIL $ROW clicking notification did not focus xterm (focused=$FOCUSED_AFTER); evidence=$EVIDENCE"
fi