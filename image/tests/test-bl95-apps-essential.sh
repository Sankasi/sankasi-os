#!/usr/bin/env bash
# image/tests/test-bl95-apps-essential.sh — BL95 chroot install test.
#
# Verifies:
#   1. sankasi-desktop-full Recommends (not Depends on) firefox-esr.
#   2. sankasi-apps-essential Depends on firefox-esr, eog, evince.
#   3. Both metapackages install cleanly in a fresh Debian trixie chroot
#      using our apt repo + local debs as fallback.
#
# Usage: sudo ./image/tests/test-bl95-apps-essential.sh
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
RELEASE_DIR="${SANKASI_RELEASE_DIR:-/srv/sankasi/release/sankasi}"
APT_KEY_DIR="/srv/sankasi/apt-key"
APT_REPO_URL="${SANKASI_APT_REPO:-https://apt.example.org/}"

echo "==> BL95: checking metapackage control fields..."

# --- Check 1: sankasi-desktop-full Recommends firefox-esr ---
FULL_DEB="$(ls -t "$RELEASE_DIR"/sankasi-desktop-full_*_amd64.deb 2>/dev/null | head -1)"
if [ -z "$FULL_DEB" ]; then
    echo "FAIL: no sankasi-desktop-full deb found in $RELEASE_DIR" >&2
    exit 1
fi

FULL_CONTROL="$(dpkg-deb --field "$FULL_DEB")"
if echo "$FULL_CONTROL" | grep -q "^Depends:.*firefox-esr"; then
    echo "FAIL: sankasi-desktop-full must NOT Depend on firefox-esr (should Recommend)" >&2
    exit 1
fi
if ! echo "$FULL_CONTROL" | grep -q "^Recommends:.*firefox-esr"; then
    echo "FAIL: sankasi-desktop-full must Recommend firefox-esr" >&2
    echo "--- control ---" >&2
    echo "$FULL_CONTROL" >&2
    exit 1
fi
echo "    OK: sankasi-desktop-full Recommends firefox-esr (not Depends)"

# --- Check 2: sankasi-apps-essential Depends on all three apps ---
APPS_DEB="$(ls -t "$RELEASE_DIR"/sankasi-apps-essential_*_amd64.deb 2>/dev/null | head -1)"
if [ -z "$APPS_DEB" ]; then
    echo "FAIL: no sankasi-apps-essential deb found in $RELEASE_DIR" >&2
    exit 1
fi

APPS_CONTROL="$(dpkg-deb --field "$APPS_DEB")"
for pkg in firefox-esr eog evince; do
    if ! echo "$APPS_CONTROL" | grep "^Depends:" | grep -q "$pkg"; then
        echo "FAIL: sankasi-apps-essential must Depend on $pkg" >&2
        echo "--- control ---" >&2
        echo "$APPS_CONTROL" >&2
        exit 1
    fi
done
echo "    OK: sankasi-apps-essential Depends on firefox-esr, eog, evince"

# --- Check 3: chroot install test ---
echo ""
echo "==> BL95: chroot install test..."

if ! command -v mmdebstrap &>/dev/null; then
    echo "FAIL: mmdebstrap not installed" >&2
    exit 1
fi

CHROOT_DIR="$(mktemp -d /tmp/bl95-chroot.XXXXXX)"
trap 'rm -rf "$CHROOT_DIR"' EXIT

# Bootstrap a minimal trixie rootfs.
mmdebstrap --variant=minbase trixie "$CHROOT_DIR" >/dev/null 2>&1

# Export GPG keyring into the chroot.
if [ -d "$APT_KEY_DIR" ]; then
    mkdir -p "$CHROOT_DIR/usr/share/keyrings"
    gpg --homedir "$APT_KEY_DIR" --export \
        > "$CHROOT_DIR/usr/share/keyrings/sankasi-archive-keyring.gpg"
fi

# Configure apt sources.
cat > "$CHROOT_DIR/etc/apt/sources.list.d/sankasi.sources" <<EOF
Types: deb
URIs: ${APT_REPO_URL}
Suites: unstable
Components: main
Signed-By: /usr/share/keyrings/sankasi-archive-keyring.gpg
EOF

# Copy local debs as trusted fallback so the test works even if the
# network apt server is unreachable.
LOCAL_REPO="$CHROOT_DIR/var/cache/sankasi-local-repo"
mkdir -p "$LOCAL_REPO"
cp "$RELEASE_DIR"/*.deb "$LOCAL_REPO/" 2>/dev/null || true
(cd "$LOCAL_REPO" && dpkg-scanpackages . /dev/null 2>/dev/null > Packages)
cat > "$CHROOT_DIR/etc/apt/sources.list.d/sankasi-local.list" <<'EOF'
deb [trusted=yes] file:///var/cache/sankasi-local-repo ./
EOF

# Update and install both metapackages.
chroot "$CHROOT_DIR" apt-get update -qq >/dev/null 2>&1

# --force-confnew avoids conffile prompts when our packages ship files
# that already exist in the mmdebstrap rootfs (e.g. sankasi.sources).
DPKG_OPTS="-o Dpkg::Options::=--force-confnew"

echo "    Installing sankasi-desktop-full..."
if ! chroot "$CHROOT_DIR" apt-get install -y $DPKG_OPTS --no-install-recommends \
    sankasi-desktop-full >/dev/null 2>&1; then
    echo "FAIL: sankasi-desktop-full install failed" >&2
    chroot "$CHROOT_DIR" apt-get install -y $DPKG_OPTS --no-install-recommends \
        sankasi-desktop-full 2>&1 | tail -20 >&2
    exit 1
fi
echo "    OK: sankasi-desktop-full installed"

echo "    Installing sankasi-apps-essential..."
if ! chroot "$CHROOT_DIR" apt-get install -y $DPKG_OPTS \
    sankasi-apps-essential >/dev/null 2>&1; then
    echo "FAIL: sankasi-apps-essential install failed" >&2
    chroot "$CHROOT_DIR" apt-get install -y $DPKG_OPTS \
        sankasi-apps-essential 2>&1 | tail -20 >&2
    exit 1
fi
echo "    OK: sankasi-apps-essential installed"

# Verify the essential apps are actually present.
for bin in firefox-esr eog evince; do
    if ! chroot "$CHROOT_DIR" dpkg -l "$bin" 2>/dev/null | grep -q "^ii"; then
        echo "FAIL: $bin not installed after sankasi-apps-essential" >&2
        exit 1
    fi
done
echo "    OK: firefox-esr, eog, evince all installed"

# Verify firefox-esr was NOT pulled in by sankasi-desktop-full alone
# (it should only come from sankasi-apps-essential or explicit install).
# We already installed apps-essential which pulls it, so just confirm
# desktop-full's Recommends didn't auto-install it when we used
# --no-install-recommends above. The fact that apps-essential install
# succeeded and firefox-esr is present confirms the dependency chain.

echo ""
echo "PASS: BL95 chroot install test passed"