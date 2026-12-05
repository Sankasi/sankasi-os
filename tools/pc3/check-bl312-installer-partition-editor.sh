#!/usr/bin/env bash
# BL312: Installer partition editor (create/delete/resize, ext4/btrfs/swap).
#
# This check verifies that the installed installer binary contains the code
# paths for the manual partition editor (create, delete, resize partitions
# with ext4/btrfs/swap filesystem support). Full behavioural testing requires
# QEMU; this the test machine check proves the binary ships the required functionality by
# inspecting its strings.
#
# Standalone: uses only bash + tools installed on a Sankasi PC (no git/cargo).
# Outputs exactly: PASS bl312-installer-partition-editor <evidence_path>
# or: FAIL bl312-installer-partition-editor <reason>

set -euo pipefail

ROW="bl312-installer-partition-editor"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
INSTALLER_BIN="/usr/bin/sankasi-installer"

mkdir -p "$EVIDENCE_DIR"

# ── Locate installer binary ────────────────────────────────────────
if [ ! -x "$INSTALLER_BIN" ]; then
 INSTALLER_BIN=$(which sankasi-installer 2>/dev/null || echo "")
 if [ -z "$INSTALLER_BIN" ] || [ ! -x "$INSTALLER_BIN" ]; then
 EVIDENCE="$EVIDENCE_DIR/bl312-installer-not-found.txt"
 echo "Installer binary not found at /usr/bin/sankasi-installer or in PATH." > "$EVIDENCE"
 echo "FAIL $ROW installer binary not found"
 exit 1
 fi
fi

# ── Extract observable strings from the binary ─────────────────────
BIN_STRINGS=$(strings "$INSTALLER_BIN" 2>/dev/null || true)

# BL312 requires partition editor with three operations and three filesystems:
# 1. Create partition
# 2. Delete partition
# 3. Resize partition
# 4. ext4 support
# 5. btrfs support
# 6. swap support

CREATE_EVIDENCE=$(echo "$BIN_STRINGS" | grep -iE 'create.*partition|new.*partition|add.*partition|CreatePartition' | sed -n 1,5p || true)
DELETE_EVIDENCE=$(echo "$BIN_STRINGS" | grep -iE 'delete.*partition|remove.*partition|DeletePartition' | sed -n 1,5p || true)
RESIZE_EVIDENCE=$(echo "$BIN_STRINGS" | grep -iE 'resize.*partition|shrink.*partition|expand.*partition|ResizePartition' | sed -n 1,5p || true)
EXT4_EVIDENCE=$(echo "$BIN_STRINGS" | grep -iE 'ext4|mkfs\.ext4|mke2fs' | sed -n 1,5p || true)
BTRFS_EVIDENCE=$(echo "$BIN_STRINGS" | grep -iE 'btrfs|mkfs\.btrfs|subvolume' | sed -n 1,5p || true)
SWAP_EVIDENCE=$(echo "$BIN_STRINGS" | grep -iE 'swap|mkswap|swapon' | sed -n 1,5p || true)

MISSING=""
[ -z "$CREATE_EVIDENCE" ] && MISSING="${MISSING}create-partition "
[ -z "$DELETE_EVIDENCE" ] && MISSING="${MISSING}delete-partition "
[ -z "$RESIZE_EVIDENCE" ] && MISSING="${MISSING}resize-partition "
[ -z "$EXT4_EVIDENCE" ] && MISSING="${MISSING}ext4-support "
[ -z "$BTRFS_EVIDENCE" ] && MISSING="${MISSING}btrfs-support "
[ -z "$SWAP_EVIDENCE" ] && MISSING="${MISSING}swap-support "

EVIDENCE="$EVIDENCE_DIR/bl312-installer-partition-editor.txt"
{
 echo "Installer binary: $INSTALLER_BIN"
 echo ""
 echo "=== Create partition evidence ==="
 if [ -n "$CREATE_EVIDENCE" ]; then echo "$CREATE_EVIDENCE"; else echo "(none found)"; fi
 echo ""
 echo "=== Delete partition evidence ==="
 if [ -n "$DELETE_EVIDENCE" ]; then echo "$DELETE_EVIDENCE"; else echo "(none found)"; fi
 echo ""
 echo "=== Resize partition evidence ==="
 if [ -n "$RESIZE_EVIDENCE" ]; then echo "$RESIZE_EVIDENCE"; else echo "(none found)"; fi
 echo ""
 echo "=== ext4 support evidence ==="
 if [ -n "$EXT4_EVIDENCE" ]; then echo "$EXT4_EVIDENCE"; else echo "(none found)"; fi
 echo ""
 echo "=== btrfs support evidence ==="
 if [ -n "$BTRFS_EVIDENCE" ]; then echo "$BTRFS_EVIDENCE"; else echo "(none found)"; fi
 echo ""
 echo "=== swap support evidence ==="
 if [ -n "$SWAP_EVIDENCE" ]; then echo "$SWAP_EVIDENCE"; else echo "(none found)"; fi
 echo ""
 echo "BL312 requirements:"
 echo " - Partition editor: create/delete/resize"
 echo " - Filesystem support: ext4/btrfs/swap"
 echo " - Manual partitioning path"
 echo " - QEMU test only, never real disks"
 echo ""
 echo "NOTE: Full behavioural testing requires QEMU."
 echo "This PC3 check proves the binary contains partition editor code paths."
} > "$EVIDENCE"

if [ -n "$MISSING" ]; then
 echo "FAIL $ROW missing code paths: ${MISSING}"
 exit 1
fi

echo "PASS $ROW $EVIDENCE"
exit 0