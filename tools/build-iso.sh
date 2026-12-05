#!/usr/bin/env bash
# tools/build-iso.sh — BL376: build a Sankasi OS live/install ISO from the apt repo.
#
# Delegates to image/build-live.sh --iso which:
#   - Builds a hybrid ISO (El Torito + MBR) via mmdebstrap + grub-efi + xorriso
#   - Includes all Sankasi .deb packages from the apt repo
#   - Runs a QEMU/OVMF headless boot test attaching the ISO as usb-storage
#     to verify real-world USB boot behaviour
#   - Never touches real disks
#
# Usage: sudo ./tools/build-iso.sh [--skip-test]
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/.." && pwd)"

echo "==> BL376: building Sankasi OS live/install ISO..."
echo "    Delegating to image/build-live.sh --iso"
echo ""

exec "$REPO_ROOT/image/build-live.sh" --iso "$@"