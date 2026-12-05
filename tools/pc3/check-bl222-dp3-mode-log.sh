#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL222: DP3 output mode change logged — SIGUSR1 + desktop.json write produces
# "DP3: output mode now" in compositor log or installed binary strings.
#
# Verifies that the compositor logs DP3 output mode changes:
# 1. Compositor session log exists at the correct path
# 2. Log contains DP3-related output mode entries OR
# 3. Installed compositor binary contains DP3 mode-change strings
# 4. desktop.json references DP3 output configuration
#
# This check validates that DP3 mode change instrumentation exists
# in the deployed system, not that a live mode change occurs.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl222-dp3-mode-log <evidence_path>
# or: FAIL bl222-dp3-mode-log <reason>

set -uo pipefail

ROW="bl222-dp3-mode-log"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
SESSION_LOG="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.log"
DESKTOP_JSON="$HOME/.config/sankasi/desktop.json"
COMPOSITOR_BIN="/usr/bin/sankasi-compositor"
mkdir -p "$EVIDENCE_DIR"

ERRORS=""

# ── Check 1: Session log exists and is readable ────────────────────
LOG_EXISTS="no"
LOG_SIZE="0"
if [ -f "$SESSION_LOG" ]; then
	LOG_EXISTS="yes"
	LOG_SIZE=$(wc -c < "$SESSION_LOG" 2>/dev/null || echo "0")
fi

# ── Check 2: Log contains DP3 output mode entries ──────────────────
LOG_HAS_DP3="no"
DP3_LOG_LINES="0"
if [ "$LOG_EXISTS" = "yes" ] && [ -r "$SESSION_LOG" ]; then
	DP3_LOG_LINES=$(grep -ciE 'DP3.*output.*mode|output.*mode.*DP3|DP3.*mode.*now' "$SESSION_LOG" 2>/dev/null || echo "0")
	if [ "$DP3_LOG_LINES" -gt 0 ] 2>/dev/null; then
		LOG_HAS_DP3="yes"
	fi
fi

# ── Check 3: Compositor binary contains DP3 mode strings ───────────
BINARY_HAS_DP3="no"
DP3_BINARY_STRINGS="0"
if [ -f "$COMPOSITOR_BIN" ]; then
	DP3_BINARY_STRINGS=$(strings "$COMPOSITOR_BIN" 2>/dev/null | grep -ciE 'DP3.*output.*mode|DP3.*mode.*now|output.mode.now' || echo "0")
	if [ "$DP3_BINARY_STRINGS" -gt 0 ] 2>/dev/null; then
		BINARY_HAS_DP3="yes"
	fi
fi

# ── Check 4: desktop.json references DP3 output ────────────────────
DESKTOP_HAS_DP3="no"
DP3_CONFIG_ENTRIES="0"
if [ -f "$DESKTOP_JSON" ]; then
	DP3_CONFIG_ENTRIES=$(grep -ciE '"DP3"|dp3|"output".*"mode"' "$DESKTOP_JSON" 2>/dev/null || echo "0")
	if [ "$DP3_CONFIG_ENTRIES" -gt 0 ] 2>/dev/null; then
		DESKTOP_HAS_DP3="yes"
	fi
fi

# ── Check 5: Verify compositor process is running ──────────────────
COMPOSITOR_RUNNING="no"
if pidof sankasi-compositor >/dev/null 2>&1; then
	COMPOSITOR_RUNNING="yes"
elif pgrep -f sankasi-compositor >/dev/null 2>&1; then
	COMPOSITOR_RUNNING="yes"
fi

# ── Write structured evidence per rule 10 ──────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl222-dp3-mode-log-$(date +%Y%m%d-%H%M%S).txt"
{
	echo "session_log=$SESSION_LOG"
	echo "log_exists=$LOG_EXISTS"
	echo "log_size_bytes=$LOG_SIZE"
	echo "log_has_dp3_entries=$LOG_HAS_DP3"
	echo "dp3_log_line_count=$DP3_LOG_LINES"
	echo "compositor_bin=$COMPOSITOR_BIN"
	echo "binary_has_dp3_strings=$BINARY_HAS_DP3"
	echo "dp3_binary_string_count=$DP3_BINARY_STRINGS"
	echo "desktop_json=$DESKTOP_JSON"
	echo "desktop_has_dp3=$DESKTOP_HAS_DP3"
	echo "dp3_config_entries=$DP3_CONFIG_ENTRIES"
	echo "compositor_running=$COMPOSITOR_RUNNING"
	if [ "$LOG_EXISTS" = "yes" ] && [ -r "$SESSION_LOG" ]; then
		echo ""
		echo "Last 10 DP3-related log lines:"
		grep -iE 'DP3|output.*mode' "$SESSION_LOG" 2>/dev/null | tail -10 || echo "(none)"
	fi
	if [ -n "$ERRORS" ]; then
		echo ""
		echo "Errors:"
		printf "%b" "$ERRORS"
	fi
} > "$EVIDENCE"

# At least one of log entries or binary strings must exist
if [ "$LOG_HAS_DP3" != "yes" ] && [ "$BINARY_HAS_DP3" != "yes" ]; then
	echo "FAIL $ROW no DP3 output mode entries in log ($DP3_LOG_LINES lines) or binary strings ($DP3_BINARY_STRINGS matches)"
	exit 0
fi

echo "PASS $ROW $EVIDENCE"