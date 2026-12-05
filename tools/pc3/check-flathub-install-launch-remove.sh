#!/usr/bin/env bash
# Flathub through the Store: catalogue loaded, search finds an app, install (user installation, no password), launcher
# entry + icon exported, it launches, remove. FH_APP overrides the app id (default org.gnome.Calculator). Run on the test machine over ssh as sankasi.
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
test -f "${SCRIPT_DIR}/pc3-input-lock.sh" && . "${SCRIPT_DIR}/pc3-input-lock.sh"
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
exec python3 -I "${SCRIPT_DIR}/check-flathub-install-launch-remove.py"
