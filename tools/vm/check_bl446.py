#!/usr/bin/env python3
"""BL446: real GUI input and disk-review evidence in a disposable QEMU guest.

Build the installer through wscargo ws2 first; this tool never invokes Cargo.
Stops at confirmation, never starts installation, and checks the partition table
is unchanged. All files and the only writable disk live in a new output folder.
"""
import argparse
import hashlib
import json
import re
import shlex
import shutil
import subprocess
import time
import uuid
from pathlib import Path

from PIL import Image, ImageChops
from qemu_drive import SCREEN, Vm

MODEL = "BL446-Review"
SIZE = 16 << 30


def guest_json(vm, command):
    token = uuid.uuid4().hex
    start, end = "BL446_BEGIN_" + token, "BL446_END_" + token
    vm.send("printf '\\n%s\\n' " + shlex.quote(start) + "; " + command
            + "; printf '\\n%s\\n' " + shlex.quote(end) + "\n")
    if not vm.expect(r"(?m)^" + end + r"\r?$", 30):
        raise RuntimeError("guest did not answer " + command[:60])
    matches = re.findall(r"\r?\n" + start + r"\r?\n(.*?)\r?\n" + end, vm.buf, re.DOTALL)
    if not matches:
        raise RuntimeError("missing framed guest report")
    return json.loads(matches[-1].strip())


def disk_report(vm):
    code = '''import hashlib,json,pathlib,subprocess
p=pathlib.Path('/sys/block/sda')
print(json.dumps(dict(model=(p/'device/model').read_text().strip(),
 size=int((p/'size').read_text())*512,
 partitions=sorted('/dev/'+x.name for x in p.iterdir() if (x/'partition').exists()),
 table_sha256=hashlib.sha256(subprocess.check_output(['sfdisk','--dump','/dev/sda'])).hexdigest())))'''
    return guest_json(vm, "python3 -c " + shlex.quote(code))


def wait_report(vm, predicate, timeout=40):
    deadline = time.monotonic() + timeout
    last = None
    while time.monotonic() < deadline:
        try:
            last = guest_json(vm, "cat /tmp/installer-hits.json")
            if predicate(last):
                return last
        except json.JSONDecodeError:
            pass  # the painter may be replacing the evidence file
        vm.pump(.25)
    raise RuntimeError("installer state did not arrive; last report: " + str(last))


def hit(report, name):
    return next(h for h in report["hits"] if h["hit"] == name)


def validate_review(report, disk):
    """Require the actual disk details in labels sent to the confirmation painter."""
    labels = report.get("labels", [])
    target = next((label for label in labels if label.startswith("Target: ")), "")
    expected = f"Target: /dev/sda {disk['model']} 16 GB"
    if " ".join(target.split()) != " ".join(expected.split()):
        raise RuntimeError("confirmation did not draw the enumerated model, size and device")
    existing = next((label for label in labels if label.startswith("Existing partitions: ")), "")
    shown = re.findall(r"/dev/[^,\s]+", existing)
    if not disk["partitions"] or sorted(shown) != sorted(disk["partitions"]):
        raise RuntimeError("confirmation omitted existing partition paths")


def run(args):
    out = Path(args.out).resolve()
    out.mkdir()  # refuse to reuse or clean someone else's fixture
    share = out / "share"
    share.mkdir()
    shutil.copy2(args.installer, share / "sankasi-installer")
    shutil.copy2(Path(__file__).with_name("live-gui.sh"), share / "live-gui.sh")
    disk = out / "disk.qcow2"
    subprocess.run(["qemu-img", "create", "-f", "qcow2", str(disk), "16G"], check=True, capture_output=True)
    result = {"ok": False, "installer_sha256": hashlib.sha256(Path(args.installer).read_bytes()).hexdigest()}
    vm = None
    try:
        vm = Vm(str(out), "bl446", str(disk), iso=str(Path(args.iso).resolve()),
                share=str(share), tcg=args.tcg, disk_model=MODEL)
        if not vm.expect(r"(?m)^(root@\S+[:~# ]+|.*login: )", 300):
            raise RuntimeError("no live guest shell")
        vm.send("\n")
        vm.pump(1)
        vm.send("mkdir -p /mnt/host; modprobe 9pnet_virtio; mount -t 9p -o trans=virtio,version=9p2000.L host /mnt/host; echo HOST_$((6*7))\n")
        if not vm.expect("HOST_42", 30):
            raise RuntimeError("guest share not mounted")
        # This is the only partition write: a newly created VM-only test disk,
        # checked by model AND size before preparing its two existing partitions.
        prep = "test $(tr -d ' ' </sys/block/sda/device/model) = " + MODEL
        prep += " && test $(cat /sys/block/sda/size) = 33554432"
        prep += " && sgdisk --clear --new=1:2048:+256M --new=2:0:+512M /dev/sda && udevadm settle && echo PREP_$((6*7))"
        vm.send(prep + "\n")
        if not vm.expect("PREP_42", 30):
            raise RuntimeError("could not prepare disposable disk")
        before = disk_report(vm)
        if before["model"] != MODEL or before["size"] != SIZE or before["partitions"] != ["/dev/sda1", "/dev/sda2"]:
            raise RuntimeError("incorrect real guest disk fixture: " + str(before))
        result["disk_before"] = before
        vm.send("bash /mnt/host/live-gui.sh\n")  # dry-run; no install transaction
        if not vm.expect("GUI_STARTED_42", 180):
            raise RuntimeError("installer GUI failed to start")
        report = wait_report(vm, lambda h: h["step"] == "Welcome")
        vm.move(.5, .5)
        vm.move(.5, .52)
        report = wait_report(vm, lambda h: h["step"] == "Welcome")
        origin = [round(SCREEN[0] * .5 - report["pointer"][0]), round(SCREEN[1] * .52 - report["pointer"][1])]
        result["window_origin"] = origin

        def click(name, current):
            control = hit(current, name)
            vm.click((origin[0] + control["x"] + control["w"] / 2) / SCREEN[0],
                     (origin[1] + control["y"] + control["h"] / 2) / SCREEN[1])

        click("Language(0)", report)
        report = wait_report(vm, lambda h: "Language: English (US)" in h.get("labels", []))
        initial = vm.screendump("welcome-before-keyboard")
        keyboard = hit(report, 'Keyboard("gb")')
        click('Keyboard("gb")', report)
        report = wait_report(vm, lambda h: "Keyboard layout: English (UK) (gb)" in h.get("labels", []))
        if "Language: English (US)" not in report["labels"]:
            raise RuntimeError("keyboard selection changed the language")
        changed = vm.screendump("welcome-independent-keyboard")
        y = origin[1] + keyboard["y"]
        region = (origin[0], y-26, origin[0]+900, y-2)
        a, b = Image.open(initial).convert("RGB").crop(region), Image.open(changed).convert("RGB").crop(region)
        raw = ImageChops.difference(a, b).tobytes()
        count = sum(raw[i:i+3] != bytes(3) for i in range(0, len(raw), 3))
        if count <= 20:
            raise RuntimeError("keyboard label did not change on the actual display")
        result["keyboard_label_changed_pixels"] = count
        result["welcome"] = report
        click("Next", report)
        report = wait_report(vm, lambda h: h["step"] == "DiskSelect")
        click("Disk(0)", report)
        report = wait_report(vm, lambda h: h["step"] == "DiskSelect")
        click("Next", report)
        report = wait_report(vm, lambda h: h["step"] == "PartitionMode")
        click("Mode(0)", report)
        click("Next", report)
        report = wait_report(vm, lambda h: h["step"] == "ConfirmErase")
        validate_review(report, before)
        vm.screendump("confirmation-disk-model-size-partitions")
        click("Next", report)
        vm.pump(1)
        report = wait_report(vm, lambda h: h["step"] == "ConfirmErase")
        click("Focus(0)", report)
        vm.type_text("ERASE")
        report = wait_report(vm, lambda h: "Confirmed. Erase and install is ready." in h.get("labels", []))
        validate_review(report, before)
        result["confirmation"] = report
        vm.screendump("confirmation-typed-ready-not-installed")
        result["disk_after"] = disk_report(vm)
        if result["disk_after"] != before:
            raise RuntimeError("disk changed while only reviewing confirmation")
        result["ok"] = True
    except Exception as error:
        result["reason"] = str(error)
        if vm:
            vm.send("tail -80 /tmp/installer.log\n")
            vm.pump(1)
            vm.screendump("failure")
    finally:
        if vm:
            vm.kill()
        (out / "result.json").write_text(json.dumps(result, indent=2) + "\n")
    print(("PASS" if result["ok"] else "FAIL") + " BL446 " + str(out))
    return 0 if result["ok"] else 1


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--installer", required=True, help="binary built via the WS2 wrapper")
    parser.add_argument("--iso", default="/srv/sankasi/vm/sankasi-live.iso")
    parser.add_argument("--out", required=True, help="new, unique evidence directory")
    parser.add_argument("--tcg", action="store_true")
    raise SystemExit(run(parser.parse_args()))
