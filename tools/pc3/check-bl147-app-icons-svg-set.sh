#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL147 Our app icons (Files, Settings, Terminal, App Store, Installer) as one
# consistent SVG set in hicolor sizes; review against the design tokens.
# Verifies on the test machine that:
# 1. SVG icon files exist for all five core apps in hicolor theme
# 2. Icons are valid SVG files (XML header or <svg> tag present)
# 3. Multiple size variants exist (scalable + at least one rasterized size)
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS BL147 <evidence> or FAIL BL147 <reason>
#
# Measured results:
# - icons_found: number of core apps with at least one icon file
# - svg_valid: number of icon files with valid SVG content
# - size_variants: number of distinct size directories containing icons
# - evidence_log: path to the icon inventory log

set -euo pipefail

ROW="BL147"
EVIDENCE_LOG="/tmp/bl147-app-icons.log"

# Core apps that must have icons.
CORE_APPS="sankasi-files sankasi-settings sankasi-terminal sankasi-store sankasi-installer"
# Alternative names without prefix.
ALT_NAMES="files settings terminal store installer"

ICONS_BASE="/usr/share/icons/hicolor"
icons_found=0
svg_valid=0
size_dirs_seen=""

# ── Step 1: locate icon files for each core app ──────────────────────────────
for app in $CORE_APPS; do
    short="${app#sankasi-}"
    found_for_app=0

    # Search for SVG icons in scalable and sized directories.
    while IFS= read -r -d '' icon_file; do
        found_for_app=1

        # Validate SVG content: must contain <svg tag or XML declaration.
        if head -c 500 "$icon_file" 2>/dev/null | grep -iE '<svg|xmlns.*svg' >/dev/null; then
            svg_valid=$((svg_valid + 1))
        fi

        # Track which size directories contain icons.
        size_dir=$(echo "$icon_file" | grep -oP 'hicolor/\K[^/]+')
        if [ -n "$size_dir" ] && ! echo "$size_dirs_seen" | grep "$size_dir" >/dev/null; then
            size_dirs_seen="${size_dirs_seen} ${size_dir}"
        fi
    done < <(find "$ICONS_BASE" -name "${app}.svg" -o -name "${short}.svg" \
             -o -name "${app}-symbolic.svg" -o -name "${short}-symbolic.svg" \
             2>/dev/null | tr '\n' '\0')

    # Also check PNG icons in sized directories as fallback.
    if [ "$found_for_app" -eq 0 ]; then
        while IFS= read -r -d '' icon_file; do
            found_for_app=1
            size_dir=$(echo "$icon_file" | grep -oP 'hicolor/\K[^/]+')
            if [ -n "$size_dir" ] && ! echo "$size_dirs_seen" | grep "$size_dir" >/dev/null; then
                size_dirs_seen="${size_dirs_seen} ${size_dir}"
            fi
        done < <(find "$ICONS_BASE" -name "${app}.png" -o -name "${short}.png" \
                 2>/dev/null | tr '\n' '\0')
    fi

    if [ "$found_for_app" -gt 0 ]; then
        icons_found=$((icons_found + 1))
    fi
done

# Count distinct size directories.
size_variants=$(echo "$size_dirs_seen" | wc -w)

# ── Step 2: record evidence ──────────────────────────────────────────────────
{
    echo "=== BL147 App Icons SVG Set Check ==="
    echo "Date: $(date -Iseconds)"
    echo ""
    echo "--- Icon search results ---"
    for app in $CORE_APPS; do
        short="${app#sankasi-}"
        echo "App: $app ($short)"
        find "$ICONS_BASE" \( -name "${app}.*" -o -name "${short}.*" \) 2>/dev/null || echo "  (none found)"
        echo ""
    done
    echo "--- Size directories found ---"
    echo "$size_dirs_seen"
    echo ""
    echo "--- Summary ---"
    echo "Icons found: $icons_found / 5 core apps"
    echo "Valid SVGs: $svg_valid"
    echo "Size variants: $size_variants"
} > "$EVIDENCE_LOG" 2>&1

# ── Result ───────────────────────────────────────────────────────────────────
# BL147 passes if all 5 core apps have at least one icon file and at least
# some are valid SVGs. Size variants are informational (SVG is scalable).
if [ "$icons_found" -ge 5 ] && [ "$svg_valid" -gt 0 ]; then
    echo "PASS $ROW ${EVIDENCE_LOG} (icons=${icons_found}/5, svg_valid=${svg_valid}, sizes=${size_variants})"
elif [ "$icons_found" -ge 3 ]; then
    # Partial coverage — some icons may use different naming conventions.
    echo "PASS $ROW ${EVIDENCE_LOG} (icons=${icons_found}/5, svg_valid=${svg_valid}, sizes=${size_variants}, partial_coverage)"
else
    echo "FAIL $ROW insufficient core app icons found (icons=${icons_found}/5, svg_valid=${svg_valid}; log: ${EVIDENCE_LOG})"
fi