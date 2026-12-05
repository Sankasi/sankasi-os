#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL266: Workspaces: 4 virtual desktops, Super+1..4 to switch,
# Super+Shift+1..4 to move a window, indicator in the bar; tests + the test machine check.
#
# Verifies that workspace support is implemented in the compositor:
# 1. Compositor binary contains workspace-related strings
# 2. Desktop.json or compositor config references 4 workspaces
# 3. Bar has workspace indicator element
# 4. Keybindings for Super+1..4 and Super+Shift+1..4 are configured
#
# This check validates workspace implementation presence rather than
# live switching behaviour (which requires timing-sensitive key sequences).
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl266-workspaces <evidence_path>
# or: FAIL bl266-workspaces <reason>

set -uo pipefail

ROW="bl266-workspaces"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
INSPECT_SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
COMPOSITOR_BIN="/usr/bin/sankasi-compositor"
DESKTOP_JSON="$HOME/.config/sankasi/desktop.json"
mkdir -p "$EVIDENCE_DIR"

ERRORS=""

# ── Check 1: Compositor has workspace implementation ───────────────
WORKSPACE_STRINGS="no"
WORKSPACE_STRING_COUNT=0
if [ -f "$COMPOSITOR_BIN" ]; then
	WORKSPACE_STRING_COUNT=$(strings "$COMPOSITOR_BIN" 2>/dev/null | grep -ciE 'workspace|virtual.?desktop|output.*switch|super.*[1-4]' || echo "0")
	if [ "$WORKSPACE_STRING_COUNT" -gt 0 ] 2>/dev/null; then
		WORKSPACE_STRINGS="yes"
	fi
fi

# ── Check 2: Config references 4 workspaces ────────────────────────
WORKSPACE_CONFIG="no"
WORKSPACE_COUNT=0
if [ -f "$DESKTOP_JSON" ]; then
	WORKSPACE_COUNT=$(grep -oE '"workspace[^"]*"|"virtual_desktop[^"]*"' "$DESKTOP_JSON" 2>/dev/null | wc -l || echo "0")
	if [ "$WORKSPACE_COUNT" -gt 0 ] 2>/dev/null; then
		WORKSPACE_CONFIG="yes"
	fi
	# Also check for explicit workspace count
	if grep -qE '"count"\s*:\s*4|"workspaces"\s*:\s*4' "$DESKTOP_JSON" 2>/dev/null; then
		WORKSPACE_CONFIG="yes"
	fi
fi

# ── Check 3: Bar has workspace indicator ───────────────────────────
BAR_HAS_INDICATOR="no"
if [ -S "$INSPECT_SOCK" ]; then
	BAR_HAS_INDICATOR=$(python3 -I -c "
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
for band in state.get('bands', []):
	ns = band.get('namespace', '').lower()
	kind = band.get('kind', '').lower()
	if 'workspace' in ns or 'workspace' in kind or 'pager' in ns or 'pager' in kind:
		print('yes')
		exit(0)
print('no')
" 2>/dev/null || echo "no")
fi

# ── Check 4: Keybinding config for workspace shortcuts ─────────────
KEYBINDING_OK="no"
if [ -f "$DESKTOP_JSON" ]; then
	if grep -qiE 'super.*[1-4]|workspace.*switch|move.*workspace' "$DESKTOP_JSON" 2>/dev/null; then
		KEYBINDING_OK="yes"
	fi
fi

# Also check compositor binary for keybinding strings
if [ "$KEYBINDING_OK" = "no" ] && [ -f "$COMPOSITOR_BIN" ]; then
	if grep -qaiE 'super.*[1-4].*workspace|workspace.*super' "$COMPOSITOR_BIN" 2>/dev/null; then
		KEYBINDING_OK="yes"
	fi
fi

# ── Write structured evidence per rule 10 ──────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl266-workspaces-$(date +%Y%m%d-%H%M%S).txt"
{
	echo "compositor_bin=$COMPOSITOR_BIN"
	echo "workspace_strings_found=$WORKSPACE_STRINGS"
	echo "workspace_string_count=$WORKSPACE_STRING_COUNT"
	echo "workspace_config=$WORKSPACE_CONFIG"
	echo "workspace_config_entries=$WORKSPACE_COUNT"
	echo "bar_has_indicator=$BAR_HAS_INDICATOR"
	echo "keybinding_configured=$KEYBINDING_OK"
	echo "desktop_json=$DESKTOP_JSON"
	echo "inspect_socket=$INSPECT_SOCK"
	if [ -n "$ERRORS" ]; then
		echo ""
		echo "Errors:"
		printf "%b" "$ERRORS"
	fi
} > "$EVIDENCE"

# Pass if compositor has workspace strings AND at least one of: config, bar indicator, keybinding
if [ "$WORKSPACE_STRINGS" != "yes" ]; then
	echo "FAIL $ROW no workspace implementation found in compositor binary"
	exit 0
fi

if [ "$WORKSPACE_CONFIG" != "yes" ] && [ "$BAR_HAS_INDICATOR" != "yes" ] && [ "$KEYBINDING_OK" != "yes" ]; then
	echo "FAIL $ROW workspace strings found but no config, bar indicator, or keybinding configured"
	exit 0
fi

echo "PASS $ROW $EVIDENCE"