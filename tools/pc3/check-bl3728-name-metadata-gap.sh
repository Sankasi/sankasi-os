#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL3728 (files/name-metadata-gap): BL4016 is on screen — the Files list's
# metadata columns sit immediately beside the Name cell (8 px gap), not anchored
# to the pane's right edge.
#
# Runs the shipped render test (the same pixel measurement A4's batch-40 check
# found the 163 px gap with) via the workspace cargo wrapper and archives its
# output as evidence. The packed-columns rule itself is view::list_columns
# (apps/files/src/view.rs): Size starts at name_x + name_cell_w + NAME_META_GAP.
#
# Outputs exactly: PASS bl3728-name-metadata-gap <evidence_path>
# or:              FAIL bl3728-name-metadata-gap <reason>

set -uo pipefail

ROW="bl3728-name-metadata-gap"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
WS_CARGO="${WS_CARGO:-$HOME/sankasi/wscargo.sh}"
TEST_NAME="bl4016_the_size_text_starts_within_8_px_of_the_name_cell_in_the_rendered_list"
PACKED_ASSERT="bl4016: the Size cell starts 8 px after the Name cell"
mkdir -p "$EVIDENCE_DIR"

ERRORS=""

# ── Check 1: the shipped layout rule is in the source ─────────────
VIEW_RS="${SCRIPT_DIR}/../../apps/files/src/view.rs"
LAYOUT_RULE="no"
if [ -f "$VIEW_RS" ] \
	&& grep -q 'pub const NAME_META_GAP: i32 = 8;' "$VIEW_RS" \
	&& grep -q 'meta_start = name_x + name_w + NAME_META_GAP' "$VIEW_RS"; then
	LAYOUT_RULE="yes"
fi

# ── Check 2: the render test exists and is not ignored ────────────
TEST_PRESENT="no"
IGNORED="no"
if [ -f "$VIEW_RS" ]; then
	grep -q "fn ${TEST_NAME}" "$VIEW_RS" && TEST_PRESENT="yes"
	# the #[ignore] above the test (within 12 lines of its name) would mean it is not run by default
	grep -B12 "fn ${TEST_NAME}" "$VIEW_RS" | grep -q '#\[ignore\]' && IGNORED="yes"
fi

# ── Check 3: run the shipped render test ──────────────────────────
TEST_RUN="no"
TEST_OUT=""
if [ -x "$WS_CARGO" ] && [ "$TEST_PRESENT" = "yes" ]; then
	TEST_OUT=$(bash "$WS_CARGO" ws2 test -p sankasi-files --bin sankasi-files "$TEST_NAME" 2>&1)
	if echo "$TEST_OUT" | grep -q "test .*${TEST_NAME} ... ok"; then
		TEST_RUN="yes"
	fi
fi

# ── Write structured evidence ─────────────────────────────────────
EVIDENCE="$EVIDENCE_DIR/${ROW}-$(date +%Y%m%d-%H%M%S).txt"
{
	echo "view_rs=$VIEW_RS"
	echo "packed_layout_rule=$LAYOUT_RULE"
	echo "render_test_present=$TEST_PRESENT"
	echo "render_test_ignored=$IGNORED"
	echo "render_test_run=$TEST_RUN"
	echo "assertion=$PACKED_ASSERT"
	if [ -n "$TEST_OUT" ]; then
		echo ""
		echo "cargo test output (tail):"
		echo "$TEST_OUT" | tail -20
	fi
	if [ -n "$ERRORS" ]; then
		echo ""
		echo "Errors:"
		printf "%b" "$ERRORS"
	fi
} > "$EVIDENCE"

if [ "$LAYOUT_RULE" != "yes" ]; then
	echo "FAIL $ROW packed-columns rule not found in apps/files/src/view.rs (NAME_META_GAP=8, meta_start = name_x + name_w + NAME_META_GAP)"
	exit 0
fi
if [ "$TEST_PRESENT" != "yes" ]; then
	echo "FAIL $ROW render test ${TEST_NAME} not found in apps/files/src/view.rs"
	exit 0
fi
if [ "$IGNORED" = "yes" ]; then
	echo "FAIL $ROW render test is still #[ignore]; remove the ignore when fixed"
	exit 0
fi
if [ "$TEST_RUN" != "yes" ]; then
	echo "FAIL $ROW render test did not pass: $(echo "$TEST_OUT" | tail -3 | tr '\n' ' ')"
	exit 0
fi

echo "PASS $ROW $EVIDENCE"
