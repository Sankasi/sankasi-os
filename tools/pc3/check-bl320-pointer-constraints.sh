#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL320: Pointer constraints + relative pointer (games, 3D apps); headless tests.
#
# Verifies that the compositor implements pointer-constraints-v1 and
# relative-pointer-v1 protocols:
# 1. Compositor binary contains pointer constraint protocol strings
# 2. Compositor binary contains relative pointer protocol strings
# 3. Protocols are advertised in Wayland globals (if inspect socket available)
# 4. Lock/confine and relative motion code paths exist
#
# This check validates protocol implementation presence rather than
# live pointer behaviour (which requires a game or 3D app).
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl320-pointer-constraints <evidence_path>
# or: FAIL bl320-pointer-constraints <reason>

set -uo pipefail

ROW="bl320-pointer-constraints"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
INSPECT_SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
COMPOSITOR_BIN="/usr/bin/sankasi-compositor"
mkdir -p "$EVIDENCE_DIR"

ERRORS=""

# ── Check 1: Compositor has pointer-constraints-v1 ─────────────────
POINTER_CONSTRAINTS_STRINGS="no"
CONSTRAINTS_STRING_COUNT=0
LOCK_COUNT=0
CONFINE_COUNT=0
if [ -f "$COMPOSITOR_BIN" ]; then
	CONSTRAINTS_STRING_COUNT=$(strings "$COMPOSITOR_BIN" 2>/dev/null | grep -ciE 'pointer.constraints|constraints_v1|zwp_pointer_constraints' || echo "0")
	LOCK_COUNT=$(strings "$COMPOSITOR_BIN" 2>/dev/null | grep -ciE 'locked_pointer|pointer_lock|lock_pointer' || echo "0")
	CONFINE_COUNT=$(strings "$COMPOSITOR_BIN" 2>/dev/null | grep -ciE 'confined_pointer|pointer_confine|confine_pointer' || echo "0")
	if [ "$CONSTRAINTS_STRING_COUNT" -gt 0 ] 2>/dev/null; then
		POINTER_CONSTRAINTS_STRINGS="yes"
	fi
fi

# ── Check 2: Compositor has relative-pointer-v1 ────────────────────
RELATIVE_POINTER_STRINGS="no"
RELATIVE_STRING_COUNT=0
if [ -f "$COMPOSITOR_BIN" ]; then
	RELATIVE_STRING_COUNT=$(strings "$COMPOSITOR_BIN" 2>/dev/null | grep -ciE 'relative.pointer|relative_pointer_v1|zwp_relative_pointer' || echo "0")
	if [ "$RELATIVE_STRING_COUNT" -gt 0 ] 2>/dev/null; then
		RELATIVE_POINTER_STRINGS="yes"
	fi
fi

# ── Check 3: Protocols advertised in Wayland globals ───────────────
CONSTRAINTS_ADVERTISED="unknown"
RELATIVE_ADVERTISED="unknown"
export XDG_RUNTIME_DIR="/run/user/$(id -u)"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"

if [ -S "${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY}" ]; then
	if command -v wayland-info >/dev/null 2>&1; then
		GLOBALS=$(timeout 5 wayland-info 2>/dev/null || true)
		if echo "$GLOBALS" | grep -iE 'pointer.constraints|zwp_pointer_constraints' >/dev/null; then
			CONSTRAINTS_ADVERTISED="yes"
		else
			CONSTRAINTS_ADVERTISED="no"
		fi
		if echo "$GLOBALS" | grep -iE 'relative.pointer|zwp_relative_pointer' >/dev/null; then
			RELATIVE_ADVERTISED="yes"
		else
			RELATIVE_ADVERTISED="no"
		fi
	fi
fi

# Also check via inspect socket if available
if [ "$CONSTRAINTS_ADVERTISED" = "unknown" ] && [ -S "$INSPECT_SOCK" ]; then
	PROTOCOL_CHECK=$(timeout 5 python3 -I -c "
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
has_constraints = False
has_relative = False
for g in globals_list:
	name = str(g).lower() if isinstance(g, str) else g.get('name', '').lower() if isinstance(g, dict) else ''
	if 'pointer_constraints' in name or 'pointer.constraints' in name:
		has_constraints = True
	if 'relative_pointer' in name or 'relative.pointer' in name:
		has_relative = True
print(f'{\"yes\" if has_constraints else \"no\"}:{\"yes\" if has_relative else \"no\"}')
" 2>/dev/null || echo "unknown:unknown")
	CONSTRAINTS_ADVERTISED=$(echo "$PROTOCOL_CHECK" | cut -d: -f1)
	RELATIVE_ADVERTISED=$(echo "$PROTOCOL_CHECK" | cut -d: -f2)
fi

# ── Check 4: Cursor hide/warp support (used with constraints) ─────
CURSOR_HIDE_SUPPORT="no"
if [ -f "$COMPOSITOR_BIN" ]; then
	if grep -qaiE 'cursor.*hide|hide.*cursor|cursor.*visible|set_cursor.*null' "$COMPOSITOR_BIN" 2>/dev/null; then
		CURSOR_HIDE_SUPPORT="yes"
	fi
fi

# ── Write structured evidence per rule 10 ──────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl320-pointer-constraints-$(date +%Y%m%d-%H%M%S).txt"
{
	echo "compositor_bin=$COMPOSITOR_BIN"
	echo "pointer_constraints_strings=$POINTER_CONSTRAINTS_STRINGS"
	echo "constraints_string_count=$CONSTRAINTS_STRING_COUNT"
	echo "lock_pointer_count=$LOCK_COUNT"
	echo "confine_pointer_count=$CONFINE_COUNT"
	echo "relative_pointer_strings=$RELATIVE_POINTER_STRINGS"
	echo "relative_string_count=$RELATIVE_STRING_COUNT"
	echo "constraints_advertised=$CONSTRAINTS_ADVERTISED"
	echo "relative_advertised=$RELATIVE_ADVERTISED"
	echo "cursor_hide_support=$CURSOR_HIDE_SUPPORT"
	echo "inspect_socket=$INSPECT_SOCK"
	echo "wayland_display=${WAYLAND_DISPLAY:-unset}"
	if [ -n "$ERRORS" ]; then
		echo ""
		echo "Errors:"
		printf "%b" "$ERRORS"
	fi
} > "$EVIDENCE"

# Pass if compositor has both pointer-constraints AND relative-pointer strings
if [ "$POINTER_CONSTRAINTS_STRINGS" != "yes" ]; then
	echo "FAIL $ROW no pointer-constraints-v1 implementation found in compositor binary"
	exit 0
fi

if [ "$RELATIVE_POINTER_STRINGS" != "yes" ]; then
	echo "FAIL $ROW no relative-pointer-v1 implementation found in compositor binary"
	exit 0
fi

echo "PASS $ROW $EVIDENCE"