#!/usr/bin/env bash
# WN1: the server-side title bar, measured on real frames (grim), for plain windows and for a unified title row (sankasi_titlebar_v1):
#   - the bar is 28 px: the round buttons' vertical centre is 14 px below the top of the bar (measured on the pixels, not read from state);
#   - three round buttons, coral (close), amber (minimise) and teal (maximise) by colour, 12 px circles with a 6-8 px visible gap between them;
#   - no app name in the bar of a plain window (nothing but the buttons is drawn there);
#   - hover: the pointer on a button lifts the group (the circle brighter, the glyph drawn in its centre);
#   - inactive: the same window with another one focused has muted buttons (less saturated, less bright than the active window's).
# Both window classes are measured when the apps exist (plain: system monitor, text editor; unified: terminal, files): two windows of a class
# are tiled left and right (Super+Left, Super+Right), the right one active, the left one inactive. A class whose apps are missing, or whose
# windows are not of that class on this build, is named as skipped; the check needs at least one class measured. Evidence: wn1-<class>-*.png.
# Needs /etc/sankasi/test-input (desk-state.json carries the buttons' rects and whether a window is unified). Coordinator runs this on the test machine.
# Output: exactly 'PASS WN1-titlebar-states <summary>' or 'FAIL WN1-titlebar-states <reason>'.
set -uo pipefail
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
[ -e /etc/sankasi/test-input ] || { echo "FAIL WN1-titlebar-states /etc/sankasi/test-input is missing: the check reads desk-state.json"; exit 1; }
exec python3 -I - "$SCRIPT_DIR" <<'PY'
import sys, time
sys.path.insert(0, sys.argv[1])
import wn_frame_lib as L

ROW = "WN1-titlebar-states"
CORAL, AMBER, TEAL = (232, 100, 90), (232, 180, 74), (90, 186, 168)
CLASSES = {
    "plain": ["sankasi-system-monitor", "sankasi-text"],
    "unified": ["sankasi-terminal", "sankasi-files"],
}
notes, measured = [], []


def which(b):
    import shutil
    return shutil.which(b)


def pair_windows(cls, bins):
    """Start two apps of the class, tile them left and right; return (left, right, class_ok) windows or (None, None, why)."""
    L.cleanup()
    time.sleep(1.5)
    a = L.start(bins[0])
    wa = L.wait_window(bins[0].replace("sankasi-", ""))
    if not wa:
        return None, None, "%s did not open" % bins[0]
    L.keys("down:super", "tap:left", "up:super")
    b = L.start(bins[1])
    wb = L.wait_window(bins[1].replace("sankasi-", ""), pred=lambda w: w["focused"])
    if not wb:
        return None, None, "%s did not open focused" % bins[1]
    L.keys("down:super", "tap:right", "up:super")
    time.sleep(1.0)
    d = L.desk()
    wa, wb = L.find(bins[0].replace("sankasi-", ""), d), L.find(bins[1].replace("sankasi-", ""), d)
    want_unified = cls == "unified"
    for w, n in ((wa, bins[0]), (wb, bins[1])):
        if bool(w.get("unified")) != want_unified:
            return None, None, "%s is %s here (compositor says unified=%s)" % (n, "not unified" if want_unified else "unified", w.get("unified"))
    return wa, wb, None


def check_class(cls, bins):
    wa, wb, why = pair_windows(cls, bins)
    if why:
        notes.append("%s skipped: %s" % (cls, why))
        return
    d = L.desk()
    wl, wr = L.find(bins[0].replace("sankasi-", ""), d), L.find(bins[1].replace("sankasi-", ""), d)
    if not (wr["focused"] and not wl["focused"]):
        raise L.Fail("%s: the right window should be active and the left inactive (focused: left %s, right %s)" % (cls, wl["focused"], wr["focused"]))
    # park the pointer on the empty top bar title area, away from any button
    L.move(d, d["output"]["w"] // 2, 14)
    time.sleep(0.8)
    img, path = L.shot("wn1-%s-active" % cls)
    k = L.scale_of(img, d)
    row_h = d["titlebar"]
    # ---- the active window's buttons: colours, size, gap, 28 px bar
    names = ["minimise", "maximise", "close"]
    want = [AMBER, TEAL, CORAL]
    cs = L.button_centres(wr)
    for n, (cx, cy), wc in zip(names, cs, want):
        c = L.px(img, cx, cy, k)
        if not L.near_colour(c, wc, 40):
            raise L.Fail("%s: the active window's %s button is %s, expected about %s (coral, amber, teal)" % (cls, n, c, wc))
    cy = cs[0][1]
    row_top = wr["buttons"][0]["y"] - (row_h - wr["buttons"][0]["h"]) // 2
    # the circles on the pixels: three runs along the centre row, 12 px wide, 6-8 px apart; their vertical centre 14 px into the bar
    x0, x1 = min(b["x"] for b in wr["buttons"]) - 4, max(b["x"] + b["w"] for b in wr["buttons"]) + 4
    runs = L.coloured_runs(img, cy, x0, x1, k)
    if len(runs) != 3:
        raise L.Fail("%s: %d coloured circles along the button row, expected 3 (%s)" % (cls, len(runs), runs))
    widths = [e - s for s, e in runs]
    gaps = [runs[i + 1][0] - runs[i][1] for i in range(2)]
    if not all(10.5 <= w <= 13.5 for w in widths):
        raise L.Fail("%s: the circles are %s px wide, expected 12" % (cls, widths))
    if not all(5.5 <= g <= 8.5 for g in gaps):
        raise L.Fail("%s: the gaps between the circles are %s px, expected 6-8" % (cls, gaps))
    ext = L.vertical_extent(img, (runs[0][0] + runs[0][1]) / 2.0, cy - 14, cy + 14, k)
    if not ext:
        raise L.Fail("%s: no circle found on the first button's column" % cls)
    centre = (ext[0] + ext[1]) / 2.0
    if abs(centre - (row_top + row_h / 2.0)) > 1.6:
        raise L.Fail("%s: the circles' centre is at y=%.1f, the %d px bar's middle is %.1f" % (cls, centre, row_h, row_top + row_h / 2.0))
    # no app name: a plain window's bar holds nothing but the buttons (the compositor draws no title)
    if cls == "plain":
        bx0, bx1 = x1 + 6, wr["x"] + wr["w"] - 8
        by0, by1 = int((row_top + 5) * k), int((row_top + row_h - 5) * k)
        ref = L.px(img, bx1 - 2, row_top + row_h / 2.0, k)
        marked = total = 0
        for Y in range(by0, by1, 2):
            for X in range(int(bx0 * k), int(bx1 * k), 2):
                total += 1
                c = img.getpixel((X, Y))
                if max(abs(c[i] - ref[i]) for i in range(3)) > 45:
                    marked += 1
        if marked * 100 > total * 1:
            raise L.Fail("plain: %.1f%% of the bar beside the buttons is not the bar's colour: an app name or other content is drawn in it" % (100.0 * marked / total))
    # ---- hover: the group lifts, the glyph shows
    cx, cyy = cs[2]
    ring_off = 4.5
    normal = [L.px(img, c[0] + ring_off, c[1], k) for c in cs]
    centre_normal = [L.px(img, c[0], c[1], k) for c in cs]
    L.move(d, cx, cyy)
    time.sleep(0.9)
    himg, hpath = L.shot("wn1-%s-hover" % cls)
    hover = [L.px(himg, c[0] + ring_off, c[1], k) for c in cs]
    glyph = [L.px(himg, c[0], c[1], k) for c in cs]
    lifts = [round(L.luma(h) - L.luma(n), 1) for h, n in zip(hover, normal)]
    if not all(v >= 3 for v in lifts):
        raise L.Fail("%s: hovering the buttons did not brighten the circles (luma change %s)" % (cls, lifts))
    if not any(L.luma(centre_normal[i]) - L.luma(glyph[i]) > 40 for i in range(3)):
        raise L.Fail("%s: no glyph drawn in the circles on hover (centre pixels %s -> %s)" % (cls, centre_normal, glyph))
    L.move(d, d["output"]["w"] // 2, 14)
    time.sleep(0.6)
    # ---- inactive: the left window's buttons are muted
    img2, p2 = L.shot("wn1-%s-inactive" % cls)
    cl = L.button_centres(wl)
    inact = [L.px(img2, c[0], c[1], k) for c in cl]
    act = [L.px(img2, c[0], c[1], k) for c in L.button_centres(wr)]
    for n, i_c, a_c in zip(names, inact, act):
        if not (L.sat(i_c) < L.sat(a_c) * 0.92 or L.luma(i_c) < L.luma(a_c) - 12):
            raise L.Fail("%s: the inactive window's %s button %s is not muted against the active one's %s" % (cls, n, i_c, a_c))
    measured.append("%s (circles %s wide, gaps %s, hover lift %s, evidence %s)" % (cls, [round(w) for w in widths], [round(g, 1) for g in gaps], lifts, path))


try:
    d0 = L.desk()
    for cls, bins in CLASSES.items():
        missing = [b for b in bins if not which(b)]
        if missing:
            notes.append("%s skipped: %s not installed" % (cls, ", ".join(missing)))
            continue
        check_class(cls, bins)
    if not measured:
        raise L.Fail("no window class could be measured (%s)" % "; ".join(notes))
    print("PASS %s %s%s" % (ROW, "; ".join(measured), ("; " + "; ".join(notes)) if notes else ""))
except L.Fail as e:
    print("FAIL %s %s" % (ROW, e))
    L.cleanup()
    sys.exit(1)
except Exception as e:
    print("FAIL %s check error: %r" % (ROW, e))
    L.cleanup()
    sys.exit(1)
L.cleanup()
PY
