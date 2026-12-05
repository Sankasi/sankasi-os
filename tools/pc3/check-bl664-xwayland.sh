#!/usr/bin/env bash
# BL664: observe two real xterm maps and their SSD controls; never infer support from strings.
set -euo pipefail
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
if ! test -f "$SCRIPT_DIR/pc3-input-lock.sh"; then
    echo 'FAIL bl664-xwayland input lock library missing'
    exit 1
fi
. "$SCRIPT_DIR/pc3-input-lock.sh"
exec python3 -I "$SCRIPT_DIR/xwayland-map-ssd.py"
