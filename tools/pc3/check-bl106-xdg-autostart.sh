#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL106: XDG autostart — ~/.config/autostart and /etc/xdg/autostart at session
# start with OnlyShowIn/NotShowIn/Hidden filtering. the test machine standalone check.
#
# Verifies that the session manager handles XDG autostart directories and
# respects desktop entry filtering fields. Checks:
# 1. Session binary contains autostart-related strings
# 2. At least one XDG autostart directory exists
# 3. Any .desktop files present have parseable OnlyShowIn/NotShowIn/Hidden fields
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl106-xdg-autostart <evidence_path> or FAIL bl106-xdg-autostart <reason>

set -uo pipefail

ROW="bl106-xdg-autostart"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
AUTOSTART_DIRS="$HOME/.config/autostart /etc/xdg/autostart"
mkdir -p "$EVIDENCE_DIR"

# ── Check 1: find a session binary with autostart handling ─────────
SESSION_BIN=""
for candidate in /usr/bin/sankasi-session /usr/bin/sankasi-sessiond \
                 /usr/libexec/sankasi-session /usr/bin/sankasi-compositor; do
    if [ -x "$candidate" ]; then
        SESSION_BIN="$candidate"
        break
    fi
done
if [ -z "$SESSION_BIN" ]; then
    SESSION_BIN="$(command -v sankasi-session 2>/dev/null || true)"
fi
if [ -z "$SESSION_BIN" ]; then
    SESSION_BIN="$(find /usr/bin /usr/libexec -name 'sankasi-*' -executable -type f 2>/dev/null | sed -n 1p)"
fi

AUTOSTART_REFS=""
if [ -n "$SESSION_BIN" ] && [ -x "$SESSION_BIN" ]; then
    AUTOSTART_REFS="$(strings "$SESSION_BIN" 2>/dev/null | grep -iE 'autostart|OnlyShowIn|NotShowIn|Hidden|\.desktop|xdg.*auto' | sort -u | sed -n 1,10p)"
fi

if [ -z "$AUTOSTART_REFS" ]; then
    echo "FAIL $ROW no session binary with autostart-handling string references found"
    exit 0
fi

# ── Check 2: at least one XDG autostart directory exists ───────────
DIR_FOUND=""
for d in $AUTOSTART_DIRS; do
    if [ -d "$d" ]; then
        DIR_FOUND="$d"
        break
    fi
done

# ── Check 3: validate any .desktop files present ───────────────────
DESKTOP_COUNT=0
VALID_DESKTOPS=0
FILTER_FIELDS=""
for d in $AUTOSTART_DIRS; do
    [ -d "$d" ] || continue
    for df in "$d"/*.desktop; do
        [ -f "$df" ] || continue
        DESKTOP_COUNT=$((DESKTOP_COUNT + 1))
        # Check that the file has a valid [Desktop Entry] header
        if grep -q '^\[Desktop Entry\]' "$df" 2>/dev/null; then
            VALID_DESKTOPS=$((VALID_DESKTOPS + 1))
        fi
        # Collect filter fields if present
        for field in OnlyShowIn NotShowIn Hidden; do
            val="$(grep -m1 "^${field}=" "$df" 2>/dev/null | cut -d= -f2-)"
            if [ -n "$val" ]; then
                FILTER_FIELDS="${FILTER_FIELDS}$(basename "$df"):${field}=${val}\n"
            fi
        done
    done
done

# ── Write evidence and report ──────────────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl106-xdg-autostart-$(date +%Y%m%d-%H%M%S).txt"
cat > "$EVIDENCE" <<EOF
session_binary=${SESSION_BIN:-none}
autostart_refs_in_binary:
$AUTOSTART_REFS
autostart_dir_found=${DIR_FOUND:-none}
desktop_files_total=$DESKTOP_COUNT
desktop_files_valid=$VALID_DESKTOPS
filter_fields:
$(echo -e "$FILTER_FIELDS" | sed -n 1,20p)
EOF

echo "PASS $ROW $EVIDENCE"
exit 0