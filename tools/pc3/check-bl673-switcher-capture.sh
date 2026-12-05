#!/usr/bin/env bash
# Coordinator-only; one input lock, no builder the test machine execution.
set -uo pipefail
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
for library in pc3-input-lock.sh work-area.sh bl666-button-check.py; do
    if ! test -f "$SCRIPT_DIR/$library"; then
        echo "FAIL BL673 missing check library: $library"
        exit 1
    fi
done
. "$SCRIPT_DIR/pc3-input-lock.sh"
. "$SCRIPT_DIR/work-area.sh"
exec python3 "$SCRIPT_DIR/bl673-switcher-capture.py"
