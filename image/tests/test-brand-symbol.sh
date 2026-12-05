#!/usr/bin/env bash
# BL4345: the Sankasi OS mark is the owner's logo (design/brand/logo, chosen 3 Dec 2026 "use this logo": a blue, cyan and green interlocking ribbon knot) and nothing else.
# This fails if an old legacy "TH" / blue-S mark asset is still in the tree, if the icon-theme logo names do not carry the new mark, if the packages do not install it as
# /usr/share/pixmaps/sankasi-logo.png and hicolor icons, or if the boot-theme tiers are not the knot.
set -euo pipefail
R="$(cd "$(dirname "$0")/../.." && pwd)"
fail() { echo "FAIL: $*"; exit 1; }
for sz in 16 24 32 48 64 96 128 256 512 1024; do [ -s "$R/design/brand/logo/sankasi-logo-$sz.png" ] || fail "design/brand/logo/sankasi-logo-$sz.png is missing"; done
if find "$R" -path "$R/target" -prune -o -path "$R/.git" -prune -o \( -iname '*legacy-brand-symbol*' -o -iname '*legacy-brand-mark*' -o -iname '*legacy-brand-lockup*' \) -print | grep -q .; then fail "an old Sankasi mark asset is still in the tree"; fi
if grep -rIl "Legacy T Mark" "$R/image" "$R/design" "$R/tools" "$R/apps" "$R/compositor" 2>/dev/null | grep -v test-brand-symbol; then fail "the old 'Legacy T Mark' placeholder is still in the tree"; fi
for t in Sankasi Sankasi-Dark; do
    for d in scalable 16x16 24x24; do
        p="$R/design/icon-theme/$t/$d/apps/sankasi-logo.svg"
        grep -q 'data:image/png;base64,' "$p" || fail "$p does not carry the new mark"
    done
done
grep -q '^LOGO=sankasi-logo' "$R/image/os-release" || fail "os-release LOGO is not sankasi-logo"
grep -q 'usr/share/pixmaps/sankasi-logo.png' "$R/image/build-deb.sh" && grep -q 'hicolor/${sz}x${sz}/apps/sankasi-logo.png' "$R/image/build-deb.sh" || fail "build-deb.sh does not install the pixmap and hicolor logo"
python3 - "$R" <<'PY' || fail "the boot-theme tiers are not the knot (cyan, blue and green)"
import sys
from PIL import Image
r = sys.argv[1]
for p, px in (("image/boot-theme/plymouth/sankasi/prism-100.png", 128), ("image/boot-theme/plymouth/sankasi/prism-200.png", 256), ("image/boot-theme/plymouth/sankasi/mark-100.png", 96), ("image/boot-theme/grub/sankasi/mark-192.png", 192)):
    im = Image.open(f"{r}/{p}").convert("RGBA")
    assert im.size == (px, px), (p, im.size)
    cols = [q for q in im.getdata() if q[3] > 200]
    assert cols, p
    green = sum(1 for q in cols if q[1] > q[0] + 30 and q[1] > q[2] - 10)
    blue = sum(1 for q in cols if q[2] > q[0] + 30)
    assert green > 20 and blue > 20, (p, green, blue)
PY
echo "PASS: the owner's logo is the only Sankasi OS mark"
