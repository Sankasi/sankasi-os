#!/usr/bin/env bash
# BL688: idle CPU budget. With the session idle (4 or more apps open, nothing moving), the compositor plus the apps use
# under 2 % of one core in total over 60 s. Regression guard for the 97 % busy loops.
#
# Standalone: bash + /proc. Run on the test machine as the session user (never from a builder). Counts the compositor, the top bar
# and every sankasi-ui / sankasi-* app process of the session.
# Outputs exactly: PASS bl688-idle-cpu-budget <evidence_path> or FAIL bl688-idle-cpu-budget <reason>
set -euo pipefail

ROW="bl688-idle-cpu-budget"
SECONDS_SAMPLED="${SAMPLE_SECONDS:-60}"
BUDGET_X100=200   # 2.00 % of one core
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
EVIDENCE="$EVIDENCE_DIR/bl688_idle_cpu_$(date +%Y%m%d_%H%M%S).txt"
mkdir -p "$EVIDENCE_DIR"

fail() { echo "FAIL $ROW $1"; exit 1; }

pids() {
    pgrep -u "$(id -u)" -f 'sankasi-compositor|sankasi-top-bar|sankasi-ui|sankasi-[a-z-]+' | grep -vx "$$" || true
}

ticks() { # utime+stime of a pid, 0 if gone
    awk '{print $14+$15}' "/proc/$1/stat" 2>/dev/null || echo 0
}

PIDS=$(pids | sort -u)
[ -n "$PIDS" ] || fail "no session processes found (is the session running?)"
pidof sankasi-compositor >/dev/null || fail "sankasi-compositor not running"

declare -A BEFORE
for p in $PIDS; do BEFORE[$p]=$(ticks "$p"); done
T0=$(date +%s%N)
sleep "$SECONDS_SAMPLED"
T1=$(date +%s%N)
CLK=$(getconf CLK_TCK)

TOTAL=0
{
    echo "row: $ROW  sampled: ${SECONDS_SAMPLED}s  budget: total < 2 % of one core"
    for p in $PIDS; do
        after=$(ticks "$p")
        d=$(( after - ${BEFORE[$p]} ))
        [ "$d" -lt 0 ] && d=0
        TOTAL=$(( TOTAL + d ))
        printf "%s %s ticks=%s\n" "$p" "$(tr '\0' ' ' < /proc/$p/cmdline 2>/dev/null | cut -c1-60)" "$d"
    done
    NS=$(( T1 - T0 ))
    PCT_X100=$(( TOTAL * 10000 * 1000000000 / CLK / NS ))
    echo "total_cpu_pct: $((PCT_X100 / 100)).$(printf '%02d' $((PCT_X100 % 100)))"
    echo "windows_hint: open the 4 apps (Files, Settings, Terminal, Calculator) before running"
    echo "$PCT_X100" > "$EVIDENCE.pct"
} > "$EVIDENCE"
PCT_X100=$(cat "$EVIDENCE.pct"); rm -f "$EVIDENCE.pct"

if [ "$PCT_X100" -ge "$BUDGET_X100" ]; then
    fail "idle CPU $((PCT_X100 / 100)).$(printf '%02d' $((PCT_X100 % 100))) % of one core over ${SECONDS_SAMPLED}s (budget < 2 %), see $EVIDENCE"
fi
echo "PASS $ROW $EVIDENCE"
