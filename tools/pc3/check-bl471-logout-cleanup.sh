#!/usr/bin/env bash
# BL471: Logout ends every app of the session cleanly.
#
# Verifies that after logout, no sankasi-* or user-launched app processes
# remain. Launches a terminal, confirms it is running, triggers logout
# via loginctl terminate-session, waits for processes to exit (SIGTERM
# then SIGKILL after 10s per the implementation), and checks that none
# survive. PASS requires observed process termination, not just that
# logout was requested.
#
# Standalone: sources pc3-input-lock.sh once, uses loginctl. Coordinator
# runs this on the test machine; never run it yourself.
#
# NOTE: This check terminates the current session. The coordinator must
# re-login afterwards. Evidence is written before logout completes.

set -euo pipefail

ROW="bl471-logout-cleanup"
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"

. "${SCRIPT_DIR}/pc3-input-lock.sh"

EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"

export XDG_RUNTIME_DIR="/run/user/$(id -u)"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"

if [ ! -S "${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY}" ]; then
    echo "FAIL $ROW Wayland socket not found"
    exit 0
fi

TERM_BIN=""
for candidate in \
    "${SANKASI_TERMINAL_BIN:-}" \
    "/usr/bin/sankasi-terminal" \
    "/usr/local/bin/sankasi-terminal"; do
    if [ -n "$candidate" ] && [ -x "$candidate" ]; then
        TERM_BIN="$candidate"
        break
    fi
done

if [ -z "$TERM_BIN" ]; then
    echo "FAIL $ROW sankasi-terminal binary not found"
    exit 0
fi

# ── Launch Terminal and confirm it is running ─────────────────────────
"$TERM_BIN" &
TERM_PID=$!
. "$(cd "$(dirname "$0")" && pwd)/pc3-track.sh"
pc3_track_pid "$TERM_PID"
sleep 2.0

if ! kill -0 "$TERM_PID" 2>/dev/null; then
    echo "FAIL $ROW Terminal did not start"
    exit 0
fi

# Record pre-logout process list as evidence.
PRE_LOGOUT_PROCS=$(ps -eo pid=,comm= | grep -E 'sankasi|terminal' || true)
echo "$PRE_LOGOUT_PROCS" > "$EVIDENCE_DIR/bl471-pre-logout-procs.txt"

if [ -z "$PRE_LOGOUT_PROCS" ]; then
    echo "FAIL $ROW No sankasi processes found before logout"
    exit 0
fi

# ── Get current session ID ────────────────────────────────────────────
SESSION_ID=$(loginctl show-user "$(whoami)" -p Sessions --value 2>/dev/null | awk '{print $1}')
if [ -z "$SESSION_ID" ]; then
    echo "FAIL $ROW Could not determine current session ID"
    exit 0
fi

# ── Trigger logout ─────────────────────────────────────────────────────
# loginctl terminate-session sends SIGTERM to all session processes,
# waits, then SIGKILL. The compositor's logout_flow.rs adds inhibitor
# awareness and a 10s grace period for xdg_toplevel::close.
timeout 5 sudo -n loginctl terminate-session "$SESSION_ID" 2>/dev/null || true

# ── Wait for processes to exit (up to 15s to cover 10s grace + margin) ─
MAX_WAIT=15
WAITED=0
PROCS_REMAINING=""
while [ $WAITED -lt $MAX_WAIT ]; do
    sleep 1
    WAITED=$((WAITED + 1))
    PROCS_REMAINING=$(ps -eo pid=,comm= | grep -E 'sankasi|terminal' || true)
    if [ -z "$PROCS_REMAINING" ]; then
        break
    fi
done

# Record post-logout process list.
echo "$PROCS_REMAINING" > "$EVIDENCE_DIR/bl471-post-logout-procs.txt"

# ── Summary ───────────────────────────────────────────────────────────
if [ -z "$PROCS_REMAINING" ]; then
    echo "PASS $ROW all-session-processes-terminated-within-${WAITED}s evidence=$EVIDENCE_DIR/bl471-post-logout-procs.txt"
    exit 0
else
    echo "FAIL $ROW processes-survived-logout: $(echo "$PROCS_REMAINING" | tr '\n' '; ')"
    exit 0
fi