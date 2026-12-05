#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock (exactly once; _PC3_INPUT_LOCK_FD guards re-entry)
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-px.sh"   # BL4275: px_click converts logical px to device units
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL361: TB5 app icons — the test machine standalone check.
#
# Clicks the Files icon in the bar (bx appicon from top-bar-layout.json),
# asserts a Files window maps via the inspect socket. Clicks again with
# another window focused, asserts Files is focused (not a second instance).
#
# Run on the test machine over ssh as user sankasi with WAYLAND_DISPLAY=wayland-0.
# Outputs exactly: PASS bl361-app-icons <evidence_path> or
# FAIL bl361-app-icons <reason>

set -uo pipefail

ROW="bl361-app-icons"
SK_PRESS="/usr/local/bin/sk-press"
SCREENSHOTS_DIR="${HOME}/Pictures/Screenshots"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
LAYOUT_FILE="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/top-bar-layout.json"

mkdir -p "$SCREENSHOTS_DIR"

# ── Pre-flight checks ────────────────────────────────────────────
if [ ! -x "$SK_PRESS" ]; then
    echo "FAIL $ROW sk-press not found at $SK_PRESS"
    exit 0
fi

if [ -z "${WAYLAND_DISPLAY:-}" ]; then
    echo "FAIL $ROW WAYLAND_DISPLAY not set"
    exit 0
fi

if [ ! -S "$SOCK_PATH" ]; then
    echo "FAIL $ROW inspect socket not found at $SOCK_PATH"
    exit 0
fi

# ── Bar layout helpers (sourced as library, test -f not -x) ──────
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

bx appicon >/dev/null 2>&1 || { echo "FAIL $ROW bar layout has no 'appicon' element ($LAYOUT_FILE)"; exit 0; }

# ── Helper: read one JSON report from the inspect socket ─────────
read_inspect_report() {
    local response
    response=$(timeout 5 python3 -c "
import socket, sys
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(4.0)
try:
    s.connect('$SOCK_PATH')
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
" 2>/dev/null || echo "")
    echo "$response"
}

# ── Helper: poll inspect socket up to 10 s for a window matching a pattern ─
poll_for_window() {
    local pattern="$1"
    local deadline=$((SECONDS + 10))
    while [ "$SECONDS" -lt "$deadline" ]; do
        local report
        report=$(read_inspect_report)
        if echo "$report" | grep -i "$pattern" >/dev/null; then
            echo "$report"
            return 0
        fi
        sleep 0.5
    done
    return 1
}

# ── Helper: check if a window is focused in the inspect report ───
is_window_focused() {
    local report="$1"
    local pattern="$2"
    # Check if any window matching the pattern has focused: true
    echo "$report" | python3 -c "
import json, sys
try:
    data = json.loads(sys.stdin.read())
except:
    sys.exit(1)
for w in data.get('windows', []):
    app_id = (w.get('app_id') or '')
    title = (w.get('title') or '')
    if ('$pattern' in app_id.lower() or '$pattern' in title.lower()):
        if w.get('focused', False):
            sys.exit(0)
sys.exit(1)
" 2>/dev/null
}

# ── Step 1: Click the Files appicon and verify Files window maps ─
APPICON_X=$(bx appicon x 2>/dev/null || echo "")
APPICON_Y=$(bx appicon y 2>/dev/null || echo "")
APPICON_W=$(bx appicon w 2>/dev/null || echo "")
APPICON_H=$(bx appicon h 2>/dev/null || echo "")

if [ -z "$APPICON_X" ] || [ -z "$APPICON_Y" ] || [ -z "$APPICON_W" ] || [ -z "$APPICON_H" ]; then
    echo "FAIL $ROW could not read appicon element geometry from bar layout"
    exit 0
fi

CLICK_X=$(( APPICON_X + APPICON_W / 2 ))
CLICK_Y=$(( APPICON_Y + APPICON_H / 2 ))
px_click "$CLICK_X" "$CLICK_Y" 2>/dev/null || true

# Poll up to 10 s for a Files window to appear in the inspect report.
REPORT=$(poll_for_window "files")
if [ $? -ne 0 ]; then
    echo "FAIL $ROW Files window did not map within 10 s after clicking appicon"
    exit 0
fi

# ── Step 2: Launch a terminal so another window is focused ───────
sankasi-terminal &
TERM_PID=$!

cleanup() {
    kill "$TERM_PID" 2>/dev/null || true
    wait "$TERM_PID" 2>/dev/null || true
}
trap cleanup EXIT

# Poll for the terminal window to appear and be focused.
TERM_REPORT=$(poll_for_window "terminal")
if [ $? -ne 0 ]; then
    echo "FAIL $ROW terminal window did not map within 10 s"
    exit 0
fi

sleep 1.0

# Verify terminal is focused (not Files).
TERM_FOCUSED=$(read_inspect_report)
if is_window_focused "$TERM_FOCUSED" "terminal"; then
    : # Terminal is focused, good
else
    echo "FAIL $ROW terminal is not focused after launch"
    exit 0
fi

# ── Step 3: Click appicon again — Files should focus, not spawn new ─
px_click "$CLICK_X" "$CLICK_Y" 2>/dev/null || true
sleep 1.5

# Read the inspect report after clicking.
AFTER_REPORT=$(read_inspect_report)

# Count how many Files windows exist — should still be exactly one.
FILES_COUNT=$(echo "$AFTER_REPORT" | python3 -c "
import json, sys
try:
    data = json.loads(sys.stdin.read())
except:
    print('0'); sys.exit(0)
count = sum(1 for w in data.get('windows', [])
    if 'files' in (w.get('app_id') or '').lower()
    or 'files' in (w.get('title') or '').lower())
print(count)
" 2>/dev/null || echo "0")

if [ "$FILES_COUNT" -gt 1 ]; then
    echo "FAIL $ROW clicking appicon spawned a second Files instance ($FILES_COUNT windows)"
    exit 0
fi

if [ "$FILES_COUNT" -eq 0 ]; then
    echo "FAIL $ROW Files window disappeared after second appicon click"
    exit 0
fi

# Verify Files is now focused (not the terminal).
if is_window_focused "$AFTER_REPORT" "files"; then
    # Take a screenshot as evidence of the focused Files window.
    BEFORE_COUNT=$(ls -1 "$SCREENSHOTS_DIR"/Screenshot*.png 2>/dev/null | wc -l)
    sudo -n "$SK_PRESS" Print 2>/dev/null || true

    SCREENSHOT=""
    for _i in $(seq 1 50); do
        AFTER_COUNT=$(ls -1 "$SCREENSHOTS_DIR"/Screenshot*.png 2>/dev/null | wc -l)
        if [ "$AFTER_COUNT" -gt "$BEFORE_COUNT" ]; then
            SCREENSHOT=$(ls -1t "$SCREENSHOTS_DIR"/Screenshot*.png 2>/dev/null | sed -n 1p)
            break
        fi
        sleep 0.1
    done

    if [ -z "$SCREENSHOT" ] || [ ! -f "$SCREENSHOT" ]; then
        echo "PASS $ROW (no screenshot evidence)"
        exit 0
    fi

    echo "PASS $ROW $SCREENSHOT"
    exit 0
else
    echo "FAIL $ROW Files is not focused after second appicon click"
    exit 0
fi