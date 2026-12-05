#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL554: Terminal profile management — multiple named profiles (font, colour
# scheme, shell command), switchable from menu or shortcut; saved to config.
#
# This check runs the headless bl554 unit tests that verify profile store
# round-tripping, profile application to TermConfig, Profiles tab UI logic
# (tab cycling, selection, Enter/Esc handling), and render tests. No live
# display needed.
#
# Standalone: uses only bash + cargo test.
# Outputs exactly: PASS bl554-terminal-profiles <evidence_path>
# or: FAIL bl554-terminal-profiles <reason>

set -euo pipefail

ROW="bl554-terminal-profiles"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

mkdir -p "$EVIDENCE_DIR"

EVIDENCE="$EVIDENCE_DIR/${ROW}.log"
: > "$EVIDENCE"

log() { echo "$1" >> "$EVIDENCE"; }

# ── Run BL554 unit tests ─────────────────────────────────────────
log "=== Running BL554 profile management tests ==="
if ! cd "$REPO_ROOT" && cargo test -p sankasi-terminal bl554 -- --nocapture 2>&1 | tee -a "$EVIDENCE" | grep -q "test result: ok"; then
    echo "FAIL $ROW bl554 tests failed"
    exit 1
fi
log "All BL554 tests passed."

echo "PASS $ROW $EVIDENCE"