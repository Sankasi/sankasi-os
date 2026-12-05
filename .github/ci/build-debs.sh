#!/usr/bin/env bash
# Build every Sankasi OS .deb with image/build-deb.sh. Runs as root inside a debian:trixie container
# (see .github/workflows/release.yml), with the repo at /src and the host's rustup toolchain mounted.
# Output: /src/out/debs/*.deb
set -euo pipefail
export DEBIAN_FRONTEND=noninteractive

trap 'chown -R "${HOST_UID:-0}:${HOST_GID:-0}" /src/target /src/out "$CARGO_HOME" 2>/dev/null || true' EXIT

echo "::group::Install build dependencies"
apt-get update -qq
apt-get install -y -qq --no-install-recommends \
    build-essential pkg-config git ca-certificates curl file xz-utils zstd \
    clang libclang-dev \
    libwayland-dev libxkbcommon-dev libinput-dev libudev-dev libgbm-dev libdrm-dev \
    libseat-dev libpam0g-dev libpipewire-0.3-dev libspa-0.2-dev \
    dpkg-dev apt-utils gnupg gpgv sqv python3 binutils \
    appstream librsvg2-bin imagemagick libglib2.0-bin gettext \
    >/dev/null
echo "::endgroup::"

git config --global --add safe.directory /src
cd /src
bash .github/ci/setup-apt-key.sh

export SANKASI_RELEASE_DIR=/src/out/debs
export CARGO_TARGET_DIR=/src/target
mkdir -p "$SANKASI_RELEASE_DIR"
rustc --version
cargo --version

bash image/build-deb.sh

echo "Built packages:"
ls -l "$SANKASI_RELEASE_DIR"
