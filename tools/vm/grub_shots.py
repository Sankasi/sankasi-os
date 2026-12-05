#!/usr/bin/env python3
"""tools/vm/grub_shots.py: boot a UEFI disk image (OVMF) in QEMU, optionally holding Shift from power-on, take QMP screendumps and
judge them for the Sankasi GRUB theme. Used by tools/vm/check-grub-menu.sh."""
import argparse
import json
import os
import shutil
import socket
import subprocess
import sys
import time

from PIL import Image

OVMF = "/usr/share/OVMF/OVMF_CODE_4M.fd"
VARS = "/usr/share/OVMF/OVMF_VARS_4M.fd"

def lum(p):
    return 0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2]

class VM:
    def __init__(self, esp, out, name, hold_shift=False, res="1920x1080"):
        self.out, self.name = out, name
        self.dir = os.path.join(out, name)
        os.makedirs(self.dir, exist_ok=True)
        vars_copy = os.path.join(self.dir, "vars.fd")
        shutil.copy(VARS, vars_copy)
        self.kvm = os.access("/dev/kvm", os.W_OK)
        self.scale = 1 if self.kvm else 3
        sock = os.path.join(self.dir, "qmp.sock")
        if os.path.exists(sock):
            os.remove(sock)
        w, h = res.split("x")
        cmd = ["qemu-system-x86_64", "-m", "2048", "-smp", "2",
               "-drive", f"if=pflash,format=raw,readonly=on,file={OVMF}", "-drive", f"if=pflash,format=raw,file={vars_copy}",
               "-drive", f"file={esp},format=raw,if=virtio", "-device", f"virtio-vga,xres={w},yres={h}", "-display", "none",
               "-qmp", f"unix:{sock},server,nowait", "-serial", f"file:{os.path.join(self.dir, 'serial.log')}", "-no-reboot"]
        cmd += ["-enable-kvm", "-cpu", "host"] if self.kvm else ["-cpu", "max"]
        self.p = subprocess.Popen(cmd)
        for _ in range(100):
            if os.path.exists(sock):
                break
            time.sleep(0.1)
        s = socket.socket(socket.AF_UNIX)
        s.connect(sock)
        self.f = s.makefile("rw")
        self.f.readline()
        self.q("qmp_capabilities")
        self.t0 = time.time()
        self.hold = hold_shift
        self._last_hold = 0.0
        self._hold_shift()

    def _hold_shift(self):
        """Keep Shift down: the make code is repeated every 0.25 s, because the firmware only starts tracking key state once its
        keyboard driver is up, which is later than QEMU's start (a single press at power-on would be lost)."""
        if self.hold and time.time() - self._last_hold > 0.25:
            self._last_hold = time.time()
            self.q("input-send-event", events=[{"type": "key", "data": {"down": True, "key": {"type": "qcode", "data": "shift"}}}])

    def q(self, c, **args):
        self.f.write(json.dumps({"execute": c, "arguments": args}) + "\n")
        self.f.flush()
        while True:
            r = json.loads(self.f.readline())
            if "return" in r or "error" in r:
                return r

    def key(self, k):
        self.q("send-key", keys=[{"type": "qcode", "data": k}])

    def wait(self, t):
        while time.time() - self.t0 < t * self.scale:
            if self.alive():
                self._hold_shift()
            time.sleep(0.05)

    def shot(self, label):
        ppm = os.path.abspath(os.path.join(self.dir, label + ".ppm"))
        self.q("screendump", filename=ppm)
        time.sleep(0.3)
        im = Image.open(ppm).convert("RGB")
        im.save(os.path.join(self.dir, label + ".png"))
        os.remove(ppm)
        return im

    def release_shift(self):
        self.hold = False
        self.q("input-send-event", events=[{"type": "key", "data": {"down": False, "key": {"type": "qcode", "data": "shift"}}}])

    def serial(self):
        try:
            return open(os.path.join(self.dir, "serial.log"), errors="replace").read()
        except OSError:
            return ""

    def alive(self):
        return self.p.poll() is None

    def close(self):
        self.p.kill()

def region_bright(im, box, thr=170):
    return sum(1 for p in im.crop(box).get_flattened_data() if lum(p) > thr)

def judge_menu(im):
    errs = []
    w, h = im.size
    s = 1.0          # gfxmenu sizes are absolute pixels (only the positions given in % follow the screen)
    # the mark: bright pixels in the 192 px square at 12 % from the top, centred
    mark = (int(w / 2 - 96 * s), int(h * 0.12), int(w / 2 + 96 * s), int(h * 0.12 + 192 * s))
    if region_bright(im, mark, 200) < 3000 * s * s:
        errs.append("no Sankasi logo at the top of the menu")
    # the live "Sankasi OS" text under it
    label = (int(w / 2 - 160 * s), int(h * 0.12 + 204 * s), int(w / 2 + 160 * s), int(h * 0.12 + 246 * s))
    if region_bright(im, label, 180) < 250 * s:
        errs.append("no 'Sankasi OS' text under the mark")
    # the entries: horizontal bands of bright glyph pixels under the label; the first one sits on a lighter selection pill
    x0, x1 = int(w / 2 - 250), int(w / 2 + 250)
    bands, cur = [], None
    for y in range(int(h * 0.46) - 6, int(h * 0.75)):
        n = sum(1 for x in range(x0, x1) if lum(im.getpixel((x, y))) > 150)
        if n >= 3 and cur is None:
            cur = y
        elif n < 3 and cur is not None:
            bands.append((cur, y)); cur = None
    if len(bands) < 2:
        errs.append(f"menu entries are not both drawn (text bands {bands})")
    else:
        c1, c2 = sum(bands[0]) // 2, sum(bands[1]) // 2
        pill, other = im.getpixel((int(w / 2 - 242), c1)), im.getpixel((int(w / 2 - 242), c2))
        if not lum(pill) > lum(other) + 6:
            errs.append(f"the first entry is not highlighted (pill {pill}, next row {other})")
    return errs

def judge_hidden(im):
    w, h = im.size
    s = 1.0
    mark = (int(w / 2 - 96 * s), int(h * 0.12), int(w / 2 + 96 * s), int(h * 0.12 + 192 * s))
    return ["the themed menu is on the screen although no key was held"] if region_bright(im, mark, 200) > 800 * s * s else []

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--esp", required=True); ap.add_argument("--esp-shift", required=True); ap.add_argument("--out", required=True); ap.add_argument("--repo")
    a = ap.parse_args()
    log = open(os.path.join(a.out, "grub.log"), "w")
    def say(*x):
        print(*x); print(*x, file=log); log.flush()
    errs = []
    # ---- boot 1: nothing held: the default entry must run by itself; the entry sleeps, so the screen can be judged meanwhile ----
    vm = VM(a.esp, a.out, "plain")
    try:
        t = 0.0
        while "SANKASI_ENTRY_DEFAULT" not in vm.serial() and t < 60 and vm.alive():
            vm.wait(t); t += 1
        if "SANKASI_ENTRY_DEFAULT" not in vm.serial():
            errs.append("hidden menu: the default entry did not run by itself")
        else:
            say(f"plain boot: the default entry ran by itself, {(time.time() - vm.t0) / vm.scale:.1f} s after power-on (scaled)")
            time.sleep(1.5)
            errs += judge_hidden(vm.shot("plain"))
    finally:
        vm.close()
    # ---- boot 2: Shift held ----
    vm = VM(a.esp_shift, a.out, "shift")
    try:
        t, menu = 0.0, None
        while t < 60:
            vm.wait(t); t += 2
            if not vm.alive():
                break
            im = vm.shot("menu")
            if not judge_menu(im):
                menu = im; break
        if menu is None:
            errs += ["Shift held: " + e for e in judge_menu(Image.open(os.path.join(vm.dir, "menu.png")).convert("RGB"))]
            if "SANKASI_ENTRY_DEFAULT" in vm.serial():
                errs.append("Shift held but the default entry ran by itself")
        else:
            say("shift boot: themed menu is up")
            time.sleep(3)
            if "SANKASI_ENTRY" in vm.serial():
                errs.append("the menu did not wait for a choice")
            vm.key("down"); time.sleep(0.5)
            vm.shot("menu-second")
            vm.key("ret")
            t2 = time.time()
            while time.time() - t2 < 20 * vm.scale and "SANKASI_ENTRY_SECOND" not in vm.serial():
                time.sleep(0.3)
            if "SANKASI_ENTRY_SECOND" not in vm.serial():
                errs.append("Down + Enter did not run the second entry")
            else:
                say("shift boot: Down + Enter ran the second entry")
    finally:
        vm.close()
    for e in errs:
        say("FAIL:", e)
    sys.exit(1 if errs else 0)

if __name__ == "__main__":
    main()
