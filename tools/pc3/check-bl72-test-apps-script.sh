#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL72: tools/test-apps.sh installs third-party test clients — the test machine standalone check.
#
# Verifies that tools/test-apps.sh exists, is executable, and references
# the required third-party test clients used by BL68-BL71 compositor tests:
# gtk3-demo, gtk4-demo, qt6 example, weston-simple-* clients, firefox-esr.
#
# This check does NOT run the script (it installs packages into a container).
# It verifies the script is present and correctly configured.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl72-test-apps-script <evidence_path> or FAIL bl72-test-apps-script <reason>

set -uo pipefail

ROW="bl72-test-apps-script"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
SCRIPT_PATHS="/srv/sankasi/wt-sk-pkg/tools/test-apps.sh /srv/sankasi/tools/test-apps.sh ./tools/test-apps.sh"
mkdir -p "$EVIDENCE_DIR"

ERRORS=""
FOUND_SCRIPT=""

# ── Check 1: Script exists and is executable ───────────────────────
for candidate in $SCRIPT_PATHS; do
    if [ -f "$candidate" ]; then
        FOUND_SCRIPT="$candidate"
        break
    fi
done

if [ -z "$FOUND_SCRIPT" ]; then
    # Search more broadly
    FOUND_SCRIPT=$(find /srv/sankasi -name 'test-apps.sh' -type f 2>/dev/null | sed -n 1p)
fi

if [ -z "$FOUND_SCRIPT" ] || [ ! -f "$FOUND_SCRIPT" ]; then
    echo "FAIL $ROW tools/test-apps.sh not found in repository"
    exit 0
fi

if [ ! -x "$FOUND_SCRIPT" ]; then
    ERRORS="${ERRORS}tools/test-apps.sh is not executable\n"
fi

# ── Check 2: Script references required test clients ───────────────
SCRIPT_CONTENT=$(cat "$FOUND_SCRIPT" 2>/dev/null || echo "")

MISSING_CLIENTS=""
for client in gtk3-demo gtk4-demo firefox-esr; do
    if ! echo "$SCRIPT_CONTENT" | grep -i "$client" >/dev/null; then
        MISSING_CLIENTS="${MISSING_CLIENTS}${client} "
    fi
done

# Check for qt6 (qt6-base-examples, qt6-wayland-examples, or similar)
if ! echo "$SCRIPT_CONTENT" | grep -iE 'qt6|qtbase|qtwayland' >/dev/null; then
    MISSING_CLIENTS="${MISSING_CLIENTS}qt6-example "
fi

# Check for weston-simple-* (weston-simple-shm, weston-simple-damage, etc.)
if ! echo "$SCRIPT_CONTENT" | grep -iE 'weston-simple|weston.*shm|weston.*damage' >/dev/null; then
    MISSING_CLIENTS="${MISSING_CLIENTS}weston-simple-client "
fi

if [ -n "$MISSING_CLIENTS" ]; then
    ERRORS="${ERRORS}script missing references to:${MISSING_CLIENTS}\n"
fi

# ── Check 3: Script has install logic (apt-get/install/pacman) ─────
HAS_INSTALL_LOGIC="no"
if echo "$SCRIPT_CONTENT" | grep -iE 'apt-get|apt install|dnf install|pacman|apk add|xbps-install' >/dev/null; then
    HAS_INSTALL_LOGIC="yes"
else
    ERRORS="${ERRORS}script has no package install commands\n"
fi

# ── Write structured evidence per rule 10 ──────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl72-test-apps-script-$(date +%Y%m%d-%H%M%S).txt"
{
    echo "script_path=$FOUND_SCRIPT"
    echo "executable=$([ -x "$FOUND_SCRIPT" ] && echo yes || echo no)"
    echo "has_install_logic=$HAS_INSTALL_LOGIC"
    echo "missing_clients=${MISSING_CLIENTS:-none}"
    echo "script_size=$(wc -c < "$FOUND_SCRIPT" 2>/dev/null || echo 0) bytes"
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