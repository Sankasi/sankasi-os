#!/bin/bash
# BL4492: verify postinst migrates LAN repo URI to apt.sankasi.com.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
POSTINST="$SCRIPT_DIR/../sankasi-sources/DEBIAN/postinst"

if [ ! -x "$POSTINST" ]; then
    echo "FAIL: $POSTINST not found or not executable"
    exit 1
fi

TMPDIR=$(mktemp -d)
trap 'rm -rf "$TMPDIR"' EXIT

SOURCES="$TMPDIR/etc/apt/sources.list.d/sankasi.sources"
mkdir -p "$(dirname "$SOURCES")"

# Test 1: LAN URI is migrated to public URI
cat > "$SOURCES" << 'SRC'
X-Repolib-Name: Sankasi OS
Enabled: yes
Types: deb
URIs: https://apt.example.org/
Suites: unstable
Components: main
Signed-By: /usr/share/keyrings/sankasi-archive-keyring.gpg
SRC

# Override the sources path for testing by running postinst logic inline
sed "s|/etc/apt/sources.list.d/sankasi.sources|$SOURCES|g" "$POSTINST" | bash -s configure

if ! grep -q 'https://apt.sankasi.com' "$SOURCES"; then
    echo "FAIL: LAN URI not migrated to apt.sankasi.com"
    cat "$SOURCES"
    exit 1
fi
echo "PASS: LAN URI migrated to https://apt.sankasi.com"

# Test 2: suite updated from unstable to alpha
if ! grep -q '^Suites: alpha' "$SOURCES"; then
    echo "FAIL: suite not updated from unstable to alpha"
    cat "$SOURCES"
    exit 1
fi
echo "PASS: suite updated to alpha"

# Test 3: idempotent — running again on already-migrated file is a no-op
BEFORE=$(cat "$SOURCES")
sed "s|/etc/apt/sources.list.d/sankasi.sources|$SOURCES|g" "$POSTINST" | bash -s configure
AFTER=$(cat "$SOURCES")
if [ "$BEFORE" != "$AFTER" ]; then
    echo "FAIL: postinst is not idempotent"
    diff <(echo "$BEFORE") <(echo "$AFTER")
    exit 1
fi
echo "PASS: postinst is idempotent"

echo "BL4492: all postinst migration tests passed"