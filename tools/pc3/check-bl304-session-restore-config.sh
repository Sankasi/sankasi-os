#!/usr/bin/env bash
# BL304: Session restore — reopen apps that were open at logout (opt-in).
#
# This check verifies that the session_restore field exists in desktop.json
# as a boolean and can be toggled with round-trip persistence. The compositor
# reads this field via is_session_restore_enabled() to decide whether to
# reopen saved apps on next login.
#
# PASS criteria (all must hold):
# 1. ~/.config/sankasi/desktop.json exists and is valid JSON.
# 2. desktop.json contains session_restore as a boolean.
# 3. Toggling session_restore writes the new value and it persists on re-read.
# 4. The original value is restored after the check.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl304-session-restore-config <evidence_path>
# or: FAIL bl304-session-restore-config <reason>

set -uo pipefail

ROW="bl304-session-restore-config"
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

# ── 2-4. session_restore field exists, is boolean, toggles correctly ───
RESULT=$(python3 -I -c "
import json, sys

path = sys.argv[1]

with open(path) as f:
    cfg = json.load(f)

# Check session_restore exists and is boolean
if 'session_restore' not in cfg:
    print('FAIL:session_restore field missing from desktop.json')
    sys.exit(0)

orig = cfg['session_restore']
if not isinstance(orig, bool):
    print(f'FAIL:session_restore is not a boolean: {type(orig).__name__}')
    sys.exit(0)

# Toggle the value
new_val = not orig
cfg['session_restore'] = new_val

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

if cfg2.get('session_restore') != new_val:
    # Restore original before failing
    cfg2['session_restore'] = orig
    with open(path, 'w') as f:
        json.dump(cfg2, f, indent=2)
        f.write('\n')
    print(f'FAIL:toggle did not persist (expected {new_val}, got {cfg2.get(\"session_restore\")})')
    sys.exit(0)

# Restore original value
cfg2['session_restore'] = orig
with open(path, 'w') as f:
    json.dump(cfg2, f, indent=2)
    f.write('\n')

# Verify restoration
with open(path) as f:
    cfg3 = json.load(f)

if cfg3.get('session_restore') != orig:
    print(f'FAIL:could not restore original value (expected {orig}, got {cfg3.get(\"session_restore\")})')
    sys.exit(0)

print(f'OK:{orig}')
" "$DESKTOP_JSON" 2>&1)

EVIDENCE="$EVIDENCE_DIR/bl304-session-restore-config.txt"

case "$RESULT" in
    OK:*)
        ORIG_VAL="${RESULT#OK:}"
        {
            echo "BL304: Session restore opt-in in desktop.json"
            echo ""
            echo "Verified:"
            echo " - desktop.json exists and is valid JSON"
            echo " - session_restore field present as boolean (original value: $ORIG_VAL)"
            echo " - Toggle wrote new value and it persisted on re-read"
            echo " - Original value restored after check"
            echo ""
            echo "Config path: $DESKTOP_JSON"
            echo "Compositor reads this via is_session_restore_enabled() in session_restore.rs"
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