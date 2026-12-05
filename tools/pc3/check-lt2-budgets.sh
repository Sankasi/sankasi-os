#!/usr/bin/env bash
# LT2 / BL750: measure the compositor's binary size, idle RSS, idle CPU and start-up time (and the top bar's idle RSS) on
# the test machine, print one table, and compare each with the budgets in docs/budgets.md (the same defaults are built in below).
#   binary size   stat of /usr/bin/sankasi-compositor
#   idle RSS      lower of VmRSS at the start and the end of a 30 s sample, compositor and top bar
#   idle CPU      compositor utime+stime over that sample, % of one core
#   start-up      the SC4 lines of the latest compositor start in session.log: first_frame_presented_ms (first occurrence
#                 after the last "SC4 exec_boottime_ms") and launch_to_first_frame_ms
# Run on the test machine as the session user, with the desktop idle (never from a builder). Standalone: bash + /proc.
# Outputs exactly: PASS LT2-BUDGETS <evidence> or FAIL LT2-BUDGETS <reason>
set -uo pipefail
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"

ROW="LT2-BUDGETS"
SAMPLE_SECONDS="${SAMPLE_SECONDS:-30}"
EVIDENCE_DIR="${HOME}/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"
EVIDENCE="$EVIDENCE_DIR/lt2_budgets_$(date +%Y%m%d_%H%M%S).txt"
SESSION_LOG="${HOME}/.local/state/sankasi/session.log"

# budgets: built in, replaced by docs/budgets.md when run from a checkout
B_BINARY_KIB=28672; B_COMP_RSS_MIB=120; B_BAR_RSS_MIB=25; B_CPU_PCT=1.0; B_FIRST_FRAME_MS=500; B_LAUNCH_MS=1500
DOC="${SCRIPT_DIR}/../../docs/budgets.md"
if [ -f "$DOC" ]; then
    get() { grep -E "^\| $1 \|" "$DOC" | sed -n 1p | awk -F'|' '{gsub(/ /,"",$3); print $3}'; }
    v=$(get compositor_binary_kib); [ -n "$v" ] && B_BINARY_KIB=$v
    v=$(get compositor_idle_rss_mib); [ -n "$v" ] && B_COMP_RSS_MIB=$v
    v=$(get top_bar_idle_rss_mib); [ -n "$v" ] && B_BAR_RSS_MIB=$v
    v=$(get compositor_idle_cpu_pct); [ -n "$v" ] && B_CPU_PCT=$v
    v=$(get first_frame_ms); [ -n "$v" ] && B_FIRST_FRAME_MS=$v
    v=$(get launch_to_first_frame_ms); [ -n "$v" ] && B_LAUNCH_MS=$v
fi

fail() { echo "FAIL $ROW $1"; [ -f "$EVIDENCE" ] && cat "$EVIDENCE" >&2; exit 1; }

BIN=""
for c in /usr/bin/sankasi-compositor /usr/local/bin/sankasi-compositor; do [ -x "$c" ] && { BIN=$c; break; }; done
[ -n "$BIN" ] || fail "sankasi-compositor binary not found"
COMP_PID=$(pidof -s sankasi-compositor || true)  # comm is truncated to 15 chars, pgrep -x never matches
[ -n "$COMP_PID" ] || fail "sankasi-compositor is not running"
BAR_PID=$(pgrep -x sankasi-top-bar | sed -n 1p || true)

rss_kib() { awk '/VmRSS/{print $2}' "/proc/$1/status" 2>/dev/null || echo 0; }
ticks() { awk '{print $14+$15}' "/proc/$1/stat" 2>/dev/null || echo 0; }
lower() { if [ "$1" -gt 0 ] && [ "$2" -gt 0 ]; then [ "$1" -lt "$2" ] && echo "$1" || echo "$2"; else [ "$2" -gt 0 ] && echo "$2" || echo "$1"; fi; }

BIN_KIB=$(( $(stat -c%s "$BIN") / 1024 ))

CR0=$(rss_kib "$COMP_PID"); BR0=0; [ -n "$BAR_PID" ] && BR0=$(rss_kib "$BAR_PID")
T0=$(date +%s%N); C0=$(ticks "$COMP_PID")
sleep "$SAMPLE_SECONDS"
kill -0 "$COMP_PID" 2>/dev/null || fail "the compositor exited during the ${SAMPLE_SECONDS}s sample"
T1=$(date +%s%N); C1=$(ticks "$COMP_PID")
CR1=$(rss_kib "$COMP_PID"); BR1=0; [ -n "$BAR_PID" ] && BR1=$(rss_kib "$BAR_PID")
COMP_RSS_KIB=$(lower "$CR0" "$CR1"); BAR_RSS_KIB=$(lower "$BR0" "$BR1")
CLK=$(getconf CLK_TCK)
CPU_X100=$(( (C1 - C0) * 10000 * 1000000000 / CLK / (T1 - T0) ))
CPU_FMT="$((CPU_X100 / 100)).$(printf '%02d' $((CPU_X100 % 100)))"

# start-up: the latest compositor start in the session log
FIRST_MS=""; LAUNCH_MS=""
if [ -f "$SESSION_LOG" ]; then
    # the whole file is searched for the latest start (a per-frame line can push a start out of the last megabytes), and only
    # the first 100000 lines of it are read
    N=$(grep -an "SC4 exec_boottime_ms=" "$SESSION_LOG" | tail -1 | cut -d: -f1)
    if [ -n "$N" ]; then
        AFTER=$(sed -n "${N},$((N + 99999))p;$((N + 100000))q" "$SESSION_LOG")
        FIRST_MS=$(printf '%s\n' "$AFTER" | grep "SC4 first_frame_presented_ms=" | sed -n 1p | sed -n 's/.*first_frame_presented_ms=\([0-9]*\).*/\1/p')
        LAUNCH_MS=$(printf '%s\n' "$AFTER" | grep "SC4 first_frame_boottime_ms=" | sed -n 1p | sed -n 's/.*launch_to_first_frame_ms=\([0-9]*\).*/\1/p')
    fi
fi

status() { # measured budget -> OK/OVER (decimal safe via awk)
    awk -v m="$1" -v b="$2" 'BEGIN{print (m+0 > b+0) ? "OVER" : "OK"}'
}
OVER=""
row() { # name measured unit budget
    local s; s=$(status "$2" "$4")
    printf "%-34s %12s %-5s %10s %-5s %s\n" "$1" "$2" "$3" "$4" "$3" "$s"
    [ "$s" = OVER ] && OVER="${OVER}$1 $2$3 > $4$3; "
}
{
    echo "=== LT2 budgets === $(date -u '+%Y-%m-%d %H:%M UTC') host $(hostname) sample ${SAMPLE_SECONDS}s binary $BIN pid $COMP_PID"
    printf "%-34s %12s %-5s %10s %-5s %s\n" metric measured "" budget "" status
    row "compositor binary" "$BIN_KIB" KiB "$B_BINARY_KIB"
    row "compositor idle RSS" "$((COMP_RSS_KIB / 1024))" MiB "$B_COMP_RSS_MIB"
    if [ -n "$BAR_PID" ]; then row "top bar idle RSS" "$((BAR_RSS_KIB / 1024))" MiB "$B_BAR_RSS_MIB"; else echo "top bar idle RSS: not running (skipped)"; fi
    row "compositor idle CPU" "$CPU_FMT" "%" "$B_CPU_PCT"
    # what the resident set is made of: shared memory is the clients' own buffers (wl_shm pools of every open app window), so a
    # desktop with apps open is not an idle one; the evidence says how much of the figure is that
    awk '/^(RssAnon|RssFile|RssShmem):/{printf "compositor %s %d MiB; ", $1, $2/1024}' "/proc/$COMP_PID/status" | sed 's/^/note: /'; echo
    echo "note: windows of other apps open: $(pgrep -u "$(id -u)" -c -f 'sankasi-(files|settings|store|terminal|text|system-monitor)' || true) app processes"
    if [ -n "$FIRST_MS" ]; then row "start-up: first frame" "$FIRST_MS" ms "$B_FIRST_FRAME_MS"; else echo "start-up: first frame: no SC4 line for the latest start (restart the session on a build with BL715/BL736)"; fi
    if [ -n "$LAUNCH_MS" ]; then row "start-up: launch to first frame" "$LAUNCH_MS" ms "$B_LAUNCH_MS"; else echo "start-up: launch to first frame: no SC4 line for the latest start"; fi
} > "$EVIDENCE"
cat "$EVIDENCE"

[ -n "$FIRST_MS" ] && [ -n "$LAUNCH_MS" ] || fail "start-up not measured: no SC4 exec/first-frame lines for the latest compositor start in $SESSION_LOG"
[ -z "$OVER" ] || fail "over budget: ${OVER%; } (see $EVIDENCE)"
echo "PASS $ROW all budgets met (evidence: $EVIDENCE)"
