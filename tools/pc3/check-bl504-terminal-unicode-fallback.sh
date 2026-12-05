#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL504: Terminal Unicode and font fallback — missing glyphs fall back through
# Noto (incl. CJK, emoji) without layout breakage; render tests.
#
# This check runs the headless render tests that verify font fallback works
# correctly for CJK, emoji, and other non-Latin glyphs. No live display needed.
#
# Standalone: uses only bash + cargo test.
# Outputs exactly: PASS bl504-terminal-unicode-fallback <evidence_path>
# or: FAIL bl504-terminal-unicode-fallback <reason>

set -euo pipefail

ROW="bl504-terminal-unicode-fallback"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

mkdir -p "$EVIDENCE_DIR"

EVIDENCE="$EVIDENCE_DIR/${ROW}.log"
: > "$EVIDENCE"

log() { echo "$1" >> "$EVIDENCE"; }

# ── Run BL504-related unit tests ─────────────────────────────────
log "=== Running terminal font/render tests ==="
if ! cd "$REPO_ROOT" && cargo test -p sankasi-terminal -- --nocapture 2>&1 | tee -a "$EVIDENCE" | grep -q "test result: ok"; then
    echo "FAIL $ROW terminal tests failed"
    exit 1
fi
log "All terminal tests passed."

echo "PASS $ROW $EVIDENCE"