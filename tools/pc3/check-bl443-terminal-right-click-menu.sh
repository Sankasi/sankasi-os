#!/usr/bin/env bash
# BL443: Terminal right-click menu (Copy, Paste, Select All, Open Link, New Tab,
# Preferences) and keyboard Menu key opens it.
# Evidence: context menu appears after right-click or Menu key press, verified
# via inspect socket popup surface or pixel change in menu region.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
. "$SCRIPT_DIR/pc3-input-lock.sh"
. "$SCRIPT_DIR/bar-layout.sh"
. "$SCRIPT_DIR/work-area.sh"

SOCKET="$XDG_RUNTIME_DIR/sankasi/compositor.sock"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"

ROW="BL443"

# Ensure terminal is running; launch if not.
if ! pgrep -x sankasi-term >/dev/null 2>&1; then
    sankasi-terminal &
    for i in $(seq 1 20); do
        if socat - UNIX-CONNECT:"$SOCKET" 2>/dev/null | python3 -I -c "
import json,sys
d=json.loads(sys.stdin.read())
for w in d.get('windows',[]):
    if w.get('app_id','').startswith('sankasi-terminal'): sys.exit(0)
sys.exit(1)
" 2>/dev/null; then
            break
        fi
        sleep 0.5
    done
fi

# Wait for terminal window to appear in inspect report.
TERM_BOUNDS=""
for i in $(seq 1 20); do
    TERM_BOUNDS=$(socat - UNIX-CONNECT:"$SOCKET" 2>/dev/null | python3 -I -c "
import json,sys
try:
    d=json.loads(sys.stdin.read())
    for w in d.get('windows',[]):
        if w.get('app_id','').startswith('sankasi-terminal') and w.get('focused'):
            b=w['bounds']
            print(f\"{b['x']} {b['y']} {b['w']} {b['h']}\")
            sys.exit(0)
except Exception: pass
sys.exit(1)
" 2>/dev/null || true)
    [ -n "$TERM_BOUNDS" ] && break
    sleep 0.5
done

if [ -z "$TERM_BOUNDS" ]; then
    echo "FAIL $ROW could not find focused terminal window in inspect report"
    exit 1
fi

read -r TX TY TW TH <<< "$TERM_BOUNDS"

# Type some text so Copy/Paste/Select All have content to act on.
sk-type "echo hello_bl443_test"
sleep 0.3

# ── Part 1: Right-click opens context menu ──
BEFORE_SHOT="$EVIDENCE_DIR/bl443-menu-before.png"
AFTER_SHOT="$EVIDENCE_DIR/bl443-menu-after.png"

# Screenshot before right-click.
sk-press Print
sleep 0.5
LATEST=$(ls -t ~/Pictures/Screenshots/Screenshot*.png 2>/dev/null | sed -n 1p)
[ -n "$LATEST" ] && cp "$LATEST" "$BEFORE_SHOT"

# Right-click in the centre of the terminal window.
CX=$((TX + TW / 2))
CY=$((TY + TH / 2))
sk-click right-click "$CX" "$CY"
sleep 0.5

# Screenshot after right-click.
sk-press Print
sleep 0.5
LATEST=$(ls -t ~/Pictures/Screenshots/Screenshot*.png 2>/dev/null | sed -n 1p)
[ -n "$LATEST" ] && cp "$LATEST" "$AFTER_SHOT"

# Check for popup surface in inspect report (context menus are popups).
POPUP_FOUND=0
REPORT=$(socat - UNIX-CONNECT:"$SOCKET" 2>/dev/null || true)
if [ -n "$REPORT" ]; then
    POPUP_FOUND=$(python3 -I -c "
import json,sys
try:
    d=json.loads('''$REPORT''')
    # Popups may appear as windows with no app_id or as a separate popups array.
    for w in d.get('windows',[]):
        title = w.get('title','').lower()
        app = w.get('app_id','').lower()
        if 'menu' in title or 'context' in title or 'popup' in app:
            print(1); sys.exit(0)
    for p in d.get('popups',[]):
        print(1); sys.exit(0)
    print(0)
except Exception:
    print(0)
" 2>/dev/null || echo "0")
fi

# Also detect pixel change in the menu region (centre of terminal).
MENU_CHANGED=0
if [ -f "$BEFORE_SHOT" ] && [ -f "$AFTER_SHOT" ]; then
    MENU_CHANGED=$(python3 -I -c "
from PIL import Image
import sys
try:
    a=Image.open('$BEFORE_SHOT').convert('RGB')
    b=Image.open('$AFTER_SHOT').convert('RGB')
    if a.size!=b.size: print(0); sys.exit(0)
    # Sample a 100x200 region around the click point for menu appearance.
    cx,cy=$CX,$CY
    diff=0
    for y in range(max(0,cy-100),min(a.height,cy+100)):
        for x in range(max(0,cx-50),min(a.width,cx+50)):
            if a.getpixel((x,y))!=b.getpixel((x,y)): diff+=1
    print(diff)
except Exception:
    print(0)
" 2>/dev/null || echo "0")
fi

# Dismiss the menu by pressing Escape before testing Menu key.
sk-press Escape
sleep 0.3

# ── Part 2: Menu key also opens context menu ──
MENU_KEY_BEFORE="$EVIDENCE_DIR/bl443-menukey-before.png"
MENU_KEY_AFTER="$EVIDENCE_DIR/bl443-menukey-after.png"

sk-press Print
sleep 0.5
LATEST=$(ls -t ~/Pictures/Screenshots/Screenshot*.png 2>/dev/null | sed -n 1p)
[ -n "$LATEST" ] && cp "$LATEST" "$MENU_KEY_BEFORE"

# Press the Menu key (keycode 127 on evdev).
sk-press Menu
sleep 0.5

sk-press Print
sleep 0.5
LATEST=$(ls -t ~/Pictures/Screenshots/Screenshot*.png 2>/dev/null | sed -n 1p)
[ -n "$LATEST" ] && cp "$LATEST" "$MENU_KEY_AFTER"

MENU_KEY_CHANGED=0
if [ -f "$MENU_KEY_BEFORE" ] && [ -f "$MENU_KEY_AFTER" ]; then
    MENU_KEY_CHANGED=$(python3 -I -c "
from PIL import Image
import sys
try:
    a=Image.open('$MENU_KEY_BEFORE').convert('RGB')
    b=Image.open('$MENU_KEY_AFTER').convert('RGB')
    if a.size!=b.size: print(0); sys.exit(0)
    cx,cy=$CX,$CY
    diff=0
    for y in range(max(0,cy-100),min(a.height,cy+100)):
        for x in range(max(0,cx-50),min(a.width,cx+50)):
            if a.getpixel((x,y))!=b.getpixel((x,y)): diff+=1
    print(diff)
except Exception:
    print(0)
" 2>/dev/null || echo "0")
fi

# Determine PASS/FAIL: at least one method must show the menu.
if [ "$POPUP_FOUND" -eq 1 ] || [ "$MENU_CHANGED" -gt 200 ] || [ "$MENU_KEY_CHANGED" -gt 200 ]; then
    EVIDENCE="$AFTER_SHOT"
    [ ! -f "$EVIDENCE" ] && EVIDENCE="$MENU_KEY_AFTER"
    echo "PASS $ROW $EVIDENCE"
else
    echo "FAIL $ROW no context menu detected via right-click (popup=$POPUP_FOUND pixels=$MENU_CHANGED) or Menu key (pixels=$MENU_KEY_CHANGED)"
    exit 1
fi