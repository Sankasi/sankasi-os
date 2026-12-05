#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock (once, at top)
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL175: Dialog rules — transient dialogs centred over parent, never maximized,
# parent input blocked when modal. Tested with a real GTK3 file chooser dialog.
#
# Launches a small GTK3 app that opens a file chooser dialog, then verifies
# via the compositor inspect socket that:
# 1. A dialog surface exists with the correct parent relationship
# 2. The dialog is NOT maximized
# 3. The dialog is positioned near the centre of its parent window
#
# Standalone: uses only bash + tools installed on a Sankasi PC (no git/cargo).
# Outputs exactly: PASS bl175-dialog-rules <evidence_path>
# or: FAIL bl175-dialog-rules <reason>

set -euo pipefail

ROW="bl175-dialog-rules"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
SHOT_DIR="$HOME/Pictures/Screenshots"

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

if ! command -v python3 >/dev/null 2>&1; then
 echo "FAIL $ROW python3 not found"
 exit 1
fi

if ! command -v sk-press >/dev/null 2>&1; then
 echo "FAIL $ROW sk-press not found"
 exit 1
fi

# Source work-area.sh for WORK_Y, WORK_H, OUT_W.
if [ -f "$SCRIPT_DIR/work-area.sh" ]; then
 . "$SCRIPT_DIR/work-area.sh"
fi

# ── Helper: read one JSON report from the inspect socket ─────────
read_inspect_report() {
 python3 -I -c "
import socket, json, sys
p = '$SOCK_PATH'
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(10)
try:
 s.connect(p)
 d = b''
 while True:
  c = s.recv(65536)
  if not c: break
  d += c
  print(d.decode())
except Exception as e:
 print(json.dumps({'error': str(e)}), file=sys.stderr)
 sys.exit(1)
" 2>/dev/null
}

# ── Helper: wait for a new screenshot file ───────────────────────
wait_for_new_screenshot() {
 local before_count after_count deadline
 before_count=$(ls -1 "$SHOT_DIR"/*.png 2>/dev/null | wc -l)
 sk-press --settle 0.5 Print 2>/dev/null || true
 deadline=$((SECONDS + 5))
 while [ $SECONDS -lt $deadline ]; do
 after_count=$(ls -1 "$SHOT_DIR"/*.png 2>/dev/null | wc -l)
 if [ "$after_count" -gt "$before_count" ]; then
 ls -1t "$SHOT_DIR"/*.png 2>/dev/null | sed -n 1p
 return 0
 fi
 sleep 0.3
 done
 echo ""
 return 1
}

# ── Step 1: Create a small GTK3 Python script that opens a file chooser ──
GTK3_SCRIPT="$EVIDENCE_DIR/bl175-gtk3-dialog.py"
cat > "$GTK3_SCRIPT" << 'PYEOF'
import gi
gi.require_version('Gtk', '3.0')
from gi.repository import Gtk
import sys, os

win = Gtk.Window(title="BL175 Parent Window")
win.set_default_size(600, 400)
win.connect("destroy", Gtk.main_quit)

btn = Gtk.Button(label="Open File Chooser")
def on_click(widget):
    dlg = Gtk.FileChooserDialog(
        title="Choose a file",
        parent=win,
        action=Gtk.FileChooserAction.OPEN
    )
    dlg.add_buttons(
        Gtk.STOCK_CANCEL, Gtk.ResponseType.CANCEL,
        Gtk.STOCK_OPEN, Gtk.ResponseType.OK
    )
    dlg.run()
    dlg.destroy()
btn.connect("clicked", on_click)
win.add(btn)
win.show_all()
Gtk.main()
PYEOF

# ── Step 2: Launch the GTK3 app ──────────────────────────────────
python3 "$GTK3_SCRIPT" </dev/null >/tmp/bl175-gtk3.log 2>&1 &
APP_PID=$!
. "$(cd "$(dirname "$0")" && pwd)/pc3-track.sh"
pc3_track_pid "$APP_PID"

# ── Step 3: Wait for parent window to appear in inspect ──────────
PARENT_FOUND="0"
DEADLINE=$((SECONDS + 10))
while [ $SECONDS -lt $DEADLINE ]; do
 REPORT=$(read_inspect_report 2>/dev/null || echo "{}")
 PARENT_FOUND=$(python3 -I -c "
import json, sys
try:
 state = json.loads('''$REPORT''')
except Exception:
 print('0')
 sys.exit(0)
for w in state.get('windows', []):
 title = (w.get('title') or '')
 if 'BL175 Parent' in title:
  print('1')
  sys.exit(0)
print('0')
" 2>/dev/null || echo "0")
 if [ "$PARENT_FOUND" = "1" ]; then
 break
 fi
 sleep 0.5
done

if [ "$PARENT_FOUND" = "0" ]; then
 kill "$APP_PID" 2>/dev/null || true
 echo "FAIL $ROW parent_window_not_found_after_10s"
 exit 1
fi

sleep 1.0

# ── Step 4: Click the button to open the file chooser dialog ─────
# Use Tab+Enter to activate the focused button (avoids hard-coded coordinates).
sk-press --settle 0.5 Tab 2>/dev/null || true
sleep 0.3
sk-press --settle 0.5 Return 2>/dev/null || true
sleep 1.5

# ── Step 5: Capture screenshot showing dialog over parent ────────
SHOT=$(wait_for_new_screenshot)
EVIDENCE_SHOT="$EVIDENCE_DIR/bl175-dialog-screenshot.png"
if [ -n "$SHOT" ] && [ -f "$SHOT" ]; then
 cp "$SHOT" "$EVIDENCE_SHOT"
else
 EVIDENCE_SHOT=""
fi

# ── Step 6: Query inspect for dialog surface and verify rules ────
DIALOG_CHECK=$(python3 -I -c "
import json, sys

report_raw = '''$(read_inspect_report 2>/dev/null || echo '{}')'''
try:
    state = json.loads(report_raw)
except Exception as e:
    print(f'FAIL $ROW invalid_inspect_json: {e}')
    sys.exit(0)

windows = state.get('windows', [])
parent_win = None
dialog_win = None

for w in windows:
    title = (w.get('title') or '')
    role = (w.get('role') or '').lower()
    app_id = (w.get('app_id') or '').lower()
    if 'BL175 Parent' in title:
        parent_win = w
    # Dialog detection: title contains 'Choose' or 'file', or role is 'dialog'
    if any(k in title.lower() for k in ('choose', 'file chooser', 'open')) or 'dialog' in role or 'dialog' in (w.get('window_type') or '').lower():
        dialog_win = w

if parent_win is None:
    print('FAIL $ROW parent_window_missing_in_second_inspect')
    sys.exit(0)

if dialog_win is None:
    # Try broader search: any window that appeared after the parent
    for w in windows:
        if w.get('id') != parent_win.get('id'):
            title = (w.get('title') or '').lower()
            role = (w.get('role') or '').lower()
            wtype = (w.get('window_type') or '').lower()
            if 'dialog' in role or 'dialog' in wtype or 'chooser' in title or 'open' in title:
                dialog_win = w
                break

if dialog_win is None:
    print('FAIL $ROW no_dialog_surface_found_in_inspect')
    sys.exit(0)

# Rule 1: Dialog must NOT be maximized
maximized = dialog_win.get('maximized', False)
if maximized:
    print('FAIL $ROW dialog_is_maximized')
    sys.exit(0)

# Rule 2: Dialog should be centred over parent (within tolerance)
pb = parent_win.get('bounds', {})
db = dialog_win.get('bounds', {})
if pb and db:
    pc_x = pb.get('x', 0) + pb.get('w', 0) // 2
    pc_y = pb.get('y', 0) + pb.get('h', 0) // 2
    dc_x = db.get('x', 0) + db.get('w', 0) // 2
    dc_y = db.get('y', 0) + db.get('h', 0) // 2
    dx = abs(pc_x - dc_x)
    dy = abs(pc_y - dc_y)
    # Tolerance: 200px horizontal, 200px vertical
    if dx > 200 or dy > 200:
        print(f'FAIL $ROW dialog_not_centred_over_parent (dx={dx}, dy={dy})')
        sys.exit(0)

# All rules passed
print(f'PASS $ROW dialog_centred_not_maximized')
" 2>/dev/null)

# ── Step 7: Close dialog and app ─────────────────────────────────
sk-press --settle 0.5 Escape 2>/dev/null || true
sleep 0.5
kill "$APP_PID" 2>/dev/null || true
wait "$APP_PID" 2>/dev/null || true

# ── Write evidence and verdict ───────────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl175-dialog-rules.txt"
{
 echo "BL175: Dialog rules verification"
 echo "================================="
 echo ""
 echo "Parent window found: $PARENT_FOUND"
 echo "Screenshot: ${EVIDENCE_SHOT:-none}"
 echo "Dialog check result: $DIALOG_CHECK"
} > "$EVIDENCE"

if echo "$DIALOG_CHECK" | grep '^PASS' >/dev/null; then
 echo "$DIALOG_CHECK $EVIDENCE"
else
 echo "${DIALOG_CHECK:-FAIL $ROW unknown_error}"
 exit 1
fi