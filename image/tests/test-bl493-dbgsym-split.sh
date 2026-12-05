#!/usr/bin/env bash
# BL493: verify debug symbol splitting for sankasi-* binaries.
# 1. Cargo release profile generates debug info (debug = 2, strip = false).
# 2. build-deb.sh contains extract_dbgsym calls for all shipped binaries.
# 3. The extract_dbgsym function uses objcopy + strip correctly.
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
ERRORS=0

echo "==> BL493: Debug Symbol Splitting"

# --- Check 1: Cargo release profile has debug = 2 and strip = false ---
CARGO_TOML="$REPO_ROOT/Cargo.toml"
if [ ! -f "$CARGO_TOML" ]; then
    echo "FAIL: Cargo.toml not found at $CARGO_TOML" >&2
    ERRORS=$((ERRORS + 1))
else
    # Extract the [profile.release] section (up to next section or EOF).
    RELEASE_SECTION="$(awk '/^\[profile\.release\]/{found=1} found{print} /^\[/ && !/profile\.release/ && found{exit}' "$CARGO_TOML")"

    if echo "$RELEASE_SECTION" | grep -qE '^debug\s*=\s*2'; then
        echo " OK: Cargo release profile has debug = 2"
    else
        echo "FAIL: Cargo release profile missing debug = 2" >&2
        ERRORS=$((ERRORS + 1))
    fi

    if echo "$RELEASE_SECTION" | grep -qE '^strip\s*=\s*false'; then
        echo " OK: Cargo release profile has strip = false"
    else
        echo "FAIL: Cargo release profile should have strip = false (build-deb.sh strips after extraction)" >&2
        ERRORS=$((ERRORS + 1))
    fi
fi

# --- Check 2: build-deb.sh defines extract_dbgsym function ---
BUILD_DEB="$REPO_ROOT/image/build-deb.sh"
if [ ! -f "$BUILD_DEB" ]; then
    echo "FAIL: build-deb.sh not found at $BUILD_DEB" >&2
    ERRORS=$((ERRORS + 1))
else
    if grep -q 'extract_dbgsym()' "$BUILD_DEB"; then
        echo " OK: extract_dbgsym function defined in build-deb.sh"
    else
        echo "FAIL: extract_dbgsym function missing from build-deb.sh" >&2
        ERRORS=$((ERRORS + 1))
    fi

    # Verify the function uses objcopy --only-keep-debug and strip --strip-debug
    FUNC_BODY="$(sed -n '/^extract_dbgsym()/,/^}/p' "$BUILD_DEB")"
    if echo "$FUNC_BODY" | grep -q 'objcopy.*--only-keep-debug'; then
        echo " OK: extract_dbgsym uses objcopy --only-keep-debug"
    else
        echo "FAIL: extract_dbgsym missing objcopy --only-keep-debug" >&2
        ERRORS=$((ERRORS + 1))
    fi

    if echo "$FUNC_BODY" | grep -q 'strip.*--strip-debug'; then
        echo " OK: extract_dbgsym uses strip --strip-debug"
    else
        echo "FAIL: extract_dbgsym missing strip --strip-debug" >&2
        ERRORS=$((ERRORS + 1))
    fi

    if echo "$FUNC_BODY" | grep -q 'add-gnu-debuglink'; then
        echo " OK: extract_dbgsym adds .gnu_debuglink"
    else
        echo "FAIL: extract_dbgsym missing --add-gnu-debuglink" >&2
        ERRORS=$((ERRORS + 1))
    fi

    # Verify extract_dbgsym is called for all major binaries.
    # Multi-line calls use backslash continuations, so collapse them first.
    BUILD_DEB_FLAT="$(tr -d '\n' < "$BUILD_DEB" | sed 's/\\ */ /g')"
    REQUIRED_BINS=(sankasi-compositor compose-headless sankasi-top-bar sankasi-desktop sankasi-update-checker sankasi-polkit-agent
                   sankasi-greeter sankasi-terminal sankasi-settings sankasi-files
                   sankasi-store sankasi-installer sankasi-welcome)
    for bin in "${REQUIRED_BINS[@]}"; do
        if echo "$BUILD_DEB_FLAT" | grep -q "extract_dbgsym.*$bin"; then
            echo " OK: extract_dbgsym called for $bin"
        else
            echo "FAIL: extract_dbgsym not called for $bin" >&2
            ERRORS=$((ERRORS + 1))
        fi
    done
fi

# --- Summary ---
echo ""
if [ "$ERRORS" -gt 0 ]; then
    echo "FAIL: BL493 audit failed ($ERRORS error(s))." >&2
    exit 1
fi
echo "PASS: BL493 — debug symbol splitting infrastructure verified."