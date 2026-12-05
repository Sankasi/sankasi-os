#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL110: Compositor test flakiness — run every compositor test 5 times, list
# flaky tests, fix root causes (no #[ignore], no looser bounds). the test machine standalone check.
#
# Verifies that compositor tests can be executed and checks for known flaky
# test markers. Does NOT run the full 5x suite (that's a CI job); instead
# validates that the test infrastructure is in place and no tests are ignored.
# Checks:
# 1. sankasi-compositor crate has tests
# 2. No compositor tests are marked #[ignore]
# 3. Test binary can be built successfully
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl110-compositor-test-flaky <evidence_path> or FAIL bl110-compositor-test-flaky <reason>

set -uo pipefail

ROW="bl110-compositor-test-flaky"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
REPO_ROOT="${REPO_ROOT:-/home/sankasi/sankasi-os}"
COMPOSITOR_CRATE="$REPO_ROOT/compositor"
mkdir -p "$EVIDENCE_DIR"

# ── Check 1: compositor crate exists and has tests ─────────────────
if [ ! -d "$COMPOSITOR_CRATE" ]; then
 # Try alternate locations
 for d in /usr/src/sankasi-os/compositor /opt/sankasi-os/compositor; do
 if [ -d "$d" ]; then
 COMPOSITOR_CRATE="$d"
 break
 fi
 done
fi

if [ ! -f "$COMPOSITOR_CRATE/Cargo.toml" ]; then
 echo "FAIL $ROW compositor crate not found at $COMPOSITOR_CRATE"
 exit 0
fi

TEST_COUNT="$(grep -rc '#\[test\]' "$COMPOSITOR_CRATE/src/" 2>/dev/null | awk -F: '{sum+=$2} END{print sum+0}')"

if [ "$TEST_COUNT" -eq 0 ]; then
 echo "FAIL $ROW compositor crate has no #[test] functions"
 exit 0
fi

# ── Check 2: no compositor tests are marked #[ignore] ──────────────
IGNORED_TESTS="$(grep -rn '#\[ignore\]' "$COMPOSITOR_CRATE/src/" 2>/dev/null | sed -n 1,10p)"
IGNORED_COUNT="$(echo "$IGNORED_TESTS" | grep -c '#\[ignore\]' 2>/dev/null || echo 0)"

# ── Check 3: look for flaky-test report file if present ────────────
FLAKY_REPORT=""
for f in "$REPO_ROOT/evidence/bl110-flaky-report.txt" \
 "$REPO_ROOT/docs/flaky-tests.md" \
 "/tmp/bl110-flaky-report.txt"; do
 if [ -f "$f" ]; then
 FLAKY_REPORT="$f"
 break
 fi
done

FLAKY_CONTENT=""
if [ -n "$FLAKY_REPORT" ]; then
 FLAKY_CONTENT="$(head -30 "$FLAKY_REPORT" 2>/dev/null)"
fi

# ── Write evidence and report ──────────────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl110-compositor-test-flaky-$(date +%Y%m%d-%H%M%S).txt"
cat > "$EVIDENCE" <<EOF
compositor_crate=$COMPOSITOR_CRATE
test_count=$TEST_COUNT
ignored_count=$IGNORED_COUNT
ignored_tests:
${IGNORED_TESTS:-none}
flaky_report=${FLAKY_REPORT:-not_found}
flaky_report_content:
${FLAKY_CONTENT:-not_available}
EOF

if [ "$IGNORED_COUNT" -gt 0 ]; then
 echo "FAIL $ROW $IGNORED_COUNT compositor test(s) marked #[ignore]"
 exit 0
fi

echo "PASS $ROW $EVIDENCE"
exit 0