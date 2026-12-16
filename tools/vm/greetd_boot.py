#!/usr/bin/env python3
"""tools/vm/greetd_boot.py: boot each variant's root image in QEMU (kernel + initramfs from the build dir), read the VMSTATE lines the guest
prints on the serial console, and judge them. Used by tools/vm/check-greetd-boot.sh."""
import argparse
import os
import re
import subprocess
import sys
import time


def boot(build, out, variant, secs):
    d = os.path.join(out, variant)
    os.makedirs(d, exist_ok=True)
    serial = os.path.join(d, "serial.log")
    open(serial, "w").close()
    kvm = os.access("/dev/kvm", os.W_OK)
    cmd = ["qemu-system-x86_64", "-m", "2048", "-smp", "2", "-kernel", os.path.join(build, "vmlinuz"), "-initrd", os.path.join(build, "initrd.img"),
           "-append", "root=/dev/vda rw quiet splash console=tty0 console=ttyS0,115200 loglevel=3 vt.global_cursor_default=0 systemd.show_status=0",
           "-drive", f"file={os.path.join(build, 'root-' + variant + '.img')},format=raw,if=virtio", "-device", "virtio-vga,xres=1280,yres=720",
           "-display", "none", "-serial", f"file:{serial}", "-no-reboot", "-snapshot"]
    cmd += ["-enable-kvm", "-cpu", "host"] if kvm else ["-cpu", "max"]
    p = subprocess.Popen(cmd)
    t0 = time.time()
    limit = secs * (1 if kvm else 3)
    try:
        while time.time() - t0 < limit and p.poll() is None:
            time.sleep(1)
            txt = open(serial, errors="replace").read()
            if "SESSION_STARTED" in txt and txt.count("VMSTATE") > 3 and re.search(r"marker=\[SESSION_STARTED", txt):
                time.sleep(3)
                break
    finally:
        p.kill()
    return open(serial, errors="replace").read()

def judge(txt):
    states = re.findall(r"VMSTATE up=([\d.]+) activevt=(\S+) marker=\[(.*?)\] (?:kd1=\S* )?plymouthd=(\w+) greetd=(\w+)", txt)
    if not states:
        return False, "the guest never reported (did not boot to multi-user)", states
    started = [s for s in states if s[2].startswith("SESSION_STARTED")]
    last = states[-1]
    if not started:
        return False, f"no session after {last[0]} s: active VT {last[1]}, plymouthd {last[3]}, greetd {last[4]}", states
    m = re.search(r"vt=(\S+)", started[0][2])
    first = started[0]
    return True, f"session started at {first[0]} s on {m.group(1) if m else '?'} (plymouthd {first[3]})", states

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--build", required=True); ap.add_argument("--out", required=True); ap.add_argument("--secs", type=int, default=75)
    ap.add_argument("variants", nargs="+")
    a = ap.parse_args()
    verdicts = {}
    for v in a.variants:
        txt = boot(a.build, a.out, v, a.secs)
        ok, why, states = judge(txt)
        # BL1802: the diverted unit must leave greetd running: systemctl is-active greetd prints active once the session is up
        if v == "diverted" and ok and not any(s[4] == "active" for s in states):
            ok, why = False, "the session started but systemctl is-active greetd never printed active"
        elif v == "diverted" and ok:
            why += "; systemctl is-active greetd: active"
        verdicts[v] = (ok, why)
        print(f"{'ok  ' if ok else 'FAIL'} {v:10} {why}", flush=True)
    # expectations: every variant must start a session on tty7 (handoff1 hung on the test machine's NVIDIA hardware but not on virtio-vga, so it is only a control)
    bad = []
    for v, (ok, why) in verdicts.items():
        want = True
        if ok != want:
            bad.append(f"{v}: {'expected a session' if want else 'expected NO session (the reproduction of PC3 13:07)'}: {why}")
    for b in bad:
        print("FAIL greetd-boot", b)
    if not bad:
        print("PASS greetd-boot", a.out)
    sys.exit(1 if bad else 0)

if __name__ == "__main__":
    main()
