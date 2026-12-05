#!/usr/bin/env bash
# CA1: lock (loginctl lock-session and Super+L), wrong password shows an error, the right one unlocks through PAM.
# Needs PC3_PASS (the test user's password) in the environment; never hard-coded. Run on the test machine as user sankasi.
# Rule 15: pc3-input-lock.sh unlocks the session first; this check then locks it explicitly and always unlocks again.
# Outputs exactly: PASS ca1-lock-unlock <evidence> or FAIL ca1-lock-unlock <reason>
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
test -f "${SCRIPT_DIR}/pc3-input-lock.sh" && . "${SCRIPT_DIR}/pc3-input-lock.sh"
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
if [ -z "${PC3_PASS:-}" ]; then
    echo "FAIL ca1-lock-unlock PC3_PASS is not set"
    exit 0
fi
exec python3 -I "${SCRIPT_DIR}/check-ca1-lock-unlock.py"
