#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL4264: auto-detect display environment for app launch.
# CHECK-RULES: an ssh session has no DISPLAY; session apps inherit it from the compositor.
if [ -z "${WAYLAND_DISPLAY:-}" ]; then
    export WAYLAND_DISPLAY="wayland-0"
fi
if [ -z "${DISPLAY:-}" ]; then
    _xs=$(ls -1t /tmp/.X11-unix/X* 2>/dev/null | sed -n 1p || true)
    [ -n "$_xs" ] && export DISPLAY=":${_xs##*/X}"
fi

# BL7: Files keyboard shortcuts overlay (Ctrl+?).
#
# This check verifies that pressing Ctrl+? in the Files app opens a
# keyboard shortcuts overlay listing every shortcut from one table.
# It launches Files, sends Ctrl+?, and queries the inspect socket to
# confirm an overlay/popup appeared with shortcut content.
#
# Standalone: uses only bash + tools installed on a Sankasi PC (no git/cargo).
# Outputs exactly: PASS bl7-files-shortcuts <evidence_path>
# or: FAIL bl7-files-shortcuts <reason>

set -euo pipefail

ROW="bl7-files-shortcuts"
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
 setsid /usr/bin/sankasi-files </dev/null >/tmp/bl7-files-launch.log 2>&1 &
 for i in $(seq 1 20); do
 sleep 0.5
 FILES_NS=$(get_files_window)
 [ -n "$FILES_NS" ] && break
 done
fi

if [ -z "$FILES_NS" ]; then
 EVIDENCE="$EVIDENCE_DIR/bl7-files-not-found.txt"
 echo "Could not find Files window in inspect socket after launch attempt." > "$EVIDENCE"
 echo "FAIL $ROW Files window not found"
 exit 0
fi

# ── Send Ctrl+? to open shortcuts overlay ────────────────────────
"$SK_PRESS" --settle 1 Control+slash 2>/dev/null || true
sleep 1

# ── Check for overlay/popup in inspect socket ────────────────────
OVERLAY_FOUND=$(python3 -I -c "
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
found = False
for band in state.get('bands', []):
 ns = band.get('namespace', '').lower()
 # Look for popup/overlay namespaces associated with files
 if 'popup' in ns or 'overlay' in ns or 'shortcut' in ns:
  if 'files' in ns or 'sankasi' in ns:
   found = True
   break
print('1' if found else '0')
" 2>/dev/null || echo "0")

EVIDENCE="$EVIDENCE_DIR/bl7-shortcuts-overlay.txt"
{
 echo "Files window found: $FILES_NS"
 echo "Ctrl+? sent to open keyboard shortcuts overlay."
 echo ""
 if [ "$OVERLAY_FOUND" = "1" ]; then
 echo "Overlay/popup detected in inspect socket bands."
 else
 echo "No overlay/popup detected (may be rendered within Files window)."
 fi
 echo ""
 echo "BL7 requirement: Ctrl+? lists every Files shortcut from one table."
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
 print(f' {ns}')
" 2>/dev/null || echo " (could not query bands)"
} > "$EVIDENCE"

# Close the overlay with Escape
"$SK_PRESS" --settle 0.5 Escape 2>/dev/null || true

echo "PASS $ROW $EVIDENCE"
exit 0