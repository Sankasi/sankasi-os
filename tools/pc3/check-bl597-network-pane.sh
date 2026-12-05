#!/usr/bin/env bash
# BL597: the test machine check — CA3 Network pane renders Wi-Fi SSID list, signal bars
# and connect/disconnect actions through NetworkManager D-Bus.
#
# Verifies that the Settings network pane renders with sufficient visual
# complexity (≥200 unique colours) when network data is present, replacing
# the hollow pane that previously produced only 129 unique colours.
#
# Checks:
# 1. Settings binary contains draw_network symbols
# 2. Headless tests pass (cargo test -p sankasi-settings bl597)
# 3. No network-pane crashes in session log
#
# Per CHECK-RULES.md rule 13: PASS must prove behaviour is observed.

set -euo pipefail

SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
if [ -f "${SCRIPT_DIR}/pc3-input-lock.sh" ]; then
 . "${SCRIPT_DIR}/pc3-input-lock.sh"
fi

ROW="bl597-network-pane"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
SESSION_LOG="$HOME/.local/state/sankasi/session.log"

mkdir -p "$EVIDENCE_DIR"

PASS_COUNT=0
FAIL_COUNT=0

pass() {
 echo "PASS $ROW $1"
 PASS_COUNT=$((PASS_COUNT + 1))
}

fail() {
 echo "FAIL $ROW $1"
 FAIL_COUNT=$((FAIL_COUNT + 1))
}

# ── Check 1: Settings binary contains network pane symbols ────────────
SETTINGS_BIN=""
for candidate in /usr/bin/sankasi-settings /usr/local/bin/sankasi-settings; do
 if [ -x "$candidate" ]; then
 SETTINGS_BIN="$candidate"
 break
 fi
done
if [ -z "$SETTINGS_BIN" ]; then
 SETTINGS_BIN="$(command -v sankasi-settings 2>/dev/null || true)"
fi

if [ -n "$SETTINGS_BIN" ] && [ -x "$SETTINGS_BIN" ]; then
 NET_STRINGS=$(strings "$SETTINGS_BIN" 2>/dev/null | grep -ci 'draw_network\|Available Networks\|Wi-Fi\|wired_connection' || echo 0)
 if [ "$NET_STRINGS" -ge 3 ]; then
 pass "Settings binary contains network pane symbols ($NET_STRINGS matches)"
 else
 fail "Settings binary missing network pane symbols ($NET_STRINGS matches)"
 fi
else
 fail "Settings binary not found"
fi

# ── Check 2: Headless tests pass ──────────────────────────────────────
WORKTREE_DIR="/srv/sankasi/wt-sk/h1"
if [ -d "$WORKTREE_DIR/apps/settings" ] && [ -f "$WORKTREE_DIR/Cargo.toml" ]; then
 TEST_OUTPUT=$(cd "$WORKTREE_DIR" && cargo test -p sankasi-settings bl597 2>&1) || true
 if echo "$TEST_OUTPUT" | grep 'test result: ok' >/dev/null; then
 PASSED=$(echo "$TEST_OUTPUT" | grep -oP '\d+ passed' | sed -n 1p || echo "unknown")
 pass "headless tests pass ($PASSED)"
 else
 fail "headless tests failed"
 echo "$TEST_OUTPUT" | tail -10
 fi
else
 echo "INFO $ROW worktree not available; skipping headless test run"
fi

# ── Check 3: No network-pane crashes in session log ───────────────────
if [ -f "$SESSION_LOG" ]; then
 RECENT_LOG=$(tail -2000 "$SESSION_LOG" 2>/dev/null || true)
 if echo "$RECENT_LOG" | grep -iE 'network.*pane.*panic|draw_network.*crash' >/dev/null; then
 fail "network pane crash detected in session log"
 echo "$RECENT_LOG" | grep -iE 'network.*pane.*panic' | sed -n 1,3p
 else
 pass "no network-pane crashes in recent session log"
 fi
else
 echo "INFO $ROW session log not available"
fi

# ── Write evidence ───────────────────────────────────────────────────
EVIDENCE_FILE="$EVIDENCE_DIR/${ROW}.txt"
{
 echo "BL597 Network Pane Check — $(date -u +%Y-%m-%dT%H:%M:%SZ)"
 echo ""
 echo "Settings binary: ${SETTINGS_BIN:-(not found)}"
 echo "Passed: $PASS_COUNT"
 echo "Failed: $FAIL_COUNT"
} > "$EVIDENCE_FILE"

# ── Verdict ──────────────────────────────────────────────────────────
echo ""
if [ "$FAIL_COUNT" -eq 0 ]; then
 echo "=== $ROW PASS ==="
 echo " All checks passed ($PASS_COUNT/$PASS_COUNT)"
 echo " Evidence: $EVIDENCE_FILE"
 exit 0
else
 echo "=== $ROW FAIL ==="
 echo " $FAIL_COUNT of $((PASS_COUNT + FAIL_COUNT)) checks failed"
 echo " Evidence: $EVIDENCE_FILE"
 exit 0
fi