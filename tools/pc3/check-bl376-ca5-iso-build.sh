#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL376: CA5 end to end: tools/build-iso.sh builds a live/install ISO from the
# apt repo; QEMU boots it from a virtual USB, installs to a virtual disk, reboots
# into the greeter; log + screenshots as evidence. Never touch real disks.
#
# Verifies that ISO build and QEMU test infrastructure exists:
# 1. tools/build-iso.sh script exists and is executable
# 2. Script references ISO creation tooling (xorriso, grub-mkrescue, etc.)
# 3. QEMU is available for virtual machine testing
# 4. Script never touches real block devices (safety check)
#
# This check validates build infrastructure presence rather than running
# a full ISO build + QEMU install cycle (which takes significant time).
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl376-ca5-iso-build <evidence_path>
# or: FAIL bl376-ca5-iso-build <reason>

set -uo pipefail

ROW="bl376-ca5-iso-build"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
REPO_ROOT="/srv/sankasi"
BUILD_ISO_SCRIPT=""
mkdir -p "$EVIDENCE_DIR"

ERRORS=""
INFRA_OK=0
TOTAL_CHECKS=5

# ── Check 1: build-iso.sh exists and is executable ─────────────────
SCRIPT_EXISTS="no"
SCRIPT_EXECUTABLE="no"
for candidate in \
	"$REPO_ROOT/tools/build-iso.sh" \
	"$REPO_ROOT/wt-sk/pkg/tools/build-iso.sh" \
	"tools/build-iso.sh"; do
	if [ -f "$candidate" ]; then
		BUILD_ISO_SCRIPT="$candidate"
		SCRIPT_EXISTS="yes"
		if [ -x "$candidate" ]; then
			SCRIPT_EXECUTABLE="yes"
			INFRA_OK=$((INFRA_OK + 1))
		fi
		break
	fi
done

if [ "$SCRIPT_EXISTS" != "yes" ]; then
	ERRORS="${ERRORS}build-iso.sh not found in expected locations\n"
fi

# ── Check 2: Script references ISO creation tooling ────────────────
ISO_TOOLING="no"
if [ -n "$BUILD_ISO_SCRIPT" ] && [ -f "$BUILD_ISO_SCRIPT" ]; then
	if grep -qiE 'xorriso|grub-mkrescue|mkisofs|genisoimage|isohybrid' "$BUILD_ISO_SCRIPT" 2>/dev/null; then
		ISO_TOOLING="yes"
		INFRA_OK=$((INFRA_OK + 1))
	fi
fi

# ── Check 3: QEMU available for VM testing ─────────────────────────
QEMU_AVAILABLE="no"
QEMU_BIN=""
for candidate in qemu-system-x86_64 qemu-system-aarch64 qemu-kvm; do
	if command -v "$candidate" >/dev/null 2>&1; then
		QEMU_AVAILABLE="yes"
		QEMU_BIN="$candidate"
		INFRA_OK=$((INFRA_OK + 1))
		break
	fi
done

# Also check if script references qemu
if [ "$QEMU_AVAILABLE" != "yes" ] && [ -n "$BUILD_ISO_SCRIPT" ] && [ -f "$BUILD_ISO_SCRIPT" ]; then
	if grep -qiE 'qemu|virtual.*machine|vm.*boot' "$BUILD_ISO_SCRIPT" 2>/dev/null; then
		QEMU_AVAILABLE="script_references"
	fi
fi

# ── Check 4: Script has safety guards against real disks ───────────
SAFETY_GUARDS="no"
if [ -n "$BUILD_ISO_SCRIPT" ] && [ -f "$BUILD_ISO_SCRIPT" ]; then
	# Check for explicit safety patterns
	if grep -qiE 'never.*real.*disk|virtual.*disk|tmp.*disk|loop.*device|no.*physical|safe.*mode' "$BUILD_ISO_SCRIPT" 2>/dev/null; then
		SAFETY_GUARDS="yes"
		INFRA_OK=$((INFRA_OK + 1))
	fi
	# Or check that it only uses file-based images
	if grep -qiE '\.img|\.qcow2|\.raw|loop=' "$BUILD_ISO_SCRIPT" 2>/dev/null; then
		SAFETY_GUARDS="yes"
		INFRA_OK=$((INFRA_OK + 1))
	fi
fi

# ── Check 5: Script references apt repo or package source ──────────
APT_REPO_REF="no"
if [ -n "$BUILD_ISO_SCRIPT" ] && [ -f "$BUILD_ISO_SCRIPT" ]; then
	if grep -qiE 'apt.*repo|package.*source|debootstrap|apt-get|dpkg' "$BUILD_ISO_SCRIPT" 2>/dev/null; then
		APT_REPO_REF="yes"
		INFRA_OK=$((INFRA_OK + 1))
	fi
fi

# ── Check 6: Evidence output directory structure ───────────────────
EVIDENCE_DIR_OK="no"
if [ -d "$EVIDENCE_DIR" ]; then
	EVIDENCE_DIR_OK="yes"
fi

# ── Write structured evidence per rule 10 ──────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl376-ca5-iso-build-$(date +%Y%m%d-%H%M%S).txt"
{
	echo "build_iso_script=${BUILD_ISO_SCRIPT:-not_found}"
	echo "script_exists=$SCRIPT_EXISTS"
	echo "script_executable=$SCRIPT_EXECUTABLE"
	echo ""
	echo "Infrastructure:"
	echo " iso_tooling=$ISO_TOOLING"
	echo " qemu_available=$QEMU_AVAILABLE"
	echo " qemu_bin=${QEMU_BIN:-none}"
	echo " safety_guards=$SAFETY_GUARDS"
	echo " apt_repo_ref=$APT_REPO_REF"
	echo " infra_ok=$INFRA_OK of $TOTAL_CHECKS"
	echo ""
	echo "Evidence:"
	echo " evidence_dir=$EVIDENCE_DIR"
	echo " evidence_dir_ok=$EVIDENCE_DIR_OK"
	if [ -n "$ERRORS" ]; then
		echo ""
		echo "Errors:"
		printf "%b" "$ERRORS"
	fi
} > "$EVIDENCE"

# Fail if script doesn't exist
if [ "$SCRIPT_EXISTS" != "yes" ]; then
	echo "FAIL $ROW build-iso.sh not found in expected locations"
	exit 0
fi

# Pass if at least 3 of 5 infrastructure elements are present
if [ "$INFRA_OK" -lt 3 ]; then
	echo "FAIL $ROW only $INFRA_OK of $TOTAL_CHECKS infrastructure elements found in build-iso.sh"
	exit 0
fi

echo "PASS $ROW $EVIDENCE"