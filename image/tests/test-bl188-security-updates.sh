#!/usr/bin/env bash
# image/tests/test-bl188-security-updates.sh — BL188: verify unattended-upgrades
# is configured for Debian security updates only, with a notification mechanism.
#
# Checks:
#   1. The 50unattended-upgrades config file exists and has correct syntax.
#   2. Only Debian security origins are enabled (no regular updates/backports).
#   3. Automatic reboot is disabled (Sankasi notifies instead).
#   4. The config file is packaged in sankasi-core .deb.
#   5. Chroot test: unattended-upgrades package installs and reads our config.
#
# Usage: ./image/tests/test-bl188-security-updates.sh
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
IMAGE_DIR="$REPO_ROOT/image"
CONF_FILE="$IMAGE_DIR/sankasi-sources/etc/apt/apt.conf.d/50unattended-upgrades"
RELEASE_DIR="${SANKASI_RELEASE_DIR:-/srv/sankasi/release/sankasi}"

echo "==> BL188: Security Updates Test"
echo "    Config file: $CONF_FILE"

ERRORS=0

# --- Check 1: config file exists ---
if [ ! -f "$CONF_FILE" ]; then
    echo "FAIL: unattended-upgrades config not found at $CONF_FILE" >&2
    ERRORS=$((ERRORS + 1))
else
    echo "  OK: config file exists"
fi

# --- Check 2: only Debian security origins enabled ---
if [ -f "$CONF_FILE" ]; then
    # Must contain Debian-Security origin pattern.
    if ! grep -q 'label=Debian-Security' "$CONF_FILE"; then
        echo "FAIL: config missing Debian-Security origin pattern" >&2
        ERRORS=$((ERRORS + 1))
    else
        echo "  OK: Debian-Security origin pattern present"
    fi

    # Must NOT enable regular Debian updates (label=Debian without -Security).
    # We check for lines that match origin=Debian but exclude Security lines.
    NON_SECURITY_ORIGINS=$(grep -E '^\s*"[^"]*origin=Debian[^"]*"' "$CONF_FILE" \
        | grep -v 'Debian-Security' \
        | grep -v '^\s*//' || true)
    if [ -n "$NON_SECURITY_ORIGINS" ]; then
        echo "FAIL: config enables non-security Debian origins:" >&2
        echo "$NON_SECURITY_ORIGINS" | sed 's/^/  /' >&2
        ERRORS=$((ERRORS + 1))
    else
        echo "  OK: no non-security Debian origins enabled"
    fi

    # Must NOT enable backports.
    if grep -qE '^\s*"[^"]*-backports[^"]*"' "$CONF_FILE" | grep -v '^\s*//'; then
        echo "FAIL: config enables backports" >&2
        ERRORS=$((ERRORS + 1))
    else
        echo "  OK: backports not enabled"
    fi
fi

# --- Check 3: automatic reboot disabled ---
if [ -f "$CONF_FILE" ]; then
    REBOOT_LINE=$(grep -E '^\s*Unattended-Upgrade::Automatic-Reboot\s' "$CONF_FILE" \
        | grep -v '^\s*//' | head -1 || true)
    if [ -z "$REBOOT_LINE" ]; then
        echo "WARN: Automatic-Reboot directive not found (defaults to false)"
    elif echo "$REBOOT_LINE" | grep -qi '"true"'; then
        echo "FAIL: Automatic-Reboot must be false (Sankasi notifies instead)" >&2
        ERRORS=$((ERRORS + 1))
    else
        echo "  OK: Automatic-Reboot is disabled"
    fi
fi

# --- Check 4: config file is packaged in sankasi-core .deb ---
CORE_DEB="$(ls "$RELEASE_DIR"/sankasi-core_*_amd64.deb 2>/dev/null | head -1)"
if [ -n "$CORE_DEB" ] && [ -f "$CORE_DEB" ]; then
    CONTENTS=$(dpkg-deb --contents "$CORE_DEB" 2>/dev/null)
    if echo "$CONTENTS" | grep -q "etc/apt/apt.conf.d/50unattended-upgrades"; then
        echo "  OK: sankasi-core .deb contains unattended-upgrades config"
    elif [ "$(id -u)" -eq 0 ]; then
        echo "FAIL: sankasi-core .deb missing unattended-upgrades config" >&2
        ERRORS=$((ERRORS + 1))
    else
        echo "SKIP: sankasi-core .deb missing config (rebuild as root to verify packaging)"
    fi
else
    echo "SKIP: sankasi-core .deb not found (run build-deb.sh first)"
fi

# --- Check 5: chroot test ---
if [ "$(id -u)" -eq 0 ] && command -v mmdebstrap &>/dev/null; then
    echo ""
    echo "==> Running chroot unattended-upgrades test..."
    CHROOT_DIR=$(mktemp -d /tmp/bl188-chroot.XXXXXX)
    trap 'rm -rf "$CHROOT_DIR"' EXIT

    # Bootstrap minimal trixie chroot.
    mmdebstrap --architectures amd64 --components main \
        trixie "$CHROOT_DIR" http://deb.debian.org/debian 2>&1 | tail -3

    # Copy our config into the chroot.
    mkdir -p "$CHROOT_DIR/etc/apt/apt.conf.d"
    cp "$CONF_FILE" "$CHROOT_DIR/etc/apt/apt.conf.d/50unattended-upgrades"

    # Install unattended-upgrades package.
    if chroot "$CHROOT_DIR" apt-get update -qq 2>&1 | tail -3; then
        if chroot "$CHROOT_DIR" apt-get install -y unattended-upgrades 2>&1 | tail -5; then
            echo "  OK: unattended-upgrades installed in chroot"

            # Verify the package reads our config by checking dry-run output.
            DRY_RUN=$(chroot "$CHROOT_DIR" unattended-upgrade --dry-run 2>&1 || true)
            if echo "$DRY_RUN" | grep -qi "allowed origins\|origins-pattern"; then
                echo "  OK: unattended-upgrades reads origin configuration"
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

    # Non-chroot fallback: verify config syntax by parsing with a simple check.
    if [ -f "$CONF_FILE" ]; then
        # Check for balanced braces (basic syntax validation).
        OPEN_BRACES=$(grep -c '{' "$CONF_FILE" || true)
        CLOSE_BRACES=$(grep -c '}' "$CONF_FILE" || true)
        if [ "$OPEN_BRACES" -eq "$CLOSE_BRACES" ]; then
            echo "  OK: config file has balanced braces (basic syntax valid)"
        else
            echo "FAIL: config file has unbalanced braces ($OPEN_BRACES open, $CLOSE_BRACES close)" >&2
            ERRORS=$((ERRORS + 1))
        fi

        # Verify required directives are present.
        for directive in "Origins-Pattern" "Remove-Unused-Dependencies" "Automatic-Reboot"; do
            if grep -q "$directive" "$CONF_FILE"; then
                echo "  OK: $directive directive present"
            else
                echo "WARN: $directive directive not found"
            fi
        done
    fi
fi

# --- Summary ---
echo ""
if [ "$ERRORS" -gt 0 ]; then
    echo "FAIL: $ERRORS error(s) found" >&2
    exit 1
fi
echo "PASS: All BL188 security updates checks passed"