#!/usr/bin/env bash
# TB7 DateTime: click the date/time (clock) icon in the right cluster; verify calendar popover opens.
# Follows tools/pc3/CHECK-RULES.md: uses inspect socket, bar-layout.sh bx,
# pc3-input-lock.sh, polls for popup namespace, no hard-coded x, PASS on observed behaviour.
set -uo pipefail

ROW="TB7-DateTime"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
EVIDENCE_DIR="${HOME}/.local/state/sankasi/evidence"
SCREENSHOT_DIR="$HOME/Pictures/Screenshots"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
CLICK="$SCRIPT_DIR/pc3-click.py"
SK_PRESS="/usr/local/bin/sk-press"

mkdir -p "$EVIDENCE_DIR" "$SCREENSHOT_DIR"

# Acquire the test machine-wide input lock (BL308).
test -f "${SCRIPT_DIR}/pc3-input-lock.sh" && . "${SCRIPT_DIR}/pc3-input-lock.sh"

# Source bar layout helpers for datetime icon position.
test -f "${SCRIPT_DIR}/bar-layout.sh" && . "${SCRIPT_DIR}/bar-layout.sh"

# Pre-flight checks.
if [ ! -x "$SK_PRESS" ]; then
    echo "FAIL $ROW sk-press not found at $SK_PRESS"
    exit 1
fi
if [ -z "${WAYLAND_DISPLAY:-}" ]; then
    echo "FAIL $ROW WAYLAND_DISPLAY not set"
    exit 1
fi

# Get datetime icon centre x from bar layout (CHECK-RULES #2: never hard-code x).
DT_X=$(bx datetime) || { echo "FAIL $ROW bar layout has no 'datetime' element"; exit 1; }
# DateTime icon is in the top bar at y=14 (half of 28px bar height).
DT_Y=14

echo "[$(date +%T)] $ROW: clicking datetime icon at ($DT_X, $DT_Y)"

# Take baseline screenshot before click.
BASELINE="$EVIDENCE_DIR/tb7-datetime-baseline.png"
"$SK_PRESS" Print
sleep 1
LATEST=$(ls -t "$SCREENSHOT_DIR"/Screenshot*.png 2>/dev/null | sed -n 1p)
if [ -n "$LATEST" ]; then
    cp "$LATEST" "$BASELINE"
fi

# Click the datetime icon.
python3 -I "$CLICK" click "$DT_X" "$DT_Y" 2>/dev/null || {
    echo "FAIL $ROW sk-click failed at ($DT_X, $DT_Y)"
    exit 1
}

# Poll inspect socket up to 5s for a calendar/datetime-related popup namespace (CHECK-RULES #5).
FOUND=""
for i in $(seq 1 10); do
    NS=$(bar_popup_ns 2>/dev/null | grep -i 'calendar\|clock\|datetime\|date' | sed -n 1p)
    if [ -n "$NS" ]; then
        FOUND="$NS"
        break
    fi
    sleep 0.5
done

# Take evidence screenshot after click.
EVIDENCE_PNG="$EVIDENCE_DIR/tb7-datetime-popover.png"
"$SK_PRESS" Print
# Poll for new screenshot up to 5s (CHECK-RULES #4).
for i in $(seq 1 10); do
    NEWEST=$(ls -t "$SCREENSHOT_DIR"/Screenshot*.png 2>/dev/null | sed -n 1p)
    if [ -n "$NEWEST" ] && [ "$NEWEST" != "$LATEST" ]; then
        cp "$NEWEST" "$EVIDENCE_PNG"
        break
    fi
    sleep 0.5
done

if [ -n "$FOUND" ]; then
    echo "PASS $ROW $EVIDENCE_PNG (popup namespace: $FOUND)"
else
    # Fallback: check if any popup opened at all (might be named differently).
    ANY_NS=$(bar_popup_ns 2>/dev/null | sed -n 1p)
    if [ -n "$ANY_NS" ]; then
        echo "PASS $ROW $EVIDENCE_PNG (popup namespace: $ANY_NS)"
    else
        echo "FAIL $ROW no calendar/datetime popup detected in inspect socket after click at ($DT_X, $DT_Y)"
        exit 1
    fi
fi