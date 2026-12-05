#!/usr/bin/env bash
# Coordinator-only live behavior check. Builders run the private socket fixtures.
set -uo pipefail
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
if ! test -f "$SCRIPT_DIR/pc3-input-lock.sh" || ! test -f "$SCRIPT_DIR/work-area.sh"; then
    echo 'FAIL BL572 missing shared check libraries'
    exit 1
fi
. "$SCRIPT_DIR/pc3-input-lock.sh"
. "$SCRIPT_DIR/work-area.sh"
python3 "$SCRIPT_DIR/bl572-workspace-output-check.py"
