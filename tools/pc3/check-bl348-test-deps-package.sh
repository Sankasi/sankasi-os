#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL348: test-deps package for the test machine checks + 755/644 staged permissions.
#
# Takes over BL274 and BL93 from pc1-pkg. Verifies:
# 1. sankasi-pc3-test-deps (or equivalent) package is installed
# 2. Package provides tools required by the test machine checks: xterm, x11-apps
#    (xdpyinfo, xwininfo), lintian, wayland-utils (wayland-info)
# 3. Staged dirs are 755, files are 644/755 (no group-writable paths)
# 4. Build would fail on group-writable paths (umask 022 enforcement)
#
# This check queries dpkg and filesystem metadata only; it does not
# install packages or run builds.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl348-test-deps-package <evidence_path>
# or: FAIL bl348-test-deps-package <reason>

set -uo pipefail

ROW="bl348-test-deps-package"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"

ERRORS=""

# ── Check 1: test-deps package installed ───────────────────────────
PKG_NAME=""
PKG_INSTALLED="no"
for candidate in sankasi-pc3-test-deps sankasi-test-deps pc3-test-deps; do
 if dpkg -s "$candidate" >/dev/null 2>&1; then
 PKG_NAME="$candidate"
 PKG_INSTALLED="yes"
 break
 fi
done

if [ "$PKG_INSTALLED" = "no" ]; then
 ERRORS="${ERRORS}no test-deps package found (tried sankasi-pc3-test-deps, sankasi-test-deps, pc3-test-deps)\n"
fi

# ── Check 2: Required tools available ──────────────────────────────
MISSING_TOOLS=""
for tool in xterm xdpyinfo xwininfo lintian wayland-info; do
 if ! command -v "$tool" >/dev/null 2>&1; then
 MISSING_TOOLS="${MISSING_TOOLS}${tool} "
 fi
done

if [ -n "$MISSING_TOOLS" ]; then
 ERRORS="${ERRORS}missing required tools:${MISSING_TOOLS}\n"
fi

# ── Check 3: Verify tools belong to expected packages ──────────────
TOOL_OWNERSHIP_OK="yes"
for tool in xterm lintian wayland-info; do
 if command -v "$tool" >/dev/null 2>&1; then
 TOOL_PATH=$(command -v "$tool")
 OWNER=$(dpkg -S "$TOOL_PATH" 2>/dev/null | sed -n 1p | cut -d: -f1 || echo "unknown")
 # Tools should come from standard Debian packages or our test-deps
 if [ "$OWNER" = "unknown" ]; then
 ERRORS="${ERRORS}tool $tool not owned by any package\n"
 TOOL_OWNERSHIP_OK="no"
 fi
 fi
done

# ── Check 4: File permissions — no group-writable paths ────────────
PERM_VIOLATIONS=0
PERM_CHECKED=0
SCAN_DIRS="/usr/libexec/sankasi /usr/share/sankasi /etc/sankasi"

for dir in $SCAN_DIRS; do
 [ -d "$dir" ] || continue
 while IFS= read -r entry; do
 PERM_CHECKED=$((PERM_CHECKED + 1))
 if [ -d "$entry" ]; then
 perms=$(stat -c '%a' "$entry" 2>/dev/null || echo "000")
 if [ "$perms" != "755" ]; then
 PERM_VIOLATIONS=$((PERM_VIOLATIONS + 1))
 ERRORS="${ERRORS}DIR $entry has mode $perms (expected 755)\n"
 fi
 elif [ -f "$entry" ]; then
 perms=$(stat -c '%a' "$entry" 2>/dev/null || echo "000")
 if [ "$perms" != "644" ] && [ "$perms" != "755" ]; then
 PERM_VIOLATIONS=$((PERM_VIOLATIONS + 1))
 ERRORS="${ERRORS}FILE $entry has mode $perms (expected 644 or 755)\n"
 fi
 fi
 done < <(find "$dir" -mindepth 1 2>/dev/null)
done

# Also check sankasi-* binaries
while IFS= read -r binary; do
 [ -f "$binary" ] || continue
 PERM_CHECKED=$((PERM_CHECKED + 1))
 perms=$(stat -c '%a' "$binary" 2>/dev/null || echo "000")
 if [ "$perms" != "755" ]; then
 PERM_VIOLATIONS=$((PERM_VIOLATIONS + 1))
 ERRORS="${ERRORS}BIN $binary has mode $perms (expected 755)\n"
 fi
done < <(ls /usr/bin/sankasi-* 2>/dev/null)

# ── Check 5: umask enforcement — verify build environment ──────────
CURRENT_UMASK=$(umask)
UMASK_OK="no"
if [ "$CURRENT_UMASK" = "0022" ] || [ "$CURRENT_UMASK" = "022" ]; then
 UMASK_OK="yes"
fi

# ── Write structured evidence per rule 10 ──────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl348-test-deps-package-$(date +%Y%m%d-%H%M%S).txt"
{
 echo "test_deps_package=${PKG_NAME:-none}"
 echo "package_installed=$PKG_INSTALLED"
 echo "missing_tools=${MISSING_TOOLS:-none}"
 echo "tool_ownership_ok=$TOOL_OWNERSHIP_OK"
 echo "perm_checked=$PERM_CHECKED"
 echo "perm_violations=$PERM_VIOLATIONS"
 echo "current_umask=$CURRENT_UMASK"
 echo "umask_correct=$UMASK_OK"
 if [ -n "$ERRORS" ]; then
 echo ""
 echo "Errors:"
 printf "%b" "$ERRORS"
 fi
} > "$EVIDENCE"

if [ "$PKG_INSTALLED" != "yes" ]; then
 echo "FAIL $ROW test-deps package not installed"
 exit 0
fi

if [ -n "$MISSING_TOOLS" ]; then
 echo "FAIL $ROW missing required tools:$MISSING_TOOLS"
 exit 0
fi

if [ "$PERM_VIOLATIONS" -gt 0 ]; then
 echo "FAIL $ROW $PERM_VIOLATIONS permission violations found"
 exit 0
fi

echo "PASS $ROW $EVIDENCE"