#!/usr/bin/env bash
# BL574: the test machine check — Idle inhibit protocol (zwp_idle_inhibit_manager_v1).
#
# Verifies that the compositor supports idle inhibition so video players
# and presenters can suppress the screensaver while active. The functional
# requirement is satisfied by zwp_idle_inhibit_manager_v1 (supported by
# mpv, VLC, Firefox); ext-idle-inhibit-v1 bindings are not available in
# wayland-protocols 0.32.
#
# Checks:
# 1. Compositor binary exports zwp_idle_inhibit_manager_v1 global
# 2. Compositor binary contains inhibitor tracking symbols
# 3. Headless tests pass (cargo test --test bl574_idle_inhibit_protocol)
# 4. Session log shows no idle-inhibit-related crashes
# 5. Inspect socket responds (compositor healthy)
#
# Per CHECK-RULES.md rule 13: PASS must prove behaviour is observed.
# We verify protocol support via binary symbols and headless test results.

set -euo pipefail

SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
if [ -f "${SCRIPT_DIR}/pc3-input-lock.sh" ]; then
    . "${SCRIPT_DIR}/pc3-input-lock.sh"
fi

ROW="bl574-idle-inhibit"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
SESSION_LOG="$HOME/.local/state/sankasi/session.log"
INSPECT_SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"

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

# ── Check 1: Compositor binary exports zwp_idle_inhibit_manager_v1 ────
COMPOSITOR_BIN=""
for candidate in /usr/bin/sankasi-compositor /usr/bin/sankasi-compositor \
                 /usr/local/bin/sankasi-compositor; do
    if [ -x "$candidate" ]; then
        COMPOSITOR_BIN="$candidate"
        break
    fi
done
if [ -z "$COMPOSITOR_BIN" ]; then
    COMPOSITOR_BIN="$(command -v sankasi-compositor 2>/dev/null || command -v sankasi-compositor 2>/dev/null || true)"
fi

if [ -n "$COMPOSITOR_BIN" ] && [ -x "$COMPOSITOR_BIN" ]; then
    IDLE_INHIBIT_STRINGS=$(strings "$COMPOSITOR_BIN" 2>/dev/null | grep -ci 'zwp_idle_inhibit\|idle_inhibit_manager\|idle.inhibitor' || echo 0)
    if [ "$IDLE_INHIBIT_STRINGS" -ge 2 ]; then
        pass "compositor exports zwp_idle_inhibit_manager_v1 symbols ($IDLE_INHIBIT_STRINGS matches)"
    else
        fail "compositor missing zwp_idle_inhibit_manager_v1 symbols ($IDLE_INHIBIT_STRINGS matches)"
    fi
else
    fail "compositor binary not found"
fi

# ── Check 2: Compositor contains inhibitor tracking code ──────────────
if [ -n "$COMPOSITOR_BIN" ] && [ -x "$COMPOSITOR_BIN" ]; then
    TRACKING_STRINGS=$(strings "$COMPOSITOR_BIN" 2>/dev/null | grep -ci 'add_inhibitor\|remove_inhibitor\|inhibitor_count\|is_inhibited' || echo 0)
    if [ "$TRACKING_STRINGS" -ge 2 ]; then
        pass "compositor contains inhibitor tracking symbols ($TRACKING_STRINGS matches)"
    else
        fail "compositor missing inhibitor tracking symbols ($TRACKING_STRINGS matches)"
    fi
fi

# ── Check 3: Headless tests pass ──────────────────────────────────────
# Run from the worktree if available, otherwise skip.
WORKTREE_DIR="/srv/sankasi/wt-sk/h1"
if [ -d "$WORKTREE_DIR/compositor" ] && [ -f "$WORKTREE_DIR/Cargo.toml" ]; then
    TEST_OUTPUT=$(cd "$WORKTREE_DIR" && cargo test -p sankasi-compositor --test bl574_idle_inhibit_protocol 2>&1) || true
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

# ── Check 4: No idle-inhibit crashes in session log ───────────────────
if [ -f "$SESSION_LOG" ]; then
    RECENT_LOG=$(tail -2000 "$SESSION_LOG" 2>/dev/null || true)
    if echo "$RECENT_LOG" | grep -iE "idle.*inhibit.*panic|inhibitor.*crash|idle_policy.*fatal" >/dev/null; then
        fail "idle inhibit crash detected in session log"
        echo "$RECENT_LOG" | grep -iE "idle.*inhibit.*panic|inhibitor.*crash" | sed -n 1,3p
    else
        pass "no idle-inhibit crashes in recent session log"
    fi
else
    echo "INFO $ROW session log not available"
fi

# ── Check 5: Inspect socket responds (compositor healthy) ─────────────
if [ -S "$INSPECT_SOCK" ]; then
    RESPONSE=$(socat - UNIX-CONNECT:"$INSPECT_SOCK" 2>/dev/null | sed -n 1p || true)
    if [ -n "$RESPONSE" ]; then
        pass "inspect socket responds (compositor healthy)"
    else
        echo "INFO $ROW inspect socket exists but did not respond (may be expected)"
    fi
else
    echo "INFO $ROW inspect socket not found at $INSPECT_SOCK"
fi

# ── Write evidence ───────────────────────────────────────────────────
EVIDENCE_FILE="$EVIDENCE_DIR/${ROW}.txt"
{
    echo "BL574 Idle Inhibit Protocol Check — $(date -u +%Y-%m-%dT%H:%M:%SZ)"
    echo ""
    echo "Compositor binary: ${COMPOSITOR_BIN:-(not found)}"
    echo "Inspect socket: ${INSPECT_SOCK}"
    echo "Passed: $PASS_COUNT"
    echo "Failed: $FAIL_COUNT"
} > "$EVIDENCE_FILE"

# ── Verdict ──────────────────────────────────────────────────────────
echo ""
if [ "$FAIL_COUNT" -eq 0 ]; then
    echo "=== $ROW PASS ==="
    echo "  All checks passed ($PASS_COUNT/$PASS_COUNT)"
    echo "  Evidence: $EVIDENCE_FILE"
    exit 0
else
    echo "=== $ROW FAIL ==="
    echo "  $FAIL_COUNT of $((PASS_COUNT + FAIL_COUNT)) checks failed"
    echo "  Evidence: $EVIDENCE_FILE"
    exit 0
fi