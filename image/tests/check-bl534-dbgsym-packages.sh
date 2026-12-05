#!/usr/bin/env bash
# BL534: verify that every sankasi-* binary package has a corresponding -dbgsym package
# in the release directory, and that each -dbgsym package contains debug symbols under
# /usr/lib/debug/.build-id/.
#
# Usage: image/tests/check-bl534-dbgsym-packages.sh [release_dir]
# Default release_dir: /srv/sankasi/release/sankasi

set -euo pipefail

RELEASE_DIR="${1:-/srv/sankasi/release/sankasi}"
FAIL=0
CHECKED=0

if [ ! -d "$RELEASE_DIR" ]; then
    echo "SKIP: release directory $RELEASE_DIR does not exist (run build-deb.sh first)"
    exit 0
fi

echo "=== BL534: Debug symbol package verification ==="
echo "Release dir: $RELEASE_DIR"
echo ""

# Find all binary packages (exclude -dbgsym, metapackages, and non-sankasi packages).
for deb in "$RELEASE_DIR"/sankasi-*_amd64.deb "$RELEASE_DIR"/xdg-desktop-portal-sankasi_*_amd64.deb; do
    [ -f "$deb" ] || continue
    base="$(basename "$deb")"

    # Skip -dbgsym packages themselves.
    case "$base" in *-dbgsym_*) continue ;; esac

    # Extract package name from filename: pkg_version_arch.deb → pkg
    pkg_name="${base%%_*}"

    # Skip metapackages (they have no binaries, so no debug symbols).
    case "$pkg_name" in
        sankasi-core|sankasi-desktop-full|sankasi-apps-essential|sankasi-pc3-test-deps)
            continue
            ;;
    esac

    CHECKED=$((CHECKED + 1))
    dbgsym_deb="$RELEASE_DIR/${pkg_name}-dbgsym_${base#*_}"

    if [ ! -f "$dbgsym_deb" ]; then
        echo "FAIL: $pkg_name — missing ${pkg_name}-dbgsym package"
        FAIL=$((FAIL + 1))
        continue
    fi

    # Verify the -dbgsym package contains at least one .debug file under .build-id/.
    contents="$(dpkg-deb --contents "$dbgsym_deb" 2>/dev/null)" || {
        echo "FAIL: $pkg_name — cannot read ${pkg_name}-dbgsym package contents"
        FAIL=$((FAIL + 1))
        continue
    }

    if ! echo "$contents" | grep -q '\.build-id/.*\.debug$'; then
        echo "FAIL: $pkg_name — ${pkg_name}-dbgsym contains no .debug files under .build-id/"
        FAIL=$((FAIL + 1))
        continue
    fi

    # Verify the -dbgsym control declares correct dependency on the base package.
    control="$(dpkg-deb --field "$dbgsym_deb" Depends 2>/dev/null)" || true
    if ! echo "$control" | grep -qF "$pkg_name"; then
        echo "FAIL: $pkg_name — ${pkg_name}-dbgsym Does not depend on $pkg_name"
        FAIL=$((FAIL + 1))
        continue
    fi

    dbgsym_size="$(du -h "$dbgsym_deb" | cut -f1)"
    echo "PASS: $pkg_name — ${pkg_name}-dbgsym ($dbgsym_size)"
done

echo ""
if [ "$CHECKED" -eq 0 ]; then
    echo "WARN: no binary packages found in $RELEASE_DIR"
    exit 0
fi

if [ "$FAIL" -eq 0 ]; then
    echo "PASS: all $CHECKED binary packages have valid -dbgsym counterparts"
    exit 0
else
    echo "FAIL: $FAIL of $CHECKED packages missing or invalid -dbgsym"
    exit 1
fi