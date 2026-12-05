#!/usr/bin/env bash
# BL404: coordinator runs live shortcuts, owned-window moves, and the workspace chooser.
set -uo pipefail
ROW=BL404
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
for library in pc3-input-lock.sh bar-layout.sh; do
    test -f "$SCRIPT_DIR/$library" || { echo "FAIL $ROW missing $library"; exit 1; }
done
. "$SCRIPT_DIR/pc3-input-lock.sh"
. "$SCRIPT_DIR/bar-layout.sh"
if ! appgrid_x=$(bx appgrid); then
    printf '%s\n' "$appgrid_x"
    exit 1
fi
python3 "$SCRIPT_DIR/workspaces-check.py" --appgrid-x "$appgrid_x" --bar-y "$BAR_CENTRE_Y"
