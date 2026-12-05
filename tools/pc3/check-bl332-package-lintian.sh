#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock (exactly once; _PC3_INPUT_LOCK_FD guards re-entry)
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL332: Package split audit — every binary in exactly one .deb with correct
# Depends/Recommends, lintian clean; test that fails on lintian errors.
#
# the test machine standalone check verifies:
# 1. All sankasi-* packages are installed
# 2. No file appears in more than one package (overlap check via dpkg -L)
# 3. lintian reports no errors on any installed sankasi-* package
#    (warnings are acceptable; errors indicate packaging defects)
#
# PASS only when lintian reports zero errors across all sankasi-* packages
# AND no file overlaps are found. "Packages installed" alone is not a PASS
# (CHECK-RULES.md rule 13).
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl332-pkg-lintian <evidence_path>
#              or: FAIL bl332-pkg-lintian <reason>

set -uo pipefail

ROW="bl332-pkg-lintian"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"

# ── Pre-flight: lintian must be available (CHECK-RULES.md rule 9) ─
if ! command -v lintian >/dev/null 2>&1; then
    echo "FAIL $ROW lintian not found on PATH"
    exit 0
fi

# ── Step 1: Enumerate installed sankasi-* packages ───────────────
PACKAGES=()
while IFS= read -r pkg; do
    [ -n "$pkg" ] && PACKAGES+=("$pkg")
done < <(dpkg -l 'sankasi-*' 2>/dev/null | awk '/^ii/ {print $2}')

if [ ${#PACKAGES[@]} -eq 0 ]; then
    echo "FAIL $ROW no sankasi-* packages installed"
    exit 0
fi

# ── Step 2: Check for file overlaps between packages ─────────────
declare -A FILE_OWNER
OVERLAPS=()

for pkg in "${PACKAGES[@]}"; do
    while IFS= read -r filepath; do
        [ -z "$filepath" ] && continue
        # Skip directories (they legitimately appear in multiple packages)
        if [ -d "$filepath" ] && [ ! -L "$filepath" ]; then
            continue
        fi
        if [ -n "${FILE_OWNER[$filepath]:-}" ]; then
            OVERLAPS+=("$filepath (in ${FILE_OWNER[$filepath]} AND $pkg)")
        else
            FILE_OWNER["$filepath"]="$pkg"
        fi
    done < <(dpkg -L "$pkg" 2>/dev/null)
done

# ── Step 3: Run lintian on each package ──────────────────────────
LINTIAN_ERRORS=()
LINTIAN_WARNINGS=()

for pkg in "${PACKAGES[@]}"; do
    # Find the .deb file or use --installed mode
    # lintian --installed checks the installed package directly
    LINTIAN_OUTPUT=$(lintian --installed "$pkg" --no-tag-display-limit 2>&1 || true)

    # Count errors (lines starting with "E:")
    ERRORS=$(echo "$LINTIAN_OUTPUT" | grep -c '^E:' || echo 0)
    WARNS=$(echo "$LINTIAN_OUTPUT" | grep -c '^W:' || echo 0)

    if [ "$ERRORS" -gt 0 ]; then
        ERROR_LINES=$(echo "$LINTIAN_OUTPUT" | grep '^E:' | sed -n 1,5p)
        LINTIAN_ERRORS+=("$pkg: $ERRORS error(s)")
        LINTIAN_ERRORS+=("$ERROR_LINES")
    fi

    if [ "$WARNS" -gt 0 ]; then
        LINTIAN_WARNINGS+=("$pkg: $WARNS warning(s)")
    fi
done

# ── Write evidence ───────────────────────────────────────────────
EVIDENCE_FILE="$EVIDENCE_DIR/bl332-results.txt"
{
    echo "=== BL332 Package Split & Lintian Audit ==="
    echo ""
    echo "--- Installed sankasi-* packages (${#PACKAGES[@]}) ---"
    for pkg in "${PACKAGES[@]}"; do
        ver=$(dpkg -s "$pkg" 2>/dev/null | grep '^Version:' | cut -d' ' -f2)
        echo "  $pkg ($ver)"
    done
    echo ""
    echo "--- File overlap check ---"
    if [ ${#OVERLAPS[@]} -eq 0 ]; then
        echo "  No overlaps found."
    else
        echo "  OVERLAPS FOUND (${#OVERLAPS[@]}):"
        for o in "${OVERLAPS[@]}"; do
            echo "    $o"
        done
    fi
    echo ""
    echo "--- Lintian results ---"
    if [ ${#LINTIAN_ERRORS[@]} -eq 0 ]; then
        echo "  No lintian errors."
    else
        echo "  ERRORS:"
        for e in "${LINTIAN_ERRORS[@]}"; do
            echo "    $e"
        done
    fi
    if [ ${#LINTIAN_WARNINGS[@]} -gt 0 ]; then
        echo "  Warnings (acceptable):"
        for w in "${LINTIAN_WARNINGS[@]}"; do
            echo "    $w"
        done
    fi
} > "$EVIDENCE_FILE"

# ── Verdict ──────────────────────────────────────────────────────
if [ ${#LINTIAN_ERRORS[@]} -gt 0 ]; then
    echo "FAIL $ROW lintian errors found: ${LINTIAN_ERRORS[0]}"
    exit 0
elif [ ${#OVERLAPS[@]} -gt 0 ]; then
    echo "FAIL $ROW file overlaps found: ${OVERLAPS[0]}"
    exit 0
else
    echo "PASS $ROW $EVIDENCE_FILE"
    exit 0
fi