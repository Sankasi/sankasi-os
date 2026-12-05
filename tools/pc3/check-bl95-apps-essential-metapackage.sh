#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL95: sankasi-apps-essential metapackage — the test machine standalone check.
#
# Verifies that the sankasi-apps-essential metapackage is available and
# correctly configured:
# 1. Package is known to dpkg (installed or available)
# 2. Recommends firefox-esr, an image viewer, and a PDF viewer
# 3. Is recommended by sankasi-desktop-full
#
# This check does NOT install packages. It queries dpkg/apt metadata only.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl95-apps-essential <evidence_path> or FAIL bl95-apps-essential <reason>

set -uo pipefail

ROW="bl95-apps-essential"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"

ERRORS=""

# ── Check 1: Package known to dpkg ─────────────────────────────────
PKG_STATUS=$(dpkg -s sankasi-apps-essential 2>/dev/null | grep '^Status:' || echo "")
PKG_AVAILABLE="no"
if echo "$PKG_STATUS" | grep 'install ok installed' >/dev/null; then
    PKG_AVAILABLE="installed"
elif apt-cache show sankasi-apps-essential >/dev/null 2>&1; then
    PKG_AVAILABLE="available"
fi

if [ "$PKG_AVAILABLE" = "no" ]; then
    ERRORS="${ERRORS}sankasi-apps-essential not found in dpkg or apt cache\n"
fi

# ── Check 2: Recommends firefox-esr ────────────────────────────────
RECOMMENDS_FIREFOX="no"
if [ "$PKG_AVAILABLE" != "no" ]; then
    RECOMMENDS=$(apt-cache show sankasi-apps-essential 2>/dev/null | grep -i '^Recommends:' || dpkg -s sankasi-apps-essential 2>/dev/null | grep -i '^Recommends:' || echo "")
    if echo "$RECOMMENDS" | grep -i 'firefox-esr\|firefox' >/dev/null; then
        RECOMMENDS_FIREFOX="yes"
    else
        ERRORS="${ERRORS}sankasi-apps-essential does not recommend firefox-esr\n"
    fi
fi

# ── Check 3: Recommends an image viewer ────────────────────────────
RECOMMENDS_IMAGE_VIEWER="no"
if [ "$PKG_AVAILABLE" != "no" ]; then
    RECOMMENDS=$(apt-cache show sankasi-apps-essential 2>/dev/null | grep -i '^Recommends:' || dpkg -s sankasi-apps-essential 2>/dev/null | grep -i '^Recommends:' || echo "")
    if echo "$RECOMMENDS" | grep -iE 'eog|gwenview|feh|sxiv|imv|sankasi-image-viewer|image.viewer' >/dev/null; then
        RECOMMENDS_IMAGE_VIEWER="yes"
    else
        ERRORS="${ERRORS}sankasi-apps-essential does not recommend an image viewer\n"
    fi
fi

# ── Check 4: Recommends a PDF viewer ───────────────────────────────
RECOMMENDS_PDF_VIEWER="no"
if [ "$PKG_AVAILABLE" != "no" ]; then
    RECOMMENDS=$(apt-cache show sankasi-apps-essential 2>/dev/null | grep -i '^Recommends:' || dpkg -s sankasi-apps-essential 2>/dev/null | grep -i '^Recommends:' || echo "")
    if echo "$RECOMMENDS" | grep -iE 'evince|okular|zathura|atril|sankasi-pdf-viewer|pdf.viewer' >/dev/null; then
        RECOMMENDS_PDF_VIEWER="yes"
    else
        ERRORS="${ERRORS}sankasi-apps-essential does not recommend a PDF viewer\n"
    fi
fi

# ── Check 5: Recommended by sankasi-desktop-full ───────────────────
RECOMMENDED_BY_FULL="no"
if apt-cache show sankasi-desktop-full >/dev/null 2>&1; then
    FULL_RECOMMENDS=$(apt-cache show sankasi-desktop-full 2>/dev/null | grep -i '^Recommends:' || echo "")
    if echo "$FULL_RECOMMENDS" | grep -i 'sankasi-apps-essential' >/dev/null; then
        RECOMMENDED_BY_FULL="yes"
    else
        ERRORS="${ERRORS}sankasi-desktop-full does not recommend sankasi-apps-essential\n"
    fi
else
    # sankasi-desktop-full may not be in apt cache yet; check dpkg
    FULL_RECOMMENDS=$(dpkg -s sankasi-desktop-full 2>/dev/null | grep -i '^Recommends:' || echo "")
    if echo "$FULL_RECOMMENDS" | grep -i 'sankasi-apps-essential' >/dev/null; then
        RECOMMENDED_BY_FULL="yes"
    fi
fi

# ── Write structured evidence per rule 10 ──────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl95-apps-essential-$(date +%Y%m%d-%H%M%S).txt"
{
    echo "package_status=$PKG_AVAILABLE"
    echo "recommends_firefox=$RECOMMENDS_FIREFOX"
    echo "recommends_image_viewer=$RECOMMENDS_IMAGE_VIEWER"
    echo "recommends_pdf_viewer=$RECOMMENDS_PDF_VIEWER"
    echo "recommended_by_desktop_full=$RECOMMENDED_BY_FULL"
    if [ -n "$ERRORS" ]; then
        echo ""
        echo "Errors:"
        printf "%b" "$ERRORS"
    fi
} > "$EVIDENCE"

if [ -n "$ERRORS" ]; then
    echo "FAIL $ROW $(printf "%b" "$ERRORS" | sed -n 1p | tr -d '\n')"
    exit 0
fi

echo "PASS $ROW $EVIDENCE"