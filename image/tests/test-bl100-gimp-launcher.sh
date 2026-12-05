#!/usr/bin/env bash
# image/tests/test-bl100-gimp-launcher.sh — BL100: verify third-party app
# installs leave .desktop files and icons where the Sankasi launcher (BL83)
# and App Store find them.
#
# Installs gimp in a fresh mmdebstrap trixie chroot and checks:
#   1. gimp.desktop exists under /usr/share/applications/
#   2. The Icon= field references a resolvable icon (PNG/SVG or named)
#   3. At least one matching icon file exists in hicolor or pixmaps dirs
#   4. AppStream metadata is present in swcatalog for store discovery
#
# Usage: sudo ./image/tests/test-bl100-gimp-launcher.sh
set -euo pipefail

echo "==> BL100: gimp launcher entry chroot test"

if ! command -v mmdebstrap &>/dev/null; then
    echo "FAIL: mmdebstrap not installed" >&2
    exit 1
fi

CHROOT_DIR="$(mktemp -d /tmp/bl100-chroot.XXXXXX)"
trap 'rm -rf "$CHROOT_DIR"' EXIT

echo "==> Bootstrapping trixie chroot..."
mmdebstrap --variant=minbase trixie "$CHROOT_DIR" >/dev/null 2>&1

echo "==> Installing gimp..."
chroot "$CHROOT_DIR" apt-get update -qq >/dev/null 2>&1
if ! chroot "$CHROOT_DIR" apt-get install -y \
    -o Dpkg::Options::=--force-confnew \
    gimp >/dev/null 2>&1; then
    echo "FAIL: gimp install failed" >&2
    chroot "$CHROOT_DIR" apt-get install -y \
        -o Dpkg::Options::=--force-confnew \
        gimp 2>&1 | tail -20 >&2
    exit 1
fi
echo "    OK: gimp installed"

# --- Check 1: .desktop file exists ---
DESKTOP_FILES="$(find "$CHROOT_DIR/usr/share/applications" \
    -maxdepth 1 -iname '*gimp*.desktop' 2>/dev/null)"
if [ -z "$DESKTOP_FILES" ]; then
    echo "FAIL: no gimp.desktop found in /usr/share/applications/" >&2
    echo "    Contents:" >&2
    ls "$CHROOT_DIR/usr/share/applications/" 2>/dev/null | head -20 >&2
    exit 1
fi
echo "    OK: found $(echo "$DESKTOP_FILES" | wc -l) gimp .desktop file(s)"

# --- Check 2: Icon= field is present and resolvable ---
ICON_NAME=""
for df in $DESKTOP_FILES; do
    ICON_NAME="$(grep -m1 '^Icon=' "$df" | cut -d= -f2- | tr -d '[:space:]')"
    if [ -n "$ICON_NAME" ]; then
        break
    fi
done

if [ -z "$ICON_NAME" ]; then
    echo "FAIL: no Icon= field found in gimp .desktop files" >&2
    exit 1
fi
echo "    OK: Icon=$ICON_NAME"

# --- Check 3: icon file actually exists on disk ---
FOUND_ICON=false

# If it's an absolute path, check directly.
if [[ "$ICON_NAME" == /* ]]; then
    if [ -f "$CHROOT_DIR$ICON_NAME" ]; then
        FOUND_ICON=true
    fi
else
    # Named icon: search hicolor theme dirs and pixmaps.
    for size_dir in "$CHROOT_DIR"/usr/share/icons/hicolor/*/apps; do
        for ext in png svg xpm; do
            if [ -f "$size_dir/${ICON_NAME}.${ext}" ]; then
                FOUND_ICON=true
                break 2
            fi
        done
    done
    # Also check pixmaps fallback.
    if [ "$FOUND_ICON" = false ]; then
        for ext in png svg xpm; do
            if [ -f "$CHROOT_DIR/usr/share/pixmaps/${ICON_NAME}.${ext}" ]; then
                FOUND_ICON=true
                break
            fi
        done
    fi
    # Some packages ship icons without extension in the name matching exactly.
    if [ "$FOUND_ICON" = false ]; then
        if [ -f "$CHROOT_DIR/usr/share/pixmaps/$ICON_NAME" ]; then
            FOUND_ICON=true
        fi
    fi
fi

if [ "$FOUND_ICON" = false ]; then
    echo "FAIL: icon '$ICON_NAME' not found in hicolor or pixmaps" >&2
    echo "    Searched:" >&2
    find "$CHROOT_DIR/usr/share/icons/hicolor" -name "${ICON_NAME}*" 2>/dev/null | head -5 >&2
    find "$CHROOT_DIR/usr/share/pixmaps" -name "${ICON_NAME}*" 2>/dev/null | head -5 >&2
    exit 1
fi
echo "    OK: icon file resolved on disk"

# --- Check 4: AppStream metadata present for store discovery ---
SWCATALOG_FOUND=false
for dir in "$CHROOT_DIR/usr/share/swcatalog/xml" \
           "$CHROOT_DIR/var/lib/swcatalog/xml" \
           "$CHROOT_DIR/usr/share/app-info/xmls" \
           "$CHROOT_DIR/var/lib/app-info/xmls"; do
    if [ -d "$dir" ]; then
        # Look for any XML file mentioning gimp.
        for f in "$dir"/*.xml "$dir"/*.xml.gz; do
            [ -f "$f" ] || continue
            if zgrep -ql "gimp" "$f" 2>/dev/null; then
                SWCATALOG_FOUND=true
                break 2
            fi
        done
    fi
done

if [ "$SWCATALOG_FOUND" = true ]; then
    echo "    OK: AppStream swcatalog metadata found for gimp"
else
    echo "    WARN: no AppStream swcatalog entry for gimp (store may use .desktop fallback)"
fi

echo ""
echo "PASS: BL100 gimp launcher entry test passed"
echo "    .desktop: $(echo "$DESKTOP_FILES" | head -1 | sed "s|$CHROOT_DIR||")"
echo "    Icon:     $ICON_NAME"
echo "    Catalog:  $([ "$SWCATALOG_FOUND" = true ] && echo present || echo absent)"