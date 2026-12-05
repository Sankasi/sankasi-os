#!/usr/bin/env bash
# WN5: minimize and restore, and Super+D shows the desktop, measured on real frames and the compositor's state:
#   1. Files and Terminal are open; the minimise button of the focused window (Terminal) minimises it: desk-state says minimized, its
#      screen area changes (the window is gone) and the keyboard goes to the other window.
#   2. Its app icon in the top bar (top-bar-layout.json) restores it: not minimized, focused again, its area is back (matches the frame
#      from before).
#   3. Super+D minimises every window and shows the desktop (every window minimized; the screen where they were is the desktop); Super+D
#      again brings them all back (none minimized, the frame matches the one from before).
# Each step saves a shot (wn5-*.png). Needs /etc/sankasi/test-input (desk-state.json carries minimized and the buttons' rects).
# Coordinator runs this on the test machine. Output: exactly 'PASS WN5-minimize-restore-bar <evidence>' or 'FAIL WN5-minimize-restore-bar <reason>'.
set -uo pipefail
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
[ -e /etc/sankasi/test-input ] || { echo "FAIL WN5-minimize-restore-bar /etc/sankasi/test-input is missing: the check reads desk-state.json"; exit 1; }
exec python3 -I - "$SCRIPT_DIR" <<'PY'
import json, os, sys, time
sys.path.insert(0, sys.argv[1])
import wn_frame_lib as L

ROW = "WN5-minimize-restore-bar"


def region_diff(a, b, box, k):
    """Percent of sampled pixels in `box` (logical x, y, w, h) that differ by more than 14 between two shots."""
    x, y, w, h = [int(v * k) for v in box]
    n = bad = 0
    for Y in range(max(y, 0), min(y + h, a.size[1]), 6):
        for X in range(max(x, 0), min(x + w, a.size[0]), 6):
            n += 1
            p, q = a.getpixel((X, Y)), b.getpixel((X, Y))
            if max(abs(p[i] - q[i]) for i in range(3)) > 14:
                bad += 1
    return 100.0 * bad / max(n, 1)


def bar_icon(word):
    layout = os.path.join(L.RUN, "sankasi", "top-bar-layout.json")
    for e in json.load(open(layout)):
        if e["kind"] == "appicon" and word in e.get("app", "").lower():
            return e["x"] + e["w"] / 2.0, 14
    return None


def body_box(w):
    """The window's frame (title bar included) in logical px."""
    tb = 28 if w.get("chrome") else 0
    return (w["x"], w["y"] - tb, w["w"], w["h"] + tb)


try:
    L.start("sankasi-files")
    if not L.wait_window("files"):
        raise L.Fail("Files did not open")
    L.start("sankasi-terminal")
    term = L.wait_window("terminal", pred=lambda w: w["focused"])
    if not term:
        raise L.Fail("Terminal did not open focused")
    time.sleep(1.5)
    d = L.desk()
    term = L.find("terminal", d)
    files = L.find("files", d)
    if not term["focused"] or term["minimized"]:
        raise L.Fail("the Terminal is not the focused, shown window (focused=%s minimized=%s)" % (term["focused"], term["minimized"]))
    L.move(d, d["output"]["w"] // 2, 14)
    before, p_before = L.shot("wn5-1-before")
    k = L.scale_of(before, d)
    box = body_box(term)
    # ---- 1. minimise with the window's own button
    mx, my = L.button_centres(term)[0]
    L.click(d, mx, my)
    time.sleep(1.6)
    d = L.desk()
    term = L.find("terminal", d)
    if not term["minimized"]:
        raise L.Fail("clicking the minimise button at (%.0f,%.0f) left the Terminal shown" % (mx, my))
    L.move(d, d["output"]["w"] // 2, 14)
    mini, p_mini = L.shot("wn5-2-minimized")
    gone = region_diff(before, mini, box, k)
    # Files sits behind the Terminal and is also dark, so what shows through differs from the Terminal by only a few percent of
    # the pixels; the minimized flag above is the proof, the pixels need only show that the frame changed.
    if gone < 1.5:
        raise L.Fail("the Terminal is minimized but only %.0f%% of its screen area changed: it is still drawn" % gone)
    foc = L.inspect_focused()
    if "terminal" in foc:
        raise L.Fail("the minimised Terminal still has the keyboard")
    # ---- 2. restore through its app icon in the top bar
    pos = bar_icon("terminal")
    if not pos:
        raise L.Fail("the top bar has no Terminal app icon (top-bar-layout.json)")
    L.click(d, pos[0], pos[1])
    time.sleep(1.8)
    d = L.desk()
    term = L.find("terminal", d)
    if term["minimized"]:
        raise L.Fail("clicking the Terminal's bar icon at x=%.0f did not restore it" % pos[0])
    if not term["focused"]:
        raise L.Fail("the restored Terminal does not have the focus")
    L.move(d, d["output"]["w"] // 2, 14)
    time.sleep(0.5)
    back, p_back = L.shot("wn5-3-restored")
    differs = region_diff(before, back, box, k)
    if differs > 15:
        raise L.Fail("the restored Terminal's area differs from before by %.0f%% (it should be back as it was)" % differs)
    # ---- 3. Super+D: every window minimised, the desktop shows; again: all back
    # (a window somebody had minimised before the chord stays minimised after the second one, so it is not judged)
    was_min = {w["id"] for w in L.windows(L.desk()) if w["minimized"]}
    L.keys("down:super", "tap:d", "up:super")
    time.sleep(1.0)
    d = L.desk()
    ws = L.windows(d)
    shown = [w["app_id"] for w in ws if not w["minimized"]]
    if shown:
        raise L.Fail("Super+D left windows shown: %s" % shown)
    L.move(d, d["output"]["w"] // 2, 14)
    time.sleep(0.4)
    desk_img, p_desk = L.shot("wn5-4-show-desktop")
    covered = region_diff(back, desk_img, (0, 28, d["output"]["w"], d["output"]["h"] - 28), k)
    # dark windows over a dark wallpaper differ by little; the all-minimised state above is the proof, this only shows the frame moved
    if covered < 8:
        raise L.Fail("Super+D minimised every window but only %.0f%% of the screen changed: the desktop is not showing" % covered)
    L.keys("down:super", "tap:d", "up:super")
    time.sleep(1.2)
    d = L.desk()
    still = [w["app_id"] for w in L.windows(d) if w["minimized"] and w["id"] not in was_min]
    if still:
        raise L.Fail("the second Super+D left windows minimized: %s" % still)
    L.move(d, d["output"]["w"] // 2, 14)
    time.sleep(0.5)
    again, p_again = L.shot("wn5-5-restored-by-super-d")
    differs = region_diff(back, again, (0, 28, d["output"]["w"], d["output"]["h"] - 28), k)
    if differs > 15:
        raise L.Fail("after the second Super+D the screen differs from before by %.0f%%" % differs)
    print("PASS %s minimise (area changed %.0f%%) and the bar icon restore (area back within %.0f%%), Super+D hides every window (screen changed %.0f%%) and brings them back; evidence=%s" % (ROW, gone, differs, covered, p_desk))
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
