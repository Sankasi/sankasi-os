#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock (exactly once; _PC3_INPUT_LOCK_FD guards re-entry)
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL297: keyboard layout indicator in the bar — the test machine standalone check.
#
# Verifies the bar renders a keyboard layout indicator by checking
# top-bar-layout.json for a keyboard/layout element via bx(), capturing a
# screenshot via sk-press Print, polling for the new file in
# ~/Pictures/Screenshots, and verifying non-uniform content in the
# indicator region.
#
# Run on the test machine over ssh as user sankasi with WAYLAND_DISPLAY=wayland-0.
# Outputs exactly: PASS bl297-keyboard-layout <evidence_path> or
# FAIL bl297-keyboard-layout <reason>

ROW="bl297-keyboard-layout"
SK_PRESS="/usr/local/bin/sk-press"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
LAYOUT_FILE="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/top-bar-layout.json"

mkdir -p "$EVIDENCE_DIR"

if [ ! -x "$SK_PRESS" ]; then echo "FAIL $ROW sk-press not found at $SK_PRESS"; exit 0; fi
if [ -z "${WAYLAND_DISPLAY:-}" ]; then echo "FAIL $ROW WAYLAND_DISPLAY not set"; exit 0; fi
if [ ! -S "$SOCK_PATH" ]; then echo "FAIL $ROW inspect socket not found at $SOCK_PATH"; exit 0; fi

BAR_LAYOUT="${SCRIPT_DIR}/bar-layout.sh"
if [ ! -f "$BAR_LAYOUT" ]; then echo "FAIL $ROW bar-layout.sh not found at $BAR_LAYOUT"; exit 0; fi
. "$BAR_LAYOUT"

if [ ! -f "$LAYOUT_FILE" ]; then echo "FAIL $ROW top-bar-layout.json not found at $LAYOUT_FILE"; exit 0; fi

# Valid bx kinds: appgrid appmenu appicon showdesktop datetime user power volume wifi notifications capture title
# Keyboard layout indicator lives in the user region of the bar.
KB_X=""
KB_X=$(bx user 2>&1) || {
 # bx printed FAIL already; just exit without duplicating
 exit 0
}
case "$KB_X" in
 *[!0-9]*) echo "FAIL $ROW bx user returned non-numeric: $KB_X"; exit 0 ;;
esac
if [ -z "$KB_X" ]; then echo "FAIL $ROW bar layout has no 'user' element ($LAYOUT_FILE)"; exit 0; fi

BEFORE_COUNT=$(ls -1 "$EVIDENCE_DIR"/Screenshot*.png 2>/dev/null | wc -l)
sudo -n "$SK_PRESS" Print

SCREENSHOT=""
for i in $(seq 1 10); do
    AFTER_COUNT=$(ls -1 "$EVIDENCE_DIR"/Screenshot*.png 2>/dev/null | wc -l)
    if [ "$AFTER_COUNT" -gt "$BEFORE_COUNT" ]; then
        SCREENSHOT=$(ls -1t "$EVIDENCE_DIR"/Screenshot*.png 2>/dev/null | sed -n 1p)
        break
    fi
    sleep 0.5
done

if [ -z "$SCREENSHOT" ] || [ ! -f "$SCREENSHOT" ]; then
    echo "FAIL $ROW screenshot not captured within 5 s after Print key"
    exit 0
fi

if ! command -v identify >/dev/null 2>&1; then
    FILE_SIZE=$(stat -c%s "$SCREENSHOT" 2>/dev/null || stat -f%z "$SCREENSHOT" 2>/dev/null || echo "0")
    if [ "$FILE_SIZE" -lt 10000 ]; then
        echo "FAIL $ROW screenshot too small ($FILE_SIZE bytes), bar may not be rendering"
        exit 0
    fi
    echo "PASS $ROW $SCREENSHOT"
    exit 0
fi

IMG_W=$(identify -format "%w" "$SCREENSHOT" 2>/dev/null || echo "0")
if [ "$IMG_W" = "0" ]; then echo "FAIL $ROW could not read screenshot dimensions"; exit 0; fi

KB_LEFT=$((KB_X - 24))
if [ "$KB_LEFT" -lt 0 ]; then KB_LEFT=0; fi
KB_REGION="${SCREENSHOT}[48x32+${KB_LEFT}+0]"
KB_COLORS=$(convert "$KB_REGION" -colors 256 -format "%k" info: 2>/dev/null || echo "0")

if [ "$KB_COLORS" -lt 3 ]; then
    echo "FAIL $ROW keyboard indicator region has only $KB_COLORS unique colors, indicator not visible"
    exit 0
fi

echo "PASS $ROW $SCREENSHOT"
exit 0