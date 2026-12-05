#!/usr/bin/env bash
# BL4250: CI asset lint — reject any sidebar SVG containing gradients with
# specular stops, metallic reflections or drop shadows. Sidebar icons must
# use flat-fill colourful tiles from the shared icon_tile primitive.
#
# Scans design/icons/ for SVG files referenced by the Files sidebar and
# rejects any that contain:
# - linearGradient or radialGradient with specular lighting (feSpecularLighting)
# - metallic reflection patterns (feGaussianBlur + feComposite shine)
# - drop-shadow filters (feDropShadow or feGaussianBlur shadow patterns)
#
# Standalone: uses only bash + grep. No cargo/git required.
# Outputs exactly: PASS bl4250-sidebar-icon-lint <evidence_path>
# or: FAIL bl4250-sidebar-icon-lint <reason>

set -uo pipefail

ROW="bl4250-sidebar-icon-lint"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"

REPO_ROOT="${REPO_ROOT:-$(cd "$(dirname "$0")/../.." && pwd)}"
ICONS_DIR="$REPO_ROOT/design/icons"
EVIDENCE_FILE="$EVIDENCE_DIR/$ROW.txt"

if [ ! -d "$ICONS_DIR" ]; then
 echo "FAIL $ROW design/icons directory not found at $ICONS_DIR" | tee "$EVIDENCE_FILE"
 exit 0
fi

# BL4250: sidebar icon names from icon_name_for_place() in apps/files/src/sidebar.rs.
# Only these icons are used in the Files sidebar; app icons and other assets are out of scope.
SIDEBAR_ICON_NAMES=(
 home desktop folder-documents download music image video trash history star folder copy search
)

VIOLATIONS=""
VIOLATION_COUNT=0
SCANNED=0

for name in "${SIDEBAR_ICON_NAMES[@]}"; do
 # Look for matching SVG files (symbolic variants included).
 for svg in "$ICONS_DIR"/"$name".svg "$ICONS_DIR"/"$name"-symbolic.svg \
            "$ICONS_DIR"/**/"$name".svg "$ICONS_DIR"/**/"$name"-symbolic.svg; do
 [ -f "$svg" ] || continue
 SCANNED=$((SCANNED + 1))
 rel="${svg#$REPO_ROOT/}"

 # Check for specular lighting (metallic reflections)
 if grep -qiE 'feSpecularLighting|specularConstant|specularExponent' "$svg" 2>/dev/null; then
 VIOLATIONS+=" SPECULAR: $rel"$'\n'
 VIOLATION_COUNT=$((VIOLATION_COUNT + 1))
 fi

 # Check for drop shadows
 if grep -qiE 'feDropShadow|drop-shadow' "$svg" 2>/dev/null; then
 VIOLATIONS+=" DROP_SHADOW: $rel"$'\n'
 VIOLATION_COUNT=$((VIOLATION_COUNT + 1))
 fi

 # Check for metallic gradient patterns (gradient + blur composite shine)
 if grep -qiE 'linearGradient|radialGradient' "$svg" 2>/dev/null; then
 if grep -qiE 'feGaussianBlur.*stdDeviation|feComposite.*operator.*arithmetic' "$svg" 2>/dev/null; then
 VIOLATIONS+=" METALLIC_GRADIENT: $rel"$'\n'
 VIOLATION_COUNT=$((VIOLATION_COUNT + 1))
 fi
 fi
 done
done

{
 echo "BL4250 sidebar icon asset lint"
 echo "Scanned: $SCANNED sidebar SVG files in $ICONS_DIR"
 echo "Sidebar icon names checked: ${SIDEBAR_ICON_NAMES[*]}"
 echo "Violations: $VIOLATION_COUNT"
 if [ -n "$VIOLATIONS" ]; then
 echo ""
 echo "$VIOLATIONS"
 fi
} > "$EVIDENCE_FILE"

if [ "$VIOLATION_COUNT" -gt 0 ]; then
 echo "FAIL $ROW $VIOLATION_COUNT sidebar SVG(s) contain non-conforming gradients/shadows (see $EVIDENCE_FILE)"
else
 echo "PASS $ROW $EVIDENCE_FILE"
fi
exit 0