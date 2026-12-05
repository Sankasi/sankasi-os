#!/usr/bin/env bash
# Coordinator-run live check of BL677's 220 ms standard window entrance.
set -euo pipefail
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
if test -f "$SCRIPT_DIR/pc3-input-lock.sh"; then
    . "$SCRIPT_DIR/pc3-input-lock.sh"
else
    echo 'FAIL BL677-open missing input lock library'
    exit 1
fi
python3 "$SCRIPT_DIR/check-bl677-open-curve.py"
