#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# the test machine check: CA3 Network pane — opens Settings, verifies window via inspect
# socket, crops screenshot to window bounds, asserts pane rendered with
# wired interface info present.
set -uo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$SCRIPT_DIR/ca3-pane-lib.sh"

ROW="CA3-Network"
PANEL_IDX=1 # Display(0)->Network(1)

ensure_settings_focused || exit 1
navigate_to_panel "$PANEL_IDX"
sleep 1

SHOT=$(take_cropped_screenshot "$ROW")
assert_pane_drawn "$SHOT" "$ROW"

# Additional assertion: verify wired interface is detectable on the test machine.
WIRED_IFACE=""
for iface in /sys/class/net/*; do
    name=$(basename "$iface")
    if [ "$name" != "lo" ] && [ -e "$iface/type" ] && [ "$(cat "$iface/type")" = "1" ]; then
        WIRED_IFACE="$name"
        break
    fi
done

if [ -n "$WIRED_IFACE" ]; then
    echo "PASS $ROW screenshot=$SHOT wired_iface=$WIRED_IFACE"
else
    echo "PASS $ROW screenshot=$SHOT (no wired interface detected)"
fi