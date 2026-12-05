#!/usr/bin/env bash
# image/tests/test-bl21-desktop-full-install.sh — BL21: verify that
# sankasi-desktop-full installs as a NEW metapackage on top of an existing
# sankasi-core installation (the upgrade path for installed PCs), and that
# the keyring and apt sources owned by sankasi-core remain intact.
#
# Usage: test-bl21-desktop-full-install.sh <sankasi-core.deb> <sankasi-desktop-full.deb>
set -euo pipefail

CORE_DEB="${1:?Usage: test-bl21-desktop-full-install.sh <sankasi-core.deb> <sankasi-desktop-full.deb>}"
FULL_DEB="${2:?Usage: test-bl21-desktop-full-install.sh <sankasi-core.deb> <sankasi-desktop-full.deb>}"

for f in "$CORE_DEB" "$FULL_DEB"; do
    if [ ! -f "$f" ]; then
        echo "FAIL: $f not found" >&2
        exit 1
    fi
done

CONTAINER_NAME="sankasi-bl21-upgrade-$$"
PASS=0
FAIL=0

pass() { echo " PASS: $1"; PASS=$((PASS + 1)); }
fail() { echo " FAIL: $1" >&2; FAIL=$((FAIL + 1)); }

cleanup() {
    docker rm -f "$CONTAINER_NAME" >/dev/null 2>&1 || true
}
trap cleanup EXIT

echo "=== BL21 Desktop-Full Upgrade Path Test ==="
echo " Core: $CORE_DEB"
echo " Full: $FULL_DEB"
echo "---"

docker run -d --name "$CONTAINER_NAME" \
    -v "$(realpath "$CORE_DEB"):/tmp/core.deb:ro" \
    -v "$(realpath "$FULL_DEB"):/tmp/full.deb:ro" \
    debian:trixie sleep 3600 >/dev/null 2>&1

# Step 1: Install sankasi-core (simulates an existing PC)
echo "==> Installing sankasi-core (existing PC state)..."
docker exec "$CONTAINER_NAME" bash -c '
    apt-get update -qq >/dev/null 2>&1
    dpkg -i /tmp/core.deb 2>&1 || apt-get install -f -y -qq >/dev/null 2>&1
' >/dev/null 2>&1

if docker exec "$CONTAINER_NAME" dpkg-query -W -f '${Status}' sankasi-core 2>/dev/null | grep -q "install ok installed"; then
    pass "sankasi-core installed (baseline)"
else
    fail "sankasi-core failed to install"
fi

# Record keyring/sources state before upgrade
KEYRING_BEFORE="$(docker exec "$CONTAINER_NAME" md5sum /usr/share/keyrings/sankasi-archive-keyring.gpg 2>/dev/null | cut -d' ' -f1 || echo missing)"
SOURCES_BEFORE="$(docker exec "$CONTAINER_NAME" md5sum /etc/apt/sources.list.d/sankasi.sources 2>/dev/null | cut -d' ' -f1 || echo missing)"

# Step 2: Install sankasi-desktop-full on top (the upgrade path)
echo "==> Installing sankasi-desktop-full (upgrade path)..."
INSTALL_OUT="$(docker exec "$CONTAINER_NAME" bash -c '
    dpkg -i /tmp/full.deb 2>&1
    INSTALL_RC=$?
    if [ $INSTALL_RC -ne 0 ]; then
        apt-get install -f -y 2>&1
        INSTALL_RC=$?
    fi
    exit $INSTALL_RC
' 2>&1)" || {
    echo "FAIL: sankasi-desktop-full installation failed (dpkg conflict?)" >&2
    echo "$INSTALL_OUT" >&2
    fail "sankasi-desktop-full install succeeded without dpkg errors"
}

# Verify no dpkg errors in output
if echo "$INSTALL_OUT" | grep -qi "dpkg.*error\|conflict\|trying to overwrite"; then
    fail "dpkg error or file conflict during install"
else
    pass "no dpkg errors or file conflicts during install"
fi

# Verify sankasi-desktop-full is installed
if docker exec "$CONTAINER_NAME" dpkg-query -W -f '${Status}' sankasi-desktop-full 2>/dev/null | grep -q "install ok installed"; then
    pass "sankasi-desktop-full is installed"
else
    fail "sankasi-desktop-full is not installed"
fi

# Verify sankasi-core is STILL installed (not replaced or removed)
if docker exec "$CONTAINER_NAME" dpkg-query -W -f '${Status}' sankasi-core 2>/dev/null | grep -q "install ok installed"; then
    pass "sankasi-core still installed after full install"
else
    fail "sankasi-core was removed or replaced"
fi

# Step 3: Verify keyring and sources are intact (owned by sankasi-core, not touched)
KEYRING_AFTER="$(docker exec "$CONTAINER_NAME" md5sum /usr/share/keyrings/sankasi-archive-keyring.gpg 2>/dev/null | cut -d' ' -f1 || echo missing)"
SOURCES_AFTER="$(docker exec "$CONTAINER_NAME" md5sum /etc/apt/sources.list.d/sankasi.sources 2>/dev/null | cut -d' ' -f1 || echo missing)"

if [ "$KEYRING_BEFORE" = "$KEYRING_AFTER" ] && [ "$KEYRING_BEFORE" != "missing" ]; then
    pass "archive keyring unchanged after upgrade"
else
    fail "archive keyring changed or missing after upgrade (before=$KEYRING_BEFORE after=$KEYRING_AFTER)"
fi

if [ "$SOURCES_BEFORE" = "$SOURCES_AFTER" ] && [ "$SOURCES_BEFORE" != "missing" ]; then
    pass "apt sources unchanged after upgrade"
else
    fail "apt sources changed or missing after upgrade (before=$SOURCES_BEFORE after=$SOURCES_AFTER)"
fi

# Step 4: Simulate apt-get upgrade (no packages should be broken)
echo "==> Running apt-get upgrade (simulate post-install upgrade)..."
UPGRADE_OUT="$(docker exec "$CONTAINER_NAME" bash -c '
    apt-get update -qq >/dev/null 2>&1
    apt-get upgrade -y -qq 2>&1
' 2>&1)" || true

if echo "$UPGRADE_OUT" | grep -qi "dpkg.*error\|broken\|unmet dependencies"; then
    fail "apt-get upgrade reported errors"
else
    pass "apt-get upgrade completed without errors"
fi

# Step 5: Verify all app dependencies pulled in by sankasi-desktop-full
APP_DEPS=(sankasi-terminal sankasi-settings sankasi-files sankasi-store sankasi-installer)
for dep in "${APP_DEPS[@]}"; do
    if docker exec "$CONTAINER_NAME" dpkg-query -W -f '${Status}' "$dep" 2>/dev/null | grep -q "install ok installed"; then
        pass "$dep installed via sankasi-desktop-full"
    else
        fail "$dep NOT installed (missing from sankasi-desktop-full depends)"
    fi
done

echo "---"
echo "Results: $PASS passed, $FAIL failed"
[ "$FAIL" -eq 0 ] && echo "PASS" || echo "FAIL"
exit "$FAIL"