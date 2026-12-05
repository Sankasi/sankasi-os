#!/usr/bin/env bash
# BL698: the default wallpaper must have real structure so frosted glass reads over it, be shipped, and be the
# default. Checks the picture itself (size, colour spread, local detail a blur visibly changes) and the packaging.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
WP="$ROOT/compositor/assets/wallpapers/aurora.png"
PASS=0; FAIL=0
ok()  { echo " PASS: $1"; PASS=$((PASS + 1)); }
bad() { echo " FAIL: $1" >&2; FAIL=$((FAIL + 1)); }

[ -f "$WP" ] && ok "aurora.png exists" || { bad "aurora.png missing"; exit 1; }
grep -q "aurora.png" "$ROOT/compositor/assets/wallpapers/LICENSE.txt" && ok "licence note names aurora.png (self-generated, CC0)" || bad "no licence note for aurora.png"
[ -f "$ROOT/tools/gen-default-wallpaper.py" ] && ok "generator script is in the repo" || bad "generator missing"
for s in build-deb.sh build-unified-deb.sh; do
 if grep -q "ln -sf fluid-default-dark.png" "$ROOT/image/$s"; then ok "$s makes fluid-default the default.png"; else bad "$s does not link fluid-default as default"; fi
done
python3 -I - "$WP" <<'PY' && ok "picture has the structure glass needs" || bad "picture is too flat or off-size"
import sys
from PIL import Image, ImageChops, ImageFilter, ImageStat
im = Image.open(sys.argv[1]).convert("RGB")
assert im.size == (3840, 2160), im.size
s = im.resize((960, 540))
lum = ImageStat.Stat(s.convert("L"))
assert 40 <= lum.mean[0] <= 110, f"mean luminance {lum.mean[0]:.0f}: light text must stay readable, and not near-black"
assert lum.stddev[0] >= 6, f"luminance spread {lum.stddev[0]:.1f}: too flat (the old default was ~1)"
# colour variety: the picture spans several hues, not one dark tone
buckets = {(r // 24, g // 24, b // 24) for r, g, b in s.getdata()}
assert len(buckets) >= 60, f"only {len(buckets)} colour buckets"
# local detail: what a 16 px blur removes (lines, points) must be visible, so the glass visibly changes it
blur = im.filter(ImageFilter.GaussianBlur(16))
d = ImageStat.Stat(ImageChops.difference(im, blur).convert("L"))
assert d.mean[0] >= 0.6, f"blur changes the picture by only {d.mean[0]:.2f}: nothing for the glass to show"
PY
echo "BL698: $PASS passed, $FAIL failed"
[ "$FAIL" -eq 0 ]
