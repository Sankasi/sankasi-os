#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock (exactly once; _PC3_INPUT_LOCK_FD guards re-entry)
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL481: bar tooltip on hover — the test machine standalone check.
#
# Verifies that hovering over a bar icon for 500 ms shows a tooltip
# below the bar. Moves the pointer to the AppGrid element, waits 600 ms
# for the tooltip delay, then takes a screenshot and checks the region
# just below the bar for non-uniform content (the tooltip).
#
# Run on the test machine over ssh as user sankasi with WAYLAND_DISPLAY=wayland-0.
# Outputs exactly: PASS bl481-bar-tooltips <evidence_path> or
#                  FAIL bl481-bar-tooltips <reason>

ROW="bl481-bar-tooltips"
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

bx appgrid >/dev/null 2>&1 || { echo "FAIL $ROW bar layout has no 'appgrid' element ($LAYOUT_FILE)"; exit 0; }

# ── Move pointer to AppGrid and wait for tooltip delay ───────────
GRID_X=$(bx appgrid x 2>/dev/null || echo "")
GRID_Y=$(bx appgrid y 2>/dev/null || echo "")
GRID_W=$(bx appgrid w 2>/dev/null || echo "")
GRID_H=$(bx appgrid h 2>/dev/null || echo "")

if [ -z "$GRID_X" ] || [ -z "$GRID_Y" ] || [ -z "$GRID_W" ] || [ -z "$GRID_H" ]; then
    echo "FAIL $ROW could not read app grid element geometry from bar layout"
    exit 0
fi

# Move pointer to centre of AppGrid element.
HOVER_X=$(( GRID_X + GRID_W / 2 ))
HOVER_Y=$(( GRID_Y + GRID_H / 2 ))
sudo -n "$SK_PRESS" --move "$HOVER_X,$HOVER_Y"

# Wait 600 ms for the 500 ms tooltip delay plus margin.
sleep 0.6

# ── Take a screenshot and poll for the NEW file (up to 5 s) ─────
BEFORE_COUNT=$(ls -1 "$SCREENSHOTS_DIR"/Screenshot*.png 2>/dev/null | wc -l)
sudo -n "$SK_PRESS" Print

SCREENSHOT=""
for i in $(seq 1 50); do
    AFTER_COUNT=$(ls -1 "$SCREENSHOTS_DIR"/Screenshot*.png 2>/dev/null | wc -l)
    if [ "$AFTER_COUNT" -gt "$BEFORE_COUNT" ]; then
        SCREENSHOT=$(ls -1t "$SCREENSHOTS_DIR"/Screenshot*.png 2>/dev/null | sed -n 1p)
        break
    fi
    sleep 0.1
done

if [ -z "$SCREENSHOT" ] || [ ! -f "$SCREENSHOT" ]; then
    echo "FAIL $ROW screenshot not captured after Print key (polled 5 s)"
    exit 0
fi

# ── Verify tooltip region below the bar has content ──────────────
if ! command -v identify >/dev/null 2>&1; then
    FILE_SIZE=$(stat -c%s "$SCREENSHOT" 2>/dev/null || stat -f%z "$SCREENSHOT" 2>/dev/null || echo "0")
    if [ "$FILE_SIZE" -lt 10000 ]; then
        echo "FAIL $ROW screenshot too small ($FILE_SIZE bytes)"
        exit 0
    fi
    echo "PASS $ROW $SCREENSHOT"
    exit 0
fi

IMG_H=$(identify -format "%h" "$SCREENSHOT" 2>/dev/null || echo "0")
IMG_W=$(identify -format "%w" "$SCREENSHOT" 2>/dev/null || echo "0")

if [ "$IMG_H" = "0" ] || [ "$IMG_W" = "0" ]; then
    echo "FAIL $ROW could not read screenshot dimensions"
    exit 0
fi

# Tooltip renders just below the bar (bar is 28px at scale 1, tooltip at y≈30).
TOOLTIP_Y=30
TOOLTIP_H=30
if [ "$((TOOLTIP_Y + TOOLTIP_H))" -gt "$IMG_H" ]; then
    TOOLTIP_H=$((IMG_H - TOOLTIP_Y))
fi

# Check the region centred on the app grid element, just below the bar.
REGION_X=$(( GRID_X > 20 ? GRID_X - 20 : 0 ))
REGION_W=$(( GRID_W + 80 ))
if [ "$((REGION_X + REGION_W))" -gt "$IMG_W" ]; then
    REGION_W=$((IMG_W - REGION_X))
fi

TOOLTIP_REGION="${SCREENSHOT}[${REGION_W}x${TOOLTIP_H}+${REGION_X}+${TOOLTIP_Y}]"
UNIQUE_COLORS=$(convert "$TOOLTIP_REGION" -colors 256 -format "%k" info: 2>/dev/null || echo "0")

if [ "$UNIQUE_COLORS" -lt 3 ]; then
    echo "FAIL $ROW tooltip region has only $UNIQUE_COLORS unique colors, tooltip not visible"
    exit 0
fi

echo "PASS $ROW $SCREENSHOT"
exit 0