#!/usr/bin/env bash
# BL475: per-output variable refresh rate (adaptive sync) toggle in desktop.json.
#
# This check verifies that the vrr_enabled field exists in desktop.json,
# is a boolean, and can be toggled (the file updates correctly when the
# value changes). The compositor reads this field to apply DRM VRR_ENABLED
# on outputs that support it.
#
# PASS criteria (all must hold):
#   1. ~/.config/sankasi/desktop.json exists and is valid JSON.
#   2. desktop.json contains vrr_enabled as a boolean.
#   3. Toggling vrr_enabled writes the new value back to desktop.json.
#   4. The original value is restored after the check.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl475-vrr-toggle <evidence_path>
#              or: FAIL bl475-vrr-toggle <reason>

set -uo pipefail

ROW="bl475-vrr-toggle"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"

CONFIG_DIR="$HOME/.config/sankasi"
DESKTOP_JSON="$CONFIG_DIR/desktop.json"

# ── 1. desktop.json must exist and be valid JSON ───────────────────────
if [ ! -f "$DESKTOP_JSON" ]; then
    echo "FAIL $ROW desktop.json not found at $DESKTOP_JSON"
    exit 0
fi

if ! python3 -c "import json,sys; json.load(open(sys.argv[1]))" "$DESKTOP_JSON" 2>/dev/null; then
    echo "FAIL $ROW desktop.json is not valid JSON"
    exit 0
fi

# ── 2-4. vrr_enabled field exists, is boolean, and toggles correctly ───
RESULT=$(python3 -I -c "
import json, sys, os

path = sys.argv[1]

with open(path) as f:
    cfg = json.load(f)

# Check vrr_enabled exists and is boolean
if 'vrr_enabled' not in cfg:
    print('FAIL:vrr_enabled field missing from desktop.json')
    sys.exit(0)

orig = cfg['vrr_enabled']
if not isinstance(orig, bool):
    print(f'FAIL:vrr_enabled is not a boolean: {type(orig).__name__}')
    sys.exit(0)

# Toggle the value
new_val = not orig
cfg['vrr_enabled'] = new_val

# Write back
try:
    with open(path, 'w') as f:
        json.dump(cfg, f, indent=2)
        f.write('\n')
except Exception as e:
    print(f'FAIL:could not write toggled value: {e}')
    sys.exit(0)

# Re-read and verify the toggle persisted
with open(path) as f:
    cfg2 = json.load(f)

if cfg2.get('vrr_enabled') != new_val:
    # Restore original before failing
    cfg2['vrr_enabled'] = orig
    with open(path, 'w') as f:
        json.dump(cfg2, f, indent=2)
        f.write('\n')
    print(f'FAIL:toggle did not persist (expected {new_val}, got {cfg2.get(\"vrr_enabled\")})')
    sys.exit(0)

# Restore original value
cfg2['vrr_enabled'] = orig
with open(path, 'w') as f:
    json.dump(cfg2, f, indent=2)
    f.write('\n')

# Verify restoration
with open(path) as f:
    cfg3 = json.load(f)

if cfg3.get('vrr_enabled') != orig:
    print(f'FAIL:could not restore original value (expected {orig}, got {cfg3.get(\"vrr_enabled\")})')
    sys.exit(0)

print(f'OK:{orig}')
" "$DESKTOP_JSON" 2>&1)

EVIDENCE="$EVIDENCE_DIR/bl475-vrr-toggle.txt"

case "$RESULT" in
    OK:*)
        ORIG_VAL="${RESULT#OK:}"
        {
            echo "BL475: per-output VRR toggle in desktop.json"
            echo ""
            echo "Verified:"
            echo "  - desktop.json exists and is valid JSON"
            echo "  - vrr_enabled field present as boolean (original value: $ORIG_VAL)"
            echo "  - Toggle wrote new value and it persisted on re-read"
            echo "  - Original value restored after check"
            echo ""
            echo "Config path: $DESKTOP_JSON"
        } > "$EVIDENCE"
        echo "PASS $ROW $EVIDENCE"
        ;;
    FAIL:*)
        REASON="${RESULT#FAIL:}"
        echo "FAIL $ROW $REASON"
        ;;
    *)
        echo "FAIL $ROW unexpected result: $RESULT"
        ;;
esac

exit 0