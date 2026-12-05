#!/usr/bin/env bash
# AS3: the polkit password prompt on install (wrong password, right password, cancel) and the clear error for a
# package that does not exist, with a dedicated polkit rule so it does not depend on NOPASSWD. Self-contained (temporary user + rule, removed at the end); needs sudo -n.
# Run on the test machine over ssh as user sankasi. One PASS/FAIL line.
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
test -f "${SCRIPT_DIR}/pc3-input-lock.sh" && . "${SCRIPT_DIR}/pc3-input-lock.sh"
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
exec python3 -I "${SCRIPT_DIR}/check-as3-polkit-prompt.py"
