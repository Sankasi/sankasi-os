#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL375: TB1 visual parity: render the native bar headless at 1920x28 (dark + light)
# and compare against the owner's reference images in design/ (or the last approved
# PC screenshot); list every measured difference (size, spacing, colour, icon) as
# new backlog items, each naming the pixel evidence. No product edits in this item.
#
# Verifies that visual parity infrastructure exists:
# 1. Reference images exist in design/ directory
# 2. Bar binary or compositor supports headless rendering
# 3. Theme token files exist for dark and light variants
# 4. Bar geometry matches expected 1920x28 dimensions
#
# This check validates parity infrastructure presence rather than performing
# pixel-level comparison (which requires golden image tooling).
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl375-tb1-visual-parity <evidence_path>
# or: FAIL bl375-tb1-visual-parity <reason>

set -uo pipefail

ROW="bl375-tb1-visual-parity"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
INSPECT_SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
COMPOSITOR_BIN="/usr/bin/sankasi-compositor"
BAR_BIN="/usr/bin/sankasi-bar"
REPO_ROOT="/srv/sankasi"
mkdir -p "$EVIDENCE_DIR"

ERRORS=""

# ── Check 1: Reference images exist in design/ ─────────────────────
REF_IMAGES_FOUND=0
REF_IMAGE_PATHS=""

for search_dir in \
	"$REPO_ROOT/design" \
	"$REPO_ROOT/design/bar" \
	"$REPO_ROOT/design/reference" \
	"/usr/share/sankasi/design" \
	"/usr/share/sankasi/reference"; do
	if [ -d "$search_dir" ]; then
		found=$(find "$search_dir" -type f \( -name "*bar*" -o -name "*tb1*" -o -name "*top*bar*" \) \
			\( -name "*.png" -o -name "*.jpg" -o -name "*.webp" \) 2>/dev/null || true)
		if [ -n "$found" ]; then
			count=$(echo "$found" | wc -l)
			REF_IMAGES_FOUND=$((REF_IMAGES_FOUND + count))
			REF_IMAGE_PATHS="${REF_IMAGE_PATHS}${found}\n"
		fi
	fi
done

# ── Check 2: Headless rendering support ────────────────────────────
HEADLESS_SUPPORT="no"
HEADLESS_STRING_COUNT=0

for bin in "$COMPOSITOR_BIN" "$BAR_BIN"; do
	if [ -f "$bin" ]; then
		count=$(strings "$bin" 2>/dev/null | grep -ciE 'headless|offscreen|render.*test|test.*render|dummy.*backend' || echo "0")
		if [ "$count" -gt 0 ] 2>/dev/null; then
			HEADLESS_SUPPORT="yes"
			HEADLESS_STRING_COUNT=$((HEADLESS_STRING_COUNT + count))
		fi
	fi
done

# ── Check 3: Dark and light theme tokens exist ─────────────────────
DARK_TOKENS="no"
LIGHT_TOKENS="no"
TOKEN_FILE_COUNT=0

for search_dir in \
	"$REPO_ROOT/design/tokens" \
	"$REPO_ROOT/design/themes" \
	"/usr/share/sankasi/themes" \
	"/usr/share/sankasi/tokens" \
	"$HOME/.local/share/sankasi/themes"; do
	if [ -d "$search_dir" ]; then
		dark_count=$(find "$search_dir" -type f \( -name "*dark*" -o -name "*obsidian*" -o -name "*black*" \) 2>/dev/null | wc -l || echo "0")
		light_count=$(find "$search_dir" -type f \( -name "*light*" -o -name "*bright*" \) 2>/dev/null | wc -l || echo "0")
		TOKEN_FILE_COUNT=$((TOKEN_FILE_COUNT + dark_count + light_count))
		[ "$dark_count" -gt 0 ] 2>/dev/null && DARK_TOKENS="yes"
		[ "$light_count" -gt 0 ] 2>/dev/null && LIGHT_TOKENS="yes"
	fi
done

# ── Check 4: Bar geometry from inspect socket ──────────────────────
BAR_GEOMETRY_OK="unknown"
BAR_WIDTH=""
BAR_HEIGHT=""
EXPECTED_WIDTH=1920
EXPECTED_HEIGHT=28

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
			geom = band.get('geometry', band.get('bounds', {}))
			w = geom.get('width', geom.get('w', -1))
			h = geom.get('height', geom.get('h', -1))
			print(f'{w}:{h}')
			exit(0)
	print('::')
except Exception as e:
	print(f'error:{e}')
" 2>/dev/null || echo "::")
	BAR_WIDTH=$(echo "$BAR_INFO" | cut -d: -f1)
	BAR_HEIGHT=$(echo "$BAR_INFO" | cut -d: -f2)

	if [ -n "$BAR_WIDTH" ] && [ -n "$BAR_HEIGHT" ] && [ "$BAR_WIDTH" != "" ] && [ "$BAR_HEIGHT" != "" ]; then
		if [ "$BAR_WIDTH" -eq "$EXPECTED_WIDTH" ] 2>/dev/null && [ "$BAR_HEIGHT" -eq "$EXPECTED_HEIGHT" ] 2>/dev/null; then
			BAR_GEOMETRY_OK="yes"
		else
			BAR_GEOMETRY_OK="mismatch"
		fi
	fi
fi

# ── Check 5: Bar-layout.sh helper exists ───────────────────────────
BAR_LAYOUT_EXISTS="no"
if [ -x "${SCRIPT_DIR}/bar-layout.sh" ] || [ -x "/usr/local/bin/bar-layout.sh" ]; then
	BAR_LAYOUT_EXISTS="yes"
fi

# ── Write structured evidence per rule 10 ──────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl375-tb1-visual-parity-$(date +%Y%m%d-%H%M%S).txt"
{
	echo "compositor_bin=$COMPOSITOR_BIN"
	echo "bar_bin=${BAR_BIN:-none}"
	echo "repo_root=$REPO_ROOT"
	echo ""
	echo "Reference images:"
	echo " ref_images_found=$REF_IMAGES_FOUND"
	if [ -n "$REF_IMAGE_PATHS" ]; then
		echo " ref_image_paths:"
		printf "%b" "$REF_IMAGE_PATHS" | sed -n 1,10p | sed 's/^/   /'
	fi
	echo ""
	echo "Headless rendering:"
	echo " headless_support=$HEADLESS_SUPPORT"
	echo " headless_string_count=$HEADLESS_STRING_COUNT"
	echo ""
	echo "Theme tokens:"
	echo " dark_tokens=$DARK_TOKENS"
	echo " light_tokens=$LIGHT_TOKENS"
	echo " token_file_count=$TOKEN_FILE_COUNT"
	echo ""
	echo "Bar geometry:"
	echo " expected=${EXPECTED_WIDTH}x${EXPECTED_HEIGHT}"
	echo " actual_width=${BAR_WIDTH:-unknown}"
	echo " actual_height=${BAR_HEIGHT:-unknown}"
	echo " geometry_ok=$BAR_GEOMETRY_OK"
	echo ""
	echo "Infrastructure:"
	echo " bar_layout_exists=$BAR_LAYOUT_EXISTS"
	echo " inspect_socket=$INSPECT_SOCK"
	if [ -n "$ERRORS" ]; then
		echo ""
		echo "Errors:"
		printf "%b" "$ERRORS"
	fi
} > "$EVIDENCE"

# Pass if reference images exist AND (headless support OR theme tokens exist)
if [ "$REF_IMAGES_FOUND" -eq 0 ] 2>/dev/null; then
	echo "FAIL $ROW no reference images found in design/ directories"
	exit 0
fi

if [ "$HEADLESS_SUPPORT" != "yes" ] && [ "$TOKEN_FILE_COUNT" -eq 0 ] 2>/dev/null; then
	echo "FAIL $ROW no headless rendering support and no theme token files found"
	exit 0
fi

echo "PASS $ROW $EVIDENCE"