#!/usr/bin/env bash
# tools/vm/build-live-iso.sh: build the Sankasi OS live/installer ISO with image/build-live.sh --iso inside a privileged
# Debian trixie container (the build needs root, loop devices and mmdebstrap; no sudo is needed on the host, only docker).
# Output: $VM_DIR/sankasi-live.iso (default /srv/sankasi/vm). The debs come from /srv/sankasi/release/sankasi
# (image/build-deb.sh) and the apt key from /srv/sankasi/apt-key.
# Usage: tools/vm/build-live-iso.sh [--force]
set -euo pipefail
REPO_ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
VM_DIR="${VM_DIR:-/srv/sankasi/vm}"
RELEASE_DIR="${SANKASI_RELEASE_DIR:-/srv/sankasi/release/sankasi}"
APT_KEY_DIR="/srv/sankasi/apt-key"
ISO="$VM_DIR/sankasi-live.iso"
mkdir -p "$VM_DIR"
if [ -s "$ISO" ] && [ "${1:-}" != "--force" ]; then
    echo "ISO exists: $ISO (use --force to rebuild)"; exit 0
fi
command -v docker >/dev/null || { echo "docker not available" >&2; exit 1; }
echo "==> building the live ISO in a container (this takes a while)"
docker run --rm --privileged --network host --cpus=3 \
    -v "$REPO_ROOT":/repo:ro -v "$RELEASE_DIR":/release:ro -v "$APT_KEY_DIR":/aptkey:ro -v "$VM_DIR":/out \
    -e SANKASI_RELEASE_DIR=/release -e SANKASI_LIVE_BUILD_DIR=/out/build -e SANKASI_LIVE_IMG=/out/sankasi-live.img \
    -e DEBIAN_FRONTEND=noninteractive -e SANKASI_LIVE_REUSE_ROOTFS="${SANKASI_LIVE_REUSE_ROOTFS:-0}" -e SANKASI_LIVE_EXTRA_PKGS="${SANKASI_LIVE_EXTRA_PKGS:-}" -e HOSTUID="$(id -u)" -e HOSTGID="$(id -g)" \
    debian:trixie bash -euxo pipefail -c '
        apt-get update -qq
        apt-get install -y -qq mmdebstrap grub-efi-amd64-bin grub-pc-bin grub-common xorriso squashfs-tools dosfstools \
            dpkg-dev gnupg mtools qemu-system-x86 ovmf parted rsync ca-certificates >/dev/null
        mkdir -p /srv/sankasi && ln -sfn /aptkey /srv/sankasi/apt-key
        mkdir -p /work && cp -r /repo/image /work/image && cd /work
        bash image/build-live.sh --iso --skip-test
        # only the outputs belong to the host user: a recursive chown of /out would also re-own the kept rootfs (build/), and the next
        # run that reuses it would squash every file as the host user: untrusted shell clients (root-owned check), broken service users
        chown "$HOSTUID:$HOSTGID" /out/sankasi-live.iso /out/sankasi-live.iso.sha256 2>/dev/null || true
        ls -la /out
    '
rm -f "$VM_DIR/sankasi-live.img" 2>/dev/null || true  # the build dir (installed rootfs) is kept: SANKASI_LIVE_REUSE_ROOTFS=1 reuses it; delete it to start clean
ls -la "$ISO"
