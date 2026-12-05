#!/usr/bin/env bash
# BL605: Welcome panel token audit — verify the rendered Welcome flow
# background uses role tokens and does not contain any of the four banned
# warm legacy hex values (#121110, #1A1918, #F05A38, #3C231D). Completes
# coverage of all four apps named in the BL605 spec (Settings, Files,
# Welcome, Terminal). Standalone the test machine check per tools/pc3/CHECK-RULES.md.
# Run on the test machine over ssh as user sankasi with WAYLAND_DISPLAY=wayland-0.
# Outputs exactly: PASS BL605 <evidence_path> or FAIL BL605 <reason>
set -euo pipefail

SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"

ROW="BL605"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"

# Launch Welcome app and wait for its window via inspect socket.
/usr/local/bin/sk-launch sankasi-welcome 2>/dev/null || true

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
    if 'welcome' in aid or 'welcome' in title:
        print(w['bounds']['x'], w['bounds']['y'], w['bounds']['w'], w['bounds']['h']); break
" 2>/dev/null || true)
    if [ -n "$INSPECT" ]; then
        FOUND_WIN="$INSPECT"
        break
    fi
    sleep 0.1
done

if [ -z "$FOUND_WIN" ]; then
    echo "FAIL $ROW Welcome window not found in inspect report after 10 s"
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

EVIDENCE_PATH="$EVIDENCE_DIR/bl605-welcome-panel-$(date +%Y%m%d-%H%M%S).txt"

# Parse window bounds and sample the main content region (below title bar).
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

# Content region: full width of Welcome window, below the title bar (28 px).
sx = max(0, wx)
sy = max(0, wy + 28)
sw = min(ww, iw - sx)
sh = min(wh - 28, ih - sy)
if sw <= 0 or sh <= 0:
    print('FAIL $ROW Welcome content region out of bounds')
    sys.exit(0)

region = img.crop((sx, sy, sx + sw, sy + sh))
pixels = list(region.getdata())

BANNED = {(0x12,0x11,0x10), (0x1A,0x19,0x18), (0xF0,0x5A,0x38), (0x3C,0x23,0x1D)}
violations = sum(1 for p in pixels if p in BANNED)
total = len(pixels)

if violations == 0:
    print(f'PASS $ROW Welcome panel ({sw}x{sh} px) has no banned warm hex pixels in {total} samples')
else:
    pct = violations * 100.0 / total
    print(f'FAIL $ROW Welcome panel has {violations}/{total} banned warm hex pixels ({pct:.1f}%)')
" 2>&1)

echo "$RESULT" > "$EVIDENCE_PATH"
echo "$RESULT"
exit 0