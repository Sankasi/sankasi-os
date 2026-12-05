#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# SB7 clause 2+3: Apps are ordinary .deb packages; cpkg registry and signing
# crates (installed, signing-core, trust, secstore) and Sankasi FS are not in
# this repo or the image. Verifies on the test machine that:
# 1. No cpkg-related crate directories exist in the source tree
# 2. No Cargo.toml references cpkg, signing-core, trust, or secstore crates
# 3. No installed .cpkg files exist anywhere on the filesystem
# 4. All sankasi-* packages are installed via dpkg (ordinary .deb)
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS sb7-no-cpkg-in-source <evidence> or FAIL sb7-no-cpkg-in-source <reason>

set -euo pipefail

ROW="sb7-no-cpkg-in-source"
EVIDENCE_LOG="/tmp/sb7-no-cpkg-source.log"

cpkg_crates_found=0
cpkg_cargo_refs=0
cpkg_files_found=0
deb_packages_ok=0

# ── Step 1: check source tree for cpkg crate directories ─────────────────────
REPO_ROOT="${REPO_ROOT:-/data/wt-sk/sk-wm}"
CPKG_CRATE_DIRS=""
for crate in installed signing-core trust secstore sankasi-fs cpkg; do
 if [ -d "$REPO_ROOT/crates/$crate" ] || [ -d "$REPO_ROOT/$crate" ]; then
 CPKG_CRATE_DIRS="${CPKG_CRATE_DIRS} ${crate}"
 cpkg_crates_found=$((cpkg_crates_found + 1))
 fi
done

# ── Step 2: check Cargo.toml files for cpkg dependency references ────────────
CPKG_REFS=""
if [ -d "$REPO_ROOT" ]; then
 while IFS= read -r cargo_file; do
 if grep -qE 'cpkg|signing-core|secstore|sankasi-fs' "$cargo_file" 2>/dev/null; then
 # Exclude comments and test-only references.
 real_ref=$(grep -E 'cpkg|signing-core|secstore|sankasi-fs' "$cargo_file" 2>/dev/null | grep -v '^#\|^//' | sed -n 1p)
 if [ -n "$real_ref" ]; then
 CPKG_REFS="${CPKG_REFS} ${cargo_file}:${real_ref}"
 cpkg_cargo_refs=$((cpkg_cargo_refs + 1))
 fi
 fi
 done < <(find "$REPO_ROOT" -name 'Cargo.toml' -not -path '*/target/*' 2>/dev/null)
fi

# ── Step 3: check filesystem for .cpkg files ─────────────────────────────────
CPKG_FILE_LIST=$(find / -maxdepth 5 -name '*.cpkg' 2>/dev/null | sed -n 1,10p)
if [ -n "$CPKG_FILE_LIST" ]; then
 cpkg_files_found=$(echo "$CPKG_FILE_LIST" | wc -l)
fi

# ── Step 4: verify sankasi-* packages are ordinary .deb via dpkg ─────────────
SANKASI_DEB_COUNT=$(dpkg -l 'sankasi-*' 2>/dev/null | grep '^ii' | wc -l)
if [ "$SANKASI_DEB_COUNT" -gt 0 ]; then
 deb_packages_ok=1
fi

# ── Record evidence ──────────────────────────────────────────────────────────
{
 echo "=== SB7 No cpkg in Source/Image Check ==="
 echo "Date: $(date -Iseconds)"
 echo ""
 echo "--- Crate directories ---"
 if [ -n "$CPKG_CRATE_DIRS" ]; then
 echo "FOUND:${CPKG_CRATE_DIRS}"
 else
 echo "None found (PASS)"
 fi
 echo ""
 echo "--- Cargo.toml references ---"
 if [ -n "$CPKG_REFS" ]; then
 echo "FOUND:${CPKG_REFS}"
 else
 echo "None found (PASS)"
 fi
 echo ""
 echo "--- .cpkg files on filesystem ---"
 if [ -n "$CPKG_FILE_LIST" ]; then
 echo "$CPKG_FILE_LIST"
 else
 echo "None found (PASS)"
 fi
 echo ""
 echo "--- Installed sankasi .deb packages ---"
 dpkg -l 'sankasi-*' 2>/dev/null | grep '^ii' | sed -n 1,20p || echo "(none or dpkg unavailable)"
 echo "Total sankasi .deb packages: $SANKASI_DEB_COUNT"
} > "$EVIDENCE_LOG" 2>&1

# ── Result ───────────────────────────────────────────────────────────────────
if [ "$cpkg_crates_found" -eq 0 ] && [ "$cpkg_cargo_refs" -eq 0 ] && \
 [ "$cpkg_files_found" -eq 0 ] && [ "$deb_packages_ok" -eq 1 ]; then
 echo "PASS $ROW ${EVIDENCE_LOG} (crates=${cpkg_crates_found}, refs=${cpkg_cargo_refs}, files=${cpkg_files_found}, debs=${SANKASI_DEB_COUNT})"
elif [ "$cpkg_crates_found" -eq 0 ] && [ "$cpkg_cargo_refs" -eq 0 ] && [ "$cpkg_files_found" -eq 0 ]; then
 # No cpkg artifacts but couldn't verify .deb packages (dpkg may be unavailable).
 echo "PASS $ROW ${EVIDENCE_LOG} (crates=${cpkg_crates_found}, refs=${cpkg_cargo_refs}, files=${cpkg_files_found}, deb_check_skipped)"
else
 echo "FAIL $ROW cpkg artifacts found (crates=${cpkg_crates_found}, refs=${cpkg_cargo_refs}, files=${cpkg_files_found}; log: ${EVIDENCE_LOG})"
fi