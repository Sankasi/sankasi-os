#!/usr/bin/env bash
# SC7 touchpad: the test machine has NO touchpad, so this check makes a virtual multitouch touchpad with uinput (python3-evdev, through
# sudo -n like sk-press) that libinput treats as a real one, and replays a one-finger TAP and a two-finger SCROLL through it:
#   * tap_to_click (desktop.json) is switched on first; a tap on the Settings window must reach it as a click (the app's own
#     debug log has a `click at (x, y)` line, at the position the pointer was at: a tap does not move the pointer);
#   * a two-finger vertical swipe over the Keyboard pane must scroll it (the app's `controls` line gets a new RepeatRate y).
# A screenshot of each step is kept as evidence. desktop.json is restored; the virtual device goes away with the process.
# Run on the test machine over ssh as user sankasi with WAYLAND_DISPLAY=wayland-0, through the input lock.
# Outputs exactly: PASS sc7-touchpad-uinput <evidence> or FAIL sc7-touchpad-uinput <step: reason; ...>
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
test -f "${SCRIPT_DIR}/pc3-input-lock.sh" && . "${SCRIPT_DIR}/pc3-input-lock.sh"
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
exec python3 -I "${SCRIPT_DIR}/check-sc7-touchpad-uinput.py" "$@"
