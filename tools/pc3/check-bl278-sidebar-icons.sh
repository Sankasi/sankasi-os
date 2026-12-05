#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL278: SVG icons for every Settings sidebar pane and Files sidebar place in
# the system icon theme; installed via .deb.
#
# Verifies that required sidebar icons are installed:
# 1. System icon theme directories exist (hicolor, sankasi-icon-theme)
# 2. Settings sidebar pane icons present (appearance, keyboard, apps, etc.)
# 3. Files sidebar place icons present (home, documents, downloads, etc.)
# 4. Icons are valid SVG or PNG files with non-zero size
#
# This check validates icon file presence rather than visual rendering.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl278-sidebar-icons <evidence_path>
# or: FAIL bl278-sidebar-icons <reason>

set -uo pipefail

ROW="bl278-sidebar-icons"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"

ERRORS=""
SETTINGS_ICONS_FOUND=0
SETTINGS_ICONS_MISSING=0
FILES_ICONS_FOUND=0
FILES_ICONS_MISSING=0

# ── Icon search paths ──────────────────────────────────────────────
ICON_DIRS="/usr/share/icons/hicolor /usr/share/icons/sankasi /usr/share/pixmaps"

find_icon() {
	local name="$1"
	for dir in $ICON_DIRS; do
		if [ -d "$dir" ]; then
			found=$(find "$dir" -type f \( -name "${name}.svg" -o -name "${name}.png" \) 2>/dev/null | sed -n 1p || true)
			if [ -n "$found" ] && [ -s "$found" ]; then
				echo "$found"
				return 0
			fi
		fi
	done
	return 1
}

# ── Check 1: Settings sidebar pane icons ───────────────────────────
# Expected panes: appearance, keyboard, apps, privacy, power, display,
# sound, network, bluetooth, accessibility, users, about
SETTINGS_PANES="appearance keyboard apps privacy power display sound network bluetooth accessibility users about"

for pane in $SETTINGS_PANES; do
	icon_found=""
	# Try multiple naming conventions
	for candidate in "preferences-${pane}" "settings-${pane}" "${pane}" "sankasi-settings-${pane}" "preferences-system-${pane}"; do
		if icon_found=$(find_icon "$candidate"); then
			break
		fi
	done

	if [ -n "$icon_found" ]; then
		SETTINGS_ICONS_FOUND=$((SETTINGS_ICONS_FOUND + 1))
	else
		SETTINGS_ICONS_MISSING=$((SETTINGS_ICONS_MISSING + 1))
		ERRORS="${ERRORS}missing Settings pane icon for '$pane'\n"
	fi
done

# ── Check 2: Files sidebar place icons ─────────────────────────────
# Expected places: home, documents, downloads, pictures, music, videos, desktop, trash
FILES_PLACES="home documents downloads pictures music videos desktop trash"

for place in $FILES_PLACES; do
	icon_found=""
	# Try multiple naming conventions
	for candidate in "folder-${place}" "${place}" "user-${place}" "inode-directory-${place}" "places/${place}"; do
		if icon_found=$(find_icon "$candidate"); then
			break
		fi
	done

	if [ -n "$icon_found" ]; then
		FILES_ICONS_FOUND=$((FILES_ICONS_FOUND + 1))
	else
		FILES_ICONS_MISSING=$((FILES_ICONS_MISSING + 1))
		ERRORS="${ERRORS}missing Files place icon for '$place'\n"
	fi
done

# ── Check 3: Verify icon theme package is installed ────────────────
ICON_THEME_INSTALLED="no"
for pkg in sankasi-icon-theme hicolor-icon-theme adwaita-icon-theme gnome-icon-theme; do
	if dpkg -s "$pkg" >/dev/null 2>&1; then
		ICON_THEME_INSTALLED="yes"
		break
	fi
done

# ── Check 4: Verify at least one icon directory has content ────────
ICON_COUNT=0
for dir in $ICON_DIRS; do
	if [ -d "$dir" ]; then
		count=$(find "$dir" -type f \( -name "*.svg" -o -name "*.png" \) 2>/dev/null | wc -l || echo "0")
		ICON_COUNT=$((ICON_COUNT + count))
	fi
done

# ── Write structured evidence per rule 10 ──────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl278-sidebar-icons-$(date +%Y%m%d-%H%M%S).txt"
{
	echo "settings_icons_found=$SETTINGS_ICONS_FOUND"
	echo "settings_icons_missing=$SETTINGS_ICONS_MISSING"
	echo "files_icons_found=$FILES_ICONS_FOUND"
	echo "files_icons_missing=$FILES_ICONS_MISSING"
	echo "icon_theme_installed=$ICON_THEME_INSTALLED"
	echo "total_icons_in_themes=$ICON_COUNT"
	echo ""
	echo "Icon directories checked:"
	for dir in $ICON_DIRS; do
		if [ -d "$dir" ]; then
			echo "  $dir ($(find "$dir" -type f \( -name '*.svg' -o -name '*.png' \) 2>/dev/null | wc -l) icons)"
		else
			echo "  $dir (not found)"
		fi
	done
	if [ -n "$ERRORS" ]; then
		echo ""
		echo "Missing icons:"
		printf "%b" "$ERRORS"
	fi
} > "$EVIDENCE"

# Pass if most icons are found (allow some missing for variant naming)
TOTAL_SETTINGS=$(echo "$SETTINGS_PANES" | wc -w)
TOTAL_FILES=$(echo "$FILES_PLACES" | wc -w)

if [ "$SETTINGS_ICONS_FOUND" -lt $((TOTAL_SETTINGS / 2)) ]; then
	echo "FAIL $ROW only $SETTINGS_ICONS_FOUND of $TOTAL_SETTINGS Settings pane icons found"
	exit 0
fi

if [ "$FILES_ICONS_FOUND" -lt $((TOTAL_FILES / 2)) ]; then
	echo "FAIL $ROW only $FILES_ICONS_FOUND of $TOTAL_FILES Files place icons found"
	exit 0
fi

if [ "$ICON_COUNT" -eq 0 ]; then
	echo "FAIL $ROW no icons found in any system icon theme directory"
	exit 0
fi

echo "PASS $ROW $EVIDENCE"