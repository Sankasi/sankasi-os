#!/bin/bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# the test machine BL627: CA4 terminal font-size shortcuts — Ctrl+Shift+= and Ctrl+Shift+-
# adjust point size live without restart, persisted to terminal.json.
#
# Runs the headless unit tests in sankasi-terminal that verify:
# - bl599: Ctrl+Shift+=/- adjusts base font size and persists to terminal.json
# - bl486: per-tab zoom_in/zoom_out/zoom_reset with [8,32] clamping
# These tests prove the font size adjustment mechanism works correctly
# without requiring a live Wayland session.
#
# Usage: ./tools/pc3/check-bl627-terminal-font-shortcuts.sh [--headless|--live]
# Default: headless (unit tests only).

# BL201: use set -u only (not -e) so we can handle failures explicitly
# and always produce PASS/FAIL output instead of silent exit.
set -uo pipefail

ROW="BL627"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"

MODE="${1:-headless}"

# ── Headless mode: run terminal font size shortcut tests ───────────────
if [ "$MODE" = "headless" ]; then
 # Run BL599 (Ctrl+Shift+=/- base font size persistence) tests.
 PERSIST_OUTPUT=$(cargo test -p sankasi-terminal bl599 --release 2>&1) || {
 echo "FAIL $ROW font size persistence tests failed"
 echo "$PERSIST_OUTPUT" | tail -30
 exit 0
 }

 PERSIST_PASSED=$(echo "$PERSIST_OUTPUT" | grep -c "bl599.*\.\.\. ok" || true)

 # Run BL486 (per-tab zoom) tests.
 ZOOM_OUTPUT=$(cargo test -p sankasi-terminal bl486 --release 2>&1) || {
 echo "FAIL $ROW per-tab zoom tests failed"
 echo "$ZOOM_OUTPUT" | tail -30
 exit 0
 }

 ZOOM_PASSED=$(echo "$ZOOM_OUTPUT" | grep -c "bl486.*\.\.\. ok" || true)

 TOTAL=$((PERSIST_PASSED + ZOOM_PASSED))
 if [ "$TOTAL" -lt 2 ]; then
 echo "FAIL $ROW expected >=2 font shortcut tests to pass, got $TOTAL (persist=$PERSIST_PASSED zoom=$ZOOM_PASSED)"
 echo "$PERSIST_OUTPUT" | tail -20
 exit 0
 fi

 # Save test output as evidence.
 EVIDENCE_FILE="$EVIDENCE_DIR/bl627-terminal-font-shortcuts-$(date +%Y%m%d-%H%M%S).log"
 {
 echo "=== BL599 Ctrl+Shift+=/- base font size persistence ==="
 echo "$PERSIST_OUTPUT"
 echo ""
 echo "=== BL486 per-tab zoom ==="
 echo "$ZOOM_OUTPUT"
 } > "$EVIDENCE_FILE"

 echo "PASS $ROW $TOTAL font shortcut tests passed (persist=$PERSIST_PASSED zoom=$ZOOM_PASSED); evidence=$EVIDENCE_FILE"
 exit 0
fi

# ── Live mode: reserved for future glyph metrics verification ─────────
echo "FAIL $ROW live mode not yet implemented (use --headless)"
exit 0