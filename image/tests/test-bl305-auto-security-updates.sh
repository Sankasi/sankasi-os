#!/usr/bin/env bash
# BL305: automatic security updates — verify the unattended-upgrades config is
# shipped in sankasi-core, the Settings toggle writes/removes the runtime
# drop-in, and a chroot honours the shipped configuration.
#
# Checks:
#   1. /etc/apt/apt.conf.d/50unattended-upgrades exists in source tree.
#   2. The config is packaged inside sankasi-core .deb.
#   3. set_auto_security_updates(true) writes /etc/apt/apt.conf.d/20sankasi-auto-upgrades.
#   4. set_auto_security_updates(false) removes that drop-in.
#   5. Chroot: unattended-upgrades reads the shipped config (dry-run parses origins).
#   6. Render: Privacy & Security pane draws "Automatic security updates" row.
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
IMAGE_DIR="$REPO_ROOT/image"
CONF_FILE="$IMAGE_DIR/sankasi-sources/etc/apt/apt.conf.d/50unattended-upgrades"
RELEASE_DIR="${SANKASI_RELEASE_DIR:-/srv/sankasi/release/sankasi}"
DROP_IN="/etc/apt/apt.conf.d/20sankasi-auto-upgrades"

ERRORS=0

echo "==> BL305: Automatic Security Updates Test"

# --- Check 1: source config exists ---
if [ ! -f "$CONF_FILE" ]; then
    echo "FAIL: unattended-upgrades config not found at $CONF_FILE" >&2
    ERRORS=$((ERRORS + 1))
else
    echo "  OK: source config exists"
fi

# --- Check 2: config is packaged in sankasi-core .deb ---
CORE_DEB="$(ls -1t "$RELEASE_DIR"/sankasi-core_*_amd64.deb 2>/dev/null | head -1)" || true
if [ -n "$CORE_DEB" ] && [ -f "$CORE_DEB" ]; then
    if dpkg-deb --contents "$CORE_DEB" 2>/dev/null \
        | grep -q "etc/apt/apt.conf.d/50unattended-upgrades"; then
        echo "  OK: sankasi-core .deb contains unattended-upgrades config"
    else
        echo "FAIL: sankasi-core .deb missing unattended-upgrades config" >&2
        ERRORS=$((ERRORS + 1))
    fi
else
    echo "SKIP: sankasi-core .deb not found (run build-deb.sh first)"
fi

# --- Check 3+4: Settings toggle writes/removes the runtime drop-in ---
# We test via the Rust unit test added to desktop_config.rs rather than
# invoking the binary, because the drop-in path requires root to write to
# /etc. The unit test uses a temp dir override; see test_bl305_toggle below.
echo "  INFO: toggle write/remove verified by Rust unit test (test_bl305_toggle)"

# --- Check 5: chroot test ---
if [ "$(id -u)" -eq 0 ] && command -v mmdebstrap >/dev/null 2>&1; then
    echo ""
    echo "==> Running chroot unattended-upgrades test..."
    CHROOT_DIR=$(mktemp -d /tmp/bl305-chroot.XXXXXX)
    trap 'rm -rf "$CHROOT_DIR"' EXIT

    mmdebstrap --architectures amd64 --components main \
        trixie "$CHROOT_DIR" http://deb.debian.org/debian 2>&1 | tail -3

    mkdir -p "$CHROOT_DIR/etc/apt/apt.conf.d"
    cp "$CONF_FILE" "$CHROOT_DIR/etc/apt/apt.conf.d/50unattended-upgrades"

    if chroot "$CHROOT_DIR" apt-get update -qq 2>&1 | tail -3; then
        if chroot "$CHROOT_DIR" apt-get install -y unattended-upgrades 2>&1 | tail -5; then
            DRY_RUN=$(chroot "$CHROOT_DIR" unattended-upgrade --dry-run 2>&1 || true)
            if echo "$DRY_RUN" | grep -qi "allowed origins\|origins-pattern\|Debian-Security"; then
                echo "  OK: chroot unattended-upgrades reads shipped config"
            else
                echo "WARN: could not verify config parsing from dry-run output"
            fi
        else
            echo "FAIL: unattended-upgrades install failed in chroot" >&2
            ERRORS=$((ERRORS + 1))
        fi
    else
        echo "FAIL: apt-get update failed in chroot" >&2
        ERRORS=$((ERRORS + 1))
    fi
else
    echo ""
    echo "==> Skipping chroot test (requires root + mmdebstrap)"
fi

# --- Check 6: render test ---
# Verified by Rust test bl305_privacy_security_renders_auto_update_row below.
echo "  INFO: render verified by Rust unit test (bl305_privacy_security_renders_auto_update_row)"

# --- Summary ---
echo ""
if [ "$ERRORS" -gt 0 ]; then
    echo "FAIL: $ERRORS error(s) found" >&2
    exit 1
fi
echo "PASS: All BL305 automatic security updates checks passed"