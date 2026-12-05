#!/usr/bin/env python3
"""BL408: install an image, publish a desktop update, and install it in the Store.

Uses only a newly created qcow2 disk, an isolated signed repository, and QEMU
keyboard/pointer input. No commands are sent to PC3. The real desktop archive is
repacked with a newer version; its payload and maintainer scripts are preserved.
All logs, screenshots and result.json remain in --out, including on failure.

Build the installer through the coordinator's WS1 cargo wrapper first, then:
  python3 -B tools/vm/as5_update.py --iso LIVE.iso --desktop-deb DESKTOP.deb \
      --installer /path/to/sankasi-installer --out /new/evidence/directory
"""
import argparse
import base64
import functools
import http.server
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import threading
import time
import uuid

from qemu_drive import Vm

ROOT = Path(__file__).resolve().parents[2]


def run(args, **kwargs):
    return subprocess.run(list(map(str, args)), check=True, **kwargs)


def field(deb, name):
    return subprocess.check_output(["dpkg-deb", "--field", str(deb), name], text=True).strip()


def prepare_repository(out, desktop):
    """Use the production publisher with test paths and a fresh signing key."""
    if field(desktop, "Package") != "sankasi-desktop":
        raise ValueError("--desktop-deb must be a real sankasi-desktop archive")
    run(["bash", ROOT / "image/tests/test-store-update-deps.sh", desktop])
    share = out / "share"
    share.mkdir()
    baseline = field(desktop, "Version")
    epoch = int(baseline.split(":", 1)[0]) if ":" in baseline else 0
    candidate = f"{epoch + 1}:0.1.0+bl408.1"
    run(["dpkg", "--compare-versions", candidate, "gt", baseline])
    shutil.copyfile(desktop, share / "baseline.deb")
    unpacked = out / "updated-desktop"
    run(["dpkg-deb", "--raw-extract", desktop, unpacked])
    control = unpacked / "DEBIAN/control"
    text, count = re.subn(r"(?m)^Version:.*$", "Version: " + candidate, control.read_text())
    if count != 1:
        raise ValueError("archive must contain exactly one Version field")
    control.write_text(text)
    updated = share / "updated.deb"
    run(["dpkg-deb", "--root-owner-group", "--build", unpacked, updated])
    keys = out / "signing-key"
    keys.mkdir(mode=0o700)
    env = dict(os.environ, GNUPGHOME=str(keys))
    run(["gpg", "--batch", "--pinentry-mode", "loopback", "--passphrase", "", "--quick-generate-key",
         "Sankasi BL408 disposable test <bl408@example.invalid>", "ed25519", "sign", "0"], env=env)
    with (share / "repo-key.gpg").open("wb") as public:
        run(["gpg", "--batch", "--export"], env=env, stdout=public)
    repo = out / "repository"
    (repo / "dists/unstable").mkdir(parents=True)
    env.update(SANKASI_APT_DIR=str(repo), SANKASI_APT_KEY_DIR=str(keys))

    def publish(archive, label):
        with (out / f"publish-{label}.log").open("w") as log:
            run(["bash", ROOT / "image/publish-apt.sh", archive], env=env, stdout=log, stderr=subprocess.STDOUT)
        run(["gpg", "--batch", "--verify", repo / "dists/unstable/InRelease"], env=env)

    publish(share / "baseline.deb", "baseline")
    return share, repo, baseline, candidate, publish


def mount_share(vm, timeout):
    ready = vm.expect(r"root@[^\r\n]*#|Kernel panic[^\r\n]*", timeout, shot_every=60, shot_name="boot")
    if not ready or "Kernel panic" in ready.group():
        raise RuntimeError("guest did not reach a live serial root shell")
    vm.send("mkdir -p /mnt/host; modprobe 9pnet_virtio; mount -t 9p -o trans=virtio,version=9p2000.L host /mnt/host && echo BL408_MOUNT_$((6*7))\n")
    if not vm.expect(r"BL408_MOUNT_42", 30):
        raise RuntimeError("guest could not mount its read-only test share")


def guest_phase(vm, phase, timeout):
    vm.send(f"bash /mnt/host/as5-guest.sh {phase}\n")
    match = vm.expect(rf"BL408_RESULT phase={phase} rc=(\d+)", timeout, shot_every=120, shot_name=phase)
    if not match or match.group(1) != "0":
        raise RuntimeError(f"guest phase {phase} failed: {match.group(1) if match else 'timeout'}")


def wait_guest_clock(vm, published_at, timeout=30):
    """A just-signed index must not be in the guest verifier's future."""
    deadline = time.monotonic() + timeout
    last = None
    while time.monotonic() < deadline:
        token = uuid.uuid4().hex
        vm.send(f"date +BL408_CLOCK_{token}_%s\n")
        match = vm.expect(rf"BL408_CLOCK_{token}_(\d+)", 10)
        if match:
            last = int(match.group(1))
            if last > published_at:
                return last
        vm.pump(1)
    raise RuntimeError(f"guest clock {last} has not passed repository signing time {published_at}")


def probe(vm):
    token = uuid.uuid4().hex
    vm.send(f"python3 /mnt/host/as5_probe.py {token}\n")
    # A serial read can end halfway through a valid base64 prefix. Do not parse
    # it until the guest's explicit frame terminator has arrived.
    match = vm.expect(rf"BL408_PROBE_{token}=([A-Za-z0-9+/=]+):END", 15)
    if not match:
        raise RuntimeError("guest evidence probe did not answer")
    return json.loads(base64.b64decode(match.group(1)))


def wait_probe(vm, predicate, timeout, out, label):
    deadline = time.monotonic() + timeout
    last = {}
    while time.monotonic() < deadline:
        if vm.proc.poll() is not None:
            raise RuntimeError("QEMU exited while waiting for " + label)
        last = probe(vm)
        (out / f"probe-{label}.json").write_text(json.dumps(last, indent=2))
        if predicate(last):
            return last
        vm.pump(1)
    raise RuntimeError("timed out waiting for " + label + "; see probe-" + label + ".json")


def store_window(evidence):
    return next((w for w in evidence["windows"] if w.get("app_id") == "sankasi-store" and w.get("kind") != "popup"), None)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--iso", type=Path, required=True)
    parser.add_argument("--desktop-deb", type=Path, required=True)
    parser.add_argument("--installer", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--tcg", action="store_true")
    parser.add_argument("--boot-timeout", type=int, default=240)
    parser.add_argument("--install-timeout", type=int, default=1200)
    parser.add_argument("--update-timeout", type=int, default=600)
    args = parser.parse_args()
    for path in (args.iso, args.desktop_deb, args.installer):
        if not path.is_file():
            parser.error("missing regular input file: " + str(path))
    out = args.out.resolve()
    out.mkdir(parents=True, exist_ok=True)
    if any(out.iterdir()):
        parser.error("--out must be a new or empty directory; evidence is never deleted")
    result = {"row": "BL408", "ok": False, "iso": str(args.iso.resolve()), "desktop_deb": str(args.desktop_deb.resolve())}
    vm = server = None
    try:
        share, repo, baseline, candidate, publish = prepare_repository(out, args.desktop_deb.resolve())
        result.update(baseline_version=baseline, candidate_version=candidate)
        for name in ("as5-guest.sh", "as5_probe.py"):
            shutil.copyfile(Path(__file__).with_name(name), share / name)
        shutil.copyfile(args.installer, share / "sankasi-installer")
        (share / "sankasi-installer").chmod(0o755)
        (share / "BL408_TEST_VM_ONLY").write_text("disposable QEMU fixture\n")
        password = "sankasi-test"
        password_hash = subprocess.check_output(["openssl", "passwd", "-6", password], text=True)
        (share / "password-hash").write_text(password_hash)
        handler = functools.partial(http.server.SimpleHTTPRequestHandler, directory=str(repo))
        server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), handler)
        threading.Thread(target=server.serve_forever, daemon=True).start()
        config = {"baseline_version": baseline, "candidate_version": candidate,
                  "repo_url": f"http://10.0.2.2:{server.server_port}"}
        (share / "config.json").write_text(json.dumps(config))
        disk = out / "installed.qcow2"
        run(["qemu-img", "create", "-f", "qcow2", disk, "20G"])
        print("BL408: installing onto fresh qcow2", flush=True)
        vm = Vm(str(out), "live-install", str(disk), iso=str(args.iso.resolve()), share=str(share), tcg=args.tcg)
        mount_share(vm, args.boot_timeout)
        guest_phase(vm, "install", args.install_timeout)
        result["installed_image"] = True
        vm.screendump("installed-image")
        vm.kill()
        vm = None
        print("BL408: booting installed disk without the ISO", flush=True)
        vm = Vm(str(out), "installed-update", str(disk), share=str(share), tcg=args.tcg)
        mount_share(vm, args.boot_timeout)
        guest_phase(vm, "prepare", 600)
        print("BL408: publishing newer real desktop archive", flush=True)
        publish(share / "updated.deb", "update")
        result["published_at"] = int(time.time())
        result["guest_verification_time"] = wait_guest_clock(vm, result["published_at"])
        guest_phase(vm, "refresh", 180)
        guest_phase(vm, "store", 200)
        evidence = wait_probe(vm, lambda e: store_window(e), 60, out, "window")
        bounds = store_window(evidence)["bounds"]
        # Focus/calibrate through an ordinary blank-area click. The Store emits
        # its first control trace after event processing, not its initial frame.
        x, y = bounds["x"] + bounds["w"] - 40, bounds["y"] + bounds["h"] - 80
        vm.click(x / 1920, y / 1080)
        evidence = wait_probe(vm, lambda e: e.get("click") is not None and e["update_all"] and
                              f"sankasi-desktop={candidate}" in e["updates"], 180, out, "listed")
        if evidence["version"] != baseline:
            raise RuntimeError("the candidate was installed before the Store's Update all action")
        result["version_before_click"] = evidence["version"]
        result["listed"] = evidence["updates"]
        result["before_screenshot"] = vm.screendump("store-lists-update")
        origin = (x - evidence["click"][0], y - evidence["click"][1])
        bx, by, bw, bh = evidence["update_all"]
        vm.click((origin[0] + bx + bw / 2) / 1920, (origin[1] + by + bh / 2) / 1080)
        evidence = wait_probe(vm, lambda e: bool(e["done"]), args.update_timeout, out, "updated")
        if not evidence["done"].strip().endswith("Ok(())") or evidence["progress"] < 1 or evidence["version"] != candidate:
            raise RuntimeError("Update all did not complete with progress and the exact new installed version")
        result.update(ok=True, installed_version=evidence["version"], progress_events=evidence["progress"], transaction=evidence["done"])
        result["after_screenshot"] = vm.screendump("store-update-installed")
    except Exception as error:
        result["reason"] = str(error)
        if vm:
            result["failure_screenshot"] = vm.screendump("failed")
        print("FAIL BL408 " + str(error), flush=True)
    finally:
        if vm:
            vm.kill()
        if server:
            server.shutdown()
            server.server_close()
        (out / "result.json").write_text(json.dumps(result, indent=2) + "\n")
    if result["ok"]:
        print(f"PASS BL408 {baseline} -> {candidate}; real Store Update all, {result['progress_events']} progress events; {out / 'result.json'}")
    return 0 if result["ok"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
