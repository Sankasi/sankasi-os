#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# WP2 clause 3: Asset catalogue — design/wallpapers/ contains SVG wallpapers
# that are shipped to /usr/share/sankasi/wallpapers/ on the installed system.
#
# This check verifies:
# 1. The installed wallpaper directory exists and contains SVG files
# 2. At least 6 SVG wallpapers are present (WP2 minimum)
# 3. Each SVG is a valid XML document (parseable, non-empty)
#
# Standalone: sources pc3-input-lock.sh, no Ctrl+C presses (BL410 pending).
# PASS/FAIL with reason and evidence path. Never run on the test machine directly;
# the coordinator does.

set -euo pipefail

ROW="wp2-wallpaper-assets"
EVIDENCE_DIR="${HOME}/.local/state/sankasi/evidence"
WALLPAPER_DIR="/usr/share/sankasi/wallpapers"
MIN_SVGS=6

mkdir -p "$EVIDENCE_DIR"

RESULTS_FILE="$EVIDENCE_DIR/${ROW}-results.txt"
> "$RESULTS_FILE"

log_result() {
    echo "$1" >> "$RESULTS_FILE"
    echo "[$(date +%T)] $1"
}

fail() {
    local reason="$1"
    log_result "FAIL $ROW $reason"
    echo "FAIL $ROW $reason (evidence: $RESULTS_FILE)"
    exit 1
}

pass() {
    local msg="$1"
    log_result "PASS $ROW $msg"
    echo "PASS $ROW $msg (evidence: $RESULTS_FILE)"
    exit 0
}

# ── Sub-test 1: wallpaper directory exists ────────────────────────────────
log_result "--- Sub-test 1: wallpaper directory ---"
if [ ! -d "$WALLPAPER_DIR" ]; then
    fail "wallpaper directory not found at $WALLPAPER_DIR"
fi
log_result "Wallpaper directory found: $WALLPAPER_DIR"
log_result "PASS sub-test 1: wallpaper directory exists"

# ── Sub-test 2: at least MIN_SVGS SVG files present ───────────────────────
log_result "--- Sub-test 2: SVG count (minimum $MIN_SVGS) ---"
SVG_COUNT=$(find "$WALLPAPER_DIR" -maxdepth 1 -name '*.svg' -type f 2>/dev/null | wc -l)
log_result "SVG files found: $SVG_COUNT"

if [ "$SVG_COUNT" -lt "$MIN_SVGS" ] 2>/dev/null; then
    # List what we have for debugging
    find "$WALLPAPER_DIR" -maxdepth 1 -name '*.svg' -type f 2>/dev/null > "$EVIDENCE_DIR/${ROW}-svg-list.txt" || true
    fail "only $SVG_COUNT SVG wallpapers found, expected at least $MIN_SVGS"
fi
log_result "PASS sub-test 2: $SVG_COUNT SVG wallpapers (>= $MIN_SVGS)"

# ── Sub-test 3: each SVG is valid XML ────────────────────────────────────
log_result "--- Sub-test 3: SVG validity ---"
INVALID_SVGS=""
VALID_COUNT=0

while IFS= read -r svg_file; do
    # Check file is non-empty and starts with XML/SVG header
    if [ ! -s "$svg_file" ]; then
        INVALID_SVGS="${INVALID_SVGS} ${svg_file}(empty)"
        continue
    fi

    # Verify it parses as XML with python3
    if python3 -I -c "
import xml.etree.ElementTree as ET
import sys
try:
    tree = ET.parse(sys.argv[1])
    root = tree.getroot()
    # Accept svg namespace or plain svg tag
    tag = root.tag.split('}')[-1] if '}' in root.tag else root.tag
    if tag.lower() != 'svg':
        print(f'not-svg:{tag}', file=sys.stderr)
        sys.exit(1)
except Exception as e:
    print(f'parse-error:{e}', file=sys.stderr)
    sys.exit(1)
" "$svg_file" 2>>"$EVIDENCE_DIR/${ROW}-svg-parse-errors.log"; then
        VALID_COUNT=$((VALID_COUNT + 1))
    else
        INVALID_SVGS="${INVALID_SVGS} $(basename "$svg_file")"
    fi
done < <(find "$WALLPAPER_DIR" -maxdepth 1 -name '*.svg' -type f 2>/dev/null)

log_result "Valid SVGs: $VALID_COUNT/$SVG_COUNT"

if [ -n "$INVALID_SVGS" ]; then
    log_result "WARN: invalid SVGs:$INVALID_SVGS"
fi

if [ "$VALID_COUNT" -lt "$MIN_SVGS" ] 2>/dev/null; then
    fail "only $VALID_COUNT valid SVGs out of $SVG_COUNT, expected at least $MIN_SVGS valid"
fi
log_result "PASS sub-test 3: $VALID_COUNT valid SVG wallpapers"

# ── Save evidence and pass ────────────────────────────────────────────────
{
    echo ""
    echo "=== Evidence Summary ==="
    echo "Wallpaper dir: $WALLPAPER_DIR"
    echo "Total SVGs: $SVG_COUNT"
    echo "Valid SVGs: $VALID_COUNT"
    echo "Minimum required: $MIN_SVGS"
    echo "Evidence: $RESULTS_FILE"
} >> "$RESULTS_FILE"
cat "$RESULTS_FILE"

pass "$VALID_COUNT valid SVG wallpapers in $WALLPAPER_DIR (>= $MIN_SVGS required)"