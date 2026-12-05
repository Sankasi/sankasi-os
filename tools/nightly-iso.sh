#!/usr/bin/env bash
# tools/nightly-iso.sh — BL56: build a nightly hybrid ISO for Sankasi OS.
#
# Produces a bootable hybrid ISO (UEFI El Torito + BIOS MBR) into
# /srv/sankasi/release/iso/ with SHA256 checksum. Runs a QEMU/OVMF
# headless boot test that verifies the compositor starts by checking for
# the SANKASI_BOOT serial log marker.
#
# Prerequisites: xorriso, grub-mkrescue, mksquashfs, mmdebstrap, qemu-system-x86_64, OVMF
# Usage: sudo ./tools/nightly-iso.sh [--skip-test]
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
ISO_DIR="/srv/sankasi/release/iso"
BUILD_SCRIPT="$REPO_ROOT/image/build-live.sh"
SKIP_TEST=false

while [[ $# -gt 0 ]]; do
    case "$1" in
        --skip-test) SKIP_TEST=true; shift ;;
        *) echo "Unknown option: $1"; exit 1 ;;
    esac
done

if [ ! -x "$BUILD_SCRIPT" ]; then
    echo "FAIL: $BUILD_SCRIPT not found or not executable" >&2
    exit 1
fi

# Check prerequisites for hybrid ISO.
for cmd in xorriso grub-mkrescue mksquashfs mmdebstrap qemu-system-x86_64; do
    if ! command -v "$cmd" &>/dev/null; then
        echo "FAIL: $cmd not installed" >&2
        exit 1
    fi
done

mkdir -p "$ISO_DIR"

TIMESTAMP="$(TZ=UTC date +%Y%m%d%H%M)"
GIT_SHA="$(cd "$REPO_ROOT" && git rev-parse --short HEAD 2>/dev/null || echo unknown)"
ISO_NAME="sankasi-os-nightly-${TIMESTAMP}-g${GIT_SHA}.iso"
# build-live.sh appends .iso when --iso is passed, so we pass a .img base
# and let it produce the final .iso path. We track the real output separately.
IMG_BASE="${ISO_DIR}/sankasi-os-nightly-${TIMESTAMP}-g${GIT_SHA}.img"
ISO_PATH="${IMG_BASE%.img}.iso"

echo "==> BL56 Nightly ISO Build"
echo "    Output: ${ISO_PATH}"
echo "    Timestamp: ${TIMESTAMP} (UTC)"
echo "    Commit: ${GIT_SHA}"
echo ""

# Build the hybrid ISO via build-live.sh.
# SANKASI_LIVE_IMG must end in .img — build-live.sh converts it to .iso
# when --iso is passed. Using .iso here would produce .iso.iso.
export SANKASI_LIVE_IMG="$IMG_BASE"
TEST_FLAG=""
if [ "$SKIP_TEST" = true ]; then
    TEST_FLAG="--skip-test"
fi

bash "$BUILD_SCRIPT" --iso $TEST_FLAG

# Verify the ISO was produced.
if [ ! -s "$ISO_PATH" ]; then
    echo "FAIL: ISO not produced at $ISO_PATH" >&2
    exit 1
fi

# Ensure SHA256 checksum exists (build-live.sh generates it).
SHA_FILE="${ISO_PATH}.sha256"
if [ ! -f "$SHA_FILE" ]; then
    sha256sum "$ISO_PATH" > "$SHA_FILE"
fi

# Make output world-readable.
chmod 644 "$ISO_PATH" "$SHA_FILE"

# Clean up old nightlies: keep only the 3 most recent (BL3797).
ls -t "${ISO_DIR}"/sankasi-os-nightly-*.iso 2>/dev/null | tail -n +4 | while read -r old; do
    rm -f "$old" "${old}.sha256"
    echo "    Removed old nightly: $(basename "$old")"
done

echo ""
echo "==> BL56 Nightly ISO complete"
echo "    ISO: ${ISO_PATH} ($(du -h "$ISO_PATH" | cut -f1))"
echo "    SHA256: $(cat "$SHA_FILE")"