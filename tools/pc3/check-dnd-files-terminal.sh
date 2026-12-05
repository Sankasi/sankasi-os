#!/usr/bin/env bash
# BL867: a real drag of a file from Files into Terminal pastes its path, and a drag that rests on a folder in Files opens it
# (spring-loaded folders). Real pointer input (sk-click drag), effects read from Files' debug log and from what the shell wrote.
# Run on the test machine as user sankasi. Outputs exactly: PASS dnd-files-terminal <evidence> or FAIL dnd-files-terminal <reason>
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
test -f "${SCRIPT_DIR}/pc3-input-lock.sh" && . "${SCRIPT_DIR}/pc3-input-lock.sh"
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
exec python3 -I "${SCRIPT_DIR}/check-dnd-files-terminal.py"
