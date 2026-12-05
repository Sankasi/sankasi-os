#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL22: lintian clean for every sankasi-* deb.
#
# This check verifies that lintian is available and that installed
# sankasi-* packages pass lintian with no errors (warnings are listed
# in docs/packaging.md per the backlog spec). It runs lintian against
# each installed sankasi-* package and reports results.
#
# Standalone: uses only bash + tools installed on a Sankasi PC (no git/cargo).
# Outputs exactly: PASS bl22-lintian-clean <evidence_path>
# or: FAIL bl22-lintian-clean <reason>

set -euo pipefail

ROW="bl22-lintian-clean"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"

mkdir -p "$EVIDENCE_DIR"

# ── Check lintian is available ───────────────────────────────────
if ! command -v lintian >/dev/null 2>&1; then
 EVIDENCE="$EVIDENCE_DIR/bl22-lintian-not-found.txt"
 echo "lintian not found in PATH. Install lintian to run this check." > "$EVIDENCE"
 echo "FAIL $ROW lintian not installed"
 exit 1
fi

# ── Find installed sankasi-* packages ────────────────────────────
PKGS=$(dpkg-query -W -f '${Package}\n' 'sankasi-*' 2>/dev/null | sort -u || true)

if [ -z "$PKGS" ]; then
 EVIDENCE="$EVIDENCE_DIR/bl22-no-sankasi-packages.txt"
 echo "No sankasi-* packages found installed via dpkg-query." > "$EVIDENCE"
 echo "FAIL $ROW no sankasi-* packages installed"
 exit 1
fi

# ── Run lintian on each package ──────────────────────────────────
ERRORS=0
WARNINGS=0
LINTIAN_OUTPUT=""

for pkg in $PKGS; do
 RESULT=$(lintian --no-tag-display-limit "$pkg" 2>&1 || true)
 PKG_ERRORS=$(echo "$RESULT" | grep -c "^E:" || true)
 PKG_WARNINGS=$(echo "$RESULT" | grep -c "^W:" || true)
 ERRORS=$((ERRORS + PKG_ERRORS))
 WARNINGS=$((WARNINGS + PKG_WARNINGS))
 if [ -n "$RESULT" ]; then
 LINTIAN_OUTPUT="${LINTIAN_OUTPUT}--- ${pkg} ---\n${RESULT}\n\n"
 fi
done

EVIDENCE="$EVIDENCE_DIR/bl22-lintian-clean.txt"
{
 echo "Packages checked: $(echo "$PKGS" | wc -w)"
 echo "Total errors: $ERRORS"
 echo "Total warnings: $WARNINGS"
 echo ""
 if [ -n "$LINTIAN_OUTPUT" ]; then
 echo "Lintian output:"
 echo -e "$LINTIAN_OUTPUT"
 else
 echo "No lintian output (all packages clean)."
 fi
 echo ""
 echo "BL22 requirements:"
 echo " - lintian clean for every sankasi-* deb"
 echo " - Errors fixed"
 echo " - Warnings listed in docs/packaging.md"
} > "$EVIDENCE"

if [ "$ERRORS" -gt 0 ]; then
 echo "FAIL $ROW $ERRORS lintian errors across $(echo "$PKGS" | wc -w) packages"
 exit 1
fi

echo "PASS $ROW $EVIDENCE"
exit 0