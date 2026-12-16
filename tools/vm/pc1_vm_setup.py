#!/usr/bin/env python3
"""tools/vm/pc1_vm_setup.py (BL5589): make the freshly installed Sankasi OS disk scriptable, from the live ISO.

Boots the live ISO with the installed disk attached (tools/vm/qemu_drive.py's Vm: OVMF, KVM, serial + QMP, a 9p share), mounts the installed
root and runs a setup script in a chroot on it: openssh-server, grim and python3-evdev (the screen tour's injector), the test ssh key,
passwordless sudo, _greetd in dialout (stock Debian leaves /dev/ttyS0 unwritable for the greeter), plus any --extra shell lines. Then it
powers the VM off. The script is passed on the 9p share and run from there: long lines typed on the serial console get garbled.
Run by `pc1-test-vm.sh base` only; the result is the base image every test VM is an overlay of.
Usage: pc1_vm_setup.py --iso ISO --disk D --out DIR --pubkey FILE [--extra 'shell line using $R']... [--user sankasi]
"""
import argparse
import os
import re
import sys
import tempfile
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import qemu_drive as q


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--disk", required=True)
    ap.add_argument("--out", required=True)
    ap.add_argument("--pubkey", required=True)
    ap.add_argument("--iso", required=True)
    ap.add_argument("--extra", action="append", default=[], help="a root shell line run after the standard steps; $R is the installed root")
    ap.add_argument("--user", default="sankasi")
    a = ap.parse_args()
    pub = open(a.pubkey).read().strip()
    share = tempfile.mkdtemp(prefix="pc1-vm-setup-")
    lines = [
        "set -u",
        "export R=/mnt/inst",
        "step() { n=$1; shift; if \"$@\"; then echo \"STEP_OK $n\"; else echo \"STEP_FAIL $n\"; exit 1; fi; }",
        "step mount sh -c 'mkdir -p $R && mount \"$(blkid -t PARTLABEL=sankasi-root -o device | head -1)\" $R && for d in dev proc sys; do mount --bind /$d $R/$d; done && cp /etc/resolv.conf $R/etc/resolv.conf'",
        "step apt-update chroot $R apt-get update -qq",
        "step packages chroot $R env DEBIAN_FRONTEND=noninteractive apt-get install -y -qq openssh-server grim python3-evdev python3-pil libnotify-bin",
        "step ssh-enable chroot $R systemctl enable ssh",
        # the home directory must belong to the user, or sshd's StrictModes refuses the key
        "export H=$R/home/%s" % a.user,
        "step key sh -c \"chown 1000:1000 $H && chmod 755 $H && install -d -m 700 -o 1000 -g 1000 $H/.ssh && echo '%s' > $H/.ssh/authorized_keys && chown 1000:1000 $H/.ssh/authorized_keys && chmod 600 $H/.ssh/authorized_keys\"" % pub,
        "step sudoers sh -c \"echo '%s ALL=(ALL) NOPASSWD:ALL' > $R/etc/sudoers.d/90-test-vm && chmod 440 $R/etc/sudoers.d/90-test-vm\"" % a.user,
        "step dialout chroot $R usermod -aG dialout _greetd",
        # BL5589: the tour locks and unlocks the session over ssh; logind answers "Interactive authentication required" to a remote caller, so the
        # test user may use logind (a throwaway VM). /etc/sankasi/test-vm makes sk-press give a chord's keys a longer gap on the slow CPU compositor.
        "mkdir -p $R/etc/polkit-1/rules.d $R/etc/sankasi",
        "cat > $R/etc/polkit-1/rules.d/50-sankasi-test-vm.rules <<'POLKIT'",
        "polkit.addRule(function(action, subject) {",
        "  if (action.id.indexOf(\"org.freedesktop.login1.\") == 0 && subject.user == \"%s\") { return polkit.Result.YES; }" % a.user,
        "});",
        "POLKIT",
        "touch $R/etc/sankasi/test-vm",
    ]
    for i, extra in enumerate(a.extra):
        lines.append("step extra%d sh -c %s" % (i, "'" + extra.replace("'", "'\\''") + "'"))
    lines += [
        "echo '--- checks'",
        "ls -ld $H $H/.ssh; cat $H/.ssh/authorized_keys | cut -c1-70; cat $R/etc/sankasi/autologin 2>/dev/null; grep -c initial_session $R/etc/greetd/*.toml",
        "sync; for d in sys proc dev; do umount $R/$d; done; umount $R",
        "echo SETUP_DONE_42",
    ]
    with open(os.path.join(share, "setup.sh"), "w") as f:
        f.write("\n".join(lines) + "\n")
    vm = q.Vm(a.out, "setup", a.disk, iso=a.iso, share=share, mem=4096, smp=3)
    ok = False
    try:
        # the live system boots to a root shell on the serial console
        if not vm.expect(r"(?m)^(root@\S+[:~# ]+|.*login: )", 240, shot_every=60, shot_name="setup-boot"):
            print("FAIL no live shell on the serial console", file=sys.stderr)
            vm.screendump("setup-noshell")
            return 1
        time.sleep(2)
        vm.send("\n")
        vm.pump(1)
        vm.send("mkdir -p /mnt/host && modprobe 9pnet_virtio 2>/dev/null; mount -t 9p -o trans=virtio,version=9p2000.L host /mnt/host && echo HOST_MOUNTED\n")
        if not vm.expect(r"HOST_MOUNTED", 60):
            print("FAIL no 9p share in the live system", file=sys.stderr)
            return 1
        mark = len(vm.buf)
        vm.send("bash /mnt/host/setup.sh 2>&1 | tail -40\n")
        if not vm.expect(r"SETUP_DONE_42|STEP_FAIL \w+", 1500):
            print("FAIL the setup script did not finish", file=sys.stderr)
            print(vm.buf[mark:][-2000:])
            return 1
        out = vm.buf[mark:]
        print(re.sub(r"\x1b\[[0-9;?]*[a-zA-Z]", "", out)[-2500:], flush=True)
        if "STEP_FAIL" in out or "SETUP_DONE_42" not in out:
            print("FAIL a setup step failed", file=sys.stderr)
            return 1
        ok = True
        return 0
    finally:
        if ok:
            vm.send("poweroff\n")
            try:
                vm.proc.wait(timeout=60)
            except Exception:
                pass
        vm.kill()


if __name__ == "__main__":
    sys.exit(main())
