#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock (exactly once; _PC3_INPUT_LOCK_FD guards re-entry)
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL161: bar calendar popover from the clock — the test machine standalone check.
#
# Clicks the datetime element in the top bar to open the calendar popover,
# queries the inspect socket via bar_popup_ns to verify a popup opened,
# takes a screenshot via sk-press Print, polls for the new file in
# ~/Pictures/Screenshots, then closes the popover with Escape.
#
# Run on the test machine over ssh as user sankasi with WAYLAND_DISPLAY=wayland-0.
# Outputs exactly: PASS bl161-calendar-popover <evidence_path> or
# FAIL bl161-calendar-popover <reason>

ROW="bl161-calendar-popover"
SK_PRESS="/usr/local/bin/sk-press"
CLICK="$SCRIPT_DIR/sk-click.py"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
LAYOUT_FILE="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/top-bar-layout.json"

mkdir -p "$EVIDENCE_DIR"

if [ ! -x "$SK_PRESS" ]; then echo "FAIL $ROW sk-press not found at $SK_PRESS"; exit 0; fi
if [ ! -x "$CLICK" ]; then echo "FAIL $ROW sk-click.py not found at $CLICK"; exit 0; fi
if [ -z "${WAYLAND_DISPLAY:-}" ]; then echo "FAIL $ROW WAYLAND_DISPLAY not set"; exit 0; fi
if [ ! -S "$SOCK_PATH" ]; then echo "FAIL $ROW inspect socket not found at $SOCK_PATH"; exit 0; fi

BAR_LAYOUT="${SCRIPT_DIR}/bar-layout.sh"
if [ ! -f "$BAR_LAYOUT" ]; then echo "FAIL $ROW bar-layout.sh not found at $BAR_LAYOUT"; exit 0; fi
. "$BAR_LAYOUT"

if [ ! -f "$LAYOUT_FILE" ]; then echo "FAIL $ROW top-bar-layout.json not found at $LAYOUT_FILE"; exit 0; fi

# bx() exits with FAIL if kind missing; capture its output to avoid double-FAIL (rule 2).
DATETIME_X=""
DATETIME_X=$(bx datetime 2>&1) || {
    # bx printed FAIL already; just exit without duplicating
    exit 0
}
# Guard against bx returning non-numeric text
case "$DATETIME_X" in
    *[!0-9]*) echo "FAIL $ROW bx datetime returned non-numeric: $DATETIME_X"; exit 0 ;;
esac
if [ -z "$DATETIME_X" ]; then echo "FAIL $ROW bar layout has no 'datetime' element ($LAYOUT_FILE)"; exit 0; fi

BEFORE_POPUPS=$(bar_popup_ns 2>/dev/null | wc -l)

python3 -I "$CLICK" "$DATETIME_X" 16 2>/dev/null || { echo "FAIL $ROW sk-click.py failed to click datetime at x=$DATETIME_X"; exit 0; }
sleep 1.0

AFTER_POPUPS=$(bar_popup_ns 2>/dev/null | wc -l)
if [ "$AFTER_POPUPS" -le "$BEFORE_POPUPS" ]; then
    echo "FAIL $ROW no new popup appeared after clicking datetime (before=$BEFORE_POPUPS after=$AFTER_POPUPS)"
    exit 0
fi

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

sudo -n "$SK_PRESS" Escape
sleep 0.5

CLOSED_POPUPS=$(bar_popup_ns 2>/dev/null | wc -l)
if [ "$CLOSED_POPUPS" -ge "$AFTER_POPUPS" ]; then
    echo "FAIL $ROW calendar popover did not close after Escape (still $CLOSED_POPUPS popups)"
    exit 0
fi

echo "PASS $ROW $SCREENSHOT"
exit 0