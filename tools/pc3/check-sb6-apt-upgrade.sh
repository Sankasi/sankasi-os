#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# tools/pc3/check-sb6-apt-upgrade.sh — SB6: apt upgrade sankasi-core from our repo.
# Run on the test machine over ssh. Checks version changed after upgrade.
# Coordinator runs reboot separately; this script verifies the pre-reboot state.
set -euo pipefail

ROW="SB6"

# Discover the Sankasi repo URL from /etc/apt/sources.list.d instead of
# hard-coding an address that may not be served on the test network.
REPO_URL=""
for src in /etc/apt/sources.list.d/sankasi.sources /etc/apt/sources.list.d/sankasi.list; do
    if [ -f "$src" ]; then
        # DEB822 format: look for URIs: line; one-line format: deb <url> ...
        REPO_URL=$(grep -E '^\s*URIs:\s*' "$src" 2>/dev/null | sed -n 1p | sed 's/^[[:space:]]*URIs:[[:space:]]*//' || true)
        if [ -z "$REPO_URL" ]; then
            REPO_URL=$(grep -E '^\s*deb\s+' "$src" 2>/dev/null | sed -n 1p | awk '{print $2}' || true)
        fi
        [ -n "$REPO_URL" ] && break
    fi
done

if [ -z "$REPO_URL" ]; then
    echo "FAIL $ROW could not find Sankasi repo URL in /etc/apt/sources.list.d"
    exit 1
fi
# Strip trailing slash for consistent URL construction.
REPO_URL="${REPO_URL%/}"
echo "==> $ROW: discovered repo URL: $REPO_URL"

echo "==> $ROW: checking apt repo connectivity..."
if ! curl -sf --max-time 5 "$REPO_URL/dists/stable/Release" >/dev/null 2>&1 && \
   ! curl -sf --max-time 5 "$REPO_URL/dists/stable/InRelease" >/dev/null 2>&1 && \
   ! curl -sf --max-time 5 "$REPO_URL/InRelease" >/dev/null 2>&1; then
    echo "FAIL $ROW apt repo at $REPO_URL is not reachable"
    exit 1
fi

OLD_VER="$(dpkg-query -W -f '${Version}' sankasi-core 2>/dev/null || echo none)"
echo "==> $ROW: current version: $OLD_VER"

echo "==> $ROW: running apt-get update..."
if ! sudo -n apt-get update -qq 2>&1 | tail -5; then
    echo "FAIL $ROW apt-get update failed"
    exit 1
fi

NEW_CANDIDATE="$(apt-cache policy sankasi-core 2>/dev/null | grep Candidate | awk '{print $2}')"
echo "==> $ROW: candidate version: $NEW_CANDIDATE"

if [ "$NEW_CANDIDATE" = "$OLD_VER" ]; then
    echo "FAIL $ROW no newer version available (installed=$OLD_VER, candidate=$NEW_CANDIDATE)"
    exit 1
fi

echo "==> $ROW: upgrading sankasi-core..."
if ! sudo -n apt-get install --only-upgrade -y sankasi-core 2>&1 | tail -10; then
    echo "FAIL $ROW apt-get install --only-upgrade sankasi-core failed"
    exit 1
fi

NEW_VER="$(dpkg-query -W -f '${Version}' sankasi-core 2>/dev/null || echo unknown)"
echo "==> $ROW: new version: $NEW_VER"

if [ "$NEW_VER" != "$OLD_VER" ] && [ "$NEW_VER" != "unknown" ]; then
    echo "PASS $ROW version upgraded from $OLD_VER to $NEW_VER"
else
    echo "FAIL $ROW version did not change (old=$OLD_VER, new=$NEW_VER)"
    exit 1
fi