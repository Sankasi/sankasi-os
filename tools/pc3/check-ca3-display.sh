#!/usr/bin/env bash
# Legacy CA3 name, measured Display validator, one delegated input lock.
set -euo pipefail
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
test -f "$SCRIPT_DIR/check-bl665-settings-display-pane.sh" || {
    echo "FAIL CA3-Display missing measured Display check"
    exit 1
}
export SANKASI_DISPLAY_CHECK_ROW=CA3-Display
exec bash "$SCRIPT_DIR/check-bl665-settings-display-pane.sh" "$@"
