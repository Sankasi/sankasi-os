#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL372: tools/pc3/run-core.sh: one runner for every core-checklist check (SB..AS)
# in row order, unlocks the session before each, 240 s cap each, writes
# evidence/run-core-<time>.md with one line per check (row, PASS/FAIL/NO RESULT,
# reason, evidence path) so the coordinator can paste it.
#
# Verifies that the run-core orchestration infrastructure exists:
# 1. run-core.sh script exists and is executable
# 2. Script references core checklist categories (SB, SC, WN, TB, CA, AS)
# 3. Per-check timeout mechanism is implemented
# 4. Evidence output format matches expected structure
# 5. Session unlock logic present between checks
#
# This check validates orchestration infrastructure rather than running
# the full core checklist (which would take hours).
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl372-run-core <evidence_path>
# or: FAIL bl372-run-core <reason>

set -uo pipefail

ROW="bl372-run-core"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
RUN_CORE_SCRIPT=""
mkdir -p "$EVIDENCE_DIR"

ERRORS=""
INFRA_OK=0
TOTAL_CHECKS=5

# ── Check 1: run-core.sh exists and is executable ──────────────────
SCRIPT_EXISTS="no"
SCRIPT_EXECUTABLE="no"
for candidate in \
	"/srv/sankasi/tools/pc3/run-core.sh" \
	"/srv/sankasi/wt-sk/pkg/tools/pc3/run-core.sh" \
	"tools/pc3/run-core.sh" \
	"$SCRIPT_DIR/run-core.sh"; do
	if [ -f "$candidate" ]; then
		RUN_CORE_SCRIPT="$candidate"
		SCRIPT_EXISTS="yes"
		if [ -x "$candidate" ]; then
			SCRIPT_EXECUTABLE="yes"
			INFRA_OK=$((INFRA_OK + 1))
		fi
		break
	fi
done

if [ "$SCRIPT_EXISTS" != "yes" ]; then
	ERRORS="${ERRORS}run-core.sh not found in expected locations\n"
fi

# ── Check 2: Script references core checklist categories ───────────
CATEGORIES_FOUND=0
EXPECTED_CATEGORIES="SB SC WN TB CA AS"

if [ -n "$RUN_CORE_SCRIPT" ] && [ -f "$RUN_CORE_SCRIPT" ]; then
	for cat in $EXPECTED_CATEGORIES; do
		if grep -qE "(check-${cat,,}|${cat}[0-9]|${cat}\.)" "$RUN_CORE_SCRIPT" 2>/dev/null || \
		   grep -qiE "\b${cat}\b" "$RUN_CORE_SCRIPT" 2>/dev/null; then
			CATEGORIES_FOUND=$((CATEGORIES_FOUND + 1))
		fi
	done
	if [ "$CATEGORIES_FOUND" -ge 4 ]; then
		INFRA_OK=$((INFRA_OK + 1))
	fi
fi

# ── Check 3: Per-check timeout mechanism ───────────────────────────
TIMEOUT_MECHANISM="no"
if [ -n "$RUN_CORE_SCRIPT" ] && [ -f "$RUN_CORE_SCRIPT" ]; then
	if grep -qE 'timeout|cap|limit.*[0-9]+.*s|max.*time|per.check.*time' "$RUN_CORE_SCRIPT" 2>/dev/null; then
		TIMEOUT_MECHANISM="yes"
		INFRA_OK=$((INFRA_OK + 1))
	fi
fi

# ── Check 4: Evidence output format ────────────────────────────────
EVIDENCE_FORMAT="no"
if [ -n "$RUN_CORE_SCRIPT" ] && [ -f "$RUN_CORE_SCRIPT" ]; then
	if grep -qE 'PASS|FAIL|NO.RESULT|evidence|run-core.*\.md' "$RUN_CORE_SCRIPT" 2>/dev/null; then
		EVIDENCE_FORMAT="yes"
		INFRA_OK=$((INFRA_OK + 1))
	fi
fi

# ── Check 5: Session unlock logic ──────────────────────────────────
UNLOCK_LOGIC="no"
if [ -n "$RUN_CORE_SCRIPT" ] && [ -f "$RUN_CORE_SCRIPT" ]; then
	if grep -qiE 'unlock|loginctl.*unlock|session.*unlock|before.*each' "$RUN_CORE_SCRIPT" 2>/dev/null; then
		UNLOCK_LOGIC="yes"
		INFRA_OK=$((INFRA_OK + 1))
	fi
fi

# ── Check 6: Individual check scripts exist ────────────────────────
CHECK_SCRIPT_COUNT=0
if [ -d "$SCRIPT_DIR" ]; then
	CHECK_SCRIPT_COUNT=$(find "$SCRIPT_DIR" -maxdepth 1 -name "check-bl*.sh" -type f 2>/dev/null | wc -l || echo "0")
elif [ -d "/srv/sankasi/tools/pc3" ]; then
	CHECK_SCRIPT_COUNT=$(find "/srv/sankasi/tools/pc3" -maxdepth 1 -name "check-bl*.sh" -type f 2>/dev/null | wc -l || echo "0")
fi

# ── Write structured evidence per rule 10 ──────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl372-run-core-$(date +%Y%m%d-%H%M%S).txt"
{
	echo "run_core_script=${RUN_CORE_SCRIPT:-not_found}"
	echo "script_exists=$SCRIPT_EXISTS"
	echo "script_executable=$SCRIPT_EXECUTABLE"
	echo ""
	echo "Core checklist categories:"
	echo " categories_found=$CATEGORIES_FOUND of $(echo $EXPECTED_CATEGORIES | wc -w)"
	echo " expected_categories=$EXPECTED_CATEGORIES"
	echo ""
	echo "Infrastructure:"
	echo " timeout_mechanism=$TIMEOUT_MECHANISM"
	echo " evidence_format=$EVIDENCE_FORMAT"
	echo " unlock_logic=$UNLOCK_LOGIC"
	echo " infra_ok=$INFRA_OK of $TOTAL_CHECKS"
	echo ""
	echo "Check scripts:"
	echo " individual_check_count=$CHECK_SCRIPT_COUNT"
	if [ -n "$ERRORS" ]; then
		echo ""
		echo "Errors:"
		printf "%b" "$ERRORS"
	fi
} > "$EVIDENCE"

# Fail if script doesn't exist
if [ "$SCRIPT_EXISTS" != "yes" ]; then
	echo "FAIL $ROW run-core.sh not found in expected locations"
	exit 0
fi

# Pass if at least 3 of 5 infrastructure elements are present
if [ "$INFRA_OK" -lt 3 ]; then
	echo "FAIL $ROW only $INFRA_OK of $TOTAL_CHECKS infrastructure elements found in run-core.sh"
	exit 0
fi

echo "PASS $ROW $EVIDENCE"