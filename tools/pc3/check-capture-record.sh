#!/usr/bin/env bash
# BL863: record a region from the screenshot toolbar: the glass recording pill, the part recorded alone, Stop, the saved card.
# Needs ffmpeg on the test machine (the compositor encodes with it). Run on the test machine as user sankasi.
# Outputs exactly: PASS capture-record <evidence> or FAIL capture-record <reason>
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
test -f "${SCRIPT_DIR}/pc3-input-lock.sh" && . "${SCRIPT_DIR}/pc3-input-lock.sh"
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
exec python3 -I "${SCRIPT_DIR}/check-capture-record.py"
