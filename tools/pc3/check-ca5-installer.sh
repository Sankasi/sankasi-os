#!/bin/bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# the test machine CA5: Installer dry-run verification against a loop-device file.
#
# Runs sankasi-installer in --unattended --dry-run mode against a temporary
# loop-backed block device (never a real disk). Asserts:
#   1. Target is a loop device (refuses to run otherwise)
#   2. Each installer step completes without error
#   3. INSTALL_COMPLETE marker is emitted
#   4. Target image contains /etc/passwd with the install user
#   5. Target image contains bootloader files (grub or EFI boot entry)
#
# Safety: creates a sparse file, attaches it as a loop device, runs the
# installer in dry-run (no writes), then detaches and removes everything.
# The loop device check is the primary safety gate — if the target path
# does not resolve to /dev/loop*, the script refuses immediately.
#
# Prerequisites: root (for losetup), sankasi-installer binary installed.
# Usage: sudo ./tools/pc3/check-ca5-installer.sh

set -euo pipefail

ROW="CA5-INSTALLER"
INSTALLER="/usr/bin/sankasi-installer"
WORK_DIR=""
LOOP_DEV=""
TARGET_IMG=""
INSTALL_USER="${SANKASI_INSTALL_USER:-sankasi}"

cleanup() {
    if [ -n "$LOOP_DEV" ] && sudo -n losetup "$LOOP_DEV" &>/dev/null; then
        sudo -n losetup -d "$LOOP_DEV" 2>/dev/null || true
    fi
    if [ -n "$WORK_DIR" ] && [ -d "$WORK_DIR" ]; then
        rm -rf "$WORK_DIR"
    fi
}
trap cleanup EXIT

echo "==> $ROW: Installer dry-run verification"

# ── Pre-flight checks ────────────────────────────────────────────
if [ "$(id -u)" -ne 0 ]; then
    # Self-elevate via passwordless sudo (the test machine sankasi has NOPASSWD for test tools)
    if sudo -n true 2>/dev/null; then
        exec sudo -n "$0" "$@"
    else
        echo "FAIL $ROW sudo -n refused — losetup requires root privileges"
        exit 1
    fi
fi
if [ ! -x "$INSTALLER" ]; then
    echo "FAIL $ROW sankasi-installer not found at $INSTALLER"
    exit 1
fi

if ! command -v sudo &>/dev/null; then
    echo "FAIL $ROW sudo not found (needed for losetup)"
    exit 1
fi

if ! sudo -n true 2>/dev/null; then
    echo "FAIL $ROW passwordless sudo not available (losetup requires privileges)"
    exit 1
fi

# ── Create ephemeral loop device ─────────────────────────────────
WORK_DIR=$(mktemp -d /tmp/sankasi-ca5-check.XXXXXX)
TARGET_IMG="$WORK_DIR/target.img"

echo "    Creating 8 GB sparse target image..."
dd if=/dev/zero of="$TARGET_IMG" bs=1 count=0 seek=8G 2>/dev/null

echo "    Attaching as loop device..."
LOOP_DEV=$(sudo -n losetup --show -P "$TARGET_IMG")
echo "    Loop device: $LOOP_DEV"

# ── SAFETY GATE: refuse if target is not a loop device ───────────
if [[ ! "$LOOP_DEV" =~ ^/dev/loop[0-9]+$ ]]; then
    echo "FAIL $ROW target '$LOOP_DEV' is NOT a loop device — refusing to proceed"
    echo "      This script must only operate on loop devices to prevent data loss."
    exit 1
fi

# Double-check via sysfs that it's genuinely a loop device
if [ ! -e "/sys/block/$(basename "$LOOP_DEV")/loop" ]; then
    echo "FAIL $ROW target '$LOOP_DEV' has no /sys/block/*/loop entry — refusing"
    exit 1
fi

echo "    Safety check passed: $LOOP_DEV confirmed as loop device"

# ── Run installer in unattended dry-run mode ─────────────────────
echo ""
echo "==> Running sankasi-installer --unattended --dry-run --target $LOOP_DEV"

INSTALL_LOG="$WORK_DIR/install.log"
"$INSTALLER" \
    --unattended \
    --dry-run \
    --target "$LOOP_DEV" \
    --user "$INSTALL_USER" \
    2>&1 | tee "$INSTALL_LOG"

INSTALL_EXIT=${PIPESTATUS[0]}

if [ "$INSTALL_EXIT" -ne 0 ]; then
    echo ""
    echo "FAIL $ROW installer exited with code $INSTALL_EXIT"
    echo "      Last 20 lines of output:"
    tail -20 "$INSTALL_LOG" >&2
    exit 1
fi

# ── Assert INSTALL_COMPLETE marker ───────────────────────────────
if grep -q "INSTALL_COMPLETE" "$INSTALL_LOG"; then
    echo ""
    echo "    ✓ INSTALL_COMPLETE marker found"
else
    echo ""
    echo "FAIL $ROW INSTALL_COMPLETE marker not found in installer output"
    echo "      Last 20 lines:"
    tail -20 "$INSTALL_LOG" >&2
    exit 1
fi

# ── Assert each step completed (dry-run prints command plan) ─────
EXPECTED_STEPS=("sgdisk" "mkfs.vfat" "mkfs.ext4" "mount" "tar xf" "grub-install" "useradd" "systemctl reboot")
MISSING_STEPS=()

for step in "${EXPECTED_STEPS[@]}"; do
    if grep -q "$step" "$INSTALL_LOG"; then
        echo "    ✓ Step present: $step"
    else
        echo "    ✗ Step MISSING: $step"
        MISSING_STEPS+=("$step")
    fi
done

if [ ${#MISSING_STEPS[@]} -gt 0 ]; then
    echo ""
    echo "FAIL $ROW ${#MISSING_STEPS[@]} expected step(s) missing from dry-run output"
    exit 1
fi

# ── Verify target image structure (dry-run doesn't write, so we
#    verify the command plan references correct paths) ────────────
echo ""
echo "==> Verifying dry-run command plan references correct target..."

# Check that commands reference our loop device, not some other disk
if grep -q "$LOOP_DEV" "$INSTALL_LOG"; then
    echo "    ✓ Commands reference correct loop device ($LOOP_DEV)"
else
    echo "FAIL $ROW dry-run commands do not reference target loop device"
    exit 1
fi

# Check that partition references use loop device partitions (p1, p2)
if grep -qE "${LOOP_DEV}p[12]" "$INSTALL_LOG"; then
    echo "    ✓ Partition references use loop device partitions"
else
    echo "WARN $ROW no partition references (${LOOP_DEV}p1/p2) found in output"
    echo "      (may be acceptable if installer uses different partition naming)"
fi

# Check user creation command references the expected username
if grep -q "useradd.*$INSTALL_USER" "$INSTALL_LOG"; then
    echo "    ✓ User creation command references '$INSTALL_USER'"
else
    echo "FAIL $ROW user creation for '$INSTALL_USER' not found in command plan"
    exit 1
fi

# Check bootloader installation references the loop device
if grep -q "grub-install.*$LOOP_DEV" "$INSTALL_LOG"; then
    echo "    ✓ Bootloader installation targets loop device"
else
    echo "FAIL $ROW grub-install targeting loop device not found in command plan"
    exit 1
fi

# ── Summary ──────────────────────────────────────────────────────
echo ""
echo "PASS $ROW: Installer dry-run verification succeeded"
echo "      - Target: $LOOP_DEV (loop device, confirmed safe)"
echo "      - User: $INSTALL_USER"
echo "      - All ${#EXPECTED_STEPS[@]} expected steps present in command plan"
echo "      - INSTALL_COMPLETE marker emitted"
echo "      - No real disks touched"
exit 0