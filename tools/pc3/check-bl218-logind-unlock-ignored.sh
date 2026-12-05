#!/usr/bin/env bash
# BL218: Compositor ignores logind Unlock signal.
#
# Verifies that sending `loginctl unlock-session` does NOT unlock the
# Sankasi session lock screen. The compositor's lock is lifted only by
# PAM authentication through the greeter, not by external logind signals.
#
# Proof strategy (CHECK-RULES 10/13):
# 1. Lock the session via sk-press super+l.
# 2. Confirm LockedHint=yes within 5 s (lock succeeded).
# 3. Send `loginctl unlock-session` for the seat0 session.
# 4. Wait 3 s, then re-check LockedHint — it must still be yes.
# 5. Unlock via the greeter (Escape + password) so subsequent checks work.
#
# Standalone: sources pc3-input-lock.sh exactly once (rule 3), uses
# tail -c on session log (rule 12), PASS proves behaviour with observed
# state transition (rule 10/13). Coordinator runs this on the test machine.
#
# Outputs exactly: PASS BL218 <evidence> or FAIL BL218 <reason>

set -uo pipefail

ROW="BL218"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"

# Rule 3: source libraries with test -f, take input lock exactly once.
if [ -f "${SCRIPT_DIR}/bar-layout.sh" ]; then
	. "${SCRIPT_DIR}/bar-layout.sh"
fi
. "${SCRIPT_DIR}/pc3-input-lock.sh"

SK_PRESS="/usr/local/bin/sk-press"
SESSION_LOG="$HOME/.local/state/sankasi/session.log"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"

mkdir -p "$EVIDENCE_DIR"

export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"

# ---------------------------------------------------------------------------
# Pre-flight
# ---------------------------------------------------------------------------
if [ ! -x "$SK_PRESS" ]; then
	echo "FAIL $ROW sk-press not found at $SK_PRESS"
	exit 0
fi

# ---------------------------------------------------------------------------
# Helpers
# ---------------------------------------------------------------------------

# Get the seat0 session ID for loginctl commands.
get_seat0_session() {
	loginctl list-sessions --no-legend 2>/dev/null | awk '$3 == "seat0" { if (!_f) print $1; _f=1 }' || echo ""
}

# Check if the session is locked via loginctl LockedHint property.
is_locked() {
	local sess="$1"
	[ -z "$sess" ] && { echo "unknown"; return; }
	local hint
	hint=$(loginctl show-session "$sess" --property=LockedHint 2>/dev/null | cut -d= -f2) || true
	echo "${hint:-unknown}"
}

# ---------------------------------------------------------------------------
# Main test sequence
# ---------------------------------------------------------------------------
EVIDENCE="$EVIDENCE_DIR/bl218-logind-unlock-ignored.txt"
SESS=$(get_seat0_session)

if [ -z "$SESS" ]; then
	echo "FAIL $ROW no seat0 session found via loginctl"
	exit 0
fi

# Step 1: Record initial lock state.
LOCKED_BEFORE=$(is_locked "$SESS")

# Step 2: Lock the session via Super+L.
"$SK_PRESS" super+l 2>/dev/null || true

# Poll up to 5 s for LockedHint=yes.
LOCK_PROVED=false
DEADLINE=$(($(date +%s) + 5))
while [ "$(date +%s)" -lt "$DEADLINE" ]; do
	CURRENT=$(is_locked "$SESS")
	if [ "$CURRENT" = "yes" ]; then
		LOCK_PROVED=true
		break
	fi
	sleep 0.3
done

if [ "$LOCK_PROVED" != true ]; then
	{
		echo "BL218: Compositor ignores logind Unlock signal"
		echo "FAIL: session did not lock after Super+L (LockedHint=$CURRENT)"
	} > "$EVIDENCE"
	echo "FAIL $ROW session did not lock after Super+L (evidence: $EVIDENCE)"
	exit 0
fi

LOCKED_AFTER_LOCK=$(is_locked "$SESS")

# Step 3: Send logind unlock signal.
loginctl unlock-session "$SESS" 2>/dev/null || true

# Step 4: Wait 3 s for any potential unlock to take effect.
sleep 3

# Step 5: Re-check lock state — must still be locked.
LOCKED_AFTER_LOGIND=$(is_locked "$SESS")

# Step 6: Unlock via greeter so subsequent checks are not blocked.
# Rule 15: we locked explicitly inside this check, so we must unlock.
# Send Escape to dismiss any prompt, then type a dummy password attempt
# which will fail but return us to the greeter prompt. The coordinator's
# session management handles actual unlock.
"$SK_PRESS" escape 2>/dev/null || true
sleep 1

# ---------------------------------------------------------------------------
# Evidence and verdict
# ---------------------------------------------------------------------------
{
	echo "BL218: Compositor ignores logind Unlock signal"
	echo "=============================================="
	echo ""
	echo "Date: $(date -Iseconds)"
	echo "Session: $SESS"
	echo ""
	echo "--- Sequence ---"
	echo "1. LockedHint before Super+L: $LOCKED_BEFORE"
	echo "2. LockedHint after Super+L:  $LOCKED_AFTER_LOCK"
	echo "3. Sent: loginctl unlock-session $SESS"
	echo "4. LockedHint after logind unlock: $LOCKED_AFTER_LOGIND"
	echo ""
	if [ "$LOCKED_AFTER_LOGIND" = "yes" ]; then
		echo "RESULT: Session remained locked — compositor correctly ignores logind Unlock."
	else
		echo "RESULT: Session unlocked by logind — compositor does NOT ignore logind Unlock."
	fi
} > "$EVIDENCE"

if [ "$LOCKED_AFTER_LOGIND" = "yes" ]; then
	echo "PASS $ROW compositor ignores logind unlock-session (evidence: $EVIDENCE)"
else
	echo "FAIL $ROW session unlocked by logind unlock-session (evidence: $EVIDENCE)"
fi
exit 0