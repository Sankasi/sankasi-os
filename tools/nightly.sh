#!/usr/bin/env bash
# Nightly full-run script: runs cargo test --workspace, records pass/fail per
# test over time, and flags flaky tests (tests that flip between pass and fail
# across recent runs). No test changes — this is a harness-only tool.
#
# Usage: tools/nightly.sh [--runs N]
#   --runs N    Run the test suite N times (default 3) to detect flakiness.
#               Flaky = passed in some runs AND failed in others.
#
# Output: tools/nightly-results/<timestamp>/
#   run-<N>.log      Raw cargo test output for each run
#   summary.json     Per-test pass/fail counts across all runs
#   flaky.txt        List of tests flagged as flaky (if any)
#   report.txt       Human-readable summary
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
RUNS=3
CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$REPO_ROOT/target}"

while [[ $# -gt 0 ]]; do
    case "$1" in
        --runs) RUNS="$2"; shift 2 ;;
        *) echo "Unknown option: $1" >&2; exit 1 ;;
    esac
done

TIMESTAMP="$(date +%Y%m%d-%H%M%S)"
OUT_DIR="/data/nightly-results/$TIMESTAMP"
mkdir -p "$OUT_DIR"

echo "=== Sankasi OS Nightly Test Run ==="
echo "Timestamp: $TIMESTAMP"
echo "Runs: $RUNS"
echo "Output: $OUT_DIR"
echo ""

# Associative arrays for per-test tracking
declare -A PASS_COUNT
declare -A FAIL_COUNT
declare -A TEST_NAMES

for run in $(seq 1 "$RUNS"); do
    LOG="$OUT_DIR/run-${run}.log"
    echo "--- Run $run/$RUNS ---"

    # Run cargo test --workspace; capture output regardless of exit code
    set +e
    CARGO_TARGET_DIR="$CARGO_TARGET_DIR" cargo test --workspace 2>&1 | tee "$LOG"
    CARGO_EXIT=$?
    set -e

    # Parse test results from cargo test output.
    # Lines look like: "test module::path::test_name ... ok" or "... FAILED"
    while IFS= read -r line; do
        if [[ "$line" =~ ^test\ (.+)\ \.\.\.\ (ok|FAILED)$ ]]; then
            name="${BASH_REMATCH[1]}"
            result="${BASH_REMATCH[2]}"
            TEST_NAMES["$name"]=1
            if [[ "$result" == "ok" ]]; then
                PASS_COUNT["$name"]=$(( ${PASS_COUNT["$name"]:-0} + 1 ))
            else
                FAIL_COUNT["$name"]=$(( ${FAIL_COUNT["$name"]:-0} + 1 ))
            fi
        fi
    done < "$LOG"

    echo "Run $run complete (cargo exit: $CARGO_EXIT)"
    echo ""
done

# Generate summary.json
{
    echo "{"
    echo "  \"timestamp\": \"$TIMESTAMP\","
    echo "  \"runs\": $RUNS,"
    echo "  \"tests\": {"
    first=true
    for name in $(printf '%s\n' "${!TEST_NAMES[@]}" | sort); do
        p=${PASS_COUNT["$name"]:-0}
        f=${FAIL_COUNT["$name"]:-0}
        if $first; then first=false; else echo ","; fi
        printf '    "%s": {"pass": %d, "fail": %d}' "$name" "$p" "$f"
    done
    echo ""
    echo "  }"
    echo "}"
} > "$OUT_DIR/summary.json"

# Flag flaky tests: passed in at least one run AND failed in at least one run
FLAKY_FILE="$OUT_DIR/flaky.txt"
: > "$FLAKY_FILE"
flaky_count=0
for name in $(printf '%s\n' "${!TEST_NAMES[@]}" | sort); do
    p=${PASS_COUNT["$name"]:-0}
    f=${FAIL_COUNT["$name"]:-0}
    if (( p > 0 && f > 0 )); then
        echo "$name (pass=$p fail=$f / $RUNS runs)" >> "$FLAKY_FILE"
        ((flaky_count++)) || true
    fi
done

# Generate human-readable report
REPORT="$OUT_DIR/report.txt"
{
    echo "Sankasi OS Nightly Test Report"
    echo "=============================="
    echo "Timestamp: $TIMESTAMP"
    echo "Runs: $RUNS"
    echo ""

    total_tests=${#TEST_NAMES[@]}
    always_pass=0
    always_fail=0
    for name in "${!TEST_NAMES[@]}"; do
        p=${PASS_COUNT["$name"]:-0}
        f=${FAIL_COUNT["$name"]:-0}
        if (( f == 0 )); then ((always_pass++)); fi
        if (( p == 0 )); then ((always_fail++)); fi
    done

    echo "Total unique tests: $total_tests"
    echo "Always pass: $always_pass"
    echo "Always fail: $always_fail"
    echo "Flaky: $flaky_count"
    echo ""

    if (( flaky_count > 0 )); then
        echo "=== FLAKY TESTS ==="
        cat "$FLAKY_FILE"
        echo ""
    fi

    if (( always_fail > 0 )); then
        echo "=== ALWAYS FAILING ==="
        for name in $(printf '%s\n' "${!TEST_NAMES[@]}" | sort); do
            p=${PASS_COUNT["$name"]:-0}
            f=${FAIL_COUNT["$name"]:-0}
            if (( p == 0 && f > 0 )); then
                echo "  $name ($f/$RUNS runs failed)"
            fi
        done
        echo ""
    fi
} > "$REPORT"

cat "$REPORT"

echo ""
echo "Results saved to: $OUT_DIR"
if (( flaky_count > 0 )); then
    echo "WARNING: $flaky_count flaky test(s) detected — see $FLAKY_FILE"
fi