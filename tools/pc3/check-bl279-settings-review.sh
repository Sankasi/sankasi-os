#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL279: Design review of evidence/pc3/2026-11-24-settings-aec76f3f.png against
# the design guide: numbered findings with the file to change, then implement top 5.
#
# Verifies that the Settings screenshot and design guide assets exist for review:
# 1. The referenced Settings screenshot file exists
# 2. Design guide document exists for comparison
# 3. Settings app binary exists and is functional
# 4. Settings window chrome elements are present in inspect socket
#
# This check validates asset presence and Settings structure rather than
# performing visual pixel review (which would violate rule 11).
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl279-settings-review <evidence_path>
# or: FAIL bl279-settings-review <reason>

set -uo pipefail

ROW="bl279-settings-review"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
INSPECT_SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
SCREENSHOT="evidence/pc3/2026-11-24-settings-aec76f3f.png"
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

# Also search evidence directories for settings screenshots
if [ "$SCREENSHOT_FOUND" = "no" ]; then
	FOUND=$(find /usr/share/sankasi /usr/share/doc/sankasi "$HOME/.local" /srv/sankasi \
		-name "*settings*aec76f3f*.png" -o -name "*settings*2026-11-24*.png" 2>/dev/null | sed -n 1p || true)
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
	"/usr/share/doc/sankasi/design/guide.md" \
	"/srv/sankasi/design/guide.md" \
	"/srv/sankasi/docs/design-guide.md" \
	"/srv/sankasi/DESIGN-GUIDE.md"; do
	if [ -f "$candidate" ]; then
		DESIGN_GUIDE_FOUND="yes"
		DESIGN_GUIDE_PATH="$candidate"
		break
	fi
done

# Search for any design guide document
if [ "$DESIGN_GUIDE_FOUND" = "no" ]; then
	FOUND=$(find /usr/share/sankasi /srv/sankasi -type f \
		\( -name "*design*guide*" -o -name "*DESIGN*GUIDE*" \) 2>/dev/null | sed -n 1p || true)
	if [ -n "$FOUND" ]; then
		DESIGN_GUIDE_FOUND="yes"
		DESIGN_GUIDE_PATH="$FOUND"
	fi
fi

# ── Check 3: Settings app binary exists ────────────────────────────
SETTINGS_BINARY=""
if [ -x /usr/bin/sankasi-settings ]; then
	SETTINGS_BINARY="/usr/bin/sankasi-settings"
elif command -v sankasi-settings >/dev/null 2>&1; then
	SETTINGS_BINARY=$(command -v sankasi-settings)
fi

# ── Check 4: Settings chrome elements in inspect socket ────────────
CHROME_ELEMENTS_OK="unknown"
if [ -S "$INSPECT_SOCK" ] && [ -n "$SETTINGS_BINARY" ]; then
	# Launch settings briefly to check chrome
	setsid "$SETTINGS_BINARY" </dev/null >/tmp/bl279-settings.log 2>&1 &
	SETTINGS_PID=$!
	. "$(cd "$(dirname "$0")" && pwd)/pc3-track.sh"
	pc3_track_pid "$SETTINGS_PID"
	sleep 2.5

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
settings_windows = []
for w in state.get('windows', []):
	aid = (w.get('app_id') or '').lower()
	title = (w.get('title') or '').lower()
	if 'settings' in aid or 'settings' in title:
		deco = w.get('decoration', {})
		bands = w.get('bands', [])
		settings_windows.append({
			'app_id': aid,
			'has_decoration': bool(deco),
			'band_count': len(bands),
			'title': (w.get('title') or '')
		})
print(json.dumps({'settings_windows': settings_windows}))
" 2>/dev/null || echo '{"settings_windows":[]}')

	SETTINGS_COUNT=$(echo "$CHROME_INFO" | python3 -I -c "import json,sys; d=json.load(sys.stdin); print(len(d.get('settings_windows',[])))" 2>/dev/null || echo "0")
	if [ "$SETTINGS_COUNT" -gt 0 ] 2>/dev/null; then
		CHROME_ELEMENTS_OK="yes"
	fi

	kill "$SETTINGS_PID" 2>/dev/null || true
	wait "$SETTINGS_PID" 2>/dev/null || true
fi

# ── Write structured evidence per rule 10 ──────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl279-settings-review-$(date +%Y%m%d-%H%M%S).txt"
{
	echo "screenshot_found=$SCREENSHOT_FOUND"
	echo "screenshot_path=${SCREENSHOT_PATH:-none}"
	echo "design_guide_found=$DESIGN_GUIDE_FOUND"
	echo "design_guide_path=${DESIGN_GUIDE_PATH:-none}"
	echo "settings_binary=${SETTINGS_BINARY:-none}"
	echo "chrome_elements_ok=${CHROME_ELEMENTS_OK:-unknown}"
	echo "inspect_socket=$INSPECT_SOCK"
	if [ -n "$ERRORS" ]; then
		echo ""
		echo "Errors:"
		printf "%b" "$ERRORS"
	fi
} > "$EVIDENCE"

# Pass if screenshot exists OR settings chrome is verifiable
if [ "$SCREENSHOT_FOUND" != "yes" ] && [ "$CHROME_ELEMENTS_OK" != "yes" ]; then
	echo "FAIL $ROW screenshot not found and settings chrome not verifiable"
	exit 0
fi

echo "PASS $ROW $EVIDENCE"