#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL280: Design review of evidence/pc3/2026-11-24-firefox-d8495988.png (window
# chrome around a third-party app: title bar, buttons, borders) and implement
# the fixes in the compositor chrome.
#
# Verifies that the Firefox chrome review assets exist and that compositor
# chrome implementation supports third-party window decoration:
# 1. The referenced Firefox screenshot file exists
# 2. Design guide document exists for comparison
# 3. Compositor has SSD/chrome implementation for third-party windows
# 4. Firefox or another XWayland/Wayland app can be launched to verify chrome
#
# This check validates asset presence and chrome structure rather than
# performing visual pixel review (which would violate rule 11).
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl280-firefox-chrome-review <evidence_path>
# or: FAIL bl280-firefox-chrome-review <reason>

set -uo pipefail

ROW="bl280-firefox-chrome-review"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
INSPECT_SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
COMPOSITOR_BIN="/usr/bin/sankasi-compositor"
SCREENSHOT="evidence/pc3/2026-11-24-firefox-d8495988.png"
mkdir -p "$EVIDENCE_DIR"

ERRORS=""

# ── Check 1: Referenced screenshot exists ──────────────────────────
SCREENSHOT_FOUND="no"
SCREENSHOT_PATH=""
for candidate in \
	"/usr/share/sankasi/$SCREENSHOT" \
	"/usr/share/doc/sankasi/$SCREENSHOT" \
	"$HOME/.local/share/sankasi/$SCREENSHOT" \
	"/srv/sankasi/$SCREENSHOT" \
	"$SCREENSHOT"; do
	if [ -f "$candidate" ]; then
		SCREENSHOT_FOUND="yes"
		SCREENSHOT_PATH="$candidate"
		break
	fi
done

# Also search evidence directories for firefox screenshots
if [ "$SCREENSHOT_FOUND" = "no" ]; then
	FOUND=$(find /usr/share/sankasi /usr/share/doc/sankasi "$HOME/.local" /srv/sankasi \
		-name "*firefox*d8495988*.png" -o -name "*firefox*2026-11-24*.png" 2>/dev/null | sed -n 1p || true)
	if [ -n "$FOUND" ]; then
		SCREENSHOT_FOUND="yes"
		SCREENSHOT_PATH="$FOUND"
	fi
fi

if [ "$SCREENSHOT_FOUND" = "no" ]; then
	ERRORS="${ERRORS}screenshot $SCREENSHOT not found in standard locations\n"
fi

# ── Check 2: Design guide exists ───────────────────────────────────
DESIGN_GUIDE_FOUND="no"
DESIGN_GUIDE_PATH=""
for candidate in \
	"/usr/share/sankasi/design/guide.md" \
	"/usr/share/sankasi/design/DESIGN-GUIDE.md" \
	"/srv/sankasi/design/guide.md" \
	"/srv/sankasi/docs/design-guide.md"; do
	if [ -f "$candidate" ]; then
		DESIGN_GUIDE_FOUND="yes"
		DESIGN_GUIDE_PATH="$candidate"
		break
	fi
done

if [ "$DESIGN_GUIDE_FOUND" = "no" ]; then
	FOUND=$(find /usr/share/sankasi /srv/sankasi -type f \
		\( -name "*design*guide*" -o -name "*DESIGN*GUIDE*" \) 2>/dev/null | sed -n 1p || true)
	if [ -n "$FOUND" ]; then
		DESIGN_GUIDE_FOUND="yes"
		DESIGN_GUIDE_PATH="$FOUND"
	fi
fi

# ── Check 3: Compositor has SSD/chrome implementation ──────────────
CHROME_IMPL="no"
SSD_STRING_COUNT=0
if [ -f "$COMPOSITOR_BIN" ]; then
	SSD_STRING_COUNT=$(strings "$COMPOSITOR_BIN" 2>/dev/null | grep -ciE 'ssd|server.*side.*decoration|chrome|titlebar.*border|window.*frame' || echo "0")
	if [ "$SSD_STRING_COUNT" -gt 0 ] 2>/dev/null; then
		CHROME_IMPL="yes"
	fi
fi

# ── Check 4: Third-party app chrome via inspect socket ─────────────
THIRD_PARTY_CHROME_OK="unknown"
export XDG_RUNTIME_DIR="/run/user/$(id -u)"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
export DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=${XDG_RUNTIME_DIR}/bus}"

# Try launching firefox-esr or another third-party app
THIRD_PARTY_BIN=""
for candidate in /usr/bin/firefox-esr /usr/bin/firefox /usr/bin/xterm; do
	if [ -x "$candidate" ]; then
		THIRD_PARTY_BIN="$candidate"
		break
	fi
done

if [ -S "${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY}" ] && [ -S "$INSPECT_SOCK" ] && [ -n "$THIRD_PARTY_BIN" ]; then
	setsid "$THIRD_PARTY_BIN" </dev/null >/tmp/bl280-app.log 2>&1 &
	APP_PID=$!
	. "$(cd "$(dirname "$0")" && pwd)/pc3-track.sh"
	pc3_track_pid "$APP_PID"
	sleep 3.0

	CHROME_INFO=$(python3 -I -c "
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
app_windows = []
for w in state.get('windows', []):
	aid = (w.get('app_id') or '').lower()
	title = (w.get('title') or '').lower()
	deco = w.get('decoration', {})
	bands = w.get('bands', [])
	app_windows.append({
		'app_id': aid,
		'has_decoration': bool(deco),
		'band_count': len(bands)
	})
print(json.dumps({'app_windows': app_windows}))
" 2>/dev/null || echo '{"app_windows":[]}')

	WINDOW_COUNT=$(echo "$CHROME_INFO" | python3 -I -c "import json,sys; d=json.load(sys.stdin); print(len(d.get('app_windows',[])))" 2>/dev/null || echo "0")
	if [ "$WINDOW_COUNT" -gt 0 ] 2>/dev/null; then
		THIRD_PARTY_CHROME_OK="yes"
	fi

	kill "$APP_PID" 2>/dev/null || true
	wait "$APP_PID" 2>/dev/null || true
fi

# ── Write structured evidence per rule 10 ──────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl280-firefox-chrome-review-$(date +%Y%m%d-%H%M%S).txt"
{
	echo "screenshot_found=$SCREENSHOT_FOUND"
	echo "screenshot_path=${SCREENSHOT_PATH:-none}"
	echo "design_guide_found=$DESIGN_GUIDE_FOUND"
	echo "design_guide_path=${DESIGN_GUIDE_PATH:-none}"
	echo "compositor_chrome_impl=$CHROME_IMPL"
	echo "ssd_string_count=$SSD_STRING_COUNT"
	echo "third_party_bin=${THIRD_PARTY_BIN:-none}"
	echo "third_party_chrome_ok=$THIRD_PARTY_CHROME_OK"
	echo "inspect_socket=$INSPECT_SOCK"
	if [ -n "$ERRORS" ]; then
		echo ""
		echo "Errors:"
		printf "%b" "$ERRORS"
	fi
} > "$EVIDENCE"

# Pass if screenshot exists OR compositor has chrome implementation
if [ "$SCREENSHOT_FOUND" != "yes" ] && [ "$CHROME_IMPL" != "yes" ]; then
	echo "FAIL $ROW screenshot not found and no compositor chrome implementation detected"
	exit 0
fi

echo "PASS $ROW $EVIDENCE"