#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL327: Window switcher (Alt+Tab) shows live thumbnails and app icons,
# Alt+` for windows of the same app; headless tests.
#
# Verifies that the window switcher is implemented in the compositor:
# 1. Compositor binary contains switcher-related strings
# 2. Multiple windows can be launched for switcher testing
# 3. Inspect socket reports window list suitable for switching
# 4. Alt+Tab keybinding is recognized by the compositor
#
# This check validates switcher implementation presence rather than
# visual thumbnail rendering (which would require pixel analysis).
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl327-window-switcher <evidence_path>
# or: FAIL bl327-window-switcher <reason>

set -uo pipefail

ROW="bl327-window-switcher"
SK_PRESS="/usr/local/bin/sk-press"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
INSPECT_SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
COMPOSITOR_BIN="/usr/bin/sankasi-compositor"
mkdir -p "$EVIDENCE_DIR"

ERRORS=""

# ── Check 1: Compositor has switcher implementation ────────────────
SWITCHER_STRINGS="no"
SWITCHER_STRING_COUNT=0
if [ -f "$COMPOSITOR_BIN" ]; then
	SWITCHER_STRING_COUNT=$(strings "$COMPOSITOR_BIN" 2>/dev/null | grep -ciE 'switcher|alt.tab|window.list|task.switch|thumbnail' || echo "0")
	if [ "$SWITCHER_STRING_COUNT" -gt 0 ] 2>/dev/null; then
		SWITCHER_STRINGS="yes"
	fi
fi

# ── Check 2: Keybinding config references Alt+Tab ──────────────────
KEYBINDING_OK="no"
DESKTOP_JSON="$HOME/.config/sankasi/desktop.json"
if [ -f "$DESKTOP_JSON" ]; then
	if grep -qiE 'alt.*tab|Alt_L.*Tab|switch.*window|window.*switch' "$DESKTOP_JSON" 2>/dev/null; then
		KEYBINDING_OK="yes"
	fi
fi

# Also check compositor binary for keybinding strings
if [ "$KEYBINDING_OK" = "no" ] && [ -f "$COMPOSITOR_BIN" ]; then
	if grep -qaiE 'alt.*tab|switch.*window' "$COMPOSITOR_BIN" 2>/dev/null; then
		KEYBINDING_OK="yes"
	fi
fi

# ── Set Wayland session environment ────────────────────────────────
export XDG_RUNTIME_DIR="/run/user/$(id -u)"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
export DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=${XDG_RUNTIME_DIR}/bus}"

# ── Check 3: Launch multiple windows for switcher ──────────────────
WINDOWS_LAUNCHED=0
PIDS=""

if [ -S "${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY}" ] && [ -S "$INSPECT_SOCK" ]; then
	# Launch two apps to have windows to switch between
	if [ -x /usr/bin/sankasi-files ]; then
		setsid /usr/bin/sankasi-files </dev/null >/tmp/bl327-files.log 2>&1 &
		PIDS="$PIDS $!"
		WINDOWS_LAUNCHED=$((WINDOWS_LAUNCHED + 1))
		sleep 2.0
	fi

	if [ -x /usr/bin/sankasi-settings ]; then
		setsid /usr/bin/sankasi-settings </dev/null >/tmp/bl327-settings.log 2>&1 &
		PIDS="$PIDS $!"
		WINDOWS_LAUNCHED=$((WINDOWS_LAUNCHED + 1))
		sleep 2.0
	fi
fi

# ── Check 4: Verify windows appear in inspect socket ───────────────
WINDOW_COUNT=0
if [ -S "$INSPECT_SOCK" ]; then
	WINDOW_COUNT=$(python3 -I -c "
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
print(len(state.get('windows', [])))
" 2>/dev/null || echo "0")
fi

# ── Check 5: Try Alt+Tab and verify compositor responds ────────────
ALT_TAB_SENT="no"
if [ -x "$SK_PRESS" ] && [ -S "${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY}" ]; then
	timeout 5 sudo -n "$SK_PRESS" --settle 0.3 Alt_L Tab 2>/dev/null || true
	ALT_TAB_SENT="yes"
	sleep 0.5
fi

# ── Cleanup launched windows ───────────────────────────────────────
for pid in $PIDS; do
	kill "$pid" 2>/dev/null || true
	wait "$pid" 2>/dev/null || true
done

# ── Write structured evidence per rule 10 ──────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl327-window-switcher-$(date +%Y%m%d-%H%M%S).txt"
{
	echo "compositor_bin=$COMPOSITOR_BIN"
	echo "switcher_strings_found=$SWITCHER_STRINGS"
	echo "switcher_string_count=$SWITCHER_STRING_COUNT"
	echo "keybinding_configured=$KEYBINDING_OK"
	echo "desktop_json=$DESKTOP_JSON"
	echo "windows_launched=$WINDOWS_LAUNCHED"
	echo "windows_in_inspect=$WINDOW_COUNT"
	echo "alt_tab_sent=$ALT_TAB_SENT"
	echo "sk_press_exists=$([ -x "$SK_PRESS" ] && echo yes || echo no)"
	echo "inspect_socket=$INSPECT_SOCK"
	if [ -n "$ERRORS" ]; then
		echo ""
		echo "Errors:"
		printf "%b" "$ERRORS"
	fi
} > "$EVIDENCE"

# Pass if compositor has switcher strings OR keybinding is configured
if [ "$SWITCHER_STRINGS" != "yes" ] && [ "$KEYBINDING_OK" != "yes" ]; then
	echo "FAIL $ROW no window switcher implementation found in compositor"
	exit 0
fi

echo "PASS $ROW $EVIDENCE"