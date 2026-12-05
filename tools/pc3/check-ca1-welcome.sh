#!/usr/bin/env bash
# CA1 / Welcome: the first-run flow works with the keyboard, saves each step to desktop.json (keeping unknown keys),
# and writes its done marker. Hermetic: the wizard runs with a temporary HOME (so the real desktop.json is never touched)
# and the installer's first-boot marker is created for the run and removed again.
# Run on the test machine as user sankasi. Outputs exactly: PASS ca1-welcome <evidence> or FAIL ca1-welcome <reason>
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
test -f "${SCRIPT_DIR}/pc3-input-lock.sh" && . "${SCRIPT_DIR}/pc3-input-lock.sh"
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
exec python3 -I "${SCRIPT_DIR}/check-ca1-welcome.py"
