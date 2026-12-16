#!/usr/bin/env python3
"""tools/vm/qemu_drive.py: run one QEMU/OVMF boot and drive it over the serial console and QMP (BL814, CA5).

  qemu_drive.py live-install   --iso ISO --disk DISK --share DIR --out OUT [--tcg]
  qemu_drive.py boot-installed --disk DISK --out OUT [--tcg] [--wait-for REGEX ...]

Headless: no display window; the screen is read with QMP `screendump` (PPM, saved as PNG), the console is the serial port
(a UNIX socket, logged to OUT/serial-<phase>.log). The share directory is mounted in the live system over 9p (virtfs) at
/mnt/host, which is how the freshly built installer binary and the password file reach it.
Exit status 0 when the phase's assertion held; the reason is printed otherwise.
"""
import argparse
import json
import os
import re
import shutil
import socket
import subprocess
import sys
import time

OVMF_CODE = "/usr/share/OVMF/OVMF_CODE_4M.fd"
OVMF_VARS = "/usr/share/OVMF/OVMF_VARS_4M.fd"


class Vm:
    def __init__(self, out, phase, disk, iso=None, share=None, tcg=False, mem=4096, smp=3, disk_model=None):
        self.out, self.phase = out, phase
        os.makedirs(out, exist_ok=True)
        self.sock_dir = os.path.join(out, "run")
        os.makedirs(self.sock_dir, exist_ok=True)
        self.serial_path = os.path.join(self.sock_dir, f"serial-{phase}.sock")
        self.qmp_path = os.path.join(self.sock_dir, f"qmp-{phase}.sock")
        for p in (self.serial_path, self.qmp_path):
            if os.path.exists(p):
                os.unlink(p)
        vars_path = os.path.join(out, "OVMF_VARS.fd")
        if not os.path.exists(vars_path):
            shutil.copy(OVMF_VARS, vars_path)
        accel = "tcg" if tcg else "kvm"
        cmd = [
            "qemu-system-x86_64", "-machine", f"q35,accel={accel}", "-cpu", "max" if tcg else "host",
            "-smp", str(smp), "-m", str(mem), "-name", f"sankasi-ca5-{phase}",
            "-drive", f"if=pflash,format=raw,readonly=on,file={OVMF_CODE}",
            "-drive", f"if=pflash,format=raw,file={vars_path}",
            "-drive", f"file={disk},format=qcow2,if=none,id=hd0,cache=unsafe",
            "-device", "virtio-blk-pci,drive=hd0,bootindex=1",
            "-device", "virtio-vga,xres=1920,yres=1080", "-display", "none",
            "-serial", f"unix:{self.serial_path},server,nowait",
            "-qmp", f"unix:{self.qmp_path},server,nowait",
            "-netdev", "user,id=n0", "-device", "virtio-net-pci,netdev=n0",
            "-device", "virtio-rng-pci", "-no-reboot",
            # absolute pointer and keyboard the guest sees as real input devices (the greeter needs a click to focus its field)
            "-device", "virtio-tablet-pci", "-device", "virtio-keyboard-pci",
        ]
        if disk_model is not None:
            # An explicit model lets disk-review tests verify the real guest's
            # enumerated identity, while existing virtio boot tests are unchanged.
            at = cmd.index("virtio-blk-pci,drive=hd0,bootindex=1")
            cmd[at-1:at+1] = ["-device", "virtio-scsi-pci,id=scsi0", "-device",
                f"scsi-hd,drive=hd0,bus=scsi0.0,bootindex=1,product={disk_model}"]
        if iso:
            cmd += ["-device", "ich9-ahci,id=ahci", "-drive", f"file={iso},media=cdrom,if=none,id=cd,readonly=on",
                    "-device", "ide-cd,drive=cd,bus=ahci.0,bootindex=0"]
        if share:
            cmd += ["-virtfs", f"local,path={share},mount_tag=host,security_model=none,readonly=on,id=host"]
        self.cmd = cmd
        self.log = open(os.path.join(out, f"serial-{phase}.log"), "wb", buffering=0)
        self.proc = subprocess.Popen(cmd, stdout=open(os.path.join(out, f"qemu-{phase}.out"), "wb"), stderr=subprocess.STDOUT)
        self.serial = self._connect(self.serial_path)
        self.serial.setblocking(False)
        self.qmp = self._connect(self.qmp_path)
        self.qmp_file = self.qmp.makefile("rw")
        self.qmp_file.readline()  # greeting
        self._qmp({"execute": "qmp_capabilities"})
        self.buf = ""
        self.shots = 0
        self.t0 = time.time()

    def _connect(self, path, timeout=30):
        end = time.time() + timeout
        while time.time() < end:
            if self.proc.poll() is not None:
                raise RuntimeError(f"qemu exited early ({self.proc.returncode}); see qemu-{self.phase}.out")
            try:
                s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
                s.connect(path)
                return s
            except OSError:
                time.sleep(0.2)
        raise RuntimeError(f"could not connect to {path}")

    def _qmp(self, msg):
        self.qmp_file.write(json.dumps(msg) + "\n")
        self.qmp_file.flush()
        while True:
            line = self.qmp_file.readline()
            if not line:
                return {}
            r = json.loads(line)
            if "return" in r or "error" in r:
                return r

    def screendump(self, name):
        """A PNG of the guest's screen: out/<phase>-<n>-<name>.png"""
        self.shots += 1
        ppm = os.path.join(self.out, f"{self.phase}-{self.shots:02d}-{name}.ppm")
        png = ppm[:-4] + ".png"
        r = self._qmp({"execute": "screendump", "arguments": {"filename": ppm}})
        if "error" in r:
            return None
        time.sleep(0.3)
        try:
            from PIL import Image
            Image.open(ppm).save(png)
            os.unlink(ppm)
            return png
        except Exception:
            return ppm

    _QKEY = {" ": "spc", "-": "minus", "=": "equal", ".": "dot", ",": "comma", "/": "slash", "\n": "ret", "\t": "tab"}

    def key(self, name):
        """One key by QMP qcode name ("ret", "tab", "esc", "spc", "a", "shift-a"); "+" joins a chord."""
        keys = [{"type": "qcode", "data": k} for k in name.split("+")]
        self._qmp({"execute": "send-key", "arguments": {"keys": keys}})

    def type_text(self, text, delay=0.12):
        """Type on the guest's keyboard through QMP `send-key` (the greeter reads a real key event, not the serial port)."""
        for ch in text:
            if ch.isalpha():
                keys = (["shift"] if ch.isupper() else []) + [ch.lower()]
            elif ch.isdigit():
                keys = [ch]
            else:
                keys = [self._QKEY[ch]]
            self._qmp({"execute": "send-key", "arguments": {"keys": [{"type": "qcode", "data": k} for k in keys]}})
            time.sleep(delay)

    def move(self, fx, fy):
        """Move the absolute pointer to (fx, fy) as fractions of the screen."""
        ax, ay = int(fx * 32767), int(fy * 32767)
        self._qmp({"execute": "input-send-event", "arguments": {"events": [{"type": "abs", "data": {"axis": "x", "value": ax}}, {"type": "abs", "data": {"axis": "y", "value": ay}}]}})
        time.sleep(0.4)

    def click(self, fx, fy):
        """Move the absolute pointer to (fx, fy) as fractions of the screen and click the left button."""
        ax, ay = int(fx * 32767), int(fy * 32767)
        ev = lambda events: self._qmp({"execute": "input-send-event", "arguments": {"events": events}})
        ev([{"type": "abs", "data": {"axis": "x", "value": ax}}, {"type": "abs", "data": {"axis": "y", "value": ay}}])
        time.sleep(0.3)
        ev([{"type": "btn", "data": {"down": True, "button": "left"}}])
        time.sleep(0.1)
        ev([{"type": "btn", "data": {"down": False, "button": "left"}}])
        time.sleep(0.5)

    def pump(self, secs=0.2):
        end = time.time() + secs
        while time.time() < end:
            try:
                d = self.serial.recv(65536)
                if d:
                    self.log.write(d)
                    self.buf += d.decode("utf-8", "replace")
                    self.buf = self.buf[-400000:]
                elif d == b"":
                    time.sleep(0.05)
            except BlockingIOError:
                time.sleep(0.05)

    def send(self, text):
        self.serial.setblocking(True)
        self.serial.sendall(text.encode())
        self.serial.setblocking(False)

    def expect(self, pattern, timeout, shot_every=0, shot_name="wait"):
        """Wait for regex on the serial console; returns the match or None. Takes a screendump every `shot_every` s."""
        rx = re.compile(pattern)
        end = time.time() + timeout
        next_shot = time.time() + shot_every if shot_every else None
        mark = len(self.buf)
        while time.time() < end:
            self.pump(0.5)
            m = rx.search(self.buf[max(0, mark - 200):])
            if m:
                return m
            if self.proc.poll() is not None:
                return None
            if next_shot and time.time() >= next_shot:
                self.screendump(shot_name)
                next_shot = time.time() + shot_every
        return None

    def kill(self):
        try:
            self._qmp({"execute": "quit"})
        except Exception:
            pass
        try:
            self.proc.wait(timeout=10)
        except Exception:
            self.proc.kill()


def live_install(a):
    import shutil
    for f in ("live-check.sh", "live-prep-alongside.sh"):
        shutil.copy(os.path.join(os.path.dirname(os.path.abspath(__file__)), f), os.path.join(a.share, f))
    vm = Vm(a.out, "live", a.disk, iso=a.iso, share=a.share, tcg=a.tcg)
    result = {"phase": "live-install", "ok": False}
    try:
        # the live system boots to a root shell on the serial console (serial-getty autologin)
        if not vm.expect(r"(?m)^(root@\S+[:~# ]+|.*login: )", a.boot_timeout, shot_every=60, shot_name="live-boot"):
            result["reason"] = "the live system did not reach a shell on the serial console"
            vm.screendump("live-boot-failed")
            return result
        result["live_boot_s"] = round(time.time() - vm.t0, 1)
        vm.screendump("live-shell")
        time.sleep(2)
        vm.send("\n")
        vm.pump(1)
        cmds = [
            "mkdir -p /mnt/host && modprobe 9pnet_virtio 2>/dev/null; mount -t 9p -o trans=virtio,version=9p2000.L host /mnt/host && echo HOST_MOUNTED",
        ]
        vm.send(cmds[0] + "\n")
        if not vm.expect(r"HOST_MOUNTED", 60):
            result["reason"] = "could not mount the host share (9p) in the live system"
            return result
        vm.send("ldd /mnt/host/sankasi-installer | grep -c 'not found'; lsblk -nr -o NAME,SIZE,TYPE,MOUNTPOINTS\n")
        vm.pump(2)
        mode = getattr(a, "mode", "erase")
        extra = ""
        if mode == "encrypt":
            extra = " --encrypt --luks-passphrase-file /mnt/host/luks-pass"
        elif mode == "alongside":
            # a disk that already holds another system: a 10 GiB ext4 "OLDOS" partition with files whose checksums are kept
            vm.send("bash /mnt/host/live-prep-alongside.sh 2>&1 | tail -5\n")
            if not vm.expect(r"PREP_FINISHED_42", 180):
                result["reason"] = "could not prepare the pre-existing OS partition"
                return result
            extra = " --alongside --partition /dev/vda1 --take-mib 8192"
        install = ("cp /mnt/host/sankasi-installer /tmp/sankasi-installer && chmod +x /tmp/sankasi-installer && "
                   "/tmp/sankasi-installer --unattended --offline --target /dev/vda --user sankasi%s "
                   "--password-file /mnt/host/password-hash --kernel-args \"%s\" 2>&1 | tee /tmp/install.log; echo INSTALLER_RC=${PIPESTATUS[0]}\n" % (extra, a.kernel_args))
        t_install = time.time()
        vm.send(install)
        m = vm.expect(r"INSTALLER_RC=(\d+)", a.install_timeout, shot_every=120, shot_name="installing")
        result["install_s"] = round(time.time() - t_install, 1)
        vm.screendump("install-finished")
        if not m:
            result["reason"] = f"the installer did not finish in {a.install_timeout} s"
            return result
        rc = int(m.group(1))
        result["installer_rc"] = rc
        if rc != 0 or "INSTALL_COMPLETE" not in vm.buf:
            result["reason"] = f"installer rc={rc}, INSTALL_COMPLETE seen: {'INSTALL_COMPLETE' in vm.buf}"
            return result
        # what the installed disk holds, read from the live system (it is unmounted by the installer; mount it read-only)
        # the checks run from a script on the share (long serial commands get garbled); it prints "RES key=value" lines
        vm.send("bash /mnt/host/live-check.sh %s 2>&1 | tail -40\n" % mode)
        if not vm.expect(r"CHECK_FINISHED_42", 240):
            result["reason"] = "the post-install checks did not finish"
            return result
        res = dict(re.findall(r"RES (\w+)=([^\r\n]*)", vm.buf))
        result["checks"] = res
        vm.screendump("post-install-checks")
        problems = []
        if res.get("root_mounted") != "yes":
            problems.append("the installed root could not be mounted")
        if res.get("handoff") != "yes":
            problems.append("the Welcome hand-off files are missing")
        result["welcome_handoff"] = res.get("handoff") == "yes"
        if mode == "encrypt":
            if (res.get("luks_type"), res.get("luks_version")) != ("crypto_LUKS", "2"):
                problems.append("the root is not a LUKS2 container")
            if res.get("luks_open") != "yes":
                problems.append("the container did not open with the passphrase")
            if res.get("crypttab") in (None, "0"):
                problems.append("no crypttab entry")
        if mode == "alongside":
            result["old_os_intact"] = res.get("old_files") == "intact" and res.get("old_fsck") == "clean"
            if not result["old_os_intact"]:
                problems.append("the pre-existing partition's files changed or its file system is damaged")
            if int(res.get("old_size_mib", "0") or 0) > 2200:
                problems.append("the pre-existing partition did not shrink")
        if problems:
            result["reason"] = "; ".join(problems)
            return result
        result["ok"] = True
        return result
    finally:
        result["serial_log"] = os.path.join(a.out, "serial-live.log")
        vm.kill()


def live_gui(a):
    """Boot the live ISO, start the compositor and the installer GUI from the serial shell, and take a screendump after every
    key in a.keys (a list like "ret,ret,ret"): the contact sheet of the installer's steps in a real UEFI 1920x1080 session."""
    import shutil
    shutil.copy(os.path.join(os.path.dirname(os.path.abspath(__file__)), "live-gui.sh"), os.path.join(a.share, "live-gui.sh"))
    vm = Vm(a.out, "gui", a.disk, iso=a.iso, share=a.share, tcg=a.tcg)
    result = {"phase": "live-gui", "ok": False, "shots": []}
    try:
        if not vm.expect(r"(?m)^(root@\S+[:~# ]+|.*login: )", a.boot_timeout):
            result["reason"] = "no live shell"
            return result
        time.sleep(2)
        vm.send("\n")
        vm.pump(1)
        vm.send("mkdir -p /mnt/host && modprobe 9pnet_virtio 2>/dev/null; mount -t 9p -o trans=virtio,version=9p2000.L host /mnt/host && echo HOST_$((6*7))\n")
        vm.expect(r"HOST_42", 30)
        vm.send("bash /mnt/host/live-gui.sh\n")
        if not vm.expect(r"GUI_STARTED_42", 240):
            result["reason"] = "the GUI did not start"
            return result
        time.sleep(4)
        vm.click(0.5, 0.5)  # focus the installer window
        time.sleep(1)
        png = vm.screendump("step-00-welcome")
        result["shots"].append(png)
        for i, k in enumerate([k for k in a.keys.split(",") if k], 1):
            vm.key(k)
            time.sleep(2.2)
            result["shots"].append(vm.screendump("step-%02d-%s" % (i, k)))
        vm.send("tail -5 /tmp/installer.log | cut -c1-200; grep -aiE 'input|libinput|seat|keyboard|xkb|warn|error' /tmp/compositor.log | grep -av fps_log | head -30 | cut -c1-240\n")
        vm.pump(4)
        result["ok"] = True
        return result
    finally:
        result["serial_log"] = os.path.join(a.out, "serial-gui.log")
        vm.kill()


SCREEN = (1920, 1080)


def read_hits(vm):
    """What the installer GUI says is clickable where (SANKASI_INSTALLER_HITS), read over the serial shell."""
    vm.buf += ""
    vm.send("echo HITS_BEGIN; cat /tmp/installer-hits.json; echo HITS_END_$((6*7))\n")
    vm.expect(r"HITS_END_42", 15)
    ms = re.findall(r"HITS_BEGIN\r?\n(\{.*?\})\r?\n", vm.buf, re.DOTALL)
    if not ms:
        return None
    try:
        return json.loads(ms[-1])
    except Exception:
        return None


def live_gui_install(a):
    """The installer GUI by hand: real key and pointer events through QMP (the same path a person's keyboard and mouse take), from
    the first screen to the last, then the install is checked on the disk. No unattended flag, no preseed."""
    import shutil
    here = os.path.dirname(os.path.abspath(__file__))
    for f in ("live-gui.sh", "live-check.sh", "live-prep-alongside.sh", "live-prep-manual.sh"):
        shutil.copy(os.path.join(here, f), os.path.join(a.share, f))
    if a.encrypt:
        with open(os.path.join(a.share, "luks-pass"), "w") as f:
            f.write(a.luks)
    vm = Vm(a.out, "gi", a.disk, iso=a.iso, share=a.share, tcg=a.tcg)
    result = {"phase": "live-gui-install", "ok": False, "steps": []}
    origin = [0, 0]

    def shot(name):
        return vm.screendump(name)

    def hits():
        return read_hits(vm)

    def wait_step(step, timeout=25):
        end = time.time() + timeout
        last = None
        while time.time() < end:
            h = hits()
            last = h
            if h and h.get("step") == step:
                return h
            time.sleep(1.5)
        result["reason"] = f"the wizard did not reach {step} (it shows {last.get('step') if last else 'nothing'})"
        shot("failed-waiting-for-" + step)
        return None

    def click_on(h, name):
        for it in h["hits"]:
            if it["hit"] == name:
                cx = origin[0] + it["x"] + it["w"] / 2
                cy = origin[1] + it["y"] + it["h"] / 2
                vm.click(cx / SCREEN[0], cy / SCREEN[1])
                return True
        result["reason"] = f"nothing named {name} is on screen"
        return False

    try:
        if not vm.expect(r"(?m)^(root@\S+[:~# ]+|.*login: )", a.boot_timeout, shot_every=20, shot_name="live-boot"):
            vm.screendump("no-live-shell")
            result["reason"] = "no live shell"
            return result
        time.sleep(2)
        vm.send("\n")
        vm.pump(1)
        vm.send("mkdir -p /mnt/host && modprobe 9pnet_virtio 2>/dev/null; mount -t 9p -o trans=virtio,version=9p2000.L host /mnt/host && echo HOST_$((6*7))\n")
        vm.expect(r"HOST_42", 30)
        gmode = getattr(a, "mode", "erase")
        if gmode in ("alongside", "manual"):
            # a disk that is not blank, made before the GUI looks at the disks
            vm.send("bash /mnt/host/live-prep-%s.sh 2>&1 | tail -3\n" % gmode)
            if not vm.expect(r"PREP_FINISHED_42", 180):
                result["reason"] = "could not prepare the disk for the " + gmode + " test"
                return result
        vm.send('KARGS="%s" bash /mnt/host/live-gui.sh real\n' % a.kernel_args)
        if not vm.expect(r"GUI_STARTED_42", 300):
            result["reason"] = "the installer GUI did not start"
            return result
        time.sleep(3)
        # calibrate: where the window's origin is on the screen (the pointer is reported in window coordinates)
        vm.move(0.5, 0.5)
        vm.move(0.5, 0.52)
        h = hits()
        if not h:
            result["reason"] = "the GUI does not report its clickable areas"
            return result
        px, py = h["pointer"]
        origin[:] = [round(SCREEN[0] * 0.5 - px), round(SCREEN[1] * 0.52 - py)]
        result["window_origin"] = origin[:]
        shot("s01-welcome")

        # 1. language: click the Deutsch chip, then Enter
        h = wait_step("Welcome")
        if not h or not click_on(h, "Language(2)"):
            return result
        time.sleep(1)
        shot("s02-language-chosen")
        vm.key("ret")
        # 2. the disk: click the first disk, then the Next button
        h = wait_step("DiskSelect")
        if not h or not click_on(h, "Disk(0)"):
            return result
        time.sleep(1)
        shot("s03-disk")
        h = hits()
        if not click_on(h, "Next"):
            return result
        # 3. installation type: erase (click), alongside (Enter on the default, the disk has another system) or manual (click)
        h = wait_step("PartitionMode")
        if not h or not click_on(h, "Mode(1)" if gmode == "manual" else "Mode(0)"):
            return result
        shot("s04-type")
        vm.key("ret")
        if gmode == "alongside":
            h = wait_step("InstallAlongside")
            if not h or not click_on(h, "Os(0)"):
                return result
            time.sleep(1)
            shot("s04b-alongside")
            vm.key("ret")
        if gmode == "manual":
            h = wait_step("ManualPartition")
            if not h:
                return result
            shot("s04b-manual-before")
            # partition 1: / -> /boot/efi (two clicks), partition 2: / (one), partition 3: swap (four)
            for name, times in (("PartMount(0)", 2), ("PartMount(1)", 1), ("PartMount(2)", 4)):
                for _ in range(times):
                    if not click_on(h, name):
                        return result
                    time.sleep(0.5)
            time.sleep(1)
            shot("s04c-manual-set")
            vm.key("ret")
        # 4. erase: click the field, type ERASE, tick encryption by mouse when asked
        if gmode != "manual":  # a layout made by hand has no erase confirmation (nothing is wiped)
            h = wait_step("ConfirmErase")
            if not h or not click_on(h, "Focus(0)"):
                return result
            vm.type_text("ERASE")
            time.sleep(0.8)
            if a.encrypt:
                h = hits()
                if not click_on(h, "ToggleEncrypt"):
                    return result
                time.sleep(0.8)
            shot("s05-erase-typed")
            vm.key("ret")
            if a.encrypt:
                h = wait_step("LuksPassphrase")
                if not h or not click_on(h, "Focus(0)"):
                    return result
                # A rejected short passphrase must leave the real wizard on this screen.
                vm.type_text("short")
                vm.key("tab")
                vm.type_text("short")
                vm.key("ret")
                time.sleep(1)
                h = hits()
                if not h or h.get("step") != "LuksPassphrase":
                    result["reason"] = "the passphrase screen accepted a short passphrase"
                    return result
                shot("s05a-short-rejected")
                for field in (0, 1):
                    if not click_on(h, f"Focus({field})"):
                        return result
                    for _ in range(5):
                        vm.key("backspace")
                        time.sleep(0.12)
                    vm.type_text(a.luks)
                shot("s05b-passphrase")
                vm.key("ret")
        # 5. account: type by keyboard, Tab between the fields
        h = wait_step("UserSetup")
        if not h or not click_on(h, "Focus(0)"):
            return result
        vm.type_text("Ann Lee")
        vm.key("tab")
        vm.key("tab")
        vm.type_text("ann-pc")
        vm.key("tab")
        vm.type_text(a.password)
        time.sleep(0.8)
        shot("s06-account")
        vm.key("ret")
        # 6. keyboard layout and time zone: type to filter, Enter
        h = wait_step("KeyboardLayout")
        if not h:
            return result
        vm.type_text("german")
        time.sleep(0.8)
        shot("s07-keyboard")
        vm.key("ret")
        h = wait_step("Timezone")
        if not h:
            return result
        vm.type_text("berlin")
        time.sleep(0.8)
        shot("s08-timezone")
        vm.key("ret")
        # The network page is optional; this test installs from the ISO's offline payload.
        h = wait_step("Network")
        if not h or not click_on(h, "Next"):
            return result
        shot("s08b-network")
        # 7. summary, then the install
        h = wait_step("Summary")
        if not h:
            return result
        shot("s09-summary")
        h = hits()
        if not click_on(h, "Next"):
            return result
        t0 = time.time()
        h = wait_step("Progress", 30)
        if not h:
            return result
        shot("s10-progress")
        end = time.time() + a.install_timeout
        last_shot = time.time()
        while time.time() < end:
            time.sleep(8)
            h = hits()
            if h and h.get("step") == "Done":
                break
            if time.time() - last_shot > 40:
                shot("s10-progress-later")
                last_shot = time.time()
        else:
            result["reason"] = f"the installation did not finish in {a.install_timeout} s"
            shot("s10-progress-timeout")
            return result
        result["install_s"] = round(time.time() - t0, 1)
        shot("s11-done")
        # what is on the disk (the installer unmounted it and closed the container)
        vm.send("bash /mnt/host/live-check.sh %s 2>&1 | tail -40\n" % ("encrypt" if a.encrypt else gmode))
        if not vm.expect(r"CHECK_FINISHED_42", 240):
            result["reason"] = "installed disk verification timed out"
            return result
        else:
            result["checks"] = dict(re.findall(r"RES (\w+)=([^\r\n]*)", vm.buf))
            chk = result["checks"]
            required = {"root_mounted": "yes", "handoff": "yes"}
            if a.encrypt:
                required.update(luks_type="crypto_LUKS", luks_version="2", luks_pbkdf="argon2id",
                                luks_open="yes", crypttab="1", encrypted_swap="1", mapped_swap="1")
            if any(chk.get(k) != v for k, v in required.items()):
                result["reason"] = f"installed disk checks failed: expected {required}, got {chk}"
                return result
            if gmode == "alongside" and (chk.get("old_files") != "intact" or chk.get("old_fsck") != "clean"):
                result["reason"] = f"the other system was damaged: files {chk.get('old_files')}, fsck {chk.get('old_fsck')}"
                return result
            if gmode == "manual" and (chk.get("esp_fs"), chk.get("root_fs"), chk.get("third_fs")) != ("vfat", "ext4", "swap"):
                result["reason"] = f"the layout made by hand is not what was chosen: {chk}"
                return result
        h = hits()
        if not h or not click_on(h, "Next"):  # Restart
            return result
        time.sleep(5)
        shot("s12-restarting")
        result["ok"] = True
        return result
    finally:
        result["serial_log"] = os.path.join(a.out, "serial-gi.log")
        vm.kill()


def greeter_visible(png):
    """The screen shows the Sankasi greeter: a lit, non-uniform picture (the wallpaper is far from black) with the login card's
    accent-blue "Log In" button (the platform accent #3569BD) in the middle band. (No OCR is installed; this is the check that the
    graphical session, not a text console or a black screen, is on the display.)"""
    try:
        from PIL import Image
    except Exception:
        return False, "PIL not available"
    im = Image.open(png).convert("RGB")
    w, h = im.size
    small = im.resize((w // 8, h // 8))
    px = list(small.getdata())
    lit = sum(1 for p in px if max(p) > 40) / len(px)
    mid = im.crop((w // 4, h // 4, 3 * w // 4, 3 * h // 4)).resize((w // 16, h // 16))
    blue = sum(1 for (r, g, b) in mid.getdata() if abs(r - 0x35) < 28 and abs(g - 0x69) < 28 and abs(b - 0xBD) < 40)
    return (lit > 0.5 and blue > 20), f"lit={lit:.2f} accent_pixels={blue}"


def session_visible(png, greeter_png=None):
    """The user's session is on the screen: the top bar (a dark band across the top, with the app icons and the clock) and a
    wallpaper below it, and not the greeter's login card."""
    try:
        from PIL import Image
    except Exception:
        return False, "PIL not available"
    im = Image.open(png).convert("RGB")
    w, h = im.size
    # Count inside the greeter's central card, where its Log In button lives. Counting the whole image
    # mistakes Welcome's lower-right Next button for the login button after a successful login.
    card = im.crop((w // 3, h // 2, 2 * w // 3, 3 * h // 4))
    btn = sum(1 for (r, g, b) in card.getdata() if abs(r - 0x35) < 12 and abs(g - 0x69) < 12 and abs(b - 0xBD) < 12)
    ok_g = btn > 3000
    # the session's top bar: a strip across the top (28 px at 1080p) with white icons and the clock on it; a window may cover the
    # wallpaper (the first-boot Welcome or another app), so the bar is the evidence, not the wallpaper
    strip = im.crop((0, 2, w, max(h // 40, 8))).convert("L")
    icons = sum(1 for v in strip.getdata() if v > 110)
    return ((not ok_g) and icons >= 150), f"login_button_px={btn} bar_icon_px={icons}"


def encrypted_swap_output(output):
    """Serial terminals may start stdout with CR after disabling bracketed paste."""
    return "CRYPT-PLAIN-sankasi-swap" in re.split(r"[\r\n]", output)


def boot_installed(a):
    vm = Vm(a.out, "installed", a.disk, tcg=a.tcg)
    result = {"phase": "boot-installed", "ok": False}
    patterns = a.wait_for or [r"SANKASI_BOOT: compositor ready", r"SANKASI_GREETER_READY", r"SC4 first_frame"]
    try:
        end = time.time() + a.boot_timeout
        found = None
        bad = re.compile(r"(Kernel panic|emergency mode|You are in emergency|Failed to mount /|grub>|No bootable|Boot Failed)")
        next_shot = time.time() + 20
        evidence = ""
        unlocked = not getattr(a, "unlock", None)
        t_boot = time.time()
        next_probe = t_boot + 8
        boot_status_captured = False
        while time.time() < end and not found:
            vm.pump(0.5)
            if not unlocked:
                card_up = False
                if getattr(a, "unlock_keyboard", False) and time.time() >= next_probe:
                    # the graphical (Plymouth) password card: probe the screen for it (a16's judge: prompt text, no bullets yet)
                    next_probe = time.time() + 4
                    probe = vm.screendump("unlock-probe")
                    try:
                        sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
                        import boot_shots
                        card_up = bool(probe) and not boot_shots.check_card(probe, 0)
                    except Exception:
                        card_up = False
                prompt_on_serial = re.search(r"(?i)(please unlock disk|enter passphrase for|unlock disk)", vm.buf)
                if card_up or (prompt_on_serial and not getattr(a, "unlock_keyboard", False)) or \
                        (prompt_on_serial and getattr(a, "unlock_keyboard", False) and time.time() - t_boot > 90):
                    result["unlock_prompt_observed"] = "plymouth" if card_up else "serial"
                    time.sleep(1)
                    vm.screendump("unlock-card")
                    if card_up or getattr(a, "unlock_keyboard", False):
                        # the Plymouth card takes the keyboard: capture it, the typed bullets, then unlock
                        vm.type_text(a.unlock)
                        time.sleep(1)
                        vm.screendump("unlock-typed")
                        vm.type_text("\n")
                        time.sleep(4)
                        vm.screendump("unlock-done")
                        result["unlock"] = "keyboard at the Plymouth card" if card_up else "keyboard (no card seen: text prompt)"
                    else:
                        vm.send(a.unlock + "\n")
                        result["unlock"] = "serial console prompt"
                    unlocked = True
            if a.unlock and unlocked and not boot_status_captured and time.time() - t_boot > 60:
                vm.key("esc")  # reveal service failures hidden by the retained Plymouth frame
                time.sleep(1)
                vm.screendump("boot-status")
                boot_status_captured = True
            for p in patterns:
                if not a.unlock and re.search(p, vm.buf):
                    found = p
                    break
            b = bad.search(vm.buf)
            if b:
                result["reason"] = f"boot problem on the console: {b.group(1)}"
                vm.screendump("boot-problem")
                return result
            if time.time() >= next_shot and not found:
                png = vm.screendump("booting")
                # the greetd + greeter reached the screen: the graphical greeter is up (the compositor writes its markers to a
                # journal that is not on the serial console, so the picture is the evidence)
                if png and ("greetd" in vm.buf or time.time() - t_boot > 40):
                    ok, why = greeter_visible(png)
                    evidence = why
                    if ok:
                        found = "greeter on screen (" + why + ")"
                next_shot = time.time() + 15
            if vm.proc.poll() is not None:
                result["reason"] = "qemu exited"
                return result
        vm.screendump("final")
        if a.unlock and not (unlocked and result.get("unlock_prompt_observed")):
            result["reason"] = "encrypted boot did not show an unlock prompt before reaching the greeter"
            return result
        if found and a.login:
            vm.screendump("greeter")
            time.sleep(2)
            vm.click(0.5, 0.545)  # the greeter's password field
            vm.type_text(a.password)
            vm.screendump("password-typed")
            vm.type_text("\n")
            time.sleep(4)
            vm.click(0.5, 0.598)  # the "Log In" button, in case Enter alone did not submit
            end2 = time.time() + a.session_timeout
            ok2 = False
            last = ""
            while time.time() < end2 and not ok2:
                time.sleep(5)
                vm.pump(0.5)
                png = vm.screendump("after-login")
                if png:
                    ok2, last = session_visible(png)
            result["login"] = {"ok": ok2, "detail": last, "login_s": round(time.time() - vm.t0, 1)}
            if ok2 and getattr(a, "welcome_shots", 0):
                # the first-boot Welcome flow, one screendump per step (Enter moves on)
                time.sleep(6)
                for n in range(a.welcome_shots):
                    vm.screendump("welcome-%02d" % (n + 1))
                    vm.key("ret")
                    time.sleep(2.5)
                vm.screendump("welcome-last")
            vm.screendump("session")
            if not ok2:
                result["reason"] = f"logged in at the greeter but the session did not come up ({last})"
                # diagnostics for the evidence: log in on the serial console and read the greeter's and the compositor's journal
                try:
                    vm.send("\n")
                    vm.pump(2)
                    vm.send("sankasi\n")
                    vm.pump(3)
                    vm.send(a.password + "\n")
                    vm.pump(6)
                    vm.send("echo %s | sudo -S -v\n" % a.password)
                    vm.pump(2)
                    # what runs in the session and what the session scripts logged (the evidence for a session that did not come up)
                    for c in ("cat ~/.local/state/sankasi/welcome.log | cut -c1-200",
                              "grep -ai 'trust\\|layer' ~/.local/state/sankasi/session.log | tail -8 | cut -c1-220",
                              "tail -4 ~/.local/state/sankasi/top-bar.log | cut -c1-200; cat /usr/share/sankasi/trusted-shell-clients | tail -4; ls -l /usr/bin/sankasi-notifications /usr/bin/sankasi-top-bar | cut -c1-80"):
                        vm.send(c + "\n")
                        vm.pump(5)
                    vm.send("echo DIAG_DONE\n")
                    vm.expect(r"DIAG_DONE\r?\n", 20)
                except Exception as e:  # noqa
                    result["diag_error"] = str(e)
                return result
        if not found:
            result["reason"] = f"none of {patterns} on the serial console and no greeter on the screen ({evidence}) in {a.boot_timeout} s"
            return result
        if a.check_encrypted_swap:
            # Read the running guest's swap device, rather than trusting fstab alone.
            vm.send("\n")
            vm.pump(2)
            vm.send(a.username + "\n")
            if not vm.expect(r"(?:[Pp]assword|Passwort):", 15):
                result["reason"] = "no serial login prompt for encrypted swap verification"
                return result
            vm.send(a.password + "\n")
            vm.pump(4)
            swap_mark = len(vm.buf)
            vm.send("for swap in $(awk 'NR>1 {print $1}' /proc/swaps); do d=/sys/class/block/$(basename \"$(readlink -f $swap)\"); [ \"$(cat $d/dm/name 2>/dev/null)\" = sankasi-swap ] && cat $d/dm/uuid; done; echo SWAP_CHECK_$((6*7))\n")
            if not vm.expect(r"SWAP_CHECK_42", 20) or not encrypted_swap_output(vm.buf[swap_mark:]):
                result["reason"] = "running swap is not the encrypted dm-crypt mapping"
                return result
            result["encrypted_swap_active"] = True
        result["marker"] = found
        result["boot_s"] = round(time.time() - vm.t0, 1)
        time.sleep(3)
        vm.pump(1)
        vm.screendump("session")
        result["ok"] = True
        return result
    finally:
        result["serial_log"] = os.path.join(a.out, "serial-installed.log")
        vm.kill()


def main():
    ap = argparse.ArgumentParser()
    sub = ap.add_subparsers(dest="cmd", required=True)
    for name in ("live-install", "boot-installed", "live-gui", "live-gui-install"):
        p = sub.add_parser(name)
        p.add_argument("--iso")
        p.add_argument("--disk", required=True)
        p.add_argument("--share")
        p.add_argument("--out", required=True)
        p.add_argument("--tcg", action="store_true")
        p.add_argument("--boot-timeout", type=int, default=300)
        p.add_argument("--install-timeout", type=int, default=1500)
        p.add_argument("--mode", default="erase", choices=["erase", "encrypt", "alongside", "manual"])
        p.add_argument("--unlock-keyboard", action="store_true", help="type the passphrase on the keyboard (the Plymouth card) and capture the card, the bullets and the result")
        p.add_argument("--unlock", default=None, help="the disk passphrase typed at the boot unlock prompt")
        p.add_argument("--kernel-args", default="console=ttyS0,115200n8 systemd.show_status=1 systemd.journald.forward_to_console=1 loglevel=5")
        p.add_argument("--inject-compositor", action="store_true", help="harness-only: replace /usr/bin/sankasi-compositor on the installed disk with the share's sankasi-compositor")
        p.add_argument("--wait-for", action="append")
        p.add_argument("--encrypt", action="store_true", help="live-gui-install: tick the encryption box and type a passphrase")
        p.add_argument("--luks", default="correct-horse-battery")
        p.add_argument("--keys", default="", help="live-gui: keys to press, one screendump after each (comma list of qcodes)")
        p.add_argument("--login", action="store_true", help="type the password at the greeter and wait for the user session")
        p.add_argument("--password", default="sankasi-test")
        p.add_argument("--username", default="sankasi")
        p.add_argument("--check-encrypted-swap", action="store_true")
        p.add_argument("--welcome-shots", type=int, default=0, help="after the login, press Enter this many times through the Welcome flow with a screendump each")
        p.add_argument("--session-timeout", type=int, default=120)
    a = ap.parse_args()
    res = {"live-install": live_install, "boot-installed": boot_installed, "live-gui": live_gui, "live-gui-install": live_gui_install}[a.cmd](a)
    print(json.dumps(res))
    sys.exit(0 if res.get("ok") else 1)


if __name__ == "__main__":
    main()
