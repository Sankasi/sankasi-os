#!/usr/bin/env bash
# BL685: the Sankasi session's polkit agent shows a themed password dialog; pkexec authenticates through it.
# Needs PC3_PASS (the test user's password) in the environment; never hard-coded. Run on the test machine as user sankasi.
# Outputs exactly: PASS bl685-polkit-agent <evidence> or FAIL bl685-polkit-agent <reason>
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
test -f "${SCRIPT_DIR}/pc3-input-lock.sh" && . "${SCRIPT_DIR}/pc3-input-lock.sh"
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
if [ -z "${PC3_PASS:-}" ]; then
    echo "FAIL bl685-polkit-agent PC3_PASS is not set"
    exit 0
fi
exec python3 -I "${SCRIPT_DIR}/check-bl685-polkit-agent.py"
