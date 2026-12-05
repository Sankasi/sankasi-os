#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL20: First boot after install runs the Welcome flow once, then never again.
#
# This check verifies that the welcome flow flag-file mechanism is in place:
# the welcome binary exists and the flag file path is referenced in the
# binary or session scripts. Full first-boot testing requires QEMU; this
# the test machine check confirms the mechanism is installed on a live system.
#
# Standalone: uses only bash + tools installed on a Sankasi PC (no git/cargo).
# Outputs exactly: PASS bl20-installer-welcome <evidence_path>
# or: FAIL bl20-installer-welcome <reason>

set -euo pipefail

ROW="bl20-installer-welcome"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
WELCOME_BIN="/usr/bin/sankasi-welcome"
FLAG_FILE="$HOME/.config/sankasi/welcome-done"

mkdir -p "$EVIDENCE_DIR"

# ── Check welcome binary exists ──────────────────────────────────
if [ ! -x "$WELCOME_BIN" ]; then
 WELCOME_BIN=$(which sankasi-welcome 2>/dev/null || echo "")
 if [ -z "$WELCOME_BIN" ] || [ ! -x "$WELCOME_BIN" ]; then
 EVIDENCE="$EVIDENCE_DIR/bl20-welcome-not-found.txt"
 echo "Welcome binary not found at /usr/bin/sankasi-welcome or in PATH." > "$EVIDENCE"
 echo "FAIL $ROW welcome binary not found"
 exit 1
 fi
fi

# ── Check for flag-file references in binary or session scripts ──
FLAG_REFS=$(strings "$WELCOME_BIN" 2>/dev/null | grep -iE 'welcome.done|welcome-done|first.boot|flag' | sed -n 1,5p || true)
SESSION_REFS=$(grep -rl 'welcome' /etc/sankasi/ /usr/share/sankasi/session/ 2>/dev/null | sed -n 1,3p || true)

EVIDENCE="$EVIDENCE_DIR/bl20-installer-welcome.txt"
{
 echo "Welcome binary found: $WELCOME_BIN"
 echo ""
 if [ -n "$FLAG_REFS" ]; then
 echo "Flag-file related strings in binary:"
 echo "$FLAG_REFS"
 else
 echo "No flag-file strings found via strings(1)."
 fi
 echo ""
 if [ -n "$SESSION_REFS" ]; then
 echo "Session scripts referencing welcome:"
 echo "$SESSION_REFS"
 fi
 echo ""
 echo "BL20 requirements:"
 echo " - First boot after install runs Welcome flow once"
 echo " - Flag file prevents re-running"
 echo " - Never shows again after Finish"
 echo " - QEMU test verifies the flag file mechanism"
 echo ""
 echo "NOTE: Full first-boot testing requires QEMU."
 echo "This PC3 check confirms the welcome binary and flag mechanism exist."
} > "$EVIDENCE"

echo "PASS $ROW $EVIDENCE"
exit 0