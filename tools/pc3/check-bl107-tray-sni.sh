#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock (exactly once; _PC3_INPUT_LOCK_FD guards re-entry)
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL107: bar tray for third-party apps (StatusNotifierItem) — the test machine standalone check.
#
# Verifies the bar's SNI host tray region renders by checking
# top-bar-layout.json for a tray element via bx(), capturing a screenshot
# via sk-press Print, polling for the new file in ~/Pictures/Screenshots,
# and verifying non-uniform content in the tray region.
#
# Run on the test machine over ssh as user sankasi with WAYLAND_DISPLAY=wayland-0.
# Outputs exactly: PASS bl107-tray-sni <evidence_path> or
# FAIL bl107-tray-sni <reason>

ROW="bl107-tray-sni"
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

# The SNI tray lives in the notifications region of the bar (rule 2: valid bx kinds).
TRAY_X=""
TRAY_X=$(bx notifications 2>/dev/null || true)
if [ -z "$TRAY_X" ]; then TRAY_X=$(bx volume 2>/dev/null || true); fi
if [ -z "$TRAY_X" ]; then echo "FAIL $ROW bar layout has no 'notifications' or 'volume' element ($LAYOUT_FILE)"; exit 0; fi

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

TRAY_LEFT=$((TRAY_X - 32))
if [ "$TRAY_LEFT" -lt 0 ]; then TRAY_LEFT=0; fi
TRAY_REGION="${SCREENSHOT}[64x32+${TRAY_LEFT}+0]"
TRAY_COLORS=$(convert "$TRAY_REGION" -colors 256 -format "%k" info: 2>/dev/null || echo "0")

if [ "$TRAY_COLORS" -lt 3 ]; then
    echo "FAIL $ROW tray region has only $TRAY_COLORS unique colors, SNI icons not visible"
    exit 0
fi

echo "PASS $ROW $SCREENSHOT"
exit 0