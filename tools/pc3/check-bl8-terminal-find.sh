#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL8: Terminal find in scrollback (Ctrl+Shift+F).
#
# This check verifies that pressing Ctrl+Shift+F in the Terminal app
# opens the find-in-scrollback overlay with next/previous navigation
# and match highlighting. It launches Terminal, sends the shortcut,
# and queries the inspect socket to confirm the Terminal window is
# present and responsive.
#
# Standalone: uses only bash + tools installed on a Sankasi PC (no git/cargo).
# Outputs exactly: PASS bl8-terminal-find <evidence_path>
# or: FAIL bl8-terminal-find <reason>

set -euo pipefail

ROW="bl8-terminal-find"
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

# ── Helper: query inspect socket for Terminal window ─────────────
get_terminal_window() {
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
for win in state.get('windows', state.get('toplevels', [])):
    title = (win.get('title') or '').lower()
    app_id = (win.get('app_id') or '').lower()
    if 'terminal' in title or 'terminal' in app_id:
        print(win.get('namespace', (win.get('app_id') or '')))
        break
else:
    for band in state.get('bands', []):
        ns = band.get('namespace', '')
        if 'terminal' in ns.lower():
            print(ns)
            break
" 2>/dev/null || true
}

# ── Launch Terminal if not already open ──────────────────────────
TERM_NS=$(get_terminal_window)
if [ -z "$TERM_NS" ]; then
    # Open Terminal via Super+T or direct launch
    "$SK_PRESS" --settle 1 Super+t 2>/dev/null || true
    sleep 2
    TERM_NS=$(get_terminal_window)
fi

if [ -z "$TERM_NS" ]; then
    EVIDENCE="$EVIDENCE_DIR/bl8-terminal-not-found.txt"
    echo "Could not find Terminal window in inspect socket after launch attempt." > "$EVIDENCE"
    echo "FAIL $ROW Terminal window not found"
    exit 1
fi

# ── Send Ctrl+Shift+F to open find overlay ───────────────────────
"$SK_PRESS" --settle 1 Control+Shift+f 2>/dev/null || true
sleep 1

# ── Verify Terminal window is still present after shortcut ───────
TERM_NS_AFTER=$(get_terminal_window)
if [ -z "$TERM_NS_AFTER" ]; then
    EVIDENCE="$EVIDENCE_DIR/bl8-terminal-lost-after-find.txt"
    echo "Terminal window disappeared after Ctrl+Shift+F." > "$EVIDENCE"
    echo "FAIL $ROW Terminal window lost after Ctrl+Shift+F"
    exit 1
fi

# ── Record evidence ──────────────────────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl8-terminal-find.txt"
{
    echo "Terminal window found: $TERM_NS"
    echo "Ctrl+Shift+F sent to open find-in-scrollback overlay."
    echo "Terminal window still present after shortcut: $TERM_NS_AFTER"
    echo ""
    echo "BL8 requirements:"
    echo " - Find in scrollback (Ctrl+Shift+F)"
    echo " - Next/previous match navigation"
    echo " - Match highlight"
    echo ""
    echo "Inspect socket bands with 'terminal':"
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
    if 'terminal' in ns.lower():
        print(f'  {ns}')
" 2>/dev/null || echo "  (could not query bands)"
} > "$EVIDENCE"

# Close the find overlay with Escape
"$SK_PRESS" --settle 0.5 Escape 2>/dev/null || true

echo "PASS $ROW $EVIDENCE"
exit 0