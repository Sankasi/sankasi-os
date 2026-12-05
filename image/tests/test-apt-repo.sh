#!/usr/bin/env bash
# image/tests/test-apt-repo.sh — verify the Sankasi apt repo is reachable
# and apt-get update succeeds from a clean debian:trixie container.
#
# Requires: docker or podman available on the host, the build host HTTP server
# running on port 8080 (sankasi-repo.service).
set -euo pipefail

REPO_HOST="${SANKASI_REPO_HOST:-host.docker.internal}"
REPO_PORT="${SANKASI_REPO_PORT:-8080}"
KEY_PATH="/srv/sankasi/apt/sankasi-archive-keyring.gpg"

if [ ! -f "$KEY_PATH" ]; then
 echo "FAIL: signing key not found at $KEY_PATH" >&2
 exit 1
fi

CONTAINER_RUNTIME=""
if command -v docker >/dev/null 2>&1; then
 CONTAINER_RUNTIME="docker"
elif command -v podman >/dev/null 2>&1; then
 CONTAINER_RUNTIME="podman"
else
 echo "SKIP: neither docker nor podman available" >&2
 exit 0
fi

echo "==> Testing apt-get update from debian:trixie via $CONTAINER_RUNTIME"
echo "    Repo: http://${REPO_HOST}:${REPO_PORT}/"

# Run apt-get update inside a throwaway container with the signing key mounted.
RESULT=$("$CONTAINER_RUNTIME" run --rm \
 --add-host="host.docker.internal:host-gateway" \
 -v "${KEY_PATH}:/usr/share/keyrings/sankasi-archive-keyring.gpg:ro" \
 debian:trixie-slim \
 sh -c "
  set -e
  cat > /etc/apt/sources.list.d/sankasi.sources <<EOF
Types: deb
URIs: http://${REPO_HOST}:${REPO_PORT}/
Suites: unstable
Components: main
Signed-By: /usr/share/keyrings/sankasi-archive-keyring.gpg
EOF
  apt-get update -qq 2>&1
  # Verify our packages are visible
  apt-cache showpkg sankasi-desktop 2>/dev/null | head -3
 " 2>&1) || {
 echo "FAIL: apt-get update failed in container:" >&2
 echo "$RESULT" >&2
 exit 1
}

if echo "$RESULT" | grep -q 'sankasi-desktop'; then
 echo "PASS: apt-get update succeeded, sankasi-desktop visible in container"
else
 echo "FAIL: apt-get update ran but sankasi-desktop not found in index" >&2
 echo "$RESULT" >&2
 exit 1
fi

# Verify apt-get install --simulate sankasi-core resolves all dependencies
echo ""
echo "==> Testing apt-get install --simulate sankasi-core"
INSTALL_RESULT=$("$CONTAINER_RUNTIME" run --rm \
 --add-host="host.docker.internal:host-gateway" \
 -v "${KEY_PATH}:/usr/share/keyrings/sankasi-archive-keyring.gpg:ro" \
 debian:trixie-slim \
 sh -c "
 set -e
 cat > /etc/apt/sources.list.d/sankasi.sources <<EOF
Types: deb
URIs: http://${REPO_HOST}:${REPO_PORT}/
Suites: unstable
Components: main
Signed-By: /usr/share/keyrings/sankasi-archive-keyring.gpg
EOF
 apt-get update -qq 2>&1 >/dev/null
 apt-get install --simulate -y sankasi-core 2>&1
 " 2>&1) || {
 echo "FAIL: apt-get install --simulate sankasi-core failed:" >&2
 echo "$INSTALL_RESULT" >&2
 exit 1
}

# Check that all 6 component packages are pulled at the same version
EXPECTED_PKGS="sankasi-desktop sankasi-greeter sankasi-terminal sankasi-settings sankasi-files sankasi-store"
ALL_FOUND=true
for pkg in $EXPECTED_PKGS; do
 if ! echo "$INSTALL_RESULT" | grep -q "Inst $pkg"; then
 echo "FAIL: $pkg not resolved by apt-get install sankasi-core" >&2
 ALL_FOUND=false
 fi
done

if [ "$ALL_FOUND" = true ]; then
 # Verify all resolved versions match
 VERSIONS=$(echo "$INSTALL_RESULT" | grep '^Inst sankasi-' | sed 's/.*(\([^)]*\)).*/\1/' | sort -u)
 VERSION_COUNT=$(echo "$VERSIONS" | wc -l)
 if [ "$VERSION_COUNT" -eq 1 ]; then
 echo "PASS: apt-get install sankasi-core resolves all 6 components at same version ($VERSIONS)"
 else
 echo "FAIL: components resolved at different versions:" >&2
 echo "$VERSIONS" >&2
 exit 1
 fi
else
 echo "$INSTALL_RESULT" >&2
 exit 1
fi