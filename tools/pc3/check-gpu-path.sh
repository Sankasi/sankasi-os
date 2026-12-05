#!/usr/bin/env bash
# BL506: coordinator-run GPU deployment check. No configuration changes.
# --headless (default): assess existing session-log evidence under the input lock.
# --live: move the pointer, then require a NEW motion/GPU counter sample.
# --log FILE: offline fixture/log analysis, with no lock, socket or input access.
set -uo pipefail
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
SESSION_LOG="${SANKASI_SESSION_LOG:-$HOME/.local/state/sankasi/session.log}"
EVIDENCE_DIR="${SANKASI_EVIDENCE_DIR:-$HOME/.local/state/sankasi/evidence}"
MODE="${1:---headless}"
fail() { echo "FAIL BL506 $*"; exit 1; }
case "$MODE" in
    headless|--headless|live|--live) [ "$#" -le 1 ] || fail "unexpected arguments" ;;
    --log) [ "$#" -eq 2 ] || fail "usage: --log FILE"; SESSION_LOG="$2" ;;
    *) fail "unknown mode '$MODE' (use --headless, --live or --log FILE)" ;;
esac
if [ "$MODE" != --log ]; then
    test -f "$SCRIPT_DIR/pc3-input-lock.sh" || fail "input lock library missing"
    . "$SCRIPT_DIR/pc3-input-lock.sh"
fi
mkdir -p "$EVIDENCE_DIR" || fail "cannot create evidence directory"
EVIDENCE=$(mktemp "$EVIDENCE_DIR/BL506-gpu-XXXXXX.json") || fail "cannot create evidence file"
test -f "$SESSION_LOG" || fail "session log not found at $SESSION_LOG"
AFTER=0
case "$MODE" in
    live|--live)
        # The work-area helper only reads the documented compositor inspect socket.
        test -f "$SCRIPT_DIR/work-area.sh" || fail "work-area library missing"
        . "$SCRIPT_DIR/work-area.sh"
        AFTER=$(stat -c %s "$SESSION_LOG") || fail "cannot measure session log"
        python3 "$SCRIPT_DIR/pc3-click.py" move "$((OUT_W / 2))" "$((WORK_Y + WORK_H / 2))" >/dev/null 2>&1 || fail "pointer motion failed"
        python3 "$SCRIPT_DIR/pc3-click.py" move "$((OUT_W / 2 + 8))" "$((WORK_Y + WORK_H / 2))" >/dev/null 2>&1 || fail "pointer motion failed"
        # Poll at most ten seconds. Sending input alone can never produce PASS.
        for ((attempt=0; attempt<20; attempt++)); do
            VERDICT=$(python3 "$SCRIPT_DIR/gpu-path-evidence.py" "$SESSION_LOG" --after-offset "$AFTER" --evidence "$EVIDENCE")
            result=$?
            if [ "$result" -eq 0 ]; then echo "$VERDICT"; exit 0; fi
            sleep 0.5
        done
        echo "$VERDICT"
        exit 1
        ;;
esac
exec python3 "$SCRIPT_DIR/gpu-path-evidence.py" "$SESSION_LOG" --evidence "$EVIDENCE"
