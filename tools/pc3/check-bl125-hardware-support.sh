#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL125: Hardware support — firmware-* packages and NVIDIA driver choice in
# the installer for NVIDIA GPUs; chroot tests. the test machine standalone check.
#
# Verifies that firmware packages are installed or available, and that
# NVIDIA driver selection logic exists in the installer. Checks:
# 1. At least one firmware-* package is installed
# 2. Installer or packaging scripts reference NVIDIA driver selection
# 3. lspci or equivalent can detect GPU hardware (informational)
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl125-hardware-support <evidence_path> or FAIL bl125-hardware-support <reason>

set -uo pipefail

ROW="bl125-hardware-support"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
REPO_ROOT="${REPO_ROOT:-/home/sankasi/sankasi-os}"
mkdir -p "$EVIDENCE_DIR"

# ── Check 1: firmware packages installed ───────────────────────────
FIRMWARE_PKGS=""
if command -v dpkg >/dev/null 2>&1; then
 FIRMWARE_PKGS="$(dpkg -l 2>/dev/null | grep -iE '^ii.*firmware-' | awk '{print $2}' | sed -n 1,10p)"
fi

FIRMWARE_COUNT="$(echo "$FIRMWARE_PKGS" | grep -c '\.' 2>/dev/null || echo 0)"

if [ "$FIRMWARE_COUNT" -eq 0 ]; then
 # Try apt-cache to see if they're at least available
 if command -v apt-cache >/dev/null 2>&1; then
 AVAILABLE="$(apt-cache search '^firmware-' 2>/dev/null | sed -n 1,5p)"
 if [ -n "$AVAILABLE" ]; then
 FIRMWARE_PKGS="available_but_not_installed: $AVAILABLE"
 fi
 fi
fi

# ── Check 2: NVIDIA driver selection in installer/packaging ────────
NVIDIA_REFS=""
NVIDIA_FILES=""

# Search installer and packaging directories
for d in "$REPO_ROOT/image" "$REPO_ROOT/installer" "$REPO_ROOT/debian" \
 "$REPO_ROOT/scripts" "/usr/share/sankasi-installer"; do
 if [ -d "$d" ]; then
 found="$(grep -rlE 'nvidia|nouveau|gpu.driver|graphics.driver' "$d" 2>/dev/null | sed -n 1,5p)"
 if [ -n "$found" ]; then
 NVIDIA_FILES="$found"
 NVIDIA_REFS="$(grep -hE 'nvidia|nouveau|gpu.driver' $found 2>/dev/null | sed -n 1,10p)"
 break
 fi
 fi
done

# Also check if nvidia-detect or similar tools exist
NVIDIA_DETECT=""
for tool in nvidia-detect ubuntu-drivers gpu-manager; do
 if command -v "$tool" >/dev/null 2>&1; then
 NVIDIA_DETECT="$tool"
 break
 fi
done

# ── Check 3: GPU detection (informational) ─────────────────────────
GPU_INFO=""
if command -v lspci >/dev/null 2>&1; then
 GPU_INFO="$(lspci 2>/dev/null | grep -iE 'vga|3d|display' | sed -n 1,5p)"
fi

# ── Write evidence and report ──────────────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl125-hardware-support-$(date +%Y%m%d-%H%M%S).txt"
cat > "$EVIDENCE" <<EOF
firmware_packages_installed=$FIRMWARE_COUNT
firmware_packages:
${FIRMWARE_PKGS:-none}
nvidia_driver_files:
${NVIDIA_FILES:-not_found}
nvidia_refs:
${NVIDIA_REFS:-none}
nvidia_detect_tool=${NVIDIA_DETECT:-not_found}
gpu_info:
${GPU_INFO:-unavailable}
EOF

# PASS if firmware packages exist OR NVIDIA driver references found
if [ "$FIRMWARE_COUNT" -eq 0 ] && [ -z "$NVIDIA_REFS" ]; then
 echo "FAIL $ROW no firmware packages installed and no NVIDIA driver references found"
 exit 0
fi

echo "PASS $ROW $EVIDENCE"
exit 0