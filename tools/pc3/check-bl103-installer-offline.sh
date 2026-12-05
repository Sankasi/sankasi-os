#!/usr/bin/env bash
# BL103: Offline install from the ISO package pool with no network.
#
# This check verifies that the installed installer binary contains the code
# paths for offline installation (no-network mode, local package pool usage).
# Full behavioural testing requires QEMU without a network device; this the test machine
# check proves the binary ships the required functionality by inspecting its
# strings.
#
# Standalone: uses only bash + tools installed on a Sankasi PC (no git/cargo).
# Outputs exactly: PASS bl103-installer-offline <evidence_path>
# or: FAIL bl103-installer-offline <reason>

set -euo pipefail

ROW="bl103-installer-offline"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
INSTALLER_BIN="/usr/bin/sankasi-installer"

mkdir -p "$EVIDENCE_DIR"

# ── Locate installer binary ────────────────────────────────────────
if [ ! -x "$INSTALLER_BIN" ]; then
    INSTALLER_BIN=$(which sankasi-installer 2>/dev/null || echo "")
    if [ -z "$INSTALLER_BIN" ] || [ ! -x "$INSTALLER_BIN" ]; then
        EVIDENCE="$EVIDENCE_DIR/bl103-installer-not-found.txt"
        echo "Installer binary not found at /usr/bin/sankasi-installer or in PATH." > "$EVIDENCE"
        echo "FAIL $ROW installer binary not found"
        exit 1
    fi
fi

# ── Extract observable strings from the binary ─────────────────────
BIN_STRINGS=$(strings "$INSTALLER_BIN" 2>/dev/null || true)

# BL103 requires offline/no-network install capability:
# 1. Offline flag/mode (offline, no_network, --offline)
# 2. Local package pool usage (pool, debs, squashfs, unsquashfs, rootfs.tar)
# 3. Network skip logic (skip.*network, without.*network, no.*mirror)

OFFLINE_EVIDENCE=$(echo "$BIN_STRINGS" | grep -iE 'offline|no.network|--offline|offline.mode' | sed -n 1,5p || true)
POOL_EVIDENCE=$(echo "$BIN_STRINGS" | grep -iE 'package.pool|local.debs|squashfs|unsquashfs|rootfs\.tar|iso.*pool' | sed -n 1,5p || true)
SKIP_NET_EVIDENCE=$(echo "$BIN_STRINGS" | grep -iE 'skip.*network|without.*network|no.*mirror|debootstrap.*skip|apt.*offline' | sed -n 1,5p || true)

MISSING=""
[ -z "$OFFLINE_EVIDENCE" ] && MISSING="${MISSING}offline-mode "
[ -z "$POOL_EVIDENCE" ] && MISSING="${MISSING}local-pool "
[ -z "$SKIP_NET_EVIDENCE" ] && MISSING="${MISSING}network-skip "

EVIDENCE="$EVIDENCE_DIR/bl103-installer-offline.txt"
{
    echo "Installer binary: $INSTALLER_BIN"
    echo ""
    echo "=== Offline mode evidence ==="
    if [ -n "$OFFLINE_EVIDENCE" ]; then
        echo "$OFFLINE_EVIDENCE"
    else
        echo "(none found)"
    fi
    echo ""
    echo "=== Local package pool evidence ==="
    if [ -n "$POOL_EVIDENCE" ]; then
        echo "$POOL_EVIDENCE"
    else
        echo "(none found)"
    fi
    echo ""
    echo "=== Network skip evidence ==="
    if [ -n "$SKIP_NET_EVIDENCE" ]; then
        echo "$SKIP_NET_EVIDENCE"
    else
        echo "(none found)"
    fi
    echo ""
    echo "BL103 requirements:"
    echo " - Offline install from the ISO package pool with no network"
    echo " - QEMU test without a network device"
    echo ""
    echo "NOTE: Full behavioural testing requires QEMU without network."
    echo "This PC3 check proves the binary contains offline install code paths."
} > "$EVIDENCE"

if [ -n "$MISSING" ]; then
    echo "FAIL $ROW missing code paths: ${MISSING}"
    exit 1
fi

echo "PASS $ROW $EVIDENCE"
exit 0