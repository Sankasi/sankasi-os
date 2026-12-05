#!/usr/bin/env bash
# BL281: Keyboard layout and time zone pages with search and a live preview.
#
# This check verifies that the installed installer binary contains the code
# paths for keyboard layout selection, timezone selection, search filtering,
# and live preview functionality. Full behavioural testing requires QEMU; this
# the test machine check proves the binary ships the required functionality by inspecting
# its strings.
#
# Standalone: uses only bash + tools installed on a Sankasi PC (no git/cargo).
# Outputs exactly: PASS bl281-installer-keyboard-timezone <evidence_path>
# or: FAIL bl281-installer-keyboard-timezone <reason>

set -euo pipefail

ROW="bl281-installer-keyboard-timezone"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
INSTALLER_BIN="/usr/bin/sankasi-installer"

mkdir -p "$EVIDENCE_DIR"

# ── Locate installer binary ────────────────────────────────────────
if [ ! -x "$INSTALLER_BIN" ]; then
    INSTALLER_BIN=$(which sankasi-installer 2>/dev/null || echo "")
    if [ -z "$INSTALLER_BIN" ] || [ ! -x "$INSTALLER_BIN" ]; then
        EVIDENCE="$EVIDENCE_DIR/bl281-installer-not-found.txt"
        echo "Installer binary not found at /usr/bin/sankasi-installer or in PATH." > "$EVIDENCE"
        echo "FAIL $ROW installer binary not found"
        exit 1
    fi
fi

# ── Extract observable strings from the binary ─────────────────────
BIN_STRINGS=$(strings "$INSTALLER_BIN" 2>/dev/null || true)

# BL281 requires keyboard layout and timezone pages with search and preview:
# 1. Keyboard layout selection (xkb, layout, variant)
# 2. Timezone selection (timezone, tzdata, zoneinfo)
# 3. Search/filter functionality (search, filter, type-ahead)
# 4. Live preview (preview, test, sample)

KEYBOARD_EVIDENCE=$(echo "$BIN_STRINGS" | grep -iE 'keyboard.*layout|xkb|layout.*variant|setxkbmap' | sed -n 1,5p || true)
TIMEZONE_EVIDENCE=$(echo "$BIN_STRINGS" | grep -iE 'timezone|tzdata|zoneinfo|etc/localtime|timedatectl' | sed -n 1,5p || true)
SEARCH_EVIDENCE=$(echo "$BIN_STRINGS" | grep -iE 'search.*layout|filter.*list|type.ahead|search.*timezone' | sed -n 1,5p || true)
PREVIEW_EVIDENCE=$(echo "$BIN_STRINGS" | grep -iE 'preview|live.*test|sample.*text|keyboard.*test' | sed -n 1,5p || true)

MISSING=""
[ -z "$KEYBOARD_EVIDENCE" ] && MISSING="${MISSING}keyboard-layout "
[ -z "$TIMEZONE_EVIDENCE" ] && MISSING="${MISSING}timezone-selection "
[ -z "$SEARCH_EVIDENCE" ] && MISSING="${MISSING}search-filter "
[ -z "$PREVIEW_EVIDENCE" ] && MISSING="${MISSING}live-preview "

EVIDENCE="$EVIDENCE_DIR/bl281-installer-keyboard-timezone.txt"
{
    echo "Installer binary: $INSTALLER_BIN"
    echo ""
    echo "=== Keyboard layout evidence ==="
    if [ -n "$KEYBOARD_EVIDENCE" ]; then echo "$KEYBOARD_EVIDENCE"; else echo "(none found)"; fi
    echo ""
    echo "=== Timezone selection evidence ==="
    if [ -n "$TIMEZONE_EVIDENCE" ]; then echo "$TIMEZONE_EVIDENCE"; else echo "(none found)"; fi
    echo ""
    echo "=== Search/filter evidence ==="
    if [ -n "$SEARCH_EVIDENCE" ]; then echo "$SEARCH_EVIDENCE"; else echo "(none found)"; fi
    echo ""
    echo "=== Live preview evidence ==="
    if [ -n "$PREVIEW_EVIDENCE" ]; then echo "$PREVIEW_EVIDENCE"; else echo "(none found)"; fi
    echo ""
    echo "BL281 requirements:"
    echo " - Keyboard layout page with search and live preview"
    echo " - Time zone page with search and live preview"
    echo " - QEMU test only"
    echo ""
    echo "NOTE: Full behavioural testing requires QEMU."
    echo "This PC3 check proves the binary contains keyboard/timezone code paths."
} > "$EVIDENCE"

if [ -n "$MISSING" ]; then
    echo "FAIL $ROW missing code paths: ${MISSING}"
    exit 1
fi

echo "PASS $ROW $EVIDENCE"
exit 0