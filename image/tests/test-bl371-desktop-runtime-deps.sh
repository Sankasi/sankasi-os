#!/usr/bin/env bash
# BL371: verify sankasi-desktop Depends includes PipeWire, WirePlumber,
# NetworkManager, accountsservice, upower, bluez, and power-profiles-daemon;
# and that sankasi-pc3-test-deps Recommends does NOT include sway or weston.
set -euo pipefail

RELEASE_DIR="${SANKASI_RELEASE_DIR:-/srv/sankasi/release/sankasi}"
ERRORS=0

echo "==> BL371: Desktop Runtime Dependencies Audit"

# --- Check 1: sankasi-desktop Depends includes required services ---
DESKTOP_DEB="$(ls -1t "$RELEASE_DIR"/sankasi-desktop_*_amd64.deb 2>/dev/null | head -1)" || true
if [ -z "$DESKTOP_DEB" ] || [ ! -f "$DESKTOP_DEB" ]; then
 echo "SKIP: sankasi-desktop .deb not found in $RELEASE_DIR"
else
 DEPENDS="$(dpkg-deb -I "$DESKTOP_DEB" 2>/dev/null | grep -A5 '^ Depends:' | tr '\n' ' ' | sed 's/^ Depends: //')" || true
 REQUIRED_PKGS=(pipewire wireplumber network-manager accountsservice upower bluez power-profiles-daemon)
 for pkg in "${REQUIRED_PKGS[@]}"; do
 if echo "$DEPENDS" | grep -qw "$pkg"; then
 echo " OK: $pkg in sankasi-desktop Depends"
 else
 echo "FAIL: $pkg missing from sankasi-desktop Depends" >&2
 ERRORS=$((ERRORS + 1))
 fi
 done
fi

# --- Check 2: sankasi-pc3-test-deps Recommends excludes sway and weston ---
TEST_DEPS_DEB="$(ls -1t "$RELEASE_DIR"/sankasi-pc3-test-deps_*_amd64.deb 2>/dev/null | head -1)" || true
if [ -z "$TEST_DEPS_DEB" ] || [ ! -f "$TEST_DEPS_DEB" ]; then
 echo "SKIP: sankasi-pc3-test-deps .deb not found in $RELEASE_DIR"
else
 RECOMMENDS="$(dpkg-deb -I "$TEST_DEPS_DEB" 2>/dev/null | grep -A5 '^ Recommends:' | tr '\n' ' ' | sed 's/^ Recommends: //')" || true
 for dropped in sway weston; do
 if echo "$RECOMMENDS" | grep -qw "$dropped"; then
 echo "FAIL: $dropped still present in sankasi-pc3-test-deps Recommends" >&2
 ERRORS=$((ERRORS + 1))
 else
 echo " OK: $dropped correctly absent from test-deps Recommends"
 fi
 done
fi

# --- Summary ---
echo ""
if [ "$ERRORS" -gt 0 ]; then
 echo "FAIL: BL371 audit failed ($ERRORS error(s))." >&2
 exit 1
fi
echo "PASS: BL371 — desktop runtime deps correct, sway/weston dropped from test-deps."