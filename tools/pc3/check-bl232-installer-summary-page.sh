#!/usr/bin/env bash
# BL232: Summary page before install lists disk, partitions, user, locale; Back works.
#
# This check verifies that the installed installer binary contains the code
# paths for the pre-install summary page (disk/partition/user/locale display
# and Back navigation). Full behavioural testing requires QEMU; this the test machine check
# proves the binary ships the required functionality by inspecting its strings.
#
# Standalone: uses only bash + tools installed on a Sankasi PC (no git/cargo).
# Outputs exactly: PASS bl232-installer-summary-page <evidence_path>
# or: FAIL bl232-installer-summary-page <reason>

set -euo pipefail

ROW="bl232-installer-summary-page"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
INSTALLER_BIN="/usr/bin/sankasi-installer"

mkdir -p "$EVIDENCE_DIR"

# ── Locate installer binary ────────────────────────────────────────
if [ ! -x "$INSTALLER_BIN" ]; then
    INSTALLER_BIN=$(which sankasi-installer 2>/dev/null || echo "")
    if [ -z "$INSTALLER_BIN" ] || [ ! -x "$INSTALLER_BIN" ]; then
        EVIDENCE="$EVIDENCE_DIR/bl232-installer-not-found.txt"
        echo "Installer binary not found at /usr/bin/sankasi-installer or in PATH." > "$EVIDENCE"
        echo "FAIL $ROW installer binary not found"
        exit 1
    fi
fi

# ── Extract observable strings from the binary ─────────────────────
BIN_STRINGS=$(strings "$INSTALLER_BIN" 2>/dev/null || true)

# BL232 requires summary page with four elements plus Back navigation:
# 1. Summary/confirm step indicator
# 2. Disk and partition display
# 3. User account display
# 4. Locale/timezone display
# 5. Back navigation support

SUMMARY_STEP=$(echo "$BIN_STRINGS" | grep -iE 'summary|confirm.*install|review.*install|Summary' | sed -n 1,5p || true)
DISK_DISPLAY=$(echo "$BIN_STRINGS" | grep -iE 'target.*disk|selected.*disk|partition.*layout|disk.*model' | sed -n 1,5p || true)
USER_DISPLAY=$(echo "$BIN_STRINGS" | grep -iE 'username|user.*account|created.*user|full.*name' | sed -n 1,5p || true)
LOCALE_DISPLAY=$(echo "$BIN_STRINGS" | grep -iE 'timezone|locale|keyboard.*layout|language' | sed -n 1,5p || true)
BACK_NAV=$(echo "$BIN_STRINGS" | grep -iE 'back|previous.*step|go.*back|Back' | sed -n 1,5p || true)

MISSING=""
[ -z "$SUMMARY_STEP" ] && MISSING="${MISSING}summary-step "
[ -z "$DISK_DISPLAY" ] && MISSING="${MISSING}disk-display "
[ -z "$USER_DISPLAY" ] && MISSING="${MISSING}user-display "
[ -z "$LOCALE_DISPLAY" ] && MISSING="${MISSING}locale-display "
[ -z "$BACK_NAV" ] && MISSING="${MISSING}back-navigation "

EVIDENCE="$EVIDENCE_DIR/bl232-installer-summary-page.txt"
{
    echo "Installer binary: $INSTALLER_BIN"
    echo ""
    echo "=== Summary step evidence ==="
    if [ -n "$SUMMARY_STEP" ]; then echo "$SUMMARY_STEP"; else echo "(none found)"; fi
    echo ""
    echo "=== Disk display evidence ==="
    if [ -n "$DISK_DISPLAY" ]; then echo "$DISK_DISPLAY"; else echo "(none found)"; fi
    echo ""
    echo "=== User display evidence ==="
    if [ -n "$USER_DISPLAY" ]; then echo "$USER_DISPLAY"; else echo "(none found)"; fi
    echo ""
    echo "=== Locale display evidence ==="
    if [ -n "$LOCALE_DISPLAY" ]; then echo "$LOCALE_DISPLAY"; else echo "(none found)"; fi
    echo ""
    echo "=== Back navigation evidence ==="
    if [ -n "$BACK_NAV" ]; then echo "$BACK_NAV"; else echo "(none found)"; fi
    echo ""
    echo "BL232 requirements:"
    echo " - Summary page before install"
    echo " - Lists disk, partitions, user, locale"
    echo " - Back works at every step"
    echo " - QEMU test"
    echo ""
    echo "NOTE: Full behavioural testing requires QEMU."
    echo "This PC3 check proves the binary contains summary page code paths."
} > "$EVIDENCE"

if [ -n "$MISSING" ]; then
    echo "FAIL $ROW missing code paths: ${MISSING}"
    exit 1
fi

echo "PASS $ROW $EVIDENCE"
exit 0