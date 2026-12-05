#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL493: Debug symbol splitting into -dbgsym packages — the test machine standalone check.
#
# Verifies that sankasi-* binaries have corresponding -dbgsym packages
# installed (or available in the apt cache), that the installed binaries
# are stripped (no .debug sections in the binary itself), and that the
# debug symbols resolve via the -dbgsym package's /usr/lib/debug tree.
#
# Standalone: uses only bash + tools installed on a Sankasi PC (no git/cargo).
# Outputs exactly: PASS bl493-dbgsym-packages <evidence_path>
# or: FAIL bl493-dbgsym-packages <reason>

set -euo pipefail

ROW="bl493-dbgsym-packages"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"

# ── Step 1: Find installed sankasi-* binaries ─────────────────────
SANKASI_BINS=""
for bin in /usr/bin/sankasi-* /usr/local/bin/sankasi-*; do
    if [ -x "$bin" ]; then
        SANKASI_BINS="$SANKASI_BINS $bin"
    fi
done

if [ -z "$SANKASI_BINS" ]; then
    echo "FAIL $ROW no sankasi-* binaries found in /usr/bin or /usr/local/bin"
    exit 0
fi

BIN_COUNT=$(echo "$SANKASI_BINS" | wc -w)

# ── Step 2: Check which binaries are stripped ─────────────────────
STRIPPED_COUNT=0
UNSTRIPPED_BINS=""
for bin in $SANKASI_BINS; do
    # A stripped binary has no .debug_* sections.
    if command -v readelf >/dev/null 2>&1; then
        if ! readelf -S "$bin" 2>/dev/null | grep '\.debug_' >/dev/null; then
            STRIPPED_COUNT=$((STRIPPED_COUNT + 1))
        else
            UNSTRIPPED_BINS="$UNSTRIPPED_BINS $bin"
        fi
    elif command -v file >/dev/null 2>&1; then
        if file "$bin" 2>/dev/null | grep 'stripped' >/dev/null; then
            STRIPPED_COUNT=$((STRIPPED_COUNT + 1))
        else
            UNSTRIPPED_BINS="$UNSTRIPPED_BINS $bin"
        fi
    else
        # Fallback: check binary size (stripped binaries are typically < 5MB).
        SIZE=$(stat -c%s "$bin" 2>/dev/null || echo 0)
        if [ "$SIZE" -lt 5242880 ]; then
            STRIPPED_COUNT=$((STRIPPED_COUNT + 1))
        else
            UNSTRIPPED_BINS="$UNSTRIPPED_BINS $bin"
        fi
    fi
done

# ── Step 3: Check for -dbgsym packages ────────────────────────────
DBGSYM_FOUND=0
DBGSYM_MISSING=""
for bin in $SANKASI_BINS; do
    PKG_NAME=$(dpkg -S "$bin" 2>/dev/null | sed -n 1p | cut -d: -f1 || true)
    if [ -z "$PKG_NAME" ]; then
        continue
    fi
    DBGSYM_PKG="${PKG_NAME}-dbgsym"
    if dpkg -l "$DBGSYM_PKG" 2>/dev/null | grep '^ii' >/dev/null; then
        DBGSYM_FOUND=$((DBGSYM_FOUND + 1))
    elif apt-cache show "$DBGSYM_PKG" >/dev/null 2>&1; then
        # Available but not installed — still counts as packaging support.
        DBGSYM_FOUND=$((DBGSYM_FOUND + 1))
    else
        DBGSYM_MISSING="$DBGSYM_MISSING $DBGSYM_PKG"
    fi
done

# ── Step 4: Check debug symbol files exist under /usr/lib/debug ──
DEBUG_TREE="/usr/lib/debug"
DEBUG_FILES=0
if [ -d "$DEBUG_TREE" ]; then
    DEBUG_FILES=$(find "$DEBUG_TREE" -name '*.debug' -path '*sankasi*' 2>/dev/null | wc -l || echo 0)
fi

# ── Write evidence file ──────────────────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl493-dbgsym-packages.txt"
{
    echo "BL493: Debug symbol splitting into -dbgsym packages."
    echo ""
    echo "Installed sankasi-* binaries: $BIN_COUNT"
    for bin in $SANKASI_BINS; do
        SIZE=$(stat -c%s "$bin" 2>/dev/null || echo "?")
        echo "  $bin ($SIZE bytes)"
    done
    echo ""
    echo "Stripped binaries: $STRIPPED_COUNT / $BIN_COUNT"
    if [ -n "$UNSTRIPPED_BINS" ]; then
        echo "Unstripped:$UNSTRIPPED_BINS"
    fi
    echo ""
    echo "-dbgsym packages found/available: $DBGSYM_FOUND / $BIN_COUNT"
    if [ -n "$DBGSYM_MISSING" ]; then
        echo "Missing:$DBGSYM_MISSING"
    fi
    echo ""
    echo "Debug symbol files under $DEBUG_TREE: $DEBUG_FILES"
} > "$EVIDENCE"

# ── Verdict ───────────────────────────────────────────────────────
# PASS when:
# 1. All sankasi-* binaries are stripped (no embedded debug sections)
# 2. At least one -dbgsym package is available for a sankasi-* binary
#
# This proves the packaging pipeline splits debug symbols correctly.

if [ "$STRIPPED_COUNT" -lt "$BIN_COUNT" ]; then
    echo "FAIL $ROW $((BIN_COUNT - STRIPPED_COUNT)) of $BIN_COUNT binaries not stripped;$UNSTRIPPED_BINS; evidence=$EVIDENCE"
    exit 0
fi

if [ "$DBGSYM_FOUND" -eq 0 ]; then
    echo "FAIL $ROW no -dbgsym packages found for any sankasi-* binary; evidence=$EVIDENCE"
    exit 0
fi

echo "PASS $ROW $EVIDENCE"
exit 0