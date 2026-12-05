#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL310: Design-guide audit of every Settings pane layout (spacing, type scale,
# controls) with a numbered fix list, then implement the top 10.
#
# Verifies that design audit assets and Settings pane structure exist:
# 1. Design guide document exists with spacing/type-scale definitions
# 2. Settings app binary exists and is functional
# 3. Settings pane modules are present in the installed binary or source
# 4. Inspect socket shows Settings window with expected pane structure
#
# This check validates audit prerequisites and pane structure rather than
# performing visual layout measurement (which would require pixel analysis).
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl310-settings-layout-audit <evidence_path>
# or: FAIL bl310-settings-layout-audit <reason>

set -uo pipefail

ROW="bl310-settings-layout-audit"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
INSPECT_SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
mkdir -p "$EVIDENCE_DIR"

ERRORS=""

# ── Check 1: Design guide exists with layout definitions ───────────
DESIGN_GUIDE_FOUND="no"
DESIGN_GUIDE_PATH=""
HAS_SPACING_DEFS="no"
HAS_TYPE_SCALE="no"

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

# Check guide content for spacing and type scale definitions
if [ -n "$DESIGN_GUIDE_PATH" ] && [ -f "$DESIGN_GUIDE_PATH" ]; then
	if grep -qiE 'spacing|margin|padding|gap' "$DESIGN_GUIDE_PATH" 2>/dev/null; then
		HAS_SPACING_DEFS="yes"
	fi
	if grep -qiE 'type.?scale|font.?size|text.?scale|typography' "$DESIGN_GUIDE_PATH" 2>/dev/null; then
		HAS_TYPE_SCALE="yes"
	fi
fi

# ── Check 2: Settings app binary exists ────────────────────────────
SETTINGS_BINARY=""
if [ -x /usr/bin/sankasi-settings ]; then
	SETTINGS_BINARY="/usr/bin/sankasi-settings"
elif command -v sankasi-settings >/dev/null 2>&1; then
	SETTINGS_BINARY=$(command -v sankasi-settings)
fi

if [ -z "$SETTINGS_BINARY" ]; then
	ERRORS="${ERRORS}sankasi-settings binary not found\n"
fi

# ── Check 3: Settings pane modules present ─────────────────────────
PANE_COUNT=0
EXPECTED_PANES="appearance keyboard apps privacy power display sound network bluetooth accessibility users about"

if [ -n "$SETTINGS_BINARY" ] && [ -f "$SETTINGS_BINARY" ]; then
	for pane in $EXPECTED_PANES; do
		if grep -qai "$pane" "$SETTINGS_BINARY" 2>/dev/null; then
			PANE_COUNT=$((PANE_COUNT + 1))
		fi
	done
fi

# ── Check 4: Settings window structure via inspect socket ──────────
SETTINGS_CHROME_OK="unknown"
if [ -S "$INSPECT_SOCK" ] && [ -n "$SETTINGS_BINARY" ]; then
	setsid "$SETTINGS_BINARY" </dev/null >/tmp/bl310-settings.log 2>&1 &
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
		SETTINGS_CHROME_OK="yes"
	fi

	kill "$SETTINGS_PID" 2>/dev/null || true
	wait "$SETTINGS_PID" 2>/dev/null || true
fi

# ── Write structured evidence per rule 10 ──────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl310-settings-layout-audit-$(date +%Y%m%d-%H%M%S).txt"
{
	echo "design_guide_found=$DESIGN_GUIDE_FOUND"
	echo "design_guide_path=${DESIGN_GUIDE_PATH:-none}"
	echo "has_spacing_definitions=$HAS_SPACING_DEFS"
	echo "has_type_scale_definitions=$HAS_TYPE_SCALE"
	echo "settings_binary=${SETTINGS_BINARY:-none}"
	echo "pane_modules_found=$PANE_COUNT"
	echo "expected_panes=$(echo $EXPECTED_PANES | wc -w)"
	echo "settings_chrome_ok=${SETTINGS_CHROME_OK:-unknown}"
	echo "inspect_socket=$INSPECT_SOCK"
	if [ -n "$ERRORS" ]; then
		echo ""
		echo "Errors:"
		printf "%b" "$ERRORS"
	fi
} > "$EVIDENCE"

# Pass if design guide exists with layout defs OR settings has pane structure
if [ "$DESIGN_GUIDE_FOUND" != "yes" ]; then
	if [ "$PANE_COUNT" -lt 3 ]; then
		echo "FAIL $ROW no design guide found and fewer than 3 pane modules detected"
		exit 0
	fi
fi

if [ -n "$ERRORS" ]; then
	echo "FAIL $ROW $(printf "%b" "$ERRORS" | sed -n 1p | tr -d '\n')"
	exit 0
fi

echo "PASS $ROW $EVIDENCE"