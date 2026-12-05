#!/usr/bin/env bash
# The four depth wallpapers (horizon, prism, bloom, strata; tools/gen-wallpapers-depth.py): each in a dark and a light 3840x2160 picture
# plus its dynamic-<family> thumbnail (1280x720), so Settings lists them (Sankasi group and Dynamic group) and the compositor resolves
# dynamic-<family> by time of day with no code change; the top band is calm (nothing behind the bar) and the glass text contrast is >= 4.5.
set -euo pipefail
REPO_ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$REPO_ROOT"
python3 - <<'PY'
import os, sys
from PIL import Image
errs = []
for fam in ("horizon", "prism", "bloom", "strata"):
    for v in ("dark", "light"):
        p = f"design/wallpapers/sk-{fam}-{v}.png"
        if not os.path.isfile(p): errs.append(f"missing {p}"); continue
        if Image.open(p).size != (3840, 2160): errs.append(f"{p} is {Image.open(p).size}, not 3840x2160")
        if os.path.getsize(p) > 4_000_000: errs.append(f"{p} is {os.path.getsize(p)//1024} KiB: too big for a default")
    t = f"design/wallpapers/dynamic-{fam}.png"
    if not os.path.isfile(t): errs.append(f"missing {t}")
    elif Image.open(t).size != (1280, 720): errs.append(f"{t} is {Image.open(t).size}, not 1280x720")
for e in errs: print("FAIL:", e)
sys.exit(1 if errs else 0)
PY
python3 tools/wallpaper-calm.py > /tmp/wp-calm.$$ || { cat /tmp/wp-calm.$$; rm -f /tmp/wp-calm.$$; echo "FAIL: a depth wallpaper is not calm under the bar"; exit 1; }
rm -f /tmp/wp-calm.$$
python3 tools/wallpaper-contrast.py design/wallpapers/sk-horizon-*.png design/wallpapers/sk-prism-*.png design/wallpapers/sk-bloom-*.png design/wallpapers/sk-strata-*.png > /tmp/wp-contrast.$$ || { cat /tmp/wp-contrast.$$; rm -f /tmp/wp-contrast.$$; echo "FAIL: bar/popover text contrast under 4.5"; exit 1; }
rm -f /tmp/wp-contrast.$$
grep -q "gen-wallpapers-depth" tools/gen-wallpapers-depth.py || { echo "FAIL: generator missing"; exit 1; }
echo "PASS: depth wallpapers (4 families x dark/light, calm top band, contrast >= 4.5)"
