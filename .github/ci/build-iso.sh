#!/usr/bin/env bash
# Build the installable hybrid ISO with image/build-live.sh --iso from the debs in /src/out/debs,
# then write /src/out/release (debs, ISO, SHA256SUMS, and SHA256SUMS.asc when a real signing key is set).
# Runs as root inside a privileged debian:trixie container (mmdebstrap, chroot, bind mounts).
set -euo pipefail
export DEBIAN_FRONTEND=noninteractive

trap 'chown -R "${HOST_UID:-0}:${HOST_GID:-0}" /src/out 2>/dev/null || true' EXIT

echo "::group::Install image tools"
apt-get update -qq
apt-get install -y -qq --no-install-recommends \
    mmdebstrap debian-archive-keyring ca-certificates gnupg dpkg-dev apt-utils \
    grub-efi-amd64-bin grub-pc-bin grub-common xorriso mtools dosfstools squashfs-tools \
    qemu-system-x86 ovmf python3 git \
    >/dev/null
echo "::endgroup::"

cd /src
bash .github/ci/setup-apt-key.sh

export SANKASI_RELEASE_DIR=/src/out/debs
export SANKASI_LIVE_BUILD_DIR=/tmp/sankasi-live-build
export SANKASI_LIVE_IMG=/src/out/sankasi-os-live.img
test_flag=(--skip-test)
[ "${BOOT_TEST:-false}" = true ] && test_flag=()

bash image/build-live.sh --iso "${test_flag[@]}"
rm -rf "$SANKASI_LIVE_BUILD_DIR"

iso=/src/out/sankasi-os-live.iso
[ -s "$iso" ] || { echo "::error::no ISO was produced" >&2; exit 1; }

version="$(dpkg-deb -f "$(ls /src/out/debs/sankasi-core_*.deb | head -1)" Version)"
version="${version#*:}"   # drop the epoch: file names should not carry ':'
# RELEASE_NAME: the tag without its leading v (sankasi-os-0.1.0-alpha.1-amd64.iso); default the deb version
release_name="${RELEASE_NAME:-$version}"
rel=/src/out/release
mkdir -p "$rel"
debs="sankasi-os-${release_name}-debs-amd64.tar"
tar -C /src/out/debs -cf "$rel/$debs" --owner=0 --group=0 --sort=name $(cd /src/out/debs && ls *.deb)
name="sankasi-os-${release_name}-amd64.iso"
mv "$iso" "$rel/$name"
rm -f "$iso.sha256"

# GitHub release assets must each be under 2 GiB
limit=$((2 * 1024 * 1024 * 1024 - 1))
size=$(stat -c %s "$rel/$name")
echo "ISO: $name ($((size / 1024 / 1024)) MiB)"
if [ "$size" -ge "$limit" ]; then
    echo "::warning::ISO is $((size / 1024 / 1024)) MiB, over the 2 GiB asset limit: splitting it (join with: cat $name.part-* > $name)"
    (cd "$rel" && sha256sum "$name" > "$name.sha256" && split -b 1900M -d "$name" "$name.part-" && rm "$name")
fi

(cd "$rel" && sha256sum -- * | grep -v ' SHA256SUMS' > SHA256SUMS)
if [ "$(cat /srv/sankasi/apt-key/.sankasi-ci-key 2>/dev/null)" = real ]; then
    GNUPGHOME=/srv/sankasi/apt-key gpg --batch --yes --armor --detach-sign -o "$rel/SHA256SUMS.asc" "$rel/SHA256SUMS"
    echo "SHA256SUMS signed"
fi
echo "version=$version" > /src/out/build-info
echo "iso=$name" >> /src/out/build-info
echo "debs=$debs" >> /src/out/build-info
echo "iso_mib=$((size / 1024 / 1024))" >> /src/out/build-info
ls -l "$rel"
