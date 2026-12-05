#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL421: Privacy & Security pane data source validation.
#
# Verifies that every field added by BL421 in desktop_config.rs is present
# and valid in ~/.config/sankasi/desktop.json:
#   - lock_delay_seconds (u32, default 300)
#   - camera_in_use_indicator (bool, default true)
#   - mic_in_use_indicator (bool, default true)
# Also verifies the existing BL3 fields (lock_on_suspend,
# show_notifications_on_lock_screen) are present.
#
# PASS requires all five fields present with valid types/ranges.
# No Ctrl+C presses (CHECK-RULES rule 8). No inspect socket needed
# (data-layer check, not UI).
#
# Standalone: uses only bash + python3 (no git/cargo/rustc).
# Outputs exactly: PASS bl421-privacy-security <evidence_path>
#              or: FAIL bl421-privacy-security <reason>

set -euo pipefail

ROW="bl421-privacy-security"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"
EVIDENCE="$EVIDENCE_DIR/bl421-privacy-security.txt"
DESKTOP_JSON="$HOME/.config/sankasi/desktop.json"

FAILURES=0

{
    echo "BL421 Privacy & Security Pane Validation"
    echo "========================================="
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

    # ── Validate all five privacy/security fields ────────────────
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

# lock_delay_seconds: u32, valid range 0–86400
v = d.get('lock_delay_seconds')
if v is None:
    fields['lock_delay_seconds'] = 'MISSING'
elif isinstance(v, (int, float)) and 0 <= int(v) <= 86400:
    fields['lock_delay_seconds'] = f'OK:{int(v)}'
else:
    fields['lock_delay_seconds'] = f'INVALID:{v}'

# camera_in_use_indicator: bool
v = d.get('camera_in_use_indicator')
if v is True:
    fields['camera_in_use_indicator'] = 'OK:true'
elif v is False:
    fields['camera_in_use_indicator'] = 'OK:false'
elif v is None:
    fields['camera_in_use_indicator'] = 'MISSING'
else:
    fields['camera_in_use_indicator'] = f'INVALID:{v}'

# mic_in_use_indicator: bool
v = d.get('mic_in_use_indicator')
if v is True:
    fields['mic_in_use_indicator'] = 'OK:true'
elif v is False:
    fields['mic_in_use_indicator'] = 'OK:false'
elif v is None:
    fields['mic_in_use_indicator'] = 'MISSING'
else:
    fields['mic_in_use_indicator'] = f'INVALID:{v}'

# lock_on_suspend: bool (BL3)
v = d.get('lock_on_suspend')
if v is True:
    fields['lock_on_suspend'] = 'OK:true'
elif v is False:
    fields['lock_on_suspend'] = 'OK:false'
elif v is None:
    fields['lock_on_suspend'] = 'MISSING'
else:
    fields['lock_on_suspend'] = f'INVALID:{v}'

# show_notifications_on_lock_screen: bool (BL3)
v = d.get('show_notifications_on_lock_screen')
if v is True:
    fields['show_notifications_on_lock_screen'] = 'OK:true'
elif v is False:
    fields['show_notifications_on_lock_screen'] = 'OK:false'
elif v is None:
    fields['show_notifications_on_lock_screen'] = 'MISSING'
else:
    fields['show_notifications_on_lock_screen'] = f'INVALID:{v}'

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
    echo "========================================="
    if [ "$FAILURES" -eq 0 ]; then
        echo "All five privacy/security fields present and valid."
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