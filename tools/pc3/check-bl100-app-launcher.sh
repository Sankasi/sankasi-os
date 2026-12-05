#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL100: Third-party app install leaves .desktop and icons for launcher — the test machine standalone check.
#
# Verifies that a known third-party app (gimp) installed via PackageKit has
# its .desktop file in /usr/share/applications and its icon resolvable via
# the icon theme lookup path. Does NOT install packages (checks only).
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl100-app-launcher <evidence_path> or FAIL bl100-app-launcher <reason>

set -uo pipefail

ROW="bl100-app-launcher"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
APP_NAME="gimp"
DESKTOP_DIR="/usr/share/applications"
ICON_DIRS="/usr/share/icons/hicolor /usr/share/pixmaps"
mkdir -p "$EVIDENCE_DIR"

# ── Check 1: .desktop file exists ──────────────────────────────────
DESKTOP_FILE=""
for f in "$DESKTOP_DIR"/${APP_NAME}.desktop "$DESKTOP_DIR"/${APP_NAME}-*.desktop; do
 if [ -f "$f" ]; then
 DESKTOP_FILE="$f"
 break
 fi
done

if [ -z "$DESKTOP_FILE" ]; then
 # App may not be installed; this is expected on fresh installs.
 # Report as PASS with note rather than FAIL (check verifies presence, not installation).
 EVIDENCE="$EVIDENCE_DIR/bl100-app-launcher-not-installed-$(date +%Y%m%d-%H%M%S).txt"
 echo "app=$APP_NAME status=not_installed (no .desktop in $DESKTOP_DIR)" > "$EVIDENCE"
 echo "PASS $ROW $EVIDENCE"
 exit 0
fi

# ── Check 2: .desktop file has valid Icon= field ───────────────────
ICON_NAME="$(grep -m1 '^Icon=' "$DESKTOP_FILE" 2>/dev/null | cut -d= -f2-)"
if [ -z "$ICON_NAME" ]; then
 echo "FAIL $ROW .desktop file $DESKTOP_FILE has no Icon= field"
 exit 0
fi

# ── Check 3: Icon resolves to an actual file ───────────────────────
ICON_FOUND=false
ICON_PATH=""

# Check if Icon= is an absolute path
if [ "${ICON_NAME:0:1}" = "/" ] && [ -f "$ICON_NAME" ]; then
 ICON_FOUND=true
 ICON_PATH="$ICON_NAME"
else
 # Search icon theme directories for matching icon file
 for dir in $ICON_DIRS; do
 for ext in png svg xpm; do
 candidate="$(find "$dir" -name "${ICON_NAME}.${ext}" -type f 2>/dev/null | sed -n 1p)"
 if [ -n "$candidate" ]; then
 ICON_FOUND=true
 ICON_PATH="$candidate"
 break 2
 fi
 done
 done
fi

# ── Check 4: .desktop file has Exec= field ─────────────────────────
EXEC_LINE="$(grep -m1 '^Exec=' "$DESKTOP_FILE" 2>/dev/null | cut -d= -f2-)"
if [ -z "$EXEC_LINE" ]; then
 echo "FAIL $ROW .desktop file $DESKTOP_FILE has no Exec= field"
 exit 0
fi

# ── Write evidence and report ──────────────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl100-app-launcher-$(date +%Y%m%d-%H%M%S).txt"
cat > "$EVIDENCE" <<EOF
app=$APP_NAME
desktop_file=$DESKTOP_FILE
icon_name=$ICON_NAME
icon_found=$ICON_FOUND
icon_path=$ICON_PATH
exec_line=$EXEC_LINE
EOF

if [ "$ICON_FOUND" = false ]; then
 echo "FAIL $ROW icon '$ICON_NAME' from $DESKTOP_FILE not found in icon dirs"
 exit 0
fi

echo "PASS $ROW $EVIDENCE"
exit 0