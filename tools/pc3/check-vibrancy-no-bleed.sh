#!/usr/bin/env bash
# A window's frosted sidebar (sankasi_vibrancy_v1: Settings, Files, Store) never shows the windows under it: Settings is opened over
# a Terminal and Files, its sidebar is captured (grim), then the Terminal and Files are closed and the same sidebar is captured again;
# the two must match (the test machine 26 Nov, layout-de-typed-yzy.png: the Terminal's tab text and status line showed in Settings' sidebar).
# Also reads `vibrancy` from the inspect report (the compositor's list of frosted windows) and says whether Settings is in it.
# Both captures are kept as evidence PNGs. Run on the test machine over ssh as user sankasi with WAYLAND_DISPLAY=wayland-0, through the input lock.
# Outputs exactly: PASS vibrancy-no-bleed <evidence> or FAIL vibrancy-no-bleed <reason>
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
test -f "${SCRIPT_DIR}/pc3-input-lock.sh" && . "${SCRIPT_DIR}/pc3-input-lock.sh"
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
exec python3 -I "${SCRIPT_DIR}/check-vibrancy-no-bleed.py"
