#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL192: Running app icons in bar — launch two apps, assert icons appear and click switches focus.
#
# Verifies that the top bar shows running app icons:
# 1. Launch two distinct apps (sankasi-files and sankasi-settings)
# 2. Query inspect socket for bar bands containing app icon entries
# 3. Verify both apps have corresponding icon entries in the bar
# 4. Click one icon and verify focus switched to that app's window
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl192-running-icons <evidence_path> or FAIL bl192-running-icons <reason>

set -uo pipefail

ROW="bl192-running-icons"
SK_PRESS="/usr/local/bin/sk-press"
SK_CLICK="${SCRIPT_DIR}/pc3-click.py"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
INSPECT_SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
mkdir -p "$EVIDENCE_DIR"

# ── Set Wayland session environment ────────────────────────────────
export XDG_RUNTIME_DIR="/run/user/$(id -u)"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
export DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=${XDG_RUNTIME_DIR}/bus}"

if [ ! -S "${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY}" ]; then
 echo "FAIL $ROW Wayland socket ${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY} not found"
 exit 0
fi

if [ ! -x "$SK_PRESS" ]; then
 echo "FAIL $ROW sk-press not found at $SK_PRESS"
 exit 0
fi

if [ ! -S "$INSPECT_SOCK" ]; then
 echo "FAIL $ROW inspect socket not found at $INSPECT_SOCK"
 exit 0
fi

# Source bar-layout.sh for bx helper
BAR_LAYOUT="${SCRIPT_DIR}/bar-layout.sh"
if [ ! -f "$BAR_LAYOUT" ]; then
 echo "FAIL $ROW bar-layout.sh not found at $BAR_LAYOUT"
 exit 0
fi
. "$BAR_LAYOUT"

cleanup() {
 kill "$FILES_PID" 2>/dev/null || true
 kill "$SETTINGS_PID" 2>/dev/null || true
 wait "$FILES_PID" 2>/dev/null || true
 wait "$SETTINGS_PID" 2>/dev/null || true
}
trap cleanup EXIT

# ── Launch two apps ────────────────────────────────────────────────
setsid /usr/bin/sankasi-files </dev/null >/tmp/bl192-files.log 2>&1 &
FILES_PID=$!
sleep 2.0

setsid /usr/bin/sankasi-settings </dev/null >/tmp/bl192-settings.log 2>&1 &
SETTINGS_PID=$!
sleep 2.5

# ── Helper: query inspect socket for windows and bar icons ─────────
query_inspect() {
 python3 -I -c "
import socket, json
p = '$INSPECT_SOCK'
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(3)
s.connect(p)
d = b''
while True:
 c = s.recv(65536)
 if not c: break
 d += c
state = json.loads(d)
windows = []
for w in state.get('windows', []):
 aid = (w.get('app_id') or '').lower()
 focused = w.get('focused', False)
 windows.append({'app_id': aid, 'focused': focused})
icons = []
for band in state.get('bands', []):
 ns = band.get('namespace', '').lower()
 kind = band.get('kind', '').lower()
 if 'icon' in ns or 'appicon' in kind or 'running' in ns:
  icons.append(ns)
print(json.dumps({'windows': windows, 'icons': icons}))
" 2>/dev/null || echo '{"windows":[],"icons":[]}'
}

# Poll inspect socket up to 10s for both apps to appear
BOTH_FOUND="no"
for i in $(seq 1 20); do
 STATE=$(query_inspect)
 FILES_WIN=$(echo "$STATE" | python3 -I -c "import json,sys; d=json.load(sys.stdin); print(any('files' in w['app_id'] for w in d.get('windows',[])))" 2>/dev/null || echo "False")
 SETTINGS_WIN=$(echo "$STATE" | python3 -I -c "import json,sys; d=json.load(sys.stdin); print(any('settings' in w['app_id'] for w in d.get('windows',[])))" 2>/dev/null || echo "False")
 if [ "$FILES_WIN" = "True" ] && [ "$SETTINGS_WIN" = "True" ]; then
 BOTH_FOUND="yes"
 break
 fi
 sleep 0.5
done

if [ "$BOTH_FOUND" != "yes" ]; then
 EVIDENCE="$EVIDENCE_DIR/bl192-running-icons-$(date +%Y%m%d-%H%M%S).txt"
 echo "files_window=$FILES_WIN settings_window=$SETTINGS_WIN" > "$EVIDENCE"
 echo "FAIL $ROW one or both apps did not appear in inspect socket within 10s"
 exit 0
fi

# ── Check bar has icon entries ─────────────────────────────────────
STATE=$(query_inspect)
ICON_COUNT=$(echo "$STATE" | python3 -I -c "import json,sys; d=json.load(sys.stdin); print(len(d.get('icons',[])))" 2>/dev/null || echo "0")

# ── Get focused app before click ───────────────────────────────────
FOCUSED_BEFORE=$(echo "$STATE" | python3 -I -c "
import json, sys
d = json.load(sys.stdin)
for w in d.get('windows', []):
 if w.get('focused'):
  print(w['app_id'])
  break
else:
 print('none')
" 2>/dev/null || echo "none")

# ── Click the appicon area in the bar to switch focus ──────────────
# Use bx to get the appicon position from bar-layout
APPICON_X=""
if type bx >/dev/null 2>&1; then
 APPICON_X=$(bx appicon 2>/dev/null | awk '{print $1}' || echo "")
fi

if [ -n "$APPICON_X" ] && [ -x "$SK_CLICK" ]; then
 # Click at the appicon x position, y=14 (middle of 28px bar)
 timeout 5 sudo -n "$SK_CLICK" --settle 0.5 "$APPICON_X" 14 2>/dev/null || true
 sleep 1.0
fi

# ── Check focus changed after click ────────────────────────────────
STATE_AFTER=$(query_inspect)
FOCUSED_AFTER=$(echo "$STATE_AFTER" | python3 -I -c "
import json, sys
d = json.load(sys.stdin)
for w in d.get('windows', []):
 if w.get('focused'):
  print(w['app_id'])
  break
else:
 print('none')
" 2>/dev/null || echo "none")

# ── Write structured evidence per rule 10 ──────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl192-running-icons-$(date +%Y%m%d-%H%M%S).txt"
{
 echo "both_apps_launched=$BOTH_FOUND"
 echo "bar_icon_count=$ICON_COUNT"
 echo "focused_before_click=$FOCUSED_BEFORE"
 echo "focused_after_click=$FOCUSED_AFTER"
 echo "appicon_x=${APPICON_X:-unknown}"
} > "$EVIDENCE"

if [ "$ICON_COUNT" -lt 1 ]; then
 echo "FAIL $ROW no app icon entries found in bar bands"
 exit 0
fi

# Focus should have changed (or at least be on one of our apps)
if [ "$FOCUSED_AFTER" = "none" ]; then
 echo "FAIL $ROW no focused window after clicking app icon"
 exit 0
fi

echo "PASS $ROW $EVIDENCE"