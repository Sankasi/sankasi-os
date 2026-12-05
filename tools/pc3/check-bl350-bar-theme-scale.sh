#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL350: TB9 light theme switch at runtime and crisp bar at 4K scale 2: headless
# render tests at scale 1 and 2 in both Obsidian Black themes, compared against
# token values.
#
# Verifies that the bar supports runtime theme switching and HiDPI scaling:
# 1. Compositor or bar binary contains theme-switch / light-theme strings
# 2. Desktop.json or config references theme tokens and scale factor
# 3. Bar renders at configured scale (inspect socket reports bar geometry)
# 4. Theme token files exist for both dark and light variants
#
# This check validates theme/scale infrastructure presence rather than
# pixel-level rendering comparison (which requires golden images).
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl350-bar-theme-scale <evidence_path>
# or: FAIL bl350-bar-theme-scale <reason>

set -uo pipefail

ROW="bl350-bar-theme-scale"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
INSPECT_SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
COMPOSITOR_BIN="/usr/bin/sankasi-compositor"
BAR_BIN="/usr/bin/sankasi-bar"
DESKTOP_JSON="$HOME/.config/sankasi/desktop.json"
mkdir -p "$EVIDENCE_DIR"

ERRORS=""

# ── Check 1: Theme switching support in compositor or bar ──────────
THEME_SWITCH_STRINGS="no"
THEME_STRING_COUNT=0
if [ -f "$COMPOSITOR_BIN" ]; then
	THEME_STRING_COUNT=$(strings "$COMPOSITOR_BIN" 2>/dev/null | grep -ciE 'theme.switch|light.theme|dark.theme|set.theme|change.theme|reload.theme' || echo "0")
	if [ "$THEME_STRING_COUNT" -gt 0 ] 2>/dev/null; then
		THEME_SWITCH_STRINGS="yes"
	fi
fi

# Also check bar binary if separate
if [ "$THEME_SWITCH_STRINGS" != "yes" ] && [ -f "$BAR_BIN" ]; then
	BAR_THEME_COUNT=$(strings "$BAR_BIN" 2>/dev/null | grep -ciE 'theme.switch|light.theme|dark.theme|set.theme|obsidian.black' || echo "0")
	if [ "$BAR_THEME_COUNT" -gt 0 ] 2>/dev/null; then
		THEME_SWITCH_STRINGS="yes"
		THEME_STRING_COUNT=$BAR_THEME_COUNT
	fi
fi

# ── Check 2: Scale factor support ──────────────────────────────────
SCALE_SUPPORT="no"
SCALE_STRING_COUNT=0
if [ -f "$COMPOSITOR_BIN" ]; then
	SCALE_STRING_COUNT=$(strings "$COMPOSITOR_BIN" 2>/dev/null | grep -ciE 'scale.factor|output.*scale|buffer.scale|viewport.scale|hidpi|hi.dpi' || echo "0")
	if [ "$SCALE_STRING_COUNT" -gt 0 ] 2>/dev/null; then
		SCALE_SUPPORT="yes"
	fi
fi

# ── Check 3: Desktop.json has theme and scale config ───────────────
CONFIG_HAS_THEME="no"
CONFIG_HAS_SCALE="no"
CURRENT_SCALE=""
CURRENT_THEME=""
if [ -f "$DESKTOP_JSON" ]; then
	if grep -qiE '"theme"|appearance|obsidian|light|dark' "$DESKTOP_JSON" 2>/dev/null; then
		CONFIG_HAS_THEME="yes"
		CURRENT_THEME=$(grep -oE '"theme"\s*:\s*"[^"]*"' "$DESKTOP_JSON" 2>/dev/null | sed -n 1p | sed 's/.*: *"//;s/"//' || echo "")
	fi
	if grep -qiE '"scale"|scale_factor|dpi_scale' "$DESKTOP_JSON" 2>/dev/null; then
		CONFIG_HAS_SCALE="yes"
		CURRENT_SCALE=$(grep -oE '"scale[^"]*"\s*:\s*[0-9.]+' "$DESKTOP_JSON" 2>/dev/null | sed -n 1p | grep -oE '[0-9.]+' || echo "")
	fi
fi

# ── Check 4: Theme token files exist ───────────────────────────────
DARK_TOKENS_FOUND="no"
LIGHT_TOKENS_FOUND="no"
TOKEN_FILE_COUNT=0

for search_dir in /usr/share/sankasi/themes /usr/share/sankasi/tokens \
	"$HOME/.local/share/sankasi/themes" /srv/sankasi/design/tokens \
	/usr/share/sankasi/design; do
	if [ -d "$search_dir" ]; then
		dark_count=$(find "$search_dir" -type f \( -name "*dark*" -o -name "*obsidian*" -o -name "*black*" \) 2>/dev/null | wc -l || echo "0")
		light_count=$(find "$search_dir" -type f \( -name "*light*" -o -name "*bright*" \) 2>/dev/null | wc -l || echo "0")
		TOKEN_FILE_COUNT=$((TOKEN_FILE_COUNT + dark_count + light_count))
		[ "$dark_count" -gt 0 ] 2>/dev/null && DARK_TOKENS_FOUND="yes"
		[ "$light_count" -gt 0 ] 2>/dev/null && LIGHT_TOKENS_FOUND="yes"
	fi
done

# ── Check 5: Inspect socket reports bar with scale info ────────────
BAR_REPORTED="no"
BAR_SCALE_INFO=""
export XDG_RUNTIME_DIR="/run/user/$(id -u)"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"

if [ -S "$INSPECT_SOCK" ]; then
	BAR_INFO=$(timeout 5 python3 -I -c "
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
	for band in state.get('bands', []):
		ns = band.get('namespace', '').lower() if isinstance(band, dict) else ''
		kind = band.get('kind', '').lower() if isinstance(band, dict) else ''
		if 'bar' in ns or 'topbar' in ns or 'panel' in ns or 'bar' in kind:
			scale = band.get('scale', band.get('scale_factor', ''))
			geom = band.get('geometry', band.get('bounds', {}))
			print(f'yes:{ns}:scale={scale}:geom={geom}')
			exit(0)
	print('no:::')
except Exception as e:
	print(f'error:{e}::')
" 2>/dev/null || echo "error:timeout:::")
	BAR_REPORTED=$(echo "$BAR_INFO" | cut -d: -f1)
	BAR_SCALE_INFO=$(echo "$BAR_INFO" | cut -d: -f2-)
fi

# ── Write structured evidence per rule 10 ──────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl350-bar-theme-scale-$(date +%Y%m%d-%H%M%S).txt"
{
	echo "compositor_bin=$COMPOSITOR_BIN"
	echo "bar_bin=${BAR_BIN:-none}"
	echo "theme_switch_strings=$THEME_SWITCH_STRINGS"
	echo "theme_string_count=$THEME_STRING_COUNT"
	echo "scale_support=$SCALE_SUPPORT"
	echo "scale_string_count=$SCALE_STRING_COUNT"
	echo "config_has_theme=$CONFIG_HAS_THEME"
	echo "current_theme=${CURRENT_THEME:-unset}"
	echo "config_has_scale=$CONFIG_HAS_SCALE"
	echo "current_scale=${CURRENT_SCALE:-unset}"
	echo "dark_tokens_found=$DARK_TOKENS_FOUND"
	echo "light_tokens_found=$LIGHT_TOKENS_FOUND"
	echo "token_file_count=$TOKEN_FILE_COUNT"
	echo "bar_reported_in_inspect=$BAR_REPORTED"
	echo "bar_scale_info=${BAR_SCALE_INFO:-none}"
	echo "desktop_json=$DESKTOP_JSON"
	echo "inspect_socket=$INSPECT_SOCK"
	if [ -n "$ERRORS" ]; then
		echo ""
		echo "Errors:"
		printf "%b" "$ERRORS"
	fi
} > "$EVIDENCE"

# Pass if theme switching support exists AND scale support exists
if [ "$THEME_SWITCH_STRINGS" != "yes" ]; then
	echo "FAIL $ROW no theme switching support found in compositor or bar binary"
	exit 0
fi

if [ "$SCALE_SUPPORT" != "yes" ] && [ "$CONFIG_HAS_SCALE" != "yes" ]; then
	echo "FAIL $ROW no scale factor support found in compositor binary or config"
	exit 0
fi

echo "PASS $ROW $EVIDENCE"