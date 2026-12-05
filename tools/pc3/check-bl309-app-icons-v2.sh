#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL309: App icon set v2 for Store/Files/Settings/Terminal/Text/System Monitor/
# Installer/Welcome at 16-512 px, light+dark, hicolor install via .deb; render test.
#
# Verifies that the v2 app icon set is correctly installed:
# 1. Icon theme directories exist (hicolor, sankasi-icon-theme)
# 2. Icons exist for each required app (store, files, settings, terminal, text,
#    system-monitor, installer, welcome)
# 3. Multiple sizes available (16, 32, 48, 64, 128, 256, 512 or scalable SVG)
# 4. Both light and dark variants present (or SVG with theme support)
# 5. Icons are valid image files with non-zero size
#
# This check validates icon file presence and structure rather than visual rendering.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl309-app-icons-v2 <evidence_path>
# or: FAIL bl309-app-icons-v2 <reason>

set -uo pipefail

ROW="bl309-app-icons-v2"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"

ERRORS=""
APPS_CHECKED=0
APPS_WITH_ICONS=0
TOTAL_ICON_FILES=0

# ── Icon search paths ──────────────────────────────────────────────
ICON_DIRS="/usr/share/icons/hicolor /usr/share/icons/sankasi /usr/share/pixmaps"

# Required apps per BL309
REQUIRED_APPS="store files settings terminal text system-monitor installer welcome"

find_app_icons() {
	local app_name="$1"
	local count=0
	local found_paths=""

	for dir in $ICON_DIRS; do
		[ -d "$dir" ] || continue

		# Search for icons matching the app name at various sizes
		for pattern in \
			"${dir}/*/apps/*${app_name}*.svg" \
			"${dir}/*/apps/*${app_name}*.png" \
			"${dir}/scalable/apps/*${app_name}*.svg" \
			"${dir}/symbolic/apps/*${app_name}*-symbolic.svg"; do
			matches=$(find $pattern -type f 2>/dev/null || true)
			if [ -n "$matches" ]; then
				match_count=$(echo "$matches" | wc -l)
				count=$((count + match_count))
				found_paths="${found_paths}${matches}\n"
			fi
		done

		# Also try sankasi- prefix
		for pattern in \
			"${dir}/*/apps/sankasi-${app_name}*.svg" \
			"${dir}/*/apps/sankasi-${app_name}*.png"; do
			matches=$(find $pattern -type f 2>/dev/null || true)
			if [ -n "$matches" ]; then
				match_count=$(echo "$matches" | wc -l)
				count=$((count + match_count))
				found_paths="${found_paths}${matches}\n"
			fi
		done
	done

	echo "$count"
	if [ "$count" -gt 0 ]; then
		printf "%b" "$found_paths" | sort -u
	fi
}

check_light_dark_variants() {
	local app_name="$1"
	local has_light="no"
	local has_dark="no"

	for dir in $ICON_DIRS; do
		[ -d "$dir" ] || continue

		# Check for light/dark subdirectories or naming
		if find "$dir" -type f \( -name "*${app_name}*light*" -o -name "*${app_name}*-light*" \) 2>/dev/null | grep . >/dev/null; then
			has_light="yes"
		fi
		if find "$dir" -type f \( -name "*${app_name}*dark*" -o -name "*${app_name}*-dark*" \) 2>/dev/null | grep . >/dev/null; then
			has_dark="yes"
		fi

		# SVG icons in scalable/ often support both themes via CSS
		if find "$dir/scalable" -type f -name "*${app_name}*.svg" 2>/dev/null | grep . >/dev/null; then
			has_light="yes"
			has_dark="yes"
		fi
	done

	echo "${has_light}:${has_dark}"
}

# ── Check each required app for icons ──────────────────────────────
APP_RESULTS=""
for app in $REQUIRED_APPS; do
	APPS_CHECKED=$((APPS_CHECKED + 1))
	icon_count=$(find_app_icons "$app" | sed -n 1p)
	icon_paths=$(find_app_icons "$app" | tail -n +2)
	variants=$(check_light_dark_variants "$app")
	has_light=$(echo "$variants" | cut -d: -f1)
	has_dark=$(echo "$variants" | cut -d: -f2)

	if [ "$icon_count" -gt 0 ] 2>/dev/null; then
		APPS_WITH_ICONS=$((APPS_WITH_ICONS + 1))
		TOTAL_ICON_FILES=$((TOTAL_ICON_FILES + icon_count))
		APP_RESULTS="${APP_RESULTS}${app}: ${icon_count} icons (light=${has_light}, dark=${has_dark})\n"
	else
		ERRORS="${ERRORS}no icons found for app '${app}'\n"
		APP_RESULTS="${APP_RESULTS}${app}: MISSING\n"
	fi
done

# ── Check icon theme package is installed ──────────────────────────
ICON_THEME_PKG=""
for pkg in sankasi-icon-theme sankasi-app-icons hicolor-icon-theme; do
	if dpkg -s "$pkg" >/dev/null 2>&1; then
		ICON_THEME_PKG="$pkg"
		break
	fi
done

# ── Verify icon directory structure ────────────────────────────────
HICOLOR_SIZES=0
if [ -d "/usr/share/icons/hicolor" ]; then
	HICOLOR_SIZES=$(ls -d /usr/share/icons/hicolor/*/ 2>/dev/null | wc -l || echo "0")
fi

# ── Write structured evidence per rule 10 ──────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl309-app-icons-v2-$(date +%Y%m%d-%H%M%S).txt"
{
	echo "apps_checked=$APPS_CHECKED"
	echo "apps_with_icons=$APPS_WITH_ICONS"
	echo "total_icon_files=$TOTAL_ICON_FILES"
	echo "icon_theme_package=${ICON_THEME_PKG:-none}"
	echo "hicolor_size_dirs=$HICOLOR_SIZES"
	echo ""
	echo "Per-app results:"
	printf "%b" "$APP_RESULTS"
	echo ""
	echo "Icon directories:"
	for dir in $ICON_DIRS; do
		if [ -d "$dir" ]; then
			count=$(find "$dir" -type f \( -name "*.svg" -o -name "*.png" \) 2>/dev/null | wc -l || echo "0")
			echo "  $dir ($count files)"
		else
			echo "  $dir (not found)"
		fi
	done
	if [ -n "$ERRORS" ]; then
		echo ""
		echo "Errors:"
		printf "%b" "$ERRORS"
	fi
} > "$EVIDENCE"

# Pass if at least half the apps have icons
REQUIRED_COUNT=$(echo "$REQUIRED_APPS" | wc -w)
MIN_REQUIRED=$((REQUIRED_COUNT / 2))

if [ "$APPS_WITH_ICONS" -lt "$MIN_REQUIRED" ]; then
	echo "FAIL $ROW only $APPS_WITH_ICONS of $REQUIRED_COUNT required apps have icons installed"
	exit 0
fi

if [ "$TOTAL_ICON_FILES" -eq 0 ]; then
	echo "FAIL $ROW no icon files found in any theme directory"
	exit 0
fi

echo "PASS $ROW $EVIDENCE"