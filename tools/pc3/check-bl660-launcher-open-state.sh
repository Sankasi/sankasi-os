#!/bin/bash
# BL660: actual Super-driven trigger pixels. the test machine live mode is coordinator-run.
# Builder headless mode uses only the prescribed the build host Cargo wrapper.
set -euo pipefail
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
ROW=BL660
case "${1:---headless}" in
    headless|--headless)
        cd "$SCRIPT_DIR/../.."
        EVIDENCE_DIR="${XDG_STATE_HOME:-$HOME/.local/state}/sankasi/evidence"
        mkdir -p "$EVIDENCE_DIR"
        LOG="$EVIDENCE_DIR/bl660-headless-$(date +%Y%m%d-%H%M%S)-$$.log"
        if cargo test -p sankasi-top-bar-native --test bl660_actual_super_trigger -- --test-threads=1 >"$LOG" 2>&1 \
            && grep -E 'test result: ok\. [1-9][0-9]* passed; 0 failed; 0 ignored;' "$LOG" >/dev/null; then
            echo "PASS BL660 $LOG"
            exit 0
        fi
        echo "FAIL BL660 actual bar headless test failed; evidence=$LOG"
        exit 1
        ;;
    live|--live) ;;
    *) echo 'FAIL BL660 expected --headless or --live'; exit 1;;
esac
for library in pc3-input-lock.sh bar-layout.sh; do
    test -f "$SCRIPT_DIR/$library" || { echo "FAIL BL660 missing $library"; exit 1; }
done
. "$SCRIPT_DIR/pc3-input-lock.sh"
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
. "$SCRIPT_DIR/bar-layout.sh"
CENTER_X=$(bx appgrid)
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence/bl660-$(date +%Y%m%d-%H%M%S)-$$"
exec python3 "$SCRIPT_DIR/bl660-trigger-check.py" \
    --inspect "$XDG_RUNTIME_DIR/sankasi/compositor.sock" \
    --screenshots "$HOME/Pictures/Screenshots" --evidence "$EVIDENCE_DIR" \
    --center-x "$CENTER_X"
