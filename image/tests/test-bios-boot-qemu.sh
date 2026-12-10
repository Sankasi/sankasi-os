#!/usr/bin/env bash
# image/tests/test-bios-boot-qemu.sh — BL5020: verify the hybrid ISO boots under
# legacy BIOS firmware (SeaBIOS), not just UEFI.
#
# Boots the Sankasi OS hybrid ISO in QEMU with the default SeaBIOS firmware
# (no OVMF pflash) and checks that the boot chain reaches the compositor's
# serial marker. This exercises the isohybrid MBR / El Torito BIOS path
# produced by grub-mkrescue. Never touches real disks.
#
# Prerequisites: qemu-system-x86_64 (SeaBIOS ships with it)
# Usage: ./image/tests/test-bios-boot-qemu.sh [--iso PATH] [--timeout SECS]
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

echo "==> BIOS (SeaBIOS) QEMU Boot Test (hybrid ISO, BL5020)"
echo "    ISO: ${ISO_PATH}"
echo "    Timeout: ${BOOT_TIMEOUT}s"

if ! command -v qemu-system-x86_64 &>/dev/null; then
    echo "SKIP: qemu-system-x86_64 not found"
    exit 0
fi

if [[ ! -f "${ISO_PATH}" ]]; then
    echo "SKIP: hybrid ISO not found at ${ISO_PATH}"
    echo "      Run image/build-live.sh --iso first."
    exit 0
fi

WORK_DIR=$(mktemp -d /tmp/sankasi-bios-test.XXXXXX)
trap 'rm -rf "${WORK_DIR}"' EXIT

SERIAL_LOG="${WORK_DIR}/serial.log"

echo "    Firmware: SeaBIOS (QEMU default — no OVMF pflash)"
echo "    Serial log: ${SERIAL_LOG}"
echo ""
echo "==> Booting ISO under SeaBIOS..."

# No -drive if=pflash: QEMU falls back to its built-in SeaBIOS, which reads
# the ISO's El Torito BIOS catalog / isohybrid MBR. A UEFI-only ISO shows the
# SeaBIOS "No bootable device" screen and the marker never appears.
timeout "${BOOT_TIMEOUT}" qemu-system-x86_64 \
    -drive file="${ISO_PATH}",format=raw,media=cdrom,readonly=on \
    -m 2G -nographic -serial file:"${SERIAL_LOG}" \
    -no-reboot -display none \
    -device virtio-rng-pci \
    2>/dev/null || true

if grep -q "${COMPOSITOR_MARKER}" "${SERIAL_LOG}"; then
    echo ""
    echo "PASS: BIOS boot test succeeded (BL5020)"
    echo "      Hybrid ISO booted under SeaBIOS; compositor reached: '${COMPOSITOR_MARKER}'"
    exit 0
else
    echo ""
    echo "FAIL: BIOS boot test failed (BL5020)"
    echo "      Compositor marker '${COMPOSITOR_MARKER}' not found in serial log"
    echo "      Last 30 lines of serial output:"
    tail -30 "${SERIAL_LOG}" >&2
    exit 1
fi
