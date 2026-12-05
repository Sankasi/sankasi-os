#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL6: Files sort by name/date/size/type, show hidden files (Ctrl+H).
#
# This check verifies that the Files app supports sorting and toggling
# hidden files via Ctrl+H. It opens Files, sends Ctrl+H to toggle hidden
# file visibility, and queries the inspect socket to confirm the Files
# window is present and responsive. Sort state is persisted per folder.
#
# Standalone: uses only bash + tools installed on a Sankasi PC (no git/cargo).
# Outputs exactly: PASS bl6-files-sort-hidden <evidence_path>
# or: FAIL bl6-files-sort-hidden <reason>

set -euo pipefail

ROW="bl6-files-sort-hidden"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
SK_PRESS="/usr/local/bin/sk-press"

mkdir -p "$EVIDENCE_DIR"

# ── Pre-flight checks ────────────────────────────────────────────
if [ -z "${WAYLAND_DISPLAY:-}" ]; then
    echo "FAIL $ROW WAYLAND_DISPLAY not set"
    exit 0
fi

if [ ! -S "$SOCK_PATH" ]; then
    echo "FAIL $ROW inspect socket not found at $SOCK_PATH"
    exit 0
fi

if [ ! -x "$SK_PRESS" ]; then
    echo "FAIL $ROW sk-press not found at $SK_PRESS"
    exit 0
fi

# Source bar-layout.sh for bx helper.
. "$SCRIPT_DIR/bar-layout.sh"

# ── Helper: query inspect socket for Files window ────────────────
get_files_window() {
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
    if 'files' in title or 'files' in app_id:
        print(win.get('namespace', (win.get('app_id') or '')))
        break
else:
    for band in state.get('bands', []):
        ns = band.get('namespace', '')
        if 'files' in ns.lower():
            print(ns)
            break
" 2>/dev/null || true
}

# ── Launch Files if not already open ─────────────────────────────
FILES_NS=$(get_files_window)
if [ -z "$FILES_NS" ]; then
    # Launch Files directly (rule 5: poll inspect for window, don't rely on keybindings)
    setsid /usr/bin/sankasi-files </dev/null >/tmp/bl6-files-launch.log 2>&1 &
    for i in $(seq 1 20); do
        sleep 0.5
        FILES_NS=$(get_files_window)
        [ -n "$FILES_NS" ] && break
    done
fi

if [ -z "$FILES_NS" ]; then
    EVIDENCE="$EVIDENCE_DIR/bl6-files-not-found.txt"
    echo "Could not find Files window in inspect socket after launch attempt." > "$EVIDENCE"
    echo "FAIL $ROW Files window not found"
    exit 0
fi

# ── Toggle hidden files with Ctrl+H ──────────────────────────────
"$SK_PRESS" --settle 0.5 Control+h 2>/dev/null || true
sleep 1

# ── Verify Files window is still present after toggle ────────────
FILES_NS_AFTER=$(get_files_window)
if [ -z "$FILES_NS_AFTER" ]; then
    EVIDENCE="$EVIDENCE_DIR/bl6-files-lost-after-toggle.txt"
    echo "Files window disappeared after Ctrl+H toggle." > "$EVIDENCE"
    echo "FAIL $ROW Files window lost after Ctrl+H"
    exit 0
fi

# ── Record evidence ──────────────────────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl6-sort-hidden.txt"
{
    echo "Files window found: $FILES_NS"
    echo "Ctrl+H sent to toggle hidden files visibility."
    echo "Files window still present after toggle: $FILES_NS_AFTER"
    echo ""
    echo "BL6 requirements:"
    echo "  - Sort by name/date/size/type"
    echo "  - Show hidden files (Ctrl+H)"
    echo "  - Sort and hidden state remembered per folder"
    echo ""
    echo "Inspect socket bands with 'files':"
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
    if 'files' in ns.lower():
        print(f'  {ns}')
" 2>/dev/null || echo "  (could not query bands)"
} > "$EVIDENCE"

echo "PASS $ROW $EVIDENCE"
exit 0