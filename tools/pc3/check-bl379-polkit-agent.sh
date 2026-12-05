#!/usr/bin/env bash
# BL379: a polkit authentication agent is running in the Sankasi session and registered with polkitd.
#
# History: this check used to pass when the name org.freedesktop.PolicyKit1.AuthenticationAgent was owned on the
# SESSION bus, which only an in-process stub in the compositor could do; that stub never talked to polkitd (and was
# off by default). It is gone (BL685). The real agent, sankasi-polkit-agent (apps/polkit-agent), registers with
# polkitd on the SYSTEM bus for the logind session, so this check now requires all of:
#   1. a sankasi-polkit-agent process is running;
#   2. busctl --system lists a connection owned by that process (it is on the system bus polkitd uses);
#   3. its log (~/.local/state/sankasi/polkit-agent.log) says "registered with polkitd for session N" and N is this
#      user's graphical (seat0) logind session.
# The password dialog itself is exercised by check-bl685-polkit-agent.sh.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl379-polkit-agent <evidence_path> or FAIL bl379-polkit-agent <reason>

set -uo pipefail

ROW="bl379-polkit-agent"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
LOG="$HOME/.local/state/sankasi/polkit-agent.log"
mkdir -p "$EVIDENCE_DIR"
EVIDENCE="$EVIDENCE_DIR/bl379-polkit-agent.txt"

fail() { echo "FAIL $ROW $1"; exit 0; }

# 1. the process
PIDS=$(ps -eo pid=,comm= | awk '$2 ~ /^sankasi-polkit-/ {print $1}')
[ -n "$PIDS" ] || fail "no sankasi-polkit-agent process is running (image/start-session.sh should start it)"

# 2. a system-bus connection owned by it
command -v busctl >/dev/null 2>&1 || fail "busctl is not installed, cannot inspect the system bus"
ON_BUS=""
for pid in $PIDS; do
    if busctl --system list --no-pager 2>/dev/null | awk -v p="$pid" '$2 == p {found=1} END {exit !found}'; then
        ON_BUS="$pid"
        break
    fi
done
[ -n "$ON_BUS" ] || fail "sankasi-polkit-agent (pid $PIDS) is not connected to the system bus"

# 3. registered with polkitd for the graphical session
[ -f "$LOG" ] || fail "no agent log at $LOG"
REG=$(grep -o 'registered with polkitd for session [A-Za-z0-9]*' "$LOG" | tail -1)
[ -n "$REG" ] || fail "the agent log has no 'registered with polkitd' line (polkitd refused or was not reachable)"
SID=${REG##* }
SEAT=$(loginctl show-session "$SID" -p Seat --value 2>/dev/null || true)
[ "$SEAT" = "seat0" ] || fail "the agent registered for session $SID, which is not on seat0 (seat: '${SEAT:-unknown}')"

{
    echo "BL379: the real polkit agent"
    echo "pid=$ON_BUS on the system bus"
    echo "$REG (seat $SEAT)"
} > "$EVIDENCE"
echo "PASS $ROW $EVIDENCE (sankasi-polkit-agent pid $ON_BUS on the system bus, $REG on seat0)"
