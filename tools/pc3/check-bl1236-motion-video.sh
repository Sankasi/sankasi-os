#!/usr/bin/env bash
# Coordinator-requested recording only. Never deploys binaries or installs packages.
set -euo pipefail
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
for lib in pc3-input-lock.sh bar-layout.sh work-area.sh; do
    test -f "$SCRIPT_DIR/$lib" || { echo "FAIL BL1236 missing $lib"; exit 1; }
done
. "$SCRIPT_DIR/pc3-input-lock.sh"
. "$SCRIPT_DIR/bar-layout.sh"
. "$SCRIPT_DIR/work-area.sh"
export BL1236_NOTIFICATION_X="$(bx notifications)"
export BL1236_BAR_Y="$BAR_CENTRE_Y"
exec python3 -I "$SCRIPT_DIR/bl1236-motion-video.py" "$@"
