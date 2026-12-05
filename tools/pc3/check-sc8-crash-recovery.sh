#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# SC8: compositor crash recovery — kill the compositor with SIGSEGV on the test machine,
# assert that the session recovers within 15 s.
# the test machine uses autologin, so after a crash there is no greeter: the session manager
# respawns the compositor and desktop directly. We accept either:
#   (a) greeter appears (non-autologin / greetd fallback), OR
#   (b) a NEW compositor PID appears AND the top bar is drawn (autologin path).
# Run on the test machine over ssh as user sankasi.
# Output: PASS SC8 <evidence path> or FAIL SC8 <reason>

set -euo pipefail

ROW="SC8"
TIMEOUT_S=15
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
EVIDENCE="$EVIDENCE_DIR/sc8_crash_recovery_$(date +%Y%m%d_%H%M%S).txt"

mkdir -p "$EVIDENCE_DIR"

# Locate the running compositor.
COMP_PID=$(ps -eo pid=,comm= | awk '$2 ~ /^sankasi-composi/ {print $1}' | sed -n 1p || true)
if [[ -z "$COMP_PID" ]]; then
    echo "FAIL $ROW sankasi-compositor not running"
    exit 1
fi

echo "Compositor PID: $COMP_PID" >&2

# Record pre-crash state.
{
    echo "Row: $ROW"
    echo "Date: $(date -u '+%Y-%m-%d %H:%M UTC')"
    echo "Timeout: ${TIMEOUT_S}s"
    echo "Pre-crash compositor PID: $COMP_PID"
    echo ""
} > "$EVIDENCE"

# BL714: crash reports already there, so only a new one counts.
CRASH_DIR="${XDG_STATE_HOME:-$HOME/.local/state}/sankasi/crashes"
BEFORE_REPORTS=$(ls -1 "$CRASH_DIR" 2>/dev/null | sort || true)
RT="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
rm -f "$RT/sankasi/compositor-crashed"

# Kill the compositor with SIGSEGV to simulate a crash.
echo "$(date -Iseconds) sending SIGSEGV to compositor (PID $COMP_PID)" >> "$EVIDENCE"
kill -SEGV "$COMP_PID" 2>/dev/null || true

# Wait for session recovery. On autologin the test machine there is no greeter after a crash;
# the session manager respawns the compositor and desktop directly. We accept:
#   (a) greeter appears (non-autologin / greetd fallback), OR
#   (b) a NEW compositor PID (different from pre-crash) AND the top bar process
#       is running (evidence that the desktop session was restored).
RECOVERED=0
RECOVERY_KIND=""
ELAPSED=0
while (( ELAPSED < TIMEOUT_S )); do
    # Path (a): greeter appeared
    if pgrep -x sankasi-greeter >/dev/null 2>&1 || \
       pgrep -f sankasi-greeter-session >/dev/null 2>&1; then
        RECOVERED=1
        RECOVERY_KIND="greeter"
        break
    fi
    # Path (b): new compositor PID + top bar drawn (autologin session restart)
    NEW_COMP_PID_CHECK=$(ps -eo pid=,comm= | awk '$2 ~ /^sankasi-composi/ {print $1}' | sed -n 1p || true)
    if [[ -n "$NEW_COMP_PID_CHECK" && "$NEW_COMP_PID_CHECK" != "$COMP_PID" ]]; then
        if pgrep -x 'sankasi-bar|sankasi-top-bar' >/dev/null 2>&1 || pgrep -x sankasi-top-bar >/dev/null 2>&1; then
            RECOVERED=1
            RECOVERY_KIND="session-restart"
            break
        fi
    fi
    sleep 1
    ELAPSED=$((ELAPSED + 1))
done

# Record post-crash state.
NEW_COMP_PID=$(ps -eo pid=,comm= | awk '$2 ~ /^sankasi-composi/ {print $1}' | sed -n 1p || true)
GREETER_PID=$(pgrep -x sankasi-greeter | sed -n 1p || true)
BAR_PID=$(pgrep -x sankasi-top-bar | sed -n 1p || pgrep -x sankasi-bar | sed -n 1p || true)
{
    echo "Elapsed: ${ELAPSED}s"
    echo "Recovered: $RECOVERED ($RECOVERY_KIND)"
    echo "Pre-crash compositor PID: $COMP_PID"
    echo "Post-crash compositor PID: ${NEW_COMP_PID:-none}"
    echo "Greeter PID: ${GREETER_PID:-none}"
    echo "Bar PID: ${BAR_PID:-none}"
    echo ""
    echo "--- Session log tail ---"
    SESSION_LOG="${HOME}/.local/state/sankasi/session.log"
    if [[ -f "$SESSION_LOG" ]]; then
        tail -20 "$SESSION_LOG"
    else
        echo "(no session log found)"
    fi
} >> "$EVIDENCE"

# BL714: a crash report was written for this crash (signal, pid, backtrace), and the marker the session script reads.
REPORT_OK=0
NEW_REPORT=""
for _ in 1 2 3 4 5; do
    NEW_REPORT=$(comm -13 <(printf '%s\n' "$BEFORE_REPORTS") <(ls -1 "$CRASH_DIR" 2>/dev/null | sort) | sed -n 1p || true)
    [ -n "$NEW_REPORT" ] && break
    sleep 1
done
if [ -n "$NEW_REPORT" ] && grep -q "SIGSEGV" "$CRASH_DIR/$NEW_REPORT" 2>/dev/null && grep -q "backtrace:" "$CRASH_DIR/$NEW_REPORT" 2>/dev/null; then
    REPORT_OK=1
fi
# the new compositor answers on its inspect socket (a live session, not a black screen) and, when grim works, a frame exists
SOCK="$RT/sankasi/compositor.sock"
INSPECT_OK=0
for _ in 1 2 3 4 5 6 7 8 9 10; do
    if [ -S "$SOCK" ] && timeout 5 python3 -I -c "
import socket, json, sys
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM); s.settimeout(4); s.connect('$SOCK')
d = b''
while True:
    c = s.recv(65536)
    if not c: break
    d += c
json.loads(d); sys.exit(0)
" 2>/dev/null; then INSPECT_OK=1; break; fi
    sleep 1
done
SHOT_NOTE="no screenshot tool"
SHOT="$EVIDENCE_DIR/sc8_after_crash_$(date +%Y%m%d_%H%M%S).png"
if command -v grim >/dev/null 2>&1; then
    if WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}" timeout 15 grim "$SHOT" 2>/dev/null && [ -s "$SHOT" ]; then
        SHOT_NOTE="screenshot $SHOT"
    else
        SHOT_NOTE="grim could not capture (allow_user_screencopy off?)"
    fi
fi
{
    echo "Crash report: ${NEW_REPORT:-none} (ok=$REPORT_OK)"
    echo "Inspect socket answered: $INSPECT_OK"
    echo "Screenshot: $SHOT_NOTE"
} >> "$EVIDENCE"

if (( RECOVERED )) && (( REPORT_OK )) && (( INSPECT_OK )); then
    echo "PASS $ROW $EVIDENCE (recovered via $RECOVERY_KIND in ${ELAPSED}s; crash report $NEW_REPORT; inspect socket up; $SHOT_NOTE)"
elif (( RECOVERED )); then
    echo "FAIL $ROW session recovered via $RECOVERY_KIND but crash report written=$REPORT_OK inspect socket=$INSPECT_OK (see $EVIDENCE)"
    cat "$EVIDENCE" >&2
    exit 1
else
    echo "FAIL $ROW session did not recover within ${TIMEOUT_S}s after compositor SIGSEGV (no greeter, no new compositor+bar)"
    cat "$EVIDENCE" >&2
    exit 1
fi