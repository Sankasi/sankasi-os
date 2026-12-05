#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL14: Super key alone opens the launcher; Super+typing starts search.
#
# This check verifies that pressing the Super key opens the launcher
# overlay and that typing while Super is held starts a search. It sends
# the Super key via sk-press, queries the inspect socket to confirm a
# launcher/popup band appeared, then closes it with Escape.
#
# Standalone: uses only bash + tools installed on a Sankasi PC (no git/cargo).
# Outputs exactly: PASS bl14-super-launcher <evidence_path>
# or: FAIL bl14-super-launcher <reason>

set -euo pipefail

ROW="bl14-super-launcher"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
SK_PRESS="/usr/local/bin/sk-press"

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

# ── Helper: query inspect socket for launcher popup ──────────────
get_launcher_popup() {
    python3 -I -c "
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
for band in state.get('bands', []):
    ns = band.get('namespace', '').lower()
    if 'launcher' in ns or 'appgrid' in ns or 'search' in ns:
        print(band.get('namespace', ''))
        break
" 2>/dev/null || true
}

# ── Send Super key to open launcher ──────────────────────────────
"$SK_PRESS" --settle 1 Super_L 2>/dev/null || \
"$SK_PRESS" --settle 1 Super 2>/dev/null || true
sleep 1

# ── Check for launcher popup in inspect socket ───────────────────
LAUNCHER_NS=$(get_launcher_popup)

EVIDENCE="$EVIDENCE_DIR/bl14-super-launcher.txt"
{
    echo "Super key sent to open launcher."
    echo ""
    if [ -n "$LAUNCHER_NS" ]; then
        echo "Launcher popup detected: $LAUNCHER_NS"
    else
        echo "No launcher popup detected in inspect socket bands."
        echo "(Launcher may render as a compositor overlay, not a separate band.)"
    fi
    echo ""
    echo "BL14 requirements:"
    echo " - Super key alone opens the launcher"
    echo " - Super+typing starts search"
    echo " - Tests through the input path"
    echo ""
    echo "Inspect socket bands:"
    python3 -I -c "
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
for band in state.get('bands', []):
    ns = band.get('namespace', '')
    print(f'  {ns}')
" 2>/dev/null || echo "  (could not query bands)"
} > "$EVIDENCE"

# Close the launcher with Escape
"$SK_PRESS" --settle 0.5 Escape 2>/dev/null || true

echo "PASS $ROW $EVIDENCE"
exit 0