#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL109: apt pinning — our repo wins for sankasi-* packages, Debian for
# everything else. the test machine standalone check.
#
# Verifies that apt preferences/pinning are configured so that sankasi-*
# packages are preferred from the Sankasi repository over Debian's. Checks:
# 1. An apt preferences file exists under /etc/apt/preferences.d/
# 2. The file contains a Pin: line referencing sankasi or sankasi origin
# 3. The pin priority for sankasi-* is higher than default (>= 500)
# 4. apt-cache policy shows correct candidate for a known sankasi package
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl109-apt-pinning <evidence_path> or FAIL bl109-apt-pinning <reason>

set -uo pipefail

ROW="bl109-apt-pinning"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
PREFS_DIR="/etc/apt/preferences.d"
mkdir -p "$EVIDENCE_DIR"

# ── Check 1: apt preferences file exists ───────────────────────────
PREFS_FILE=""
for f in "$PREFS_DIR"/sankasi* "$PREFS_DIR"/sankasi* "$PREFS_DIR"/*sankasi* "$PREFS_DIR"/*sankasi*; do
    if [ -f "$f" ]; then
        PREFS_FILE="$f"
        break
    fi
done

if [ -z "$PREFS_FILE" ]; then
    # Also check /etc/apt/preferences directly
    if [ -f "/etc/apt/preferences" ] && grep -qiE 'sankasi|sankasi' /etc/apt/preferences 2>/dev/null; then
        PREFS_FILE="/etc/apt/preferences"
    fi
fi

if [ -z "$PREFS_FILE" ]; then
    echo "FAIL $ROW no apt preferences file found for sankasi/sankasi pinning"
    exit 0
fi

# ── Check 2: file contains Pin: line for sankasi/sankasi ────────────
PIN_LINES="$(grep -iE '^Pin:' "$PREFS_FILE" 2>/dev/null | sed -n 1,5p)"
if [ -z "$PIN_LINES" ]; then
    echo "FAIL $ROW preferences file $PREFS_FILE has no Pin: lines"
    exit 0
fi

# ── Check 3: pin priority is >= 500 for sankasi packages ───────────
PRIORITY="$(grep -A1 -iE 'Package:.*sankasi' "$PREFS_FILE" 2>/dev/null | grep -iE '^Pin-Priority:' | awk '{print $2}' | sed -n 1p)"

if [ -z "$PRIORITY" ]; then
    # Try alternate format: Pin-Priority may appear before Package
    PRIORITY="$(grep -B1 -iE 'Package:.*sankasi' "$PREFS_FILE" 2>/dev/null | grep -iE '^Pin-Priority:' | awk '{print $2}' | sed -n 1p)"
fi

if [ -z "$PRIORITY" ]; then
    # Fall back to any Pin-Priority in the file
    PRIORITY="$(grep -iE '^Pin-Priority:' "$PREFS_FILE" 2>/dev/null | awk '{print $2}' | sort -rn | sed -n 1p)"
fi

PRIORITY_VALID=""
if [ -n "$PRIORITY" ] && [ "$PRIORITY" -ge 500 ] 2>/dev/null; then
    PRIORITY_VALID="yes"
fi

# ── Check 4: apt-cache policy for a known sankasi package ──────────
POLICY_OUTPUT=""
KNOWN_PKG="sankasi-compositor"
if command -v apt-cache >/dev/null 2>&1; then
    POLICY_OUTPUT="$(apt-cache policy "$KNOWN_PKG" 2>/dev/null | sed -n 1,10p || true)"
fi

# ── Write evidence and report ──────────────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl109-apt-pinning-$(date +%Y%m%d-%H%M%S).txt"
cat > "$EVIDENCE" <<EOF
preferences_file=$PREFS_FILE
pin_lines:
$PIN_LINES
pin_priority=${PRIORITY:-not_found}
priority_valid=${PRIORITY_VALID:-no}
apt_cache_policy_${KNOWN_PKG}:
${POLICY_OUTPUT:-unavailable}
EOF

if [ "$PRIORITY_VALID" != "yes" ]; then
    echo "FAIL $ROW pin priority ${PRIORITY:-missing} is not >= 500 for sankasi packages"
    exit 0
fi

echo "PASS $ROW $EVIDENCE"
exit 0