#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# the test machine check: CA3 Keyboard pane — opens Settings, verifies window via inspect
# socket, crops screenshot to window bounds, asserts pane rendered.
set -uo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$SCRIPT_DIR/ca3-pane-lib.sh"

ROW="CA3-Keyboard"
PANEL_IDX=7 # Display(0)->Network(1)->Bluetooth(2)->Sound(3)->Power(4)->Users(5)->Wallpaper(6)->Keyboard(7)

ensure_settings_focused || exit 1
navigate_to_panel "$PANEL_IDX"
sleep 1

SHOT=$(take_cropped_screenshot "$ROW")
assert_pane_drawn "$SHOT" "$ROW"

echo "PASS $ROW screenshot=$SHOT"