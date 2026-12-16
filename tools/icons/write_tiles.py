#!/usr/bin/env python3
"""BL4422: write the app tiles that follow design/icons/tile-colors.json (a saturated tile, a white glyph) from the generator, into both icon
themes (scalable, 16, 24 and the PNG sizes) and into design/icons/apps (<id>.svg, -light.svg, -dark.svg and their PNG sizes), which
build-deb.sh installs first. Only these apps: a full generator run no longer reproduces the hand-added files of the themes.
Run: python3 tools/icons/write_tiles.py"""
import os
import subprocess
import sys

ROOT = os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", ".."))
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import gen_icon_theme as g

NAMES = ("sankasi-settings", "sankasi-files", "sankasi-text", "sankasi-welcome", "sankasi-installer", "sankasi-terminal", "sankasi-store",
         "sankasi-camera", "sankasi-clock", "sankasi-image-viewer", "sankasi-maps", "sankasi-music", "sankasi-photos", "sankasi-weather", "sankasi-keyboard")

def render(src, dst, sz):
    subprocess.run(["rsvg-convert", "-w", str(sz), "-h", str(sz), "-o", dst, src], check=True)

def main():
    for name in NAMES:
        top, bottom, fn, _aliases = g.APPS[name]
        out = {}
        for dark, theme in ((False, "Sankasi"), (True, "Sankasi-Dark")):
            g.DARK = dark
            defs, glyph = fn()
            full = g.tile_svg(name, top, bottom, glyph, defs, small=False)
            small = g.tile_svg(name, top, bottom, glyph, defs, small=True)
            g.DARK = False
            for sub, svg in (("scalable/apps", full), ("16x16/apps", small), ("24x24/apps", small)):
                with open(os.path.join(ROOT, "design/icon-theme", theme, sub, name + ".svg"), "w") as f:
                    f.write(svg)
            src = os.path.join(ROOT, "design/icon-theme", theme, "scalable/apps", name + ".svg")
            for sz in g.RASTER_SIZES:
                dst = os.path.join(ROOT, "design/icon-theme", theme, f"{sz}x{sz}", "apps", name + ".png")
                if os.path.isdir(os.path.dirname(dst)):
                    render(src, dst, sz)
            out[dark] = full
        d = os.path.join(ROOT, "design/icons/apps")
        for fname, dark in ((f"{name}.svg", False), (f"{name}-light.svg", False), (f"{name}-dark.svg", True)):
            p = os.path.join(d, fname)
            if os.path.exists(p) or fname == f"{name}.svg":
                with open(p, "w") as f:
                    f.write(out[dark])
        for variant in ("light", "dark"):
            src = os.path.join(d, f"{name}-{variant}.svg")
            if not os.path.exists(src):
                src = os.path.join(d, f"{name}.svg")
            for f in os.listdir(d):
                if f.startswith(f"{name}-{variant}-") and f.endswith(".png"):
                    render(src, os.path.join(d, f), int(f.rsplit("-", 1)[1][:-4]))
    print(f"wrote {len(NAMES)} app tiles")

if __name__ == "__main__":
    main()
