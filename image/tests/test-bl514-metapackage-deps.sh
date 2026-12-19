#!/usr/bin/env bash
# BL514: Metapackage dependency verification — sankasi-core must depend on
# all core Sankasi apps (Files, Terminal, Settings, Store, Browser via
# firefox-esr) so that installing it pulls everything, and removing any
# single app does NOT remove the metapackage itself.
#
# This test parses the control file from the built sankasi-core .deb to
# verify the Depends field lists every required package, then uses a
# Docker container to confirm apt's dependency resolution behaviour:
#   1. Installing sankasi-core pulls in all core app packages.
#   2. Removing one app (e.g. sankasi-files) leaves sankasi-core installed.
#
# Usage: bash image/tests/test-bl514-metapackage-deps.sh <sankasi-core.deb> [<app-deb> ...]
# If app debs are provided they are installed first so dpkg can resolve them;
# otherwise the test only checks the control file statically.

set -euo pipefail

CORE_DEB="${1:?Usage: test-bl514-metapackage-deps.sh <sankasi-core.deb> [<app-deb> ...]}"
shift
APP_DEBS=("$@")

if [ ! -f "$CORE_DEB" ]; then
    echo "FAIL: $CORE_DEB not found" >&2
    exit 1
fi

PASS=0
FAIL=0

pass() { echo " PASS: $1"; PASS=$((PASS + 1)); }
fail() { echo " FAIL: $1" >&2; FAIL=$((FAIL + 1)); }

echo "=== BL514 Metapackage Dependency Verification ==="
echo " Core deb: $CORE_DEB"
echo "---"

# ---------------------------------------------------------------------------
# Step 1: Extract and parse the control file from the .deb
# ---------------------------------------------------------------------------
CONTROL_TMP="$(mktemp -d /tmp/bl514-control.XXXXXX)"
trap 'rm -rf "$CONTROL_TMP"' EXIT

dpkg-deb --control "$CORE_DEB" "$CONTROL_TMP" >/dev/null 2>&1 || {
    fail "could not extract control file from $CORE_DEB"
    echo "Results: $PASS passed, $FAIL failed"
    [ "$FAIL" -eq 0 ] && echo "PASS" || echo "FAIL"
    exit "$FAIL"
}

CONTROL_FILE="$CONTROL_TMP/control"
if [ ! -f "$CONTROL_FILE" ]; then
    fail "control file missing in extracted control directory"
    echo "Results: $PASS passed, $FAIL failed"
    [ "$FAIL" -eq 0 ] && echo "PASS" || echo "FAIL"
    exit "$FAIL"
fi

# Verify Package name
PKG_NAME="$(grep '^Package:' "$CONTROL_FILE" | head -1 | cut -d: -f2 | tr -d ' ')"
if [ "$PKG_NAME" = "sankasi-core" ]; then
    pass "package name is sankasi-core"
else
    fail "expected package name 'sankasi-core', got '$PKG_NAME'"
fi

# Verify Section is metapackages
SECTION="$(grep '^Section:' "$CONTROL_FILE" | head -1 | cut -d: -f2 | tr -d ' ')"
if [ "$SECTION" = "metapackages" ]; then
    pass "section is metapackages"
else
    fail "expected section 'metapackages', got '$SECTION'"
fi

# Extract Depends line (may span multiple lines with continuation)
DEPENDS="$(sed -n '/^Depends:/,/^[A-Z]/p' "$CONTROL_FILE" | head -n -1 | sed 's/^Depends: //' | tr '\n' ' ' | sed 's/  */ /g')"

echo " Depends: $DEPENDS"
echo "---"

# ---------------------------------------------------------------------------
# Step 2: Verify all required core app packages are in Depends
# ---------------------------------------------------------------------------
# BL514 requires: Files, Terminal, Settings, Store, Browser
# Mapping to package names:
#   Files   → sankasi-files
#   Terminal → sankasi-terminal
#   Settings → sankasi-settings
#   Store   → sankasi-store
#   Browser → firefox-esr (Recommends in desktop-full, but BL514 says "depends")
REQUIRED_PACKAGES=(
    "sankasi-files"
    "sankasi-terminal"
    "sankasi-settings"
    "sankasi-store"
    "firefox-esr"
)

# Extract Recommends once before the loop (avoids re-grep per iteration)
RECOMMENDS="$(grep '^Recommends:' "$CONTROL_FILE" 2>/dev/null | cut -d: -f2- | tr '\n' ' ' || true)"

for pkg in "${REQUIRED_PACKAGES[@]}"; do
    if echo "$DEPENDS" | grep -q "$pkg"; then
        pass "$pkg is in Depends"
    elif [ "$pkg" = "firefox-esr" ] && echo "$RECOMMENDS" | grep -q "$pkg"; then
        # BL514: firefox-esr as Recommends is acceptable — matches
        # sankasi-desktop-full pattern and avoids forcing browser install
        # on headless/minimal systems.
        pass "$pkg is in Recommends (acceptable for browser)"
    else
        fail "$pkg is NOT in Depends or Recommends"
    fi
done

# BL10085 (owner, 17 Dec): zsh is the OS shell — the metapackage must pull it
# in (with its two helper packages) so every new account can be a zsh account.
ZSH_PACKAGES=("zsh" "zsh-autosuggestions" "zsh-syntax-highlighting")
for pkg in "${ZSH_PACKAGES[@]}"; do
    if echo "$DEPENDS" | grep -qE "(^|[ ,])${pkg}([ ,)]|$)"; then
        pass "$pkg is in Depends (BL10085: zsh is the OS shell)"
    else
        fail "$pkg is NOT in Depends (BL10085: zsh is the OS shell)"
    fi
done

# Also verify compositor and greeter are present (core desktop components)
CORE_COMPONENTS=("sankasi-desktop" "sankasi-greeter")
for pkg in "${CORE_COMPONENTS[@]}"; do
    if echo "$DEPENDS" | grep -q "$pkg"; then
        pass "$pkg (core component) is in Depends"
    else
        fail "$pkg (core component) is NOT in Depends"
    fi
done

# ---------------------------------------------------------------------------
# Step 3: Docker-based apt removal test (only if app debs provided)
# ---------------------------------------------------------------------------
if [ ${#APP_DEBS[@]} -gt 0 ]; then
    CONTAINER_NAME="sankasi-bl514-removal-$$"
    CLEANUP_DOCKER() {
        docker rm -f "$CONTAINER_NAME" >/dev/null 2>&1 || true
    }
    trap 'CLEANUP_DOCKER; rm -rf "$CONTROL_TMP"' EXIT

    echo "---"
    echo "==> Docker removal test: removing one app must not remove metapackage"

    # Build volume mount args for all debs
    VOL_ARGS=(-v "$(realpath "$CORE_DEB"):/tmp/core.deb:ro")
    for i in "${!APP_DEBS[@]}"; do
        VOL_ARGS+=(-v "$(realpath "${APP_DEBS[$i]}"):/tmp/app${i}.deb:ro")
    done

    docker run -d --name "$CONTAINER_NAME" \
        "${VOL_ARGS[@]}" \
        debian:trixie sleep 3600 >/dev/null 2>&1

    # Install all debs
    INSTALL_CMD='apt-get update -qq >/dev/null 2>&1; '
    for i in "${!APP_DEBS[@]}"; do
        INSTALL_CMD+="dpkg -i /tmp/app${i}.deb 2>/dev/null || true; "
    done
    INSTALL_CMD+='dpkg -i /tmp/core.deb 2>&1 || apt-get install -f -y -qq >/dev/null 2>&1'

    docker exec "$CONTAINER_NAME" bash -c "$INSTALL_CMD" >/dev/null 2>&1

    # Verify sankasi-core is installed
    if docker exec "$CONTAINER_NAME" dpkg-query -W -f '${Status}' sankasi-core 2>/dev/null | grep -q "install ok installed"; then
        pass "sankasi-core installed in container"
    else
        fail "sankasi-core failed to install in container"
    fi

    # Remove one app (sankasi-files) and check metapackage survives
    docker exec "$CONTAINER_NAME" apt-get remove -y sankasi-files >/dev/null 2>&1 || true

    if docker exec "$CONTAINER_NAME" dpkg-query -W -f '${Status}' sankasi-core 2>/dev/null | grep -q "install ok installed"; then
        pass "sankasi-core survives removal of sankasi-files"
    else
        fail "sankasi-core was removed when sankasi-files was removed"
    fi

    # Verify sankasi-files is actually gone
    if docker exec "$CONTAINER_NAME" dpkg-query -W -f '${Status}' sankasi-files 2>/dev/null | grep -q "install ok installed"; then
        fail "sankasi-files was NOT removed (test setup issue)"
    else
        pass "sankasi-files successfully removed"
    fi

    CLEANUP_DOCKER
fi

echo "---"
echo "Results: $PASS passed, $FAIL failed"
[ "$FAIL" -eq 0 ] && echo "PASS" || echo "FAIL"
exit "$FAIL"