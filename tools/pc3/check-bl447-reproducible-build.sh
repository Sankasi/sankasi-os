#!/bin/bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# the test machine BL447: Reproducible build check — build sankasi-desktop twice from the
# same commit and compare .deb hashes. This is a duplicate of BL294 which
# already has test-bl294-reproducible-debs.sh doing two-build hash comparison
# with diffoscope. This check verifies that script exists and passes.
#
# Usage: ./tools/pc3/check-bl447-reproducible-build.sh [--headless|--live]
# Default: headless.

# BL201: use set -u only (not -e) so we can handle failures explicitly
# and always produce PASS/FAIL output instead of silent exit.
set -uo pipefail

ROW="BL447"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"

MODE="${1:-headless}"

# ── Headless mode: verify BL294 reproducible build script exists and runs ──
if [ "$MODE" = "headless" ]; then
 # BL447 is documented as duplicate of BL294. Verify the BL294 script exists.
 BL294_SCRIPT=""
 for candidate in tools/test-bl294-reproducible-debs.sh tools/pc3/check-bl294-reproducible-debs.sh; do
 if [ -f "$candidate" ]; then
 BL294_SCRIPT="$candidate"
 break
 fi
 done

 if [ -z "$BL294_SCRIPT" ]; then
 echo "FAIL $ROW BL294 reproducible build script not found (BL447 is duplicate)"
 exit 0
 fi

 # Run the BL294 script to verify reproducibility.
 TEST_OUTPUT=$(bash "$BL294_SCRIPT" 2>&1) || {
 EVIDENCE_FILE="$EVIDENCE_DIR/bl447-reproducible-build-FAIL-$(date +%Y%m%d-%H%M%S).log"
 echo "$TEST_OUTPUT" > "$EVIDENCE_FILE"
 echo "FAIL $ROW BL294 reproducible build script failed; evidence=$EVIDENCE_FILE"
 exit 0
 }

 # Check for PASS in output.
 if echo "$TEST_OUTPUT" | grep -i "PASS\|identical\|match" >/dev/null; then
 EVIDENCE_FILE="$EVIDENCE_DIR/bl447-reproducible-build-$(date +%Y%m%d-%H%M%S).log"
 echo "$TEST_OUTPUT" > "$EVIDENCE_FILE"
 echo "PASS $ROW reproducible build verified via $BL294_SCRIPT; evidence=$EVIDENCE_FILE"
 else
 EVIDENCE_FILE="$EVIDENCE_DIR/bl447-reproducible-build-FAIL-$(date +%Y%m%d-%H%M%S).log"
 echo "$TEST_OUTPUT" > "$EVIDENCE_FILE"
 echo "FAIL $ROW BL294 script did not report PASS; evidence=$EVIDENCE_FILE"
 fi
 exit 0
fi

# ── Live mode: not applicable for build reproducibility ────────────────
echo "FAIL $ROW live mode not applicable (use --headless)"
exit 0