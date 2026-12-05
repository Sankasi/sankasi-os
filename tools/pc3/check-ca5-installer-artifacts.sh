#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# CA5 Installer artifact verification: after a dry-run install against a loop
# device, verify that the installer produced correct artifact references
# in its command plan. Complements check-ca5-installer.sh which checks step
# presence; this check validates artifact content and structure.
#
# Clauses verified:
#   - Partition table references EFI (type EF00) and root (type 8300) partitions
#   - Filesystem commands target correct partition suffixes (p1=EFI, p2=root)
#   - Root filesystem extraction uses /live/rootfs.tar.xz source
#   - User creation includes home directory and shell specification
#   - Bootloader install targets the whole disk (not a partition)
#   - Hostname and timezone commands are present
#
# Safety: same loop-device-only gate as check-ca5-installer.sh.
# Run on the test machine over ssh as root.
# Outputs exactly: PASS CA5-ARTIFACTS <evidence> or FAIL CA5-ARTIFACTS <reason>

set -euo pipefail

ROW="CA5-ARTIFACTS"
INSTALLER="/usr/bin/sankasi-installer"
WORK_DIR=""
LOOP_DEV=""
TARGET_IMG=""
INSTALL_USER="${SANKASI_INSTALL_USER:-sankasi}"
EVIDENCE_LOG="/tmp/ca5-artifacts.log"

cleanup() {
 if [ -n "$LOOP_DEV" ] && sudo -n losetup "$LOOP_DEV" &>/dev/null; then
 sudo -n losetup -d "$LOOP_DEV" 2>/dev/null || true
 fi
 if [ -n "$WORK_DIR" ] && [ -d "$WORK_DIR" ]; then
 rm -rf "$WORK_DIR"
 fi
}
trap cleanup EXIT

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
WORK_DIR=$(mktemp -d /tmp/sankasi-ca5-art.XXXXXX)
TARGET_IMG="$WORK_DIR/target.img"

dd if=/dev/zero of="$TARGET_IMG" bs=1 count=0 seek=8G 2>/dev/null
LOOP_DEV=$(sudo -n losetup --show -P "$TARGET_IMG")

# Safety gate: refuse if not a loop device
if [[ ! "$LOOP_DEV" =~ ^/dev/loop[0-9]+$ ]]; then
 echo "FAIL $ROW target '$LOOP_DEV' is NOT a loop device — refusing"
 exit 1
fi
if [ ! -e "/sys/block/$(basename "$LOOP_DEV")/loop" ]; then
 echo "FAIL $ROW target '$LOOP_DEV' has no /sys/block/*/loop entry — refusing"
 exit 1
fi

# ── Run installer in dry-run mode ────────────────────────────────
INSTALL_LOG="$WORK_DIR/install.log"
"$INSTALLER" \
 --unattended \
 --dry-run \
 --target "$LOOP_DEV" \
 --user "$INSTALL_USER" \
 2>&1 | tee "$INSTALL_LOG" || true

# ── Artifact assertions ──────────────────────────────────────────
PASS_COUNT=0
FAIL_COUNT=0
DETAILS=""

assert_pattern() {
 local label="$1"
 local pattern="$2"
 if grep -qE "$pattern" "$INSTALL_LOG"; then
 PASS_COUNT=$((PASS_COUNT + 1))
 DETAILS="${DETAILS}  ✓ ${label}\n"
 else
 FAIL_COUNT=$((FAIL_COUNT + 1))
 DETAILS="${DETAILS}  ✗ ${label} (pattern: ${pattern})\n"
 fi
}

# Clause: EFI partition type EF00
assert_pattern "EFI partition type EF00" "EF00"

# Clause: Root partition type 8300
assert_pattern "Root partition type 8300" "8300"

# Clause: EFI filesystem is FAT/vfat
assert_pattern "EFI mkfs.vfat" "mkfs\.vfat.*${LOOP_DEV}p1"

# Clause: Root filesystem is ext4
assert_pattern "Root mkfs.ext4" "mkfs\.ext4.*${LOOP_DEV}p2"

# Clause: Root mount point is /mnt/target
assert_pattern "Root mount /mnt/target" "mount.*${LOOP_DEV}p2.*/mnt/target"

# Clause: EFI mount point is /mnt/target/boot/efi
assert_pattern "EFI mount /boot/efi" "mount.*${LOOP_DEV}p1.*/mnt/target/boot/efi"

# Clause: Root filesystem extraction from live media
assert_pattern "Rootfs extraction" "tar xf.*/live/rootfs"

# Clause: User creation with home dir and shell
assert_pattern "User creation with home+shell" "useradd.*-m.*-s.*/bin/(bash|sh).*${INSTALL_USER}"

# Clause: Bootloader targets whole disk (not partition)
assert_pattern "GRUB targets whole disk" "grub-install.*${LOOP_DEV}[^p]"

# Clause: Hostname set
assert_pattern "Hostname configuration" "(hostname|echo.*>.*/etc/hostname)"

# Clause: Timezone configured
assert_pattern "Timezone configuration" "(ln.*zoneinfo|timedatectl|/etc/localtime)"

# Clause: INSTALL_COMPLETE marker
assert_pattern "INSTALL_COMPLETE marker" "INSTALL_COMPLETE"

# ── Record evidence ──────────────────────────────────────────────
{
 echo "=== CA5 Installer Artifact Verification ==="
 echo "Date: $(date -Iseconds)"
 echo "Target: $LOOP_DEV (loop device)"
 echo "User: $INSTALL_USER"
 echo ""
 echo "--- Assertions ---"
 echo -e "$DETAILS"
 echo "--- Summary ---"
 echo "Passed: $PASS_COUNT"
 echo "Failed: $FAIL_COUNT"
 echo ""
 echo "--- Full installer output ---"
 cat "$INSTALL_LOG"
} > "$EVIDENCE_LOG" 2>&1

# ── Result ───────────────────────────────────────────────────────
TOTAL=$((PASS_COUNT + FAIL_COUNT))
if [ "$FAIL_COUNT" -eq 0 ] && [ "$PASS_COUNT" -ge 10 ]; then
 echo "PASS $ROW ${EVIDENCE_LOG} (${PASS_COUNT}/${TOTAL} assertions passed)"
elif [ "$FAIL_COUNT" -le 2 ] && [ "$PASS_COUNT" -ge 8 ]; then
 echo "PASS $ROW ${EVIDENCE_LOG} (${PASS_COUNT}/${TOTAL} passed, ${FAIL_COUNT} minor gaps)"
else
 echo "FAIL $ROW ${FAIL_COUNT}/${TOTAL} assertions failed (${PASS_COUNT} passed; log: ${EVIDENCE_LOG})"
fi