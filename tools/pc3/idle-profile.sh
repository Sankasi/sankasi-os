#!/usr/bin/env bash
# LT2/SC3: where an idle compositor's CPU goes. Samples every thread of the compositor over SECONDS (default 10): CPU % per
# thread name (the loop thread is "sankasi-composi"; named helpers: wp-prewarm, registry-query, deferred-startup, ...), then what the
# main loop says blocks its idle wait ("SC3: idle entry blocked") and its last per-second fps_log lines, and the busiest
# thread's kernel wait channel. Run on the test machine with the desktop idle (no check running). Prints INFO lines, never fails.
set -uo pipefail
SECONDS_N="${1:-10}"
PID=$(pidof -s sankasi-compositor || true)
[ -n "$PID" ] || { echo "FAIL idle-profile sankasi-compositor is not running"; exit 0; }
CLK=$(getconf CLK_TCK)
snap() { for t in /proc/$PID/task/*; do
    [ -r "$t/stat" ] || continue
    awk -v tid="$(basename "$t")" '{ s=$0; sub(/^[^(]*\(/,"",s); name=s; sub(/\).*$/,"",name); rest=s; sub(/^.*\) /,"",rest); n=split(rest,f," "); print tid, name, f[12]+f[13] }' "$t/stat"
  done; }
A=$(snap); sleep "$SECONDS_N"; B=$(snap)
echo "INFO idle-profile compositor pid $PID over ${SECONDS_N}s: CPU % of one core per thread"
join -j1 <(echo "$A" | awk '{print $1, $3}' | sort) <(echo "$B" | awk '{print $1, $2, $3}' | sort) | \
  awk -v clk="$CLK" -v secs="$SECONDS_N" '{ d=$4-$2; printf "%6.2f %s (tid %s)\n", 100*d/clk/secs, $3, $1 }' | sort -rn | head -8 | sed 's/^/INFO /'
TOP=$(join -j1 <(echo "$A" | awk '{print $1, $3}' | sort) <(echo "$B" | awk '{print $1, $2, $3}' | sort) | awk '{print $4-$2, $1}' | sort -rn | head -1 | awk '{print $2}')
[ -n "$TOP" ] && echo "INFO busiest thread tid $TOP wchan: $(cat /proc/$PID/task/$TOP/wchan 2>/dev/null) syscall: $(cut -d' ' -f1 /proc/$PID/task/$TOP/syscall 2>/dev/null)"
LOG="$HOME/.local/state/sankasi/session.log"
if [ -f "$LOG" ]; then
    echo "INFO last idle-entry diagnostic: $(tail -c 2000000 "$LOG" | grep -a 'idle entry blocked' | tail -1 | cut -c1-900)"
    tail -c 2000000 "$LOG" | grep -a 'fps_log' | tail -3 | cut -c1-300 | sed 's/^/INFO /'
fi
