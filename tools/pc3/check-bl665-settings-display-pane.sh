#!/usr/bin/env bash
# Coordinator only; offline tests use private stub libraries, never the test machine.
set -euo pipefail
ROW="${SANKASI_DISPLAY_CHECK_ROW:-BL665}"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
for library in pc3-input-lock.sh work-area.sh; do
    test -f "$SCRIPT_DIR/$library" || { echo "FAIL $ROW missing shared check library $library"; exit 1; }
done
. "$SCRIPT_DIR/pc3-input-lock.sh"
. "$SCRIPT_DIR/work-area.sh"
child=
cleanup() {
    if test -n "$child"; then
        kill -TERM "$child" 2>/dev/null || true
        wait "$child" || true
    fi
    if declare -p _pc3_lock_parent >/dev/null 2>&1 &&
       test "$_pc3_lock_parent" = "$$" &&
       declare -F _pc3_cleanup_lock >/dev/null; then
        _pc3_cleanup_lock
    fi
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
trap 'exit 129' HUP
python3 "$SCRIPT_DIR/bl665-display-check.py" &
child=$!
if wait "$child"; then result=0; else result=$?; fi
child=
exit "$result"
