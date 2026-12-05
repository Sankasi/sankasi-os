#!/usr/bin/env bash
# AS4: the Store's Updates tab lists apt's upgradable packages (count and names compared with
# `apt list --upgradable`). CHECK_AS4_APPLY=1 also clicks Update All. Run on the test machine as user sankasi.
# Outputs exactly: PASS as4-updates <evidence> or FAIL as4-updates <reason>
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
test -f "${SCRIPT_DIR}/pc3-input-lock.sh" && . "${SCRIPT_DIR}/pc3-input-lock.sh"
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
exec python3 -I "${SCRIPT_DIR}/check-as4-updates.py"
