#!/usr/bin/env bash
# image/tests/test-apt-repo-publish.sh — verify that publish-apt.sh regenerates
# the Packages index with the new version and produces a valid GPG signature.
#
# This is the SB6/AS5 acceptance test: every build must publish to the signed
# apt repo so the test machine upgrades via apt-get update && apt-get upgrade.
#
# Usage: ./test-apt-repo-publish.sh [deb1 deb2 ...]
#   If no debs are given, uses the latest sankasi-core from the release dir.
set -euo pipefail

APT_DIR="/srv/sankasi/apt"
KEY_DIR="/srv/sankasi/apt-key"
RELEASE_DIR="/srv/sankasi/release/sankasi"
SUITE="unstable"
COMPONENT="main"
ARCH="amd64"
PUBLISH_SCRIPT="$(dirname "$0")/../publish-apt.sh"

PASS=0
FAIL=0

pass() { echo "PASS: $1"; PASS=$((PASS + 1)); }
fail() { echo "FAIL: $1" >&2; FAIL=$((FAIL + 1)); }

echo "=== Apt Repo Publish Test ==="

# --- Precondition: publish script exists and is executable ---
if [ ! -x "$PUBLISH_SCRIPT" ]; then
    fail "publish-apt.sh not found or not executable at $PUBLISH_SCRIPT"
    echo "=== Results: $PASS passed, $FAIL failed ==="
    exit 1
fi
pass "publish-apt.sh exists and is executable"

# --- Precondition: apt repo is initialised ---
if [ ! -d "$APT_DIR/dists/$SUITE" ]; then
    fail "apt repo not initialised at $APT_DIR (no dists/$SUITE)"
    echo "=== Results: $PASS passed, $FAIL failed ==="
    exit 1
fi
pass "apt repo initialised at $APT_DIR"

# --- Collect debs to publish ---
DEBS=("$@")
if [ ${#DEBS[@]} -eq 0 ]; then
    LATEST="$(ls -t "$RELEASE_DIR"/sankasi-core_*.deb 2>/dev/null | head -1)"
    if [ -z "$LATEST" ]; then
        fail "no .deb found in $RELEASE_DIR and none specified"
        echo "=== Results: $PASS passed, $FAIL failed ==="
        exit 1
    fi
    DEBS=("$LATEST")
    echo "==> Auto-selected: $(basename "$LATEST")"
fi

# Extract expected version from the first deb.
EXPECTED_VERSION="$(dpkg-deb -f "${DEBS[0]}" Version)"
echo "==> Expected version in index: $EXPECTED_VERSION"

# --- Record Packages mtime before publish ---
PACKAGES_FILE="$APT_DIR/dists/$SUITE/$COMPONENT/binary-$ARCH/Packages"
MTIME_BEFORE=""
if [ -f "$PACKAGES_FILE" ]; then
    MTIME_BEFORE="$(stat -c %Y "$PACKAGES_FILE")"
fi

# --- Run publish ---
echo ""
echo "--- Running publish-apt.sh ---"
bash "$PUBLISH_SCRIPT" "${DEBS[@]}"
echo ""

# --- Test 1: Packages index was regenerated (mtime changed) ---
if [ -f "$PACKAGES_FILE" ]; then
    MTIME_AFTER="$(stat -c %Y "$PACKAGES_FILE")"
    if [ -n "$MTIME_BEFORE" ] && [ "$MTIME_AFTER" != "$MTIME_BEFORE" ]; then
        pass "Packages index was regenerated (mtime changed)"
    elif [ -z "$MTIME_BEFORE" ]; then
        pass "Packages index was created (did not exist before)"
    else
        fail "Packages index mtime unchanged — was it really regenerated?"
    fi
else
    fail "Packages index not found at $PACKAGES_FILE"
fi

# --- Test 2: Packages index contains the expected version ---
if grep -q "^Version: ${EXPECTED_VERSION}$" "$PACKAGES_FILE" 2>/dev/null; then
    pass "Packages index contains version $EXPECTED_VERSION"
else
    fail "Packages index does NOT contain version $EXPECTED_VERSION"
fi

# --- Test 3: InRelease exists and has a valid GPG signature ---
INRELEASE="$APT_DIR/dists/$SUITE/InRelease"
if [ -f "$INRELEASE" ]; then
    if GNUPGHOME="$KEY_DIR" gpg --batch --verify "$INRELEASE" >/dev/null 2>&1; then
        pass "InRelease has valid GPG signature"
    else
        fail "InRelease GPG signature verification FAILED"
    fi
else
    fail "InRelease file not found at $INRELEASE"
fi

# --- Test 4: Release.gpg exists ---
RELEASE_GPG="$APT_DIR/dists/$SUITE/Release.gpg"
if [ -f "$RELEASE_GPG" ]; then
    pass "Release.gpg detached signature exists"
else
    fail "Release.gpg not found at $RELEASE_GPG"
fi

# --- Test 5: Pool contains the published deb ---
for deb in "${DEBS[@]}"; do
    BASENAME="$(basename "$deb")"
    if [ -f "$APT_DIR/pool/$COMPONENT/$BASENAME" ]; then
        pass "Pool contains $BASENAME"
    else
        fail "Pool missing $BASENAME"
    fi
done

echo ""
echo "=== Results: $PASS passed, $FAIL failed ==="
[ "$FAIL" -eq 0 ] || exit 1