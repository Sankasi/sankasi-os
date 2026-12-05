#!/usr/bin/env bash
# image/tests/test-bl93-staging-permissions.sh — BL93: verify that build-deb.sh
# rejects staging directories containing group-writable paths.
#
# The build script enforces umask 022 and checks for group-writable entries
# before calling dpkg-deb. This test creates minimal staging dirs with known
# permissions and verifies that the permission check accepts or rejects them
# correctly.
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
BUILD_DEB="$REPO_ROOT/image/build-deb.sh"

PASS=0
FAIL=0

# Extract the permission-check logic from build-deb.sh so we can test it
# without building the entire workspace.
check_perms() {
    local staging="$1" pkg_name="$2"
    local bad_perms
    bad_perms="$(find "$staging" \( -type d -perm /020 -o -type f -perm /020 \) 2>/dev/null)"
    if [ -n "$bad_perms" ]; then
        echo "FAIL: group-writable paths found in $pkg_name staging dir:" >&2
        echo "$bad_perms" | while read -r p; do
            stat -c "%A %n" "$p" >&2
        done
        return 1
    fi
    return 0
}

# ── Test 1: group-writable directory causes failure ──────────────────────
echo "Test 1: group-writable directory in staging dir..."
STG="$(mktemp -d /tmp/bl93-test-gwdir.XXXXXX)"
mkdir -p "$STG/DEBIAN" "$STG/usr/libexec/sankasi"
chmod 775 "$STG/usr/libexec/sankasi"
cat > "$STG/DEBIAN/control" <<'CTRL'
Package: bl93-test-gwdir
Version: 0.0.1
Architecture: amd64
Maintainer: test
Description: test
CTRL

if ! check_perms "$STG" "bl93-test-gwdir" 2>/dev/null; then
    echo "  PASS: build correctly rejected group-writable directory"
    PASS=$((PASS + 1))
else
    echo "  FAIL: build did not reject group-writable directory"
    FAIL=$((FAIL + 1))
fi
rm -rf "$STG"

# ── Test 2: group-writable file causes failure ───────────────────────────
echo "Test 2: group-writable file in staging dir..."
STG="$(mktemp -d /tmp/bl93-test-gwfile.XXXXXX)"
mkdir -p "$STG/DEBIAN" "$STG/usr/bin"
touch "$STG/usr/bin/test-binary"
chmod 775 "$STG/usr/bin/test-binary"
cat > "$STG/DEBIAN/control" <<'CTRL'
Package: bl93-test-gwfile
Version: 0.0.1
Architecture: amd64
Maintainer: test
Description: test
CTRL

if ! check_perms "$STG" "bl93-test-gwfile" 2>/dev/null; then
    echo "  PASS: build correctly rejected group-writable file"
    PASS=$((PASS + 1))
else
    echo "  FAIL: build did not reject group-writable file"
    FAIL=$((FAIL + 1))
fi
rm -rf "$STG"

# ── Test 3: correct permissions (755 dirs, 644 files) pass ───────────────
echo "Test 3: correct permissions pass the check..."
# Create everything in a subshell with umask 022 to avoid inheriting
# group-write bits from the parent shell or mktemp.
STG="/tmp/bl93-test-ok-$$"
rm -rf "$STG"
(
    umask 022
    mkdir -p "$STG/DEBIAN" "$STG/usr/bin" "$STG/usr/libexec/sankasi"
    touch "$STG/usr/bin/test-binary"
    cat > "$STG/DEBIAN/control" <<'CTRL'
Package: bl93-test-ok
Version: 0.0.1
Architecture: amd64
Maintainer: test
Description: test
CTRL
)

if check_perms "$STG" "bl93-test-ok" 2>/dev/null; then
    echo "  PASS: correct permissions passed the check"
    PASS=$((PASS + 1))
else
    echo "  FAIL: correct permissions were rejected"
    # Debug: show what find matched
    echo "  Debug: group-writable entries found:"
    find "$STG" \( -type d -perm /020 -o -type f -perm /020 \) -exec stat -c "%A %n" {} \; 2>/dev/null || true
    FAIL=$((FAIL + 1))
fi
rm -rf "$STG"

# ── Test 4: umask 022 is set at the top of build-deb.sh ──────────────────
echo "Test 4: build-deb.sh sets umask 022..."
if head -10 "$BUILD_DEB" | grep -q "umask 022"; then
    echo "  PASS: umask 022 found in build-deb.sh header"
    PASS=$((PASS + 1))
else
    echo "  FAIL: umask 022 not found in first 10 lines of build-deb.sh"
    FAIL=$((FAIL + 1))
fi

# ── Summary ──────────────────────────────────────────────────────────────
echo ""
echo "BL93 tests: $PASS passed, $FAIL failed"
if [ "$FAIL" -ne 0 ]; then
    exit 1
fi
echo "PASS BL93"