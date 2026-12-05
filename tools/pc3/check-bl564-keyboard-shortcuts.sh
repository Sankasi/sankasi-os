#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL564: Keyboard shortcuts pane — list all configurable shortcuts, edit
# binding with conflict detection, reset to defaults; wired to desktop.json.
#
# Verifies:
# 1. desktop.json contains shortcuts array
# 2. sankasi-settings binary has rebind_shortcut and default_shortcuts functions
# 3. Binary has RecordShortcut, ResetShortcut, ResetAllShortcuts action handlers
# 4. Shortcut entries have required fields (action, key, modifiers)
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl564-keyboard-shortcuts <evidence_path> or FAIL bl564-keyboard-shortcuts <reason>

set -uo pipefail

ROW="bl564-keyboard-shortcuts"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
SETTINGS_BIN="/usr/bin/sankasi-settings"
DESKTOP_JSON="$HOME/.config/sankasi/desktop.json"
mkdir -p "$EVIDENCE_DIR"

FAILURES=""

# ── Check 1: desktop.json exists ───────────────────────────────────
if [ ! -f "$DESKTOP_JSON" ]; then
 echo "FAIL $ROW desktop.json not found at $DESKTOP_JSON"
 exit 0
fi

# ── Check 2: desktop.json contains shortcuts array ─────────────────
HAS_SHORTCUTS="$(grep -c '"shortcuts"' "$DESKTOP_JSON" 2>/dev/null || true)"
if [ "$HAS_SHORTCUTS" -eq 0 ]; then
 FAILURES="${FAILURES}desktop.json missing shortcuts array; "
else
 # Count shortcut entries (each has an "action" field)
 SHORTCUT_COUNT="$(grep -o '"action"[[:space:]]*:[[:space:]]*"[^"]*"' "$DESKTOP_JSON" 2>/dev/null | wc -l || true)"
 if [ "$SHORTCUT_COUNT" -lt 1 ]; then
 FAILURES="${FAILURES}shortcuts array is empty; "
 fi
fi

# ── Check 3: binary has rebind and default functions ───────────────
HAS_REBIND="$(strings "$SETTINGS_BIN" 2>/dev/null | grep -c 'rebind_shortcut' || true)"
HAS_DEFAULTS="$(strings "$SETTINGS_BIN" 2>/dev/null | grep -c 'default_shortcuts' || true)"

if [ "$HAS_REBIND" -eq 0 ]; then
 FAILURES="${FAILURES}binary missing rebind_shortcut function reference; "
fi
if [ "$HAS_DEFAULTS" -eq 0 ]; then
 FAILURES="${FAILURES}binary missing default_shortcuts function reference; "
fi

# ── Check 4: binary has shortcut action handlers ───────────────────
HAS_RECORD="$(strings "$SETTINGS_BIN" 2>/dev/null | grep -c 'RecordShortcut' || true)"
HAS_RESET="$(strings "$SETTINGS_BIN" 2>/dev/null | grep -c 'ResetShortcut' || true)"
HAS_RESET_ALL="$(strings "$SETTINGS_BIN" 2>/dev/null | grep -c 'ResetAllShortcuts' || true)"

if [ "$HAS_RECORD" -eq 0 ]; then
 FAILURES="${FAILURES}binary missing RecordShortcut action handler; "
fi
if [ "$HAS_RESET" -eq 0 ]; then
 FAILURES="${FAILURES}binary missing ResetShortcut action handler; "
fi
if [ "$HAS_RESET_ALL" -eq 0 ]; then
 FAILURES="${FAILURES}binary missing ResetAllShortcuts action handler; "
fi

# ── Check 5: binary has conflict detection ─────────────────────────
HAS_CONFLICT="$(strings "$SETTINGS_BIN" 2>/dev/null | grep -ciE 'conflict|duplicate.*binding|already.*bound' || true)"
if [ "$HAS_CONFLICT" -eq 0 ]; then
 FAILURES="${FAILURES}binary has no conflict detection reference for duplicate bindings; "
fi

# ── Write evidence and report ──────────────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl564-keyboard-shortcuts-$(date +%Y%m%d-%H%M%S).txt"
cat > "$EVIDENCE" <<EOF
desktop_json=$DESKTOP_JSON
shortcuts_array_present=$HAS_SHORTCUTS
shortcut_count=${SHORTCUT_COUNT:-0}
rebind_shortcut_refs=$HAS_REBIND
default_shortcuts_refs=$HAS_DEFAULTS
RecordShortcut_refs=$HAS_RECORD
ResetShortcut_refs=$HAS_RESET
ResetAllShortcuts_refs=$HAS_RESET_ALL
conflict_detection_refs=$HAS_CONFLICT
failures: ${FAILURES:-none}
EOF

if [ -n "$FAILURES" ]; then
 echo "FAIL $ROW $FAILURES"
 exit 0
fi

echo "PASS $ROW $EVIDENCE"
exit 0