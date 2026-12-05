#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# SC10 (BL840): smooth animation. A scripted window open and close, three times, while the compositor's own field capture
# (OR19, compositor-timeline.request) records every frame; sc10_frames.py counts the frames that took more than one refresh
# interval and the vblanks dropped between presented frames. Budget (docs/budgets.md, "Animation"): at most 5 % of the
# animation's frames dropped, at the output's native mode (4K on the owner's monitor, 1080p on the test machine's other one).
#
# Run on the test machine over ssh as user sankasi. Outputs exactly: PASS SC10 <evidence> or FAIL SC10 <reason>

set -uo pipefail
ROW="SC10"
ALLOWED_PCT="${SC10_ALLOWED_DROPPED_PCT:-5}"
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
PERF_DIR="${SANKASI_PERF_DIR:-$XDG_RUNTIME_DIR/sankasi}"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
APP="${SC10_APP:-/usr/bin/sankasi-files}"
mkdir -p "$EVIDENCE_DIR" "$PERF_DIR"

if [ ! -S "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY" ]; then echo "FAIL $ROW no Wayland socket $XDG_RUNTIME_DIR/$WAYLAND_DISPLAY"; exit 0; fi
if [ ! -x "$APP" ]; then echo "FAIL $ROW $APP is not installed"; exit 0; fi

rm -f "$PERF_DIR/compositor-timeline.json"
printf '{"seconds": 12}' > "$PERF_DIR/compositor-timeline.request"
# the capture starts at the next frame boundary; give the loop a moment to see the request
sleep 1.5
for i in 1 2 3; do
    setsid "$APP" </dev/null >/tmp/sc10-app.log 2>&1 &
    PID=$!
    . "$(cd "$(dirname "$0")" && pwd)/pc3-track.sh"
    pc3_track_pid "$PID"
    sleep 1.8
    kill "$PID" 2>/dev/null || true
    wait "$PID" 2>/dev/null || true
    sleep 1.2
done
# the window ends at its fixed duration
for _ in $(seq 1 20); do [ -s "$PERF_DIR/compositor-timeline.json" ] && break; sleep 1; done
if [ ! -s "$PERF_DIR/compositor-timeline.json" ]; then
    echo "FAIL $ROW no field capture written to $PERF_DIR (compositor-timeline.json)"; exit 0
fi
EVIDENCE="$EVIDENCE_DIR/sc10-animation-frames-$(date +%Y%m%d-%H%M%S).json"
cp "$PERF_DIR/compositor-timeline.json" "$EVIDENCE"
RESULT=$(python3 -I "$SCRIPT_DIR/sc10_frames.py" "$EVIDENCE" "" "$ALLOWED_PCT" 2>&1)
RC=$?
if [ "$RC" -eq 0 ]; then
    echo "PASS $ROW animation frames within the allowance of ${ALLOWED_PCT}% dropped: $RESULT (evidence: $EVIDENCE)"
else
    echo "FAIL $ROW $RESULT (allowed ${ALLOWED_PCT}% dropped; evidence: $EVIDENCE)"
fi
exit 0
