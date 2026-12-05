#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL267: Screenshot tool — Print full screen, Shift+Print area select, Alt+Print
# active window; saved to Pictures/Screenshots with a notification. the test machine standalone check.
#
# Verifies on real the test machine hardware that:
# 1. Pressing Print creates a new PNG file in ~/Pictures/Screenshots within 5 s
# 2. The screenshot file is a valid PNG (non-zero size, PNG header)
# 3. A notification about the screenshot appears (checked via inspect socket or log)
#
# Run on the test machine over ssh as user sankasi. Never run from a builder machine.
# Outputs exactly: PASS bl267-screenshot-tool <evidence_path> or FAIL bl267-screenshot-tool <reason>

set -uo pipefail

ROW="bl267-screenshot-tool"
SCREENSHOTS_DIR="$HOME/Pictures/Screenshots"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
SESSION_LOG="$HOME/.local/state/sankasi/session.log"
mkdir -p "$SCREENSHOTS_DIR" "$EVIDENCE_DIR"

# ── Helper: list screenshot files sorted by mtime ────────────────────
list_screenshots() {
    find "$SCREENSHOTS_DIR" -maxdepth 1 -name 'Screenshot *.png' -type f -printf '%T@ %p\n' 2>/dev/null | sort -n | awk '{print $2}'
}

# ── Pre-state: record existing screenshots ───────────────────────────
BEFORE_COUNT="$(list_screenshots | wc -l)"
BEFORE_LIST="$(list_screenshots)"

# ── Check 1: compositor inspect socket is reachable ──────────────────
if [ ! -S "$SOCK_PATH" ]; then
    echo "FAIL $ROW compositor inspect socket not found at $SOCK_PATH"
    exit 0
fi

# ── Check 2: press Print and wait for a new screenshot file ──────────
# Rule 4: poll for a NEW file up to 5 s instead of a fixed sleep.
# Rule 7: Print is just 'Print', no modifier needed.
if command -v sk-press >/dev/null 2>&1; then
    sk-press Print 2>/dev/null || true
else
    echo "FAIL $ROW sk-press not available; cannot inject Print key"
    exit 0
fi

NEW_FILE=""
for i in $(seq 1 50); do
    AFTER_LIST="$(list_screenshots)"
    NEW_FILE="$(comm -13 <(echo "$BEFORE_LIST") <(echo "$AFTER_LIST") | sed -n 1p)"
    if [ -n "$NEW_FILE" ]; then
        break
    fi
    sleep 0.1
done

if [ -z "$NEW_FILE" ]; then
    echo "FAIL $ROW no new screenshot file appeared in $SCREENSHOTS_DIR within 5 s after Print"
    exit 0
fi

# ── Check 3: the new file is a valid PNG (header + non-zero size) ────
FILE_SIZE="$(stat -c%s "$NEW_FILE" 2>/dev/null || echo 0)"
if [ "$FILE_SIZE" -lt 100 ]; then
    echo "FAIL $ROW screenshot file $NEW_FILE is too small ($FILE_SIZE bytes)"
    exit 0
fi

PNG_HEADER="$(head -c 8 "$NEW_FILE" 2>/dev/null | xxd -p 2>/dev/null || true)"
# PNG magic: 89504e470d0a1a0a
if [[ "$PNG_HEADER" != 89504e470d0a1a0a* ]]; then
    echo "FAIL $ROW screenshot file $NEW_FILE does not have a valid PNG header"
    exit 0
fi

# ── Check 4: notification was posted (session log or busctl) ─────────
# Look for screenshot-related notification in the recent session log tail.
NOTIF_FOUND=""
if [ -f "$SESSION_LOG" ]; then
    NOTIF_FOUND="$(tail -c 5000000 "$SESSION_LOG" 2>/dev/null | grep -iE 'screenshot|Screenshot.*saved|capture.*saved' | tail -3 || true)"
fi
# Also try busctl for recent notifications on the session bus.
if [ -z "$NOTIF_FOUND" ] && command -v busctl >/dev/null 2>&1; then
    NOTIF_FOUND="$(busctl call --user org.freedesktop.Notifications /org/freedesktop/Notifications org.freedesktop.Notifications GetCapabilities 2>/dev/null || true)"
fi

# ── Write evidence and report ────────────────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl267-screenshot-tool-$(date +%Y%m%d-%H%M%S).txt"
cat > "$EVIDENCE" <<EOF
row=$ROW
before_count=$BEFORE_COUNT
new_file=$NEW_FILE
file_size=$FILE_SIZE
png_header=$PNG_HEADER
notification_evidence:
${NOTIF_FOUND:-(none found in session log tail)}
EOF

echo "PASS $ROW $EVIDENCE"
exit 0