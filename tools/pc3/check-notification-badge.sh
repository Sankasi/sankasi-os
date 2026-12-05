#!/usr/bin/env bash
# BL546: coordinator-run badge check. It reads the native bar's actual count
# through inspect, clicks Clear all in the live notification centre, then
# requires zero count AND empty history. It never sends ClearAll itself.
set -euo pipefail
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
ROW=notification-badge
for lib in pc3-input-lock.sh bar-layout.sh sk-click.py notification-badge.py; do
    test -f "$SCRIPT_DIR/$lib" || { echo "FAIL $ROW missing $lib"; exit 1; }
done
# Acquire exactly once; this library also handles an idle-locked session.
. "$SCRIPT_DIR/pc3-input-lock.sh"
exec python3 "$SCRIPT_DIR/notification-badge.py"
