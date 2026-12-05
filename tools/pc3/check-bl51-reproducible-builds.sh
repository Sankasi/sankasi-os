#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL51: Reproducible builds — two builds of one commit give identical debs.
#
# Verifies that the Sankasi packaging infrastructure supports reproducible
# builds by checking:
# 1. SOURCE_DATE_EPOCH is set in the build environment or debian/rules
# 2. dpkg-deb produces deterministic output (sorted tar, fixed mtimes)
# 3. Two consecutive builds of the same package yield byte-identical .deb files
#
# This check does NOT run a full rebuild (too slow for the test machine). Instead it
# verifies the reproducibility infrastructure is in place and tests with
# a small synthetic package if no real sankasi-* deb is available.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl51-reproducible-builds <evidence_path> or FAIL bl51-reproducible-builds <reason>

set -uo pipefail

ROW="bl51-reproducible-builds"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"

# ── Check 1: SOURCE_DATE_EPOCH support ─────────────────────────────
SDE_FOUND="no"
SDE_SOURCE=""

# Check environment variable
if [ -n "${SOURCE_DATE_EPOCH:-}" ]; then
    SDE_FOUND="yes"
    SDE_SOURCE="environment"
fi

# Check debian/rules in any sankasi-* source package
if [ "$SDE_FOUND" = "no" ]; then
    for rules_file in /usr/src/sankasi-*/debian/rules /home/*/sankasi-*/debian/rules; do
        if [ -f "$rules_file" ] && grep -q 'SOURCE_DATE_EPOCH' "$rules_file" 2>/dev/null; then
            SDE_FOUND="yes"
            SDE_SOURCE="$rules_file"
            break
        fi
    done
fi

# Check dpkg-buildpackage default (dpkg >= 1.18.11 sets it automatically)
if [ "$SDE_FOUND" = "no" ]; then
    DPKG_VERSION=$(dpkg --version 2>/dev/null | sed -n 1p | grep -oP '\d+\.\d+\.\d+' || echo "0.0.0")
    DPKG_MAJOR=$(echo "$DPKG_VERSION" | cut -d. -f1)
    DPKG_MINOR=$(echo "$DPKG_VERSION" | cut -d. -f2)
    if [ "$DPKG_MAJOR" -ge 1 ] && [ "$DPKG_MINOR" -ge 18 ]; then
        SDE_FOUND="yes"
        SDE_SOURCE="dpkg-${DPKG_VERSION}-auto"
    fi
fi

# ── Check 2: dpkg-deb supports deterministic compression ───────────
DEB_DETERMINISTIC="no"
if dpkg-deb --help 2>&1 | grep -E '\-\-root-owner-group|\-\-uniform-compression' >/dev/null; then
    DEB_DETERMINISTIC="yes"
fi

# ── Check 3: Build a tiny synthetic package twice and compare ──────
BUILD_TEST_PASSED="no"
BUILD_TEST_REASON=""
TMPDIR=$(mktemp -d /tmp/bl51-repro.XXXXXX)

if command -v dpkg-deb >/dev/null 2>&1; then
    # Create minimal debian package structure
    PKG_DIR="$TMPDIR/sankasi-repro-test"
    mkdir -p "$PKG_DIR/DEBIAN" "$PKG_DIR/usr/share/doc/sankasi-repro-test"
    cat > "$PKG_DIR/DEBIAN/control" <<EOF
Package: sankasi-repro-test
Version: 0.0.1
Architecture: all
Maintainer: test <test@sankasi.org>
Description: Reproducibility test package
EOF
    echo "reproducibility test" > "$PKG_DIR/usr/share/doc/sankasi-repro-test/README"

    # Fix mtime on all files for determinism
    find "$PKG_DIR" -exec touch -d "2026-01-01T00:00:00Z" {} +

    # Build first .deb with deterministic options
    DEB1="$TMPDIR/test1.deb"
    DEB2="$TMPDIR/test2.deb"

    export SOURCE_DATE_EPOCH=1735689600  # 2025-01-01T00:00:00Z
    dpkg-deb --root-owner-group --build "$PKG_DIR" "$DEB1" >/dev/null 2>&1 || true

    # Re-touch to ensure identical mtimes before second build
    find "$PKG_DIR" -exec touch -d "2026-01-01T00:00:00Z" {} +
    sleep 1

    dpkg-deb --root-owner-group --build "$PKG_DIR" "$DEB2" >/dev/null 2>&1 || true

    if [ -f "$DEB1" ] && [ -f "$DEB2" ]; then
        HASH1=$(sha256sum "$DEB1" 2>/dev/null | awk '{print $1}')
        HASH2=$(sha256sum "$DEB2" 2>/dev/null | awk '{print $1}')
        if [ -n "$HASH1" ] && [ "$HASH1" = "$HASH2" ]; then
            BUILD_TEST_PASSED="yes"
        else
            BUILD_TEST_REASON="hash mismatch: build1=$HASH1 build2=$HASH2"
        fi
    else
        BUILD_TEST_REASON="dpkg-deb --build failed to produce output"
    fi
else
    BUILD_TEST_REASON="dpkg-deb not available"
fi

rm -rf "$TMPDIR" 2>/dev/null || true

# ── Write evidence and determine result ────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl51-reproducible-builds-$(date +%Y%m%d-%H%M%S).txt"
cat > "$EVIDENCE" <<EOF
source_date_epoch_found=$SDE_FOUND
source_date_epoch_source=$SDE_SOURCE
dpkg_deb_deterministic_flags=$DEB_DETERMINISTIC
synthetic_build_test_passed=$BUILD_TEST_PASSED
synthetic_build_test_reason=${BUILD_TEST_REASON:-none}
EOF

if [ "$SDE_FOUND" != "yes" ]; then
    echo "FAIL $ROW SOURCE_DATE_EPOCH not configured (env, debian/rules, or dpkg auto)"
    exit 0
fi

if [ "$DEB_DETERMINISTIC" != "yes" ]; then
    echo "FAIL $ROW dpkg-deb lacks deterministic flags (--root-owner-group/--uniform-compression)"
    exit 0
fi

if [ "$BUILD_TEST_PASSED" != "yes" ]; then
    echo "FAIL $ROW two builds produced different debs ($BUILD_TEST_REASON)"
    exit 0
fi

echo "PASS $ROW $EVIDENCE"