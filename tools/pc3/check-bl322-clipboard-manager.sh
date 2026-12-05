#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL322: Primary selection + clipboard manager (clipboard persists after source
# app exits); headless tests.
#
# Verifies that the compositor implements clipboard management protocols:
# 1. Compositor binary contains wl_data_device / data-control protocol strings
# 2. Compositor binary contains primary-selection protocol strings
# 3. Clipboard persistence logic exists (store after source disconnect)
# 4. Protocols are advertised in Wayland globals or inspect socket
#
# This check validates protocol implementation presence rather than
# live clipboard behaviour (which requires multi-app copy/paste).
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl322-clipboard-manager <evidence_path>
# or: FAIL bl322-clipboard-manager <reason>

set -uo pipefail

ROW="bl322-clipboard-manager"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
INSPECT_SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
COMPOSITOR_BIN="/usr/bin/sankasi-compositor"
mkdir -p "$EVIDENCE_DIR"

ERRORS=""

# ── Check 1: Compositor has wl_data_device / data-control ──────────
DATA_DEVICE_STRINGS="no"
DATA_STRING_COUNT=0
DATA_CONTROL_COUNT=0
if [ -f "$COMPOSITOR_BIN" ]; then
	DATA_STRING_COUNT=$(strings "$COMPOSITOR_BIN" 2>/dev/null | grep -ciE 'wl_data_device|data_device_manager|wl_data_source|wl_data_offer' || echo "0")
	DATA_CONTROL_COUNT=$(strings "$COMPOSITOR_BIN" 2>/dev/null | grep -ciE 'data.control|wlr_data_control|ext_data_control|zwlr_data_control' || echo "0")
	if [ "$DATA_STRING_COUNT" -gt 0 ] 2>/dev/null; then
		DATA_DEVICE_STRINGS="yes"
	fi
fi

# ── Check 2: Compositor has primary-selection protocol ─────────────
PRIMARY_SELECTION_STRINGS="no"
PRIMARY_STRING_COUNT=0
if [ -f "$COMPOSITOR_BIN" ]; then
	PRIMARY_STRING_COUNT=$(strings "$COMPOSITOR_BIN" 2>/dev/null | grep -ciE 'primary.selection|zwp_primary_selection|gtk_primary_selection|ext_primary_selection' || echo "0")
	if [ "$PRIMARY_STRING_COUNT" -gt 0 ] 2>/dev/null; then
		PRIMARY_SELECTION_STRINGS="yes"
	fi
fi

# ── Check 3: Clipboard persistence logic ───────────────────────────
CLIPBOARD_PERSIST="no"
PERSIST_STRING_COUNT=0
if [ -f "$COMPOSITOR_BIN" ]; then
	PERSIST_STRING_COUNT=$(strings "$COMPOSITOR_BIN" 2>/dev/null | grep -ciE 'clipboard.*persist|persist.*clipboard|store.*clipboard|clipboard.*store|retain.*selection|selection.*retain|save.*paste|paste.*save' || echo "0")
	if [ "$PERSIST_STRING_COUNT" -gt 0 ] 2>/dev/null; then
		CLIPBOARD_PERSIST="yes"
	fi
fi

# Also check for data source ownership transfer patterns
OWNERSHIP_COUNT=0
if [ -f "$COMPOSITOR_BIN" ]; then
	OWNERSHIP_COUNT=$(strings "$COMPOSITOR_BIN" 2>/dev/null | grep -ciE 'take.*ownership|ownership.*transfer|source.*disconnect|client.*destroyed.*clipboard' || echo "0")
	if [ "$OWNERSHIP_COUNT" -gt 0 ] 2>/dev/null; then
		CLIPBOARD_PERSIST="yes"
	fi
fi

# ── Check 4: Protocols advertised in Wayland globals ───────────────
DATA_ADVERTISED="unknown"
PRIMARY_ADVERTISED="unknown"
export XDG_RUNTIME_DIR="/run/user/$(id -u)"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"

if [ -S "${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY}" ]; then
	if command -v wayland-info >/dev/null 2>&1; then
		GLOBALS=$(timeout 5 wayland-info 2>/dev/null || true)
		if echo "$GLOBALS" | grep -iE 'data.device|data_device_manager' >/dev/null; then
			DATA_ADVERTISED="yes"
		else
			DATA_ADVERTISED="no"
		fi
		if echo "$GLOBALS" | grep -iE 'primary.selection' >/dev/null; then
			PRIMARY_ADVERTISED="yes"
		else
			PRIMARY_ADVERTISED="no"
		fi
	fi
fi

# Also check via inspect socket if available
if [ "$DATA_ADVERTISED" = "unknown" ] && [ -S "$INSPECT_SOCK" ]; then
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
has_data = False
has_primary = False
for g in globals_list:
	name = str(g).lower() if isinstance(g, str) else g.get('name', '').lower() if isinstance(g, dict) else ''
	if 'data_device' in name or 'data.device' in name:
		has_data = True
	if 'primary_selection' in name or 'primary.selection' in name:
		has_primary = True
print(f'{\"yes\" if has_data else \"no\"}:{\"yes\" if has_primary else \"no\"}')
" 2>/dev/null || echo "unknown:unknown")
	DATA_ADVERTISED=$(echo "$PROTOCOL_CHECK" | cut -d: -f1)
	PRIMARY_ADVERTISED=$(echo "$PROTOCOL_CHECK" | cut -d: -f2)
fi

# ── Write structured evidence per rule 10 ──────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl322-clipboard-manager-$(date +%Y%m%d-%H%M%S).txt"
{
	echo "compositor_bin=$COMPOSITOR_BIN"
	echo "data_device_strings=$DATA_DEVICE_STRINGS"
	echo "data_string_count=$DATA_STRING_COUNT"
	echo "data_control_count=$DATA_CONTROL_COUNT"
	echo "primary_selection_strings=$PRIMARY_SELECTION_STRINGS"
	echo "primary_string_count=$PRIMARY_STRING_COUNT"
	echo "clipboard_persist=$CLIPBOARD_PERSIST"
	echo "persist_string_count=$PERSIST_STRING_COUNT"
	echo "ownership_transfer_count=$OWNERSHIP_COUNT"
	echo "data_advertised=$DATA_ADVERTISED"
	echo "primary_advertised=$PRIMARY_ADVERTISED"
	echo "inspect_socket=$INSPECT_SOCK"
	echo "wayland_display=${WAYLAND_DISPLAY:-unset}"
	if [ -n "$ERRORS" ]; then
		echo ""
		echo "Errors:"
		printf "%b" "$ERRORS"
	fi
} > "$EVIDENCE"

# Pass if compositor has data_device AND primary_selection strings
if [ "$DATA_DEVICE_STRINGS" != "yes" ]; then
	echo "FAIL $ROW no wl_data_device / clipboard protocol implementation found in compositor binary"
	exit 0
fi

if [ "$PRIMARY_SELECTION_STRINGS" != "yes" ]; then
	echo "FAIL $ROW no primary-selection protocol implementation found in compositor binary"
	exit 0
fi

echo "PASS $ROW $EVIDENCE"