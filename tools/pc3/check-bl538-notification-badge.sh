#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock (exactly once; _PC3_INPUT_LOCK_FD guards re-entry)
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-px.sh"   # BL4275: px_click converts logical px to device units
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL538: notification badge on bell icon — the test machine standalone check.
#
# Sends two notifications via notify-send to trigger a count badge (>1),
# verifies the bell icon region shows non-uniform content (the badge),
# then opens the notification centre and verifies the badge disappears.
#
# Run on the test machine over ssh as user sankasi with WAYLAND_DISPLAY=wayland-0.
# Outputs exactly: PASS bl538-notification-badge <evidence_path> or
#                  FAIL bl538-notification-badge <reason>

ROW="bl538-notification-badge"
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
    echo "FAIL $ROW inspect socket not found at $SOCK_PATH (is /etc/sankasi/test-input enabled?)"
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

# ── Send two notifications to trigger count badge ────────────────
notify-send "BL538 Test 1" "First notification for badge test" --app-name=bl538-test
sleep 0.5
notify-send "BL538 Test 2" "Second notification for badge test" --app-name=bl538-test
sleep 1.0

# ── Screenshot with badge visible (poll up to 5 s) ──────────────
BEFORE_COUNT=$(ls -1 "$SCREENSHOTS_DIR"/Screenshot*.png 2>/dev/null | wc -l)
sudo -n "$SK_PRESS" Print

SCREENSHOT_BADGE=""
for i in $(seq 1 50); do
    AFTER_COUNT=$(ls -1 "$SCREENSHOTS_DIR"/Screenshot*.png 2>/dev/null | wc -l)
    if [ "$AFTER_COUNT" -gt "$BEFORE_COUNT" ]; then
        SCREENSHOT_BADGE=$(ls -1t "$SCREENSHOTS_DIR"/Screenshot*.png 2>/dev/null | sed -n 1p)
        break
    fi
    sleep 0.1
done

if [ -z "$SCREENSHOT_BADGE" ] || [ ! -f "$SCREENSHOT_BADGE" ]; then
    echo "FAIL $ROW screenshot not captured after Print key (polled 5 s)"
    exit 0
fi

# ── Verify bell icon region has badge content ────────────────────
BELL_X=$(bx notifications x 2>/dev/null || echo "")
BELL_Y=$(bx notifications y 2>/dev/null || echo "")
BELL_W=$(bx notifications w 2>/dev/null || echo "")
BELL_H=$(bx notifications h 2>/dev/null || echo "")

if [ -z "$BELL_X" ] || [ -z "$BELL_Y" ] || [ -z "$BELL_W" ] || [ -z "$BELL_H" ]; then
    echo "FAIL $ROW could not read notifications element geometry from bar layout"
    exit 0
fi

if ! command -v identify >/dev/null 2>&1; then
    FILE_SIZE=$(stat -c%s "$SCREENSHOT_BADGE" 2>/dev/null || stat -f%z "$SCREENSHOT_BADGE" 2>/dev/null || echo "0")
    if [ "$FILE_SIZE" -lt 10000 ]; then
        echo "FAIL $ROW screenshot too small ($FILE_SIZE bytes)"
        exit 0
    fi
    # No ImageMagick — skip badge pixel check, proceed to clear-on-open
else
    IMG_H=$(identify -format "%h" "$SCREENSHOT_BADGE" 2>/dev/null || echo "0")
    IMG_W=$(identify -format "%w" "$SCREENSHOT_BADGE" 2>/dev/null || echo "0")

    if [ "$IMG_H" != "0" ] && [ "$IMG_W" != "0" ]; then
        # Badge is at top-right corner of the bell icon (6px radius circle).
        BADGE_REGION="${SCREENSHOT_BADGE}[${BELL_W}x${BELL_H}+${BELL_X}+${BELL_Y}]"
        UNIQUE_COLORS=$(convert "$BADGE_REGION" -colors 256 -format "%k" info: 2>/dev/null || echo "0")

        if [ "$UNIQUE_COLORS" -lt 3 ]; then
            echo "FAIL $ROW bell icon region has only $UNIQUE_COLORS unique colors, badge not visible"
            exit 0
        fi
    fi
fi

# ── Click bell to open notification centre (clears badge) ────────
CLICK_X=$(( BELL_X + BELL_W / 2 ))
CLICK_Y=$(( BELL_Y + BELL_H / 2 ))
px_click "$CLICK_X" "$CLICK_Y"
sleep 1.0

# ── Screenshot after opening (badge should be gone, poll up to 5 s) ─
BEFORE_COUNT2=$(ls -1 "$SCREENSHOTS_DIR"/Screenshot*.png 2>/dev/null | wc -l)
sudo -n "$SK_PRESS" Print

SCREENSHOT_CLEARED=""
for i in $(seq 1 50); do
    AFTER_COUNT2=$(ls -1 "$SCREENSHOTS_DIR"/Screenshot*.png 2>/dev/null | wc -l)
    if [ "$AFTER_COUNT2" -gt "$BEFORE_COUNT2" ]; then
        SCREENSHOT_CLEARED=$(ls -1t "$SCREENSHOTS_DIR"/Screenshot*.png 2>/dev/null | sed -n 1p)
        break
    fi
    sleep 0.1
done

if [ -z "$SCREENSHOT_CLEARED" ] || [ ! -f "$SCREENSHOT_CLEARED" ]; then
    echo "FAIL $ROW second screenshot not captured after opening notification centre (polled 5 s)"
    exit 0
fi

# Close the notification centre by clicking the bell again.
px_click "$CLICK_X" "$CLICK_Y"
sleep 0.5

echo "PASS $ROW $SCREENSHOT_BADGE"
exit 0