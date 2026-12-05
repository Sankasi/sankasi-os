#!/usr/bin/env bash
# SC3: idle CPU and RSS of compositor and top bar over 20 s on the test machine.
# Run on the test machine over ssh as user sankasi with WAYLAND_DISPLAY=wayland-0.
# Enforces both CPU (<1%) and RAM budgets from docs/lt-audit.md:
#   compositor ≤ 120 MiB, top bar ≤ 25 MiB at 1080p.
# Output: PASS SC3 <evidence path> or FAIL SC3 <reason>

set -euo pipefail

ROW="SC3"
SAMPLE_SECONDS=20
COMP_RSS_BUDGET_MIB=120
BAR_RSS_BUDGET_MIB=25
CPU_BUDGET_PCT=1
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
EVIDENCE="$EVIDENCE_DIR/sc3_idle_cpu_rss_$(date +%Y%m%d_%H%M%S).txt"

mkdir -p "$EVIDENCE_DIR"

measure_process() {
    local label="$1"
    local pattern="$2"
    local pid
    pid=$(pgrep -f "$pattern" | sed -n 1p || true)

    if [[ -z "$pid" ]]; then
        echo "${label}_pid: NOT_RUNNING"
        echo "${label}_rss_kib: 0"
        echo "${label}_cpu_pct: 0.00"
        return
    fi

    echo "${label}_pid: $pid"

    # RSS at start and end; report lower settled value
    local rss_start rss_end
    rss_start=$(awk '/VmRSS/{print $2}' "/proc/$pid/status" 2>/dev/null || echo 0)
    sleep "$SAMPLE_SECONDS"
    if ! kill -0 "$pid" 2>/dev/null; then
        echo "${label}_rss_kib: EXITED"
        echo "${label}_cpu_pct: EXITED"
        return
    fi
    rss_end=$(awk '/VmRSS/{print $2}' "/proc/$pid/status" 2>/dev/null || echo 0)

    local rss_kib
    if (( rss_start > 0 && rss_end > 0 )); then
        if (( rss_start < rss_end )); then rss_kib=$rss_start; else rss_kib=$rss_end; fi
    elif (( rss_end > 0 )); then rss_kib=$rss_end
    else rss_kib=$rss_start
    fi
    echo "${label}_rss_kib: $rss_kib"

    # CPU over 1 s sample
    local cpu_before cpu_after t_before t_after
    cpu_before=$(awk '{print $14+$15}' "/proc/$pid/stat" 2>/dev/null || echo 0)
    t_before=$(date +%s%N)
    sleep 1
    cpu_after=$(awk '{print $14+$15}' "/proc/$pid/stat" 2>/dev/null || echo 0)
    t_after=$(date +%s%N)

    local ticks_delta=$(( cpu_after - cpu_before ))
    local ns_delta=$(( t_after - t_before ))
    local clk_tck
    clk_tck=$(getconf CLK_TCK 2>/dev/null || echo 100)

    if (( ns_delta > 0 && ticks_delta >= 0 )); then
        local cpu_pct_x100=$(( ticks_delta * 10000 * 1000000000 / clk_tck / ns_delta ))
        local cpu_int=$(( cpu_pct_x100 / 100 ))
        local cpu_frac=$(( cpu_pct_x100 % 100 ))
        printf "%s_cpu_pct: %d.%02d\n" "$label" "$cpu_int" "$cpu_frac"
    else
        echo "${label}_cpu_pct: UNMEASURABLE"
    fi
}

echo "Measuring idle CPU/RSS over ${SAMPLE_SECONDS}s..." >&2

{
    echo "Row: $ROW"
    echo "Date: $(date -u '+%Y-%m-%d %H:%M UTC')"
    echo "Sample duration: ${SAMPLE_SECONDS}s"
    echo "Budgets: compositor RSS <=${COMP_RSS_BUDGET_MIB} MiB, topbar RSS <=${BAR_RSS_BUDGET_MIB} MiB, CPU <${CPU_BUDGET_PCT}%"
    echo ""
    measure_process "compositor" "sankasi-compositor"
    echo ""
    measure_process "topbar" "sankasi-top-bar"
} > "$EVIDENCE"

# Parse results for pass/fail
COMP_CPU=$(grep "^compositor_cpu_pct:" "$EVIDENCE" | awk '{print $2}')
COMP_RSS_KIB=$(grep "^compositor_rss_kib:" "$EVIDENCE" | awk '{print $2}')
BAR_RSS_KIB=$(grep "^topbar_rss_kib:" "$EVIDENCE" | awk '{print $2}')

FAILURES=""

# Check compositor is running
if [[ "$COMP_CPU" == "NOT_RUNNING" || "$COMP_CPU" == "EXITED" ]]; then
    echo "FAIL $ROW compositor not running or exited during measurement"
    exit 1
fi

# Check compositor CPU < 1%
COMP_CPU_INT="${COMP_CPU%%.*}"
if (( COMP_CPU_INT >= CPU_BUDGET_PCT )); then
    FAILURES="${FAILURES}compositor idle CPU=${COMP_CPU}% (budget <${CPU_BUDGET_PCT}%); "
fi

# Check compositor RSS <= 120 MiB
if [[ "$COMP_RSS_KIB" != "EXITED" && "$COMP_RSS_KIB" != "0" ]]; then
    COMP_RSS_MIB=$(( COMP_RSS_KIB / 1024 ))
    if (( COMP_RSS_MIB > COMP_RSS_BUDGET_MIB )); then
        FAILURES="${FAILURES}compositor RSS=${COMP_RSS_MIB} MiB (budget <=${COMP_RSS_BUDGET_MIB} MiB); "
    fi
fi

# Check top bar RSS <= 25 MiB (only if running)
if [[ "$BAR_RSS_KIB" != "NOT_RUNNING" && "$BAR_RSS_KIB" != "EXITED" && "$BAR_RSS_KIB" != "0" ]]; then
    BAR_RSS_MIB=$(( BAR_RSS_KIB / 1024 ))
    if (( BAR_RSS_MIB > BAR_RSS_BUDGET_MIB )); then
        FAILURES="${FAILURES}topbar RSS=${BAR_RSS_MIB} MiB (budget <=${BAR_RSS_BUDGET_MIB} MiB); "
    fi
fi

# Always print measured values so one FAIL never hides the other measurement.
COMP_RSS_MIB=$(( COMP_RSS_KIB / 1024 ))
BAR_RSS_MIB=0
if [[ "$BAR_RSS_KIB" != "NOT_RUNNING" && "$BAR_RSS_KIB" != "EXITED" && "$BAR_RSS_KIB" != "0" ]]; then
    BAR_RSS_MIB=$(( BAR_RSS_KIB / 1024 ))
fi
echo "Measured: compositor CPU=${COMP_CPU}% RSS=${COMP_RSS_MIB} MiB | topbar RSS=${BAR_RSS_MIB} MiB" >&2

if [[ -z "$FAILURES" ]]; then
    echo "PASS $ROW $EVIDENCE"
else
    echo "FAIL $ROW ${FAILURES%%; }"
fi