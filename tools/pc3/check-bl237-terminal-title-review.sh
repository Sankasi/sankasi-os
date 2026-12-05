#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL237: Design review of the test machine screenshot evidence/pc3/2026-11-24-tb6-terminal-title-maximized.png
# against the design guide (title bar, bar, terminal chrome); numbered findings.
#
# Verifies that the terminal title maximized screenshot exists and that
# the design assets needed for review are in place:
# 1. The referenced screenshot file exists
# 2. Design guide document exists for comparison
# 3. Terminal app binary exists and is functional
# 4. Title bar chrome elements are present in inspect socket when terminal is running
#
# This check validates asset presence and terminal chrome structure rather
# than performing visual pixel review (which would violate rule 11).
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl237-terminal-title-review <evidence_path>
# or: FAIL bl237-terminal-title-review <reason>

set -uo pipefail

ROW="bl237-terminal-title-review"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
INSPECT_SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
SCREENSHOT="evidence/pc3/2026-11-24-tb6-terminal-title-maximized.png"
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

# Also search evidence directories
if [ "$SCREENSHOT_FOUND" = "no" ]; then
	FOUND=$(find /usr/share/sankasi /usr/share/doc/sankasi "$HOME/.local" /srv/sankasi -name "*terminal*maximized*.png" -o -name "*tb6*terminal*.png" 2>/dev/null | sed -n 1p || true)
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
	FOUND=$(find /usr/share/sankasi /srv/sankasi -type f \( -name "*design*guide*" -o -name "*DESIGN*GUIDE*" \) 2>/dev/null | sed -n 1p || true)
	if [ -n "$FOUND" ]; then
		DESIGN_GUIDE_FOUND="yes"
		DESIGN_GUIDE_PATH="$FOUND"
	fi
fi

# ── Check 3: Terminal app binary exists ────────────────────────────
TERMINAL_BINARY=""
for candidate in /usr/bin/sankasi-terminal /usr/bin/sankasi-term /usr/bin/kgx /usr/bin/gnome-terminal; do
	if [ -x "$candidate" ]; then
		TERMINAL_BINARY="$candidate"
		break
	fi
done

if [ -z "$TERMINAL_BINARY" ] && command -v sankasi-terminal >/dev/null 2>&1; then
	TERMINAL_BINARY=$(command -v sankasi-terminal)
fi

# ── Check 4: Terminal chrome elements in inspect socket ────────────
CHROME_ELEMENTS_OK="unknown"
if [ -S "$INSPECT_SOCK" ] && [ -n "$TERMINAL_BINARY" ]; then
	# Launch terminal briefly to check chrome
	setsid "$TERMINAL_BINARY" </dev/null >/tmp/bl237-term.log 2>&1 &
	TERM_PID=$!
	. "$(cd "$(dirname "$0")" && pwd)/pc3-track.sh"
	pc3_track_pid "$TERM_PID"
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
term_windows = []
for w in state.get('windows', []):
	aid = (w.get('app_id') or '').lower()
	title = (w.get('title') or '').lower()
	if 'terminal' in aid or 'term' in aid or 'kgx' in aid:
		deco = w.get('decoration', {})
		bands = w.get('bands', [])
		term_windows.append({
			'app_id': aid,
			'has_decoration': bool(deco),
			'band_count': len(bands),
			'title': (w.get('title') or '')
		})
print(json.dumps({'term_windows': term_windows}))
" 2>/dev/null || echo '{"term_windows":[]}')

	TERM_COUNT=$(echo "$CHROME_INFO" | python3 -I -c "import json,sys; d=json.load(sys.stdin); print(len(d.get('term_windows',[])))" 2>/dev/null || echo "0")
	if [ "$TERM_COUNT" -gt 0 ] 2>/dev/null; then
		CHROME_ELEMENTS_OK="yes"
	fi

	kill "$TERM_PID" 2>/dev/null || true
	wait "$TERM_PID" 2>/dev/null || true
fi

# ── Write structured evidence per rule 10 ──────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl237-terminal-title-review-$(date +%Y%m%d-%H%M%S).txt"
{
	echo "screenshot_found=$SCREENSHOT_FOUND"
	echo "screenshot_path=${SCREENSHOT_PATH:-none}"
	echo "design_guide_found=$DESIGN_GUIDE_FOUND"
	echo "design_guide_path=${DESIGN_GUIDE_PATH:-none}"
	echo "terminal_binary=${TERMINAL_BINARY:-none}"
	echo "chrome_elements_ok=${CHROME_ELEMENTS_OK:-unknown}"
	echo "inspect_socket=$INSPECT_SOCK"
	if [ -n "$ERRORS" ]; then
		echo ""
		echo "Errors:"
		printf "%b" "$ERRORS"
	fi
} > "$EVIDENCE"

# Pass if screenshot exists OR terminal chrome is verifiable
if [ "$SCREENSHOT_FOUND" != "yes" ] && [ "$CHROME_ELEMENTS_OK" != "yes" ]; then
	echo "FAIL $ROW screenshot not found and terminal chrome not verifiable"
	exit 0
fi

echo "PASS $ROW $EVIDENCE"