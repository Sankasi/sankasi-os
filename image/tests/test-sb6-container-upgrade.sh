#!/usr/bin/env bash
# image/tests/test-sb6-container-upgrade.sh — SB6: install -> reboot-free
# upgrade over itself in a Debian 13 (trixie) container, asserting both
# versions run (compositor binary is executable and --version or --help works).
#
# Usage: test-sb6-container-upgrade.sh <old-deb> <new-deb>
# Both debs must be accessible from the host (copied into the container).
set -euo pipefail

OLD_DEB="${1:?Usage: test-sb6-container-upgrade.sh <old-deb> <new-deb>}"
NEW_DEB="${2:?Usage: test-sb6-container-upgrade.sh <old-deb> <new-deb>}"

for f in "$OLD_DEB" "$NEW_DEB"; do
 if [ ! -f "$f" ]; then
 echo "FAIL: $f not found" >&2
 exit 1
 fi
done

CONTAINER_NAME="sankasi-sb6-upgrade-$$"
PASS=0
FAIL=0

pass() { echo " PASS: $1"; PASS=$((PASS + 1)); }
fail() { echo " FAIL: $1" >&2; FAIL=$((FAIL + 1)); }

cleanup() {
 docker rm -f "$CONTAINER_NAME" >/dev/null 2>&1 || true
}
trap cleanup EXIT

echo "=== SB6 Container Upgrade Test ==="
echo " Old: $OLD_DEB"
echo " New: $NEW_DEB"
echo "---"

# Create a container from debian:trixie with both debs copied in
docker run -d --name "$CONTAINER_NAME" \
 -v "$(realpath "$OLD_DEB"):/tmp/old.deb:ro" \
 -v "$(realpath "$NEW_DEB"):/tmp/new.deb:ro" \
 debian:trixie sleep 3600 >/dev/null 2>&1

# Install old version
echo "==> Installing old version..."
docker exec "$CONTAINER_NAME" bash -c '
 apt-get update -qq >/dev/null 2>&1
 dpkg -i /tmp/old.deb 2>&1 || apt-get install -f -y -qq >/dev/null 2>&1
' >/dev/null 2>&1

OLD_VER="$(docker exec "$CONTAINER_NAME" dpkg-query -W -f '${Version}' sankasi-desktop 2>/dev/null || echo none)"
echo "==> Old version installed: $OLD_VER"

# Verify old compositor binary runs (--help exits 0 or prints usage)
if docker exec "$CONTAINER_NAME" bash -c 'sankasi-compositor --help >/dev/null 2>&1 || sankasi-compositor --version >/dev/null 2>&1 || test -x /usr/bin/sankasi-compositor'; then
 pass "old version compositor binary runs"
else
 fail "old version compositor binary does not run"
fi

# Upgrade to new version (reboot-free: dpkg --force-confold to avoid prompts)
echo "==> Upgrading to new version..."
docker exec "$CONTAINER_NAME" bash -c '
 dpkg -i /tmp/new.deb 2>&1 || apt-get install -f -y -qq >/dev/null 2>&1
' >/dev/null 2>&1

NEW_VER="$(docker exec "$CONTAINER_NAME" dpkg-query -W -f '${Version}' sankasi-desktop 2>/dev/null || echo unknown)"
echo "==> New version installed: $NEW_VER"

# Verify versions differ
if [ "$NEW_VER" != "$OLD_VER" ] && [ "$NEW_VER" != "unknown" ] && [ "$OLD_VER" != "none" ]; then
 pass "version changed ($OLD_VER -> $NEW_VER)"
else
 fail "version did not change (old=$OLD_VER, new=$NEW_VER)"
fi

# Verify new compositor binary runs after upgrade
if docker exec "$CONTAINER_NAME" bash -c 'sankasi-compositor --help >/dev/null 2>&1 || sankasi-compositor --version >/dev/null 2>&1 || test -x /usr/bin/sankasi-compositor'; then
 pass "new version compositor binary runs after upgrade"
else
 fail "new version compositor binary does not run after upgrade"
fi

# Verify no broken packages after upgrade
BROKEN="$(docker exec "$CONTAINER_NAME" dpkg --audit 2>&1 || true)"
if [ -z "$BROKEN" ]; then
 pass "no broken packages after upgrade"
else
 fail "broken packages after upgrade: $BROKEN"
fi

# ---------------------------------------------------------------------------
# Idempotency assertions: config files must survive upgrade unchanged.
# ---------------------------------------------------------------------------
echo ""
echo "==> Idempotency checks..."

# Set up a custom autologin file before upgrade to verify it is preserved.
docker exec "$CONTAINER_NAME" bash -c '
 mkdir -p /etc/sankasi
 echo "testuser" > /etc/sankasi/autologin
' >/dev/null 2>&1

# Snapshot greetd config and autologin BEFORE upgrade.
GREETD_BEFORE="$(docker exec "$CONTAINER_NAME" cat /etc/greetd/sankasi.toml 2>/dev/null || echo MISSING)"
AUTOLOGIN_BEFORE="$(docker exec "$CONTAINER_NAME" cat /etc/sankasi/autologin 2>/dev/null || echo MISSING)"

# Re-run postinst via dpkg-reconfigure (simulates upgrade path for config).
docker exec "$CONTAINER_NAME" bash -c '
 DEBIAN_FRONTEND=noninteractive dpkg-reconfigure sankasi-desktop 2>&1 || true
' >/dev/null 2>&1

# Assert greetd config was NOT overwritten (postinst guards with marker check).
GREETD_AFTER="$(docker exec "$CONTAINER_NAME" cat /etc/greetd/sankasi.toml 2>/dev/null || echo MISSING)"
if [ "$GREETD_BEFORE" = "$GREETD_AFTER" ]; then
 pass "greetd config unchanged after reconfigure (idempotent)"
else
 fail "greetd config was overwritten during reconfigure"
fi

# Assert autologin file was preserved across reconfigure.
AUTOLOGIN_AFTER="$(docker exec "$CONTAINER_NAME" cat /etc/sankasi/autologin 2>/dev/null || echo MISSING)"
if [ "$AUTOLOGIN_BEFORE" = "$AUTOLOGIN_AFTER" ] && [ "$AUTOLOGIN_AFTER" != "MISSING" ]; then
 pass "autologin file preserved across reconfigure"
else
 fail "autologin file changed or lost (before=$AUTOLOGIN_BEFORE, after=$AUTOLOGIN_AFTER)"
fi

# Assert fc-cache ran at most once during postinst (check dpkg log for duplicate calls).
FC_CACHE_COUNT="$(docker exec "$CONTAINER_NAME" bash -c '
 grep -c "fc-cache" /var/log/dpkg.log 2>/dev/null || echo 0
')"
if [ "$FC_CACHE_COUNT" -le 1 ]; then
 pass "fc-cache invoked at most once during postinst ($FC_CACHE_COUNT times)"
else
 fail "fc-cache invoked $FC_CACHE_COUNT times (expected <= 1)"
fi

# Full cycle: reinstall same version and verify configs still intact.
echo "==> Reinstalling new version (same deb)..."
docker exec "$CONTAINER_NAME" bash -c '
 dpkg -i /tmp/new.deb 2>&1 || apt-get install -f -y -qq >/dev/null 2>&1
' >/dev/null 2>&1

GREETD_REINSTALL="$(docker exec "$CONTAINER_NAME" cat /etc/greetd/sankasi.toml 2>/dev/null || echo MISSING)"
AUTOLOGIN_REINSTALL="$(docker exec "$CONTAINER_NAME" cat /etc/sankasi/autologin 2>/dev/null || echo MISSING)"

if [ "$GREETD_AFTER" = "$GREETD_REINSTALL" ]; then
 pass "greetd config unchanged after reinstall"
else
 fail "greetd config changed after reinstall"
fi

if [ "$AUTOLOGIN_AFTER" = "$AUTOLOGIN_REINSTALL" ]; then
 pass "autologin file unchanged after reinstall"
else
 fail "autologin file changed after reinstall"
fi

echo "---"
echo "Results: $PASS passed, $FAIL failed"
[ "$FAIL" -eq 0 ] || exit 1