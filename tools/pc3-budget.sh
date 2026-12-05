#!/usr/bin/env bash
# BL84: the test machine memory/CPU budget measurement script (standalone).
# Measures RSS (MiB) and CPU% per Sankasi process after idle settle,
# with optional Firefox. Prints a Markdown table to stdout.
# No git, no repo paths — runs on a plain Sankasi install.
#
# Usage: pc3-budget.sh [--with-firefox] [--idle SECONDS]
# Default idle wait: 600 s (ten minutes in either mode).
# Capture each run to a separate report; preserve docs/lightweight.md guidance.

set -euo pipefail
usage() { echo 'Usage: pc3-budget.sh [--with-firefox] [--idle SECONDS] [--sample SECONDS]' >&2; }

# Accept the standard equals spelling without changing the existing argument
# validation or the tracked sampler/browser lifecycle.
normalized=()
for argument in "$@"; do
 case "$argument" in
 --sample=*) normalized+=(--sample "${argument#*=}") ;;
 --idle=*) normalized+=(--idle "${argument#*=}") ;;
 *) normalized+=("$argument") ;;
 esac
done
set -- "${normalized[@]}"

# BL1632: `pc3-budget.sh --frame-miss-gate [frame-miss-gate options]` runs the scripted headless frame session (FRAME_MISS_GATE names the
# binary, default frame-miss-gate on PATH) and exits with its status: non-zero when FrameMissed exceeds 1 % of presented frames.
if [[ "${1:-}" == "--frame-miss-gate" ]]; then
  shift
  exec "${FRAME_MISS_GATE:-frame-miss-gate}" "$@"
fi

WITH_FIREFOX=false
IDLE_WAIT_S=600
SAMPLE_S=1
FIREFOX_LOG=
FIREFOX_PROFILE=
SETTLE_PID=
SAMPLER_PID=
CPU_REPORT=

while [[ $# -gt 0 ]]; do
 case "$1" in
 --with-firefox) WITH_FIREFOX=true; shift ;;
 --sample)
   if [[ $# -lt 2 || ! "$2" =~ ^[0-9]+([.][0-9]+)?$ ]] || ! awk -v n="${2:-0}" 'BEGIN {exit !(n > 0)}'; then
     echo "--sample requires a positive number of seconds" >&2; exit 2
   fi
   SAMPLE_S="$2"; shift 2 ;;
 --idle)
   if [[ $# -lt 2 || ! "$2" =~ ^[0-9]+([.][0-9]+)?$ ]]; then
     echo "--idle requires a nonnegative number of seconds" >&2; usage; exit 2
   fi
   IDLE_WAIT_S="$2"; shift 2 ;;
 *) echo "Unknown option: $1" >&2; exit 1 ;;
 esac
done

export LC_ALL=C

cleanup() {
 if [[ -n $SAMPLER_PID ]]; then
   kill "$SAMPLER_PID" 2>/dev/null || true
   wait "$SAMPLER_PID" 2>/dev/null || true
 fi
 [[ -z $CPU_REPORT ]] || rm -f "$CPU_REPORT"
 if [[ -n $SETTLE_PID ]]; then
   kill "$SETTLE_PID" 2>/dev/null || true
   wait "$SETTLE_PID" 2>/dev/null || true
 fi
 if [[ -n "${FIREFOX_PID:-}" ]]; then
   kill "$FIREFOX_PID" 2>/dev/null || true
   wait "$FIREFOX_PID" 2>/dev/null || true
 fi
 [[ -z $FIREFOX_LOG ]] || rm -f "$FIREFOX_LOG"
 [[ -z $FIREFOX_PROFILE ]] || rm -rf -- "$FIREFOX_PROFILE"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

echo "# BL84 — PC3 Memory and CPU Budgets"
echo ""
echo "Measured: $(date -u '+%Y-%m-%d %H:%M UTC')"
echo "Mode: $([ "$WITH_FIREFOX" = true ] && echo 'With Firefox running' || echo 'Baseline (no Firefox)')"
echo "Idle settle: ${IDLE_WAIT_S}s"
echo ""

if $WITH_FIREFOX; then
 echo "Launching Firefox..." >&2
 browser=$(command -v firefox || command -v firefox-esr || true)
 if [[ -z $browser ]]; then echo "Firefox is not installed." >&2; exit 1; fi
 FIREFOX_LOG=$(mktemp)
 FIREFOX_PROFILE=$(mktemp -d)
 "$browser" --no-remote --profile "$FIREFOX_PROFILE" about:blank >"$FIREFOX_LOG" 2>&1 &
 FIREFOX_PID=$!
fi
echo "Waiting ${IDLE_WAIT_S}s for desktop idle settle..." >&2
# Bash runs signal traps promptly while its wait builtin is suspended.
sleep "$IDLE_WAIT_S" &
SETTLE_PID=$!
wait "$SETTLE_PID"
SETTLE_PID=
if $WITH_FIREFOX && ! kill -0 "$FIREFOX_PID" 2>/dev/null; then
 echo "Firefox did not remain running; start with a closed browser session." >&2
 cat "$FIREFOX_LOG" >&2
 exit 1
fi

echo "| Process | PID | RSS (MiB) | CPU% | Notes |"
echo "|---|---|---|---|---|"

GRAND_TOTAL_RSS_KB=0
MATCHED=0
GRAND_TOTAL_CPU="0"

# Use explicit wide comm output: ps otherwise truncates long process names.
# Capture ps first so a failed measurement cannot silently become an empty report.
if processes=$(ps -eo pid=,%cpu=,rss=,comm:64= --sort=-rss); then
 :
else
 status=$?
 echo "Cannot measure process budgets: ps failed" >&2
 exit "$status"
fi
if ! $WITH_FIREFOX && awk '$4 ~ /^firefox/ {found=1} END {exit !found}' <<< "$processes"; then
 echo "Baseline requires Firefox to be closed; no baseline summary was recorded." >&2
 exit 1
fi
# BL84: use interval CPU ticks, preserving the standalone ps inventory and
# all launch, baseline, error and cleanup checks above.
# Keep the sampler as a tracked child so Bash can interrupt its wait promptly.
CPU_REPORT=$(mktemp)
SANKASI_BUDGET_BROWSER_PID="${FIREFOX_PID:-}" "$(command -v python3 || echo /usr/bin/python3)" - "$SAMPLE_S" "$WITH_FIREFOX" >"$CPU_REPORT" <<'PYCPU' &
import os
from pathlib import Path
import sys
import subprocess
import time

browser_root = os.environ.get("SANKASI_BUDGET_BROWSER_PID", "")
browser_root = int(browser_root) if browser_root else None


def snapshot():
    rows = {}
    # Use the same process inventory as the shell measurement check.
    inventory = subprocess.run(['ps', '-eo', 'pid='], capture_output=True, text=True, check=True)
    for pid in inventory.stdout.split():
        path = Path('/proc') / pid / 'stat'
        try:
            data = path.read_text()
            end = data.rindex(')')
            name = data[data.index('(') + 1:end]
            # Kernel comm is truncated; argv[0] retains installed binary names.
            # Interpreted apps that explicitly name themselves still use comm.
            try:
                command = path.with_name('cmdline').read_bytes().split(b'\0', 1)[0]
                executable = os.path.basename(os.fsdecode(command))
            except OSError:
                # Restricted cmdline access must not hide a readable stat row.
                executable = ''
            if executable.startswith(('sankasi-', 'sankasi-', 'firefox')):
                name = executable
            fields = data[end + 2:].split()
            # Zombies still have /proc entries but have already exited.
            if fields[0] in ('Z', 'X', 'x'):
                continue
            rows[int(path.parent.name)] = (name, int(fields[11]) + int(fields[12]),
                fields[19], int(fields[21]) * os.sysconf('SC_PAGE_SIZE') // 1024, int(fields[1]))
        except (OSError, ValueError, IndexError):
            continue
    # Browser helpers use names such as Web Content and Socket Process.
    browser = {pid for pid, row in rows.items() if row[0].startswith('firefox')}
    if browser_root in rows:
        browser.add(browser_root)
    while True:
        descendants = {pid for pid, row in rows.items() if row[4] in browser}
        expanded = browser | descendants
        if expanded == browser:
            break
        browser = expanded
    return {pid: (*row[:4], 'browser' if pid in browser else 'desktop')
            for pid, row in rows.items()
            if pid in browser or row[0].startswith(('sankasi-', 'sankasi-'))}


before = snapshot()
started = time.monotonic()
time.sleep(float(sys.argv[1]))
after = snapshot()
elapsed = time.monotonic() - started
if sys.argv[2] != 'true' and any(row[0].startswith('firefox') for row in after.values()):
    sys.exit('Baseline requires Firefox to be closed; no baseline summary was recorded.')
if sys.argv[2] == 'true' and browser_root not in after:
    sys.exit('Firefox exited during sampling; no browser budget measured')
# A departing process must not silently disappear from the desktop totals.
if before.keys() != after.keys():
    sys.exit('Process set changed during CPU sample; retry measurement')
for pid, (name, ticks, birth, rss, kind) in sorted(after.items(), key=lambda item: item[1][3], reverse=True):
    previous = before.get(pid)
    if previous is None or previous[2] != birth:
        sys.exit('Process set changed during CPU sample; retry measurement')
    cpu = max(0, ticks - previous[1]) / os.sysconf('SC_CLK_TCK') / elapsed * 100
    print(f'{pid} {cpu:.2f} {rss} {kind} {name}')
print(f'CPU sample: {elapsed:.3f}s (one logical CPU = 100%)', file=sys.stderr)
PYCPU
SAMPLER_PID=$!
wait "$SAMPLER_PID"
SAMPLER_PID=
processes=$(cat "$CPU_REPORT")
while read -r pid cpu rss_kb kind comm; do
 [[ -n "$pid" ]] || continue

 MATCHED=$((MATCHED + 1))
 rss_mb=$(awk -v kb="$rss_kb" 'BEGIN {printf "%.2f", kb / 1024}')
 cpu_val=${cpu:-0}

 GRAND_TOTAL_RSS_KB=$((GRAND_TOTAL_RSS_KB + rss_kb))
 GRAND_TOTAL_CPU=$(echo "$GRAND_TOTAL_CPU $cpu_val" | awk '{printf "%.2f", $1 + $2}')

 notes=""
 [[ "$kind" != browser ]] || notes="browser"
 case "$comm" in
 sankasi-composi*) notes="compositor core" ;;
 sankasi-top-bar*) notes="top bar" ;;
 firefox*|firefox-esr*) notes="browser" ;;
 esac

 echo "| $comm | $pid | $rss_mb | $cpu_val | $notes |"
done <<< "$processes"

echo ""
if [[ "$MATCHED" -eq 0 ]]; then
 echo "No Sankasi/Sankasi processes found; no desktop budget measured." >&2
 exit 1
fi
echo "## Summary"
echo ""
echo "- **Total RSS**: $(awk -v kb="$GRAND_TOTAL_RSS_KB" 'BEGIN {printf "%.2f", kb / 1024}') MiB"
echo "- **Total CPU**: ${GRAND_TOTAL_CPU}%"

echo "- **Processes**: $MATCHED"
echo "CPU% is the interval average (one logical CPU = 100%). RSS counts shared pages in each process."
