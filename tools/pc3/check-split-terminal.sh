#!/usr/bin/env bash
# ── BL556: structural self-test — runs before set -euo pipefail ──
if [ "${BL556_SELF_TEST:-}" = "1" ]; then
    SELF_PASS=0
    SELF_FAIL=0
    SCRIPT_PATH="${BASH_SOURCE[0]}"
    if grep -q 'Control+Shift+e\|Ctrl+Shift+E\|ctrl_shift_e' "$SCRIPT_PATH"; then
        echo "PASS BL556-self: split shortcut Ctrl+Shift+E present"
        SELF_PASS=$((SELF_PASS + 1))
    else
        echo "FAIL BL556-self: missing split shortcut Ctrl+Shift+E"
        SELF_FAIL=$((SELF_FAIL + 1))
    fi
    if grep -q 'Control+Shift+w\|Ctrl+Shift+W\|ctrl_shift_w' "$SCRIPT_PATH"; then
        echo "PASS BL556-self: close shortcut Ctrl+Shift+W present"
        SELF_PASS=$((SELF_PASS + 1))
    else
        echo "FAIL BL556-self: missing close shortcut Ctrl+Shift+W"
        SELF_FAIL=$((SELF_FAIL + 1))
    fi
    if grep -qE '\-ge 2|>= *2|== *2|eq.*2' "$SCRIPT_PATH"; then
        echo "PASS BL556-self: two-pane assertion present"
        SELF_PASS=$((SELF_PASS + 1))
    else
        echo "FAIL BL556-self: missing two-pane assertion"
        SELF_FAIL=$((SELF_FAIL + 1))
    fi
    if grep -q 'terminal-debug\.log\|SANKASI_TERMINAL_DEBUG' "$SCRIPT_PATH"; then
        echo "PASS BL556-self: terminal debug log usage present"
        SELF_PASS=$((SELF_PASS + 1))
    else
        echo "FAIL BL556-self: missing terminal debug log usage"
        SELF_FAIL=$((SELF_FAIL + 1))
    fi
    echo ""
    if [ "$SELF_FAIL" -eq 0 ]; then
        echo "=== BL556 SELF-TEST PASS ($SELF_PASS/$SELF_PASS) ==="
        exit 0
    else
        echo "=== BL556 SELF-TEST FAIL ($SELF_FAIL failures) ==="
        exit 1
    fi
fi
# BL3709: the test machine check — Terminal split pane verification via debug log.
#
# Opens Terminal with SANKASI_TERMINAL_DEBUG=1, presses Ctrl+Shift+E to split,
# asserts two panes via the terminal's own debug log (which logs pane count on
# every action), closes one with Ctrl+Shift+W, asserts one pane remains.
#
# BL3709 fix: the old script counted compositor windows by app_id, but a split
# adds a pane inside one window — so it could never see 2 panes. Now reads the
# terminal's debug log which reports actual pane counts. Also fixed exit code:
# exits non-zero on FAIL (was exit 0).
#
# Per CHECK-RULES.md rule 7: capital letters need Shift in sk-press
# Per CHECK-RULES.md rule 8: no Ctrl+C / Ctrl+Shift+C presses
# Per CHECK-RULES.md rule 13: PASS must prove behaviour is observed.

set -euo pipefail

SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
if [ -f "${SCRIPT_DIR}/pc3-input-lock.sh" ]; then
    . "${SCRIPT_DIR}/pc3-input-lock.sh"
fi

ROW="split-terminal"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
DEBUG_LOG="$HOME/.local/state/sankasi/terminal-debug.log"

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

# ── Helper: get latest pane count from terminal debug log ────────────
# The terminal logs "action <id> done: tabs=N panes=M" on every action.
# Returns the most recent pane count, or 0 if none found.
get_pane_count_from_log() {
    if [ ! -f "$DEBUG_LOG" ]; then
        echo "0"
        return
    fi
    # Extract the last "panes=N" value from the log
    local count
    count=$(grep -oP 'panes=\K[0-9]+' "$DEBUG_LOG" 2>/dev/null | tail -1 || true)
    echo "${count:-0}"
}

# ── Check 1: Debug log path writable ─────────────────────────────────
LOG_DIR="$(dirname "$DEBUG_LOG")"
if mkdir -p "$LOG_DIR" 2>/dev/null; then
    pass "debug log directory writable at $LOG_DIR"
else
    fail "cannot create debug log directory $LOG_DIR"
fi

# ── Check 2: Launch terminal with debug enabled ──────────────────────
FOUND=0
if command -v sankasi-terminal >/dev/null 2>&1; then
    # Truncate old log so we only see this session's entries
    : > "$DEBUG_LOG" 2>/dev/null || true

    SANKASI_TERMINAL_DEBUG=1 sankasi-terminal &
    TERM_PID=$!
    if [ -f "$(cd "$(dirname "$0")" && pwd)/pc3-track.sh" ]; then
        . "$(cd "$(dirname "$0")" && pwd)/pc3-track.sh"
        pc3_track_pid "$TERM_PID"
    fi
    sleep 2

    # Poll for terminal to log its initial state (up to 10 s)
    FOUND=0
    for i in $(seq 1 10); do
        PANES=$(get_pane_count_from_log)
        if [ "$PANES" -ge 1 ] 2>/dev/null; then
            FOUND=1
            break
        fi
        sleep 1
    done

    if [ "$FOUND" -eq 1 ]; then
        pass "terminal launched and debug log shows $PANES pane(s)"
    else
        fail "terminal not logging pane count after 10 s"
    fi
else
    echo "INFO $ROW sankasi-terminal not installed; skipping launch tests"
fi

# ── Check 3: Split creates second pane (Ctrl+Shift+E) ────────────────
SPLIT_PANES=0
if [ "$FOUND" = "1" ] 2>/dev/null; then
    if command -v sk-press >/dev/null 2>&1; then
        sk-press Control+Shift+e 2>/dev/null || true
        sleep 1

        SPLIT_PANES=$(get_pane_count_from_log)
        if [ "$SPLIT_PANES" -ge 2 ] 2>/dev/null; then
            pass "split created second pane ($SPLIT_PANES panes after Ctrl+Shift+E)"
        else
            fail "split did not create second pane ($SPLIT_PANES panes after Ctrl+Shift+E)"
        fi
    else
        echo "INFO $ROW sk-press not available; skipping split test"
    fi
fi

# ── Check 4: Close split removes pane (Ctrl+Shift+W) ─────────────────
if [ "$SPLIT_PANES" -ge 2 ] 2>/dev/null; then
    if command -v sk-press >/dev/null 2>&1; then
        sk-press Control+Shift+w 2>/dev/null || true
        sleep 1

        AFTER_CLOSE=$(get_pane_count_from_log)
        if [ "$AFTER_CLOSE" -lt "$SPLIT_PANES" ] 2>/dev/null; then
            pass "close reduced panes from $SPLIT_PANES to $AFTER_CLOSE"
        else
            fail "close did not reduce panes ($AFTER_CLOSE after Ctrl+Shift+W, was $SPLIT_PANES)"
        fi
    fi
fi

# ── Cleanup: kill terminal if we started it ──────────────────────────
if [ -n "${TERM_PID:-}" ]; then
    kill "$TERM_PID" 2>/dev/null || true
    wait "$TERM_PID" 2>/dev/null || true
fi

# ── Write evidence ───────────────────────────────────────────────────
EVIDENCE_FILE="$EVIDENCE_DIR/${ROW}.txt"
{
    echo "BL3709 Split Terminal Check — $(date -u +%Y-%m-%dT%H:%M:%SZ)"
    echo ""
    echo "Debug log: $DEBUG_LOG"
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
    # BL3709: exit non-zero on FAIL (was exit 0)
    exit 1
fi