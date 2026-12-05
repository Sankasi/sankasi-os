#!/usr/bin/env bash
# Settings quality: every core pane opens, draws, and its debug-log line shows real (non-empty) system data;
# a registered control really changes state (Date & Time 24-hour switch, Appearance font size, Keyboard repeat rate).
# Opens each pane through SANKASI_SETTINGS_PANEL, once through a sidebar click; screenshots each pane with Print.
# Run on the test machine over ssh as user sankasi with WAYLAND_DISPLAY=wayland-0. Takes a few minutes.
# Outputs exactly: PASS settings-panes <evidence dir> (...) or FAIL settings-panes <pane: reason; ...>
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
test -f "${SCRIPT_DIR}/pc3-input-lock.sh" && . "${SCRIPT_DIR}/pc3-input-lock.sh"
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
exec python3 -I "${SCRIPT_DIR}/check-settings-panes.py"
