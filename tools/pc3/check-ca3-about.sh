#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# the test machine check: CA3 About pane — opens Settings, verifies window via inspect
# socket, crops screenshot to window bounds, asserts pane rendered.
set -uo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$SCRIPT_DIR/ca3-pane-lib.sh"

ROW="CA3-About"
PANEL_IDX=17 # Last item: Display(0)->...->Printers(15)->Accessibility(16)->About(17) (18 panels since Accessibility was added)

ensure_settings_focused || exit 1
navigate_to_panel "$PANEL_IDX"
sleep 1

SHOT=$(take_cropped_screenshot "$ROW")
assert_pane_drawn "$SHOT" "$ROW"

echo "PASS $ROW screenshot=$SHOT"