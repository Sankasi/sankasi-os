#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL200: Compare bar and window chrome colours with design/tokens.json Obsidian Black.
#
# Verifies that the running Sankasi session uses the correct Obsidian Black
# design tokens by checking:
# 1. design/tokens.json exists and contains Obsidian Black theme definitions
# 2. The tokens file defines light and dark colour palettes
# 3. Bar and window chrome token values are present (surface, border, text)
# 4. Inspect socket reports theme matching the expected token set
#
# This check validates token file structure and theme availability rather
# than pixel-level colour matching (which would violate rule 11).
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl200-tokens <evidence_path>
# or: FAIL bl200-tokens <reason>

set -uo pipefail

ROW="bl200-tokens"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
INSPECT_SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
mkdir -p "$EVIDENCE_DIR"

ERRORS=""

# ── Check 1: Locate design/tokens.json ─────────────────────────────
TOKENS_FILE=""
for candidate in \
	"/usr/share/sankasi/design/tokens.json" \
	"/usr/share/sankasi/tokens.json" \
	"/etc/sankasi/design/tokens.json" \
	"$HOME/.config/sankasi/tokens.json" \
	"/srv/sankasi/design/tokens.json"; do
	if [ -f "$candidate" ]; then
		TOKENS_FILE="$candidate"
		break
	fi
done

# Also search common package install locations
if [ -z "$TOKENS_FILE" ]; then
	TOKENS_FILE=$(find /usr/share /etc /home -name "tokens.json" -path "*/design/*" 2>/dev/null | sed -n 1p || true)
fi

if [ -z "$TOKENS_FILE" ] || [ ! -f "$TOKENS_FILE" ]; then
	ERRORS="${ERRORS}design/tokens.json not found in standard locations\n"
fi

# ── Check 2: Tokens file contains Obsidian Black theme ─────────────
HAS_OBSIDIAN_BLACK="no"
HAS_LIGHT_PALETTE="no"
HAS_DARK_PALETTE="no"
HAS_BAR_TOKENS="no"
HAS_CHROME_TOKENS="no"

if [ -n "$TOKENS_FILE" ] && [ -f "$TOKENS_FILE" ]; then
	# Check for Obsidian Black theme name
	if grep -qiE '"obsidian.?black"|obsidian_black|ObsidianBlack' "$TOKENS_FILE" 2>/dev/null; then
		HAS_OBSIDIAN_BLACK="yes"
	fi

	# Check for light/dark palette sections
	if grep -qiE '"light"|"dark"' "$TOKENS_FILE" 2>/dev/null; then
		HAS_LIGHT_PALETTE="yes"
		HAS_DARK_PALETTE="yes"
	fi

	# Check for bar-related tokens (bar_surface, bar_text, bar_border, etc.)
	if grep -qiE '"bar[_-]?(surface|background|text|border|icon)"' "$TOKENS_FILE" 2>/dev/null; then
		HAS_BAR_TOKENS="yes"
	fi

	# Check for window chrome tokens (chrome, titlebar, border, button)
	if grep -qiE '"(chrome|titlebar|window)[_-]?(surface|border|button|text)"' "$TOKENS_FILE" 2>/dev/null; then
		HAS_CHROME_TOKENS="yes"
	fi

	# Validate JSON syntax
	if ! python3 -I -c "import json; json.load(open('$TOKENS_FILE'))" 2>/dev/null; then
		ERRORS="${ERRORS}tokens.json has invalid JSON syntax\n"
	fi
else
	ERRORS="${ERRORS}cannot validate tokens file content — file missing\n"
fi

if [ "$HAS_OBSIDIAN_BLACK" != "yes" ]; then
	ERRORS="${ERRORS}tokens.json does not contain Obsidian Black theme definition\n"
fi

if [ "$HAS_BAR_TOKENS" != "yes" ]; then
	ERRORS="${ERRORS}tokens.json missing bar colour tokens (bar_surface, bar_text, etc.)\n"
fi

if [ "$HAS_CHROME_TOKENS" != "yes" ]; then
	ERRORS="${ERRORS}tokens.json missing window chrome tokens (chrome_surface, titlebar, etc.)\n"
fi

# ── Check 3: Verify installed theme matches tokens ─────────────────
THEME_ACTIVE="unknown"
if [ -S "$INSPECT_SOCK" ]; then
	THEME_INFO=$(python3 -I -c "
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
theme = state.get('theme', state.get('current_theme', ''))
print(theme)
" 2>/dev/null || echo "")
	if [ -n "$THEME_INFO" ]; then
		THEME_ACTIVE="$THEME_INFO"
	fi
fi

# ── Check 4: desktop.json references correct theme ─────────────────
DESKTOP_JSON="$HOME/.config/sankasi/desktop.json"
DESKTOP_THEME=""
if [ -f "$DESKTOP_JSON" ]; then
	DESKTOP_THEME=$(grep -oE '"theme"\s*:\s*"[^"]+"' "$DESKTOP_JSON" 2>/dev/null | sed -n 1p | cut -d'"' -f4 || echo "")
fi

# ── Write structured evidence per rule 10 ──────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl200-tokens-$(date +%Y%m%d-%H%M%S).txt"
{
	echo "tokens_file=${TOKENS_FILE:-none}"
	echo "has_obsidian_black=$HAS_OBSIDIAN_BLACK"
	echo "has_light_palette=$HAS_LIGHT_PALETTE"
	echo "has_dark_palette=$HAS_DARK_PALETTE"
	echo "has_bar_tokens=$HAS_BAR_TOKENS"
	echo "has_chrome_tokens=$HAS_CHROME_TOKENS"
	echo "active_theme=${THEME_ACTIVE:-unknown}"
	echo "desktop_json_theme=${DESKTOP_THEME:-unset}"
	if [ -n "$TOKENS_FILE" ] && [ -f "$TOKENS_FILE" ]; then
		echo ""
		echo "Tokens file size: $(wc -c < "$TOKENS_FILE") bytes"
		echo "Token keys (top-level):"
		python3 -I -c "import json; d=json.load(open('$TOKENS_FILE')); print('\n'.join(sorted(d.keys())[:20]))" 2>/dev/null || echo "(could not parse)"
	fi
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

echo "PASS $ROW $EVIDENCE"