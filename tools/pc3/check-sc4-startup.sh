#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock (exactly once; _PC3_INPUT_LOCK_FD guards re-entry)
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL364 / SC4: start-up budget — first frame within 500 ms, measured on the test machine.
#
# Reads the most recent SC4 first_frame_presented_ms line from the compositor
# session log (~/.local/state/sankasi/session.log per CHECK-RULES rule 12).
# Scopes to the current compositor session by finding the last "compositor
# initialized" marker and only reading first_frame entries after it, avoiding
# stale entries from previous boots. Uses tail -c on the large log file
# before grep to avoid scanning hundreds of MB (rule 12).
# Fails above 500 ms; prints the measured value for the checklist.
#
# Run on the test machine over ssh as user sankasi with WAYLAND_DISPLAY=wayland-0.
# Outputs exactly: PASS SC4 <evidence> or FAIL SC4 <reason>

set -euo pipefail

ROW="SC4"
BUDGET_MS=500
SESSION_LOG="$HOME/.local/state/sankasi/session.log"

if [ ! -f "$SESSION_LOG" ]; then
    echo "FAIL $ROW session log not found at $SESSION_LOG"
    exit 0
fi

# Scope to the latest compositor start: the compositor logs "SC4 exec_boottime_ms=" first thing when it starts, so the lines
# from the LAST such line on are this start's (a log holds many boots). The first-frame lines are read as the FIRST occurrence
# in that range, and there must be exactly one of each (BL736: they were logged every second, which made the figure grow).
# The log can be hundreds of MB and a per-frame line can push a start out of its last megabytes (the test machine 26 Nov: the check found no
# lines for a start whose phases line was in the file), so the start is found with grep over the whole file (a count of
# lines, not a copy of it) and only the first 100000 lines of it are read.
EXEC_N=$(grep -an "SC4 exec_boottime_ms=" "$SESSION_LOG" | tail -1 | cut -d: -f1) || true
if [ -n "$EXEC_N" ]; then
    AFTER=$(sed -n "${EXEC_N},$((EXEC_N + 99999))p;$((EXEC_N + 100000))q" "$SESSION_LOG")
else
    # a build without BL715: scope by the init marker, as before
    INIT_N=$(grep -an "Sankasi OS compositor initialized" "$SESSION_LOG" | tail -1 | cut -d: -f1) || true
    if [ -n "$INIT_N" ]; then AFTER=$(sed -n "${INIT_N},$((INIT_N + 99999))p;$((INIT_N + 100000))q" "$SESSION_LOG"); else AFTER=$(tail -c 5000000 "$SESSION_LOG"); fi
fi
FIRST_FRAME_LINE=$(printf '%s\n' "$AFTER" | grep "SC4 first_frame_presented_ms=" | sed -n 1p) || true
FRAME_LINES=$(printf '%s\n' "$AFTER" | grep -c "SC4 first_frame_presented_ms=") || true
if [ "${FRAME_LINES:-0}" -gt 1 ]; then
    echo "FAIL $ROW the first-frame line was logged ${FRAME_LINES} times for one compositor start (it must latch to the first presented frame)"
    exit 0
fi

if [ -z "$FIRST_FRAME_LINE" ]; then
    echo "FAIL $ROW no SC4 first_frame_presented_ms line in $SESSION_LOG"
    exit 0
fi

# Where the time went: the one "SC4 phases_ms name=+delta/total ..." line of this start (BL840), printed with the verdict.
PHASES=$(printf '%s\n' "$AFTER" | grep "SC4 phases_ms" | sed -n 1p | sed 's/.*SC4 phases_ms //') || true
PH=""; [ -n "$PHASES" ] && PH=" [phases: $PHASES]"

# Extract the numeric value after '='.
MEASURED_MS=$(echo "$FIRST_FRAME_LINE" | sed -n 's/.*SC4 first_frame_presented_ms=\([0-9]*\).*/\1/p')

if [ -z "$MEASURED_MS" ]; then
    echo "FAIL $ROW could not parse first_frame_presented_ms from: $FIRST_FRAME_LINE"
    exit 0
fi

if [ "$MEASURED_MS" -gt "$BUDGET_MS" ]; then
    echo "FAIL $ROW first frame ${MEASURED_MS} ms exceeds ${BUDGET_MS} ms budget (evidence: $SESSION_LOG)${PH}"
    exit 0
fi

# BL715: launch to first frame on the boot clock, from the exec of the compositor (the loader, early init and display
# bring-up included): "SC4 exec_boottime_ms=<t>" at start and "SC4 first_frame_boottime_ms=<t> launch_to_first_frame_ms=<d>"
# at the first presented frame. Read for the same (last) compositor start; the check is meant to be run after a session restart.
LAUNCH_BUDGET_MS="${SC4_LAUNCH_BUDGET_MS:-1500}"
LAUNCH_LINE=$(printf '%s\n' "$AFTER" | grep "SC4 first_frame_boottime_ms=" | sed -n 1p) || true
EXEC_LINE=$(printf '%s\n' "$AFTER" | grep "SC4 exec_boottime_ms=" | sed -n 1p) || true
if [ -z "$LAUNCH_LINE" ] || [ -z "$EXEC_LINE" ]; then
    echo "FAIL $ROW no exec/first-frame boot-clock lines (SC4 exec_boottime_ms / first_frame_boottime_ms) in $SESSION_LOG; restart the session on a build with BL715"
    exit 0
fi
LAUNCH_MS=$(echo "$LAUNCH_LINE" | sed -n 's/.*launch_to_first_frame_ms=\([0-9]*\).*/\1/p')
EXEC_T=$(echo "$EXEC_LINE" | sed -n 's/.*SC4 exec_boottime_ms=\([0-9]*\).*/\1/p')
FRAME_T=$(echo "$LAUNCH_LINE" | sed -n 's/.*SC4 first_frame_boottime_ms=\([0-9]*\).*/\1/p')
if [ -z "$LAUNCH_MS" ] || [ -z "$EXEC_T" ] || [ -z "$FRAME_T" ]; then
    echo "FAIL $ROW could not parse the boot-clock lines: $EXEC_LINE / $LAUNCH_LINE"
    exit 0
fi
# the two lines must belong together: the first frame is after exec, and the difference is the reported figure
DIFF=$(( FRAME_T - EXEC_T ))
if [ "$DIFF" -lt 0 ] || [ $(( DIFF - LAUNCH_MS )) -gt 50 ] || [ $(( LAUNCH_MS - DIFF )) -gt 50 ]; then
    echo "FAIL $ROW exec and first-frame lines are from different starts (exec ${EXEC_T}, frame ${FRAME_T}, reported ${LAUNCH_MS} ms)"
    exit 0
fi
if [ "$LAUNCH_MS" -gt "$LAUNCH_BUDGET_MS" ]; then
    echo "FAIL $ROW launch to first frame ${LAUNCH_MS} ms exceeds ${LAUNCH_BUDGET_MS} ms (exec ${EXEC_T}, frame ${FRAME_T}; evidence: $SESSION_LOG)${PH}"
    exit 0
fi

echo "PASS $ROW first frame ${MEASURED_MS} ms within ${BUDGET_MS} ms budget; launch to first frame ${LAUNCH_MS} ms within ${LAUNCH_BUDGET_MS} ms (evidence: $SESSION_LOG)${PH}"
exit 0