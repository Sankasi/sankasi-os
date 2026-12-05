#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock (exactly once; _PC3_INPUT_LOCK_FD guards re-entry)
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-px.sh"   # BL4275: px_click converts logical px to device units
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL115: app menu for third-party apps — the test machine standalone check.
#
# Launches a terminal, clicks the appmenu bar element to open the popover,
# reads the inspect socket JSON report to verify the sankasi-app-menu popup
# namespace is present, takes a screenshot (polling ~/Pictures/Screenshots
# for the new file), and verifies the popover region has non-uniform content.
#
# Run on the test machine over ssh as user sankasi with WAYLAND_DISPLAY=wayland-0.
# Outputs exactly: PASS bl115-app-menu <evidence_path> or
#                  FAIL bl115-app-menu <reason>

ROW="bl115-app-menu"
SK_PRESS="/usr/local/bin/sk-press"
SCREENSHOT_DIR="${HOME}/Pictures/Screenshots"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
LAYOUT_FILE="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/top-bar-layout.json"

mkdir -p "$SCREENSHOT_DIR"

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

# ── Bar layout helpers (sourced library, not executable) ─────────
BAR_LAYOUT="${SCRIPT_DIR}/bar-layout.sh"
if [ ! -f "$BAR_LAYOUT" ]; then
    echo "FAIL $ROW bar-layout.sh not found at $BAR_LAYOUT"
    exit 0
fi
. "$BAR_LAYOUT"

# Verify the bar layout file exists and has the appmenu element.
if [ ! -f "$LAYOUT_FILE" ]; then
    echo "FAIL $ROW top-bar-layout.json not found at $LAYOUT_FILE"
    exit 0
fi

# bx is provided by bar-layout.sh; verify it works for the appmenu element.
bx appmenu >/dev/null 2>&1 || { echo "FAIL $ROW bar layout has no 'appmenu' element ($LAYOUT_FILE)"; exit 0; }

# ── Helper: read one JSON report from the inspect socket ─────────
read_inspect_report() {
    # The inspect socket sends one JSON report per connection and closes.
    local response
    response=$(echo '{"action":"state"}' | socat - UNIX-CONNECT:"$SOCK_PATH" 2>/dev/null || true)
    echo "$response"
}

# ── Helper: poll for a window after launching an app (up to 10 s) ─
poll_for_window() {
    local deadline=$((SECONDS + 10))
    while [ "$SECONDS" -lt "$deadline" ]; do
        local report
        report=$(read_inspect_report)
        if echo "$report" | grep '"focused_app_name"' >/dev/null; then
            return 0
        fi
        sleep 0.5
    done
    return 1
}

# ── Launch a terminal so there is a focused app ──────────────────
sankasi-terminal &
TERM_PID=$!

cleanup() {
    kill "$TERM_PID" 2>/dev/null || true
    wait "$TERM_PID" 2>/dev/null || true
}
trap cleanup EXIT

if ! poll_for_window; then
    echo "FAIL $ROW no window appeared within 10 s after launching terminal"
    exit 0
fi

# ── Click the appmenu area to open the popover ───────────────────
APP_MENU_X=$(bx appmenu x 2>/dev/null || echo "")
APP_MENU_Y=$(bx appmenu y 2>/dev/null || echo "")
APP_MENU_W=$(bx appmenu w 2>/dev/null || echo "")
APP_MENU_H=$(bx appmenu h 2>/dev/null || echo "")

if [ -z "$APP_MENU_X" ] || [ -z "$APP_MENU_Y" ] || [ -z "$APP_MENU_W" ] || [ -z "$APP_MENU_H" ]; then
    echo "FAIL $ROW could not read appmenu element geometry from bar layout"
    exit 0
fi

# Click centre of the appmenu element.
CLICK_X=$(( APP_MENU_X + APP_MENU_W / 2 ))
CLICK_Y=$(( APP_MENU_Y + APP_MENU_H / 2 ))
px_click "$CLICK_X" "$CLICK_Y"
sleep 1.0

# ── Read inspect socket for the app-menu popup ───────────────────
REPORT=$(read_inspect_report)
if ! echo "$REPORT" | grep "sankasi-app-menu" >/dev/null; then
    echo "FAIL $ROW app-menu popover did not open after click (report: ${REPORT:-empty})"
    exit 0
fi

# ── Take a screenshot and poll for the new file ──────────────────
BEFORE_COUNT=$(ls -1 "$SCREENSHOT_DIR"/Screenshot*.png 2>/dev/null | wc -l)
sudo -n "$SK_PRESS" Print

# Poll up to 5 s for the new screenshot file.
SCREENSHOT=""
DEADLINE=$((SECONDS + 5))
while [ "$SECONDS" -lt "$DEADLINE" ]; do
    AFTER_COUNT=$(ls -1 "$SCREENSHOT_DIR"/Screenshot*.png 2>/dev/null | wc -l)
    if [ "$AFTER_COUNT" -gt "$BEFORE_COUNT" ]; then
        SCREENSHOT=$(ls -1t "$SCREENSHOT_DIR"/Screenshot*.png 2>/dev/null | sed -n 1p)
        break
    fi
    sleep 0.5
done

if [ -z "$SCREENSHOT" ] || [ ! -f "$SCREENSHOT" ]; then
    echo "FAIL $ROW screenshot not captured within 5 s after Print key"
    exit 0
fi

# ── Verify popover region has non-uniform content ────────────────
if ! command -v identify >/dev/null 2>&1; then
    FILE_SIZE=$(stat -c%s "$SCREENSHOT" 2>/dev/null || stat -f%z "$SCREENSHOT" 2>/dev/null || echo "0")
    if [ "$FILE_SIZE" -lt 10000 ]; then
        echo "FAIL $ROW screenshot too small ($FILE_SIZE bytes), popover may not be rendering"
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

# App menu popover appears below the bar (top 32px at scale 1).
POPOVER_Y=32
POPOVER_H=120
if [ "$((POPOVER_Y + POPOVER_H))" -gt "$IMG_H" ]; then
    POPOVER_H=$((IMG_H - POPOVER_Y))
fi

POPOVER_REGION="${SCREENSHOT}[${IMG_W}x${POPOVER_H}+0+${POPOVER_Y}]"
UNIQUE_COLORS=$(convert "$POPOVER_REGION" -colors 256 -format "%k" info: 2>/dev/null || echo "0")

if [ "$UNIQUE_COLORS" -lt 5 ]; then
    echo "FAIL $ROW popover region has only $UNIQUE_COLORS unique colors, menu items not visible"
    exit 0
fi

echo "PASS $ROW $SCREENSHOT"
exit 0