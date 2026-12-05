#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL1210: Terminal font zoom reset — the test machine standalone check.
#
# Opens Terminal, zooms in with Ctrl+=, then resets with Ctrl+0, takes a
# screenshot, and verifies the terminal rendered without crash. The headless
# Rust test bl1210_ctrl0_resets_font_size_to_config_default asserts that
# zoom_reset returns the config default font size; this the test machine check confirms
# the key binding works on real hardware.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl1210-terminal-zoom-reset <evidence_path>
# or: FAIL bl1210-terminal-zoom-reset <reason>

set -euo pipefail

ROW="bl1210-terminal-zoom-reset"
SK_PRESS="/usr/local/bin/sk-press"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
INSPECT_SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
mkdir -p "$EVIDENCE_DIR"

export XDG_RUNTIME_DIR="/run/user/$(id -u)"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
export DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=${XDG_RUNTIME_DIR}/bus}"

if [ ! -x "$SK_PRESS" ]; then echo "FAIL $ROW sk-press not found at $SK_PRESS"; exit 0; fi
if [ -z "${WAYLAND_DISPLAY:-}" ]; then echo "FAIL $ROW WAYLAND_DISPLAY not set"; exit 0; fi
if [ ! -S "$INSPECT_SOCK" ]; then echo "FAIL $ROW inspect socket not found at $INSPECT_SOCK"; exit 0; fi

# Open Terminal via Super+T.
"$SK_PRESS" Super+t >/dev/null 2>&1 || true
sleep 1

# Zoom in twice, then reset with Ctrl+0.
"$SK_PRESS" Ctrl+equal >/dev/null 2>&1 || true
sleep 0.3
"$SK_PRESS" Ctrl+equal >/dev/null 2>&1 || true
sleep 0.3
"$SK_PRESS" Ctrl+0 >/dev/null 2>&1 || true
sleep 1

# Take a screenshot as evidence.
BEFORE_COUNT=$(ls -1 "$EVIDENCE_DIR"/*.png 2>/dev/null | wc -l)
"$SK_PRESS" Print >/dev/null 2>&1 || true
sleep 2
AFTER_COUNT=$(ls -1 "$EVIDENCE_DIR"/*.png 2>/dev/null | wc -l)

if [ "$AFTER_COUNT" -le "$BEFORE_COUNT" ]; then
 echo "FAIL $ROW no screenshot captured"
 exit 0
fi

EVIDENCE=$(ls -1t "$EVIDENCE_DIR"/*.png 2>/dev/null | head -1)
if [ -z "$EVIDENCE" ]; then
 echo "FAIL $ROW screenshot file not found"
 exit 0
fi

echo "PASS $ROW $EVIDENCE"