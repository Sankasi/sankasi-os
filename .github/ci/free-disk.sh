#!/usr/bin/env bash
# Free disk space on a GitHub-hosted ubuntu runner before a large Rust build.
# The image ships about 30 GB of SDKs this project never uses.
set -uo pipefail
echo "Before:"; df -h / /mnt 2>/dev/null
sudo rm -rf \
    /usr/share/dotnet \
    /usr/local/lib/android \
    /opt/ghc /usr/local/.ghcup \
    /usr/share/swift \
    /usr/local/share/boost \
    /usr/local/share/powershell \
    /usr/local/julia* \
    /usr/lib/jvm \
    /opt/microsoft /opt/google /opt/az \
    /usr/local/share/chromium \
    /opt/hostedtoolcache/CodeQL \
    /opt/hostedtoolcache/go \
    /opt/hostedtoolcache/PyPy \
    /opt/hostedtoolcache/Ruby \
    /opt/hostedtoolcache/Java_* || true
sudo docker image prune --all --force >/dev/null 2>&1 || true
sudo swapoff -a 2>/dev/null && sudo rm -f /mnt/swapfile /swapfile || true
echo "After:"; df -h / /mnt 2>/dev/null
