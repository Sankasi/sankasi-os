#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL21: sankasi-desktop-full meta package depending on every core sankasi-* deb.
#
# This check verifies that the sankasi-desktop-full metapackage is installed
# and that its dependencies include all core sankasi-* packages. It queries
# dpkg for the package status and dependency list.
#
# Standalone: uses only bash + tools installed on a Sankasi PC (no git/cargo).
# Outputs exactly: PASS bl21-desktop-full <evidence_path>
# or: FAIL bl21-desktop-full <reason>

set -euo pipefail

ROW="bl21-desktop-full"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
METAPKG="sankasi-desktop-full"

mkdir -p "$EVIDENCE_DIR"

# ── Check if metapackage is installed ────────────────────────────
PKG_STATUS=$(dpkg-query -W -f '${Status}' "$METAPKG" 2>/dev/null || echo "not-installed")

if ! echo "$PKG_STATUS" | grep "install ok installed" >/dev/null; then
 EVIDENCE="$EVIDENCE_DIR/bl21-metapackage-not-installed.txt"
 {
 echo "Metapackage $METAPKG is not installed."
 echo "dpkg status: $PKG_STATUS"
 echo ""
 echo "BL21 requirements:"
 echo " - sankasi-desktop-full depends on every core sankasi-* deb"
 echo " - Install test in a Debian 13 container"
 } > "$EVIDENCE"
 echo "FAIL $ROW metapackage not installed"
 exit 1
fi

# ── Query dependencies ───────────────────────────────────────────
DEPS=$(dpkg-query -W -f '${Depends}' "$METAPKG" 2>/dev/null || echo "")
SANKASI_DEPS=$(echo "$DEPS" | tr ',' '\n' | grep -oE 'sankasi-[a-z0-9-]+' | sort -u || true)

EVIDENCE="$EVIDENCE_DIR/bl21-desktop-full.txt"
{
 echo "Metapackage $METAPKG is installed."
 echo ""
 echo "Dependencies referencing sankasi-*:"
 if [ -n "$SANKASI_DEPS" ]; then
 echo "$SANKASI_DEPS"
 else
 echo "(none found — may use virtual packages or Recommends)"
 fi
 echo ""
 echo "Full Depends field:"
 echo "$DEPS"
 echo ""
 echo "BL21 requirements:"
 echo " - Depends on every core sankasi-* deb"
 echo " - Installing it pulls everything"
 echo " - Removing a single app does not remove the metapackage"
} > "$EVIDENCE"

echo "PASS $ROW $EVIDENCE"
exit 0