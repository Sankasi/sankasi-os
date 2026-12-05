#!/usr/bin/env bash
# image/tests/test-usb-boot-qemu.sh — verify hybrid ISO boots via usb-storage in QEMU/OVMF.
#
# Attaches the Sankasi OS hybrid ISO as a usb-storage device (simulating a
# real USB stick on UEFI firmware) and checks that the compositor reaches
# its serial boot marker. Never touches real disks or USB devices.
#
# Prerequisites: qemu-system-x86_64, OVMF firmware
# Usage: ./image/tests/test-usb-boot-qemu.sh [--iso PATH] [--timeout SECS]
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
ISO_PATH="${SANKASI_LIVE_ISO:-${REPO_ROOT}/sankasi-os-live.iso}"
BOOT_TIMEOUT=180
COMPOSITOR_MARKER="SANKASI_BOOT: compositor ready"

while [[ $# -gt 0 ]]; do
    case "$1" in
        --iso) ISO_PATH="$2"; shift 2 ;;
        --timeout) BOOT_TIMEOUT="$2"; shift 2 ;;
        *) echo "Unknown option: $1"; exit 1 ;;
    esac
done

echo "==> USB-Storage QEMU Boot Test (hybrid ISO)"
echo "    ISO: ${ISO_PATH}"
echo "    Timeout: ${BOOT_TIMEOUT}s"

# Verify prerequisites
if ! command -v qemu-system-x86_64 &>/dev/null; then
    echo "SKIP: qemu-system-x86_64 not found"
    exit 0
fi

OVMF_CODE=""
for f in /usr/share/OVMF/OVMF_CODE_4M.fd /usr/share/OVMF/OVMF_CODE.fd \
         /usr/share/edk2/ovmf/OVMF_CODE.fd; do
    if [ -f "$f" ]; then OVMF_CODE="$f"; break; fi
done
if [ -z "$OVMF_CODE" ]; then
    echo "SKIP: OVMF firmware not found (install ovmf)"
    exit 0
fi

if [[ ! -f "${ISO_PATH}" ]]; then
    echo "SKIP: hybrid ISO not found at ${ISO_PATH}"
    echo "      Run image/build-live.sh --iso first."
    exit 0
fi

WORK_DIR=$(mktemp -d /tmp/sankasi-usb-test.XXXXXX)
trap 'rm -rf "${WORK_DIR}"' EXIT

SERIAL_LOG="${WORK_DIR}/serial.log"

echo "    OVMF: ${OVMF_CODE}"
echo "    Serial log: ${SERIAL_LOG}"
echo ""
echo "==> Booting ISO as usb-storage device..."

# Boot with the ISO attached as a usb-storage drive (simulates real USB stick).
# The -device usb-storage,drive=usbstick makes QEMU present it as a USB mass
# storage device to the guest firmware, which is how real UEFI PCs see USB sticks.
timeout "${BOOT_TIMEOUT}" qemu-system-x86_64 \
    -drive if=pflash,format=raw,readonly=on,file="${OVMF_CODE}" \
    -drive id=usbstick,file="${ISO_PATH}",format=raw,if=none,readonly=on \
    -device usb-storage,drive=usbstick \
    -m 2G -nographic -serial file:"${SERIAL_LOG}" \
    -no-reboot -display none \
    -device virtio-rng-pci \
    2>/dev/null || true

# Check for compositor boot marker
if grep -q "${COMPOSITOR_MARKER}" "${SERIAL_LOG}"; then
    echo ""
    echo "PASS: USB-storage boot test succeeded"
    echo "      Hybrid ISO booted via usb-storage device in QEMU/OVMF"
    echo "      Compositor reached startup marker: '${COMPOSITOR_MARKER}'"
    exit 0
else
    echo ""
    echo "FAIL: USB-storage boot test failed"
    echo "      Compositor marker '${COMPOSITOR_MARKER}' not found in serial log"
    echo "      Last 30 lines of serial output:"
    tail -30 "${SERIAL_LOG}" >&2
    exit 1
fi