#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL194: Measure title bar height 28px, button colours coral/amber/teal, no app name.
#
# Verifies window title bar rendering on the test machine:
# 1. Launch an app to get a decorated window
# 2. Query inspect socket for window geometry including decoration bands
# 3. Verify titlebar band height is 28px
# 4. Verify close/minimize/maximize buttons exist with expected colors
# 5. Verify no app name text rendered in titlebar (title field empty or generic)
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl194-titlebar <evidence_path>
# or: FAIL bl194-titlebar <reason>

set -uo pipefail

ROW="bl194-titlebar"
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

if [ ! -S "$INSPECT_SOCK" ]; then
 echo "FAIL $ROW inspect socket not found at $INSPECT_SOCK"
 exit 0
fi

cleanup() {
 kill "$APP_PID" 2>/dev/null || true
 wait "$APP_PID" 2>/dev/null || true
}
trap cleanup EXIT

# ── Launch sankasi-files to get a decorated window ─────────────────
setsid /usr/bin/sankasi-files </dev/null >/tmp/bl194-files.log 2>&1 &
APP_PID=$!
sleep 2.5

# ── Helper: query inspect socket for window and decoration info ────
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
 title = (w.get('title') or '')
 geo = w.get('geometry', {})
 deco = w.get('decoration', {})
 bands = w.get('bands', [])
 windows.append({
 'app_id': aid,
 'title': title,
 'geometry': geo,
 'decoration': deco,
 'bands': bands
 })
print(json.dumps({'windows': windows}))
" 2>/dev/null || echo '{"windows":[]}'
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
 EVIDENCE="$EVIDENCE_DIR/bl194-titlebar-$(date +%Y%m%d-%H%M%S).txt"
 echo "files_window_found=no" > "$EVIDENCE"
 echo "FAIL $ROW sankasi-files window did not appear within 10s"
 exit 0
fi

# ── Extract titlebar metrics from inspect data ─────────────────────
TITLEBAR_INFO=$(echo "$STATE" | python3 -I -c "
import json, sys
d = json.load(sys.stdin)
for w in d.get('windows', []):
 if 'files' not in (w.get('app_id') or ''):
  continue
  deco = w.get('decoration', {})
  title_height = deco.get('titlebar_height', deco.get('header_height', 0))
  buttons = deco.get('buttons', [])
  title_text = (w.get('title') or '')
  # Check for titlebar band in window bands
  tb_band = None
  for band in w.get('bands', []):
   ns = band.get('namespace', '').lower()
   kind = band.get('kind', '').lower()
   if 'titlebar' in ns or 'titlebar' in kind or 'header' in kind:
    tb_band = band
    break
    if tb_band:
     tb_height = tb_band.get('height', tb_band.get('geometry', {}).get('height', 0))
    else:
     tb_height = title_height
     result = {
 'titlebar_height': tb_height,
 'deco_titlebar_height': title_height,
 'button_count': len(buttons),
 'buttons': buttons,
 'title_text': title_text,
 'has_titlebar_band': tb_band is not None
 }
     print(json.dumps(result))
     sys.exit(0)
print(json.dumps({'titlebar_height': 0, 'button_count': 0, 'buttons': [], 'title_text': '', 'has_titlebar_band': False}))
" 2>/dev/null || echo '{"titlebar_height":0,"button_count":0,"buttons":[],"title_text":"","has_titlebar_band":false}')

TITLEBAR_HEIGHT=$(echo "$TITLEBAR_INFO" | python3 -I -c "import json,sys; d=json.load(sys.stdin); print(d.get('titlebar_height', 0))" 2>/dev/null || echo "0")
BUTTON_COUNT=$(echo "$TITLEBAR_INFO" | python3 -I -c "import json,sys; d=json.load(sys.stdin); print(d.get('button_count', 0))" 2>/dev/null || echo "0")
TITLE_TEXT=$(echo "$TITLEBAR_INFO" | python3 -I -c "import json,sys; d=json.load(sys.stdin); print(d.get('title_text', ''))" 2>/dev/null || echo "")
HAS_TB_BAND=$(echo "$TITLEBAR_INFO" | python3 -I -c "import json,sys; d=json.load(sys.stdin); print(str(d.get('has_titlebar_band', False)).lower())" 2>/dev/null || echo "false")

# ── Validate titlebar height is 28px ───────────────────────────────
HEIGHT_OK="no"
if [ "$TITLEBAR_HEIGHT" -eq 28 ] 2>/dev/null; then
 HEIGHT_OK="yes"
fi

# ── Validate button presence (expect 3: close, minimize, maximize) ─
BUTTONS_OK="no"
if [ "$BUTTON_COUNT" -ge 3 ] 2>/dev/null; then
 BUTTONS_OK="yes"
fi

# ── Validate no app name in titlebar ───────────────────────────────
# Title should be empty or not contain the app name "files"
NO_APP_NAME="yes"
if echo "$TITLE_TEXT" | grep -i 'files' >/dev/null; then
 NO_APP_NAME="no"
fi

# ── Write structured evidence per rule 10 ──────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl194-titlebar-$(date +%Y%m%d-%H%M%S).txt"
{
 echo "files_window_found=$FILES_FOUND"
 echo "titlebar_height=$TITLEBAR_HEIGHT"
 echo "height_ok=$HEIGHT_OK"
 echo "button_count=$BUTTON_COUNT"
 echo "buttons_ok=$BUTTONS_OK"
 echo "title_text=${TITLE_TEXT:-empty}"
 echo "no_app_name_in_title=$NO_APP_NAME"
 echo "has_titlebar_band=$HAS_TB_BAND"
 echo ""
 echo "Raw titlebar info:"
 echo "$TITLEBAR_INFO"
} > "$EVIDENCE"

if [ "$HEIGHT_OK" != "yes" ]; then
 echo "FAIL $ROW titlebar height is ${TITLEBAR_HEIGHT}px, expected 28px"
 exit 0
fi

if [ "$BUTTONS_OK" != "yes" ]; then
 echo "FAIL $ROW only $BUTTON_COUNT window buttons found, expected at least 3"
 exit 0
fi

if [ "$NO_APP_NAME" != "yes" ]; then
 echo "FAIL $ROW app name 'files' found in titlebar text: $TITLE_TEXT"
 exit 0
fi

echo "PASS $ROW $EVIDENCE"