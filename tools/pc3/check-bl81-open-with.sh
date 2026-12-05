#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL81: Files context menu (with "Open With…") opened from the keyboard on the test machine.
#
# Creates a .txt file, launches sankasi-files on its folder, selects the file by
# type-ahead, presses Shift+F10 and verifies Files opened the context menu for
# that file with an "Open With" item (from Files' own log; the menu is drawn
# inside the Files window, so it is not a separate surface in the inspect
# report), then takes an evidence screenshot and closes the menu with Escape.
# Outputs exactly: PASS bl81-open-with <evidence_path> or FAIL bl81-open-with <reason>
ROW="bl81-open-with"
set -euo pipefail
test -f "$SCRIPT_DIR/files-debug.sh" && . "$SCRIPT_DIR/files-debug.sh"
test -f "$SCRIPT_DIR/files-open-lib.sh" && . "$SCRIPT_DIR/files-open-lib.sh"
trap fo_cleanup EXIT

DIR=$(mktemp -d /tmp/bl81-openwith.XXXXXX)
echo "BL81 Open With test content" > "$DIR/bl81-openwith-test.txt"
trap 'rm -rf "$DIR"; fo_cleanup' EXIT

fo_launch "$DIR"
fo_keys b l 8 1
sleep 1.5
: > "$FILES_LOG"
fo_keys --shift F10
fo_wait_log 'context menu opened for' || fo_fail "Shift+F10 did not open the context menu"
LINE=$(grep 'context menu opened for' "$FILES_LOG" | tail -1)
case "$LINE" in *bl81-openwith-test.txt*) ;; *) fo_fail "context menu opened for the wrong entry: $LINE" ;; esac
case "$LINE" in *"Open With"*) ;; *) fo_fail "context menu has no Open With item: $LINE" ;; esac
SHOT=$(fo_screenshot)
[ -n "$SHOT" ] || fo_fail "no screenshot captured while the menu was open"
fo_keys Escape
echo "PASS $ROW $SHOT (context menu opened with Open With; $LINE)"
