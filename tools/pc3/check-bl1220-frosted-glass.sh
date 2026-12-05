#!/usr/bin/env bash
# Coordinator-only live check of the bright-wallpaper plateau regression.
set -uo pipefail
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
test -f "$SCRIPT_DIR/pc3-input-lock.sh" || { echo 'FAIL BL1220 missing input-lock library'; exit 1; }
. "$SCRIPT_DIR/pc3-input-lock.sh"
python3 "$SCRIPT_DIR/bright-glass-check.py"
