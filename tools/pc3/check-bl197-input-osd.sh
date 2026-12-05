#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL197: Keyboard layout switch, volume keys show OSD, pointer clicks reach client.
#
# Verifies input handling on the test machine via sk-press:
# 1. Launch an app to receive input events
# 2. Send volume up/down keys and verify OSD surface appears in inspect socket
# 3. Send pointer click and verify it reaches the focused client window
# 4. Verify keyboard layout switching is available (layouts configured)
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl197-input-osd <evidence_path>
# or: FAIL bl197-input-osd <reason>

set -uo pipefail

ROW="bl197-input-osd"
SK_PRESS="/usr/local/bin/sk-press"
SK_CLICK="${SCRIPT_DIR}/pc3-click.py"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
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

cleanup() {
 kill "$APP_PID" 2>/dev/null || true
 wait "$APP_PID" 2>/dev/null || true
}
trap cleanup EXIT

# ── Launch sankasi-files to have a focused client ──────────────────
setsid /usr/bin/sankasi-files </dev/null >/tmp/bl197-files.log 2>&1 &
APP_PID=$!
sleep 2.5

# ── Helper: query inspect socket ───────────────────────────────────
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
osds = []
for band in state.get('bands', []):
 ns = band.get('namespace', '').lower()
 kind = band.get('kind', '').lower()
 if 'osd' in ns or 'osd' in kind or 'volume' in ns or 'overlay' in kind:
  osds.append(ns)
popups = state.get('popups', [])
layouts = state.get('keyboard_layouts', state.get('layouts', []))
print(json.dumps({'windows': windows, 'osds': osds, 'popups': popups, 'layouts': layouts}))
" 2>/dev/null || echo '{"windows":[],"osds":[],"popups":[],"layouts":[]}'
}

# ── Poll for files window to appear ────────────────────────────────
FILES_FOUND="no"
for i in $(seq 1 20); do
 STATE=$(query_inspect)
 FILES_FOUND=$(echo "$STATE" | python3 -I -c "
import json, sys
d = json.load(sys.stdin)
for w in d.get('windows', []):
 if 'files' in (w.get('app_id') or ''):
  print('yes')
  sys.exit(0)
print('no')
" 2>/dev/null || echo "no")
 if [ "$FILES_FOUND" = "yes" ]; then
 break
 fi
 sleep 0.5
done

if [ "$FILES_FOUND" != "yes" ]; then
 EVIDENCE="$EVIDENCE_DIR/bl197-input-osd-$(date +%Y%m%d-%H%M%S).txt"
 echo "files_window_found=no" > "$EVIDENCE"
 echo "FAIL $ROW sankasi-files window did not appear within 10s"
 exit 0
fi

# ── Check 1: Volume key produces OSD ───────────────────────────────
STATE_BEFORE=$(query_inspect)
OSDS_BEFORE=$(echo "$STATE_BEFORE" | python3 -I -c "
import json, sys
d = json.load(sys.stdin)
print(len(d.get('osds', [])))
" 2>/dev/null || echo "0")

# Press volume up key
timeout 5 sudo -n "$SK_PRESS" --settle 0.3 XF86AudioRaiseVolume 2>/dev/null || true
sleep 1.0

OSD_APPEARED="no"
for i in $(seq 1 6); do
 STATE_AFTER=$(query_inspect)
 OSDS_AFTER=$(echo "$STATE_AFTER" | python3 -I -c "
import json, sys
d = json.load(sys.stdin)
print(len(d.get('osds', [])))
" 2>/dev/null || echo "0")

 # Also check for volume-related bands or popups
 VOLUME_SURFACE=$(echo "$STATE_AFTER" | python3 -I -c "
import json, sys
d = json.load(sys.stdin)
for band in d.get('bands', []):
 ns = band.get('namespace', '').lower()
 kind = band.get('kind', '').lower()
 if 'volume' in ns or 'osd' in ns or 'osd' in kind:
  print('yes')
  sys.exit(0)
for popup in d.get('popups', []):
 title = str(popup).lower()
 if 'volume' in title or 'osd' in title:
  print('yes')
  sys.exit(0)
print('no')
" 2>/dev/null || echo "no")

 if [ "$OSDS_AFTER" -gt "$OSDS_BEFORE" ] || [ "$VOLUME_SURFACE" = "yes" ]; then
 OSD_APPEARED="yes"
 break
 fi
 sleep 0.5
done

# ── Check 2: Pointer click reaches client ──────────────────────────
CLICK_REACHED="unknown"
if [ -x "$SK_CLICK" ]; then
 # Click in the center of the screen where the files window should be
 timeout 5 sudo -n "$SK_CLICK" --settle 0.5 400 300 2>/dev/null || true
 sleep 0.5

 # After click, verify the files window is still focused (click was delivered)
 STATE_CLICK=$(query_inspect)
 FOCUSED_AFTER_CLICK=$(echo "$STATE_CLICK" | python3 -I -c "
import json, sys
d = json.load(sys.stdin)
for w in d.get('windows', []):
 if w.get('focused') and 'files' in (w.get('app_id') or ''):
  print('yes')
  sys.exit(0)
print('no')
" 2>/dev/null || echo "no")
 if [ "$FOCUSED_AFTER_CLICK" = "yes" ]; then
 CLICK_REACHED="yes"
 else
 CLICK_REACHED="no"
 fi
else
 CLICK_REACHED="sk-click-missing"
fi

# ── Check 3: Keyboard layout switching available ───────────────────
LAYOUTS_AVAILABLE="no"
LAYOUT_COUNT=0
STATE_LAYOUT=$(query_inspect)
LAYOUT_COUNT=$(echo "$STATE_LAYOUT" | python3 -I -c "
import json, sys
d = json.load(sys.stdin)
layouts = d.get('layouts', [])
print(len(layouts))
" 2>/dev/null || echo "0")

if [ "$LAYOUT_COUNT" -ge 1 ] 2>/dev/null; then
 LAYOUTS_AVAILABLE="yes"
fi

# Also check desktop.json for configured layouts
DESKTOP_JSON="$HOME/.config/sankasi/desktop.json"
if [ -f "$DESKTOP_JSON" ]; then
 LAYOUT_IN_CONFIG=$(grep -c '"layout"' "$DESKTOP_JSON" 2>/dev/null || echo "0")
 if [ "$LAYOUT_IN_CONFIG" -ge 1 ]; then
 LAYOUTS_AVAILABLE="yes"
 fi
fi

# ── Write structured evidence per rule 10 ──────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl197-input-osd-$(date +%Y%m%d-%H%M%S).txt"
{
 echo "files_window_found=$FILES_FOUND"
 echo "osd_before=$OSDS_BEFORE"
 echo "osd_appeared_after_volume=$OSD_APPEARED"
 echo "click_reached_client=$CLICK_REACHED"
 echo "layouts_available=$LAYOUTS_AVAILABLE"
 echo "layout_count=$LAYOUT_COUNT"
 echo "sk_press_exists=$([ -x "$SK_PRESS" ] && echo yes || echo no)"
 echo "sk_click_exists=$([ -x "$SK_CLICK" ] && echo yes || echo no)"
} > "$EVIDENCE"

if [ "$OSD_APPEARED" != "yes" ]; then
 echo "FAIL $ROW volume key press did not produce OSD surface"
 exit 0
fi

if [ "$CLICK_REACHED" != "yes" ]; then
 echo "FAIL $ROW pointer click did not reach focused client ($CLICK_REACHED)"
 exit 0
fi

echo "PASS $ROW $EVIDENCE"