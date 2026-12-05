#!/usr/bin/env bash
# BL605: Settings panel token audit — verify the rendered Settings panel
# background uses role tokens and does not contain any of the four banned
# warm legacy hex values (#121110, #1A1918, #F05A38, #3C231D). Complements
# the Files sidebar check with coverage of the Settings app surface.
# Standalone the test machine check per tools/pc3/CHECK-RULES.md.
# Run on the test machine over ssh as user sankasi with WAYLAND_DISPLAY=wayland-0.
# Outputs exactly: PASS BL605 <evidence_path> or FAIL BL605 <reason>
set -euo pipefail

SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"

ROW="BL605"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"

# Launch Settings app and wait for its window via inspect socket.
/usr/local/bin/sk-launch sankasi-settings 2>/dev/null || true

FOUND_WIN=""
for i in $(seq 1 100); do
 INSPECT=$(python3 -I -c "
import socket, json, os
p = compositor_sock()
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM); s.settimeout(10); s.connect(p)
d = b''
while True:
 c = s.recv(65536)
 if not c: break
 d += c
for w in json.loads(d).get('windows', []):
 aid = (w.get('app_id') or '').lower()
 title = (w.get('title') or '').lower()
 if 'settings' in aid or 'settings' in title:
  print(w['bounds']['x'], w['bounds']['y'], w['bounds']['w'], w['bounds']['h']); break
" 2>/dev/null || true)
 if [ -n "$INSPECT" ]; then
 FOUND_WIN="$INSPECT"
 break
 fi
 sleep 0.1
done

if [ -z "$FOUND_WIN" ]; then
 echo "FAIL $ROW Settings window not found in inspect report after 10 s"
 exit 0
fi

# Take a fresh screenshot.
BEFORE_COUNT=$(ls -1 "$HOME/Pictures/Screenshots"/Screenshot*.png 2>/dev/null | wc -l)
/usr/local/bin/sk-press Print

SCREENSHOT=""
for i in $(seq 1 50); do
 AFTER_COUNT=$(ls -1 "$HOME/Pictures/Screenshots"/Screenshot*.png 2>/dev/null | wc -l)
 if [ "$AFTER_COUNT" -gt "$BEFORE_COUNT" ]; then
 SCREENSHOT=$(ls -1t "$HOME/Pictures/Screenshots"/Screenshot*.png 2>/dev/null | head -1)
 break
 fi
 sleep 0.1
done

if [ -z "$SCREENSHOT" ] || [ ! -f "$SCREENSHOT" ]; then
 echo "FAIL $ROW screenshot not captured after Print key"
 exit 0
fi

EVIDENCE_PATH="$EVIDENCE_DIR/bl605-settings-panel-$(date +%Y%m%d-%H%M%S).txt"

# Parse window bounds and sample the panel region (right portion, past sidebar).
RESULT=$(python3 -I -c "
import sys
from runtime_dir import compositor_sock # BL4451
try:
 from PIL import Image
except ImportError:
 print('FAIL $ROW python3-pillow not installed')
 sys.exit(0)

bounds = '$FOUND_WIN'.split()
wx, wy, ww, wh = int(bounds[0]), int(bounds[1]), int(bounds[2]), int(bounds[3])

img = Image.open('$SCREENSHOT').convert('RGB')
iw, ih = img.size

# Panel region: right portion of Settings window, past the 200 px sidebar,
# below the title bar (28 px). This is the main content area.
sx = max(0, wx + 200)
sy = max(0, wy + 28)
sw = min(ww - 200, iw - sx)
sh = min(wh - 28, ih - sy)
if sw <= 0 or sh <= 0:
 print('FAIL $ROW Settings panel region out of bounds')
 sys.exit(0)

region = img.crop((sx, sy, sx + sw, sy + sh))
pixels = list(region.getdata())

BANNED = {(0x12,0x11,0x10), (0x1A,0x19,0x18), (0xF0,0x5A,0x38), (0x3C,0x23,0x1D)}
violations = sum(1 for p in pixels if p in BANNED)
total = len(pixels)

if violations == 0:
 print(f'PASS $ROW Settings panel ({sw}x{sh} px) has no banned warm hex pixels in {total} samples')
else:
 pct = violations * 100.0 / total
 print(f'FAIL $ROW Settings panel has {violations}/{total} banned warm hex pixels ({pct:.1f}%)')
" 2>&1)

echo "$RESULT" > "$EVIDENCE_PATH"
echo "$RESULT"
exit 0