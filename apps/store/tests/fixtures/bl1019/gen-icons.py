#!/usr/bin/env python3
"""Generate the BL1019 Store fixture icons: 12 simple, original placeholder icons (no third-party artwork) under the
file names the DEP-11 catalog (catalog.yml) refers to, in the same mix of PNG colour types the Store decoder must
handle (RGBA, RGB, grayscale, grayscale+alpha, palette+alpha), plus reference-rgba.png, a Pillow-normalised RGBA
contact sheet (one 64 px column per icon, in Browse order) used as an independent oracle.

    python3 apps/store/tests/fixtures/bl1019/gen-icons.py
"""
import io
import os
import tarfile

from PIL import Image, ImageDraw

HERE = os.path.dirname(os.path.abspath(__file__))
# (file name, PNG mode, colour, shape), in the contact sheet's (Browse) order
ICONS = [
    ("0ad_0ad.png", "RGBA", (191, 135, 0), "diamond"),
    ("mrpt-apps_2d-slam-demo.png", "P", (52, 120, 246), "circle"),
    ("lomiri-tfamanager-app_logo.png", "P", (230, 60, 60), "chevron"),
    ("3dchess_3dchess.png", "L", (90, 90, 90), "grid"),
    ("displaycal_displaycal-3dlut-maker.png", "RGBA", (110, 110, 20), "stripes"),
    ("3depict_3depict.png", "RGBA", (233, 84, 32), "triangle"),
    ("4pane_4Pane.png", "RGBA", (46, 160, 67), "quad"),
    ("a2d_logo_a2d.png", "LA", (40, 40, 40), "ring"),
    ("abe_abe.png", "RGB", (130, 80, 223), "bars"),
    ("abiword_abiword.png", "RGBA", (20, 110, 190), "page"),
    ("accerciser_accerciser.png", "RGBA", (200, 40, 90), "cross"),
    ("acetoneiso_Acetino2.png", "RGBA", (0, 150, 150), "disc"),
]


def draw_icon(colour, shape):
    im = Image.new("RGBA", (64, 64), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    light = tuple(min(255, c + 90) for c in colour) + (255,)
    d.rounded_rectangle((4, 4, 59, 59), radius=12, fill=colour + (255,))
    if shape == "circle":
        d.ellipse((18, 18, 45, 45), fill=light)
    elif shape == "grid":
        for i in range(4):
            for j in range(4):
                if (i + j) % 2 == 0:
                    d.rectangle((12 + i * 10, 12 + j * 10, 21 + i * 10, 21 + j * 10), fill=light)
    elif shape == "triangle":
        d.polygon([(32, 14), (50, 48), (14, 48)], fill=light)
    elif shape == "quad":
        d.rectangle((14, 14, 30, 30), fill=light)
        d.rectangle((34, 34, 50, 50), fill=light)
    elif shape == "diamond":
        d.polygon([(32, 12), (52, 32), (32, 52), (12, 32)], fill=light)
    elif shape == "ring":
        d.ellipse((14, 14, 50, 50), outline=light, width=7)
    elif shape == "bars":
        for k, hgt in enumerate((18, 30, 24, 38)):
            d.rectangle((14 + k * 10, 50 - hgt, 20 + k * 10, 50), fill=light)
    elif shape == "page":
        d.rectangle((18, 12, 46, 52), fill=light)
        for k in range(4):
            d.line((22, 20 + k * 8, 42, 20 + k * 8), fill=colour + (255,), width=2)
    elif shape == "cross":
        d.rectangle((27, 12, 37, 52), fill=light)
        d.rectangle((12, 27, 52, 37), fill=light)
    elif shape == "disc":
        d.ellipse((12, 12, 52, 52), fill=light)
        d.ellipse((28, 28, 36, 36), fill=colour + (255,))
    elif shape == "stripes":
        for k in range(5):
            d.line((10 + k * 10, 54, 30 + k * 10, 10), fill=light, width=4)
    elif shape == "chevron":
        d.line((16, 22, 32, 40, 48, 22), fill=light, width=8)
    return im


def encode(im, mode):
    if mode == "RGB":
        out = Image.new("RGB", im.size, (255, 255, 255))
        out.paste(im, mask=im.split()[3])
    elif mode == "L":
        flat = Image.new("RGB", im.size, (255, 255, 255))
        flat.paste(im, mask=im.split()[3])
        out = flat.convert("L")
    elif mode == "LA":
        out = im.convert("LA")
    elif mode == "P":
        out = im.quantize(colors=16)  # palette with a transparent entry
    else:
        out = im
    buf = io.BytesIO()
    out.save(buf, "PNG")
    return buf.getvalue()


tar_buf = io.BytesIO()
sheet = Image.new("RGBA", (64 * len(ICONS), 64), (0, 0, 0, 0))
with tarfile.open(fileobj=tar_buf, mode="w:gz") as tar:
    for slot, (name, mode, colour, shape) in enumerate(ICONS):
        data = encode(draw_icon(colour, shape), mode)
        info = tarfile.TarInfo(name)
        info.size, info.mode, info.mtime = len(data), 0o644, 1733356800
        tar.addfile(info, io.BytesIO(data))
        sheet.paste(Image.open(io.BytesIO(data)).convert("RGBA"), (slot * 64, 0))
open(os.path.join(HERE, "icons-64x64.tar.gz"), "wb").write(tar_buf.getvalue())
sheet.save(os.path.join(HERE, "reference-rgba.png"))
print("wrote", len(ICONS), "icons and reference-rgba.png")
