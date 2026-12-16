#!/usr/bin/env python3
"""BL4345: the Plymouth theme's logo tiers from the owner's mark (design/brand/logo/sankasi-logo-1024.png).

prism-<tier>.png / prismhc-<tier>.png are the splash: the knot alone, 128 px at 100 % (192, 256, 384 at 150 / 200 / 300 %), centred on the black background by the script.
mark-<tier>.png is the same knot, smaller (96 px at 100 %), above the password card. Run from the repo root; the PNGs are committed."""
import os

from PIL import Image

R = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
SRC = Image.open(os.path.join(R, "design/brand/logo/sankasi-logo-1024.png")).convert("RGBA")
OUT = os.path.join(R, "image/boot-theme/plymouth/sankasi")
for tier, k in (("100", 1.0), ("150", 1.5), ("200", 2.0), ("300", 3.0)):
    for name, px in (("prism", 128), ("prismhc", 128), ("mark", 96)):
        s = round(px * k)
        SRC.resize((s, s), Image.LANCZOS).save(os.path.join(OUT, f"{name}-{tier}.png"))
print("ok")
