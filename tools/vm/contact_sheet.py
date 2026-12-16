#!/usr/bin/env python3
"""tools/vm/contact_sheet.py OUT.png [--cols N] [--thumb WxH] LABEL=FILE ...: a labelled grid of screenshots (the installer's steps,
the Welcome flow) as one PNG, for reviews against the design themes."""
import argparse

from PIL import Image, ImageDraw, ImageFont


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("out")
    ap.add_argument("--cols", type=int, default=4)
    ap.add_argument("--thumb", default="480x270")
    ap.add_argument("items", nargs="+", help="LABEL=FILE")
    a = ap.parse_args()
    tw, th = (int(v) for v in a.thumb.split("x"))
    pad, lab = 12, 22
    n = len(a.items)
    rows = (n + a.cols - 1) // a.cols
    sheet = Image.new("RGB", (a.cols * (tw + pad) + pad, rows * (th + lab + pad) + pad), (18, 18, 22))
    d = ImageDraw.Draw(sheet)
    try:
        font = ImageFont.truetype("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf", 13)
    except Exception:
        font = ImageFont.load_default()
    for i, it in enumerate(a.items):
        label, _, path = it.partition("=")
        x = pad + (i % a.cols) * (tw + pad)
        y = pad + (i // a.cols) * (th + lab + pad)
        try:
            im = Image.open(path).convert("RGB").resize((tw, th), Image.LANCZOS)
        except Exception:
            im = Image.new("RGB", (tw, th), (60, 20, 20))
        sheet.paste(im, (x, y + lab))
        d.text((x, y + 3), label, fill=(220, 220, 230), font=font)
    sheet.save(a.out)
    print(a.out)


if __name__ == "__main__":
    main()
