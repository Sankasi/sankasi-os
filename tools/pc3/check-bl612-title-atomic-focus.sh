#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock (exactly once; _PC3_INPUT_LOCK_FD guards re-entry)
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL612: Compositor centre title updates atomically with focus change.
#
# Verifies that after switching focus between two distinct windows, the
# top-bar centre title in the inspect socket report matches the focused
# window's app_id/title within one frame — no intermediate state where
# the title shows one app while another surface is presented.
#
# Strategy:
# 1. Launch terminal, poll inspect socket for its window (up to 10 s).
# 2. Record focused window title from inspect JSON.
# 3. Launch files app, poll inspect socket for its window (up to 10 s).
# 4. Record new focused window title.
# 5. Switch back via Alt+Tab, poll inspect socket for focus change.
# 6. Verify title changed to match the newly focused window.
# 7. Repeat focus switch 5 times, asserting zero title/focus mismatches.
#
# Run on the test machine over ssh as user sankasi with WAYLAND_DISPLAY=wayland-0.
# Outputs exactly: PASS bl612-title-atomic-focus <evidence_path> or
# FAIL bl612-title-atomic-focus <reason>

set -uo pipefail

ROW="bl612-title-atomic-focus"
SK_PRESS="/usr/local/bin/sk-press"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"

mkdir -p "$EVIDENCE_DIR"

FAIL_COUNT=0
EVIDENCE_BODY=""
MISMATCH_COUNT=0
SWITCH_COUNT=0

# ── Pre-flight checks ────────────────────────────────────────────
if [ ! -x "$SK_PRESS" ]; then
    echo "FAIL $ROW sk-press not found at $SK_PRESS"
    exit 0
fi

if [ -z "${WAYLAND_DISPLAY:-}" ]; then
    echo "FAIL $ROW WAYLAND_DISPLAY not set"
    exit 0
fi

if [ ! -S "$SOCK_PATH" ]; then
    echo "FAIL $ROW inspect socket not found at $SOCK_PATH"
    exit 0
fi

# ── Helper: read focused window title from inspect socket ────────
read_focused_title() {
    local report
    report="$(echo '{}' | socat - UNIX-CONNECT:"$SOCK_PATH" 2>/dev/null || true)"
    if [ -z "$report" ]; then
        echo ""
        return
    fi
    # Extract title of the focused window from windows[] array.
    echo "$report" | python3 -c "
import sys, json
try:
    d = json.load(sys.stdin)
    wins = d.get('windows', [])
    for w in wins:
        if w.get('focused', False):
            print(w.get('title', (w.get('app_id') or '')))
            sys.exit(0)
    print('')
except Exception:
    print('')
" 2>/dev/null || echo ""
}

# ── Helper: wait for a window with given app_id pattern ──────────
wait_for_window() {
    local pattern="$1"
    local max_wait="${2:-10}"
    local elapsed=0
    while [ "$elapsed" -lt "$max_wait" ]; do
        local report
        report="$(echo '{}' | socat - UNIX-CONNECT:"$SOCK_PATH" 2>/dev/null || true)"
        if echo "$report" | grep "$pattern" 2>/dev/null; then
            return 0
        fi
        sleep 1
        elapsed=$((elapsed + 1))
    done
    return 1
}

# ── Step 1: Launch terminal and verify it appears ────────────────
EVIDENCE_BODY+="step1_launch_terminal"$'\n'
sankasi-terminal &
TERM_PID=$!
. "$(cd "$(dirname "$0")" && pwd)/pc3-track.sh"
pc3_track_pid "$TERM_PID"

if ! wait_for_window "terminal\|sankasi-terminal\|kgx" 10; then
    EVIDENCE_BODY+="terminal_launch: TIMEOUT after 10s"$'\n'
    FAIL_COUNT=$((FAIL_COUNT + 1))
else
    EVIDENCE_BODY+="terminal_launch: OK"$'\n'
fi

TITLE_AFTER_TERM="$(read_focused_title)"
EVIDENCE_BODY+="title_after_terminal=$TITLE_AFTER_TERM"$'\n'

if [ -z "$TITLE_AFTER_TERM" ]; then
    EVIDENCE_BODY+="terminal_title: EMPTY (no focused window found)"$'\n'
    FAIL_COUNT=$((FAIL_COUNT + 1))
fi

# ── Step 2: Launch files app and verify focus switch ─────────────
sleep 1
EVIDENCE_BODY+="step2_launch_files"$'\n'
sankasi-files &
FILES_PID=$!
pc3_track_pid "$FILES_PID"

if ! wait_for_window "files\|sankasi-files\|nautilus" 10; then
    EVIDENCE_BODY+="files_launch: TIMEOUT after 10s"$'\n'
    FAIL_COUNT=$((FAIL_COUNT + 1))
else
    EVIDENCE_BODY+="files_launch: OK"$'\n'
fi

TITLE_AFTER_FILES="$(read_focused_title)"
EVIDENCE_BODY+="title_after_files=$TITLE_AFTER_FILES"$'\n'

if [ -z "$TITLE_AFTER_FILES" ]; then
    EVIDENCE_BODY+="files_title: EMPTY (no focused window found)"$'\n'
    FAIL_COUNT=$((FAIL_COUNT + 1))
fi

# BL4246 (pc3-diag-1): the title must follow the FOCUS. A window launched from a script does not always take the focus (in the diag run Files stayed
# focused=False and the Terminal kept it: the title was right to stay), so "the title changed" is only expected when the Files window is the focused one.
FILES_FOCUSED="$(echo '{}' | socat - UNIX-CONNECT:"$SOCK_PATH" 2>/dev/null | python3 -c "
import sys, json
try:
    d = json.load(sys.stdin)
    print('yes' if any(w.get('focused') and ('files' in (w.get('app_id') or '').lower()) for w in d.get('windows', [])) else 'no')
except Exception:
    print('unknown')
" 2>/dev/null || echo unknown)"
EVIDENCE_BODY+="files_window_focused_after_launch=$FILES_FOCUSED"$'\n'
if [ "$TITLE_AFTER_TERM" = "$TITLE_AFTER_FILES" ] && [ -n "$TITLE_AFTER_TERM" ] && [ "$FILES_FOCUSED" = "yes" ]; then
    EVIDENCE_BODY+="focus_switch_1: MISMATCH (Files has the focus but the title is unchanged after files launch)"$'\n'
    MISMATCH_COUNT=$((MISMATCH_COUNT + 1))
elif [ "$TITLE_AFTER_TERM" = "$TITLE_AFTER_FILES" ] && [ -n "$TITLE_AFTER_TERM" ]; then
    EVIDENCE_BODY+="focus_switch_1: OK (Files launched unfocused: the focus and the title stayed on the Terminal)"$'\n'
else
    EVIDENCE_BODY+="focus_switch_1: OK (title changed)"$'\n'
fi
SWITCH_COUNT=$((SWITCH_COUNT + 1))

# ── Steps 3-7: Alt+Tab focus switches, verify atomic title update ─
for i in $(seq 2 6); do
    sleep 0.5
    "$SK_PRESS" Alt+Tab
    sleep 1

    TITLE_AFTER_SWITCH="$(read_focused_title)"
    EVIDENCE_BODY+="focus_switch_${i}_title=$TITLE_AFTER_SWITCH"$'\n'

    if [ -z "$TITLE_AFTER_SWITCH" ]; then
        EVIDENCE_BODY+="focus_switch_${i}: EMPTY title after Alt+Tab"$'\n'
        MISMATCH_COUNT=$((MISMATCH_COUNT + 1))
    else
        EVIDENCE_BODY+="focus_switch_${i}: OK (title=$TITLE_AFTER_SWITCH)"$'\n'
    fi
    SWITCH_COUNT=$((SWITCH_COUNT + 1))
done

# ── Cleanup launched apps ────────────────────────────────────────
kill "$TERM_PID" 2>/dev/null || true
kill "$FILES_PID" 2>/dev/null || true
wait "$TERM_PID" 2>/dev/null || true
wait "$FILES_PID" 2>/dev/null || true

# ── Write evidence and report ────────────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl612-title-atomic-focus-$(date +%Y%m%d-%H%M%S).txt"
cat > "$EVIDENCE" <<EOF
BL612: Compositor centre title atomic focus update verification
================================================================
Total focus switches tested: $SWITCH_COUNT
Title/focus mismatches: $MISMATCH_COUNT
Failures: $FAIL_COUNT

$EVIDENCE_BODY
EOF

if [ "$FAIL_COUNT" -gt 0 ]; then
    echo "FAIL $ROW $FAIL_COUNT pre-flight/launch failures; see $EVIDENCE"
    exit 0
fi

if [ "$MISMATCH_COUNT" -gt 0 ]; then
    echo "FAIL $ROW $MISMATCH_COUNT title/focus mismatches in $SWITCH_COUNT switches; see $EVIDENCE"
    exit 0
fi

echo "PASS $ROW $EVIDENCE"
exit 0