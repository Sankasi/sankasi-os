#!/usr/bin/env python3
"""BL5117: automated fresh-install walkthrough for Sankasi OS ISO.

Boots a UEFI QEMU VM with the given ISO, drives through every installer
screen (language, keyboard, timezone, disk, account creation), waits for
installation to complete, then captures the first desktop. Produces a
numbered capture set and a serial log for defect filing.

Usage:
    python3 tools/qa/fresh-install-walkthrough.py <iso-path> [--output-dir DIR]

Requires: qemu-system-x86_64, OVMF firmware, Python 3.
Must be run by a user who can create KVM VMs (typically root or kvm group).
"""
import argparse
import json
import os
import shutil
import signal
import socket
import subprocess
import sys
import time
from pathlib import Path

# ── defaults ────────────────────────────────────────────────────────────────
DEFAULT_RAM = "4096"
DEFAULT_DISK_GB = 40
OVMF_CODE = "/usr/share/OVMF/OVMF_CODE.fd"
OVMF_VARS_TEMPLATE = "/usr/share/OVMF/OVMF_VARS.fd"
QEMU_BIN = "qemu-system-x86_64"


class QMPDriver:
    """Minimal QMP client over a Unix socket."""

    def __init__(self, sock_path: str):
        self.sock_path = sock_path

    def _connect(self):
        s = socket.socket(socket.AF_UNIX)
        s.connect(self.sock_path)
        f = s.makefile("rw")
        # read greeting
        json.loads(f.readline())
        # negotiate capabilities
        f.write(json.dumps({"execute": "qmp_capabilities"}) + "\n")
        f.flush()
        resp = json.loads(f.readline())
        if "error" in resp:
            s.close()
            raise RuntimeError(f"QMP capabilities failed: {resp}")
        return s, f

    def cmd(self, command: dict) -> dict:
        s, f = self._connect()
        try:
            f.write(json.dumps(command) + "\n")
            f.flush()
            return json.loads(f.readline())
        finally:
            s.close()

    def screendump(self, path: str) -> bool:
        r = self.cmd({"execute": "screendump", "arguments": {"filename": path}})
        return "error" not in r

    def send_key(self, key: str):
        self.cmd({
            "execute": "input-send-event",
            "arguments": {"events": [
                {"type": "key", "data": {"down": True, "key": {"type": "qcode", "data": key}}},
                {"type": "key", "data": {"down": False, "key": {"type": "qcode", "data": key}}},
            ]}
        })

    def type_text(self, text: str, delay: float = 0.05):
        for ch in text:
            qcode = ch.lower()
            if ch == " ":
                qcode = "spc"
            elif ch == "-":
                qcode = "minus"
            elif ch == ".":
                qcode = "dot"
            elif ch == "_":
                # shift + minus
                self.cmd({
                    "execute": "input-send-event",
                    "arguments": {"events": [
                        {"type": "key", "data": {"down": True, "key": {"type": "qcode", "data": "shift"}}},
                        {"type": "key", "data": {"down": True, "key": {"type": "qcode", "data": "minus"}}},
                        {"type": "key", "data": {"down": False, "key": {"type": "qcode", "data": "minus"}}},
                        {"type": "key", "data": {"down": False, "key": {"type": "qcode", "data": "shift"}}},
                    ]}
                })
                time.sleep(delay)
                continue
            elif ch.isupper():
                self.cmd({
                    "execute": "input-send-event",
                    "arguments": {"events": [
                        {"type": "key", "data": {"down": True, "key": {"type": "qcode", "data": "shift"}}},
                        {"type": "key", "data": {"down": True, "key": {"type": "qcode", "data": ch.lower()}}},
                        {"type": "key", "data": {"down": False, "key": {"type": "qcode", "data": ch.lower()}}},
                        {"type": "key", "data": {"down": False, "key": {"type": "qcode", "data": "shift"}}},
                    ]}
                })
                time.sleep(delay)
                continue
            self.send_key(qcode)
            time.sleep(delay)

    def press_enter(self):
        self.send_key("ret")

    def press_tab(self):
        self.send_key("tab")

    def press_escape(self):
        self.send_key("esc")

    def switch_vt(self, n: int):
        """Ctrl+Alt+Fn to switch virtual terminal."""
        fn_key = f"f{n}"
        self.cmd({
            "execute": "input-send-event",
            "arguments": {"events": [
                {"type": "key", "data": {"down": True, "key": {"type": "qcode", "data": "ctrl"}}},
                {"type": "key", "data": {"down": True, "key": {"type": "qcode", "data": "alt"}}},
                {"type": "key", "data": {"down": True, "key": {"type": "qcode", "data": fn_key}}},
                {"type": "key", "data": {"down": False, "key": {"type": "qcode", "data": fn_key}}},
                {"type": "key", "data": {"down": False, "key": {"type": "qcode", "data": "alt"}}},
                {"type": "key", "data": {"down": False, "key": {"type": "qcode", "data": "ctrl"}}},
            ]}
        })


def wait_for_socket(sock_path: str, timeout: int = 60) -> bool:
    """Wait until the QMP socket appears."""
    deadline = time.time() + timeout
    while time.time() < deadline:
        if os.path.exists(sock_path):
            return True
        time.sleep(0.5)
    return False


def capture(qmp: QMPDriver, out_dir: str, name: str) -> str:
    """Take a screendump and convert PPM to PNG if possible."""
    ppm = os.path.join(out_dir, f"{name}.ppm")
    png = os.path.join(out_dir, f"{name}.png")
    if not qmp.screendump(ppm):
        print(f"  WARN: screendump {name} failed", file=sys.stderr)
        return ""
    # convert to PNG if ImageMagick or ffmpeg available
    if shutil.which("convert"):
        subprocess.run(["convert", ppm, png], capture_output=True)
    elif shutil.which("ffmpeg"):
        subprocess.run(["ffmpeg", "-y", "-i", ppm, png], capture_output=True)
    print(f"  capture: {name}")
    return png if os.path.exists(png) else ppm


def boot_vm(iso: str, work_dir: str, ram: str, disk_gb: int) -> subprocess.Popen:
    """Start QEMU with UEFI, QMP socket, serial log, and the ISO attached."""
    qmp_sock = os.path.join(work_dir, "qmp.sock")
    serial_log = os.path.join(work_dir, "serial.log")
    disk_img = os.path.join(work_dir, "disk.qcow2")
    ovmf_vars = os.path.join(work_dir, "OVMF_VARS.fd")

    # copy OVMF vars (writable per-VM copy)
    shutil.copy2(OVMF_VARS_TEMPLATE, ovmf_vars)

    # create disk image
    subprocess.run([
        "qemu-img", "create", "-f", "qcow2", disk_img, f"{disk_gb}G"
    ], capture_output=True, check=True)

    cmd = [
        QEMU_BIN,
        "-machine", "q35,accel=kvm:tcg",
        "-cpu", "host",
        "-m", ram,
        "-smp", "2",
        "-drive", f"if=pflash,format=raw,readonly=on,file={OVMF_CODE}",
        "-drive", f"if=pflash,format=raw,file={ovmf_vars}",
        "-drive", f"file={disk_img},format=qcow2,if=virtio",
        "-cdrom", iso,
        "-boot", "d",
        "-vga", "std",
        "-display", "none",
        "-serial", f"file:{serial_log}",
        "-qmp", f"unix:{qmp_sock},server,nowait",
        "-netdev", "user,id=net0",
        "-device", "virtio-net-pci,netdev=net0",
        "-no-reboot",
    ]
    print(f"  booting: {' '.join(cmd[:6])}...")
    return subprocess.Popen(cmd, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def run_walkthrough(iso: str, out_dir: str, work_dir: str, ram: str, disk_gb: int):
    """Drive the full install walkthrough, capturing each screen."""
    os.makedirs(out_dir, exist_ok=True)
    os.makedirs(work_dir, exist_ok=True)

    qmp_sock = os.path.join(work_dir, "qmp.sock")

    # clean up stale socket
    if os.path.exists(qmp_sock):
        os.unlink(qmp_sock)

    vm = boot_vm(iso, work_dir, ram, disk_gb)

    def cleanup(*_):
        vm.terminate()
        vm.wait(timeout=10)
    signal.signal(signal.SIGINT, cleanup)
    signal.signal(signal.SIGTERM, cleanup)

    try:
        if not wait_for_socket(qmp_sock, timeout=30):
            print("ERROR: QMP socket did not appear within 30s", file=sys.stderr)
            vm.kill()
            sys.exit(1)

        qmp = QMPDriver(qmp_sock)
        step = 0

        def snap(label: str):
            nonlocal step
            step += 1
            capture(qmp, out_dir, f"{step:02d}-{label}")

        # ── Step 1: GRUB / boot menu ────────────────────────────────────
        print("\n[1] Waiting for boot / GRUB menu...")
        time.sleep(15)
        snap("boot-menu")

        # Press Enter to select default (Install Sankasi OS)
        qmp.press_enter()
        time.sleep(10)
        snap("installer-loading")

        # ── Step 2: Welcome / Language ──────────────────────────────────
        print("[2] Welcome / language selection...")
        time.sleep(8)
        snap("welcome-language")

        # Select English (default) and proceed
        qmp.press_enter()
        time.sleep(3)
        snap("after-language-enter")

        # ── Step 3: Keyboard layout ─────────────────────────────────────
        print("[3] Keyboard layout...")
        time.sleep(3)
        snap("keyboard-layout")

        qmp.press_enter()
        time.sleep(3)
        snap("after-keyboard")

        # ── Step 4: Timezone ────────────────────────────────────────────
        print("[4] Timezone selection...")
        time.sleep(3)
        snap("timezone")

        qmp.press_enter()
        time.sleep(3)
        snap("after-timezone")

        # ── Step 5: Disk selection ──────────────────────────────────────
        print("[5] Disk selection...")
        time.sleep(3)
        snap("disk-selection")

        qmp.press_enter()
        time.sleep(3)
        snap("after-disk-select")

        # ── Step 6: Account creation ────────────────────────────────────
        print("[6] Account creation...")
        time.sleep(3)
        snap("account-creation")

        # Fill in account details via Tab navigation
        qmp.type_text("Test User")
        qmp.press_tab()
        time.sleep(0.5)
        qmp.type_text("tester")
        qmp.press_tab()
        time.sleep(0.5)
        qmp.type_text("Sankasi2026!")
        qmp.press_tab()
        time.sleep(0.5)
        qmp.type_text("Sankasi2026!")
        time.sleep(1)
        snap("account-filled")

        # Submit account form
        qmp.press_enter()
        time.sleep(5)
        snap("after-account-submit")

        # ── Step 7: Installation progress ───────────────────────────────
        print("[7] Installation in progress...")
        time.sleep(15)
        snap("install-progress")

        # Wait for installation to complete (up to 5 minutes)
        print("  waiting for install to finish (up to 5 min)...")
        for i in range(60):
            time.sleep(5)
            if i % 12 == 0:
                snap(f"install-progress-{i*5}s")

        snap("install-complete")

        # ── Step 8: Reboot into installed system ────────────────────────
        print("[8] Rebooting into installed system...")
        # The installer may auto-reboot or show a "Restart" button
        qmp.press_enter()
        time.sleep(30)
        snap("reboot-post-install")

        # ── Step 9: First desktop ───────────────────────────────────────
        print("[9] Waiting for first desktop...")
        time.sleep(20)
        # Switch to VT7 where the compositor renders
        qmp.switch_vt(7)
        time.sleep(5)
        snap("first-desktop-vt7")

        # Also capture VT1 for serial/console state
        qmp.switch_vt(1)
        time.sleep(2)
        snap("first-desktop-vt1")

        print(f"\n✓ Walkthrough complete. Captures in: {out_dir}")
        print(f"  Serial log: {os.path.join(work_dir, 'serial.log')}")

    finally:
        vm.terminate()
        try:
            vm.wait(timeout=10)
        except subprocess.TimeoutExpired:
            vm.kill()
            vm.wait()


def main():
    parser = argparse.ArgumentParser(description="BL5117 fresh-install walkthrough")
    parser.add_argument("iso", help="Path to Sankasi OS ISO")
    parser.add_argument("--output-dir", "-o", default=None,
                        help="Directory for captures (default: /srv/sankasi/qa/fresh-install-<date>/captures)")
    parser.add_argument("--work-dir", "-w", default=None,
                        help="Working directory for VM artifacts (default: parent of output-dir)")
    parser.add_argument("--ram", default=DEFAULT_RAM, help="RAM in MB (default: 4096)")
    parser.add_argument("--disk-gb", type=int, default=DEFAULT_DISK_GB,
                        help=f"Disk size in GB (default: {DEFAULT_DISK_GB})")
    args = parser.parse_args()

    if not os.path.isfile(args.iso):
        print(f"ERROR: ISO not found: {args.iso}", file=sys.stderr)
        sys.exit(1)

    if not os.path.isfile(OVMF_CODE):
        print(f"ERROR: OVMF firmware not found: {OVMF_CODE}", file=sys.stderr)
        print("  Install with: apt install ovmf", file=sys.stderr)
        sys.exit(1)

    date_str = time.strftime("%Y-%m-%d")
    base_dir = args.output_dir or f"/srv/sankasi/qa/fresh-install-{date_str}"
    out_dir = os.path.join(base_dir, "captures") if not args.output_dir else args.output_dir
    work_dir = args.work_dir or (os.path.dirname(out_dir) if args.output_dir else base_dir)

    print(f"BL5117 Fresh-Install Walkthrough")
    print(f"  ISO:       {args.iso}")
    print(f"  Captures:  {out_dir}")
    print(f"  Work dir:  {work_dir}")
    print(f"  RAM:       {args.ram} MB")
    print(f"  Disk:      {args.disk_gb} GB")

    run_walkthrough(args.iso, out_dir, work_dir, args.ram, args.disk_gb)


if __name__ == "__main__":
    main()