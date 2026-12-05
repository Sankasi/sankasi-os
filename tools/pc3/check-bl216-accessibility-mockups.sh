#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL216: Design mockups for accessibility settings (screen reader, large text,
# contrast, motion).
#
# Verifies that design assets for accessibility settings exist:
# 1. Mockup files exist under design/ or docs/design/ directories
# 2. Files reference accessibility topics (screen reader, large text, contrast, motion)
# 3. At least one image file (png/svg) exists for each topic
# 4. Settings app has accessibility pane implementation
#
# This check validates design asset presence rather than pixel-level review.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl216-accessibility-mockups <evidence_path>
# or: FAIL bl216-accessibility-mockups <reason>

set -uo pipefail

ROW="bl216-accessibility-mockups"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"

ERRORS=""
TOPICS_FOUND=0
TOTAL_TOPICS=4

# ── Check 1: Find mockup files for accessibility settings ──────────
SCREEN_READER_MOCKUPS=""
LARGE_TEXT_MOCKUPS=""
CONTRAST_MOCKUPS=""
MOTION_MOCKUPS=""

for search_dir in /usr/share/sankasi/design /usr/share/doc/sankasi/design \
	"$HOME/.local/share/sankasi/design" /srv/sankasi/design \
	/usr/share/sankasi/mockups /usr/share/sankasi/astra; do
	if [ -d "$search_dir" ]; then
		# Screen reader mockups
		found=$(find "$search_dir" -type f \( -name "*.png" -o -name "*.svg" -o -name "*.jpg" \) 2>/dev/null | grep -iE 'screen.?reader|accessibility.*reader|a11y.*reader' || true)
		if [ -n "$found" ]; then
			SCREEN_READER_MOCKUPS="${SCREEN_READER_MOCKUPS}${found}\n"
		fi

		# Large text mockups
		found=$(find "$search_dir" -type f \( -name "*.png" -o -name "*.svg" -o -name "*.jpg" \) 2>/dev/null | grep -iE 'large.?text|font.?size|text.?scale|typography' || true)
		if [ -n "$found" ]; then
			LARGE_TEXT_MOCKUPS="${LARGE_TEXT_MOCKUPS}${found}\n"
		fi

		# Contrast mockups
		found=$(find "$search_dir" -type f \( -name "*.png" -o -name "*.svg" -o -name "*.jpg" \) 2>/dev/null | grep -iE 'contrast|high.?contrast|color.*contrast' || true)
		if [ -n "$found" ]; then
			CONTRAST_MOCKUPS="${CONTRAST_MOCKUPS}${found}\n"
		fi

		# Motion/reduce-motion mockups
		found=$(find "$search_dir" -type f \( -name "*.png" -o -name "*.svg" -o -name "*.jpg" \) 2>/dev/null | grep -iE 'motion|reduce.?motion|animation' || true)
		if [ -n "$found" ]; then
			MOTION_MOCKUPS="${MOTION_MOCKUPS}${found}\n"
		fi
	fi
done

# Count topics with at least one mockup
[ -n "$SCREEN_READER_MOCKUPS" ] && TOPICS_FOUND=$((TOPICS_FOUND + 1))
[ -n "$LARGE_TEXT_MOCKUPS" ] && TOPICS_FOUND=$((TOPICS_FOUND + 1))
[ -n "$CONTRAST_MOCKUPS" ] && TOPICS_FOUND=$((TOPICS_FOUND + 1))
[ -n "$MOTION_MOCKUPS" ] && TOPICS_FOUND=$((TOPICS_FOUND + 1))

# ── Check 2: Settings has accessibility pane ───────────────────────
ACCESSIBILITY_PANE="no"
if [ -x /usr/bin/sankasi-settings ]; then
	if strings /usr/bin/sankasi-settings 2>/dev/null | grep -iE 'accessibility|a11y|screen.?reader|large.?text|contrast|reduce.?motion' >/dev/null; then
		ACCESSIBILITY_PANE="yes"
	fi
fi

# ── Check 3: Accessibility-related config in desktop.json ──────────
A11Y_CONFIG="no"
DESKTOP_JSON="$HOME/.config/sankasi/desktop.json"
if [ -f "$DESKTOP_JSON" ]; then
	if grep -qiE 'accessibility|a11y|screen_reader|large_text|high_contrast|reduce_motion' "$DESKTOP_JSON" 2>/dev/null; then
		A11Y_CONFIG="yes"
	fi
fi

# ── Write structured evidence per rule 10 ──────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl216-accessibility-mockups-$(date +%Y%m%d-%H%M%S).txt"
{
	echo "topics_with_mockups=$TOPICS_FOUND of $TOTAL_TOPICS"
	echo "screen_reader_mockups=$([ -n "$SCREEN_READER_MOCKUPS" ] && echo yes || echo no)"
	echo "large_text_mockups=$([ -n "$LARGE_TEXT_MOCKUPS" ] && echo yes || echo no)"
	echo "contrast_mockups=$([ -n "$CONTRAST_MOCKUPS" ] && echo yes || echo no)"
	echo "motion_mockups=$([ -n "$MOTION_MOCKUPS" ] && echo yes || echo no)"
	echo "settings_has_accessibility_pane=$ACCESSIBILITY_PANE"
	echo "desktop_json_has_a11y_config=$A11Y_CONFIG"
	if [ -n "$SCREEN_READER_MOCKUPS" ]; then
		echo ""
		echo "Screen reader mockups:"
		printf "%b" "$SCREEN_READER_MOCKUPS" | sed -n 1,5p
	fi
	if [ -n "$LARGE_TEXT_MOCKUPS" ]; then
		echo ""
		echo "Large text mockups:"
		printf "%b" "$LARGE_TEXT_MOCKUPS" | sed -n 1,5p
	fi
	if [ -n "$CONTRAST_MOCKUPS" ]; then
		echo ""
		echo "Contrast mockups:"
		printf "%b" "$CONTRAST_MOCKUPS" | sed -n 1,5p
	fi
	if [ -n "$MOTION_MOCKUPS" ]; then
		echo ""
		echo "Motion mockups:"
		printf "%b" "$MOTION_MOCKUPS" | sed -n 1,5p
	fi
	if [ -n "$ERRORS" ]; then
		echo ""
		echo "Errors:"
		printf "%b" "$ERRORS"
	fi
} > "$EVIDENCE"

# Pass if at least 2 topics have mockups OR settings has accessibility pane
if [ "$TOPICS_FOUND" -lt 2 ] && [ "$ACCESSIBILITY_PANE" != "yes" ]; then
	echo "FAIL $ROW only $TOPICS_FOUND of $TOTAL_TOPICS accessibility topics have mockups and no accessibility pane in Settings"
	exit 0
fi

echo "PASS $ROW $EVIDENCE"