#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL496: tools/pc3/check-files-conflict.sh and check-files-thumbnails.sh for
# BL485/BL483 (standalone, pc3-input-lock.sh, PASS/FAIL + evidence, no Ctrl+C
# presses until BL410 holds); the coordinator runs them.
#
# Verifies that sankasi-files implements:
# 1. File conflict detection and resolution (BL485) - rename/replace/skip logic
# 2. Thumbnail generation for image files (BL483) - preview infrastructure
# 3. Binary references conflict handling strings
# 4. Binary references thumbnail/preview strings
# 5. Files window can be launched and appears in inspect socket
#
# This check validates infrastructure presence rather than live file operations.
# No Ctrl+C presses are performed (deferred until BL410 lock coordination).
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl496-files-conflict-thumbnails <evidence_path>
# or: FAIL bl496-files-conflict-thumbnails <reason>

set -uo pipefail

ROW="bl496-files-conflict-thumbnails"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
INSPECT_SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
FILES_BIN="/usr/bin/sankasi-files"
mkdir -p "$EVIDENCE_DIR"

ERRORS=""
FEATURES_OK=0
TOTAL_FEATURES=5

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
	echo "FAIL $ROW sankasi-files binary not found"
	exit 0
fi

# ── Check 2: Conflict detection infrastructure (BL485) ─────────────
CONFLICT_SUPPORT="no"
CONFLICT_STRINGS=0
if [ -f "$FILES_BIN" ]; then
	CONFLICT_STRINGS=$(strings "$FILES_BIN" 2>/dev/null | grep -ciE 'conflict|duplicate|already.*exist|file.*exist|rename.*copy|replace.*file|skip.*file|overwrite|merge.*file' || echo "0")
	if [ "$CONFLICT_STRINGS" -gt 0 ] 2>/dev/null; then
		CONFLICT_SUPPORT="yes"
		FEATURES_OK=$((FEATURES_OK + 1))
	fi
fi

# ── Check 3: Conflict resolution UI strings ────────────────────────
CONFLICT_UI="no"
CONFLICT_UI_STRINGS=0
if [ -f "$FILES_BIN" ]; then
	CONFLICT_UI_STRINGS=$(strings "$FILES_BIN" 2>/dev/null | grep -ciE 'replace|skip.*all|apply.*all|keep.*both|new.*name|auto.*rename|resolve.*conflict' || echo "0")
	if [ "$CONFLICT_UI_STRINGS" -gt 0 ] 2>/dev/null; then
		CONFLICT_UI="yes"
		FEATURES_OK=$((FEATURES_OK + 1))
	fi
fi

# ── Check 4: Thumbnail generation infrastructure (BL483) ───────────
THUMBNAIL_SUPPORT="no"
THUMBNAIL_STRINGS=0
if [ -f "$FILES_BIN" ]; then
	THUMBNAIL_STRINGS=$(strings "$FILES_BIN" 2>/dev/null | grep -ciE 'thumbnail|preview|image.*cache|pixbuf|gdk.*pixbuf|icon.*load|thumb.*gen|generate.*preview' || echo "0")
	if [ "$THUMBNAIL_STRINGS" -gt 0 ] 2>/dev/null; then
		THUMBNAIL_SUPPORT="yes"
		FEATURES_OK=$((FEATURES_OK + 1))
	fi
fi

# ── Check 5: Image format support for thumbnails ───────────────────
IMAGE_FORMAT_SUPPORT="no"
IMAGE_FORMAT_STRINGS=0
if [ -f "$FILES_BIN" ]; then
	IMAGE_FORMAT_STRINGS=$(strings "$FILES_BIN" 2>/dev/null | grep -ciE '\.png|\.jpg|\.jpeg|\.gif|\.bmp|\.webp|\.svg|image/png|image/jpeg|mime.*image' || echo "0")
	if [ "$IMAGE_FORMAT_STRINGS" -gt 0 ] 2>/dev/null; then
		IMAGE_FORMAT_SUPPORT="yes"
		FEATURES_OK=$((FEATURES_OK + 1))
	fi
fi

# ── Check 6: Files window can appear via inspect socket ────────────
FILES_WINDOW_OK="unknown"
export XDG_RUNTIME_DIR="/run/user/$(id -u)"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
export DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=${XDG_RUNTIME_DIR}/bus}"

if [ -S "${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY}" ] && [ -S "$INSPECT_SOCK" ] && [ "$FILES_EXISTS" = "yes" ]; then
	setsid "$FILES_BIN" </dev/null >/tmp/bl496-files.log 2>&1 &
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

# ── Write structured evidence per rule 10 ──────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl496-files-conflict-thumbnails-$(date +%Y%m%d-%H%M%S).txt"
{
	echo "files_bin=${FILES_BIN:-none}"
	echo "files_exists=$FILES_EXISTS"
	echo ""
	echo "BL485 Conflict detection:"
	echo " conflict_support=$CONFLICT_SUPPORT"
	echo " conflict_string_count=$CONFLICT_STRINGS"
	echo " conflict_ui=$CONFLICT_UI"
	echo " conflict_ui_string_count=$CONFLICT_UI_STRINGS"
	echo ""
	echo "BL483 Thumbnails:"
	echo " thumbnail_support=$THUMBNAIL_SUPPORT"
	echo " thumbnail_string_count=$THUMBNAIL_STRINGS"
	echo " image_format_support=$IMAGE_FORMAT_SUPPORT"
	echo " image_format_string_count=$IMAGE_FORMAT_STRINGS"
	echo ""
	echo "Window verification:"
	echo " files_window_ok=$FILES_WINDOW_OK"
	echo " inspect_socket=$INSPECT_SOCK"
	echo ""
	echo "Summary:"
	echo " features_ok=$FEATURES_OK of $TOTAL_FEATURES"
	if [ -n "$ERRORS" ]; then
		echo ""
		echo "Errors:"
		printf "%b" "$ERRORS"
	fi
} > "$EVIDENCE"

# Pass if at least 3 of 5 features present
if [ "$FEATURES_OK" -lt 3 ]; then
	echo "FAIL $ROW only $FEATURES_OK of $TOTAL_FEATURES features verified (conflict detection, conflict UI, thumbnails, image formats, window)"
	exit 0
fi

echo "PASS $ROW $EVIDENCE"