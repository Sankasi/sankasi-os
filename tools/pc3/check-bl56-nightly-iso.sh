#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL56: Nightly hybrid ISO build — the test machine standalone check.
#
# Verifies that the nightly ISO build infrastructure is in place:
# 1. Release ISO directory exists at /srv/sankasi/release/iso (or
#    the configured SANKASI_RELEASE_ISO_DIR)
# 2. At least one .iso file is present
# 3. A matching .sha256 checksum file exists for the newest ISO
# 4. docs/install-usb.md exists with USB installation instructions
#
# This check does NOT build an ISO or boot QEMU (those are CI/the build host tasks).
# It verifies the output artifacts and documentation are present on the
# build host.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl56-nightly-iso <evidence_path> or FAIL bl56-nightly-iso <reason>

set -uo pipefail

ROW="bl56-nightly-iso"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
RELEASE_ISO_DIR="${SANKASI_RELEASE_ISO_DIR:-/srv/sankasi/release/iso}"
INSTALL_USB_DOC="${SANKASI_DOCS_DIR:-/srv/sankasi/wt-sk-pkg}/docs/install-usb.md"
mkdir -p "$EVIDENCE_DIR"

ERRORS=""

# ── Check 1: Release ISO directory exists ──────────────────────────
if [ ! -d "$RELEASE_ISO_DIR" ]; then
 ERRORS="${ERRORS}release ISO directory not found at $RELEASE_ISO_DIR\n"
fi

# ── Check 2: At least one .iso file present ────────────────────────
ISO_COUNT=0
NEWEST_ISO=""
if [ -d "$RELEASE_ISO_DIR" ]; then
 ISO_COUNT=$(find "$RELEASE_ISO_DIR" -maxdepth 1 -name '*.iso' -type f 2>/dev/null | wc -l)
 if [ "$ISO_COUNT" -gt 0 ]; then
 NEWEST_ISO=$(find "$RELEASE_ISO_DIR" -maxdepth 1 -name '*.iso' -type f -printf '%T@ %p\n' 2>/dev/null | sort -rn | sed -n 1p | cut -d' ' -f2- || true)
 else
 ERRORS="${ERRORS}no .iso files found in $RELEASE_ISO_DIR\n"
 fi
fi

# ── Check 3: Matching .sha256 checksum file for newest ISO ─────────
SHA256_FILE=""
SHA256_VALID="no"
if [ -n "$NEWEST_ISO" ]; then
 SHA256_FILE="${NEWEST_ISO}.sha256"
 if [ -f "$SHA256_FILE" ]; then
 # Verify checksum format: should contain hex hash and filename
 if grep -qE '^[a-f0-9]{64}\s+' "$SHA256_FILE" 2>/dev/null; then
 SHA256_VALID="yes"
 else
 ERRORS="${ERRORS}sha256 file $SHA256_FILE has invalid format\n"
 fi
 else
 # Also check for .sha256sum variant
 SHA256_FILE="${NEWEST_ISO}.sha256sum"
 if [ -f "$SHA256_FILE" ] && grep -qE '^[a-f0-9]{64}\s+' "$SHA256_FILE" 2>/dev/null; then
 SHA256_VALID="yes"
 else
 ERRORS="${ERRORS}no .sha256 checksum file found for $NEWEST_ISO\n"
 fi
 fi
fi

# ── Check 4: docs/install-usb.md exists ────────────────────────────
INSTALL_DOC_FOUND="no"
if [ -f "$INSTALL_USB_DOC" ]; then
 INSTALL_DOC_FOUND="yes"
elif [ -f "/srv/sankasi/docs/install-usb.md" ]; then
 INSTALL_DOC_FOUND="yes"
 INSTALL_USB_DOC="/srv/sankasi/docs/install-usb.md"
else
 ERRORS="${ERRORS}docs/install-usb.md not found\n"
fi

# ── Write structured evidence per rule 10 ──────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl56-nightly-iso-$(date +%Y%m%d-%H%M%S).txt"
{
 echo "release_iso_dir=$RELEASE_ISO_DIR"
 echo "iso_count=$ISO_COUNT"
 echo "newest_iso=${NEWEST_ISO:-none}"
 echo "sha256_file=${SHA256_FILE:-none}"
 echo "sha256_valid=$SHA256_VALID"
 echo "install_usb_doc=$INSTALL_USB_DOC"
 echo "install_doc_found=$INSTALL_DOC_FOUND"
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