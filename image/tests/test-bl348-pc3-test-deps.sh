#!/usr/bin/env bash
# BL348 / BL274: verify sankasi-pc3-test-deps metapackage is built, contains
# the required Recommends field listing every tool the test machine check scripts need,
# and passes lintian with zero errors.
set -euo pipefail

RELEASE_DIR="${SANKASI_RELEASE_DIR:-/srv/sankasi/release/sankasi}"
ERRORS=0

echo "==> BL348: PC3 Test Deps Package Audit"

DEB="$(ls -1t "$RELEASE_DIR"/sankasi-pc3-test-deps_*_amd64.deb 2>/dev/null | head -1)" || true
if [ -z "$DEB" ] || [ ! -f "$DEB" ]; then
    echo "FAIL: sankasi-pc3-test-deps .deb not found in $RELEASE_DIR" >&2
    exit 1
fi
echo "  OK: package found at $DEB"

# --- Check 1: Recommends field is present and non-empty ---
RECOMMENDS="$(dpkg-deb -I "$DEB" 2>/dev/null | grep -A1 '^ Recommends:' | tr '\n' ' ' | sed 's/^ Recommends: //')" || true
if [ -z "$RECOMMENDS" ] || [ "$RECOMMENDS" = " " ]; then
    echo "FAIL: Recommends field is empty or missing" >&2
    ERRORS=$((ERRORS + 1))
else
    echo "  OK: Recommends field present ($(echo "$RECOMMENDS" | wc -w) packages)"
fi

# --- Check 2: critical the test machine tools are listed in Recommends ---
# BL274: x11-apps provides xeyes/xlogo needed by SC6 XWayland checks.
CRITICAL_TOOLS=(xterm x11-apps xclip xdotool scrot python3 jq loginctl notify-send nmcli iw grim weston-info)
for tool in "${CRITICAL_TOOLS[@]}"; do
    # Map tool binary names to their Debian package names where they differ.
    case "$tool" in
        loginctl) pkg="login" ;;
        notify-send) pkg="libnotify-bin" ;;
        nmcli) pkg="network-manager" ;;
        iw) pkg="wireless-tools" ;;
        weston-info) pkg="wayland-utils" ;;
        *) pkg="$tool" ;;
    esac
    if echo "$RECOMMENDS" | grep -qw "$pkg"; then
        echo "  OK: $pkg ($tool) in Recommends"
    else
        echo "FAIL: $pkg ($tool) missing from Recommends" >&2
        ERRORS=$((ERRORS + 1))
    fi
done

# --- Check 3: lintian clean (zero errors) ---
if command -v lintian >/dev/null 2>&1; then
    output="$(lintian --no-tag-display-limit "$DEB" 2>&1)" || true
    err_count="$(echo "$output" | grep -c '^E:' || true)"
    if [ "$err_count" -gt 0 ]; then
        echo "FAIL: $err_count lintian error(s):" >&2
        echo "$output" | grep '^E:' >&2
        ERRORS=$((ERRORS + err_count))
    else
        echo "  OK: lintian clean (0 errors)"
    fi
else
    echo "SKIP: lintian not installed"
fi

# --- Summary ---
echo ""
if [ "$ERRORS" -gt 0 ]; then
    echo "FAIL: BL348 audit failed ($ERRORS error(s))." >&2
    exit 1
fi
echo "PASS: BL348 — sankasi-pc3-test-deps packaged correctly."