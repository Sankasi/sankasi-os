#!/usr/bin/env bash
# BL108: verify that slow systemd units are masked (symlinked to /dev/null)
# in the built .deb package so they do not delay login-to-desktop.
set -euo pipefail

RELEASE_DIR="${SANKASI_RELEASE_DIR:-/srv/sankasi/release/sankasi}"
ERRORS=0

echo "==> BL108: Slow Units Mask Audit"

DEB="$(ls -1t "$RELEASE_DIR"/sankasi-desktop_*_amd64.deb 2>/dev/null | head -1)" || true
if [ -z "$DEB" ] || [ ! -f "$DEB" ]; then
    echo "SKIP: sankasi-desktop .deb not found in $RELEASE_DIR"
    exit 0
fi
echo "  OK: package found at $DEB"

TMPDIR="$(mktemp -d)"
trap 'rm -rf "$TMPDIR"' EXIT
dpkg-deb -x "$DEB" "$TMPDIR" >/dev/null

# Every unit listed in bl108-slow-units.mask must be a symlink to /dev/null.
MASK_FILE="$(dirname "$0")/../systemd-dropin/bl108-slow-units.mask"
if [ ! -f "$MASK_FILE" ]; then
    echo "FAIL: mask file not found at $MASK_FILE" >&2
    exit 1
fi

while IFS= read -r unit; do
    case "$unit" in '#'*|'') continue ;; esac
    link="$TMPDIR/etc/systemd/system/$unit"
    if [ ! -e "$link" ]; then
        echo "FAIL: $unit not present in package" >&2
        ERRORS=$((ERRORS + 1))
        continue
    fi
    target="$(readlink "$link" 2>/dev/null || true)"
    if [ "$target" != "/dev/null" ]; then
        echo "FAIL: $unit is not masked (points to '$target', expected /dev/null)" >&2
        ERRORS=$((ERRORS + 1))
    else
        echo "  OK: $unit masked"
    fi
done < "$MASK_FILE"

echo ""
if [ "$ERRORS" -gt 0 ]; then
    echo "FAIL: BL108 mask audit failed ($ERRORS error(s))." >&2
    exit 1
fi
echo "PASS: BL108 — all slow units masked correctly."