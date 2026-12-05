#!/usr/bin/env bash
# BL593: Shell motion timings — verify top bar has hover/focus (140ms),
# press/close (80ms), minimize/restore (220ms) constants with standard
# easing, and reduce-motion support that skips all animation.
#
# Checks:
# 1. motion.rs exists with correct timing constants
# 2. Standard easing curve cubic-bezier(0.2, 0.8, 0.2, 1) is implemented
# 3. hover_alpha function respects reduce_motion flag
# 4. draw.rs uses animated hover fills (draw_icon_button_animated)
# 5. State tracks per-element hover animation timestamps
# 6. Animation timer (16ms) is registered in main.rs
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl593-shell-motion <evidence_path>
# or: FAIL bl593-shell-motion <reason>

set -uo pipefail

ROW="bl593-shell-motion"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"
EVIDENCE="${EVIDENCE_DIR}/${ROW}.txt"

ERRORS=""
CHECKS_PASSED=0
TOTAL_CHECKS=6

SRC_DIR="/usr/src/sankasi-os"
if [ ! -d "$SRC_DIR" ]; then
	SRC_DIR="$(dirname "$(dirname "$(dirname "$(readlink -f "$0")")")")"
fi

MOTION_RS="${SRC_DIR}/shell/top-bar-native/src/motion.rs"
DRAW_RS="${SRC_DIR}/shell/top-bar-native/src/draw.rs"
STATE_RS="${SRC_DIR}/shell/top-bar-native/src/state.rs"
MAIN_RS="${SRC_DIR}/shell/top-bar-native/src/main.rs"

# ── Check 1: motion.rs has correct timing constants ────────────────
TIMING_OK="no"
if [ -f "$MOTION_RS" ]; then
	HOVER_MS=$(grep -oP 'HOVER_FOCUS_MS:\s*u64\s*=\s*\K[0-9]+' "$MOTION_RS" 2>/dev/null || echo "")
	PRESS_MS=$(grep -oP 'PRESS_CLOSE_MS:\s*u64\s*=\s*\K[0-9]+' "$MOTION_RS" 2>/dev/null || echo "")
	MIN_MS=$(grep -oP 'MINIMIZE_RESTORE_MS:\s*u64\s*=\s*\K[0-9]+' "$MOTION_RS" 2>/dev/null || echo "")
	if [ "$HOVER_MS" = "140" ] && [ "$PRESS_MS" = "80" ] && [ "$MIN_MS" = "220" ]; then
		TIMING_OK="yes"
		CHECKS_PASSED=$((CHECKS_PASSED + 1))
	else
		ERRORS="${ERRORS}timing constants wrong: hover=${HOVER_MS:-missing} press=${PRESS_MS:-missing} min=${MIN_MS:-missing}\n"
	fi
else
	ERRORS="${ERRORS}motion.rs not found\n"
fi

# ── Check 2: standard easing curve implemented ──────────────────────
EASING_OK="no"
if [ -f "$MOTION_RS" ]; then
	if grep -q "cubic-bezier\|bezier\|0\.2.*0\.8.*0\.2.*1\.0\|standard_ease" "$MOTION_RS" 2>/dev/null; then
		EASING_OK="yes"
		CHECKS_PASSED=$((CHECKS_PASSED + 1))
	else
		ERRORS="${ERRORS}standard easing curve not found in motion.rs\n"
	fi
else
	ERRORS="${ERRORS}motion.rs not found for easing check\n"
fi

# ── Check 3: hover_alpha respects reduce_motion ────────────────────
REDUCE_OK="no"
if [ -f "$MOTION_RS" ]; then
	if grep -q "reduce_motion" "$MOTION_RS" 2>/dev/null && \
	   grep -q "hover_alpha" "$MOTION_RS" 2>/dev/null; then
		REDUCE_OK="yes"
		CHECKS_PASSED=$((CHECKS_PASSED + 1))
	else
		ERRORS="${ERRORS}hover_alpha or reduce_motion handling missing\n"
	fi
else
	ERRORS="${ERRORS}motion.rs not found for reduce_motion check\n"
fi

# ── Check 4: draw.rs uses animated hover fills ─────────────────────
ANIMATED_OK="no"
if [ -f "$DRAW_RS" ]; then
	if grep -q "draw_icon_button_animated\|hover_anim\|hover_alpha" "$DRAW_RS" 2>/dev/null; then
		ANIMATED_OK="yes"
		CHECKS_PASSED=$((CHECKS_PASSED + 1))
	else
		ERRORS="${ERRORS}animated hover fills not wired in draw.rs\n"
	fi
else
	ERRORS="${ERRORS}draw.rs not found\n"
fi

# ── Check 5: State tracks hover animation timestamps ───────────────
STATE_OK="no"
if [ -f "$STATE_RS" ]; then
	if grep -q "hover_anim_start" "$STATE_RS" 2>/dev/null; then
		STATE_OK="yes"
		CHECKS_PASSED=$((CHECKS_PASSED + 1))
	else
		ERRORS="${ERRORS}hover_anim_start tracking missing in state.rs\n"
	fi
else
	ERRORS="${ERRORS}state.rs not found\n"
fi

# ── Check 6: Animation timer registered in main.rs ─────────────────
TIMER_OK="no"
if [ -f "$MAIN_RS" ]; then
	if grep -q "hover_anim_timer\|BL593.*timer\|hover.*animation.*timer" "$MAIN_RS" 2>/dev/null; then
		TIMER_OK="yes"
		CHECKS_PASSED=$((CHECKS_PASSED + 1))
	else
		ERRORS="${ERRORS}hover animation timer not registered in main.rs\n"
	fi
else
	ERRORS="${ERRORS}main.rs not found\n"
fi

# ── Result ─────────────────────────────────────────────────────────
{
	echo "BL593 shell motion check results"
	echo "================================"
	echo "timings_correct: $TIMING_OK"
	echo "easing_implemented: $EASING_OK"
	echo "reduce_motion_handled: $REDUCE_OK"
	echo "animated_draws_wired: $ANIMATED_OK"
	echo "state_tracking: $STATE_OK"
	echo "animation_timer: $TIMER_OK"
	echo "checks_passed: ${CHECKS_PASSED}/${TOTAL_CHECKS}"
	if [ -n "$ERRORS" ]; then
		echo ""
		echo "Errors:"
		printf "%b" "$ERRORS"
	fi
} > "$EVIDENCE"

if [ "$CHECKS_PASSED" -eq "$TOTAL_CHECKS" ]; then
	echo "PASS ${ROW} ${EVIDENCE}"
else
	echo "FAIL ${ROW} ${CHECKS_PASSED}/${TOTAL_CHECKS} checks passed"
fi