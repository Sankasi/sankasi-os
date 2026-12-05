#!/usr/bin/env bash
# Coordinator-only live measurement; builders run the pixel-analyzer unit tests.
set -euo pipefail
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
for library in pc3-input-lock.sh work-area.sh xwayland-map-ssd.py; do
    if ! test -f "$SCRIPT_DIR/$library"; then
        echo "FAIL BL666 missing check library: $library"
        exit 1
    fi
done
. "$SCRIPT_DIR/pc3-input-lock.sh"
. "$SCRIPT_DIR/work-area.sh"
export OUT_W WORK_Y WORK_H
exec python3 -I "$SCRIPT_DIR/titlebar-state-pixels.py"
