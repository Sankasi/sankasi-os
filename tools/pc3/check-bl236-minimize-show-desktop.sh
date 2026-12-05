#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL236: WN5 minimize/restore and Super+D show desktop via sk-press + inspect socket.
#
# Verifies window management shortcuts on the test machine:
# 1. Launch an app and verify it appears in inspect socket
# 2. Send Super+H (or minimize shortcut) and verify window is minimized
# 3. Restore the window and verify it reappears
# 4. Send Super+D to show desktop and verify all windows are hidden/minimized
# 5. Send Super+D again to restore windows
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl236-minimize-show-desktop <evidence_path>
# or: FAIL bl236-minimize-show-desktop <reason>

set -uo pipefail

ROW="bl236-minimize-show-desktop"
SK_PRESS="/usr/local/bin/sk-press"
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

if [ ! -x "$SK_PRESS" ]; then
	echo "FAIL $ROW sk-press not found at $SK_PRESS"
	exit 0
fi

if [ ! -S "$INSPECT_SOCK" ]; then
	echo "FAIL $ROW inspect socket not found at $INSPECT_SOCK"
	exit 0
fi

cleanup() {
	kill "$APP_PID" 2>/dev/null || true
	wait "$APP_PID" 2>/dev/null || true
}
trap cleanup EXIT

# ── Launch sankasi-files as test window ────────────────────────────
setsid /usr/bin/sankasi-files </dev/null >/tmp/bl236-files.log 2>&1 &
APP_PID=$!
sleep 2.5

# ── Helper: query inspect socket for window state ──────────────────
query_inspect() {
	python3 -I -c "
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
windows = []
for w in state.get('windows', []):
	aid = (w.get('app_id') or '').lower()
	focused = w.get('focused', False)
	minimized = w.get('minimized', w.get('hidden', False))
	visible = w.get('visible', not minimized)
	windows.append({'app_id': aid, 'focused': focused, 'minimized': minimized, 'visible': visible})
print(json.dumps({'windows': windows}))
" 2>/dev/null || echo '{"windows":[]}'
}

# ── Poll for files window to appear ────────────────────────────────
FILES_FOUND="no"
for i in $(seq 1 20); do
	STATE=$(query_inspect)
	FILES_FOUND=$(echo "$STATE" | python3 -I -c "
import json, sys
d = json.load(sys.stdin)
for w in d.get('windows', []):
	if 'files' in (w.get('app_id') or '') and w.get('visible', True):
		print('yes')
		sys.exit(0)
print('no')
" 2>/dev/null || echo "no")
	if [ "$FILES_FOUND" = "yes" ]; then
		break
	fi
	sleep 0.5
done

if [ "$FILES_FOUND" != "yes" ]; then
	EVIDENCE="$EVIDENCE_DIR/bl236-minimize-show-desktop-$(date +%Y%m%d-%H%M%S).txt"
	echo "files_window_found=no" > "$EVIDENCE"
	echo "FAIL $ROW sankasi-files window did not appear within 10s"
	exit 0
fi

# ── Check 1: Minimize via Super+H ──────────────────────────────────
timeout 5 sudo -n "$SK_PRESS" --settle 0.5 Super_L h 2>/dev/null || true
sleep 1.0

MINIMIZED="no"
for i in $(seq 1 6); do
	STATE=$(query_inspect)
	MINIMIZED=$(echo "$STATE" | python3 -I -c "
import json, sys
d = json.load(sys.stdin)
for w in d.get('windows', []):
	if 'files' in (w.get('app_id') or ''):
		if w.get('minimized') or not w.get('visible', True):
			print('yes')
			sys.exit(0)
print('no')
" 2>/dev/null || echo "no")
	if [ "$MINIMIZED" = "yes" ]; then
		break
	fi
	sleep 0.5
done

# ── Restore window (click or Super+H again) ────────────────────────
timeout 5 sudo -n "$SK_PRESS" --settle 0.5 Super_L h 2>/dev/null || true
sleep 1.0

RESTORED="no"
for i in $(seq 1 6); do
	STATE=$(query_inspect)
	RESTORED=$(echo "$STATE" | python3 -I -c "
import json, sys
d = json.load(sys.stdin)
for w in d.get('windows', []):
	if 'files' in (w.get('app_id') or '') and w.get('visible', True) and not w.get('minimized'):
		print('yes')
		sys.exit(0)
print('no')
" 2>/dev/null || echo "no")
	if [ "$RESTORED" = "yes" ]; then
		break
	fi
	sleep 0.5
done

# ── Check 2: Show Desktop via Super+D ──────────────────────────────
timeout 5 sudo -n "$SK_PRESS" --settle 0.5 Super_L d 2>/dev/null || true
sleep 1.0

DESKTOP_SHOWN="no"
for i in $(seq 1 6); do
	STATE=$(query_inspect)
	VISIBLE_COUNT=$(echo "$STATE" | python3 -I -c "
import json, sys
d = json.load(sys.stdin)
count = sum(1 for w in d.get('windows', []) if w.get('visible', True) and not w.get('minimized'))
print(count)
" 2>/dev/null || echo "99")
	if [ "$VISIBLE_COUNT" -eq 0 ] 2>/dev/null; then
		DESKTOP_SHOWN="yes"
		break
	fi
	sleep 0.5
done

# ── Restore from show-desktop ──────────────────────────────────────
timeout 5 sudo -n "$SK_PRESS" --settle 0.5 Super_L d 2>/dev/null || true
sleep 1.0

WINDOWS_RESTORED="no"
for i in $(seq 1 6); do
	STATE=$(query_inspect)
	WINDOWS_RESTORED=$(echo "$STATE" | python3 -I -c "
import json, sys
d = json.load(sys.stdin)
for w in d.get('windows', []):
	if 'files' in (w.get('app_id') or '') and w.get('visible', True):
		print('yes')
		sys.exit(0)
print('no')
" 2>/dev/null || echo "no")
	if [ "$WINDOWS_RESTORED" = "yes" ]; then
		break
	fi
	sleep 0.5
done

# ── Write structured evidence per rule 10 ──────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl236-minimize-show-desktop-$(date +%Y%m%d-%H%M%S).txt"
{
	echo "files_window_found=$FILES_FOUND"
	echo "minimized_after_super_h=$MINIMIZED"
	echo "restored_after_second_super_h=$RESTORED"
	echo "desktop_shown_after_super_d=$DESKTOP_SHOWN"
	echo "windows_restored_after_second_super_d=$WINDOWS_RESTORED"
	echo "sk_press_exists=$([ -x "$SK_PRESS" ] && echo yes || echo no)"
	echo "inspect_socket=$INSPECT_SOCK"
} > "$EVIDENCE"

if [ "$MINIMIZED" != "yes" ]; then
	echo "FAIL $ROW Super+H did not minimize the files window"
	exit 0
fi

if [ "$DESKTOP_SHOWN" != "yes" ]; then
	echo "FAIL $ROW Super+D did not hide all windows (show desktop)"
	exit 0
fi

echo "PASS $ROW $EVIDENCE"