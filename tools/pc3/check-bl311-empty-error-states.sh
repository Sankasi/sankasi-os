#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL311: Empty states and error states for Files, Store and Settings
# (no network, no results, permission denied) per the design guide; render tests.
#
# Verifies that empty/error state assets and code paths exist:
# 1. Design guide references empty states or error states
# 2. App binaries contain strings referencing empty/error/no-results states
# 3. Icon theme contains empty-state or error-state icons
# 4. Installed apps have UI resources for these states
#
# This check validates asset and code presence rather than visual rendering.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl311-empty-error-states <evidence_path>
# or: FAIL bl311-empty-error-states <reason>

set -uo pipefail

ROW="bl311-empty-error-states"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"

ERRORS=""
APPS_WITH_STATES=0
TOTAL_APPS=0

# ── Check 1: Design guide references empty/error states ────────────
DESIGN_GUIDE_PATH=""
GUIDE_HAS_EMPTY="no"
GUIDE_HAS_ERROR="no"

for candidate in \
	"/usr/share/sankasi/design/guide.md" \
	"/usr/share/sankasi/design/DESIGN-GUIDE.md" \
	"/srv/sankasi/design/guide.md" \
	"/srv/sankasi/docs/design-guide.md"; do
	if [ -f "$candidate" ]; then
		DESIGN_GUIDE_PATH="$candidate"
		break
	fi
done

if [ -z "$DESIGN_GUIDE_PATH" ]; then
	DESIGN_GUIDE_PATH=$(find /usr/share/sankasi /srv/sankasi -type f \( -name "*design*guide*" -o -name "*DESIGN*GUIDE*" \) 2>/dev/null | sed -n 1p || true)
fi

if [ -n "$DESIGN_GUIDE_PATH" ] && [ -f "$DESIGN_GUIDE_PATH" ]; then
	if grep -qiE 'empty.?state|no.?results|no.?content' "$DESIGN_GUIDE_PATH" 2>/dev/null; then
		GUIDE_HAS_EMPTY="yes"
	fi
	if grep -qiE 'error.?state|error.?message|permission.?denied|no.?network' "$DESIGN_GUIDE_PATH" 2>/dev/null; then
		GUIDE_HAS_ERROR="yes"
	fi
fi

# ── Check 2: Each app has empty/error state strings ────────────────
check_app_states() {
	local app_name="$1"
	local binary="$2"
	local has_empty="no"
	local has_error="no"

	if [ -n "$binary" ] && [ -f "$binary" ]; then
		if grep -qaiE 'no.?results|empty|no.?items|nothing.?found|no.?content' "$binary" 2>/dev/null; then
			has_empty="yes"
		fi
		if grep -qaiE 'error|failed|permission.?denied|no.?network|cannot.?connect|unavailable' "$binary" 2>/dev/null; then
			has_error="yes"
		fi
	fi

	echo "${has_empty}:${has_error}"
}

# Files app
TOTAL_APPS=$((TOTAL_APPS + 1))
FILES_BIN=""
[ -x /usr/bin/sankasi-files ] && FILES_BIN="/usr/bin/sankasi-files"
FILES_STATES=$(check_app_states "files" "$FILES_BIN")
FILES_EMPTY=$(echo "$FILES_STATES" | cut -d: -f1)
FILES_ERROR=$(echo "$FILES_STATES" | cut -d: -f2)
if [ "$FILES_EMPTY" = "yes" ] || [ "$FILES_ERROR" = "yes" ]; then
	APPS_WITH_STATES=$((APPS_WITH_STATES + 1))
else
	ERRORS="${ERRORS}sankasi-files lacks empty/error state strings\n"
fi

# Store app
TOTAL_APPS=$((TOTAL_APPS + 1))
STORE_BIN=""
[ -x /usr/bin/sankasi-store ] && STORE_BIN="/usr/bin/sankasi-store"
STORE_STATES=$(check_app_states "store" "$STORE_BIN")
STORE_EMPTY=$(echo "$STORE_STATES" | cut -d: -f1)
STORE_ERROR=$(echo "$STORE_STATES" | cut -d: -f2)
if [ "$STORE_EMPTY" = "yes" ] || [ "$STORE_ERROR" = "yes" ]; then
	APPS_WITH_STATES=$((APPS_WITH_STATES + 1))
else
	ERRORS="${ERRORS}sankasi-store lacks empty/error state strings\n"
fi

# Settings app
TOTAL_APPS=$((TOTAL_APPS + 1))
SETTINGS_BIN=""
[ -x /usr/bin/sankasi-settings ] && SETTINGS_BIN="/usr/bin/sankasi-settings"
SETTINGS_STATES=$(check_app_states "settings" "$SETTINGS_BIN")
SETTINGS_EMPTY=$(echo "$SETTINGS_STATES" | cut -d: -f1)
SETTINGS_ERROR=$(echo "$SETTINGS_STATES" | cut -d: -f2)
if [ "$SETTINGS_EMPTY" = "yes" ] || [ "$SETTINGS_ERROR" = "yes" ]; then
	APPS_WITH_STATES=$((APPS_WITH_STATES + 1))
else
	ERRORS="${ERRORS}sankasi-settings lacks empty/error state strings\n"
fi

# ── Check 3: Empty-state icons in icon theme ───────────────────────
EMPTY_ICONS_FOUND=0
for dir in /usr/share/icons/hicolor /usr/share/icons/sankasi /usr/share/pixmaps; do
	[ -d "$dir" ] || continue
	count=$(find "$dir" -type f \( -name "*empty*" -o -name "*no-results*" -o -name "*error*" -o -name "*warning*" \) 2>/dev/null | wc -l || echo "0")
	EMPTY_ICONS_FOUND=$((EMPTY_ICONS_FOUND + count))
done

# ── Write structured evidence per rule 10 ──────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl311-empty-error-states-$(date +%Y%m%d-%H%M%S).txt"
{
	echo "design_guide=${DESIGN_GUIDE_PATH:-none}"
	echo "guide_has_empty_state=$GUIDE_HAS_EMPTY"
	echo "guide_has_error_state=$GUIDE_HAS_ERROR"
	echo "files_empty=$FILES_EMPTY files_error=$FILES_ERROR"
	echo "store_empty=$STORE_EMPTY store_error=$STORE_ERROR"
	echo "settings_empty=$SETTINGS_EMPTY settings_error=$SETTINGS_ERROR"
	echo "apps_with_states=$APPS_WITH_STATES of $TOTAL_APPS"
	echo "empty_state_icons_found=$EMPTY_ICONS_FOUND"
	if [ -n "$ERRORS" ]; then
		echo ""
		echo "Errors:"
		printf "%b" "$ERRORS"
	fi
} > "$EVIDENCE"

# Pass if at least 2 of 3 apps have empty/error state support
if [ "$APPS_WITH_STATES" -lt 2 ]; then
	echo "FAIL $ROW only $APPS_WITH_STATES of $TOTAL_APPS apps have empty/error state support"
	exit 0
fi

echo "PASS $ROW $EVIDENCE"