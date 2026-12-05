#!/bin/bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# the test machine BL663: Hard-coded hex lint — CI grep rejects new occurrences of banned
# warm colours (#121110, #1A1918, #F05A38, #3C231D) in app source; existing
# violations tracked in baseline file tools/ci/bl663-warm-hex-baseline.txt.
#
# Runs the CI lint script tools/ci/check-bl663-no-warm-hex.sh which scans
# apps/, compositor/src/, crates/, shell/ for banned hex literals outside
# test directories and compares against the baseline.
#
# Usage: ./tools/pc3/check-bl663-warm-hex-lint.sh [--headless|--live]
# Default: headless.

# BL201: use set -u only (not -e) so we can handle failures explicitly
# and always produce PASS/FAIL output instead of silent exit.
set -uo pipefail

ROW="BL663"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"

MODE="${1:-headless}"

# ── Headless mode: run warm hex lint ───────────────────────────────────
if [ "$MODE" = "headless" ]; then
 REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
 LINT_SCRIPT="$REPO_ROOT/tools/ci/check-bl663-no-warm-hex.sh"

 if [ ! -x "$LINT_SCRIPT" ]; then
 echo "FAIL $ROW lint script not found or not executable at $LINT_SCRIPT"
 exit 0
 fi

 TEST_OUTPUT=$(bash "$LINT_SCRIPT" 2>&1) || {
 EVIDENCE_FILE="$EVIDENCE_DIR/bl663-warm-hex-lint-FAIL-$(date +%Y%m%d-%H%M%S).log"
 echo "$TEST_OUTPUT" > "$EVIDENCE_FILE"
 echo "FAIL $ROW new banned warm hex literals found; evidence=$EVIDENCE_FILE"
 exit 0
 }

 EVIDENCE_FILE="$EVIDENCE_DIR/bl663-warm-hex-lint-$(date +%Y%m%d-%H%M%S).log"
 echo "$TEST_OUTPUT" > "$EVIDENCE_FILE"

 echo "PASS $ROW no new banned warm hex literals; evidence=$EVIDENCE_FILE"
 exit 0
fi

# ── Live mode: not applicable for source lint ──────────────────────────
echo "FAIL $ROW live mode not applicable (use --headless)"
exit 0