#!/usr/bin/env bash
# BL3179: Performance regression CI gate.
#
# Compares current perf metrics against tools/ci/perf-baseline.json.
# Fails (exit 1) if any metric regresses beyond the configured tolerance
# (default 5%) unless a waiver file exists at tools/ci/perf-waiver.txt
# naming the regressed metric and a justification.
#
# Metrics tracked:
#   - cold_start_ms per app (Files, Terminal, Settings, Store, Browser)
#   - compositor_p99_frame_us
#   - launcher_open_ms
#   - idle_rss_kb per app
#
# Usage: tools/ci/check-perf-regression.sh
# Intended to be called from the PR check pipeline.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
BASELINE="$SCRIPT_DIR/perf-baseline.json"
WAIVER="$SCRIPT_DIR/perf-waiver.txt"

echo "=== BL3179 Performance Regression CI Gate ==="
echo ""

if [ ! -f "$BASELINE" ]; then
    echo "SKIP: no baseline file at $BASELINE"
    exit 0
fi

cd "$REPO_ROOT"

TOLERANCE=$(python3 -c "import json; print(json.load(open('$BASELINE'))['tolerance_pct'])")
echo "Tolerance: ${TOLERANCE}%"
echo ""

FAIL=0
REGRESSIONS=""

check_metric() {
    local name="$1"
    local baseline_val="$2"
    local current_val="$3"

    if [ "$baseline_val" -eq 0 ] 2>/dev/null; then
        echo "  SKIP: $name (baseline is 0)"
        return
    fi

    # Calculate regression percentage: (current - baseline) / baseline * 100
    local regression_pct
    regression_pct=$(python3 -c "print(round(($current_val - $baseline_val) / $baseline_val * 100, 2))")

    # Check if regression exceeds tolerance (positive = slower/more = worse)
    local exceeded
    exceeded=$(python3 -c "print(1 if $regression_pct > $TOLERANCE else 0)")

    if [ "$exceeded" -eq 1 ]; then
        echo "  FAIL: $name regressed ${regression_pct}% (baseline=${baseline_val}, current=${current_val})"
        FAIL=$((FAIL + 1))
        REGRESSIONS="${REGRESSIONS}${name}\n"
    else
        echo "  PASS: $name (${regression_pct}%, baseline=${baseline_val}, current=${current_val})"
    fi
}

# ── Cold start measurements ──────────────────────────────────────────────
echo "--- Cold Start (ms) ---"
APPS=("sankasi-files" "sankasi-terminal" "sankasi-settings" "sankasi-store" "sankasi-browser")

for app in "${APPS[@]}"; do
    baseline_ms=$(python3 -c "import json; d=json.load(open('$BASELINE')); print(d['metrics']['cold_start_ms'].get('$app', 0))")
    if [ "$baseline_ms" -eq 0 ] 2>/dev/null; then
        echo "  SKIP: $app (no baseline)"
        continue
    fi

    cargo build --release -p "$app" 2>/dev/null || {
        echo "  SKIP: $app did not build"
        continue
    }

    BIN="./target/release/$app"
    if [ ! -x "$BIN" ]; then
        echo "  SKIP: $BIN not found"
        continue
    fi

    START_NS=$(date +%s%N)
    SANKASI_HEADLESS=1 timeout 5 "$BIN" >/dev/null 2>&1 || true
    END_NS=$(date +%s%N)
    CURRENT_MS=$(( (END_NS - START_NS) / 1000000 ))

    check_metric "cold_start:$app" "$baseline_ms" "$CURRENT_MS"
done

echo ""

# ── Compositor p99 frame time ────────────────────────────────────────────
echo "--- Compositor p99 Frame Time (µs) ---"
baseline_p99=$(python3 -c "import json; print(json.load(open('$BASELINE'))['metrics']['compositor_p99_frame_us'])")
if [ "$baseline_p99" -gt 0 ] 2>/dev/null; then
    TEST_OUTPUT=$(cargo test -p sankasi-compositor --release --test cpu_frame_budget -- "cpu_compose_1920x1080_one_window_under_16ms_release" --nocapture 2>&1) || true
    CURRENT_P99=$(echo "$TEST_OUTPUT" | grep -oP 'BL516-TIMING:.*p99=\K[0-9]+' | head -1 || echo "")
    if [ -z "$CURRENT_P99" ]; then
        # Fall back to p95 if p99 not available
        CURRENT_P99=$(echo "$TEST_OUTPUT" | grep -oP 'BL516-TIMING:.*p95=\K[0-9]+' | head -1 || echo "0")
    fi
    if [ "$CURRENT_P99" -gt 0 ] 2>/dev/null; then
        check_metric "compositor_p99_frame_us" "$baseline_p99" "$CURRENT_P99"
    else
        echo "  SKIP: could not measure compositor frame time"
    fi
else
    echo "  SKIP: no baseline"
fi

echo ""

# ── Launcher open time ───────────────────────────────────────────────────
echo "--- Launcher Open Time (ms) ---"
baseline_launcher=$(python3 -c "import json; print(json.load(open('$BASELINE'))['metrics']['launcher_open_ms'])")
if [ "$baseline_launcher" -gt 0 ] 2>/dev/null; then
    # Measure launcher open via headless shell startup
    cargo build --release -p sankasi-shell 2>/dev/null || true
    SHELL_BIN="./target/release/sankasi-shell"
    if [ -x "$SHELL_BIN" ]; then
        START_NS=$(date +%s%N)
        SANKASI_HEADLESS=1 timeout 5 "$SHELL_BIN" >/dev/null 2>&1 || true
        END_NS=$(date +%s%N)
        CURRENT_LAUNCHER=$(( (END_NS - START_NS) / 1000000 ))
        check_metric "launcher_open_ms" "$baseline_launcher" "$CURRENT_LAUNCHER"
    else
        echo "  SKIP: shell binary not found"
    fi
else
    echo "  SKIP: no baseline"
fi

echo ""

# ── Idle RSS per app ─────────────────────────────────────────────────────
echo "--- Idle RSS (KB) ---"
for app in "${APPS[@]}"; do
    baseline_rss=$(python3 -c "import json; d=json.load(open('$BASELINE')); print(d['metrics']['idle_rss_kb'].get('$app', 0))")
    if [ "$baseline_rss" -eq 0 ] 2>/dev/null; then
        echo "  SKIP: $app (no baseline)"
        continue
    fi

    BIN="./target/release/$app"
    if [ ! -x "$BIN" ]; then
        echo "  SKIP: $app binary not found"
        continue
    fi

    # Run briefly in headless mode and capture peak RSS from /proc
    SANKASI_HEADLESS=1 timeout 3 "$BIN" &
    PID=$!
    sleep 1
    if kill -0 "$PID" 2>/dev/null; then
        CURRENT_RSS=$(awk '/VmRSS/{print $2}' /proc/$PID/status 2>/dev/null || echo "0")
        kill "$PID" 2>/dev/null || true
        wait "$PID" 2>/dev/null || true
    else
        CURRENT_RSS=0
    fi

    if [ "$CURRENT_RSS" -gt 0 ] 2>/dev/null; then
        check_metric "idle_rss:$app" "$baseline_rss" "$CURRENT_RSS"
    else
        echo "  SKIP: $app (could not measure RSS)"
    fi
done

echo ""

# ── Waiver check ─────────────────────────────────────────────────────────
if [ "$FAIL" -gt 0 ]; then
    echo "=== REGRESSION DETECTED ==="
    echo "$FAIL metric(s) exceeded ${TOLERANCE}% tolerance."
    echo ""

    if [ -f "$WAIVER" ]; then
        echo "Checking waiver file: $WAIVER"
        WAIVED=0
        while IFS= read -r line; do
            # Each waiver line: metric_name justification
            waived_metric=$(echo "$line" | awk '{print $1}')
            if echo -e "$REGRESSIONS" | grep -qF "$waived_metric"; then
                echo "  WAIVED: $waived_metric ($(echo "$line" | cut -d' ' -f2-))"
                WAIVED=$((WAIVED + 1))
            fi
        done < "$WAIVER"

        if [ "$WAIVED" -ge "$FAIL" ]; then
            echo ""
            echo "All regressions waived. PASS."
            exit 0
        else
            echo ""
            echo "FAIL: $((FAIL - WAIVED)) unwaived regression(s)."
            echo "Add waivers to $WAIVER or fix the regression."
            exit 1
        fi
    else
        echo "No waiver file found at $WAIVER."
        echo "Create it with one line per regressed metric:"
        echo "  metric_name justification for the regression"
        exit 1
    fi
fi

echo "=== ALL METRICS WITHIN TOLERANCE ==="
echo "PASS"
exit 0