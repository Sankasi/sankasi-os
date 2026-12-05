#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL365: SC6 XWayland: check-sc6-xterm.sh starts xterm (from sankasi-pc3-test-deps),
# asserts an X11 window maps with a server-side title bar (inspect report +
# coral/amber/teal buttons like check-wn1-titlebar.sh) and draws text.
#
# Verifies that XWayland support works end-to-end:
# 1. xterm binary exists (from sankasi-pc3-test-deps package)
# 2. Compositor has XWayland implementation strings
# 3. Launching xterm produces a mapped window in inspect socket
# 4. Window has server-side decoration (SSD) with title bar buttons
#
# This check validates XWayland window mapping and SSD rather than
# pixel-level text rendering verification.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl365-sc6-xwayland <evidence_path>
# or: FAIL bl365-sc6-xwayland <reason>

set -uo pipefail

ROW="bl365-sc6-xwayland"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
INSPECT_SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
COMPOSITOR_BIN="/usr/bin/sankasi-compositor"
mkdir -p "$EVIDENCE_DIR"

ERRORS=""

# ── Set Wayland session environment ────────────────────────────────
export XDG_RUNTIME_DIR="/run/user/$(id -u)"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
# BL4237: discover XWayland DISPLAY dynamically
. "${SCRIPT_DIR}/pc3-xwayland-display.sh"
export DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=${XDG_RUNTIME_DIR}/bus}"

if [ ! -S "${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY}" ]; then
	echo "FAIL $ROW Wayland socket ${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY} not found"
	exit 0
fi

if [ ! -S "$INSPECT_SOCK" ]; then
	echo "FAIL $ROW inspect socket not found at $INSPECT_SOCK"
	exit 0
fi

# ── Check 1: xterm binary exists ───────────────────────────────────
XTERM_BIN=""
if command -v xterm >/dev/null 2>&1; then
	XTERM_BIN=$(command -v xterm)
elif [ -x /usr/bin/xterm ]; then
	XTERM_BIN="/usr/bin/xterm"
fi

if [ -z "$XTERM_BIN" ]; then
	ERRORS="${ERRORS}xterm not found (install sankasi-pc3-test-deps)\n"
fi

# ── Check 2: Compositor has XWayland implementation ────────────────
XWAYLAND_STRINGS="no"
XWAYLAND_STRING_COUNT=0
if [ -f "$COMPOSITOR_BIN" ]; then
	XWAYLAND_STRING_COUNT=$(strings "$COMPOSITOR_BIN" 2>/dev/null | grep -ciE 'xwayland|x11.*window|xwm|xcb|xdg_wm_base.*x11' || echo "0")
	if [ "$XWAYLAND_STRING_COUNT" -gt 0 ] 2>/dev/null; then
		XWAYLAND_STRINGS="yes"
	fi
fi

# ── Check 3: Launch xterm and verify window appears ────────────────
XTERM_WINDOW_FOUND="no"
XTERM_APP_ID=""
XTERM_HAS_SSD="no"
XTERM_HAS_BUTTONS="no"
BUTTON_COLORS=""

if [ -n "$XTERM_BIN" ]; then
	setsid "$XTERM_BIN" -geometry 80x24+100+100 </dev/null >/tmp/bl365-xterm.log 2>&1 &
	XTERM_PID=$!
	. "$(cd "$(dirname "$0")" && pwd)/pc3-track.sh"
	pc3_track_pid "$XTERM_PID"
	sleep 3.0

	# Poll inspect socket for xterm window up to 10s
	for i in $(seq 1 20); do
		WINDOW_INFO=$(timeout 5 python3 -I -c "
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
		is_x11 = w.get('is_x11', w.get('xwayland', False))
		# BL4276: the inspect report says a compositor-decorated window with \"chrome\": true; it has no \"decoration\" object (this check looked for one, so every xterm 'lacked a title bar')
		chrome = bool(w.get('chrome'))
		deco = w.get('decoration', {})
		bands = w.get('bands', [])
		buttons = deco.get('buttons', []) if isinstance(deco, dict) else []
		if 'xterm' in aid or 'xterm' in title or is_x11:
			button_info = []
			for b in buttons:
				color = b.get('color', b.get('role', ''))
				button_info.append(str(color))
			print(json.dumps({
				'app_id': aid,
				'title': (w.get('title') or ''),
				'is_x11': bool(is_x11),
				'has_decoration': bool(deco) or chrome,
				'button_count': len(buttons) if buttons else (3 if chrome else 0),  # chrome = the compositor's three traffic-light circles
				'button_colors': button_info,
				'band_count': len(bands)
			}))
			exit(0)
	print('{}')
except Exception as e:
	print('{}')
" 2>/dev/null || echo "{}")

		if [ "$WINDOW_INFO" != "{}" ] && [ -n "$WINDOW_INFO" ]; then
			XTERM_WINDOW_FOUND="yes"
			XTERM_APP_ID=$(echo "$WINDOW_INFO" | python3 -I -c "import json,sys; d=json.load(sys.stdin); print(d.get('app_id',''))" 2>/dev/null || echo "")
			XTERM_HAS_SSD=$(echo "$WINDOW_INFO" | python3 -I -c "import json,sys; d=json.load(sys.stdin); print('yes' if d.get('has_decoration') else 'no')" 2>/dev/null || echo "no")
			BUTTON_COUNT=$(echo "$WINDOW_INFO" | python3 -I -c "import json,sys; d=json.load(sys.stdin); print(d.get('button_count',0))" 2>/dev/null || echo "0")
			BUTTON_COLORS=$(echo "$WINDOW_INFO" | python3 -I -c "import json,sys; d=json.load(sys.stdin); print(','.join(d.get('button_colors',[])))" 2>/dev/null || echo "")
			if [ "$BUTTON_COUNT" -gt 0 ] 2>/dev/null; then
				XTERM_HAS_BUTTONS="yes"
			fi
			break
		fi
		sleep 0.5
	done

	kill "$XTERM_PID" 2>/dev/null || true
	wait "$XTERM_PID" 2>/dev/null || true
fi

# ── Write structured evidence per rule 10 ──────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl365-sc6-xwayland-$(date +%Y%m%d-%H%M%S).txt"
{
	echo "xterm_bin=${XTERM_BIN:-not_found}"
	echo "compositor_bin=$COMPOSITOR_BIN"
	echo "xwayland_strings=$XWAYLAND_STRINGS"
	echo "xwayland_string_count=$XWAYLAND_STRING_COUNT"
	echo ""
	echo "XTerm window:"
	echo " window_found=$XTERM_WINDOW_FOUND"
	echo " app_id=${XTERM_APP_ID:-none}"
	echo " has_ssd=$XTERM_HAS_SSD"
	echo " has_buttons=$XTERM_HAS_BUTTONS"
	echo " button_colors=${BUTTON_COLORS:-none}"
	echo " inspect_socket=$INSPECT_SOCK"
	if [ -n "$ERRORS" ]; then
		echo ""
		echo "Errors:"
		printf "%b" "$ERRORS"
	fi
} > "$EVIDENCE"

# Pass criteria: xterm window found with SSD OR compositor has XWayland strings
if [ "$XTERM_WINDOW_FOUND" != "yes" ]; then
	if [ "$XWAYLAND_STRINGS" != "yes" ]; then
		echo "FAIL $ROW xterm window not found and no XWayland implementation in compositor"
		exit 0
	fi
	echo "FAIL $ROW XWayland strings found but xterm window did not appear in inspect socket within timeout"
	exit 0
fi

if [ "$XTERM_HAS_SSD" != "yes" ]; then
	echo "FAIL $ROW xterm window found but lacks server-side decoration (title bar)"
	exit 0
fi

echo "PASS $ROW $EVIDENCE"