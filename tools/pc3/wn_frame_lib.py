"""Shared by the WN1 and WN5 frame checks (26 Nov, a14): start apps, read the compositor's desk-state.json and inspect socket, drive the
pointer and keys with sk-click.py, take grim shots, and sample real pixels. Imported by the check scripts (python3 -I with the script
directory on sys.path by the caller)."""
import json
import os
import socket
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
CLICK = os.path.join(HERE, "sk-click.py")
RUN = os.environ.get("XDG_RUNTIME_DIR", "/run/user/%d" % os.getuid())
DESK = runtime_dir()
SOCK = os.path.join(DESK, "compositor.sock")
EVIDENCE = os.path.expanduser("~/.local/state/sankasi/evidence")
os.makedirs(EVIDENCE, exist_ok=True)
_procs = []


class Fail(Exception):
    pass


sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import pc3_px


def start(binary):
    """Start an app; returns its Popen (killed by `cleanup`)."""
    p = subprocess.Popen([binary], env=dict(os.environ, XDG_RUNTIME_DIR=RUN, WAYLAND_DISPLAY=os.environ.get("WAYLAND_DISPLAY", "wayland-0")), stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)
    _procs.append(p)
    return p


def cleanup():
    for p in _procs:
        try:
            p.terminate()
        except Exception:
            pass
    time.sleep(0.5)
    for p in _procs:
        try:
            p.kill()
        except Exception:
            pass
    _procs.clear()


def desk():
    """A fresh desk-state.json (asks for one and waits for it)."""
    path = os.path.join(DESK, "desk-state.json")
    def seq():
        try:
            return json.load(open(path)).get("seq", 0)
        except Exception:
            return 0
    before = seq()
    open(os.path.join(DESK, "desk-state.request"), "w").close()
    for _ in range(25):
        time.sleep(0.15)
        if seq() != before:
            break
    return json.load(open(path))


def windows(d=None):
    d = d or desk()
    return [w for w in d.get("windows", []) if w.get("app_id")]


def find(word, d=None):
    for w in windows(d):
        if word in (w["app_id"] or "").lower():
            return w
    return None


def wait_window(word, timeout=20, pred=None):
    end = time.time() + timeout
    while time.time() < end:
        w = find(word)
        if w and (pred is None or pred(w)):
            return w
        time.sleep(0.4)
    return None


def inspect_focused():
    try:
        s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        s.settimeout(3)
        s.connect(SOCK)
        d = b""
        while True:
            c = s.recv(65536)
            if not c:
                break
            d += c
        for w in json.loads(d.split(b"\n")[0]).get("windows", []):
            if w.get("focused") and w.get("kind") != "popup":
                return (w.get("app_id") or "").lower()
    except Exception:
        pass
    return ""


def _px(d):
    """BL4275: the conversions for the output as the inspect socket reports it (logical size, physical size, scale), never a constant; desk-state's
    output.w/h (logical) are the fallback when the inspect socket cannot be read."""
    try:
        return pc3_px.Px.from_report(pc3_px.read_report())
    except Exception:
        ow, oh = d["output"]["w"], d["output"]["h"]
        return pc3_px.Px(ow, oh, ow, oh)


def _pad(d, x, y):
    """Device units (what sk-click.py injects) of the LOGICAL point (x, y)."""
    return tuple(str(v) for v in _px(d).device(x, y))


def sk(*args, timeout=90):
    subprocess.run(["python3", "-I", CLICK, *map(str, args)], timeout=timeout, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def move(d, x, y):
    sk("move", *_pad(d, x, y))


def click(d, x, y):
    sk("click", *_pad(d, x, y))


def keys(*steps):
    """sk-click.py seq steps, e.g. keys('down:super', 'tap:left', 'up:super'); settles afterwards."""
    sk("seq", *steps)
    time.sleep(1.2)


def shot(name):
    from PIL import Image
    path = os.path.join(EVIDENCE, name + ".png")
    if os.path.exists(path):
        os.remove(path)
    subprocess.run(["timeout", "10", "grim", path], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    if not os.path.exists(path):
        raise Fail("grim could not capture (%s)" % name)
    return Image.open(path).convert("RGB"), path


def scale_of(img, d):
    return img.size[0] / d["output"]["w"]


def luma(c):
    return 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]


def sat(c):
    hi, lo = max(c), min(c)
    return 0.0 if hi == 0 else (hi - lo) / hi


def px(img, x, y, k=1.0):
    x, y = int(round(x * k)), int(round(y * k))
    x = max(0, min(img.size[0] - 1, x))
    y = max(0, min(img.size[1] - 1, y))
    return img.getpixel((x, y))


def near_colour(c, want, tol):
    return all(abs(a - b) <= tol for a, b in zip(c, want))


def button_centres(w):
    """The window's buttons [minimise, maximise, close] as (cx, cy) logical centres, from desk-state."""
    return [(b["x"] + b["w"] / 2.0, b["y"] + b["h"] / 2.0) for b in w["buttons"]]


def coloured_runs(img, y, x0, x1, k=1.0, min_chroma=60):
    """Runs of strongly coloured pixels along row y (logical) from x0 to x1: [(start, end)] in logical px (the round buttons)."""
    runs, cur = [], None
    xs = int(x0 * k)
    xe = int(x1 * k)
    for X in range(xs, xe):
        c = img.getpixel((X, int(round(y * k))))
        on = max(c) - min(c) > min_chroma
        if on and cur is None:
            cur = X
        elif not on and cur is not None:
            runs.append((cur / k, X / k))
            cur = None
    if cur is not None:
        runs.append((cur / k, xe / k))
    return runs


def vertical_extent(img, x, y0, y1, k=1.0, min_chroma=60):
    ys = [Y for Y in range(int(y0 * k), int(y1 * k)) if max(img.getpixel((int(round(x * k)), Y))) - min(img.getpixel((int(round(x * k)), Y))) > min_chroma]
    return (ys[0] / k, (ys[-1] + 1) / k) if ys else None
