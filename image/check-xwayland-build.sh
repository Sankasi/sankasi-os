#!/usr/bin/env bash
# BL622/BL664: both package formats must ship the real Wayland/XWM code.
set -euo pipefail
if [ "$#" -ne 1 ]; then
    echo "usage: check-xwayland-build.sh <sankasi-compositor binary>" >&2
    exit 2
fi
binary="$1"
# Read the file directly: strings | grep -q can fail on SIGPIPE under pipefail.
if [ ! -f "$binary" ] || [ ! -x "$binary" ] || ! grep -qaF -- "BL664: XWayland started on demand" "$binary"; then
    echo "XWayland build check: $binary is missing or lacks XWayland support; build the compositor with the default wayland feature." >&2
    exit 1
fi
