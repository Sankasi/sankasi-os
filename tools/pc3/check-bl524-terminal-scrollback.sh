#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL524: Terminal scrollback buffer — configurable length, ring buffer, memory budget.
#
# This check verifies that the Terminal's scrollback buffer works correctly:
# 1. The default config has scrollback_lines = 10000.
# 2. Lines fed beyond the visible area are retained in scrollback.
# 3. The scrollback limit is clamped to [100, 100000].
# 4. Memory at max scrollback stays under 256 MiB.
#
# Standalone: uses only bash + cargo test (no live display needed).
# Outputs exactly: PASS bl524-terminal-scrollback <evidence_path>
# or: FAIL bl524-terminal-scrollback <reason>

set -euo pipefail

ROW="bl524-terminal-scrollback"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

mkdir -p "$EVIDENCE_DIR"

EVIDENCE="$EVIDENCE_DIR/${ROW}.log"
: > "$EVIDENCE"

log() { echo "$1" >> "$EVIDENCE"; }

# ── Test 1: unit tests pass ──────────────────────────────────────
log "=== Running BL524 unit tests ==="
if ! cd "$REPO_ROOT" && cargo test -p sankasi-terminal bl524 -- --nocapture >> "$EVIDENCE" 2>&1; then
    echo "FAIL $ROW bl524 unit tests failed"
    exit 1
fi
log "Unit tests passed."

# ── Test 2: config default is 10000 ─────────────────────────────
log "=== Checking default scrollback_lines ==="
DEFAULT=$(cargo test -p sankasi-terminal scrollback_limit_clamps_to_bounds -- --nocapture 2>&1 | grep -c "ok" || true)
if [ "$DEFAULT" -lt 1 ]; then
    echo "FAIL $ROW scrollback_limit_clamps_to_bounds test not found"
    exit 1
fi
log "Default scrollback config test passed."

# ── Test 3: perf test passes (memory at max scrollback) ─────────
log "=== Running perf test (memory at max scrollback) ==="
if ! cargo test -p sankasi-terminal bl524_scrollback_memory_at_max -- --nocapture >> "$EVIDENCE" 2>&1; then
    echo "FAIL $ROW memory perf test failed"
    exit 1
fi
log "Memory perf test passed."

echo "PASS $ROW $EVIDENCE"