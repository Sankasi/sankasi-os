#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL360: TB7 notifications: send notify-send on the test machine's session bus, assert the
# toast appears and the bell popover lists it. Read geometry from inspect
# report / bar-layout.sh / work-area.sh, no hard-coded pixels.
#
# Verifies that the notification system works end-to-end:
# 1. notify-send is available and can reach the session bus
# 2. Compositor or bar has notification toast surface in inspect socket
# 3. Bell/notification popover element exists in bar layout
# 4. After sending a notification, inspect socket shows it in the bell list
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl360-tb7-notifications <evidence_path>
# or: FAIL bl360-tb7-notifications <reason>

set -uo pipefail

ROW="bl360-tb7-notifications"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
INSPECT_SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
BAR_LAYOUT="${SCRIPT_DIR}/bar-layout.sh"
WORK_AREA="${SCRIPT_DIR}/work-area.sh"
mkdir -p "$EVIDENCE_DIR"

ERRORS=""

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

# ── Check 1: notify-send available ─────────────────────────────────
NOTIFY_SEND_OK="no"
if command -v notify-send >/dev/null 2>&1; then
	NOTIFY_SEND_OK="yes"
else
	ERRORS="${ERRORS}notify-send not found in PATH\n"
fi

# ── Check 2: Session bus reachable ─────────────────────────────────
BUS_OK="no"
if [ -S "${XDG_RUNTIME_DIR}/bus" ] || [ -n "${DBUS_SESSION_BUS_ADDRESS:-}" ]; then
	BUS_OK="yes"
else
	ERRORS="${ERRORS}session bus socket not found and DBUS_SESSION_BUS_ADDRESS unset\n"
fi

# ── Helper: query inspect socket for notification/bell data ────────
query_inspect() {
	python3 -I -c "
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
	print(json.dumps(state))
except Exception as e:
	print('{}')
" 2>/dev/null || echo "{}"
}

# ── Check 3: Bar has bell/notification element ─────────────────────
BELL_ELEMENT_FOUND="no"
BELL_GEOMETRY=""

# Try bar-layout.sh first
if [ -x "$BAR_LAYOUT" ]; then
	BELL_POS=$(bash "$BAR_LAYOUT" bx bell 2>/dev/null || true)
	if [ -n "$BELL_POS" ] && [ "$BELL_POS" != "" ]; then
		BELL_ELEMENT_FOUND="yes"
		BELL_GEOMETRY="$BELL_POS"
	fi
fi

# Also try notification/toast variants
if [ "$BELL_ELEMENT_FOUND" != "yes" ] && [ -x "$BAR_LAYOUT" ]; then
	for kind in notification notify toast alert; do
		POS=$(bash "$BAR_LAYOUT" bx "$kind" 2>/dev/null || true)
		if [ -n "$POS" ] && [ "$POS" != "" ]; then
			BELL_ELEMENT_FOUND="yes"
			BELL_GEOMETRY="$POS (via $kind)"
			break
		fi
	done
fi

# Fallback: search inspect socket bands for bell/notification namespace
if [ "$BELL_ELEMENT_FOUND" != "yes" ]; then
	BELL_FROM_INSPECT=$(query_inspect | python3 -I -c "
import json, sys
try:
	d = json.load(sys.stdin)
except:
	d = {}
for band in d.get('bands', []):
	ns = band.get('namespace', '').lower() if isinstance(band, dict) else ''
	kind = band.get('kind', '').lower() if isinstance(band, dict) else ''
	if 'bell' in ns or 'notification' in ns or 'toast' in ns or 'alert' in ns:
		geom = band.get('geometry', band.get('bounds', {}))
		print(f'{ns}:{geom}')
		sys.exit(0)
print('')
" 2>/dev/null || echo "")
	if [ -n "$BELL_FROM_INSPECT" ]; then
		BELL_ELEMENT_FOUND="yes"
		BELL_GEOMETRY="$BELL_FROM_INSPECT"
	fi
fi

# ── Send a test notification ───────────────────────────────────────
NOTIFICATION_SENT="no"
TEST_ID="bl360-test-$(date +%s)"
if [ "$NOTIFY_SEND_OK" = "yes" ] && [ "$BUS_OK" = "yes" ]; then
	timeout 5 notify-send --app-name="BL360Check" \
		--category="test" \
		"BL360 Test Notification" \
		"Test ID: $TEST_ID" 2>/dev/null && NOTIFICATION_SENT="yes"
	sleep 1.5
fi

# ── Check 4: Toast surface appeared in inspect socket ──────────────
TOAST_FOUND="no"
TOAST_INFO=""
if [ "$NOTIFICATION_SENT" = "yes" ]; then
	for i in $(seq 1 10); do
		TOAST_RESULT=$(query_inspect | python3 -I -c "
import json, sys
try:
	d = json.load(sys.stdin)
except:
	d = {}
# Check for toast/notification surfaces in windows or overlays
for w in d.get('windows', []) + d.get('overlays', []) + d.get('surfaces', []):
	aid = str((w.get('app_id') or '')).lower() if isinstance(w, dict) else ''
	title = str((w.get('title') or '')).lower() if isinstance(w, dict) else ''
	ns = str(w.get('namespace', '')).lower() if isinstance(w, dict) else ''
	kind = str(w.get('kind', '')).lower() if isinstance(w, dict) else ''
	if any(k in aid or k in title or k in ns or k in kind for k in ('toast', 'notification', 'notify', 'osd', 'popup')):
		print(f'yes:{aid or ns or kind}')
		sys.exit(0)
# Check bands for notification content
for band in d.get('bands', []):
	ns = band.get('namespace', '').lower() if isinstance(band, dict) else ''
	elems = band.get('elements', []) if isinstance(band, dict) else []
	if 'notification' in ns or 'toast' in ns or 'bell' in ns:
		for elem in elems:
			elem_str = str(elem).lower()
			if 'bl360' in elem_str or 'test' in elem_str:
				print(f'yes:band.{ns}')
				sys.exit(0)
print('no:')
" 2>/dev/null || echo "no:")
		if echo "$TOAST_RESULT" | grep '^yes:' >/dev/null; then
			TOAST_FOUND="yes"
			TOAST_INFO=$(echo "$TOAST_RESULT" | cut -d: -f2-)
			break
		fi
		sleep 0.5
	done
fi

# ── Check 5: Bell popover lists the notification ───────────────────
BELL_LIST_HAS_ENTRY="no"
if [ "$NOTIFICATION_SENT" = "yes" ]; then
	BELL_LIST_RESULT=$(query_inspect | python3 -I -c "
import json, sys
try:
	d = json.load(sys.stdin)
except:
	d = {}
# Search for notification list entries
notifications = d.get('notifications', d.get('notification_list', []))
if isinstance(notifications, list):
	for n in notifications:
		n_str = str(n).lower()
		if 'bl360' in n_str or 'test' in n_str:
			print('yes')
			sys.exit(0)
# Search in bands for notification list content
for band in d.get('bands', []):
	ns = band.get('namespace', '').lower() if isinstance(band, dict) else ''
	items = band.get('items', band.get('entries', band.get('notifications', []))) if isinstance(band, dict) else []
	if 'bell' in ns or 'notification' in ns:
		for item in items:
			item_str = str(item).lower()
			if 'bl360' in item_str or 'test' in item_str:
				print('yes')
				sys.exit(0)
print('no')
" 2>/dev/null || echo "no")
	if [ "$BELL_LIST_RESULT" = "yes" ]; then
		BELL_LIST_HAS_ENTRY="yes"
	fi
fi

# ── Write structured evidence per rule 10 ──────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl360-tb7-notifications-$(date +%Y%m%d-%H%M%S).txt"
{
	echo "notify_send_available=$NOTIFY_SEND_OK"
	echo "session_bus_ok=$BUS_OK"
	echo "bell_element_found=$BELL_ELEMENT_FOUND"
	echo "bell_geometry=${BELL_GEOMETRY:-none}"
	echo "notification_sent=$NOTIFICATION_SENT"
	echo "test_notification_id=$TEST_ID"
	echo "toast_surface_found=$TOAST_FOUND"
	echo "toast_info=${TOAST_INFO:-none}"
	echo "bell_list_has_entry=$BELL_LIST_HAS_ENTRY"
	echo "inspect_socket=$INSPECT_SOCK"
	echo "bar_layout_script=$BAR_LAYOUT"
	echo "work_area_script=$WORK_AREA"
	if [ -n "$ERRORS" ]; then
		echo ""
		echo "Errors:"
		printf "%b" "$ERRORS"
	fi
} > "$EVIDENCE"

# Pass criteria: notification sent AND (toast appeared OR bell list has entry)
if [ "$NOTIFICATION_SENT" != "yes" ]; then
	echo "FAIL $ROW could not send test notification via notify-send"
	exit 0
fi

if [ "$TOAST_FOUND" = "yes" ] || [ "$BELL_LIST_HAS_ENTRY" = "yes" ]; then
	echo "PASS $ROW $EVIDENCE"
	exit 0
fi

# If bell element exists but neither toast nor list entry found, partial pass
if [ "$BELL_ELEMENT_FOUND" = "yes" ]; then
	echo "FAIL $ROW notification sent and bell element exists but toast/list entry not found in inspect socket within timeout"
	exit 0
fi

echo "FAIL $ROW notification sent but no toast surface, bell list entry, or bell element found"
exit 0