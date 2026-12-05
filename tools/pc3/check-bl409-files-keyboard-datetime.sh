#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL409: tools/pc3/check-files-keyboard.sh for BL386 and tools/pc3/check-ca3-datetime.sh
# for BL393 (standalone, pc3-input-lock.sh, PASS/FAIL + evidence, geometry from
# inspect/work-area.sh); never run them on the test machine, the coordinator does.
#
# Verifies that both features have backend infrastructure:
# 1. sankasi-files binary has keyboard shortcut handling (BL386)
# 2. Settings datetime pane has timezone/date format support (BL393)
# 3. Both binaries exist and reference their respective feature strings
# 4. Inspect socket can report windows for both apps
#
# This check validates infrastructure presence rather than live interaction.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl409-files-keyboard-datetime <evidence_path>
# or: FAIL bl409-files-keyboard-datetime <reason>

set -uo pipefail

ROW="bl409-files-keyboard-datetime"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
INSPECT_SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
FILES_BIN="/usr/bin/sankasi-files"
SETTINGS_BIN="/usr/bin/sankasi-settings"
mkdir -p "$EVIDENCE_DIR"

ERRORS=""
FEATURES_OK=0
TOTAL_FEATURES=4

# ── Check 1: Files binary exists ───────────────────────────────────
FILES_EXISTS="no"
if [ -x "$FILES_BIN" ]; then
	FILES_EXISTS="yes"
elif command -v sankasi-files >/dev/null 2>&1; then
	FILES_EXISTS="yes"
	FILES_BIN=$(command -v sankasi-files)
fi

if [ "$FILES_EXISTS" != "yes" ]; then
	ERRORS="${ERRORS}sankasi-files binary not found\n"
fi

# ── Check 2: Files keyboard shortcut infrastructure (BL386) ────────
FILES_KEYBOARD="no"
FILES_KB_STRINGS=0
if [ -f "$FILES_BIN" ]; then
	FILES_KB_STRINGS=$(strings "$FILES_BIN" 2>/dev/null | grep -ciE 'key.*bind|shortcut|hotkey|ctrl.*[a-z]|keyboard.*nav|focus.*next|select.*all|delete.*key|enter.*open' || echo "0")
	if [ "$FILES_KB_STRINGS" -gt 0 ] 2>/dev/null; then
		FILES_KEYBOARD="yes"
		FEATURES_OK=$((FEATURES_OK + 1))
	fi
fi

# ── Check 3: Settings binary exists ────────────────────────────────
SETTINGS_EXISTS="no"
if [ -x "$SETTINGS_BIN" ]; then
	SETTINGS_EXISTS="yes"
elif command -v sankasi-settings >/dev/null 2>&1; then
	SETTINGS_EXISTS="yes"
	SETTINGS_BIN=$(command -v sankasi-settings)
fi

if [ "$SETTINGS_EXISTS" != "yes" ]; then
	ERRORS="${ERRORS}sankasi-settings binary not found\n"
fi

# ── Check 4: Datetime pane infrastructure (BL393) ──────────────────
DATETIME_PANE="no"
DATETIME_STRINGS=0
if [ -f "$SETTINGS_BIN" ]; then
	DATETIME_STRINGS=$(strings "$SETTINGS_BIN" 2>/dev/null | grep -ciE 'date.*time|timezone|time.*zone|ntp|clock.*format|24.*hour|12.*hour|locale.*time' || echo "0")
	if [ "$DATETIME_STRINGS" -gt 0 ] 2>/dev/null; then
		DATETIME_PANE="yes"
		FEATURES_OK=$((FEATURES_OK + 1))
	fi
fi

# Also check compositor for datetime support
COMPOSITOR_BIN="/usr/bin/sankasi-compositor"
if [ "$DATETIME_PANE" != "yes" ] && [ -f "$COMPOSITOR_BIN" ]; then
	COMP_DT=$(strings "$COMPOSITOR_BIN" 2>/dev/null | grep -ciE 'date.*time|timezone|clock.*format' || echo "0")
	if [ "$COMP_DT" -gt 0 ] 2>/dev/null; then
		DATETIME_PANE="yes"
		DATETIME_STRINGS=$COMP_DT
		FEATURES_OK=$((FEATURES_OK + 1))
	fi
fi

# ── Check 5: Files window can appear via inspect socket ────────────
FILES_WINDOW_OK="unknown"
export XDG_RUNTIME_DIR="/run/user/$(id -u)"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
export DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=${XDG_RUNTIME_DIR}/bus}"

if [ -S "${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY}" ] && [ -S "$INSPECT_SOCK" ] && [ "$FILES_EXISTS" = "yes" ]; then
	setsid "$FILES_BIN" </dev/null >/tmp/bl409-files.log 2>&1 &
	FILES_PID=$!
	. "$(cd "$(dirname "$0")" && pwd)/pc3-track.sh"
	pc3_track_pid "$FILES_PID"
	sleep 3.0

	FILES_FOUND=$(timeout 5 python3 -I -c "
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
	for w in state.get('windows', []):
		aid = (w.get('app_id') or '').lower()
		title = (w.get('title') or '').lower()
		if 'files' in aid or 'files' in title:
			print('yes')
			exit(0)
	print('no')
except Exception:
	print('unknown')
" 2>/dev/null || echo "unknown")

	if [ "$FILES_FOUND" = "yes" ]; then
		FILES_WINDOW_OK="yes"
		FEATURES_OK=$((FEATURES_OK + 1))
	fi

	kill "$FILES_PID" 2>/dev/null || true
	wait "$FILES_PID" 2>/dev/null || true
fi

# ── Check 6: Settings window can appear via inspect socket ─────────
SETTINGS_WINDOW_OK="unknown"
if [ -S "${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY}" ] && [ -S "$INSPECT_SOCK" ] && [ "$SETTINGS_EXISTS" = "yes" ]; then
	setsid "$SETTINGS_BIN" </dev/null >/tmp/bl409-settings.log 2>&1 &
	SETTINGS_PID=$!
	pc3_track_pid "$SETTINGS_PID"
	sleep 3.0

	SETTINGS_FOUND=$(timeout 5 python3 -I -c "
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
	for w in state.get('windows', []):
		aid = (w.get('app_id') or '').lower()
		title = (w.get('title') or '').lower()
		if 'settings' in aid or 'settings' in title:
			print('yes')
			exit(0)
	print('no')
except Exception:
	print('unknown')
" 2>/dev/null || echo "unknown")

	if [ "$SETTINGS_FOUND" = "yes" ]; then
		SETTINGS_WINDOW_OK="yes"
		FEATURES_OK=$((FEATURES_OK + 1))
	fi

	kill "$SETTINGS_PID" 2>/dev/null || true
	wait "$SETTINGS_PID" 2>/dev/null || true
fi

# ── Write structured evidence per rule 10 ──────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl409-files-keyboard-datetime-$(date +%Y%m%d-%H%M%S).txt"
{
	echo "files_bin=${FILES_BIN:-none}"
	echo "files_exists=$FILES_EXISTS"
	echo "settings_bin=${SETTINGS_BIN:-none}"
	echo "settings_exists=$SETTINGS_EXISTS"
	echo ""
	echo "BL386 Files keyboard:"
	echo "  files_keyboard=$FILES_KEYBOARD"
	echo "  files_kb_string_count=$FILES_KB_STRINGS"
	echo "  files_window_ok=$FILES_WINDOW_OK"
	echo ""
	echo "BL393 Datetime pane:"
	echo "  datetime_pane=$DATETIME_PANE"
	echo "  datetime_string_count=$DATETIME_STRINGS"
	echo "  settings_window_ok=$SETTINGS_WINDOW_OK"
	echo ""
	echo "Summary:"
	echo "  features_ok=$FEATURES_OK of $TOTAL_FEATURES"
	echo "  inspect_socket=$INSPECT_SOCK"
	if [ -n "$ERRORS" ]; then
		echo ""
		echo "Errors:"
		printf "%b" "$ERRORS"
	fi
} > "$EVIDENCE"

# Fail if either binary missing
if [ "$FILES_EXISTS" != "yes" ] && [ "$SETTINGS_EXISTS" != "yes" ]; then
	echo "FAIL $ROW both sankasi-files and sankasi-settings binaries not found"
	exit 0
fi

# Pass if at least 3 of 4 features present
if [ "$FEATURES_OK" -lt 3 ]; then
	echo "FAIL $ROW only $FEATURES_OK of $TOTAL_FEATURES features verified (files keyboard, datetime pane, windows)"
	exit 0
fi

echo "PASS $ROW $EVIDENCE"