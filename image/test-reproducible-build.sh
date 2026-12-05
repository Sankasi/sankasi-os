#!/usr/bin/env bash
# image/test-reproducible-build.sh — BL51 reproducible build verification.
#
# Builds all sankasi-* debs twice from the same commit and verifies that
# every .deb is byte-identical (sha256 matches). This catches timestamp
# leaks, non-deterministic tar ordering, and other reproducibility bugs.
#
# Usage: test-reproducible-build.sh
# Exit 0 if all debs are identical across both builds; exit 1 otherwise.
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
BUILD_SCRIPT="$REPO_ROOT/image/build-deb.sh"

if [ ! -x "$BUILD_SCRIPT" ]; then
    echo "FAIL: $BUILD_SCRIPT not found or not executable" >&2
    exit 1
fi

RUN1_DIR="$(mktemp -d /tmp/repro-run1.XXXXXX)"
RUN2_DIR="$(mktemp -d /tmp/repro-run2.XXXXXX)"
trap 'rm -rf "$RUN1_DIR" "$RUN2_DIR"' EXIT

echo "==> BL51: building run 1..."
SANKASI_RELEASE_DIR="$RUN1_DIR" bash "$BUILD_SCRIPT" >/dev/null 2>&1

echo "==> BL51: building run 2..."
SANKASI_RELEASE_DIR="$RUN2_DIR" bash "$BUILD_SCRIPT" >/dev/null 2>&1

echo "==> Comparing debs..."
FAIL=0
for deb in "$RUN1_DIR"/sankasi-*_amd64.deb; do
    base="$(basename "$deb")"
    deb2="$RUN2_DIR/$base"
    if [ ! -f "$deb2" ]; then
        echo "FAIL: $base missing from run 2" >&2
        FAIL=1
        continue
    fi
    h1="$(sha256sum "$deb" | cut -d' ' -f1)"
    h2="$(sha256sum "$deb2" | cut -d' ' -f1)"
    if [ "$h1" = "$h2" ]; then
        echo "  OK  $base ($h1)"
    else
        echo "FAIL: $base differs" >&2
        echo "  run1: $h1" >&2
        echo "  run2: $h2" >&2
        FAIL=1
    fi
done

if [ "$FAIL" -ne 0 ]; then
    echo ""
    echo "FAIL: reproducible build check failed" >&2
    exit 1
fi

echo ""
echo "PASS: all debs are byte-identical across two builds"