#!/bin/bash
# BL552: Persistent journal configuration audit — verifies that the journald
# dropin config sets Storage=persistent, has size limits, and is installed
# by both build scripts into the correct directory.
#
# Usage: bash image/tests/test-bl552-journald-persistent.sh
# Exit 0 = PASS, exit 1 = FAIL with details.

set -uo pipefail

ROW="BL552"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
CONF="$REPO_ROOT/image/systemd-dropin/journald-persistent.conf"
FAIL=0

echo "=== $ROW PERSISTENT JOURNAL CONFIG AUDIT ==="
echo ""

# Step 1: Config file must exist.
if [ ! -f "$CONF" ]; then
    echo "FAIL: $CONF does not exist"
    exit 1
fi
echo "PASS: config file exists at $CONF"

# Step 2: Storage=persistent must be set.
if grep -q '^Storage=persistent' "$CONF"; then
    echo "PASS: Storage=persistent is set"
else
    echo "FAIL: Storage=persistent not found in $CONF"
    FAIL=1
fi

# Step 3: SystemMaxUse must be set (size limit).
if grep -qE '^SystemMaxUse=[0-9]+[KMG]' "$CONF"; then
    echo "PASS: SystemMaxUse size limit is set"
else
    echo "FAIL: SystemMaxUse not found in $CONF"
    FAIL=1
fi

# Step 4: Compress=yes must be set.
if grep -q '^Compress=yes' "$CONF"; then
    echo "PASS: Compress=yes is set"
else
    echo "FAIL: Compress=yes not found in $CONF"
    FAIL=1
fi

# Step 5: Both build scripts must install the dropin to journald.conf.d.
for script in build-deb.sh build-unified-deb.sh; do
    path="$REPO_ROOT/image/$script"
    if grep -q 'journald-persistent.conf' "$path"; then
        echo "PASS: $script installs journald-persistent.conf"
    else
        echo "FAIL: $script does not install journald-persistent.conf"
        FAIL=1
    fi
done

# Step 6: Build scripts must create /var/log/journal directory.
for script in build-deb.sh build-unified-deb.sh; do
    path="$REPO_ROOT/image/$script"
    if grep -q '/var/log/journal' "$path"; then
        echo "PASS: $script creates /var/log/journal"
    else
        echo "FAIL: $script does not create /var/log/journal"
        FAIL=1
    fi
done

echo ""
if [ $FAIL -eq 0 ]; then
    echo "=== $ROW PASS ==="
    exit 0
else
    echo "=== $ROW FAIL ==="
    exit 1
fi