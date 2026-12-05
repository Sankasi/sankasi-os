#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock (exactly once; _PC3_INPUT_LOCK_FD guards re-entry)
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-px.sh"   # BL4275: px_click converts logical px to device units
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL245: Notification server (org.freedesktop.Notifications) in the bar — the test machine standalone check.
#
# Sends two notifications via notify-send to trigger the notification
# server, takes a BEFORE screenshot, clicks the bell icon to open the
# notification centre popover, takes an AFTER screenshot, and verifies
# the popover region changed (rule 11: before/after diff on dark theme).
# Also reads the inspect socket to confirm the notification popup surface
# appeared after sending notifications.
#
# Run on the test machine over ssh as user sankasi with WAYLAND_DISPLAY=wayland-0.
# Outputs exactly: PASS bl245-notification-server <evidence_path> or
#                  FAIL bl245-notification-server <reason>

set -uo pipefail

ROW="bl245-notification-server"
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

if ! command -v notify-send >/dev/null 2>&1; then
    echo "FAIL $ROW notify-send not found"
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

bx notifications >/dev/null 2>&1 || { echo "FAIL $ROW bar layout has no 'notifications' element ($LAYOUT_FILE)"; exit 0; }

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

# ── Helper: poll ~/Pictures/Screenshots up to 5 s for a NEW file ─
wait_for_screenshot() {
    local before_count="$1"
    local screenshot=""
    for _i in $(seq 1 50); do
        local after_count
        after_count=$(ls -1 "$SCREENSHOTS_DIR"/Screenshot*.png 2>/dev/null | wc -l)
        if [ "$after_count" -gt "$before_count" ]; then
            screenshot=$(ls -1t "$SCREENSHOTS_DIR"/Screenshot*.png 2>/dev/null | sed -n 1p)
            break
        fi
        sleep 0.1
    done
    echo "$screenshot"
}

# ── Send two notifications to exercise the notification server ───
notify-send "BL245 Test 1" "First notification for server verification" --app-name=bl245-test 2>/dev/null || true
sleep 0.5
notify-send "BL245 Test 2" "Second notification for server verification" --app-name=bl245-test 2>/dev/null || true
sleep 1.0

# ── Verify notification surfaces appeared in inspect report ──────
REPORT=$(read_inspect_report)
if [ -z "$REPORT" ]; then
    echo "FAIL $ROW inspect socket returned empty report"
    exit 0
fi

# Check that the bar's notification popup namespace is present (indicates
# the notification server processed the notifications and created popups).
if ! echo "$REPORT" | grep -i "notification\|notif" >/dev/null; then
    echo "FAIL $ROW no notification surfaces found in inspect report after notify-send"
    exit 0
fi

# ── Take BEFORE screenshot (bell icon, popover closed) ───────────
BEFORE_COUNT=$(ls -1 "$SCREENSHOTS_DIR"/Screenshot*.png 2>/dev/null | wc -l)
sudo -n "$SK_PRESS" Print 2>/dev/null || true
SCREENSHOT_BEFORE=$(wait_for_screenshot "$BEFORE_COUNT")

if [ -z "$SCREENSHOT_BEFORE" ] || [ ! -f "$SCREENSHOT_BEFORE" ]; then
    echo "FAIL $ROW before-screenshot not captured (polled 5 s)"
    exit 0
fi

# ── Click bell to open notification centre popover ───────────────
BELL_X=$(bx notifications x 2>/dev/null || echo "")
BELL_Y=$(bx notifications y 2>/dev/null || echo "")
BELL_W=$(bx notifications w 2>/dev/null || echo "")
BELL_H=$(bx notifications h 2>/dev/null || echo "")

if [ -z "$BELL_X" ] || [ -z "$BELL_Y" ] || [ -z "$BELL_W" ] || [ -z "$BELL_H" ]; then
    echo "FAIL $ROW could not read notifications element geometry from bar layout"
    exit 0
fi

CLICK_X=$(( BELL_X + BELL_W / 2 ))
CLICK_Y=$(( BELL_Y + BELL_H / 2 ))
px_click "$CLICK_X" "$CLICK_Y" 2>/dev/null || true
sleep 1.0

# ── Take AFTER screenshot (popover open) ─────────────────────────
AFTER_COUNT=$(ls -1 "$SCREENSHOTS_DIR"/Screenshot*.png 2>/dev/null | wc -l)
sudo -n "$SK_PRESS" Print 2>/dev/null || true
SCREENSHOT_AFTER=$(wait_for_screenshot "$AFTER_COUNT")

if [ -z "$SCREENSHOT_AFTER" ] || [ ! -f "$SCREENSHOT_AFTER" ]; then
    echo "FAIL $ROW after-screenshot not captured after clicking bell (polled 5 s)"
    exit 0
fi

# ── Rule 11: compare before/after — the popover region must change ─
RESULT=$(timeout 60 python3 -c "
import sys
from PIL import Image

before = Image.open('$SCREENSHOT_BEFORE')
after = Image.open('$SCREENSHOT_AFTER')

if before.size != after.size:
    print('FAIL screenshots have different dimensions')
    sys.exit(0)

w, h = before.size
bp = list(before.getdata())
ap = list(after.getdata())

# Popover appears below the bar near the bell icon position.
# Check a region below the bell for popover content.
bell_x = $BELL_X
bell_w = $BELL_W
pop_y = 28  # just below the 28px bar
pop_h = min(150, h - pop_y)
pop_x = max(0, bell_x - 50)
pop_w = min(bell_w + 100, w - pop_x)

changed = 0
total = 0
for y in range(pop_y, min(pop_y + pop_h, h)):
    for x in range(pop_x, min(pop_x + pop_w, w)):
        idx = y * w + x
        br, bg, bb = bp[idx][0], bp[idx][1], bp[idx][2]
        ar, ag, ab = ap[idx][0], ap[idx][1], ap[idx][2]
        total += 1
        if abs(int(ar) - int(br)) > 10 or abs(int(ag) - int(bg)) > 10 or abs(int(ab) - int(bb)) > 10:
            changed += 1

if total == 0:
    print('FAIL no pixels in popover comparison region')
    sys.exit(0)

change_ratio = changed / total

if change_ratio < 0.02:
    print(f'FAIL notification popover did not appear ({change_ratio:.2%} pixels changed below bell)')
else:
    print(f'PASS $SCREENSHOT_AFTER')
" 2>&1) || {
    echo "FAIL $ROW screenshot analysis timed out or failed: $(printf "%s" "${RESULT:-no output}" | tail -2 | tr "\n" " " | cut -c1-240)"
    exit 0
}

echo "$RESULT"

# Close the popover by clicking the bell again.
px_click "$CLICK_X" "$CLICK_Y" 2>/dev/null || true
exit 0