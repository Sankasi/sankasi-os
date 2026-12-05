#!/usr/bin/env bash
# BL294: reproducible .debs — two clean builds of image/build-deb.sh against
# the same commit must produce byte-identical packages.
#
# Strategy: run build-deb.sh twice with distinct SANKASI_RELEASE_DIR targets,
# then sha256sum every sankasi-*_<version>_amd64.deb from both runs and assert
# the digests match per package. SOURCE_DATE_EPOCH is derived from the commit
# timestamp inside build-deb.sh, so both runs embed identical metadata.
#
# This test is expensive (~2× full workspace build) and is intended for CI or
# manual verification; it is NOT part of the fast sk-push compile check.
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
BUILD_SCRIPT="$REPO_ROOT/image/build-deb.sh"

if [ ! -x "$BUILD_SCRIPT" ]; then
    echo "FAIL: $BUILD_SCRIPT not found or not executable" >&2
    exit 1
fi

# Both builds must target the same commit (HEAD); refuse if the tree is dirty
# because uncommitted changes would make the two builds differ by design.
if ! git -C "$REPO_ROOT" diff-index --quiet HEAD -- 2>/dev/null; then
    echo "SKIP: working tree has uncommitted changes; reproducibility test requires a clean HEAD" >&2
    exit 0
fi

RUN_A="$(mktemp -d /tmp/bl294-run-a.XXXXXX)"
RUN_B="$(mktemp -d /tmp/bl294-run-b.XXXXXX)"
HASH_A="$(mktemp /tmp/bl294-hashes-a.XXXXXX)"
HASH_B="$(mktemp /tmp/bl294-hashes-b.XXXXXX)"
trap 'rm -rf "$RUN_A" "$RUN_B" "$HASH_A" "$HASH_B"' EXIT

echo "==> BL294: first build into $RUN_A"
SANKASI_RELEASE_DIR="$RUN_A" "$BUILD_SCRIPT" >/dev/null

echo "==> BL294: second build into $RUN_B"
SANKASI_RELEASE_DIR="$RUN_B" "$BUILD_SCRIPT" >/dev/null

# Enumerate packages from run A; each must have a matching file in run B.
DEBS_A=("$RUN_A"/sankasi-*_amd64.deb)
if [ ${#DEBS_A[@]} -eq 0 ] || [ ! -e "${DEBS_A[0]}" ]; then
    echo "FAIL: first build produced no sankasi-*_amd64.deb files" >&2
    exit 1
fi

FAIL=0
for deb_a in "${DEBS_A[@]}"; do
    base="$(basename "$deb_a")"
    deb_b="$RUN_B/$base"
    if [ ! -f "$deb_b" ]; then
        echo "FAIL: $base missing from second build" >&2
        FAIL=1
        continue
    fi
    sum_a="$(sha256sum "$deb_a" | cut -d' ' -f1)"
    sum_b="$(sha256sum "$deb_b" | cut -d' ' -f1)"
    if [ "$sum_a" = "$sum_b" ]; then
        echo "  OK  $base ($sum_a)"
    else
        echo "FAIL: $base differs" >&2
        echo "  run A: $sum_a" >&2
        echo "  run B: $sum_b" >&2
        # Help debugging: list differing members inside the ar archive.
        if command -v diffoscope >/dev/null 2>&1; then
            echo "--- diffoscope summary ---" >&2
            diffoscope --text - "$deb_a" "$deb_b" 2>/dev/null | head -80 >&2 || true
        fi
        FAIL=1
    fi
done

# Also verify run B has no extra packages run A lacks.
for deb_b in "$RUN_B"/sankasi-*_amd64.deb; do
    [ -e "$deb_b" ] || continue
    base="$(basename "$deb_b")"
    if [ ! -f "$RUN_A/$base" ]; then
        echo "FAIL: $base present only in second build" >&2
        FAIL=1
    fi
done

if [ "$FAIL" -ne 0 ]; then
    echo "" >&2
    echo "FAIL: BL294 reproducibility check failed (see above)." >&2
    exit 1
fi

echo ""
echo "PASS: BL294 — two clean builds produce byte-identical .debs."