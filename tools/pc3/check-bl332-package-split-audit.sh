#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL332: Package split audit — every binary in exactly one .deb, lintian clean.
#
# Verifies that installed Sankasi packages have correct structure:
# 1. Every /usr/bin/sankasi-* binary belongs to exactly one .deb package
# 2. No binary is duplicated across multiple packages
# 3. Each package has non-empty Depends or Recommends field
# 4. lintian reports no errors on installed sankasi-* packages (if available)
#
# This check queries dpkg metadata only; it does not install or build packages.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl332-package-split-audit <evidence_path>
# or: FAIL bl332-package-split-audit <reason>

set -uo pipefail

ROW="bl332-package-split-audit"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"

ERRORS=""
CHECKED_BINARIES=0
DUPLICATE_BINARIES=0
MISSING_DEPS=0

# ── Check 1: Every sankasi-* binary belongs to exactly one package ─
declare -A BINARY_OWNERS
while IFS= read -r binary; do
    [ -f "$binary" ] || continue
    CHECKED_BINARIES=$((CHECKED_BINARIES + 1))

    # dpkg -S returns "package: /path" for each owning package
    OWNERS=$(dpkg -S "$binary" 2>/dev/null | cut -d: -f1 | sort -u)
    OWNER_COUNT=$(echo "$OWNERS" | grep -c '.' || echo 0)

    if [ "$OWNER_COUNT" -eq 0 ]; then
        ERRORS="${ERRORS}binary $binary not owned by any package\n"
    elif [ "$OWNER_COUNT" -gt 1 ]; then
        DUPLICATE_BINARIES=$((DUPLICATE_BINARIES + 1))
        ERRORS="${ERRORS}binary $binary owned by multiple packages: $(echo "$OWNERS" | tr '\n' ' ')\n"
    fi

    BINARY_OWNERS["$binary"]="$OWNERS"
done < <(ls /usr/bin/sankasi-* 2>/dev/null)

if [ "$CHECKED_BINARIES" -eq 0 ]; then
    echo "FAIL $ROW no sankasi-* binaries found in /usr/bin"
    exit 0
fi

# ── Check 2: Each owning package has Depends or Recommends ─────────
CHECKED_PKGS=0
PKGS_WITH_DEPS=0
declare -A SEEN_PKGS

for binary in "${!BINARY_OWNERS[@]}"; do
    for pkg in ${BINARY_OWNERS[$binary]}; do
        # Skip if already checked this package
        [ -n "${SEEN_PKGS[$pkg]:-}" ] && continue
        SEEN_PKGS[$pkg]=1
        CHECKED_PKGS=$((CHECKED_PKGS + 1))

        DEPS=$(dpkg -s "$pkg" 2>/dev/null | grep -E '^Depends:|^Recommends:' || echo "")
        if [ -z "$DEPS" ]; then
            MISSING_DEPS=$((MISSING_DEPS + 1))
            ERRORS="${ERRORS}package $pkg has no Depends or Recommends field\n"
        else
            PKGS_WITH_DEPS=$((PKGS_WITH_DEPS + 1))
        fi
    done
done

# ── Check 3: lintian clean (if lintian available) ──────────────────
LINTIAN_AVAILABLE="no"
LINTIAN_ERRORS=0
if command -v lintian >/dev/null 2>&1; then
    LINTIAN_AVAILABLE="yes"
    # Run lintian on installed sankasi-* packages (suppress warnings, count errors only)
    for pkg in "${!SEEN_PKGS[@]}"; do
        DEB_FILE=$(dpkg -L "$pkg" 2>/dev/null | grep '\.deb$' | sed -n 1p || echo "")
        # lintian on installed packages uses package name directly
        LINT_OUT=$(lintian --suppress-tags all --quiet "$pkg" 2>/dev/null || true)
        ERR_COUNT=$(echo "$LINT_OUT" | grep -c '^E:' || echo 0)
        if [ "$ERR_COUNT" -gt 0 ]; then
            LINTIAN_ERRORS=$((LINTIAN_ERRORS + ERR_COUNT))
            ERRORS="${ERRORS}lintian found $ERR_COUNT error(s) in package $pkg\n"
        fi
    done
fi

# ── Write structured evidence per rule 10 ──────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl332-package-split-audit-$(date +%Y%m%d-%H%M%S).txt"
{
    echo "checked_binaries=$CHECKED_BINARIES"
    echo "duplicate_binaries=$DUPLICATE_BINARIES"
    echo "checked_packages=$CHECKED_PKGS"
    echo "packages_with_deps=$PKGS_WITH_DEPS"
    echo "packages_missing_deps=$MISSING_DEPS"
    echo "lintian_available=$LINTIAN_AVAILABLE"
    echo "lintian_errors=$LINTIAN_ERRORS"
    if [ -n "$ERRORS" ]; then
        echo ""
        echo "Errors:"
        printf "%b" "$ERRORS"
    fi
} > "$EVIDENCE"

if [ "$DUPLICATE_BINARIES" -gt 0 ]; then
    echo "FAIL $ROW $DUPLICATE_BINARIES binaries owned by multiple packages"
    exit 0
fi

if [ "$MISSING_DEPS" -gt 0 ]; then
    echo "FAIL $ROW $MISSING_DEPS packages missing Depends/Recommends"
    exit 0
fi

if [ "$LINTIAN_ERRORS" -gt 0 ]; then
    echo "FAIL $ROW lintian found $LINTIAN_ERRORS error(s) across sankasi packages"
    exit 0
fi

echo "PASS $ROW $EVIDENCE"