#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL364: SC4 start-up budget: read the first-frame time from the current session
# log (one line, after BL359) and fail above 500 ms; print the measured value.
#
# Verifies that compositor startup performance meets the 500ms budget:
# 1. Session log exists at ~/.local/state/sankasi/session.log
# 2. Log contains a first-frame timing entry
# 3. Extracted timing value is parsed correctly
# 4. Value is compared against 500ms threshold
#
# This check reads structured log output rather than measuring live startup.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl364-sc4-startup-budget <evidence_path>
# or: FAIL bl364-sc4-startup-budget <reason>

set -uo pipefail

ROW="bl364-sc4-startup-budget"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
SESSION_LOG="$HOME/.local/state/sankasi/session.log"
BUDGET_MS=500
mkdir -p "$EVIDENCE_DIR"

ERRORS=""

# ── Check 1: Session log exists ────────────────────────────────────
LOG_EXISTS="no"
if [ -f "$SESSION_LOG" ]; then
	LOG_EXISTS="yes"
else
	ERRORS="${ERRORS}session log not found at $SESSION_LOG\n"
fi

# ── Check 2: Extract first-frame timing from log ───────────────────
FIRST_FRAME_MS=""
TIMING_LINE=""
TIMING_SOURCE=""

if [ "$LOG_EXISTS" = "yes" ]; then
	# Try multiple patterns for first-frame timing entries
	# Pattern 1: "first_frame: NNNms" or "first-frame: NNNms"
	TIMING_LINE=$(grep -iE 'first.?frame.*[0-9]+\.?[0-9]*\s*ms' "$SESSION_LOG" 2>/dev/null | tail -1 || true)
	if [ -n "$TIMING_LINE" ]; then
		FIRST_FRAME_MS=$(echo "$TIMING_LINE" | grep -oE '[0-9]+\.?[0-9]*\s*ms' | sed -n 1p | sed 's/\s*ms//' || true)
		TIMING_SOURCE="first_frame_pattern"
	fi

	# Pattern 2: "startup_time: NNNms" or "startup: NNNms"
	if [ -z "$FIRST_FRAME_MS" ]; then
		TIMING_LINE=$(grep -iE 'startup.?(time)?.*[0-9]+\.?[0-9]*\s*ms' "$SESSION_LOG" 2>/dev/null | tail -1 || true)
		if [ -n "$TIMING_LINE" ]; then
			FIRST_FRAME_MS=$(echo "$TIMING_LINE" | grep -oE '[0-9]+\.?[0-9]*\s*ms' | sed -n 1p | sed 's/\s*ms//' || true)
			TIMING_SOURCE="startup_time_pattern"
		fi
	fi

	# Pattern 3: "ready in NNNms" or "initialized in NNNms"
	if [ -z "$FIRST_FRAME_MS" ]; then
		TIMING_LINE=$(grep -iE '(ready|initialized|boot).*(in|after).*[0-9]+\.?[0-9]*\s*ms' "$SESSION_LOG" 2>/dev/null | tail -1 || true)
		if [ -n "$TIMING_LINE" ]; then
			FIRST_FRAME_MS=$(echo "$TIMING_LINE" | grep -oE '[0-9]+\.?[0-9]*\s*ms' | sed -n 1p | sed 's/\s*ms//' || true)
			TIMING_SOURCE="ready_in_pattern"
		fi
	fi

	# Pattern 4: JSON-style "first_frame_ms": NNN
	if [ -z "$FIRST_FRAME_MS" ]; then
		TIMING_LINE=$(grep -oE '"first_frame_ms"\s*:\s*[0-9]+\.?[0-9]*' "$SESSION_LOG" 2>/dev/null | tail -1 || true)
		if [ -n "$TIMING_LINE" ]; then
			FIRST_FRAME_MS=$(echo "$TIMING_LINE" | grep -oE '[0-9]+\.?[0-9]*' | tail -1 || true)
			TIMING_SOURCE="json_first_frame_ms"
		fi
	fi

	# Pattern 5: Generic timing with "frame" keyword
	if [ -z "$FIRST_FRAME_MS" ]; then
		TIMING_LINE=$(grep -iE 'frame.*[0-9]+\.?[0-9]*\s*ms|[0-9]+\.?[0-9]*\s*ms.*frame' "$SESSION_LOG" 2>/dev/null | tail -1 || true)
		if [ -n "$TIMING_LINE" ]; then
			FIRST_FRAME_MS=$(echo "$TIMING_LINE" | grep -oE '[0-9]+\.?[0-9]*\s*ms' | sed -n 1p | sed 's/\s*ms//' || true)
			TIMING_SOURCE="generic_frame_pattern"
		fi
	fi
fi

# ── Check 3: Validate extracted value ──────────────────────────────
VALUE_VALID="no"
WITHIN_BUDGET="no"

if [ -n "$FIRST_FRAME_MS" ]; then
	# Remove any trailing whitespace and validate numeric
	FIRST_FRAME_MS=$(echo "$FIRST_FRAME_MS" | tr -d '[:space:]')
	if echo "$FIRST_FRAME_MS" | grep -E '^[0-9]+\.?[0-9]*$' >/dev/null; then
		VALUE_VALID="yes"
		# Compare against budget (integer comparison, truncate decimal)
		INTEGER_MS=$(echo "$FIRST_FRAME_MS" | cut -d. -f1)
		if [ "$INTEGER_MS" -le "$BUDGET_MS" ] 2>/dev/null; then
			WITHIN_BUDGET="yes"
		fi
	else
		ERRORS="${ERRORS}extracted timing value '$FIRST_FRAME_MS' is not numeric\n"
	fi
else
	ERRORS="${ERRORS}no first-frame timing entry found in session log\n"
fi

# ── Check 4: Log metadata ──────────────────────────────────────────
LOG_SIZE=0
LOG_LINES=0
LOG_AGE=""
if [ "$LOG_EXISTS" = "yes" ]; then
	LOG_SIZE=$(stat -c%s "$SESSION_LOG" 2>/dev/null || stat -f%z "$SESSION_LOG" 2>/dev/null || echo "0")
	LOG_LINES=$(wc -l < "$SESSION_LOG" 2>/dev/null || echo "0")
	LOG_AGE=$(date -r "$SESSION_LOG" "+%Y-%m-%d %H:%M:%S" 2>/dev/null || stat -c%y "$SESSION_LOG" 2>/dev/null | cut -d. -f1 || echo "unknown")
fi

# ── Write structured evidence per rule 10 ──────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl364-sc4-startup-budget-$(date +%Y%m%d-%H%M%S).txt"
{
	echo "session_log=$SESSION_LOG"
	echo "log_exists=$LOG_EXISTS"
	echo "log_size_bytes=$LOG_SIZE"
	echo "log_lines=$LOG_LINES"
	echo "log_last_modified=${LOG_AGE:-unknown}"
	echo ""
	echo "Timing extraction:"
	echo " timing_source=${TIMING_SOURCE:-none}"
	echo " timing_line=${TIMING_LINE:-none}"
	echo " first_frame_ms=${FIRST_FRAME_MS:-not_found}"
	echo " value_valid=$VALUE_VALID"
	echo ""
	echo "Budget check:"
	echo " budget_ms=$BUDGET_MS"
	echo " within_budget=$WITHIN_BUDGET"
	if [ -n "$ERRORS" ]; then
		echo ""
		echo "Errors:"
		printf "%b" "$ERRORS"
	fi
} > "$EVIDENCE"

# Pass criteria: valid timing value extracted AND within budget
if [ "$VALUE_VALID" != "yes" ]; then
	echo "FAIL $ROW could not extract valid first-frame timing from session log"
	exit 0
fi

if [ "$WITHIN_BUDGET" != "yes" ]; then
	echo "FAIL $ROW first-frame time ${FIRST_FRAME_MS}ms exceeds ${BUDGET_MS}ms budget"
	exit 0
fi

echo "PASS $ROW $EVIDENCE"