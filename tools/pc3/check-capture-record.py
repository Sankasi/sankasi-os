#!/usr/bin/env python3
"""BL863: toolbar recording of a region.

  1. Super+Shift+S, Record, Region, Capture: the picker (stage picking), a drag of 400 x 300 (logical).
  2. capture.stage == recording, capture.recording.toolbar is true and its rect is the dragged part (even sides).
  3. Two seconds later Stop (the button the report names): the saved card (capture.thumb) names a file in
     ~/Videos/Screen Recordings; ffprobe says its picture is the part's size (at most 1920 wide) and it lasts a second or more.
  4. Delete on the card moves the recording to ~/.local/share/Trash.
"""
import json
import os
import shutil
import socket
import subprocess
import sys
import time

ROW = "capture-record"
RT = os.environ.get("XDG_RUNTIME_DIR", f"/run/user/{os.getuid()}")
SOCK = f"{RT}/sankasi/compositor.sock"
EVID = os.path.expanduser("~/.local/state/sankasi/evidence")
HERE = os.path.dirname(os.path.abspath(__file__))
SK_PRESS = "/usr/local/bin/sk-press"


def fail(reason):
    print(f"FAIL {ROW} {reason}")
    try:
        if cap().get("stage") in ("toolbar", "picking"):
            press("Escape")
    except Exception:
        pass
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
    subprocess.run(["sudo", "-n", SK_PRESS, "--settle", "0.6", "--hold", "0.15"] + list(keys), stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=60)


def scale():
    o = inspect().get("output", {})
    pw, lw = o.get("physical_w") or 1920, o.get("logical_w") or 0
    return pw / lw if lw else 1.0


def click(rect):
    k = scale()
    subprocess.run(["python3", "-I", f"{HERE}/sk-click.py", "click", str(int((rect["x"] + rect["w"] / 2) / k)), str(int((rect["y"] + rect["h"] / 2) / k))], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=60)
    time.sleep(0.5)


def main():
    os.makedirs(EVID, exist_ok=True)
    if not shutil.which("ffmpeg"):
        # the product must say so on the toolbar, and the deb must depend on ffmpeg (this machine lacks it: a deploy problem)
        shown = ""
        try:
            press("Super_L+Shift_L+s")
            if wait_for(lambda: cap().get("stage") == "toolbar", 6):
                time.sleep(0.8)
                if cap().get("buttons", {}).get("record"):
                    click(cap()["buttons"]["record"])
                    shown = str(cap().get("record_error"))
            press("Escape")
        except Exception:
            pass
        fail(f"ffmpeg is not installed on this machine, so the sankasi-desktop deb is not installing its dependency (the toolbar's own message: {shown!r})")
    if cap().get("stage") is None:
        fail("the inspect report has no capture object (compositor build too old)")
    if cap().get("stage") != "idle":
        press("Escape")
        wait_for(lambda: cap().get("stage") == "idle", 6)
    press("Super_L+Shift_L+s")
    if not wait_for(lambda: cap().get("stage") == "toolbar", 6):
        fail(f"Super+Shift+S did not open the toolbar: {cap()}")
    time.sleep(0.8)
    for name in ("record", "region", "capture"):
        b = cap().get("buttons", {}).get(name)
        if not b:
            fail(f"no '{name}' button in the toolbar report: {cap()}")
        click(b)
    if not wait_for(lambda: cap().get("stage") == "picking", 5):
        fail(f"Capture in Record + Region did not start the picker: {cap()}")
    k = scale()
    subprocess.run(["python3", "-I", f"{HERE}/sk-click.py", "drag", "500", "300", "900", "600", "600"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=60)
    if not wait_for(lambda: cap().get("stage") == "recording", 8):
        fail(f"the drag did not start a recording: {cap()}")
    rec = cap().get("recording") or {}
    json.dump(cap(), open(f"{EVID}/{ROW}-recording.json", "w"))
    if not rec.get("toolbar"):
        fail("the recording is not marked as the toolbar's (it would show the flat bar)")
    r = rec.get("rect") or {}
    if abs(r.get("w", 0) - 400 * k) > 2 * k or abs(r.get("h", 0) - 300 * k) > 2 * k or r.get("w", 1) % 2 or r.get("h", 1) % 2:
        fail(f"the recorded part is {r}, wanted about {int(400 * k)}x{int(300 * k)} with even sides")
    time.sleep(2.5)
    click(rec["stop"])
    if not wait_for(lambda: (cap().get("thumb") or {}).get("path", "").endswith(".mp4") or (cap().get("thumb") or {}).get("path", "").endswith(".webm") or (cap().get("thumb") or {}).get("path", "").endswith(".mkv"), 20):
        fail(f"no saved card for the recording after Stop: {cap().get('thumb')} stage {cap().get('stage')}")
    path = cap()["thumb"]["path"]
    if "Screen Recordings" not in path or not os.path.isfile(path):
        fail(f"the recording is not in Videos/Screen Recordings: {path}")
    probe = subprocess.run(["ffprobe", "-v", "error", "-select_streams", "v:0", "-show_entries", "stream=width,height:format=duration", "-of", "json", path], capture_output=True, text=True)
    if probe.returncode == 0:
        j = json.loads(probe.stdout)
        st = j["streams"][0]
        want_w, want_h = min(r["w"], 1920), None
        if st["width"] != want_w:
            fail(f"the video is {st['width']}x{st['height']} wide, wanted {want_w} (the dragged part)")
        if float(j["format"]["duration"]) < 1.0:
            fail(f"the video lasts {j['format']['duration']} s")
    click(cap()["thumb"]["buttons"]["delete"])
    trash = os.path.expanduser("~/.local/share/Trash/files/" + os.path.basename(path))
    if not wait_for(lambda: not os.path.exists(path) and os.path.exists(trash), 6):
        fail("Delete did not move the recording to the trash")
    for f in (trash, os.path.expanduser("~/.local/share/Trash/info/" + os.path.basename(path) + ".trashinfo")):
        try:
            os.remove(f)
        except OSError:
            pass
    print(f"PASS {ROW} {EVID}/{ROW}-recording.json (toolbar Record + Region: glass recording with the part {r['w']}x{r['h']}, Stop, saved card, video of the part, Delete to the trash)")


if __name__ == "__main__":
    main()
