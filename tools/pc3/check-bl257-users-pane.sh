#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL257: Users pane — standalone the test machine measured verification.
# Navigates to Users pane in Settings, takes a screenshot, asserts it rendered.
# Prints PASS or FAIL on its own line; exits 0 on PASS, 1 on FAIL.
set -euo pipefail

EVIDENCE_DIR="$HOME/Pictures/Screenshots"
mkdir -p "$EVIDENCE_DIR"

take_screenshot() {
    local before_count
    before_count=$(ls -1 "$EVIDENCE_DIR"/*.png 2>/dev/null | wc -l)
    /usr/local/bin/sk-press Print
    sleep 2
    local after_count
    after_count=$(ls -1 "$EVIDENCE_DIR"/*.png 2>/dev/null | wc -l)
    if [ "$after_count" -le "$before_count" ]; then
        echo ""
        return 1
    fi
    ls -1t "$EVIDENCE_DIR"/*.png | sed -n 1p
}

assert_pane_drawn() {
    local screenshot="$1"
    local min_colours="${2:-500}"
    if ! command -v identify >/dev/null 2>&1; then
        local size
        size=$(stat -c%s "$screenshot" 2>/dev/null || stat -f%z "$screenshot" 2>/dev/null || echo 0)
        [ "$size" -ge 10000 ] && return 0 || return 1
    fi
    local colours
    colours=$(identify -format "%k" "$screenshot" 2>/dev/null || echo 0)
    [ "$colours" -ge "$min_colours" ]
}

# Launch Settings if not already running.
if ! pgrep -f sankasi-settings >/dev/null 2>&1; then
    sankasi-settings &
    sleep 2
fi

# Navigate to Users pane (index 5 in PANELS: Display=0, Network=1, Bluetooth=2,
# Sound=3, Power=4, Users=5). Press Down 5 times from top.
for _ in $(seq 1 5); do
    /usr/local/bin/sk-press Down
    sleep 0.3
done

screenshot=$(take_screenshot) || {
    echo "BL257 Users pane: FAIL (screenshot failed)"
    exit 1
}

if assert_pane_drawn "$screenshot"; then
    echo "BL257 Users pane: PASS ($(basename "$screenshot"))"
    exit 0
else
    echo "BL257 Users pane: FAIL (insufficient unique colours in $(basename "$screenshot"))"
    exit 1
fi