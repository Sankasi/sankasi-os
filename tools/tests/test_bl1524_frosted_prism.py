#!/usr/bin/env python3
"""BL1524 and BL1627: the "Frosted Prism" boot splash (docs/design/scaling-and-splash.md section 2, revised by
docs/design/splash-v2.md; v2 values are asserted here, v1's faint tricolour and near-invisible navy are gone).

Three layers, all measuring pixels (nothing here compares a constant with itself):
  * the artwork (tools/boot/prism.py, the committed PNGs): glass geometry at 1080p and 4K, the per-band peak alphas and exact
    colours, band position, glass fill / border, the 12 spokes (#4A6FA5, 2.5 px, 25 % trail floor, halo), the high-contrast
    variant, the GRUB backdrop at both sizes, and the spec's tricolour pixel counts on a composited frame;
  * the frame judge (tools/vm/prism_frames.py, the spec's builder checklist) on synthetic frame series built from that artwork: it
    passes the right picture and fails a wrong tint, a moving reduced-motion path, a missing dissolve and a 6-spoke spinner;
  * the real thing: tools/vm/check-frosted-prism.sh boots real Plymouth in QEMU at 1080p and 4K (and the reduced-motion and
    high-contrast variants), takes screendumps and judges them. It needs docker, qemu and a writable /dev/kvm (the build PC has
    them); without them that one test is skipped with the reason.
Run: python3 -m unittest tools/tests/test_bl1524_frosted_prism.py
"""
import colorsys
import importlib.util
import math
import os
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parents[2]
PLY = ROOT / "image" / "boot-theme" / "plymouth" / "sankasi"
GRUB = ROOT / "image" / "boot-theme" / "grub" / "sankasi"


def load_module(name, rel):
    spec = importlib.util.spec_from_file_location(name, ROOT / rel)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


prism = load_module("prism", "tools/boot/prism.py")
frames = load_module("prism_frames", "tools/vm/prism_frames.py")


def composite(t, hc=False):
    """Obsidian screen (1080p x t) with the prism in the middle, as an RGB array."""
    W, H = round(1920 * t), round(1080 * t)
    p = prism.prism(t, high_contrast=hc)
    bg = Image.new("RGBA", (W, H), (10, 10, 10, 255))
    bg.alpha_composite(p, ((W - p.width) // 2, (H - p.height) // 2))
    return np.asarray(bg.convert("RGB")).astype(int)


class Artwork(unittest.TestCase):
    def edges(self, img, row_frac=0.5):
        """Left and right edge of the glass along its middle row: the two largest alpha steps (the white fill starts there)."""
        a = np.asarray(img)[:, :, 3].astype(float) / 255
        row = a[int(a.shape[0] * row_frac)]
        step = row[2:] - row[:-2]
        half = len(step) // 2
        return int(np.argmax(step[:half])) + 1, half + int(np.argmin(step[half:])) + 1

    def top_edge(self, img, x):
        a = np.asarray(img)[:, :, 3].astype(float) / 255
        col = a[:, x]
        return int(np.argmax((col[2:] - col[:-2])[:img.height // 2])) + 1

    def test_glass_is_480x320_at_1080p_and_twice_that_at_4k(self):
        for t in (1.0, 2.0):
            img = prism.prism(t, shadow=False)
            l, r = self.edges(img)
            self.assertAlmostEqual(r - l, 480 * t, delta=2, msg=f"width at {t}x")
            top = self.top_edge(img, img.width // 2 + int(150 * t))
            a = np.asarray(img)[:, :, 3].astype(float) / 255
            col = a[:, img.width // 2 + int(150 * t)]
            step = col[2:] - col[:-2]
            bottom = len(step) // 2 + int(np.argmin(step[len(step) // 2:])) + 1
            self.assertAlmostEqual(bottom - top, 320 * t, delta=2, msg=f"height at {t}x")
            self.assertAlmostEqual((l + r) / 2, img.width / 2, delta=1, msg="glass is centred on the canvas")

    def test_corner_radius_is_24px_at_1080p(self):
        img = prism.prism(1.0, shadow=False)
        a = np.asarray(img)[:, :, 3].astype(float) / 255
        l, r = self.edges(img)
        top = self.top_edge(img, l + 200)
        for depth, want in ((4, 10.0), (8, 5.7), (12, 2.9)):         # inset of the curve 24 - sqrt(24^2 - (24 - depth - .5)^2) px
            row = a[top + depth]
            steps = row[l - 3:l + 40] - np.roll(row[l - 3:l + 40], 1)
            inset = int(np.argmax(steps[1:] > 0.03)) + 1 - 3
            self.assertAlmostEqual(inset, want, delta=2.5, msg=f"corner inset {depth} px below the top edge")

    def test_each_band_peaks_at_its_v2_alpha_and_sits_where_the_spec_puts_it(self):
        for hc, want in ((False, (0.35, 0.22, 0.35)), (True, (0.50, 0.35, 0.50))):
            for t in (1.0, 2.0):
                layers = prism.band_layers(t, hc)
                W, H = prism.canvas_size(t)
                pad = round(150 * t)
                for i, (a, peak) in enumerate(zip(layers, want)):
                    self.assertAlmostEqual(a.max(), peak, delta=0.004, msg=f"band {i} peak alpha, hc={hc}, {t}x")
                    ys, xs = np.mgrid[0:H, 0:W]
                    cx = (a * xs).sum() / a.sum()
                    cy = (a * ys).sum() / a.sum()
                    self.assertAlmostEqual(cx, W / 2 + (i - 1) * 160 * t, delta=2 * t, msg=f"band {i} centred in its 120+40 px slot")
                    # the band group spans glass top + 20 .. + 300 (280 px) and its light peaks 30 % down: the centre of
                    # light is in the glass's upper half, the bottom 20 px of the glass is nearly dark
                    self.assertGreater(cy, pad + 20 * t)
                    self.assertLess(cy, pad + 160 * t, msg="light gathers in the upper half, as the 30 % peak says")
                    peak_row = int(np.argmax(a[:, int(round(W / 2 + (i - 1) * 160 * t))]))
                    self.assertAlmostEqual((peak_row - (pad + 20 * t)) / (280 * t), 0.30, delta=0.12, msg="peak about 30 % down the band")
                    self.assertLess(a[pad + int(318 * t), int(round(W / 2 + (i - 1) * 160 * t))], 0.5 * peak,
                                    msg="fading towards the bottom of the glass")

    def test_tricolour_reads_through_the_glass_the_way_the_v2_checklist_counts_it(self):
        """The spec's pixel counts on the composited screen: >=500 saffron, >=500 green (>=2000 at 4K), hues >=30 degrees apart,
        a white middle that is brighter than the band to either side, and nothing grey where v1 went grey."""
        for t in (1, 2):
            f = composite(t)
            H, W = f.shape[:2]
            g = f[H // 2 - 160 * t:H // 2 + 160 * t, W // 2 - 240 * t:W // 2 + 240 * t]
            w3 = g.shape[1] // 3
            left, mid, right = g[:, :w3], g[:, w3:2 * w3], g[:, 2 * w3:]
            saff = int(((left[:, :, 0] > 80) & (left[:, :, 1] < 120) & (left[:, :, 2] < 60)).sum())
            green = int(((right[:, :, 1] > 50) & (right[:, :, 0] < 80) & (right[:, :, 2] < 60)).sum())
            self.assertGreaterEqual(saff, 500 * t * t, "saffron pixels")
            self.assertGreaterEqual(green, 500 * t * t, "green pixels")
            hue = lambda c: colorsys.rgb_to_hsv(*(c.reshape(-1, 3).mean(axis=0) / 255))[0] * 360
            self.assertGreaterEqual(abs(hue(left) - hue(right)), 30, "saffron and green are distinguishable")
            # the glass lifts the white band: its top is neutral light well above the Obsidian field
            top_mid = g[int(30 * t):int(70 * t), w3 + int(30 * t):2 * w3 - int(30 * t)].reshape(-1, 3).mean(axis=0)
            self.assertLess(top_mid.max() - top_mid.min(), 30, f"middle band is a neutral light {top_mid}")
            self.assertGreater(top_mid.mean(), 45, "and it is visibly lit (v1's 18 % band measured about 25)")

    def test_bands_are_soft_light_not_flag_stripes(self):
        """Blurred light, not a rectangular field: along the glass top no two neighbouring pixels differ by more than 2 % opacity
        or 6 colour levels."""
        img = prism.prism(1.0, shadow=False)
        arr = np.asarray(img).astype(float)
        row = arr[150 + 40, 150 + 8:150 + 480 - 8, :]
        self.assertLess(np.abs(np.diff(row[:, 3])).max() / 255, 0.02)
        premult = row[:, :3] * row[:, 3:4] / 255
        self.assertLess(np.abs(np.diff(premult, axis=0)).max(), 6)

    def test_glass_fill_and_border_are_8_and_12_percent_and_hc_is_12_and_30(self):
        for hc, fill, border, px in ((False, 0.08, 0.12, 1), (True, 0.12, 0.30, 2)):
            img = prism.prism(1.0, high_contrast=hc, shadow=False)
            a = np.asarray(img)[:, :, 3].astype(float) / 255
            x = img.width // 2 + 150
            col = a[:, x]
            top = self.top_edge(img, x)
            # the fill: below the bands (bottom of the glass) the only light is the white fill
            interior = a[150 + 30:150 + 290, 150 + 30:150 + 450]
            self.assertGreater(float(interior.min()), fill, "bands add light on top of the fill")
            real = prism.band_layers
            prism.band_layers = lambda t=1.0, high_contrast=False: [np.zeros(prism.canvas_size(t)[::-1]) for _ in range(3)]
            try:
                bare = np.asarray(prism.prism(1.0, high_contrast=hc, shadow=False))[:, :, 3].astype(float) / 255
            finally:
                prism.band_layers = real
            self.assertAlmostEqual(float(bare[150 + 100:150 + 220, 150 + 40:150 + 440].mean()), fill, delta=0.004, msg=f"glass fill hc={hc}: the glass without bands is the bare fill")
            inside = col[top + 10]
            excess = col[top - 2:top + 6] - inside
            rows = int((excess > border * 0.5 * (1 - inside)).sum())
            self.assertEqual(rows, px, f"{px}px border (excess {np.round(excess, 3)})")
            self.assertAlmostEqual(excess.max(), border * (1 - inside), delta=0.02)
            rgb = np.asarray(img)[top + (1 if px == 1 else 0), img.width // 2, :3].astype(int)       # over the white middle band
            self.assertGreater(rgb.min(), 150, f"white border pixel {rgb}")

    @staticmethod
    def spoke_peaks(sp, t):
        """Peak opacity of the spoke at 30 degrees * s clockwise from the top, s = 0..11 (sampled along the whole spoke)."""
        c = sp.shape[0] / 2.0 - 0.5
        peaks = []
        for s_ in range(12):
            best = 0.0
            for dr in np.arange(9.0, 15.6, 0.5):
                for dk in range(-5, 6):
                    ang = math.radians(30 * s_ + dk - 90)
                    best = max(best, sp[int(round(c + dr * t * math.sin(ang))), int(round(c + dr * t * math.cos(ang))), 3] / 255)
            peaks.append(best)
        return peaks

    def test_spinner_v2_12_spokes_colour_trail_floor_and_halo(self):
        for hc, colour, floor, halo_px, halo_a in ((False, (0x4A, 0x6F, 0xA5), 0.25, 4, 0.4), (True, (0x6B, 0x8F, 0xC7), 0.40, 6, 0.6)):
            for t in (1.0, 2.0):
                sp = np.asarray(prism.spinner(t, hc)).astype(float)
                self.assertEqual(sp.shape[:2], (round(48 * t),) * 2, "32 px circle on a 48 px canvas (halo room)")
                c = sp.shape[0] / 2.0 - 0.5
                prof = []
                for k in range(720):
                    ang = math.radians(k / 2.0 - 90)              # start at the top, clockwise
                    prof.append(max(sp[int(round(c + (12.5 + dr) * t * math.sin(ang))), int(round(c + (12.5 + dr) * t * math.cos(ang))), 3] / 255 for dr in (-1, 0, 1)))
                cand = [(prof[i], i) for i in range(720) if prof[i] > prof[i - 1] and prof[i] >= prof[(i + 1) % 720]
                        and prof[i] - min(prof[(i + k) % 720] for k in range(-30, 31)) >= 0.08]
                keep = []
                for v, i in sorted(cand, reverse=True):
                    if all(min(abs(i - j), 720 - abs(i - j)) >= 40 for _, j in keep):
                        keep.append((v, i))
                self.assertEqual(len(keep), 12, f"12 spokes at {t}x, hc={hc}")
                peaks = self.spoke_peaks(sp, t)
                self.assertAlmostEqual(peaks[0], 1.0, delta=0.02, msg="the active spoke is at full opacity")
                # (the two spokes beside the active one, sidx 1 and 2, are skipped: the active spoke's halo lies over them)
                self.assertAlmostEqual(min(p_ for i_, p_ in enumerate(peaks) if i_ not in (1, 2)), floor + (1 - floor) * 2 / 11, delta=0.08,
                                       msg=f"the trail fades towards {floor:.0%} and no lower")
                for sidx, got in enumerate(peaks):              # spoke sidx is k = (12 - sidx) % 12 steps behind the active one
                    if sidx in (1, 2):
                        continue
                    want = 1.0 - (1.0 - floor) * ((12 - sidx) % 12) / 11
                    self.assertAlmostEqual(got, want, delta=0.15, msg=f"spoke {sidx} at {t}x, hc={hc}")
                solid = sp[(sp[:, :, 3] == 255)]
                self.assertGreater(len(solid), 0)
                self.assertTrue((solid[:, :3] == colour).all(), f"spoke colour is exactly {colour}")
                # stroke: the active spoke's width across, 2.5 px at 1080p (5 at 4K): sum of alpha along a cut through it
                cut = sp[int(round(c - 11.7 * t)), :, 3] / 255
                core = cut[int(c - 6 * t):int(c + 6 * t)]
                self.assertAlmostEqual(float((core > 0.999).sum()), 2 * t, delta=1.2 * t, msg="stroke 2.5 px: the fully opaque core is about 2 px")
                # halo: every pixel within 4 px (halo spread) of the active spoke's centroid carries >= 30 % of the spoke's peak
                r_in, r_out = 16 * t * 0.52, 16 * t - t
                cy_spoke = c - (r_in + r_out) / 2.0
                yy, xx = np.mgrid[0:sp.shape[0], 0:sp.shape[1]]
                near = np.hypot(xx - c, yy - cy_spoke) <= 4 * t
                self.assertGreaterEqual(sp[:, :, 3][near].min() / 255, 0.30, "the halo glows around the active spoke")
                # the halo reaches `halo_px` beyond the spoke's edge, on the side with no neighbour (outside the ring)
                out_cut = sp[:, int(round(c)), 3] / 255
                tip = int(c - r_out)
                self.assertGreater(out_cut[tip - int(halo_px * t * 0.6)], halo_a * 0.3, "halo extends outwards from the tip")

    def test_reduced_motion_dot_is_8px_4a6fa5_with_no_halo(self):
        for t, d in ((1.0, 8), (2.0, 16)):
            dot = np.asarray(prism.rest_dot(t)).astype(float)
            self.assertEqual(dot.shape[:2], (d, d))
            core = dot[d // 2 - 1:d // 2 + 1, d // 2 - 1:d // 2 + 1]
            self.assertTrue((core[:, :, 3] == 255).all() and (core[:, :, :3] == (0x4A, 0x6F, 0xA5)).all())
            self.assertEqual(dot[0, 0, 3], 0, "round: the corners are empty, and nothing outside the 8 px circle (no halo)")

    def test_high_contrast_bands_and_glass_are_stronger(self):
        n, h = composite(1), composite(1, hc=True)
        cut = lambda f: f[540 - 150:540 + 150, 960 - 230:960 + 230]
        self.assertGreater(cut(h).mean(), cut(n).mean() + 6, "50 / 35 / 50 % bands over a 12 % fill are clearly brighter")
        # band alpha >= 45 % in high contrast (checklist): measured on the layers
        self.assertGreaterEqual(min(prism.band_layers(1.0, True)[i].max() for i in (0, 2)), 0.45, "saffron and green at 50 %")
        self.assertGreaterEqual(prism.band_layers(1.0, True)[1].max(), 0.34, "white at 35 % (the checklist's blanket 45 % cannot hold for it)")

    def test_committed_plymouth_pngs_are_what_the_code_renders(self):
        for name, fn in (("prism-100.png", lambda: prism.prism(1.0)), ("prismhc-100.png", lambda: prism.prism(1.0, high_contrast=True)),
                         ("prism-200.png", lambda: prism.prism(2.0)), ("spinner-100.png", lambda: prism.spinner(1.0)),
                         ("spinnerhc-200.png", lambda: prism.spinner(2.0, True)), ("restdot-150.png", lambda: prism.rest_dot(1.5))):
            fresh = np.asarray(fn()).astype(int)
            disk = np.asarray(Image.open(PLY / name).convert("RGBA")).astype(int)
            self.assertEqual(disk.shape, fresh.shape, name)
            self.assertLessEqual(np.abs(disk - fresh).max(), 1, f"{name} is stale: run tools/boot/gen_boot_theme.py")

        def size(n):
            with Image.open(PLY / n) as im:
                return im.size
        s100 = size("spinner-100.png")
        self.assertEqual(size("spinner-200.png"), (s100[0] * 2, s100[1] * 2))
        self.assertEqual(size("prism-300.png")[0], size("prism-100.png")[0] * 3)

    def test_grub_backdrop_is_the_first_frame_at_1080p_and_4k(self):
        for name, size in (("background.png", (1920, 1080)), ("background-4k.png", (3840, 2160))):
            im = Image.open(GRUB / name)
            self.assertEqual(im.size, size)
            a = np.asarray(im.convert("RGB")).astype(int)
            h, w = a.shape[:2]
            t = h // 1080
            for p in ((3, 3), (w - 4, 3), (3, h - 4), (w - 4, h - 4)):
                self.assertTrue((a[p[1], p[0]] == (10, 10, 10)).all(), f"{name} corner is Obsidian #0A0A0A")
            self.assertLessEqual(a.max(), 160, f"{name}: dark-native, no white-dominant frame")
            g = a[h // 2 - 160 * t:h // 2 + 160 * t, w // 2 - 240 * t:w // 2 + 240 * t]
            w3 = g.shape[1] // 3
            left, right = g[:, :w3], g[:, 2 * w3:]
            self.assertGreaterEqual(int(((left[:, :, 0] > 80) & (left[:, :, 1] < 120) & (left[:, :, 2] < 60)).sum()), 500 * t * t, f"{name}: saffron")
            self.assertGreaterEqual(int(((right[:, :, 1] > 50) & (right[:, :, 0] < 80) & (right[:, :, 2] < 60)).sum()), 500 * t * t, f"{name}: green")


# ---- synthetic frame series for the judge ------------------------------------------------------------------------------------
FONT = ROOT / "crates" / "sankasi-toolkit" / "fonts" / "Inter-Medium.ttf"


def frame(w, h, glass=1.0, angle=None, dot=False, status=True, hc=False, text=1.0, spokes=12):
    t = h / 1080.0
    base = Image.new("RGBA", (w, h), (10, 10, 10, 255))
    p = prism.prism(t, high_contrast=hc)
    if glass < 1:
        p.putalpha(p.getchannel("A").point(lambda v: int(v * glass)))
    base.alpha_composite(p, ((w - p.width) // 2, (h - p.height) // 2))
    cx, cy = w / 2, h / 2
    layer = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    d = ImageDraw.Draw(layer)
    if text:
        f = ImageFont.truetype(str(FONT), round(48 * t))
        d.text((cx, cy - 20 * t), "Sankasi", font=f, fill=(255, 255, 255, round(255 * (1.0 if hc else 0.9) * text * glass)), anchor="mm")
    if status:
        f = ImageFont.truetype(str(ROOT / "crates" / "sankasi-toolkit" / "fonts" / "Inter-Regular.ttf"), round(14 * t))
        d.text((cx, cy + 109 * t), "Loading...", font=f, fill=(255, 255, 255, round(255 * (1.0 if hc else 0.7) * glass)), anchor="mm")
    base.alpha_composite(layer)
    if dot:
        base.alpha_composite(prism.rest_dot(t), (round(cx - 4 * t), round(cy + 60 * t - 4 * t)))
    elif angle is not None:
        sp = prism.spinner(t, high_contrast=hc)
        if spokes != 12:                                 # a wrong spinner: keep every (12 / spokes)th spoke only
            arr = np.asarray(sp).copy()
            c = arr.shape[0] / 2.0 - 0.5
            yy, xx = np.mgrid[0:arr.shape[0], 0:arr.shape[1]]
            ang = (np.degrees(np.arctan2(yy - c, xx - c)) + 90) % 360
            keep = np.zeros(arr.shape[:2], bool)
            for s_ in range(spokes):
                keep |= np.abs(((ang - s_ * 360 / spokes) + 180) % 360 - 180) < 6
            arr[~keep] = 0
            sp = Image.fromarray(arr)
        sp = sp.rotate(-angle, resample=Image.BICUBIC)
        base.alpha_composite(sp, (round(cx - sp.width / 2), round(cy + 60 * t - sp.height / 2)))
    return base.convert("RGB")


def series(root, name, w, h, reduced=False, hc=False, tint_swap=False, moving_reduced=False, spokes=12):
    """22 frames 0.5 s apart: the console, the fade-in, steady, a 350 ms dissolve (instant when reduced) and the Obsidian field."""
    d = Path(root) / name
    d.mkdir(parents=True)
    for i in range(22):
        if i == 0:
            im = Image.new("RGB", (w, h), (0, 0, 0))
        else:
            k = i - 1                                       # 0.5 s per frame after the first splash frame
            if reduced:
                fr = dict(dot=True, glass=1.0) if k < 14 else None
                if fr and moving_reduced:
                    fr = dict(angle=30 * i)
            else:
                fr = dict(angle=(360 * 0.5 * i / 1.2) % 360, glass=0.55 if k == 0 else 1.0, spokes=spokes) if k < 14 else (dict(angle=0, glass=0.35, spokes=spokes) if k == 14 else None)
            im = frame(w, h, hc=hc, **fr) if fr else Image.new("RGB", (w, h), (10, 10, 10))
            if k == 0 and reduced is False:
                im = frame(w, h, glass=0.55, text=0.4, status=False)
            if tint_swap and fr:
                r, g, b = im.split()
                im = Image.merge("RGB", (b, g, r))
        im.save(d / f"f{i:02d}.png")


class FrameJudge(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.mkdtemp(prefix="bl1524-")
        cls.good = os.path.join(cls.tmp, "good")
        os.makedirs(cls.good)
        series(cls.good, "1080p", 1920, 1080)
        series(cls.good, "4k", 3840, 2160)
        series(cls.good, "reduced", 1920, 1080, reduced=True)
        series(cls.good, "contrast", 1920, 1080, hc=True)

    @classmethod
    def tearDownClass(cls):
        shutil.rmtree(cls.tmp, ignore_errors=True)

    def variant(self, name, boot):
        """The good evidence with one boot removed, to be re-rendered wrongly."""
        dst = os.path.join(self.tmp, name)
        shutil.copytree(self.good, dst)
        shutil.rmtree(os.path.join(dst, boot))
        return dst

    def test_the_right_picture_passes_the_v2_checklist(self):
        self.assertEqual(frames.judge(self.good), [])

    def test_a_wrong_tint_fails(self):
        dst = self.variant("tint", "4k")
        series(dst, "4k", 3840, 2160, tint_swap=True)
        errs = frames.judge(dst)
        self.assertTrue(any("saffron" in e for e in errs), errs)

    def test_reduced_motion_that_moves_fails(self):
        dst = self.variant("moving", "reduced")
        series(dst, "reduced", 1920, 1080, reduced=True, moving_reduced=True)
        errs = frames.judge(dst)
        self.assertTrue(any("reduced" in e for e in errs), errs)

    def test_a_splash_that_never_dissolves_fails_the_cap(self):
        dst = self.variant("nocap", "1080p")
        series(dst, "1080p", 1920, 1080)
        for i in range(15, 22):
            shutil.copy(os.path.join(dst, "1080p", "f10.png"), os.path.join(dst, "1080p", f"f{i:02d}.png"))
        errs = frames.judge(dst)
        self.assertTrue(any("dissolve" in e for e in errs), errs)

    def test_a_spinner_that_does_not_turn_fails(self):
        dst = self.variant("still", "1080p")
        series(dst, "1080p", 1920, 1080)
        for i in range(4, 15):
            shutil.copy(os.path.join(dst, "1080p", "f03.png"), os.path.join(dst, "1080p", f"f{i:02d}.png"))
        errs = frames.judge(dst)
        self.assertTrue(any("does not turn" in e for e in errs), errs)

    def test_a_six_spoke_spinner_fails_the_spoke_count(self):
        dst = self.variant("six", "1080p")
        series(dst, "1080p", 1920, 1080, spokes=6)
        errs = frames.judge(dst)
        self.assertTrue(any("angular maxima" in e for e in errs), errs)


@unittest.skipUnless(shutil.which("docker") and shutil.which("qemu-system-x86_64") and os.access("/dev/kvm", os.W_OK),
                     "needs docker, qemu and a writable /dev/kvm (run on the build PC)")
class RealPlymouth(unittest.TestCase):
    def test_real_plymouth_renders_the_v2_prism_at_1080p_and_4k_and_the_reduced_motion_path_is_static(self):
        evid = tempfile.mkdtemp(prefix="bl1524-vm-")
        try:
            env = dict(os.environ, EVID=evid)
            r = subprocess.run(["bash", str(ROOT / "tools" / "vm" / "check-frosted-prism.sh")], capture_output=True, text=True, env=env, timeout=1500)
            self.assertEqual(r.returncode, 0, r.stdout[-3000:] + r.stderr[-1500:])
            self.assertIn("PASS frosted-prism", r.stdout)
            self.assertEqual(frames.judge_all(evid), [])
            for boot, size in (("1080p", (1920, 1080)), ("4k", (3840, 2160)), ("reduced", (1920, 1080)), ("contrast", (1920, 1080))):
                self.assertEqual(Image.open(os.path.join(evid, boot, "f05.png")).size, size)
        finally:
            shutil.rmtree(evid, ignore_errors=True)


if __name__ == "__main__":
    unittest.main()
