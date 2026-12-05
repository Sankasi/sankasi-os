#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL239: DEP-11 swcatalog icons — the test machine standalone check.
#
# Verifies that apt has fetched Debian DEP-11 metadata with 64x64 icons
# and that appstreamcli refresh-cache has unpacked them into
# /var/lib/swcatalog/icons/<origin>/64x64/. The apt.conf.d snippet enables
# Components + icons tarballs; apt downloads the tarballs but does not
# extract them — appstreamcli refresh-cache --force does.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl239-dep11-icons <evidence_path> or FAIL bl239-dep11-icons <reason>

set -euo pipefail

ROW="bl239-dep11-icons"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
mkdir -p "$EVIDENCE_DIR"

SWCATALOG_DIR="/var/lib/swcatalog/icons"
APT_CONF_DIR="/etc/apt/apt.conf.d"
APT_LISTS_DIR="/var/lib/apt/lists"

# ── Check 1: apt.conf.d snippet for DEP-11 exists ─────────────────
FOUND_APT_CONF=""
if [ -d "$APT_CONF_DIR" ]; then
    for f in "$APT_CONF_DIR"/*; do
        if grep -ql 'swcatalog\|dep11\|icons.*tar' "$f" 2>/dev/null; then
            FOUND_APT_CONF="$f"
            break
        fi
    done
fi

if [ -z "$FOUND_APT_CONF" ]; then
    echo "FAIL $ROW no apt.conf.d snippet enabling DEP-11/swcatalog icons found in $APT_CONF_DIR"
    exit 0
fi

# ── Check 2: apt downloaded the icon tarballs ──────────────────────
ICON_TARBALL_COUNT=$(find "$APT_LISTS_DIR" -name '*_dep11_icons-64x64.tar.gz*' -type f 2>/dev/null | wc -l)
if [ "$ICON_TARBALL_COUNT" -eq 0 ]; then
    echo "FAIL $ROW no DEP-11 icon tarballs found in $APT_LISTS_DIR (apt update may not have run)"
    exit 0
fi

# ── Check 3: postinst ran appstreamcli refresh-cache (marker) ─────
MARKER="/var/lib/sankasi/dep11-icons-unpacked"
if [ ! -f "$MARKER" ]; then
    echo "FAIL $ROW postinst marker $MARKER missing — appstreamcli refresh-cache may not have run after install"
    exit 0
fi

# ── Check 4: swcatalog icons directory exists ──────────────────────
if [ ! -d "$SWCATALOG_DIR" ]; then
    echo "FAIL $ROW swcatalog icons directory $SWCATALOG_DIR does not exist (appstreamcli refresh-cache ran but may have failed to create icon cache)"
    exit 0
fi

# ── Check 5: at least one 64x64 PNG icon exists ───────────────────
ICON_COUNT=$(find "$SWCATALOG_DIR" -path '*/64x64/*.png' -type f 2>/dev/null | wc -l)

if [ "$ICON_COUNT" -eq 0 ]; then
    DIRS=$(ls -1 "$SWCATALOG_DIR" 2>/dev/null | sed -n 1,5p || echo "(empty)")
    echo "FAIL $ROW no 64x64 PNG icons found under $SWCATALOG_DIR (dirs: $DIRS; tarballs: $ICON_TARBALL_COUNT; marker present)"
    exit 0
fi

# ── Evidence: screenshot of Store showing app icons ────────────────
BEFORE_COUNT=$(ls -1 "$EVIDENCE_DIR"/Screenshot*.png 2>/dev/null | wc -l)
sudo -n /usr/local/bin/sk-press --settle 2.0 --hold 0.1 Print
sleep 1.0
AFTER_COUNT=$(ls -1 "$EVIDENCE_DIR"/Screenshot*.png 2>/dev/null | wc -l)

SCREENSHOT=""
if [ "$AFTER_COUNT" -gt "$BEFORE_COUNT" ]; then
    SCREENSHOT=$(ls -1t "$EVIDENCE_DIR"/Screenshot*.png 2>/dev/null | sed -n 1p)
fi

EVIDENCE="${SCREENSHOT:-no-screenshot}"
echo "PASS $ROW $EVIDENCE ($ICON_COUNT icons in $SWCATALOG_DIR, $ICON_TARBALL_COUNT tarballs in apt lists, apt conf: $FOUND_APT_CONF)"