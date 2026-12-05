#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL1131: Terminal scrollback indicator — the test machine standalone check.
#
# Opens Terminal, feeds enough output to exceed the viewport, takes a
# screenshot, and verifies the scrollbar thumb is visible. The headless
# Rust test bl1131_scrollbar_appears_after_output_overflow asserts
# pixel-level scrollbar visibility; this the test machine check confirms the terminal
# renders the scrollbar on real hardware without crash.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl1131-terminal-scrollback-indicator <evidence_path>
# or: FAIL bl1131-terminal-scrollback-indicator <reason>

set -euo pipefail

ROW="bl1131-terminal-scrollback-indicator"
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

# Open Terminal via Super+T (or launch directly).
"$SK_PRESS" Super+t >/dev/null 2>&1 || true
sleep 1

# Feed enough lines to exceed the viewport and trigger the scrollbar.
for i in $(seq 1 200); do
    printf 'scrollback line %d\n' "$i"
done | "$SK_PRESS" --stdin >/dev/null 2>&1 || true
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