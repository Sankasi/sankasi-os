#!/usr/bin/env bash
# CI-less guard: run the real-app compositor tests (including Thunderbird BL154)
# with SANKASI_REAL_APPS=1 and print PASS/FAIL/SKIP counts.
#
# A test that skips/returns when its client is missing is NOT a pass —
# it fails when SANKASI_REAL_APPS=1. Install clients first with tools/test-apps.sh.
# Never weaken a test to pass.
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$REPO_ROOT"

TESTS=(
  "bl68_qt6_real_app"
  "bl69_gtk3_real_client"
  "bl70_firefox_regression"
  "bl76_gtk4_real_app"
  "bl77_text_input_real_client"
  "bl154_thunderbird_real_app"
)

PASS=0
FAIL=0
SKIP=0

echo "=== Real App Compositor Tests (SANKASI_REAL_APPS=1) ==="
echo ""

for test in "${TESTS[@]}"; do
  echo -n "Running $test ... "
  rc=0
  extra_args=()
  # External app tests are opt-in locally; this runner must execute them.
  if [ "$test" = bl154_thunderbird_real_app ] || [ "$test" = bl448_atspi_real_apps ]; then extra_args=(-- --ignored); fi
  output=$(SANKASI_REAL_APPS=1 cargo test -p sankasi-compositor --test "$test" "${extra_args[@]}" 2>&1) || rc=$?

  # Sum every "test result:" line. Use -o with explicit number captures: a greedy
  # '.*\([0-9]*\) failed' reads "1 failed" as 0 and printed PASS for failing tests (24 Nov).
  passed=$(echo "$output" | grep '^test result:' | grep -oE '[0-9]+ passed' | awk '{s+=$1} END{print s+0}')
  failed=$(echo "$output" | grep '^test result:' | grep -oE '[0-9]+ failed' | awk '{s+=$1} END{print s+0}')

  if [ "$rc" -ne 0 ] || [ "$failed" -gt 0 ]; then
    echo "FAIL (exit $rc, $passed passed, $failed failed)"
    echo "$output" | grep -E '^(error|thread .* panicked|---- )' | head -5 | sed 's/^/    /'
    FAIL=$((FAIL + 1))
  elif [ "$passed" -eq 0 ]; then
    # nothing ran: under SANKASI_REAL_APPS=1 that is a failure, never a pass
    echo "FAIL (no tests ran)"
    FAIL=$((FAIL + 1))
  else
    echo "PASS ($passed passed)"
    PASS=$((PASS + 1))
  fi
done

# BL1621/BL1622: the Files release acceptance matrix (names, links, access, operations, network, scale, index,
# preview, recovery, power, a11y). Pure temp-directory fixtures, so it needs no client app; every case has a 10 s watchdog.
echo -n "Running files_acceptance_matrix (BL1621, BL1622) ... "
rc=0
output=$(cargo test -p sankasi-files --bin sankasi-files -- bl1621_ bl1622_ 2>&1) || rc=$?
passed=$(echo "$output" | grep '^test result:' | grep -oE '[0-9]+ passed' | awk '{s+=$1} END{print s+0}')
failed=$(echo "$output" | grep '^test result:' | grep -oE '[0-9]+ failed' | awk '{s+=$1} END{print s+0}')
if [ "$rc" -ne 0 ] || [ "$failed" -gt 0 ] || [ "$passed" -lt 34 ]; then
  echo "FAIL (exit $rc, $passed passed, $failed failed; the matrix has at least 34 cases)"
  echo "$output" | grep -E '^(error|thread .* panicked|---- )' | head -5 | sed 's/^/    /'
  FAIL=$((FAIL + 1))
else
  echo "PASS ($passed passed)"
  PASS=$((PASS + 1))
fi

echo ""
echo "=== Summary ==="
echo "PASS: $PASS"
echo "FAIL: $FAIL"
echo "SKIP: $SKIP"
echo ""

if [ "$FAIL" -gt 0 ]; then
  echo "RESULT: FAIL"
  exit 1
else
  echo "RESULT: PASS"
  exit 0
fi