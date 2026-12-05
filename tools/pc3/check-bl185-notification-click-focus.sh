#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock (exactly once; _PC3_INPUT_LOCK_FD guards re-entry)
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL185: Clicking a notification or its action focuses/opens the sending app.
#
# the test machine standalone check verifies:
# 1. Send a notification with actions via notify-send from a known app_name
# 2. Wait for the toast to appear in the bar (inspect socket bands[])
# 3. Click the toast body region using sk-click at the bar's notification element x
# 4. Verify the compositor activation request file appears at
#    $XDG_RUNTIME_DIR/sankasi/activate/<app_name> within 3 seconds
#
# PASS only when the activation file is observed after clicking the toast,
# proving the click-to-focus behaviour works end-to-end. "Notification sent"
# alone is not a PASS (CHECK-RULES.md rule 13).
#
# Run on the test machine over ssh as user sankasi with WAYLAND_DISPLAY=wayland-0.
# Outputs exactly: PASS bl185-notif-click <evidence_path>
#              or: FAIL bl185-notif-click <reason>

set -uo pipefail

ROW="bl185-notif-click"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
ACTIVATE_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/activate"
LAYOUT_FILE="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/top-bar-layout.json"
SK_CLICK="${SCRIPT_DIR}/pc3-click.py"
TEST_APP_NAME="BL185TestApp"

mkdir -p "$EVIDENCE_DIR"

# ── Pre-flight checks ────────────────────────────────────────────
if [ ! -x "$SK_CLICK" ]; then
    echo "FAIL $ROW sk-click not found at $SK_CLICK"
    exit 0
fi

if [ ! -S "$SOCK_PATH" ]; then
    echo "FAIL $ROW inspect socket not found at $SOCK_PATH"
    exit 0
fi

if ! command -v notify-send >/dev/null 2>&1; then
    echo "FAIL $ROW notify-send not found"
    exit 0
fi

# Source bar layout helpers (test -f per CHECK-RULES.md rule 3)
BAR_LAYOUT="${SCRIPT_DIR}/bar-layout.sh"
if [ ! -f "$BAR_LAYOUT" ]; then
    echo "FAIL $ROW bar-layout.sh not found at $BAR_LAYOUT"
    exit 0
fi
. "$BAR_LAYOUT"

if [ ! -f "$LAYOUT_FILE" ]; then
    echo "FAIL $ROW top-bar-layout.json not found at $LAYOUT_FILE"
    exit 0
fi

# Get notifications bell x position for clicking
NOTIF_X=$(bx notifications 2>/dev/null) || {
    echo "FAIL $ROW bar layout has no 'notifications' element ($LAYOUT_FILE)"
    exit 0
}

# ── Helper: read one JSON report from the inspect socket ─────────
read_inspect_report() {
    timeout 5 python3 -I -c "
import socket, sys, os
p = os.environ.get('XDG_RUNTIME_DIR', '/run/user/%d' % os.getuid()) + '/sankasi/compositor.sock'
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(4.0)
try:
    s.connect(p)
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

# ── Clean up any prior activation files for our test app ─────────
rm -f "${ACTIVATE_DIR}/${TEST_APP_NAME}" 2>/dev/null

# ── Step 1: Send a notification with actions from our test app ───
notify-send \
    --expire-time=30000 \
    --app-name="$TEST_APP_NAME" \
    --urgency=normal \
    --hint=string:sound-name:message-new-instant \
    "Test Notification" \
    "Click this toast to verify focus behaviour." \
    "default" "Open" \
    2>/dev/null

# ── Step 2: Wait for the toast to appear (poll inspect socket) ───
TOAST_FOUND=false
for _i in $(seq 1 30); do
    REPORT=$(read_inspect_report)
    # Look for a band with namespace starting with sankasi-notification or
    # containing our app name in the toast surface list.
    HAS_TOAST=$(echo "$REPORT" | python3 -I -c "
import json, sys
try:
    r = json.loads(sys.stdin.read())
    for b in r.get('bands', []):
        ns = b.get('namespace', '')
        if 'notification' in ns.lower() or 'toast' in ns.lower():
            print('yes')
            sys.exit(0)
    print('no')
except:
    print('no')
" 2>/dev/null || echo "no")
    if [ "$HAS_TOAST" = "yes" ]; then
        TOAST_FOUND=true
        break
    fi
    sleep 0.2
done

if [ "$TOAST_FOUND" != "true" ]; then
    # Toast may have appeared and dismissed quickly; try clicking anyway
    # since the notification server may still have it in its store.
    :
fi

# ── Step 3: Click the toast body at the notifications bell x ─────
# The toast renders near the bell icon; click slightly below the bar (y=36)
# where toasts typically appear. Use the bell's x centre.
CLICK_Y=36
"$SK_CLICK" click "$NOTIF_X" "$CLICK_Y" 2>/dev/null
sleep 0.5
# Click again in case the first click opened the popover rather than the toast
"$SK_CLICK" click "$NOTIF_X" "$CLICK_Y" 2>/dev/null
sleep 1

# ── Step 4: Check for the activation request file ────────────────
ACTIVATION_FILE="${ACTIVATE_DIR}/${TEST_APP_NAME}"
ACTIVATION_FOUND=false

for _i in $(seq 1 30); do
    if [ -f "$ACTIVATION_FILE" ]; then
        ACTIVATION_FOUND=true
        break
    fi
    sleep 0.1
done

# ── Write evidence ───────────────────────────────────────────────
EVIDENCE_FILE="$EVIDENCE_DIR/bl185-results.txt"
{
    echo "=== BL185 Notification Click-to-Focus Check ==="
    echo "Test app name: $TEST_APP_NAME"
    echo "Notifications bell x: $NOTIF_X"
    echo "Toast found in inspect: $TOAST_FOUND"
    echo "Activation file: $ACTIVATION_FILE"
    echo "Activation file exists: $ACTIVATION_FOUND"
    if [ -f "$ACTIVATION_FILE" ]; then
        echo "Activation file contents: $(cat "$ACTIVATION_FILE" 2>/dev/null)"
    fi
    echo ""
    echo "--- Activate directory listing ---"
    ls -la "$ACTIVATE_DIR" 2>/dev/null || echo "(directory does not exist)"
} > "$EVIDENCE_FILE"

# ── Verdict ──────────────────────────────────────────────────────
if [ "$ACTIVATION_FOUND" = "true" ]; then
    echo "PASS $ROW $EVIDENCE_FILE"
    exit 0
else
    echo "FAIL $ROW activation file ${ACTIVATION_FILE} not found after clicking toast (toast_found=$TOAST_FOUND)"
    exit 0
fi