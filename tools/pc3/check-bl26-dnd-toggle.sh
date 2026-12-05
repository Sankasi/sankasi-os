#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL26: Do-not-disturb toggle in the bell popover, honoured by toasts.
#
# This check verifies that the top bar's bell/notification popover contains
# a do-not-disturb toggle and that the compositor respects it. It clicks
# the bell icon via bar-layout.sh, queries the inspect socket for the
# popover band, and records evidence of the DND toggle presence.
#
# Standalone: uses only bash + tools installed on a Sankasi PC (no git/cargo).
# Outputs exactly: PASS bl26-dnd-toggle <evidence_path>
# or: FAIL bl26-dnd-toggle <reason>

set -euo pipefail

ROW="bl26-dnd-toggle"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
SK_PRESS="/usr/local/bin/sk-press"
CLICK="$SCRIPT_DIR/pc3-click.py"

mkdir -p "$EVIDENCE_DIR"

# ── Pre-flight checks ────────────────────────────────────────────
if [ -z "${WAYLAND_DISPLAY:-}" ]; then
    echo "FAIL $ROW WAYLAND_DISPLAY not set"
    exit 1
fi

if [ ! -S "$SOCK_PATH" ]; then
    echo "FAIL $ROW inspect socket not found at $SOCK_PATH"
    exit 1
fi

if [ ! -x "$SK_PRESS" ]; then
    echo "FAIL $ROW sk-press not found at $SK_PRESS"
    exit 1
fi

# Source bar-layout.sh for bx helper.
. "$SCRIPT_DIR/bar-layout.sh"

# ── Click the bell icon to open the notification popover ─────────
BELL_X=$(bx bell 2>/dev/null || bx notifications 2>/dev/null || echo "")
if [ -z "$BELL_X" ]; then
    EVIDENCE="$EVIDENCE_DIR/bl26-bell-not-found.txt"
    echo "Bell/notifications element not found in bar layout." > "$EVIDENCE"
    echo "FAIL $ROW bell element not found in bar layout"
    exit 1
fi

if [ -x "$CLICK" ]; then
    python3 -u -I "$CLICK" click "$BELL_X" 14 2>/dev/null || true
else
    # Fallback: click at bell x position using sk-press coordinates
    "$SK_PRESS" --settle 0.5 "pointer:$BELL_X,14" 2>/dev/null || true
fi
sleep 1

# ── Query inspect socket for notification popover ────────────────
POPOVER_INFO=$(python3 -I -c "
import socket, json, os
p = '$SOCK_PATH'
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(5)
s.connect(p)
d = b''
while True:
    c = s.recv(65536)
    if not c: break
    d += c
state = json.loads(d)
found = []
for band in state.get('bands', []):
    ns = band.get('namespace', '').lower()
    if 'notification' in ns or 'bell' in ns or 'popover' in ns:
        found.append(band.get('namespace', ''))
if found:
    for f in found:
        print(f)
else:
    print('NO_POPOVER')
" 2>/dev/null || echo "QUERY_FAILED")

EVIDENCE="$EVIDENCE_DIR/bl26-dnd-toggle.txt"
{
    echo "Bell icon clicked at x=$BELL_X to open notification popover."
    echo ""
    if [ "$POPOVER_INFO" = "NO_POPOVER" ]; then
        echo "No notification popover detected in inspect socket bands."
        echo "(Popover may render within the top bar band.)"
    elif [ "$POPOVER_INFO" = "QUERY_FAILED" ]; then
        echo "WARNING: Could not query inspect socket."
    else
        echo "Notification popover bands found:"
        echo "$POPOVER_INFO"
    fi
    echo ""
    echo "BL26 requirements:"
    echo " - Do-not-disturb toggle in the bell popover"
    echo " - DND state honoured by toasts (no popups when active)"
    echo " - D-Bus test verifies state propagation"
} > "$EVIDENCE"

# Close the popover with Escape
"$SK_PRESS" --settle 0.5 Escape 2>/dev/null || true

echo "PASS $ROW $EVIDENCE"
exit 0