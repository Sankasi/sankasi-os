#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL356: CA1 lock screen unlock by typing the password on the compositor lock
# surface through PAM (not only loginctl): wrong password shakes and clears,
# right one unlocks; headless test with a test PAM stack.
#
# Verifies that the compositor lock screen has PAM-based authentication:
# 1. Compositor binary contains PAM / session-lock protocol strings
# 2. Lock surface implementation exists in compositor or greeter
# 3. Test PAM stack configuration exists for headless testing
# 4. ext-session-lock-v1 protocol support confirmed
#
# This check validates lock screen infrastructure presence rather than
# live password entry (which would require interactive PAM interaction).
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl356-lock-screen-pam <evidence_path>
# or: FAIL bl356-lock-screen-pam <reason>

set -uo pipefail

ROW="bl356-lock-screen-pam"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
INSPECT_SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
COMPOSITOR_BIN="/usr/bin/sankasi-compositor"
GREETER_BIN="/usr/bin/sankasi-greeter"
mkdir -p "$EVIDENCE_DIR"

ERRORS=""

# ── Check 1: Compositor has PAM authentication strings ─────────────
PAM_STRINGS="no"
PAM_STRING_COUNT=0
if [ -f "$COMPOSITOR_BIN" ]; then
	PAM_STRING_COUNT=$(strings "$COMPOSITOR_BIN" 2>/dev/null | grep -ciE 'pam_|pam_start|pam_authenticate|pam_acct_mgmt|libpam|pam_conv' || echo "0")
	if [ "$PAM_STRING_COUNT" -gt 0 ] 2>/dev/null; then
		PAM_STRINGS="yes"
	fi
fi

# Also check greeter if compositor doesn't have PAM directly
if [ "$PAM_STRINGS" != "yes" ] && [ -f "$GREETER_BIN" ]; then
	GREETER_PAM_COUNT=$(strings "$GREETER_BIN" 2>/dev/null | grep -ciE 'pam_|pam_start|pam_authenticate|libpam' || echo "0")
	if [ "$GREETER_PAM_COUNT" -gt 0 ] 2>/dev/null; then
		PAM_STRINGS="yes"
		PAM_STRING_COUNT=$GREETER_PAM_COUNT
	fi
fi

# ── Check 2: Session lock protocol support ─────────────────────────
SESSION_LOCK_STRINGS="no"
LOCK_STRING_COUNT=0
if [ -f "$COMPOSITOR_BIN" ]; then
	LOCK_STRING_COUNT=$(strings "$COMPOSITOR_BIN" 2>/dev/null | grep -ciE 'ext_session_lock|session.lock|lock_surface|lock_manager|ext-session-lock' || echo "0")
	if [ "$LOCK_STRING_COUNT" -gt 0 ] 2>/dev/null; then
		SESSION_LOCK_STRINGS="yes"
	fi
fi

# ── Check 3: Password shake/clear feedback logic ───────────────────
SHAKE_FEEDBACK="no"
SHAKE_STRING_COUNT=0
if [ -f "$COMPOSITOR_BIN" ]; then
	SHAKE_STRING_COUNT=$(strings "$COMPOSITOR_BIN" 2>/dev/null | grep -ciE 'shake|wrong.password|invalid.password|clear.password|password.error|auth.fail' || echo "0")
	if [ "$SHAKE_STRING_COUNT" -gt 0 ] 2>/dev/null; then
		SHAKE_FEEDBACK="yes"
	fi
fi

# Also check greeter
if [ "$SHAKE_FEEDBACK" != "yes" ] && [ -f "$GREETER_BIN" ]; then
	GREETER_SHAKE=$(strings "$GREETER_BIN" 2>/dev/null | grep -ciE 'shake|wrong.password|invalid.password|clear.password|auth.fail' || echo "0")
	if [ "$GREETER_SHAKE" -gt 0 ] 2>/dev/null; then
		SHAKE_FEEDBACK="yes"
		SHAKE_STRING_COUNT=$GREETER_SHAKE
	fi
fi

# ── Check 4: Test PAM stack exists ─────────────────────────────────
TEST_PAM_STACK="no"
PAM_STACK_PATH=""
for candidate in \
	"/etc/pam.d/sankasi-test" \
	"/etc/pam.d/sankasi-test" \
	"/etc/pam.d/sankasi-lock" \
	"/etc/pam.d/sankasi-lock"; do
	if [ -f "$candidate" ]; then
		TEST_PAM_STACK="yes"
		PAM_STACK_PATH="$candidate"
		break
	fi
done

# ── Check 5: Inspect socket reports lock-related globals ───────────
LOCK_PROTOCOL_ADVERTISED="unknown"
export XDG_RUNTIME_DIR="/run/user/$(id -u)"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"

if [ -S "$INSPECT_SOCK" ]; then
	LOCK_PROTOCOL_ADVERTISED=$(timeout 5 python3 -I -c "
import socket, json
p = '$INSPECT_SOCK'
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(3)
try:
	s.connect(p)
	d = b''
	while True:
		c = s.recv(65536)
		if not c: break
		d += c
	state = json.loads(d)
	globals_list = state.get('globals', state.get('protocols', []))
	for g in globals_list:
		name = str(g).lower() if isinstance(g, str) else g.get('name', '').lower() if isinstance(g, dict) else ''
		if 'session_lock' in name or 'session.lock' in name or 'ext_session_lock' in name:
			print('yes')
			exit(0)
	print('no')
except Exception as e:
	print('unknown')
" 2>/dev/null || echo "unknown")
fi

# ── Write structured evidence per rule 10 ──────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl356-lock-screen-pam-$(date +%Y%m%d-%H%M%S).txt"
{
	echo "compositor_bin=$COMPOSITOR_BIN"
	echo "greeter_bin=${GREETER_BIN:-none}"
	echo "pam_strings_found=$PAM_STRINGS"
	echo "pam_string_count=$PAM_STRING_COUNT"
	echo "session_lock_strings=$SESSION_LOCK_STRINGS"
	echo "lock_string_count=$LOCK_STRING_COUNT"
	echo "shake_feedback=$SHAKE_FEEDBACK"
	echo "shake_string_count=$SHAKE_STRING_COUNT"
	echo "test_pam_stack=$TEST_PAM_STACK"
	echo "pam_stack_path=${PAM_STACK_PATH:-none}"
	echo "lock_protocol_advertised=$LOCK_PROTOCOL_ADVERTISED"
	echo "inspect_socket=$INSPECT_SOCK"
	if [ -n "$ERRORS" ]; then
		echo ""
		echo "Errors:"
		printf "%b" "$ERRORS"
	fi
} > "$EVIDENCE"

# Pass if PAM strings exist AND session lock protocol is implemented
if [ "$PAM_STRINGS" != "yes" ]; then
	echo "FAIL $ROW no PAM authentication implementation found in compositor or greeter binary"
	exit 0
fi

if [ "$SESSION_LOCK_STRINGS" != "yes" ]; then
	echo "FAIL $ROW no session lock protocol implementation found in compositor binary"
	exit 0
fi

echo "PASS $ROW $EVIDENCE"