#!/usr/bin/env bash
# Coordinator-only live frames: same window, resting / hovered / inactive.
# Headless builder tests run separately through the required the build host Cargo wrapper.
set -uo pipefail
case "${1:-live}" in
    live|--live) ;;
    headless|--headless)
        echo 'FAIL BL666 headless mode moved to WS1: cargo test -p sankasi-compositor --test bl666_wn1_hover_inactive'
        exit 2 ;;
    *) echo 'FAIL BL666 usage: check-bl666-titlebar-button-states.sh [--live]'; exit 2 ;;
esac
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
for library in pc3-input-lock.sh work-area.sh wn_frame_lib.py; do
    if ! test -f "$SCRIPT_DIR/$library"; then
        echo "FAIL BL666 missing check library: $library"
        exit 1
    fi
done
. "$SCRIPT_DIR/pc3-input-lock.sh"
. "$SCRIPT_DIR/work-area.sh"
exec python3 "$SCRIPT_DIR/bl666-button-check.py"
