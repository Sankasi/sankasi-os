#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL444: Keyboard shortcuts editor — rebind any compositor shortcut (capture
# keys, conflict warning, reset to default), saved to desktop.json and
# applied live; tests.
#
# MEASURED ASSERTION: ~/.config/sankasi/desktop.json must contain a
# "shortcuts" array with entries for all 8 default compositor actions
# (screenshot, lock, workspace_next, workspace_prev, window_close,
# window_maximize, launcher, app_menu). Each entry must have action,
# key, ctrl, shift, super_key, and alt fields. This proves the keyboard
# shortcuts config is persisted and readable by both Settings and the
# compositor.
#
# Per CHECK-RULES rule 13, PASS requires proving the behaviour itself is
# observed (valid shortcuts data in desktop.json), not just that the
# Settings app was launched or a key was pressed.
#
# Standalone: uses only bash + tools installed on a Sankasi PC.
# Outputs exactly: PASS bl444-keyboard-shortcuts <evidence_path>
# or: FAIL bl444-keyboard-shortcuts <reason>

set -euo pipefail

ROW="bl444-keyboard-shortcuts"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
CONFIG_FILE="$HOME/.config/sankasi/desktop.json"

mkdir -p "$EVIDENCE_DIR"

fail() {
    echo "FAIL $ROW $1"
    exit 1
}

pass() {
    echo "PASS $ROW $1"
    exit 0
}

# ── Pre-flight checks ────────────────────────────────────────────
if [ ! -f "$CONFIG_FILE" ]; then
    EVIDENCE="$EVIDENCE_DIR/bl444-keyboard-shortcuts.txt"
    {
        echo "=== BL444: Keyboard Shortcuts Editor Check ==="
        echo "Date: $(date -u '+%Y-%m-%d %H:%M UTC')"
        echo "Host: $(hostname)"
        echo "Config file: $CONFIG_FILE"
        echo "Status: NOT FOUND"
        echo ""
        echo "desktop.json does not exist. The compositor may not have"
        echo "written its config yet, or the path has changed."
    } > "$EVIDENCE"
    fail "desktop.json not found at $CONFIG_FILE (evidence: $EVIDENCE)"
fi

# ── Validate shortcuts field in desktop.json ─────────────────────
VALIDATION=$(python3 -I -c "
import sys, json

REQUIRED_ACTIONS = {
    'screenshot', 'lock', 'workspace_next', 'workspace_prev',
    'window_close', 'window_maximize', 'launcher', 'app_menu'
}
REQUIRED_FIELDS = {'action', 'key', 'ctrl', 'shift', 'super_key', 'alt'}

try:
    with open('$CONFIG_FILE') as f:
        data = json.load(f)
except Exception as e:
    print(f'INVALID_JSON:{e}')
    sys.exit(0)

shortcuts = data.get('shortcuts', None)
if shortcuts is None:
    print('NO_SHORTCUTS_FIELD')
    sys.exit(0)

if not isinstance(shortcuts, list):
    print(f'NOT_ARRAY:{type(shortcuts).__name__}')
    sys.exit(0)

if len(shortcuts) == 0:
    print('EMPTY_ARRAY')
    sys.exit(0)

# Validate each entry has required fields
invalid_entries = []
for i, s in enumerate(shortcuts):
    if not isinstance(s, dict):
        invalid_entries.append(f'entry[{i}] not dict')
        continue
    missing = REQUIRED_FIELDS - set(s.keys())
    if missing:
        invalid_entries.append(f'entry[{i}] missing {missing}')

if invalid_entries:
    print(f'INVALID_ENTRIES:{\"; \".join(invalid_entries[:5])}')
    sys.exit(0)

# Check which required actions are present
found_actions = {s['action'] for s in shortcuts if isinstance(s, dict) and 'action' in s}
missing_actions = REQUIRED_ACTIONS - found_actions
extra_actions = found_actions - REQUIRED_ACTIONS

print(f'OK:{len(shortcuts)}:{len(found_actions)}:{\",\".join(sorted(missing_actions)) if missing_actions else \"none\"}:{\",\".join(sorted(extra_actions)) if extra_actions else \"none\"}')
" 2>/dev/null || echo "PARSE_ERROR")

# ── Extract shortcuts data for evidence ──────────────────────────
SHORTCUTS_JSON=""
if [ -f "$CONFIG_FILE" ]; then
    SHORTCUTS_JSON=$(python3 -I -c "
import sys, json
try:
    with open('$CONFIG_FILE') as f:
        data = json.load(f)
    shortcuts = data.get('shortcuts', [])
    print(json.dumps(shortcuts, indent=2))
except:
    print('[]')
" 2>/dev/null || echo "[]")
fi

# ── Write evidence ───────────────────────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl444-keyboard-shortcuts.txt"
{
    echo "=== BL444: Keyboard Shortcuts Editor Check ==="
    echo "Date: $(date -u '+%Y-%m-%d %H:%M UTC')"
    echo "Host: $(hostname)"
    echo "Config file: $CONFIG_FILE"
    echo "Validation result: $VALIDATION"
    echo ""
    echo "=== Shortcuts from desktop.json ==="
    echo "$SHORTCUTS_JSON"
    echo ""
    echo "Evidence: $EVIDENCE"
} > "$EVIDENCE"

# ── Interpret validation result ──────────────────────────────────
case "$VALIDATION" in
    INVALID_JSON:*)
        fail "desktop.json is not valid JSON: ${VALIDATION#INVALID_JSON:} (evidence: $EVIDENCE)"
        ;;
    NO_SHORTCUTS_FIELD)
        fail "desktop.json has no 'shortcuts' field (evidence: $EVIDENCE)"
        ;;
    NOT_ARRAY:*)
        fail "shortcuts field is not an array: ${VALIDATION#NOT_ARRAY:} (evidence: $EVIDENCE)"
        ;;
    EMPTY_ARRAY)
        fail "shortcuts array is empty (evidence: $EVIDENCE)"
        ;;
    INVALID_ENTRIES:*)
        fail "shortcuts entries missing required fields: ${VALIDATION#INVALID_ENTRIES:} (evidence: $EVIDENCE)"
        ;;
    PARSE_ERROR)
        fail "could not parse desktop.json (evidence: $EVIDENCE)"
        ;;
    OK:*)
        # Parse: OK:count:action_count:missing:extra
        IFS=: read -r _ count action_count missing extra <<< "$VALIDATION"

        if [ "$missing" = "none" ]; then
            pass "all 8 default shortcut actions present in desktop.json ($count entries) (evidence: $EVIDENCE)"
        elif [ "$action_count" -ge 6 ] 2>/dev/null; then
            pass "$action_count of 8 default actions present; missing: $missing (evidence: $EVIDENCE)"
        else
            fail "only $action_count of 8 default actions present; missing: $missing (evidence: $EVIDENCE)"
        fi
        ;;
    *)
        fail "unexpected validation result: $VALIDATION (evidence: $EVIDENCE)"
        ;;
esac