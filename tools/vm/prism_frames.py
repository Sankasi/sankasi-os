#!/usr/bin/env python3
"""tools/vm/prism_frames.py (BL1524, v2 BL1627): judge the screendump frames of the Frosted Prism Plymouth theme that
tools/vm/check-frosted-prism.sh records from real Plymouth in QEMU.

Layout: <evidence>/<boot>/f00.png ... for boot in 1080p, 4k, reduced, contrast (one frame every 0.5 s). The checks measure the
frames, not the sources, and are the "Builder Checklist" of docs/design/splash-v2.md: the Obsidian field, the glass bounds, the
saffron / green / white band pixel counts and the hue separation, the spinner contrast, spoke count, halo and turn, the
wordmark and glass-border contrast, the same picture at 4K as at 1080p, the static reduced-motion path, the high-contrast
deltas and the 8 s cap. Usage: prism_frames.py <evidence-dir>   (prints FAIL lines and exits 1, or prints PASS).
Where the spec's own numbers cannot both hold (its "outside the glass + 20 px is exactly #0A0A0A" against its own 40 px blur and
32 px shadow) the pure-Obsidian margin is measured outside the artwork's bleed (glass + 150 px).
"""
import colorsys
import math
import os
import sys

import numpy as np
from PIL import Image

OBSIDIAN = np.array([10, 10, 10])
SPIN = np.array([0x4A, 0x6F, 0xA5])
SPIN_HC = np.array([0x6B, 0x8F, 0xC7])


def load(path):
    return np.asarray(Image.open(path).convert("RGB")).astype(int)


def luma(a):
    return a @ np.array([0.2126, 0.7152, 0.0722])


def rel_lum(rgb):
    """WCAG relative luminance of sRGB 0..255 values (array (..., 3))."""
    c = np.asarray(rgb, dtype=float) / 255.0
    lin = np.where(c <= 0.03928, c / 12.92, ((c + 0.055) / 1.055) ** 2.4)
    return lin @ np.array([0.2126, 0.7152, 0.0722])


def contrast(l1, l2):
    hi, lo = max(l1, l2), min(l1, l2)
    return (hi + 0.05) / (lo + 0.05)


def frames(d):
    names = sorted(f for f in os.listdir(d) if f.startswith("f") and f.endswith(".png"))
    return [load(os.path.join(d, n)) for n in names]


def phases(fr):
    """(start, steady, dissolved): the first splash frame, the frames at full strength, the first frame after the dissolve."""
    means = [float(luma(f).mean()) for f in fr]
    start = next((i for i, m in enumerate(means) if m > 5), None)
    if start is None:
        return None, [], None
    top = max(means)
    dim = next((i for i in range(start + 1, len(fr)) if means[i] < top * 0.97), len(fr))
    steady = [i for i in range(start + 3, dim) if means[i] > top * 0.995]      # 1.5 s in: intro, spinner start and status fade are over
    done = next((i for i in range(dim, len(fr)) if np.abs(fr[i] - OBSIDIAN).max() <= 2), None)
    return start, steady, done


def geometry(f):
    """Panel box, wordmark / spinner / status rows of one frame (spec numbers scaled by the frame height / 1080)."""
    h, w = f.shape[:2]
    t = h / 1080.0
    cx, cy = w / 2.0, h / 2.0
    return dict(t=t, w=w, h=h, panel=(round(cx - 240 * t), round(cy - 160 * t), round(cx + 240 * t), round(cy + 160 * t)),
                word=(round(cx - 120 * t), round(cy - 20 * t - 24 * t), round(cx + 120 * t), round(cy - 20 * t + 24 * t)),
                spin=(round(cx - 24 * t), round(cy + 36 * t), round(cx + 24 * t), round(cy + 84 * t)),      # the 48 px canvas (32 px circle + halo)
                circle=(round(cx - 16 * t), round(cy + 44 * t), round(cx + 16 * t), round(cy + 76 * t)),
                status=(round(cx - 100 * t), round(cy + 100 * t), round(cx + 100 * t), round(cy + 118 * t)))


def box(f, b):
    x0, y0, x1, y1 = b
    return f[y0:y1, x0:x1]


def count_near(region, colour, tol):
    return int((np.abs(region - colour).max(axis=2) <= tol).sum())


def count_spin(region):
    """Pixels carrying the spinner's blue tint: blue clearly above red, and not near-neutral glass."""
    return int(((region[:, :, 2] - region[:, :, 0] >= 45) & (region[:, :, 2] >= 105)).sum())


def hue_deg(rgb):
    return colorsys.rgb_to_hsv(*(np.asarray(rgb, dtype=float) / 255.0))[0] * 360.0


def glass_edges(f, g):
    """Left edge column of the glass on its middle row, found as the strongest brightening step near the expected place."""
    y = (g["panel"][1] + g["panel"][3]) // 2
    t = g["t"]
    row = luma(f[y])
    x0 = g["panel"][0]
    xs = range(x0 - int(8 * t), x0 + int(8 * t))
    best = max(xs, key=lambda x: row[x + 1] - row[x - 2])
    x1 = g["panel"][2]
    xs = range(x1 - int(8 * t), x1 + int(8 * t))
    best2 = max(xs, key=lambda x: row[x - 1] - row[x + 2])
    return best, best2


def judge_still(name, f, errs, high_contrast=False):
    g = geometry(f)
    t = g["t"]
    h, w = f.shape[:2]
    x0, y0, x1, y1 = g["panel"]
    # background purity: Obsidian everywhere beyond the artwork's bleed (glass + 150 px), and in the corners
    m = int(150 * t)
    outside = np.ones((h, w), bool)
    outside[max(y0 - m, 0):y1 + m, max(x0 - m, 0):x1 + m] = False
    if np.abs(f[outside] - OBSIDIAN).max() > 2:
        errs.append(f"{name}: the field outside the glass and its bleed is not pure Obsidian #0A0A0A")
    # glass panel bounds: 480 x 320 (960 x 640 at 4K) within 2 px
    le, re = glass_edges(f, g)
    if abs(le - x0) > 2 or abs(re - x1) > 2:
        errs.append(f"{name}: the glass spans x {le}..{re}, not {x0}..{x1} (480 px at 1080p)")
    inner = f[y0 + int(20 * t):y1 - int(20 * t), x0 + int(20 * t):x1 - int(20 * t)]
    if luma(inner).mean() < 18:
        errs.append(f"{name}: the glass panel is not lit (mean luma {luma(inner).mean():.1f})")
    # checklist: band pixel counts in the thirds of the glass (the middle third includes the wordmark, as the spec's crops do)
    k = t * t
    glass = f[y0:y1, x0:x1]
    w3 = glass.shape[1] // 3
    left, mid, right = glass[:, :w3], glass[:, w3:2 * w3], glass[:, 2 * w3:]
    n_s = int(((left[:, :, 0] > 80) & (left[:, :, 1] < 120) & (left[:, :, 2] < 60)).sum())
    n_g = int(((right[:, :, 1] > 50) & (right[:, :, 0] < 80) & (right[:, :, 2] < 60)).sum())
    n_w = int((mid > 100).all(axis=2).sum())
    if n_s < 500 * k:
        errs.append(f"{name}: only {n_s} saffron pixels in the left third (need {int(500 * k)})")
    if n_g < 500 * k:
        errs.append(f"{name}: only {n_g} green pixels in the right third (need {int(500 * k)})")
    if n_w < 300 * k:
        errs.append(f"{name}: only {n_w} white pixels in the middle third (need {int(300 * k)})")
    hl, hr = hue_deg(left.reshape(-1, 3).mean(axis=0)), hue_deg(right.reshape(-1, 3).mean(axis=0))
    if abs(hl - hr) < 30:
        errs.append(f"{name}: saffron and green are not distinguishable (mean hues {hl:.0f} and {hr:.0f} degrees)")
    # saffron is on the left, green on the right (not just two different colours)
    ml, mr = left.reshape(-1, 3).mean(axis=0), right.reshape(-1, 3).mean(axis=0)
    if not (ml[0] > ml[1] + 8 and ml[1] > ml[2] + 8):
        errs.append(f"{name}: the left band is not saffron (mean rgb {ml.round().tolist()})")
    if not (mr[1] > mr[0] + 8 and mr[1] > mr[2] + 8):
        errs.append(f"{name}: the right band is not green (mean rgb {mr.round().tolist()})")
    # no flag: the colours bleed softly, so no hard vertical colour edge
    by = (y0 + int(10 * t), y0 + int(80 * t))
    row = f[by[0]:by[1], x0 + int(10 * t):x1 - int(10 * t)].mean(axis=0)
    if np.abs(np.diff(row, axis=0)).max() > 6 * t:
        errs.append(f"{name}: a hard colour edge in the bands (max step {np.abs(np.diff(row, axis=0)).max():.1f})")
    # glass border: its pixels are at least 1.5x as bright as the interior next to them (measured down the lower part of the left
    # edge, where the bands have faded and the interior is the plain glass)
    rows = slice(y0 + int(200 * t), y1 - int(30 * t))
    border = luma(f[rows, x0:x0 + max(2, int(2 * t))]).mean(axis=0).max()
    nextto = luma(f[rows, x0 + int(4 * t):x0 + int(8 * t)]).mean()
    if border < 1.5 * nextto:
        errs.append(f"{name}: the glass border is not 1.5x brighter than the interior beside it ({border:.0f} vs {nextto:.0f})")
    # wordmark: near-white glyphs, contrast against the local glass >= 7:1
    wb = box(f, g["word"])
    wl = luma(wb)
    if (wb.min(axis=2) >= (250 if high_contrast else 215)).sum() < 400 * k:
        errs.append(f"{name}: no white wordmark in the glass")
    ink = rel_lum(wb[wl > 0.85 * wl.max()].mean(axis=0))
    bg = rel_lum(np.median(wb[wl < np.percentile(wl, 40)], axis=0))
    if contrast(ink, bg) < 7.0:
        errs.append(f"{name}: wordmark contrast {contrast(ink, bg):.1f}:1 against the glass, below 7:1")
    # status text: 70 % white (100 % in high contrast): bright glyph pixels, below the wordmark's white
    sb = luma(box(f, g["status"]))
    if (sb > 110).sum() < 60 * k or (not high_contrast and sb.max() > 215):
        errs.append(f"{name}: the status line is missing or not 70 % white (bright {int((sb > 110).sum())}, max {sb.max():.0f})")


def spinner_checks(name, f, errs, high_contrast=False):
    """Spinner contrast against the glass and exactly 12 angular maxima at the spoke radius."""
    g = geometry(f)
    t = g["t"]
    sp = box(f, g["circle"])
    colour = SPIN_HC if high_contrast else SPIN
    tint = count_spin(sp)
    if tint < 40 * t * t:
        errs.append(f"{name}: no navy-tint spinner spokes ({tint} tinted pixels)")
    cx = (g["circle"][0] + g["circle"][2]) / 2.0 - 0.5
    cy = (g["circle"][1] + g["circle"][3]) / 2.0 - 0.5
    # contrast of the active spoke against the glass just inside the spoke ring
    peak = rel_lum(f[g["circle"][1]:g["circle"][3], g["circle"][0]:g["circle"][2]].reshape(-1, 3)).max()
    yy, xx = np.mgrid[0:f.shape[0], 0:f.shape[1]]
    r = np.hypot(xx - cx, yy - cy)
    inside = (r < 5 * t)
    local = rel_lum(f[inside]).mean()
    # the checklist's own formula: peak spoke pixel luminance / local background luminance >= 3.0
    if peak / max(local, 1e-6) < 3.0:
        errs.append(f"{name}: spinner luminance ratio {peak / max(local, 1e-6):.2f}:1 against the glass, below 3:1")
    # radial profile: 12 angular maxima of the blue tint along the circle of the spoke
    prof = []
    rad = 11.5 * t
    for a in range(720):
        ang = math.radians(a / 2.0)
        vals = []
        for dr in (-1.5, 0, 1.5):
            px = f[int(round(cy + (rad + dr * t) * math.sin(ang))), int(round(cx + (rad + dr * t) * math.cos(ang)))]
            vals.append(px[2] - px[0])
        prof.append(max(vals))
    prof = np.convolve(np.array(prof + prof[:14], dtype=float), np.ones(15) / 15, mode="valid")[:720]
    cand = []
    for i in range(720):
        if prof[i] > prof[(i - 1) % 720] and prof[i] >= prof[(i + 1) % 720]:
            if prof[i] - min(prof[(i + k) % 720] for k in range(-30, 31)) >= 8:      # prominent within +-15 degrees
                cand.append((prof[i], i))
    keep = []
    for v, i in sorted(cand, reverse=True):                                         # one maximum per 20 degrees (spoke pitch is 30)
        if all(min(abs(i - j), 720 - abs(i - j)) >= 40 for _, j in keep):
            keep.append((v, i))
    peaks = len(keep)
    if peaks != 12:
        errs.append(f"{name}: {peaks} angular maxima in the spinner's radial profile, not 12")


def judge(evid):
    errs = []
    boots = {}
    for n in ("1080p", "4k", "reduced", "contrast"):
        d = os.path.join(evid, n)
        if not os.path.isdir(d):
            errs.append(f"{n}: no frames recorded")
            continue
        boots[n] = frames(d)
    if errs:
        return errs
    ph = {n: phases(fr) for n, fr in boots.items()}
    for n, (start, steady, done) in ph.items():
        if start is None or len(steady) < 2:
            errs.append(f"{n}: the splash was not seen (start {start}, steady frames {steady})")
    if errs:
        return errs
    for n in boots:
        judge_still(n, boots[n][ph[n][1][0]], errs, high_contrast=(n == "contrast"))
    spinner_checks("1080p", boots["1080p"][ph["1080p"][1][0]], errs)
    spinner_checks("4k", boots["4k"][ph["4k"][1][0]], errs)
    spinner_checks("contrast", boots["contrast"][ph["contrast"][1][0]], errs, high_contrast=True)

    # ---- 1080p: the spinner turns; nothing else moves ----
    fr, (start, steady, done) = boots["1080p"], ph["1080p"]
    a, b = fr[steady[0]], fr[steady[1]]
    g = geometry(a)
    diff = np.abs(a - b).sum(axis=2)
    ys, xs = np.nonzero(diff)
    if len(xs) == 0:
        errs.append("1080p: the spinner does not turn (two frames 0.5 s apart are identical)")
    else:
        sx0, sy0, sx1, sy1 = g["spin"]
        if xs.min() < sx0 - 1 or xs.max() > sx1 + 1 or ys.min() < sy0 - 1 or ys.max() > sy1 + 1:
            errs.append(f"1080p: something other than the spinner moved (bbox {xs.min()},{ys.min()}-{xs.max()},{ys.max()})")
    # ---- 4K: the same artwork at twice the size ----
    f4 = boots["4k"][ph["4k"][1][0]]
    g4 = geometry(f4)
    if f4.shape[:2] != (2160, 3840):
        errs.append(f"4k: frames are {f4.shape[1]}x{f4.shape[0]}, not 3840x2160")
    p1, p4 = box(a, g["panel"]).copy(), box(f4, g4["panel"])
    if p4.shape[:2] != (640, 960) or p1.shape[:2] != (320, 480):
        errs.append(f"panel boxes are {p1.shape[:2]} and {p4.shape[:2]}, not 320x480 and 640x960")
    else:
        small = np.asarray(Image.fromarray(p4.astype(np.uint8)).resize((480, 320), Image.BOX)).astype(int)
        sx0, sy0, sx1, sy1 = g["spin"]
        px0, py0 = g["panel"][:2]
        mask = np.ones((320, 480), bool)
        mask[sy0 - py0 - 2:sy1 - py0 + 2, sx0 - px0 - 2:sx1 - px0 + 2] = False        # the spinner is at another angle
        mad = np.abs(small - p1)[mask].mean()
        if mad > 4.0:
            errs.append(f"4k: the panel is not the 1080p panel at 2x (mean difference {mad:.2f} levels)")

        def com(p):
            ys_, xs_ = np.nonzero(luma(p) > 200)
            return xs_.mean() / p.shape[1], ys_.mean() / p.shape[0]
        c1, c4 = com(p1), com(p4)
        if abs(c1[0] - c4[0]) > 0.01 or abs(c1[1] - c4[1]) > 0.01:
            errs.append(f"4k: the wordmark is not at the same place of the panel ({c1} vs {c4})")
    # ---- cap: after the 8 s dwell the splash has dissolved to the plain Obsidian field ----
    if ph["1080p"][2] is None:
        errs.append("1080p: the splash did not dissolve to Obsidian after the 8 s cap")
    # ---- reduced motion: static, instant ----
    rf, (rstart, rsteady, rdone) = boots["reduced"], ph["reduced"]
    rg0 = geometry(rf[rstart])
    if not all((rf[rsteady[0]] == rf[i]).all() for i in rsteady[1:]):
        errs.append("reduced: the picture moves (frames at rest differ)")
    glass_rows = slice(rg0["panel"][1], rg0["word"][3] + 2)          # the glass and the wordmark (the status line appears later, on its own)
    if (rf[rstart][glass_rows] != rf[rsteady[0]][glass_rows]).any():
        errs.append("reduced: the glass and wordmark faded in instead of appearing at once")
    rg = geometry(rf[rsteady[0]])
    t = rg["t"]
    n_dot = count_near(box(rf[rsteady[0]], rg["circle"]), SPIN, 6)
    if not (0.6 * np.pi * (4 * t) ** 2 < n_dot < 1.4 * np.pi * (4 * t) ** 2):
        errs.append(f"reduced: the spinner is not a single static #4A6FA5 dot of 8 px ({n_dot} such pixels)")
    ys_, xs_ = np.nonzero(np.abs(box(rf[rsteady[0]], rg["circle"]) - SPIN).max(axis=2) <= 6)
    if len(xs_) and (xs_.max() - xs_.min() + 1 < 7 * t or xs_.max() - xs_.min() + 1 > 9 * t):
        errs.append(f"reduced: the dot is {xs_.max() - xs_.min() + 1} px wide, not 8 +- 1")
    if rdone is None:
        errs.append("reduced: no hand-off to Obsidian")
    elif rsteady and rdone - rsteady[-1] > 2:
        errs.append("reduced: the hand-off took more than one 0.5 s sampling step (a 150 ms crossfade fits in one; the exact length is judged on the fixed hand-off frame)")
    # ---- high contrast: 2 px 30 % border, 12 % fill, stronger bands, lighter spinner ----
    cf = boots["contrast"][ph["contrast"][1][0]]
    cg = geometry(cf)
    top = cg["panel"][1]
    mid_x = cf.shape[1] // 2

    def edge(f):
        col = luma(f[top - 3:top + 4, mid_x - 40:mid_x + 40]).mean(axis=1)
        return col.max() - luma(f[top + 12:top + 16, mid_x - 40:mid_x + 40]).mean()
    if edge(cf) < edge(a) + 15:
        errs.append(f"contrast: the glass border is not stronger than the normal 1 px 12 % one ({edge(cf):.1f} vs {edge(a):.1f})")
    gl = geometry(a)
    inner_n = luma(box(a, gl["panel"])[int(20 * gl["t"]):-int(20 * gl["t"]), int(20 * gl["t"]):-int(20 * gl["t"])]).mean()
    inner_c = luma(box(cf, cg["panel"])[int(20 * cg["t"]):-int(20 * cg["t"]), int(20 * cg["t"]):-int(20 * cg["t"])]).mean()
    if inner_c < inner_n + 4:
        errs.append(f"contrast: the glass is not brighter than the normal one (12 % fill and 50 / 35 / 50 % bands): {inner_c:.1f} vs {inner_n:.1f}")
    if rel_lum(SPIN_HC) < 0.20:
        errs.append("contrast: #6B8FC7 is below luminance 0.20")
    if count_spin(box(cf, cg["circle"])) < 1.2 * count_spin(box(a, g["circle"])):
        errs.append("contrast: the spinner trail is not stronger (40 % floor, 60 % halo) than the normal one")
    return errs


def judge_all(evid):
    errs = judge(evid)
    if os.path.isdir(os.path.join(evid, "a1080")):
        errs += judge_geometry(evid)
    errs += judge_variants(evid)
    flash = os.path.join(evid, "flash1080")
    if os.path.isdir(flash):
        errs += flash_safety(frames(flash), 0.25)
    return errs


def main():
    errs = judge_all(sys.argv[1])
    for e in errs:
        print("FAIL:", e)
    print("PASS: Frosted Prism frames" if not errs else f"{len(errs)} problem(s)")
    sys.exit(1 if errs else 0)



# ==== BL1749 / BL1750 / BL1751 (docs/design/splash-v2.md): fixed-frame geometry, variants and flash safety ======================
# These read the boots check-frosted-prism.sh records with the theme's test hook (sankasi.splash_freeze=a|b|x: the splash stands still
# at dwell 1.0 s, 1.6 s, or 1.0 s with the hand-off 75 ms in), so every frame is one exact moment of the timeline.

def spoke_profile(f, t, centre, radii=(10.0, 11.5, 13.0)):
    """Blue tint strength along the circle of the spokes, one value per half degree clockwise from the top."""
    cx, cy = centre
    prof = []
    for k in range(720):
        ang = math.radians(k / 2.0)
        best = -255
        for rad in radii:
            x = int(round(cx + rad * t * math.sin(ang)))
            y = int(round(cy - rad * t * math.cos(ang)))
            px = f[y, x]
            best = max(best, int(px[2] - px[0]))
        prof.append(best)
    return np.convolve(np.array(prof + prof[:14], dtype=float), np.ones(15) / 15, mode="valid")[:720]


def spoke_peaks(prof, prominence=8):
    cand = []
    for i in range(720):
        if prof[i] > prof[i - 1] and prof[i] >= prof[(i + 1) % 720]:
            if prof[i] - min(prof[(i + k) % 720] for k in range(-30, 31)) >= prominence:
                cand.append((float(prof[i]), i))
    keep = []
    for v, i in sorted(cand, reverse=True):
        if all(min(abs(i - j), 720 - abs(i - j)) >= 40 for _, j in keep):
            keep.append((v, i))
    return keep


def spinner_state(f, ref=None):
    """(head angle in degrees clockwise from the top, the 12 spoke strengths from the head backwards, counter-clockwise)."""
    g = geometry(f)
    t = g["t"]
    centre = ((g["circle"][0] + g["circle"][2]) / 2.0 - 0.5, (g["circle"][1] + g["circle"][3]) / 2.0 - 0.5)
    prof = spoke_profile(f, t, centre)
    if ref is not None:
        prof = prof - spoke_profile(ref, t, centre)            # the glass and bands under the ring, taken from a frame with no spokes
    peaks = spoke_peaks(prof)
    if len(peaks) != 12:
        return None, peaks
    # the head is the strongest spoke (its halo and its neighbour pull the peak a few degrees towards the neighbour, equally in every
    # frame, so rotations between frames are exact); the others follow counter-clockwise behind it
    head_v, head_i = max(peaks)
    others = sorted((p for p in peaks if p[1] != head_i), key=lambda p: (head_i - p[1]) % 720)
    return head_i / 2.0, [head_v] + [v for v, _ in others]


def circ_diff(a, b):
    return (a - b + 180) % 360 - 180


def judge_geometry(evid):
    """BL1749: the 12-spoke spinner (positions, trail, half-turn rotation in 0.6 s) and the status text box and truncation, at 1080p and 4K."""
    errs = []
    for res in ("1080", "4k"):
        da, db = os.path.join(evid, f"a{res}"), os.path.join(evid, f"b{res}")
        if not (os.path.isdir(da) and os.path.isdir(db)):
            errs.append(f"{res}: no fixed frames recorded")
            continue
        fa, fb = frames(da)[-1], frames(db)[-1]
        refd = os.path.join(evid, "reduced" if res == "1080" else "reduced4k")       # the same glass without a spinner (a static dot)
        ref = None
        if os.path.isdir(refd):
            rf = frames(refd)
            _, rsteady, _ = phases(rf)
            ref = rf[rsteady[0]] if rsteady else None
        ha, va = spinner_state(fa, ref)
        hb, vb = spinner_state(fb, ref)
        if ha is None or hb is None:
            errs.append(f"{res}: the spinner has {len(va) if ha is None else len(vb)} spokes in view, not 12")
            continue
        if abs(circ_diff(hb, 0)) > 12:
            errs.append(f"{res}: at the turn origin (dwell 1.6 s) the active spoke is at {hb:.0f} degrees, not at the top")
        if abs(circ_diff(ha - hb, 180)) > 10:
            errs.append(f"{res}: 0.6 s apart the spinner turned {circ_diff(ha, hb):.0f} degrees, not a half turn (180)")
        for tag, vals in (("a", va), ("b", vb)):
            trail = vals[2:11]                                  # the two spokes beside the head are under its halo
            if any(trail[i + 1] > trail[i] * 1.25 + 4 for i in range(len(trail) - 1)):
                errs.append(f"{res}/{tag}: the trail does not fade monotonically {[round(v) for v in vals]}")
            ratio = vals[10] / max(vals[2], 1.0)
            want = (1 - 0.75 * 10 / 11) / (1 - 0.75 * 2 / 11)            # opacity of step 10 over step 2: 25 % floor
            if abs(ratio - want) > 0.2:
                errs.append(f"{res}/{tag}: trail opacity ratio {ratio:.2f}, expected about {want:.2f} (11 steps to 25 %)")
        # status text box: 24 px below the spinner, centred
        g = geometry(fa)
        t = g["t"]
        x0, y0, x1, y1 = g["status"]
        box_ = fa[y0 - int(6 * t):y1 + int(14 * t), x0 - int(60 * t):x1 + int(60 * t)]
        ys, xs = np.nonzero(luma(box_) > 100)
        if len(xs) == 0:
            errs.append(f"{res}: no status text")
            continue
        top = ys.min() + y0 - int(6 * t)
        cxm = (xs.min() + xs.max()) / 2.0 + x0 - int(60 * t)
        if not (g["status"][1] - 4 * t <= top <= g["status"][1] + 8 * t):
            errs.append(f"{res}: the status text starts at y {top}, expected near {g['status'][1]} (24 px below the spinner)")
        if abs(cxm - g["w"] / 2.0) > 3 * t:
            errs.append(f"{res}: the status text is centred at x {cxm:.0f}, not {g['w'] / 2:.0f}")
        dm = os.path.join(evid, f"msg{res}")
        if os.path.isdir(dm):
            fm = frames(dm)[-1]
            bx = fm[y0 - int(6 * t):y1 + int(14 * t), x0 - int(120 * t):x1 + int(120 * t)]
            ys, xs = np.nonzero(luma(bx) > 100)
            width = (xs.max() - xs.min() + 1) if len(xs) else 0
            want_w = text_width_px("Starting every remo…", t)
            full_w = text_width_px("Starting every remote service!", t)
            if abs(width - want_w) > 5 * t or width > 0.8 * full_w:
                errs.append(f"{res}: a 30 character status shows {width}px wide, expected the 19 characters and an ellipsis ({want_w:.0f}px; the full text would be {full_w:.0f}px)")
    return errs


def text_width_px(text, t):
    from PIL import ImageFont
    font = ImageFont.truetype(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "crates", "sankasi-toolkit", "fonts", "Inter-Regular.ttf"),
                              round((int(14 * t * 0.75 + 0.5) / 0.75)))
    return font.getlength(text)


def judge_variants(evid):
    """BL1750: reduced motion and high contrast. Frame 0 of the reduced boot already shows the panel and wordmark, nothing turns across
    1 s, the dot is static; the 150 ms hand-off against the 350 ms one; high-contrast border, text and spinner."""
    errs = []
    red = os.path.join(evid, "reduced")
    if os.path.isdir(red):
        fr = frames(red)
        start, steady, done = phases(fr)
        if start is None:
            errs.append("reduced: no splash seen")
        else:
            f0 = fr[start]
            g = geometry(f0)
            wb = box(f0, g["word"])
            if (wb.min(axis=2) >= 215).sum() < 400 * g["t"] ** 2:
                errs.append("reduced: frame 0 does not show the wordmark already")
            x0, y0, x1, y1 = g["panel"]
            inner = f0[y0 + int(20 * g["t"]):y1 - int(20 * g["t"]), x0 + int(20 * g["t"]):x1 - int(20 * g["t"])]
            if luma(inner).mean() < 18:
                errs.append("reduced: frame 0 does not show the glass panel already")
            span = [fr[i] for i in steady if i >= start]
            if len(span) >= 3 and not all((span[0][g["circle"][1]:g["circle"][3], g["circle"][0]:g["circle"][2]] == s[g["circle"][1]:g["circle"][3], g["circle"][0]:g["circle"][2]]).all() for s in span[1:]):
                errs.append("reduced: the spinner area changes across the steady frames (a spoke animates)")
    xn, xr = os.path.join(evid, "xnormal"), os.path.join(evid, "xreduced")
    if os.path.isdir(xn) and os.path.isdir(xr):
        def gl(d):
            f = frames(d)[-1]
            x0, y0, x1, y1 = geometry(f)["panel"]
            return float(luma(f[y0 + 30:y0 + 90, x0 + 30:x1 - 30]).mean())      # the lit top of the glass, where the bands are
        full = gl(os.path.join(evid, "a1080"))
        floor_ = 10.0
        keep_n = (gl(xn) - floor_) / max(full - floor_, 1e-6)
        keep_r = (gl(xr) - floor_) / max(full - floor_, 1e-6)
        # 75 ms in: a 150 ms linear crossfade is half way; the 350 ms ease-in-out is 2 * (0.075/0.35)^2 = 9 % in
        if abs(keep_r - 0.5) > 0.12:
            errs.append(f"reduced: 75 ms into the hand-off {keep_r:.2f} of the splash is left, not about 0.5 (a 150 ms crossfade)")
        if abs(keep_n - (1 - 2 * (0.075 / 0.35) ** 2)) > 0.1:
            errs.append(f"normal: 75 ms into the hand-off {keep_n:.2f} of the splash is left, not about {1 - 2 * (0.075 / 0.35) ** 2:.2f} (a 350 ms ease-in-out)")
    return errs


def flash_safety(frames_, dt):
    """BL1751: peak luminance change under 3 Hz and no white-dominant frame. `frames_` are RGB arrays `dt` seconds apart. A flash is a
    swing of mean luminance of more than 2 levels (of 255) that reverses direction; they must come fewer than 3 per second."""
    errs = []
    means = [float(luma(f).mean()) for f in frames_]
    if max(means) > 127.5:
        errs.append(f"a frame has mean luminance {max(means):.0f} of 255, above 50 %")
    # direction reversals of the luminance, ignoring changes smaller than the 2 level noise band
    moves = []
    last = means[0]
    for m in means[1:]:
        if abs(m - last) > 2.0:
            moves.append(1 if m > last else -1)
            last = m
    flips = sum(1 for a, b in zip(moves, moves[1:]) if a != b)
    seconds = dt * (len(frames_) - 1)
    if seconds > 0 and flips / seconds >= 3.0:
        errs.append(f"{flips} luminance reversals in {seconds:.1f} s: not under 3 per second")
    return errs


if __name__ == "__main__":
    main()
