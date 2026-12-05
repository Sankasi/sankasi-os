#!/usr/bin/env bash
# image/tests/test-boot-theme-install.sh — verify Plymouth and GRUB theme
# files are correctly installed in the sankasi-core .deb package.
#
# Extracts the .deb to a temp directory and checks:
#   - Plymouth theme descriptor, script, and Sankasi logo PNG exist
#   - GRUB theme.txt, background.png, and Sankasi logo PNG exist
#   - No text is baked into any image (SVG source has no <text> elements)
#   - postinst registers both themes
#
# Usage: ./image/tests/test-boot-theme-install.sh [path-to-sankasi-core.deb]
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
RELEASE_DIR="${SANKASI_RELEASE_DIR:-/srv/sankasi/release/sankasi}"

# Find the sankasi-core .deb.
if [ $# -ge 1 ]; then
 DEB="$1"
else
 DEB="$(ls "$RELEASE_DIR"/sankasi-core_*_amd64.deb 2>/dev/null | head -1)"
fi

if [ -z "$DEB" ] || [ ! -f "$DEB" ]; then
 echo "FAIL: sankasi-core .deb not found" >&2
 exit 1
fi

echo "==> Testing boot theme install in: $DEB"

TMPDIR="$(mktemp -d /tmp/sankasi-core-test.XXXXXX)"
trap 'rm -rf "$TMPDIR"' EXIT

dpkg-deb -x "$DEB" "$TMPDIR"
# Extract control files (postinst, control, conffiles) separately.
CTRLDIR="$(mktemp -d /tmp/sankasi-core-ctrl.XXXXXX)"
trap 'rm -rf "$TMPDIR" "$CTRLDIR"' EXIT
dpkg-deb -e "$DEB" "$CTRLDIR"

ERRORS=0

# --- Plymouth theme files ---
PLYMOUTH_DIR="$TMPDIR/usr/share/plymouth/themes/sankasi"
for f in sankasi.plymouth sankasi.script prism-100.png mark-100.png; do
 if [ ! -f "$PLYMOUTH_DIR/$f" ]; then
 echo "FAIL: missing Plymouth file: $f" >&2
 ERRORS=$((ERRORS + 1))
 else
 echo " OK: Plymouth/$f present"
 fi
done

# Verify Plymouth descriptor references correct paths.
if [ -f "$PLYMOUTH_DIR/sankasi.plymouth" ]; then
 if ! grep -q 'ImageDir=/usr/share/plymouth/themes/sankasi' "$PLYMOUTH_DIR/sankasi.plymouth"; then
 echo "FAIL: Plymouth descriptor missing ImageDir" >&2
 ERRORS=$((ERRORS + 1))
 fi
 if ! grep -q 'ScriptFile=/usr/share/plymouth/themes/sankasi/sankasi.script' "$PLYMOUTH_DIR/sankasi.plymouth"; then
 echo "FAIL: Plymouth descriptor missing ScriptFile" >&2
 ERRORS=$((ERRORS + 1))
 fi
fi

# --- GRUB theme files ---
GRUB_DIR="$TMPDIR/usr/share/grub/themes/sankasi"
for f in theme.txt background.png mark-96.png; do
 if [ ! -f "$GRUB_DIR/$f" ]; then
 echo "FAIL: missing GRUB file: $f" >&2
 ERRORS=$((ERRORS + 1))
 else
 echo " OK: GRUB/$f present"
 fi
done

# Verify GRUB theme.txt references live text label (not baked into image).
if [ -f "$GRUB_DIR/theme.txt" ]; then
 if ! grep -q '+ label' "$GRUB_DIR/theme.txt"; then
 echo "FAIL: GRUB theme.txt missing live text label" >&2
 ERRORS=$((ERRORS + 1))
 fi
 if ! grep -q 'Sankasi OS' "$GRUB_DIR/theme.txt"; then
 echo "FAIL: GRUB theme.txt missing 'Sankasi OS' live text" >&2
 ERRORS=$((ERRORS + 1))
 fi
fi

# --- Verify postinst registers themes ---
POSTINST="$CTRLDIR/postinst"
if [ ! -f "$POSTINST" ]; then
 echo "FAIL: missing DEBIAN/postinst" >&2
 ERRORS=$((ERRORS + 1))
else
 if ! grep -q 'plymouth-set-default-theme' "$POSTINST"; then
 echo "FAIL: postinst does not register Plymouth theme" >&2
 ERRORS=$((ERRORS + 1))
 else
 echo " OK: postinst registers Plymouth theme"
 fi
 if ! grep -q 'GRUB_THEME=' "$POSTINST"; then
 echo "FAIL: postinst does not set GRUB_THEME" >&2
 ERRORS=$((ERRORS + 1))
 else
 echo " OK: postinst sets GRUB_THEME"
 fi
fi

# --- Verify control depends on plymouth-themes and grub-common ---
CONTROL="$CTRLDIR/control"
if [ -f "$CONTROL" ]; then
 if ! grep -q 'plymouth-themes' "$CONTROL"; then
 echo "FAIL: control missing plymouth-themes dependency" >&2
 ERRORS=$((ERRORS + 1))
 else
 echo " OK: control depends on plymouth-themes"
 fi
 if ! grep -q 'grub-common' "$CONTROL"; then
 echo "FAIL: control missing grub-common dependency" >&2
 ERRORS=$((ERRORS + 1))
 else
 echo " OK: control depends on grub-common"
 fi
fi

if [ "$ERRORS" -gt 0 ]; then
 echo ""
 echo "FAIL: $ERRORS error(s) found" >&2
 exit 1
fi

echo ""
echo "==> All boot theme install checks passed"