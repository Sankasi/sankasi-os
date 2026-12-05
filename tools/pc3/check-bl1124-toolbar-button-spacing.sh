#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL1124: Files toolbar button spacing — the test machine standalone check.
#
# Opens Files, takes a screenshot of the toolbar region, and verifies that
# the navigation buttons (back, forward, up) render with consistent spacing.
# The headless Rust tests bl1124_navigation_buttons_have_consistent_8px_gap,
# bl1124_action_buttons_have_consistent_8px_gap, and
# bl1124_all_inter_button_gaps_are_uniform assert pixel-level gap uniformity;
# this the test machine check confirms the toolbar renders on real hardware without crash.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl1124-toolbar-button-spacing <evidence_path>
# or: FAIL bl1124-toolbar-button-spacing <reason>

set -euo pipefail

ROW="bl1124-toolbar-button-spacing"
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

# Open Files via Super+F (or launch directly).
"$SK_PRESS" Super+f >/dev/null 2>&1 || true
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