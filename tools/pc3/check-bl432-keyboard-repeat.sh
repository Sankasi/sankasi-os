#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL432: Keyboard repeat rate and delay data source validation.
#
# Verifies that keyboard_repeat_rate and keyboard_repeat_delay fields
# added by BL78/BL432 in desktop_config.rs are present and valid in
# ~/.config/sankasi/desktop.json:
#   - keyboard_repeat_rate (u32, valid range 1–100, default 25)
#   - keyboard_repeat_delay (u32, valid range 50–2000, default 200)
#
# PASS requires both fields present with valid types/ranges.
# No Ctrl+C presses (CHECK-RULES rule 8). No inspect socket needed.
#
# Standalone: uses only bash + python3 (no git/cargo/rustc).
# Outputs exactly: PASS bl432-keyboard-repeat <evidence_path>
#              or: FAIL bl432-keyboard-repeat <reason>

set -euo pipefail

ROW="bl432-keyboard-repeat"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"
EVIDENCE="$EVIDENCE_DIR/bl432-keyboard-repeat.txt"
DESKTOP_JSON="$HOME/.config/sankasi/desktop.json"

FAILURES=0

{
    echo "BL432 Keyboard Repeat Rate/Delay Validation"
    echo "============================================"
    echo ""

    # ── Check desktop.json exists ────────────────────────────────
    echo "## desktop.json presence"
    if [ ! -f "$DESKTOP_JSON" ]; then
        echo "  FAIL: $DESKTOP_JSON not found"
        FAILURES=$((FAILURES + 1))
    else
        echo "  OK: $DESKTOP_JSON exists ($(wc -c < "$DESKTOP_JSON") bytes)"
    fi
    echo ""

    # ── Validate both keyboard repeat fields ─────────────────────
    echo "## Field validation"

    RESULT=$(python3 -I -c "
import json, sys

path = '$DESKTOP_JSON'
try:
    d = json.load(open(path))
except Exception as e:
    print(f'ERROR:cannot parse JSON: {e}')
    sys.exit(0)

fields = {}

# keyboard_repeat_rate: u32, valid range 1–100
v = d.get('keyboard_repeat_rate')
if v is None:
    fields['keyboard_repeat_rate'] = 'MISSING'
elif isinstance(v, (int, float)) and 1 <= int(v) <= 100:
    fields['keyboard_repeat_rate'] = f'OK:{int(v)}'
else:
    fields['keyboard_repeat_rate'] = f'INVALID:{v}'

# keyboard_repeat_delay: u32, valid range 50–2000
v = d.get('keyboard_repeat_delay')
if v is None:
    fields['keyboard_repeat_delay'] = 'MISSING'
elif isinstance(v, (int, float)) and 50 <= int(v) <= 2000:
    fields['keyboard_repeat_delay'] = f'OK:{int(v)}'
else:
    fields['keyboard_repeat_delay'] = f'INVALID:{v}'

for name, status in fields.items():
    print(f'{name}={status}')
" 2>/dev/null || echo "ERROR:python3 failed")

    while IFS='=' read -r field status; do
        case "$status" in
            OK:*) echo "  $field: ${status#OK:} (valid)" ;;
            MISSING) echo "  $field: MISSING"; FAILURES=$((FAILURES + 1)) ;;
            ERROR*) echo "  $field: $status"; FAILURES=$((FAILURES + 1)) ;;
            *) echo "  $field: $status"; FAILURES=$((FAILURES + 1)) ;;
        esac
    done <<< "$RESULT"
    echo ""

    # ── Summary ──────────────────────────────────────────────────
    echo "============================================"
    if [ "$FAILURES" -eq 0 ]; then
        echo "Both keyboard repeat fields present and valid."
    else
        echo "FAILURES: $FAILURES field(s) missing or invalid."
    fi

} > "$EVIDENCE"

if [ "$FAILURES" -gt 0 ]; then
    echo "FAIL $ROW $FAILURES field(s) missing or invalid (see $EVIDENCE)"
    exit 0
fi

echo "PASS $ROW $EVIDENCE"
exit 0