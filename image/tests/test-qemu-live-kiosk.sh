#!/usr/bin/env bash
# image/tests/test-qemu-live-kiosk.sh: BL4318 / BL4322 end-to-end check of the LIVE image: it boots in QEMU (OVMF, a blank qcow2 as the target) and, with no input at all,
# starts the installer as the whole session: the serial console shows "sankasi-installer-session: installer started (uid 0)" and never the greeter. Never touches real disks.
# Usage: test-qemu-live-kiosk.sh [--img PATH] [--timeout SECS]   (image: $SANKASI_LIVE_IMG or ./sankasi-os-live.img; needs qemu-system-x86_64 and OVMF)
# NOT run in the session that wrote it (no rebuilt image yet): run it on the build host after build-live.sh, before a stick goes to a real machine.
set -u
REPO_ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
IMG="${SANKASI_LIVE_IMG:-${REPO_ROOT}/sankasi-os-live.img}"; TIMEOUT=240
while [ $# -gt 0 ]; do case "$1" in --img) IMG="$2"; shift 2 ;; --timeout) TIMEOUT="$2"; shift 2 ;; *) echo "unknown option $1" >&2; exit 2 ;; esac; done
[ -f "$IMG" ] || { echo "SKIP: no live image at $IMG (build one with image/build-live.sh)"; exit 3; }
command -v qemu-system-x86_64 >/dev/null || { echo "SKIP: qemu-system-x86_64 not installed"; exit 3; }
OVMF=""; for f in /usr/share/OVMF/OVMF_CODE_4M.fd /usr/share/OVMF/OVMF_CODE.fd /usr/share/edk2/ovmf/OVMF_CODE.fd; do [ -f "$f" ] && OVMF="$f" && break; done
[ -n "$OVMF" ] || { echo "SKIP: no OVMF firmware"; exit 3; }
W=$(mktemp -d); trap 'kill "$(cat "$W/qemu.pid" 2>/dev/null)" 2>/dev/null; rm -rf "$W"' EXIT
qemu-img create -f qcow2 "$W/target.qcow2" 20G >/dev/null
KVM=""; [ -w /dev/kvm ] && KVM="-enable-kvm -cpu host"
qemu-system-x86_64 $KVM -m 4096 -smp 2 -machine q35 -display none -serial file:"$W/serial.log" -pidfile "$W/qemu.pid" -daemonize \
    -drive if=pflash,format=raw,readonly=on,file="$OVMF" -drive file="$IMG",format=raw,if=virtio,snapshot=on -drive file="$W/target.qcow2",format=qcow2,if=virtio \
    -device virtio-vga -device virtio-keyboard-pci -device virtio-mouse-pci
echo "booted $IMG; waiting up to ${TIMEOUT}s for the installer session"
end=$((SECONDS + TIMEOUT))
while [ $SECONDS -lt $end ]; do
    if grep -q "sankasi-installer-session: installer started" "$W/serial.log" 2>/dev/null; then
        if grep -qE "SANKASI_GREETER_READY|sankasi-greeter" "$W/serial.log"; then echo "FAIL: the greeter started on the live image"; exit 1; fi
        grep -q "uid 0" "$W/serial.log" || { echo "FAIL: the installer did not start as root"; exit 1; }
        echo "PASS: the live image started the installer as root with no input and no greeter"; exit 0
    fi
    sleep 3
done
echo "FAIL: no installer session within ${TIMEOUT}s; serial tail:"; tail -30 "$W/serial.log" 2>/dev/null; exit 1
