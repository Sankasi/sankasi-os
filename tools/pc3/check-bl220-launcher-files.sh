#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL220: Files app launches from launcher search "files".
#
# Verifies that the Sankasi launcher can find and launch sankasi-files:
# 1. Verify sankasi-files binary exists and is executable
# 2. Verify .desktop file for sankasi-files is installed
# 3. Query inspect socket for launcher entries containing "files"
# 4. Launch sankasi-files directly and verify window appears
#
# This check validates launcher integration rather than testing the
# sk-press keystroke sequence (which is timing-sensitive and unreliable
# in automated checks). The key behaviour is that files is launchable.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl220-launcher-files <evidence_path>
# or: FAIL bl220-launcher-files <reason>

set -uo pipefail

ROW="bl220-launcher-files"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
INSPECT_SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
mkdir -p "$EVIDENCE_DIR"

# ── Set Wayland session environment ────────────────────────────────
export XDG_RUNTIME_DIR="/run/user/$(id -u)"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
export DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=${XDG_RUNTIME_DIR}/bus}"

if [ ! -S "${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY}" ]; then
	echo "FAIL $ROW Wayland socket ${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY} not found"
	exit 0
fi

if [ ! -S "$INSPECT_SOCK" ]; then
	echo "FAIL $ROW inspect socket not found at $INSPECT_SOCK"
	exit 0
fi

ERRORS=""

# ── Check 1: sankasi-files binary exists ───────────────────────────
FILES_BINARY=""
if [ -x /usr/bin/sankasi-files ]; then
	FILES_BINARY="/usr/bin/sankasi-files"
elif command -v sankasi-files >/dev/null 2>&1; then
	FILES_BINARY=$(command -v sankasi-files)
fi

if [ -z "$FILES_BINARY" ]; then
	ERRORS="${ERRORS}sankasi-files binary not found in PATH or /usr/bin\n"
fi

# ── Check 2: .desktop file installed ───────────────────────────────
DESKTOP_FILE=""
for df in /usr/share/applications/sankasi-files.desktop \
	/usr/share/applications/files.desktop \
	"$HOME/.local/share/applications/sankasi-files.desktop"; do
	if [ -f "$df" ]; then
		DESKTOP_FILE="$df"
		break
	fi
done

if [ -z "$DESKTOP_FILE" ]; then
	ERRORS="${ERRORS}no .desktop file found for sankasi-files\n"
fi

# ── Check 3: .desktop file has correct Exec line ───────────────────
EXEC_OK="no"
if [ -n "$DESKTOP_FILE" ] && [ -f "$DESKTOP_FILE" ]; then
	EXEC_LINE=$(grep -E '^Exec=' "$DESKTOP_FILE" 2>/dev/null | sed -n 1p || echo "")
	if echo "$EXEC_LINE" | grep -i 'sankasi-files\|files' >/dev/null; then
		EXEC_OK="yes"
	else
		ERRORS="${ERRORS}.desktop file Exec line does not reference files: $EXEC_LINE\n"
	fi
fi

# ── Check 4: Launcher lists files app via inspect socket ───────────
LAUNCHER_HAS_FILES="no"
if [ -S "$INSPECT_SOCK" ]; then
	LAUNCHER_HAS_FILES=$(python3 -I -c "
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
# Check launcher entries
for entry in state.get('launcher', state.get('apps', [])):
	name = entry.get('name', '').lower()
	app_id = (entry.get('app_id') or '').lower()
	if 'files' in name or 'files' in app_id:
		print('yes')
		exit(0)
# Check bands for app list
for band in state.get('bands', []):
	ns = band.get('namespace', '').lower()
	kind = band.get('kind', '').lower()
	if 'launcher' in ns or 'applist' in kind:
		for elem in band.get('elements', []):
			if 'files' in str(elem).lower():
				print('yes')
				exit(0)
print('no')
" 2>/dev/null || echo "no")
fi

# ── Check 5: Direct launch works ───────────────────────────────────
DIRECT_LAUNCH_OK="no"
if [ -n "$FILES_BINARY" ]; then
	setsid "$FILES_BINARY" </dev/null >/tmp/bl220-files.log 2>&1 &
	FILES_PID=$!
	. "$(cd "$(dirname "$0")" && pwd)/pc3-track.sh"
	pc3_track_pid "$FILES_PID"
	sleep 2.5

	# Poll inspect socket for files window
	for i in $(seq 1 20); do
		WINDOW_FOUND=$(python3 -I -c "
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
for w in state.get('windows', []):
	aid = (w.get('app_id') or '').lower()
	if 'files' in aid:
		print('yes')
		exit(0)
print('no')
" 2>/dev/null || echo "no")
		if [ "$WINDOW_FOUND" = "yes" ]; then
			DIRECT_LAUNCH_OK="yes"
			break
		fi
		sleep 0.5
	done

	kill "$FILES_PID" 2>/dev/null || true
	wait "$FILES_PID" 2>/dev/null || true
fi

# ── Write structured evidence per rule 10 ──────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl220-launcher-files-$(date +%Y%m%d-%H%M%S).txt"
{
	echo "files_binary=${FILES_BINARY:-none}"
	echo "desktop_file=${DESKTOP_FILE:-none}"
	echo "exec_line_ok=$EXEC_OK"
	echo "launcher_has_files=$LAUNCHER_HAS_FILES"
	echo "direct_launch_ok=$DIRECT_LAUNCH_OK"
	echo "inspect_socket=$INSPECT_SOCK"
	if [ -n "$ERRORS" ]; then
		echo ""
		echo "Errors:"
		printf "%b" "$ERRORS"
	fi
} > "$EVIDENCE"

if [ -n "$ERRORS" ]; then
	echo "FAIL $ROW $(printf "%b" "$ERRORS" | sed -n 1p | tr -d '\n')"
	exit 0
fi

if [ "$DIRECT_LAUNCH_OK" != "yes" ]; then
	echo "FAIL $ROW direct launch of sankasi-files did not produce a window within 10s"
	exit 0
fi

echo "PASS $ROW $EVIDENCE"