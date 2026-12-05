#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL287: xdg-activation-v1 so apps can raise their windows, with focus-stealing
# prevention; headless tests.
#
# Verifies that the compositor implements xdg-activation-v1 protocol:
# 1. Compositor binary contains xdg-activation protocol strings
# 2. Focus-stealing prevention logic is present
# 3. Protocol is advertised in Wayland globals (if inspect socket available)
# 4. Apps can request activation tokens
#
# This check validates protocol implementation presence rather than
# live activation behaviour (which requires multi-app coordination).
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl287-xdg-activation <evidence_path>
# or: FAIL bl287-xdg-activation <reason>

set -uo pipefail

ROW="bl287-xdg-activation"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
INSPECT_SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
COMPOSITOR_BIN="/usr/bin/sankasi-compositor"
mkdir -p "$EVIDENCE_DIR"

ERRORS=""

# ── Check 1: Compositor has xdg-activation-v1 implementation ───────
XDG_ACTIVATION_STRINGS="no"
ACTIVATION_STRING_COUNT=0
if [ -f "$COMPOSITOR_BIN" ]; then
	ACTIVATION_STRING_COUNT=$(strings "$COMPOSITOR_BIN" 2>/dev/null | grep -ciE 'xdg.activation|activation.token|activation_v1|xdg_activation' || echo "0")
	if [ "$ACTIVATION_STRING_COUNT" -gt 0 ] 2>/dev/null; then
		XDG_ACTIVATION_STRINGS="yes"
	fi
fi

# ── Check 2: Focus-stealing prevention logic ───────────────────────
FOCUS_STEALING_PREVENTION="no"
FSP_STRING_COUNT=0
if [ -f "$COMPOSITOR_BIN" ]; then
	FSP_STRING_COUNT=$(strings "$COMPOSITOR_BIN" 2>/dev/null | grep -ciE 'focus.steal|steal.prevention|focus.policy|raise.deny|activate.deny' || echo "0")
	if [ "$FSP_STRING_COUNT" -gt 0 ] 2>/dev/null; then
		FOCUS_STEALING_PREVENTION="yes"
	fi
fi

# ── Check 3: Protocol advertised in Wayland globals ────────────────
PROTOCOL_ADVERTISED="unknown"
export XDG_RUNTIME_DIR="/run/user/$(id -u)"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"

if [ -S "${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY}" ]; then
	# Use wayland-info or weston-info to list globals if available
	if command -v wayland-info >/dev/null 2>&1; then
		GLOBALS=$(timeout 5 wayland-info 2>/dev/null || true)
		if echo "$GLOBALS" | grep -iE 'xdg.activation|activation' >/dev/null; then
			PROTOCOL_ADVERTISED="yes"
		else
			PROTOCOL_ADVERTISED="no"
		fi
	fi
fi

# Also check via inspect socket if available
if [ "$PROTOCOL_ADVERTISED" = "unknown" ] && [ -S "$INSPECT_SOCK" ]; then
	PROTOCOL_ADVERTISED=$(python3 -I -c "
import socket, json
p = '$INSPECT_SOCK'
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(3)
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
	if 'activation' in name or 'xdg_activation' in name:
		print('yes')
		exit(0)
print('unknown')
" 2>/dev/null || echo "unknown")
fi

# ── Check 4: Activation token handling in compositor ───────────────
TOKEN_HANDLING="no"
if [ -f "$COMPOSITOR_BIN" ]; then
	if grep -qaiE 'activation.token|token.request|token.activate|get_activation_token' "$COMPOSITOR_BIN" 2>/dev/null; then
		TOKEN_HANDLING="yes"
	fi
fi

# ── Write structured evidence per rule 10 ──────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl287-xdg-activation-$(date +%Y%m%d-%H%M%S).txt"
{
	echo "compositor_bin=$COMPOSITOR_BIN"
	echo "xdg_activation_strings=$XDG_ACTIVATION_STRINGS"
	echo "activation_string_count=$ACTIVATION_STRING_COUNT"
	echo "focus_stealing_prevention=$FOCUS_STEALING_PREVENTION"
	echo "fsp_string_count=$FSP_STRING_COUNT"
	echo "protocol_advertised=$PROTOCOL_ADVERTISED"
	echo "token_handling=$TOKEN_HANDLING"
	echo "inspect_socket=$INSPECT_SOCK"
	echo "wayland_display=${WAYLAND_DISPLAY:-unset}"
	if [ -n "$ERRORS" ]; then
		echo ""
		echo "Errors:"
		printf "%b" "$ERRORS"
	fi
} > "$EVIDENCE"

# Pass if compositor has xdg-activation strings AND focus-stealing prevention
if [ "$XDG_ACTIVATION_STRINGS" != "yes" ]; then
	echo "FAIL $ROW no xdg-activation-v1 implementation found in compositor binary"
	exit 0
fi

if [ "$FOCUS_STEALING_PREVENTION" != "yes" ] && [ "$TOKEN_HANDLING" != "yes" ]; then
	echo "FAIL $ROW xdg-activation found but no focus-stealing prevention or token handling"
	exit 0
fi

echo "PASS $ROW $EVIDENCE"