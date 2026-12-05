#!/usr/bin/env bash
# BL4237: discover the compositor's XWayland DISPLAY dynamically.
#
# The the test machine check scripts previously hardcoded DISPLAY=:0 or left it unset,
# causing xterm-based checks to fail with "DISPLAY is not set" or the
# window not appearing in the inspect socket. This helper reads the actual
# XWayland display from /tmp/.X11-unix/X<n> (the single socket created by
# the compositor's XWayland instance) and exports DISPLAY if not already set.
#
# Usage: source this file early in your script, after setting WAYLAND_DISPLAY.
#   . "${SCRIPT_DIR}/pc3-xwayland-display.sh"
#
# If DISPLAY is already set in the environment, this is a no-op.
# If no X11 socket exists, DISPLAY is left unset (the caller should handle
# that case — typically by reporting FAIL).

if [ -z "${DISPLAY:-}" ]; then
    # Find the XWayland socket. The compositor creates exactly one /tmp/.X11-unix/X<n>.
    _xsocket=""
    for _xs in /tmp/.X11-unix/X*; do
        if [ -S "$_xs" ]; then
            _xsocket="$_xs"
            break
        fi
    done
    if [ -n "$_xsocket" ]; then
        _xnum="${_xsocket##*/X}"
        export DISPLAY=":${_xnum}"
    fi
    unset _xsocket _xnum
fi