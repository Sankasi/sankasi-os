#!/usr/bin/env python3
"""tools/vm/boot_shots.py: boot a kernel + initramfs in QEMU, take screendumps through QMP at given times, type keys, and judge them.

Used by tools/vm/check-boot-splash.sh (a3's QEMU harness style: headless, QMP screendump, KVM when usable, else TCG).
  boot_shots.py run --kernel K --initrd I --out DIR --at 3:a,9:b [--act 6:type:text] [--act 10:key:ret] [--append CMDLINE] [--disk IMG] [--res 1920x1080]
"""
import argparse
import json
import os
import socket
import subprocess
import sys
import time

from PIL import Image


def run(a):
    os.makedirs(a.out, exist_ok=True)
    sock = os.path.join(a.out, "qmp.sock")
    if os.path.exists(sock):
        os.remove(sock)
    w, h = a.res.split("x")
    cmd = ["qemu-system-x86_64", "-m", "2048", "-smp", "2", "-kernel", a.kernel, "-initrd", a.initrd, "-append", a.append,
           "-device", f"virtio-vga,xres={w},yres={h}", "-display", "none", "-qmp", f"unix:{sock},server,nowait",
           "-serial", f"file:{os.path.join(a.out, 'serial.log')}", "-no-reboot"]
    kvm = os.access("/dev/kvm", os.W_OK)
    cmd += ["-enable-kvm", "-cpu", "host"] if kvm else ["-cpu", "max"]
    if a.disk:
        cmd += ["-drive", f"file={a.disk},format=raw,if=virtio"]
    scale = 1 if kvm else 3
    p = subprocess.Popen(cmd)
    try:
        for _ in range(100):
            if os.path.exists(sock):
                break
            time.sleep(0.1)
        s = socket.socket(socket.AF_UNIX)
        s.connect(sock)
        f = s.makefile("rw")
        f.readline()

        def q(c, **args):
            f.write(json.dumps({"execute": c, "arguments": args}) + "\n")
            f.flush()
            while True:
                r = json.loads(f.readline())
                if "return" in r or "error" in r:
                    return r

        q("qmp_capabilities")
        t0 = time.time()
        events = [(float(x.split(":")[0]) * scale, "shot", x) for x in a.at.split(",") if x] + \
                 [(float(x.split(":")[0]) * scale, "act", x) for x in a.act]
        for t, kind, spec in sorted(events):
            while time.time() - t0 < t:
                time.sleep(0.05)
            if kind == "act":
                _, how, what = spec.split(":", 2)
                for k in ([what] if how == "key" else list(what)):
                    q("send-key", keys=[{"type": "qcode", "data": k}])
                    time.sleep(0.12)
                continue
            name = spec.split(":")[1]
            ppm = os.path.abspath(os.path.join(a.out, name + ".ppm"))
            q("screendump", filename=ppm)
            time.sleep(0.3)
            Image.open(ppm).save(os.path.join(a.out, name + ".png"))
            os.remove(ppm)
            print("shot", name, round(time.time() - t0, 1))
    finally:
        p.kill()

# ---- judging -------------------------------------------------------------------------------------------------------------
def lum(px):
    return 0.2126 * px[0] + 0.7152 * px[1] + 0.0722 * px[2]

def load(path):
    return Image.open(path).convert("RGB")

def check_splash(png, res=(1920, 1080)):
    """The Frosted Prism splash (BL1524): the Obsidian field in the corners, the lit glass panel (480 x 320 at 1080p) in the middle
    and the white live wordmark in it, and not the text console (black with grey text rows)."""
    im = load(png)
    w, h = im.size
    s = h / 1080.0
    errs = []
    corner = [im.getpixel(p) for p in ((5, 5), (w - 6, 5), (5, h - 6), (w - 6, h - 6))]
    if any(max(abs(c[i] - 10) for i in range(3)) > 3 for c in corner):
        errs.append(f"corners are not the Obsidian field #0A0A0A: {corner}")
    glass = [lum(im.getpixel((w // 2 + dx, h // 2 + dy))) for dx in range(-200, 201, 40) for dy in (-140, 100, 140)]
    if sum(glass) / len(glass) < 16:
        errs.append(f"the glass panel is not lit (mean luma {sum(glass) / len(glass):.1f})")
    word = sum(1 for x in range(w // 2 - int(120 * s), w // 2 + int(120 * s)) for y in range(int(h / 2 - 44 * s), int(h / 2 + 4 * s))
               if lum(im.getpixel((x, y))) > 230)
    if word < 300 * s * s:
        errs.append(f"no white wordmark in the glass ({word} bright pixels)")
    return errs

def progress_head(png):
    """Right-most x of the bright progress fill on the line under the mark (None when no line)."""
    im = load(png)
    w, h = im.size
    best = None
    for y in range(int(h * 0.44 + h * 0.07), int(h * 0.44 + h * 0.11)):
        run_end = None
        for x in range(w // 2 - int(h * 0.12), w // 2 + int(h * 0.12)):
            if lum(im.getpixel((x, y))) > 200:
                run_end = x
        if run_end is not None:
            best = max(best or 0, run_end)
    return best

def check_card(png, typed):
    """The glass card is up: the text band has bright glyph pixels, and `typed` bullet dots are in the field."""
    im = load(png)
    w, h = im.size
    errs = []
    # find the card: scan the lower-middle for the panel border; use fixed layout fractions of the script (cy 0.44, lift 96/1080)
    s = h / 1080.0
    top = int((h * 0.44 - 96 * s) + 148 * s / 2 + 36 * s + 12 * s)       # card top (script: py + panel_pad)
    text_band = [(x, y) for y in range(top + int(40 * s), top + int(78 * s)) for x in range(w // 2 - int(220 * s), w // 2 + int(220 * s))]
    bright = sum(1 for p in text_band if lum(im.getpixel(p)) > 170)
    if bright < 150 * s:
        errs.append(f"no prompt text in the card ({bright} bright pixels)")
    fy = top + int(102 * s) + int(24 * s)
    dots, inside = 0, False
    for x in range(w // 2 - int(236 * s), w // 2 + int(236 * s)):
        b = lum(im.getpixel((x, fy))) > 200
        if b and not inside:
            dots += 1
        inside = b
    if dots != typed:
        errs.append(f"{dots} bullets in the field, {typed} typed")
    return errs

def mean_luma(png):
    im = load(png).resize((64, 36))
    px = list(im.get_flattened_data()) if hasattr(im, "get_flattened_data") else list(im.getdata())
    return sum(lum(p) for p in px) / len(px)

def check_bars(png):
    """A colour-bar picture (what modetest draws, standing in for the compositor's first frame): bright, many distinct colours."""
    im = load(png)
    w, h = im.size
    cols = {tuple(c // 64 for c in im.getpixel((x, h // 4))) for x in range(0, w, w // 64)}
    errs = []
    if mean_luma(png) < 30:
        errs.append(f"the screen is dark (mean luma {mean_luma(png):.1f})")
    if len(cols) < 5:
        errs.append(f"not a colour-bar picture ({len(cols)} distinct colours)")
    return errs

def card_gone(png):
    im = load(png)
    w, h = im.size
    s = h / 1080.0
    errs = []
    top = int((h * 0.44 - 96 * s) + 148 * s / 2 + 36 * s)
    # after the unlock the mark is back at the middle and nothing bright sits where the field was
    fy = int(h * 0.44 + 148 * s / 2 + 140 * s)
    if any(lum(im.getpixel((x, fy))) > 200 for x in range(w // 2 - int(236 * s), w // 2 + int(236 * s))):
        errs.append("something bright where the password field was")
    return errs

def same_pixels(a, b):
    return load(a).tobytes() == load(b).tobytes()

def main():
    ap = argparse.ArgumentParser()
    sub = ap.add_subparsers(dest="cmd", required=True)
    r = sub.add_parser("run")
    r.add_argument("--kernel", required=True); r.add_argument("--initrd", required=True)
    r.add_argument("--out", required=True); r.add_argument("--at", default="3:a")
    r.add_argument("--act", action="append", default=[]); r.add_argument("--append", default="quiet splash")
    r.add_argument("--disk"); r.add_argument("--res", default="1920x1080")
    sm = sub.add_parser("same"); sm.add_argument("a"); sm.add_argument("b"); sm.add_argument("--differ", action="store_true")
    j = sub.add_parser("judge")
    j.add_argument("kind", choices=["splash", "progress", "card", "gone", "bars", "black"]); j.add_argument("png"); j.add_argument("--typed", type=int, default=0)
    a = ap.parse_args()
    if a.cmd == "run":
        run(a)
    elif a.cmd == "same":
        eq = same_pixels(a.a, a.b)
        sys.exit(0 if eq != a.differ else 1)
    else:
        errs = {"splash": lambda: check_splash(a.png), "card": lambda: check_card(a.png, a.typed), "gone": lambda: card_gone(a.png),
                "progress": lambda: [] if progress_head(a.png) else ["no progress fill"], "bars": lambda: check_bars(a.png), "black": lambda: [] if mean_luma(a.png) < 4 else [f"not black (mean luma {mean_luma(a.png):.1f})"]}[a.kind]()
        for e in errs:
            print("FAIL:", e)
        sys.exit(1 if errs else 0)

if __name__ == "__main__":
    main()
