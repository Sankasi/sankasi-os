#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL81: Files "Open With" chooser dialog on the test machine.
#
# Launches sankasi-files on a folder holding a .txt file, selects it by type-ahead
# and presses Ctrl+Shift+O. The chooser is drawn inside the Files window, so the
# proof is Files' own log: "open with dialog for <file>: apps=[...]" with at
# least one application, plus an evidence screenshot. Escape closes it.
# Outputs exactly: PASS bl81-files-open-with <evidence_path> or FAIL bl81-files-open-with <reason>
ROW="bl81-files-open-with"
set -euo pipefail
test -f "$SCRIPT_DIR/files-debug.sh" && . "$SCRIPT_DIR/files-debug.sh"
test -f "$SCRIPT_DIR/files-open-lib.sh" && . "$SCRIPT_DIR/files-open-lib.sh"
trap fo_cleanup EXIT

DIR=$(mktemp -d /tmp/bl81-files-ow.XXXXXX)
echo "BL81 dialog test" > "$DIR/test-openwith.txt"
trap 'rm -rf "$DIR"; fo_cleanup' EXIT

fo_launch "$DIR"
fo_keys t e s t
sleep 1.5
: > "$FILES_LOG"
fo_keys --ctrl --shift o
fo_wait_log 'open with dialog for' || fo_fail "Ctrl+Shift+O did not open the Open With dialog"
LINE=$(grep 'open with dialog for' "$FILES_LOG" | tail -1)
case "$LINE" in *test-openwith.txt*) ;; *) fo_fail "Open With dialog opened for the wrong file: $LINE" ;; esac
case "$LINE" in *"apps=[]"*) fo_fail "Open With dialog lists no applications for text/plain: $LINE" ;; esac
SHOT=$(fo_screenshot)
[ -n "$SHOT" ] || fo_fail "no screenshot captured while the dialog was open"
fo_keys Escape
echo "PASS $ROW $SHOT ($LINE)"
