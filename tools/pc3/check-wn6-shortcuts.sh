#!/usr/bin/env bash
# WN6: every window keyboard shortcut works on the test machine and is listed in Settings.
# Presses each chord the shared table lists (crates/sankasi-shortcuts) with sk-press and
# reads the effect from the compositor inspect socket; also checks Settings lists each one.
# Run on the test machine over ssh as user sankasi with WAYLAND_DISPLAY=wayland-0. Takes a few minutes.
# Outputs exactly: PASS wn6-shortcuts <evidence> or FAIL wn6-shortcuts <failing chords and why>
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
test -f "${SCRIPT_DIR}/pc3-input-lock.sh" && . "${SCRIPT_DIR}/pc3-input-lock.sh"
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
exec python3 -I "${SCRIPT_DIR}/check-wn6-shortcuts.py"
