#!/usr/bin/env bash
# BL516: Compositor frame budget CI gate.
#
# Runs the headless cpu_frame_budget test in release mode and parses the
# timing output. Fails (exit 1) if the p95 compose time exceeds 16 ms,
# which is the budget for one frame at 60 Hz. Passes (exit 0) otherwise.
#
# Usage: tools/ci/check-frame-budget.sh
# Intended to be called from the PR check pipeline.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

BUDGET_MS=16
TEST_NAME="cpu_compose_1920x1080_one_window_under_16ms_release"

# BL3515: p99 synthetic load test (20 windows @ 4K).
BL3515_TEST="bl3515_synthetic_load_20_windows_4k_p99_under_budget"
BL3515_BUDGET_US=16600  # 16.6 ms = one frame at 60 fps

echo "=== BL516 Frame Budget CI Gate ==="
echo "Budget: ${BUDGET_MS} ms (p95)"
echo ""

cd "$REPO_ROOT"

# Run the headless frame budget test in release mode and capture output.
# The test prints timing info via eprintln! with the BL516-TIMING prefix.
OUTPUT=$(cargo test -p sankasi-compositor --release --test cpu_frame_budget -- "$TEST_NAME" --nocapture 2>&1) || {
    echo "FAIL: frame budget test did not complete successfully"
    echo "$OUTPUT" | tail -30
    exit 1
}

echo "$OUTPUT" | tail -20

# Parse the p95 compose time from the BL516-TIMING line.
# Format: BL516-TIMING: min={}us p95={}us max={}us samples={}
P95_US=$(echo "$OUTPUT" | grep -oP 'BL516-TIMING:.*p95=\K[0-9]+' | head -1 || true)

if [ -z "$P95_US" ]; then
    # Fallback: if the test passed without printing BL516-TIMING explicitly,
    # the assertion succeeded which means p95 < 16ms in release mode.
    if echo "$OUTPUT" | grep -q "test result: ok"; then
        echo "PASS: frame budget test passed (p95 compose under ${BUDGET_MS} ms)"
    else
        echo "FAIL: could not parse compose timing from test output"
        exit 1
    fi
else
    P95_MS=$((P95_US / 1000))
    MIN_US=$(echo "$OUTPUT" | grep -oP 'BL516-TIMING:.*min=\K[0-9]+' | head -1 || true)
    MAX_US=$(echo "$OUTPUT" | grep -oP 'BL516-TIMING:.*max=\K[0-9]+' | head -1 || true)

    echo ""
    echo "Measured p95 compose: ${P95_MS} ms (${P95_US} µs)"
    [ -n "$MIN_US" ] && echo "  min: $((MIN_US / 1000)) ms (${MIN_US} µs)"
    [ -n "$MAX_US" ] && echo "  max: $((MAX_US / 1000)) ms (${MAX_US} µs)"

    if [ "$P95_MS" -gt "$BUDGET_MS" ]; then
        echo "FAIL: p95 compose ${P95_MS} ms exceeds ${BUDGET_MS} ms budget"
        exit 1
    fi
    echo "PASS: p95 compose within ${BUDGET_MS} ms budget"
fi

# ── BL3515: p99 synthetic load gate (20 windows @ 4K) ──────────────────────
echo ""
echo "=== BL3515 Synthetic Load P99 Gate ==="
echo "Budget: 16.6 ms (p99, 20 windows @ 4K)"
echo ""

BL3515_OUTPUT=$(cargo test -p sankasi-compositor --release --test bl3515_frame_budget_p99 -- "$BL3515_TEST" --nocapture 2>&1) || {
    echo "FAIL: BL3515 synthetic load test did not complete successfully"
    echo "$BL3515_OUTPUT" | tail -30
    exit 1
}

echo "$BL3515_OUTPUT" | tail -20

# Parse p99 from BL3515-TIMING line.
# Format: BL3515-TIMING: min={}us median={}us p99={}us max={}us samples={}
P99_US=$(echo "$BL3515_OUTPUT" | grep -oP 'BL3515-TIMING:.*p99=\K[0-9]+' | head -1 || true)

if [ -z "$P99_US" ]; then
    if echo "$BL3515_OUTPUT" | grep -q "test result: ok"; then
        echo "PASS: BL3515 p99 synthetic load test passed (under 16.6 ms)"
        exit 0
    else
        echo "FAIL: could not parse BL3515 p99 timing from test output"
        exit 1
    fi
fi

P99_MS=$((P99_US / 1000))
BL3515_MIN=$(echo "$BL3515_OUTPUT" | grep -oP 'BL3515-TIMING:.*min=\K[0-9]+' | head -1 || true)
BL3515_MAX=$(echo "$BL3515_OUTPUT" | grep -oP 'BL3515-TIMING:.*max=\K[0-9]+' | head -1 || true)
BL3515_MEDIAN=$(echo "$BL3515_OUTPUT" | grep -oP 'BL3515-TIMING:.*median=\K[0-9]+' | head -1 || true)

echo ""
echo "Measured p99 compose (20 win @ 4K): ${P99_MS} ms (${P99_US} µs)"
[ -n "$BL3515_MIN" ] && echo "  min: $((BL3515_MIN / 1000)) ms (${BL3515_MIN} µs)"
[ -n "$BL3515_MEDIAN" ] && echo "  median: $((BL3515_MEDIAN / 1000)) ms (${BL3515_MEDIAN} µs)"
[ -n "$BL3515_MAX" ] && echo "  max: $((BL3515_MAX / 1000)) ms (${BL3515_MAX} µs)"

# Compare against baseline if available.
BASELINE_FILE="$SCRIPT_DIR/perf-baseline.json"
if [ -f "$BASELINE_FILE" ]; then
    BASELINE_P99=$(python3 -c "import json; print(json.load(open('$BASELINE_FILE'))['metrics']['compositor_p99_frame_us'])" 2>/dev/null || true)
    if [ -n "$BASELINE_P99" ]; then
        DELTA=$((P99_US - BASELINE_P99))
        echo "  baseline: $((BASELINE_P99 / 1000)) ms (${BASELINE_P99} µs), delta: $((DELTA / 1000)) ms (${DELTA} µs)"
        # Regression >1 ms (1000 µs) blocks merge.
        if [ "$DELTA" -gt 1000 ]; then
            echo "FAIL: BL3515 p99 regression of $((DELTA / 1000)) ms exceeds 1 ms threshold"
            exit 1
        fi
    fi
fi

BL3515_BUDGET_MS=$((BL3515_BUDGET_US / 1000))
if [ "$P99_US" -le "$BL3515_BUDGET_US" ]; then
    echo "PASS: BL3515 p99 within ${BL3515_BUDGET_MS}.6 ms budget"
    exit 0
else
    echo "FAIL: BL3515 p99 ${P99_MS} ms exceeds 16.6 ms budget"
    exit 1
fi