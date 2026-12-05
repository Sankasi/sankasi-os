#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL388: Files Open With dialog reached through the context menu, the test machine.
#
# Creates a text file, launches Files on its folder, selects it, opens the
# context menu with Shift+F10, moves to "Open With…" (second item) with Down,
# presses Enter and verifies Files opened the chooser listing applications.
# Also checks that .desktop handlers for text/plain exist on the system.
# Outputs exactly: PASS bl388-files-open-with <evidence_path> or FAIL bl388-files-open-with <reason>
ROW="bl388-files-open-with"
set -euo pipefail
test -f "$SCRIPT_DIR/files-debug.sh" && . "$SCRIPT_DIR/files-debug.sh"
test -f "$SCRIPT_DIR/files-open-lib.sh" && . "$SCRIPT_DIR/files-open-lib.sh"
trap fo_cleanup EXIT

HANDLERS=$(grep -l 'MimeType=.*text/plain' /usr/share/applications/*.desktop 2>/dev/null | wc -l || true)
[ "${HANDLERS:-0}" -gt 0 ] || fo_fail "no .desktop handlers for text/plain in /usr/share/applications"
DIR=$(mktemp -d /tmp/bl388-files.XXXXXX)
echo "BL388 test content for Open With dialog verification" > "$DIR/testfile.txt"
trap 'rm -rf "$DIR"; fo_cleanup' EXIT

fo_launch "$DIR"
fo_keys t e s t
sleep 1.5
: > "$FILES_LOG"
fo_keys --shift F10
fo_wait_log 'context menu opened for' || fo_fail "Shift+F10 did not open the context menu"
fo_keys Down
fo_keys Return
fo_wait_log 'open with dialog for' || fo_fail "Open With… did not open the chooser (menu log: $(grep 'context menu' "$FILES_LOG" | tail -2 | tr '\n' ' '))"
LINE=$(grep 'open with dialog for' "$FILES_LOG" | tail -1)
case "$LINE" in *testfile.txt*) ;; *) fo_fail "chooser opened for the wrong file: $LINE" ;; esac
case "$LINE" in *"apps=[]"*) fo_fail "chooser lists no applications: $LINE" ;; esac
SHOT=$(fo_screenshot)
[ -n "$SHOT" ] || fo_fail "no screenshot captured while the chooser was open"
fo_keys Escape
echo "PASS $ROW $SHOT ($LINE)"
