#!/usr/bin/env python3
"""A frosted sidebar never shows the windows under it (see check-vibrancy-no-bleed.sh). One line: PASS/FAIL vibrancy-no-bleed ..."""
import json
import os
import socket
import struct
import subprocess
import sys
import time
import zlib

ROW = "vibrancy-no-bleed"
RT = os.environ.get("XDG_RUNTIME_DIR", f"/run/user/{os.getuid()}")
SOCK = f"{RT}/sankasi/compositor.sock"
EVID = os.path.expanduser("~/.local/state/sankasi/evidence/vibrancy")
SK_CLICK = os.path.join(os.path.dirname(os.path.abspath(__file__)), "sk-click.py")
APPS = {"terminal": "/usr/bin/sankasi-terminal", "files": "/usr/bin/sankasi-files", "settings": "/usr/bin/sankasi-settings"}
SIDEBAR_W = 236  # Settings' sidebar is 240 px wide; stay off its hairline edge
# how many pixels may differ (by more than 24 in any channel) between the two captures: the sidebar's own search-field caret and
# hover can change a little, windows bleeding through change thousands
MAX_DIFF_PX = 120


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


def windows():
    try:
        return [w for w in inspect().get("windows", []) if w.get("kind") != "popup"]
    except Exception:
        return []


def wait_for(fn, timeout, step=0.4):
    end = time.time() + timeout
    while time.time() < end:
        try:
            v = fn()
        except Exception:
            v = None
        if v:
            return v
        time.sleep(step)
    return None


def procs(name):
    out = subprocess.run(["ps", "-u", str(os.getuid()), "-o", "pid=,args="], capture_output=True, text=True).stdout
    return [int(l.split(None, 1)[0]) for l in out.splitlines() if l.split(None, 1)[1:] and l.split(None, 1)[1].strip().split()[0] == APPS[name]]


def kill_app(name):
    for p in procs(name):
        try:
            os.kill(p, 15)
        except OSError:
            pass


def shot(path_ppm):
    subprocess.run(["grim", "-t", "ppm", path_ppm], capture_output=True, timeout=30)
    return open(path_ppm, "rb").read() if os.path.exists(path_ppm) else None


def gpu_shot():
    """The frame the monitor shows on a readback target (NVIDIA): the compositor saves its next GPU readback when `save-gpu-frame` appears
    next to the inspect socket. None when the compositor has no such command or the target is not a readback."""
    out = f"{RT}/sankasi/gpu-frame.ppm"
    try:
        os.remove(out)
    except OSError:
        pass
    try:
        open(f"{RT}/sankasi/save-gpu-frame", "w").close()
    except OSError:
        return None
    end = time.time() + 8
    while time.time() < end:
        if os.path.exists(out):
            time.sleep(0.3)
            return open(out, "rb").read()
        time.sleep(0.2)
    return None


def sidebar_diff(a, b):
    """(pixels that differ by more than 24, worst (d, x, y)) between two PPM captures, over the sidebar; None if the sizes differ."""
    (wa, ha, pa), (wb, hb, pb) = ppm(a), ppm(b)
    if (wa, ha) != (wb, hb):
        return None
    bad, worst = 0, (0, 0, 0)
    for y in range(30, ha):
        ra = pa[y * wa * 3:(y * wa + min(SIDEBAR_W, wa)) * 3]
        rb = pb[y * wa * 3:(y * wa + min(SIDEBAR_W, wa)) * 3]
        if ra == rb:
            continue
        for x in range(0, len(ra), 3):
            d = max(abs(ra[x] - rb[x]), abs(ra[x + 1] - rb[x + 1]), abs(ra[x + 2] - rb[x + 2]))
            if d > 24:
                bad += 1
                if d > worst[0]:
                    worst = (d, x // 3, y)
    return bad, worst


def ppm(data):
    parts = data.split(b"\n", 3)
    w, h = (int(x) for x in parts[1].split())
    return w, h, parts[3]


def write_png(path, w, h, rgb):
    raw = b"".join(b"\x00" + rgb[y * w * 3:(y + 1) * w * 3] for y in range(h))

    def chunk(t, d):
        return struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d) & 0xFFFFFFFF)
    open(path, "wb").write(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(raw, 6)) + chunk(b"IEND", b""))


def main():
    os.makedirs(EVID, exist_ok=True)
    for n in APPS:
        kill_app(n)
    wait_for(lambda: not [w for w in windows() if any(k in (w.get("app_id") or "") for k in ("terminal", "files", "settings"))], 10)
    subprocess.run(["python3", SK_CLICK, "move", "1500", "700"], capture_output=True, timeout=60)
    # the windows that go under Settings
    for n in ("terminal", "files"):
        subprocess.Popen([APPS[n]], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        if not wait_for(lambda: [w for w in windows() if n in (w.get("app_id") or "") and not w.get("minimized")], 15):
            return f"FAIL {ROW} the {n} window did not appear"
    subprocess.Popen([APPS["settings"]], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    st = wait_for(lambda: next((w for w in windows() if "settings" in (w.get("app_id") or "") and not w.get("minimized")), None), 15)
    if not st:
        return f"FAIL {ROW} the Settings window did not appear"
    time.sleep(3.5)
    try:
        rep = inspect()
        listed = [v.get("window") for v in rep.get("vibrancy", [])] if "vibrancy" in rep else None
    except Exception:
        listed = None
    a = shot(os.path.join(EVID, "settings-over-windows.ppm"))
    ga = gpu_shot()
    # the windows under Settings go away: the same sidebar over the desktop alone
    kill_app("terminal")
    kill_app("files")
    wait_for(lambda: not [w for w in windows() if any(k in (w.get("app_id") or "") for k in ("terminal", "files"))], 15)
    time.sleep(3.0)
    b = shot(os.path.join(EVID, "settings-over-desktop.ppm"))
    gb = gpu_shot()
    kill_app("settings")
    if not a or not b:
        return f"FAIL {ROW} grim produced no capture (screencopy off for this user?)"
    cpu = sidebar_diff(a, b)
    if cpu is None:
        return f"FAIL {ROW} the two captures differ in size"
    (wa, ha, pa), (wb, hb, pb) = ppm(a), ppm(b)
    write_png(os.path.join(EVID, "settings-over-windows.png"), wa, ha, pa)
    write_png(os.path.join(EVID, "settings-over-desktop.png"), wb, hb, pb)
    gpu = None
    if ga and gb:
        gpu = sidebar_diff(ga, gb)
        (w1, h1, p1), (w2, h2, p2) = ppm(ga), ppm(gb)
        write_png(os.path.join(EVID, "gpu-settings-over-windows.png"), w1, h1, p1)
        write_png(os.path.join(EVID, "gpu-settings-over-desktop.png"), w2, h2, p2)
    for f in ("settings-over-windows.ppm", "settings-over-desktop.ppm"):
        try:
            os.remove(os.path.join(EVID, f))
        except OSError:
            pass
    bad, worst = cpu
    note = "inspect has no `vibrancy` list (older compositor)" if listed is None else (
        "inspect lists the Settings window as frosted" if st["id"] in listed else f"inspect does NOT list Settings (id {st['id']}) as frosted: {listed}")
    gnote = "no GPU readback frame (old compositor, or not a readback target)" if gpu is None else f"GPU frame: {gpu[0]} pixels differ"
    gbad = gpu is not None and gpu[0] > MAX_DIFF_PX
    if bad > MAX_DIFF_PX or gbad:
        where = ("the CPU capture (screenshots) and the GPU frame (the monitor)" if gbad and bad > MAX_DIFF_PX
                 else "only the GPU frame (the monitor)" if gbad else "only the CPU capture (screenshots)")
        return f"FAIL {ROW} windows under Settings show through its sidebar in {where}: CPU capture {bad} pixels differ (worst {worst[0]} at x={worst[1]} y={worst[2]}); {gnote}; {note}; evidence {EVID}"
    return f"PASS {ROW} {EVID} (the sidebar is the same over a Terminal and Files as over the desktop: CPU capture {bad} pixels differ; {gnote}; {note})"


try:
    print(main())
except Exception as e:
    print(f"FAIL {ROW} check error: {e!r}")
