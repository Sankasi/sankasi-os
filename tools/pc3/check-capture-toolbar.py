#!/usr/bin/env python3
"""BL860: the screenshot toolbar, observed through the inspect report's `capture` object (the toolbar is drawn by the
compositor, so it has no band) and the files it writes.

  1. Super+Shift+S: capture.stage == toolbar, and its buttons are in the report.
  2. Clicks on the buttons (positions from the report): Region, Window, Screen set capture.mode; Timer cycles
     timer_secs 0 -> 3 -> 5 -> 10 -> 0; Record / Screenshot set capture.record.
  3. Close: stage idle, no new screenshot. Super+Shift+S again and Esc: idle, no new screenshot.
  4. Region + Capture: stage picking; a drag of 300 x 200 (logical) writes a PNG of that size (times the output scale).
  5. Screen + timer 3 s + Capture: stage countdown, then a full-size PNG.
  7. Mark up (before 6's Copy and Delete, which then act on the marked-up copy): the editor opens (capture.stage ==
     editing), an arrow drag, a box drag and typed text make three marks, Save writes "... annotated.png" of the same size
     that differs from the original.
  6. The floating thumbnail (capture.thumb in the report): Copy puts a PNG on the clipboard (wl-paste, when installed),
     Delete moves the file to ~/.local/share/Trash and the thumbnail goes.
"""
import glob
import json
import os
import socket
import struct
import subprocess
import sys
import time

ROW = "capture-toolbar"
RT = os.environ.get("XDG_RUNTIME_DIR", f"/run/user/{os.getuid()}")
SOCK = f"{RT}/sankasi/compositor.sock"
SHOTS = os.path.expanduser("~/Pictures/Screenshots")
EVID = os.path.expanduser("~/.local/state/sankasi/evidence")
HERE = os.path.dirname(os.path.abspath(__file__))
SK_PRESS = "/usr/local/bin/sk-press"


def fail(reason):
    print(f"FAIL {ROW} {reason}")
    cleanup()
    sys.exit(0)


def inspect():
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(5)
    s.connect(SOCK)
    d = b""
    while True:
        c = s.recv(65536)
        if not c:
            break
        d += c
    return json.loads(d)


def cap():
    try:
        return inspect().get("capture") or {}
    except Exception:
        return {}


def wait_for(pred, timeout, step=0.3):
    end = time.time() + timeout
    while time.time() < end:
        try:
            if pred():
                return True
        except Exception:
            pass
        time.sleep(step)
    return False


def press(*keys):
    subprocess.run(["sudo", "-n", SK_PRESS, "--settle", "0.6", "--hold", "0.15"] + list(keys),
                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=60)


def scale():
    o = inspect().get("output", {})
    pw, lw = o.get("physical_w") or o.get("w") or 1920, o.get("logical_w") or 0
    if lw:
        return pw / lw
    return float(o.get("scale") or 1.0) if o.get("scale") else 1.0


def click_button(name, group="buttons"):
    c = cap()
    b = (c.get("thumb") or {}).get("buttons", {}).get(name) if group == "thumb" else c.get("buttons", {}).get(name)
    if not b:
        fail(f"the report has no '{name}' button: {cap()}")
    k = scale()
    x, y = int((b["x"] + b["w"] / 2) / k), int((b["y"] + b["h"] / 2) / k)
    subprocess.run(["python3", "-I", f"{HERE}/sk-click.py", "click", str(x), str(y)], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=60)
    time.sleep(0.5)


def click_edit(name):
    b = ((cap().get("edit") or {}).get("buttons") or {}).get(name)
    if not b:
        fail(f"the editor report has no '{name}' button")
    k = scale()
    subprocess.run(["python3", "-I", f"{HERE}/sk-click.py", "click", str(int((b["x"] + b["w"] / 2) / k)), str(int((b["y"] + b["h"] / 2) / k))], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=60)
    time.sleep(0.5)


def shots():
    return set(glob.glob(f"{SHOTS}/*.png"))


def png_size(path):
    with open(path, "rb") as f:
        h = f.read(24)
    return struct.unpack(">II", h[16:24])


def open_toolbar():
    press("Super_L+Shift_L+s")
    if not wait_for(lambda: cap().get("stage") == "toolbar", 6):
        fail(f"Super+Shift+S did not open the toolbar: {cap()}")
    time.sleep(0.8)  # the buttons arm after half a second


def cleanup():
    try:
        if cap().get("stage") in ("toolbar", "picking"):
            press("Escape")
    except Exception:
        pass


def main():
    os.makedirs(EVID, exist_ok=True)
    os.makedirs(SHOTS, exist_ok=True)
    if cap().get("stage") is None:
        fail("the inspect report has no capture object (compositor build too old)")
    if cap().get("stage") != "idle":
        press("Escape")
        wait_for(lambda: cap().get("stage") == "idle", 6)
    before = shots()

    # 1 + 2
    open_toolbar()
    c = cap()
    for need in ("pill", "screen", "window", "region", "timer", "shot", "record", "capture", "close"):
        if need not in c.get("buttons", {}):
            fail(f"the toolbar report lacks the {need} button: {c}")
    json.dump(c, open(f"{EVID}/{ROW}-toolbar.json", "w"))
    for name, want in (("region", "region"), ("window", "window"), ("screen", "screen")):
        click_button(name)
        if not wait_for(lambda: cap().get("mode") == want, 4):
            fail(f"clicking {name} left mode {cap().get('mode')}")
    seen = []
    for _ in range(4):
        click_button("timer")
        seen.append(cap().get("timer_secs"))
    if seen != [3, 5, 10, 0]:
        fail(f"the timer cycled {seen}, wanted [3, 5, 10, 0]")
    click_button("record")
    if not wait_for(lambda: cap().get("record") is True, 4):
        fail(f"Record did not switch to recording: {cap()}")
    if "region" not in cap().get("buttons", {}):
        fail("the region chip is gone in record mode (a region can be recorded)")
    click_button("shot")
    if not wait_for(lambda: cap().get("record") is False, 4):
        fail(f"Screenshot did not switch back: {cap()}")

    # 3 close
    click_button("close")
    if not wait_for(lambda: cap().get("stage") == "idle", 5):
        fail("Close did not close the toolbar")
    open_toolbar()
    press("Escape")
    if not wait_for(lambda: cap().get("stage") == "idle", 5):
        fail("Esc did not close the toolbar")
    if shots() != before:
        fail("a screenshot was written by opening and closing the toolbar")

    # 4 region
    k = scale()
    open_toolbar()
    click_button("region")
    click_button("capture")
    if not wait_for(lambda: cap().get("stage") == "picking", 5):
        fail(f"Capture in Region mode did not start the picker: {cap()}")
    subprocess.run(["python3", "-I", f"{HERE}/sk-click.py", "drag", "500", "300", "800", "500", "600"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=60)
    if not wait_for(lambda: shots() - before, 12):
        fail("the dragged region wrote no file")
    new = sorted(shots() - before)[-1]
    w, h = png_size(new)
    if abs(w - 300 * k) > 2 * k or abs(h - 200 * k) > 2 * k:
        fail(f"the region PNG is {w}x{h}, wanted about {int(300 * k)}x{int(200 * k)}")
    wait_for(lambda: cap().get("stage") == "idle", 8)
    before = shots()

    # 5 timer
    open_toolbar()
    click_button("screen")
    click_button("timer")  # 3 s
    click_button("capture")
    if not wait_for(lambda: cap().get("stage") == "countdown", 4):
        fail(f"the timer did not start a countdown: {cap()}")
    if shots() - before:
        fail("the screenshot came before the countdown ended")
    if not wait_for(lambda: shots() - before, 10):
        fail("no screenshot after the countdown")
    new2 = sorted(shots() - before)[-1]
    w2, h2 = png_size(new2)
    if (w2, h2) != (int(1920 * k), int(1080 * k)) and (w2 < 1000 or h2 < 600):
        fail(f"the full screenshot is {w2}x{h2}")

    # 6 the floating thumbnail: it is up, names the file, Copy puts a PNG on the clipboard, Delete trashes the file
    if not wait_for(lambda: (cap().get("thumb") or {}).get("path") == new2, 6):
        fail(f"no floating thumbnail for {new2}: {cap().get('thumb')}")
    json.dump(cap(), open(f"{EVID}/{ROW}-thumb.json", "w"))
    # 7 mark it up: Mark up opens the editor; an arrow, a box and a text; Save writes a copy beside the original
    click_button("annotate", "thumb")
    if not wait_for(lambda: cap().get("stage") == "editing", 6):
        fail(f"Mark up did not open the editor: {cap().get('stage')}")
    ed = cap().get("edit") or {}
    img = ed.get("image") or {}
    k = scale()
    def at(fx, fy):
        return int((img["x"] + img["w"] * fx) / k), int((img["y"] + img["h"] * fy) / k)
    def drag(a, b):
        subprocess.run(["python3", "-I", f"{HERE}/sk-click.py", "drag", str(a[0]), str(a[1]), str(b[0]), str(b[1]), "500"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=60)
        time.sleep(0.4)
    def shapes():
        return (cap().get("edit") or {}).get("shapes", -1)
    drag(at(0.2, 0.2), at(0.5, 0.4))
    if shapes() != 1:
        fail(f"an arrow drag left {shapes()} marks")
    click_edit("box")
    drag(at(0.55, 0.3), at(0.8, 0.6))
    if shapes() != 2:
        fail(f"a box drag left {shapes()} marks")
    click_edit("text")
    x, y = at(0.2, 0.7)
    subprocess.run(["python3", "-I", f"{HERE}/sk-click.py", "click", str(x), str(y)], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=60)
    time.sleep(0.4)
    if not (cap().get("edit") or {}).get("typing"):
        fail("a click with the Text tool did not start text")
    press("h", "i", "Return")
    if shapes() != 3:
        fail(f"typed text left {shapes()} marks")
    json.dump(cap(), open(f"{EVID}/{ROW}-editor.json", "w"))
    before_save = shots()
    click_edit("save")
    if not wait_for(lambda: shots() - before_save, 10):
        fail("Save wrote no marked-up file")
    marked = sorted(shots() - before_save)[-1]
    if "annotated" not in os.path.basename(marked) or png_size(marked) != png_size(new2):
        fail(f"the marked-up file {os.path.basename(marked)} has the wrong name or size")
    try:
        from PIL import Image, ImageChops
        diff = ImageChops.difference(Image.open(new2).convert("RGB"), Image.open(marked).convert("RGB")).getbbox()
        if diff is None:
            fail("the marked-up picture is identical to the original")
    except ImportError:
        pass
    if not wait_for(lambda: (cap().get("thumb") or {}).get("path") == marked, 6):
        fail("the thumbnail does not show the marked-up copy")
    cur = marked

    click_button("copy", "thumb")
    wl = subprocess.run(["which", "wl-paste"], capture_output=True, text=True).stdout.strip()
    if wl:
        time.sleep(0.6)
        got = subprocess.run([wl, "-t", "image/png"], capture_output=True, timeout=10).stdout[:8]
        if got != b"\x89PNG\r\n\x1a\n":
            fail(f"Copy on the thumbnail left no PNG on the clipboard (first bytes {got!r})")
    click_button("delete", "thumb")
    trash = os.path.expanduser("~/.local/share/Trash/files/" + os.path.basename(cur))
    if not wait_for(lambda: not os.path.exists(cur) and os.path.exists(trash), 6):
        fail("Delete did not move the screenshot to the trash")
    if not wait_for(lambda: cap().get("thumb") is None, 4):
        fail("the thumbnail did not go after Delete")
    try:
        os.remove(trash)
        os.remove(os.path.expanduser("~/.local/share/Trash/info/" + os.path.basename(cur) + ".trashinfo"))
        os.remove(new2)
    except OSError:
        pass
    print(f"PASS {ROW} {EVID}/{ROW}-toolbar.json (toolbar opened by Super+Shift+S; mode/timer/record buttons clicked; Close and Esc close it without a file; region {w}x{h}; 3 s timer then {w2}x{h2}; floating thumbnail with Copy (clipboard PNG) and Delete (trash); Mark up: arrow, box and text saved as a copy beside the original)")


if __name__ == "__main__":
    main()
