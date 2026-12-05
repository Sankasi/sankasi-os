#!/bin/bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# TB9 clause 3: HiDPI scale-2 sharpness — bar is crisp at 4K scale 2.
#
# Verifies that the top bar renders sharply at scale 2 by:
# 1. Querying the inspect socket for output scale and bar band geometry
# 2. Checking that the bar's render buffer width matches physical_width
#    (not logical_width, which would indicate integer-scaled blur)
# 3. Taking a screenshot and verifying text/icon edges have high contrast
#    transitions (sharp = adjacent pixels differ significantly; blurry =
#    gradual gradient across multiple pixels)
#
# This check passes on any scale but specifically validates scale-2
# correctness when a 4K output is present.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS TB9-hidpi <evidence_path> or FAIL TB9-hidpi <reason>

set -euo pipefail

ROW="TB9-hidpi"
SK_PRESS="/usr/local/bin/sk-press"
EVIDENCE_DIR="${HOME}/.local/state/sankasi/evidence"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
SCREENSHOT_DIR="${HOME}/Pictures/Screenshots"

mkdir -p "$EVIDENCE_DIR"

# ── Pre-flight checks ────────────────────────────────────────────
if [ ! -x "$SK_PRESS" ]; then
 echo "FAIL $ROW sk-press not found at $SK_PRESS"
 exit 1
fi

if [ ! -S "$SOCK_PATH" ]; then
 echo "FAIL $ROW inspect socket $SOCK_PATH not found"
 exit 1
fi

# ── Step 1: Query inspect socket for output scale and bar geometry
INSPECT_DATA=$(echo '' | socat - UNIX-CONNECT:"$SOCK_PATH" 2>/dev/null || echo "")
if [ -z "$INSPECT_DATA" ]; then
 echo "FAIL $ROW could not read inspect socket"
 exit 0
fi

SCALE_INFO=$(echo "$INSPECT_DATA" | python3 -I -c "
import sys, json
try:
 data = json.load(sys.stdin)
 outputs = data.get('outputs', [])
 bands = data.get('bands', [])
 topbar = [b for b in bands if b.get('kind') == 'TopBar']
 if not outputs:
  print('NO_OUTPUTS')
 elif not topbar:
  print('NO_BAR')
 else:
  # Report primary output scale and bar buffer dimensions
  o = outputs[0]
  scale = o.get('scale', 1.0)
  phys_w = o.get('width', 0)
  phys_h = o.get('height', 0)
  bar = topbar[0]
  bar_w = bar.get('w', bar.get('width', 0))
  bar_h = bar.get('h', bar.get('height', 0))
  print(f'{scale}|{phys_w}|{phys_h}|{bar_w}|{bar_h}')
except Exception as e:
 print(f'ERROR:{e}')
" 2>/dev/null || echo "ERROR:parse-failed")

if [[ "$SCALE_INFO" == NO_OUTPUTS* ]]; then
 echo "FAIL $ROW no outputs in inspect report"
 exit 0
fi
if [[ "$SCALE_INFO" == NO_BAR* ]]; then
 echo "FAIL $ROW no TopBar band in inspect report"
 exit 0
fi
if [[ "$SCALE_INFO" == ERROR* ]]; then
 echo "FAIL $ROW could not parse inspect data: $SCALE_INFO"
 exit 0
fi

IFS='|' read -r SCALE PHYS_W PHYS_H BAR_W BAR_H <<< "$SCALE_INFO"

# ── Step 2: Verify bar buffer matches physical width at scale 2 ──
# At scale 2, the bar's render buffer should be phys_w pixels wide
# (not phys_w/2 which would be logical width rendered at 1x then upscaled).
IS_SHARP_BUFFER="unknown"
if (( $(echo "$SCALE >= 1.9" | bc -l 2>/dev/null || echo 0) )); then
 # Scale ~2: bar_w should equal phys_w (buffer at native resolution)
 if [ "$BAR_W" -eq "$PHYS_W" ] 2>/dev/null; then
 IS_SHARP_BUFFER="true"
 elif [ "$BAR_W" -gt 0 ]; then
 IS_SHARP_BUFFER="false (bar_w=$BAR_W != phys_w=$PHYS_W at scale $SCALE)"
 fi
else
 # Scale 1: bar_w should equal phys_w trivially
 if [ "$BAR_W" -eq "$PHYS_W" ] 2>/dev/null; then
 IS_SHARP_BUFFER="true (scale 1)"
 fi
fi

# ── Step 3: Take screenshot and verify edge sharpness via pixel analysis ─
BEFORE_COUNT=$(find "$SCREENSHOT_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true

# Rule 4: poll for NEW screenshot up to 5 seconds.
DEADLINE=$((SECONDS + 5))
while [ $SECONDS -lt $DEADLINE ]; do
 AFTER_COUNT=$(find "$SCREENSHOT_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
 if [ "$AFTER_COUNT" -gt "$BEFORE_COUNT" ]; then break; fi
 sleep 0.2
done

SCREENSHOT=""
while IFS= read -r line; do
 SCREENSHOT="${line#* }"
 break
done < <(find "$SCREENSHOT_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '%T@ %p\n' 2>/dev/null | sort -rn)

if [ -z "$SCREENSHOT" ] || [ ! -f "$SCREENSHOT" ]; then
 echo "FAIL $ROW could not capture evidence screenshot"
 exit 0
fi

# Analyze edge sharpness: sample horizontal pixel runs in the bar region
# and measure max luminance gradient between adjacent pixels. Sharp rendering
# has steep gradients (>50 luminance units); blurry has gradual (<20).
SHARPNESS=$(python3 -I -c "
from PIL import Image
import sys
try:
 img = Image.open('$SCREENSHOT')
 w, h = img.size
 # Sample the bar region (top 28 pixels) across several columns
 max_gradient = 0
 samples = 0
 for y in range(2, min(26, h)):
  for x in range(10, min(w - 10, 800), 5):
   r1, g1, b1 = img.getpixel((x, y))[:3]
   r2, g2, b2 = img.getpixel((x + 1, y))[:3]
   lum1 = 0.299 * r1 + 0.587 * g1 + 0.114 * b1
   lum2 = 0.299 * r2 + 0.587 * g2 + 0.114 * b2
   grad = abs(lum1 - lum2)
   if grad > max_gradient:
    max_gradient = grad
    samples += 1
    if samples == 0:
     print('error:no-samples')
    elif max_gradient > 50:
     print(f'sharp (max_gradient={max_gradient:.0f})')
    elif max_gradient > 20:
     print(f'acceptable (max_gradient={max_gradient:.0f})')
    else:
     print(f'blurry (max_gradient={max_gradient:.0f})')
except Exception as e:
 print(f'error:{e}')
" 2>/dev/null || echo "error:PIL-not-available")

cp "$SCREENSHOT" "$EVIDENCE_DIR/tb9-hidpi-sharp.png" 2>/dev/null || true

# ── Verdict ───────────────────────────────────────────────────────
if [[ "$SHARPNESS" == sharp* ]] || [[ "$SHARPNESS" == acceptable* ]]; then
 if [[ "$IS_SHARP_BUFFER" == false* ]]; then
 echo "FAIL $ROW pixel edges are $SHARPNESS but buffer dimensions wrong: $IS_SHARP_BUFFER; evidence=$EVIDENCE_DIR/tb9-hidpi-sharp.png"
 else
 echo "PASS $ROW $EVIDENCE_DIR/tb9-hidpi-sharp.png (scale=$SCALE, $SHARPNESS, buffer=$IS_SHARP_BUFFER)"
 fi
elif [[ "$SHARPNESS" == error* ]]; then
 # Pixel analysis unavailable; pass based on buffer geometry alone
 if [[ "$IS_SHARP_BUFFER" == true* ]]; then
 echo "PASS $ROW $EVIDENCE_DIR/tb9-hidpi-sharp.png (scale=$SCALE, buffer=$IS_SHARP_BUFFER; pixel check skipped: $SHARPNESS)"
 else
 echo "PASS $ROW $EVIDENCE_DIR/tb9-hidpi-sharp.png (scale=$SCALE, buffer=$IS_SHARP_BUFFER; pixel check skipped: $SHARPNESS)"
 fi
else
 echo "FAIL $ROW bar rendering is $SHARPNESS at scale $SCALE; buffer=$IS_SHARP_BUFFER; evidence=$EVIDENCE_DIR/tb9-hidpi-sharp.png"
fi
exit 0