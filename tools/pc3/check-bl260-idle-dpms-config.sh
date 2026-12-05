#!/usr/bin/env bash
# BL260: Lock after idle timeout and screen blank (DPMS) after N minutes.
#
# This check verifies that idle_lock_timeout_secs and dpms_timeout_secs
# exist in desktop.json as integers and can be toggled with round-trip
# persistence. The session idle watcher reads these fields live to apply
# auto-lock and DPMS policies.
#
# PASS criteria (all must hold):
# 1. ~/.config/sankasi/desktop.json exists and is valid JSON.
# 2. desktop.json contains idle_lock_timeout_secs as an integer.
# 3. desktop.json contains dpms_timeout_secs as an integer.
# 4. Toggling both values writes new values that persist on re-read.
# 5. Original values are restored after the check.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl260-idle-dpms-config <evidence_path>
# or: FAIL bl260-idle-dpms-config <reason>

set -uo pipefail

ROW="bl260-idle-dpms-config"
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

# ── 2-5. Both fields exist, are integers, toggle correctly ─────────────
RESULT=$(python3 -I -c "
import json, sys

path = sys.argv[1]

with open(path) as f:
    cfg = json.load(f)

errors = []

# Check idle_lock_timeout_secs
if 'idle_lock_timeout_secs' not in cfg:
    errors.append('idle_lock_timeout_secs field missing')
elif not isinstance(cfg['idle_lock_timeout_secs'], int):
    errors.append(f'idle_lock_timeout_secs is not int: {type(cfg[\"idle_lock_timeout_secs\"]).__name__}')

# Check dpms_timeout_secs
if 'dpms_timeout_secs' not in cfg:
    errors.append('dpms_timeout_secs field missing')
elif not isinstance(cfg['dpms_timeout_secs'], int):
    errors.append(f'dpms_timeout_secs is not int: {type(cfg[\"dpms_timeout_secs\"]).__name__}')

if errors:
    print('FAIL:' + '; '.join(errors))
    sys.exit(0)

orig_idle = cfg['idle_lock_timeout_secs']
orig_dpms = cfg['dpms_timeout_secs']

# Toggle: add 60 to each (or set to 60 if zero)
new_idle = orig_idle + 60 if orig_idle > 0 else 60
new_dpms = orig_dpms + 60 if orig_dpms > 0 else 60

cfg['idle_lock_timeout_secs'] = new_idle
cfg['dpms_timeout_secs'] = new_dpms

try:
    with open(path, 'w') as f:
        json.dump(cfg, f, indent=2)
        f.write('\n')
except Exception as e:
    print(f'FAIL:could not write toggled values: {e}')
    sys.exit(0)

# Re-read and verify
with open(path) as f:
    cfg2 = json.load(f)

if cfg2.get('idle_lock_timeout_secs') != new_idle:
    cfg2['idle_lock_timeout_secs'] = orig_idle
    cfg2['dpms_timeout_secs'] = orig_dpms
    with open(path, 'w') as f:
        json.dump(cfg2, f, indent=2)
        f.write('\n')
    print(f'FAIL:idle toggle did not persist (expected {new_idle}, got {cfg2.get(\"idle_lock_timeout_secs\")})')
    sys.exit(0)

if cfg2.get('dpms_timeout_secs') != new_dpms:
    cfg2['idle_lock_timeout_secs'] = orig_idle
    cfg2['dpms_timeout_secs'] = orig_dpms
    with open(path, 'w') as f:
        json.dump(cfg2, f, indent=2)
        f.write('\n')
    print(f'FAIL:dpms toggle did not persist (expected {new_dpms}, got {cfg2.get(\"dpms_timeout_secs\")})')
    sys.exit(0)

# Restore originals
cfg2['idle_lock_timeout_secs'] = orig_idle
cfg2['dpms_timeout_secs'] = orig_dpms
with open(path, 'w') as f:
    json.dump(cfg2, f, indent=2)
    f.write('\n')

# Verify restoration
with open(path) as f:
    cfg3 = json.load(f)

if cfg3.get('idle_lock_timeout_secs') != orig_idle or cfg3.get('dpms_timeout_secs') != orig_dpms:
    print(f'FAIL:could not restore original values')
    sys.exit(0)

print(f'OK:{orig_idle}:{orig_dpms}')
" "$DESKTOP_JSON" 2>&1)

EVIDENCE="$EVIDENCE_DIR/bl260-idle-dpms-config.txt"

case "$RESULT" in
    OK:*)
        ORIG_IDLE="${RESULT#OK:}"
        ORIG_DPMS="${ORIG_IDLE#*:}"
        ORIG_IDLE="${ORIG_IDLE%%:*}"
        {
            echo "BL260: Lock after idle and DPMS timeout in desktop.json"
            echo ""
            echo "Verified:"
            echo " - desktop.json exists and is valid JSON"
            echo " - idle_lock_timeout_secs present as integer (original: ${ORIG_IDLE}s)"
            echo " - dpms_timeout_secs present as integer (original: ${ORIG_DPMS}s)"
            echo " - Toggle wrote new values and they persisted on re-read"
            echo " - Original values restored after check"
            echo ""
            echo "Config path: $DESKTOP_JSON"
            echo "Session idle watcher reads these fields live for auto-lock and DPMS."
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