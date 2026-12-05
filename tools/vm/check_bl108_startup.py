#!/usr/bin/env python3
"""BL108: real KVM/systemd/greetd/DRM first frames before/after image policy.

Usage: python3 tools/vm/check_bl108_startup.py --rootfs BUILT_IMAGE_ROOT --out NEW_DIR
The source root is mounted read-only; all modifications and VMs are disposable.
No cargo, PC3, real disk installation, or desktop stub is used.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import time

REPO = Path(__file__).resolve().parents[2]


def require(condition, message):
    if not condition:
        raise AssertionError(message)


def judge(text, variant):
    text = re.sub(r"\x1b\[[0-9;]*[A-Za-z]", "", text)
    require(variant in ["baseline", "optimized"], "unknown comparison variant")
    require("BL108_REPORT_COMPLETE" in text, "incomplete guest report")
    login = re.search(r"BL108_LOGIN_MS=(\d+)", text)
    frame = re.search(r"SC4 first_frame_boottime_ms=(\d+) launch_to_first_frame_ms=(\d+)", text)
    require(login and frame, "missing actual login/first-present monotonic clocks")
    login_ms, frame_ms = int(login[1]), int(frame[1])
    require(0 < login_ms <= frame_ms, "invalid or stale first-frame timestamp")
    require(frame_ms - login_ms < 10000, "login-to-desktop exceeds 10 seconds")
    require(frame_ms < 10000, "kernel-to-first-frame exceeds 10 seconds")
    require("Startup finished in" in text and "BL108_ANALYZE_END" in text, "missing systemd-analyze evidence")
    require("PASS BL66 " in text and "BL108_BL66_END" in text, "existing BL66 measurement did not pass inside the VM")
    for unit in ["NetworkManager.service", "dbus.service", "systemd-logind.service", "greetd.service"]:
        states = re.search(r"BL108_UNIT " + re.escape(unit) + r" ([^\r\n]+)", text)
        require(states and set(states[1].split()) == {"active", "loaded"}, f"essential service unavailable: {unit}")
    binfmt = re.search(r"BL108_UNIT systemd-binfmt.service ([^\r\n]+)", text)
    require(binfmt, "missing binary-format unit state")
    blame = text.split("BL108_ANALYZE_BEGIN", 1)[1].split("BL108_ANALYZE_END", 1)[0]
    if variant == "baseline":
        require(set(binfmt[1].split()) == {"active", "loaded"}, "control did not run the vendor binary-format unit")
        require(re.search(r"[\d.]+(?:ms|s)\s+systemd-binfmt.service", blame), "control has no measured binfmt work")
    else:
        require(set(binfmt[1].split()) == {"inactive", "masked"}, "image startup policy was not applied")
        require(not re.search(r"[\d.]+(?:ms|s)\s+systemd-binfmt.service", blame), "masked unit still delayed boot")
    return {"login_start_ms": login_ms, "first_frame_ms": frame_ms,
            "login_to_desktop_ms": frame_ms - login_ms, "compositor_to_frame_ms": int(frame[2])}


def boot(out, variant, run):
    serial = out / f"{variant}-{run}.serial.log"
    command = ["qemu-system-x86_64", "-enable-kvm", "-cpu", "host", "-m", "2048", "-smp", "2",
               "-kernel", str(out / "vmlinuz"), "-initrd", str(out / "initrd.img"),
               "-append", "root=/dev/vda rw quiet splash console=tty0 console=ttyS0,115200 systemd.mask=serial-getty@ttyS0.service",
               "-drive", f"file={out / (variant + '.raw')},format=raw,if=virtio",
               "-device", "virtio-vga,xres=1280,yres=720", "-netdev", "user,id=n",
               "-device", "virtio-net-pci,netdev=n", "-display", "none", "-serial", f"file:{serial}",
               "-snapshot", "-no-reboot"]
    (out / f"{variant}-{run}.command.json").write_text(json.dumps(command, indent=2))
    with (out / f"{variant}-{run}.qemu.log").open("w") as errors:
        process = subprocess.Popen(command, stdout=errors, stderr=errors)
        try:
            deadline = time.monotonic() + 60
            while process.poll() is None and time.monotonic() < deadline:
                if serial.exists() and "BL108_REPORT_COMPLETE" in serial.read_text(errors="replace"):
                    break
                time.sleep(0.1)
        finally:
            if process.poll() is None:
                process.terminate()
            try:
                process.wait(timeout=5)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait()
    return judge(serial.read_text(errors="replace"), variant)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--rootfs", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--runs", type=int, default=3)
    args = parser.parse_args()
    require(args.runs > 0, "at least one comparison run is required")
    require(os.access("/dev/kvm", os.W_OK), "KVM is required; TCG is not a timing substitute")
    source, out = args.rootfs.resolve(), args.out.resolve()
    require((source / "usr/bin/sankasi-compositor").is_file(), "rootfs must contain the real desktop")
    out.mkdir(parents=True, exist_ok=False)
    dockerfile = REPO / "tools/vm/greetd-vm.Dockerfile"
    image = "sankasi-greetd-vm:" + hashlib.sha1(dockerfile.read_bytes()).hexdigest()[:12]
    if subprocess.run(["docker", "image", "inspect", image], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL).returncode:
        subprocess.run(["docker", "build", "-t", image, "-f", str(dockerfile), str(dockerfile.parent)], check=True)
    with (out / "build.log").open("w") as log:
        subprocess.run(["docker", "run", "--rm", "-e", f"UID_OUT={os.getuid()}:{os.getgid()}",
                        "-v", f"{source}:/source:ro", "-v", f"{REPO}:/repo:ro", "-v", f"{out}:/out",
                        image, "sh", "/repo/tools/vm/bl108-make-root.sh"], stdout=log, stderr=log, check=True)
    inputs = {"compositor_sha256": hashlib.sha256((source / "usr/bin/sankasi-compositor").read_bytes()).hexdigest(),
              "kernel_sha256": hashlib.sha256((out / "vmlinuz").read_bytes()).hexdigest(),
              "builder_image": image, "kvm": True, "vcpus": 2, "memory_mib": 2048}
    (out / "inputs.json").write_text(json.dumps(inputs, indent=2) + "\n")
    results = []
    for run in range(args.runs):
        for variant in ["baseline", "optimized"]:
            result = {"variant": variant, "run": run, **boot(out, variant, run)}
            results.append(result)
            print(json.dumps(result), flush=True)
    (out / "result.json").write_text(json.dumps(results, indent=2) + "\n")
    print(f"PASS BL108 {out / 'result.json'}")


if __name__ == "__main__":
    main()
