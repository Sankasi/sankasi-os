#!/usr/bin/env bash
# Files quality: every toolbar button, breadcrumb segment, path bar, search field, sort button, list header, view switch,
# New folder and the main keyboard shortcuts do something real in the running app, on the test machine. Each step clicks (or presses)
# and reads the effect from Files' own debug log (`state path=... sort=... view=... tabs=...`) and from the disk.
# Run on the test machine over ssh as user sankasi with WAYLAND_DISPLAY=wayland-0. Outputs exactly:
#   PASS files-controls <evidence dir> (...)   or   FAIL files-controls <step: reason; ...>
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
test -f "${SCRIPT_DIR}/pc3-input-lock.sh" && . "${SCRIPT_DIR}/pc3-input-lock.sh"
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
exec python3 -I "${SCRIPT_DIR}/check-files-controls.py"
