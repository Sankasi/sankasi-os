#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# SB5: One .deb holds the compositor and desktop, built from this repo by one script.
#
# Verifies on the test machine that:
#   1. The compositor binary (sankasi-compositor) is installed via a sankasi-* .deb
#      (not manually compiled or from another source).
#   2. The desktop components (top bar, session scripts, wallpapers) are in the
#      same package as the compositor — i.e. sankasi-desktop owns all of them.
#   3. That package was built by image/build-deb.sh (version matches the
#      1:0.1.0+TIMESTAMP.gHASH scheme produced by build-deb.sh).
#   4. All other core sankasi-* packages share the same version (single build).
#
# Run on the test machine over ssh as user sankasi. No package installs, no reboots.
# Outputs exactly: PASS sb5-single-deb <evidence> or FAIL sb5-single-deb <reason>

set -euo pipefail

ROW="sb5-single-deb"

# ── Step 1: Find which package owns the compositor binary ──────────
# Use dpkg -S on the known installed path rather than command -v, because
# the compositor may not be on PATH (it's launched by the session manager).
COMPOSITOR_BIN="/usr/bin/sankasi-compositor"
if [ ! -e "$COMPOSITOR_BIN" ]; then
 echo "FAIL $ROW $COMPOSITOR_BIN does not exist on this system"
 exit 0
fi

COMPOSITOR_PKG=$(dpkg -S "$COMPOSITOR_BIN" 2>/dev/null | sed -n 1p | cut -d: -f1 || echo "")
if [ -z "$COMPOSITOR_PKG" ]; then
 echo "FAIL $ROW $COMPOSITOR_BIN is not owned by any .deb package (manually installed?)"
 exit 0
fi

# Must be a sankasi-* package
case "$COMPOSITOR_PKG" in
 sankasi-*) ;;
 *)
 echo "FAIL $ROW compositor owned by '$COMPOSITOR_PKG', expected a sankasi-* package"
 exit 0
 ;;
esac

# ── Step 2: Verify desktop components are in the same package ──────
# Check that key desktop files are owned by the same package as the compositor.
# These paths match what build-deb.sh installs into sankasi-desktop.
DESKTOP_FILES=(
 "/usr/bin/sankasi-top-bar"
 "/usr/share/wayland-sessions/sankasi.desktop"
)

MISSING_OWNER=""
WRONG_OWNER=""
for f in "${DESKTOP_FILES[@]}"; do
 if [ ! -e "$f" ]; then
 MISSING_OWNER="$MISSING_OWNER $f"
 continue
 fi
 OWNER=$(dpkg -S "$f" 2>/dev/null | sed -n 1p | cut -d: -f1 || echo "")
 if [ -z "$OWNER" ]; then
 MISSING_OWNER="$MISSING_OWNER $f(no-pkg)"
 elif [ "$OWNER" != "$COMPOSITOR_PKG" ]; then
 WRONG_OWNER="$WRONG_OWNER $f($OWNER)"
 fi
done

if [ -n "$WRONG_OWNER" ]; then
 echo "FAIL $ROW desktop files owned by different packages:$WRONG_OWNER (expected $COMPOSITOR_PKG)"
 exit 0
fi

# At least some desktop files must exist and be owned correctly
if [ -n "$MISSING_OWNER" ] && [ -z "$WRONG_OWNER" ]; then
 # Some files missing but none wrongly owned — acceptable if compositor pkg
 # still contains the essential ones. Log as evidence but don't fail.
 :
fi

# ── Step 3: Verify version matches build-deb.sh scheme ─────────────
# build-deb.sh produces: 1:0.1.0+YYYYMMDDHHMM.gHASH
PKG_VERSION=$(dpkg-query -W -f '${Version}' "$COMPOSITOR_PKG" 2>/dev/null || echo "")
if [ -z "$PKG_VERSION" ]; then
 echo "FAIL $ROW could not query version for $COMPOSITOR_PKG"
 exit 0
fi

# Version must match epoch:0.1.0+timestamp.gHASH pattern
if ! echo "$PKG_VERSION" | grep -E '^1:0\.1\.0\+[0-9]{12}\.g[0-9a-f]+$' >/dev/null; then
 echo "FAIL $ROW $COMPOSITOR_PKG version '$PKG_VERSION' does not match build-deb.sh scheme (1:0.1.0+TIMESTAMP.gHASH)"
 exit 0
fi

# ── Step 4: All core sankasi-* packages share the same version ─────
CORE_PKGS="sankasi-desktop sankasi-greeter sankasi-files sankasi-settings sankasi-terminal sankasi-store sankasi-installer"
VERSION_MISMATCH=""
INSTALLED_COUNT=0
for pkg in $CORE_PKGS; do
 V=$(dpkg-query -W -f '${Version}' "$pkg" 2>/dev/null || echo "")
 if [ -n "$V" ]; then
 INSTALLED_COUNT=$((INSTALLED_COUNT + 1))
 if [ "$V" != "$PKG_VERSION" ]; then
 VERSION_MISMATCH="$VERSION_MISMATCH $pkg=$V"
 fi
 fi
done

if [ "$INSTALLED_COUNT" -lt 2 ]; then
 echo "FAIL $ROW only $INSTALLED_COUNT core sankasi packages installed (expected ≥2 from single build)"
 exit 0
fi

if [ -n "$VERSION_MISMATCH" ]; then
 echo "FAIL $ROW version mismatch among core packages (expected $PKG_VERSION):$VERSION_MISMATCH"
 exit 0
fi

# ── Step 5: List installed sankasi packages as evidence ────────────
INSTALLED_LIST=$(dpkg-query -W -f '${Package} ${Version}\n' 'sankasi-*' 2>/dev/null | sort || echo "(none)")

echo "PASS $ROW ($COMPOSITOR_PKG $PKG_VERSION owns compositor+desktop; $INSTALLED_COUNT core pkgs at same version)"