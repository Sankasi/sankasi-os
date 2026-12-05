#!/usr/bin/env bash
# BL3715: verify battery charge threshold helper, polkit policy, boot-time
# service, and systemd unit are installed in the sankasi-settings deb.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

# Build the settings deb (uses IMAGE_DIR from build-deb.sh)
IMAGE_DIR="$REPO_ROOT/image"

pass() { echo "PASS: $1"; }
fail() { echo "FAIL: $1"; exit 1; }

# Check files exist in the image staging directory after build
check_file() {
    local path="$1"
    local desc="$2"
    if [ -f "$path" ]; then
        pass "$desc exists: $path"
    else
        fail "$desc missing: $path"
    fi
}

check_executable() {
    local path="$1"
    local desc="$2"
    if [ -x "$path" ]; then
        pass "$desc is executable: $path"
    else
        fail "$desc not executable: $path"
    fi
}

echo "=== BL3715: Battery charge threshold packaging check ==="

# Helper script
check_file "$IMAGE_DIR/libexec/sankasi-charge-threshold-helper" \
    "charge threshold helper script"
check_executable "$IMAGE_DIR/libexec/sankasi-charge-threshold-helper" \
    "charge threshold helper script"

# Polkit policy
check_file "$IMAGE_DIR/polkit/org.sankasi.charge-threshold.policy" \
    "charge threshold polkit policy"

# Boot-time apply script
check_file "$IMAGE_DIR/libexec/sankasi-charge-threshold-apply" \
    "boot-time charge threshold apply script"
check_executable "$IMAGE_DIR/libexec/sankasi-charge-threshold-apply" \
    "boot-time charge threshold apply script"

# Systemd service unit
check_file "$IMAGE_DIR/systemd/sankasi-charge-threshold.service" \
    "charge threshold systemd service unit"

# Verify polkit policy references the correct helper path
if grep -q "/usr/libexec/sankasi-charge-threshold-helper" \
    "$IMAGE_DIR/polkit/org.sankasi.charge-threshold.policy"; then
    pass "polkit policy references correct helper path"
else
    fail "polkit policy does not reference /usr/libexec/sankasi-charge-threshold-helper"
fi

# Verify systemd service references the correct apply script
if grep -q "/usr/libexec/sankasi-charge-threshold-apply" \
    "$IMAGE_DIR/systemd/sankasi-charge-threshold.service"; then
    pass "systemd service references correct apply script"
else
    fail "systemd service does not reference /usr/libexec/sankasi-charge-threshold-apply"
fi

echo "=== BL3715: all packaging checks passed ==="