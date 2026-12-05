#!/usr/bin/env bash
# AS3: install a small real Debian package through the App Store UI with real clicks, assert dpkg shows
# it installed, remove it through the UI, assert it is gone. Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS as3-install-remove <evidence> or FAIL as3-install-remove <reason + store.log tail>
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
test -f "${SCRIPT_DIR}/pc3-input-lock.sh" && . "${SCRIPT_DIR}/pc3-input-lock.sh"
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
exec python3 -I "${SCRIPT_DIR}/check-as3-install-remove.py"
