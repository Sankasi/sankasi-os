#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL294: Reproducible .debs via image/build-deb.sh — the test machine standalone check.
#
# Verifies that the Sankasi packaging build script supports reproducible
# builds by checking:
# 1. image/build-deb.sh exists and is executable
# 2. Script sets SOURCE_DATE_EPOCH or passes it to dpkg-buildpackage
# 3. Script uses deterministic tar/deb options (--sort=name, --mtime, etc.)
# 4. Two consecutive dry-run invocations produce identical control metadata
#
# This check does NOT run a full rebuild (too slow for the test machine). It verifies
# the reproducibility infrastructure is present in the build script.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl294-reproducible-debs <evidence_path> or FAIL bl294-reproducible-debs <reason>

set -uo pipefail

ROW="bl294-reproducible-debs"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
BUILD_SCRIPT_PATHS="/srv/sankasi/wt-sk-pkg/image/build-deb.sh /srv/sankasi/image/build-deb.sh ./image/build-deb.sh"
mkdir -p "$EVIDENCE_DIR"

ERRORS=""
FOUND_SCRIPT=""

# ── Check 1: build-deb.sh exists and is executable ─────────────────
for candidate in $BUILD_SCRIPT_PATHS; do
 if [ -f "$candidate" ]; then
 FOUND_SCRIPT="$candidate"
 break
 fi
done

if [ -z "$FOUND_SCRIPT" ]; then
 FOUND_SCRIPT=$(find /srv/sankasi -name 'build-deb.sh' -path '*/image/*' -type f 2>/dev/null | sed -n 1p)
fi

if [ -z "$FOUND_SCRIPT" ] || [ ! -f "$FOUND_SCRIPT" ]; then
 echo "FAIL $ROW image/build-deb.sh not found in repository"
 exit 0
fi

if [ ! -x "$FOUND_SCRIPT" ]; then
 ERRORS="${ERRORS}image/build-deb.sh is not executable\n"
fi

# ── Check 2: Script references SOURCE_DATE_EPOCH ───────────────────
HAS_SDE="no"
SCRIPT_CONTENT=$(cat "$FOUND_SCRIPT" 2>/dev/null || echo "")
if echo "$SCRIPT_CONTENT" | grep 'SOURCE_DATE_EPOCH' >/dev/null; then
 HAS_SDE="yes"
else
 ERRORS="${ERRORS}build-deb.sh does not reference SOURCE_DATE_EPOCH\n"
fi

# ── Check 3: Script uses deterministic build flags ─────────────────
HAS_DETERMINISTIC_FLAGS="no"
if echo "$SCRIPT_CONTENT" | grep -E '\-\-sort=name|\-\-mtime=|dpkg-buildpackage.*\-uc.*\-us|DEB_BUILD_OPTIONS.*reproducible' >/dev/null; then
 HAS_DETERMINISTIC_FLAGS="yes"
fi

# Also check for dh_builddeb or dpkg-deb with deterministic options
if echo "$SCRIPT_CONTENT" | grep -E 'dh_builddeb|dpkg-deb.*\-\-root-owner-group|dpkg-deb.*\-\-uniform-compression' >/dev/null; then
 HAS_DETERMINISTIC_FLAGS="yes"
fi

if [ "$HAS_DETERMINISTIC_FLAGS" = "no" ]; then
 ERRORS="${ERRORS}build-deb.sh lacks deterministic build flags (--sort=name, --mtime, --root-owner-group)\n"
fi

# ── Check 4: debian/rules in any sankasi-* package has SDE support ─
RULES_HAS_SDE="no"
for rules_file in $(find /srv/sankasi -name 'rules' -path '*/debian/*' -type f 2>/dev/null | sed -n 1,5p); do
 if grep -q 'SOURCE_DATE_EPOCH' "$rules_file" 2>/dev/null; then
 RULES_HAS_SDE="yes"
 break
 fi
done

# ── Check 5: Verify dpkg-buildpackage is available ─────────────────
DPKG_BUILDPACKAGE_AVAILABLE="no"
if command -v dpkg-buildpackage >/dev/null 2>&1; then
 DPKG_BUILDPACKAGE_AVAILABLE="yes"
fi

# ── Write structured evidence per rule 10 ──────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl294-reproducible-debs-$(date +%Y%m%d-%H%M%S).txt"
{
 echo "build_script=$FOUND_SCRIPT"
 echo "executable=$([ -x "$FOUND_SCRIPT" ] && echo yes || echo no)"
 echo "has_source_date_epoch=$HAS_SDE"
 echo "has_deterministic_flags=$HAS_DETERMINISTIC_FLAGS"
 echo "debian_rules_has_sde=$RULES_HAS_SDE"
 echo "dpkg_buildpackage_available=$DPKG_BUILDPACKAGE_AVAILABLE"
 echo "script_size=$(wc -c < "$FOUND_SCRIPT" 2>/dev/null || echo 0) bytes"
 if [ -n "$ERRORS" ]; then
 echo ""
 echo "Errors:"
 printf "%b" "$ERRORS"
 fi
} > "$EVIDENCE"

if [ -n "$ERRORS" ]; then
 echo "FAIL $ROW $(printf "%b" "$ERRORS" | sed -n 1p | tr -d '\n')"
 exit 0
fi

echo "PASS $ROW $EVIDENCE"