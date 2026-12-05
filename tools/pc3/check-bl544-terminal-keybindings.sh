#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL544: Terminal custom keybindings — Preferences > Shortcuts tab lets users
# rebind copy, paste, split, tab navigation; saved to config; conflict detection.
#
# This check runs the headless bl544 unit tests that verify parsing,
# serialization, conflict detection, shell-key rejection, and the
# Shortcuts tab UI logic. No live display needed.
#
# Standalone: uses only bash + cargo test.
# Outputs exactly: PASS bl544-terminal-keybindings <evidence_path>
# or: FAIL bl544-terminal-keybindings <reason>

set -euo pipefail

ROW="bl544-terminal-keybindings"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

mkdir -p "$EVIDENCE_DIR"

EVIDENCE="$EVIDENCE_DIR/${ROW}.log"
: > "$EVIDENCE"

log() { echo "$1" >> "$EVIDENCE"; }

# ── Run BL544 unit tests ─────────────────────────────────────────
log "=== Running BL544 keybinding tests ==="
if ! cd "$REPO_ROOT" && cargo test -p sankasi-terminal bl544 -- --nocapture 2>&1 | tee -a "$EVIDENCE" | grep -q "test result: ok"; then
    echo "FAIL $ROW bl544 tests failed"
    exit 1
fi
log "All BL544 tests passed."

echo "PASS $ROW $EVIDENCE"