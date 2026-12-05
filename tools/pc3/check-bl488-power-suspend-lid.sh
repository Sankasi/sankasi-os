#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL488: Power pane — automatic suspend after N minutes idle and lid-close
# action written as a logind drop-in through a polkit-protected helper;
# tests with a mocked helper.
#
# Verifies:
# 1. desktop.json contains suspend_timeout_secs and lid_close_action keys
# 2. sankasi-settings binary has set_suspend_timer and set_lid_close_action
# 3. Binary references logind.conf.d drop-in path or session/power service
# 4. Current desktop.json values are valid
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl488-power-suspend-lid <evidence_path> or FAIL bl488-power-suspend-lid <reason>

set -uo pipefail

ROW="bl488-power-suspend-lid"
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

# ── Check 2: desktop.json has suspend_timeout_secs ─────────────────
SUSPEND_SECS="$(grep -o '"suspend_timeout_secs"[[:space:]]*:[[:space:]]*[0-9]*' "$DESKTOP_JSON" 2>/dev/null | sed -n 1p || true)"
if [ -z "$SUSPEND_SECS" ]; then
 # May be stored as suspend key with string value
 SUSPEND_KEY="$(grep -o '"suspend"[[:space:]]*:[[:space:]]*"[^"]*"' "$DESKTOP_JSON" 2>/dev/null | sed -n 1p || true)"
 if [ -z "$SUSPEND_KEY" ]; then
 FAILURES="${FAILURES}desktop.json missing suspend timeout setting; "
 fi
fi

# ── Check 3: desktop.json has lid_close_action ─────────────────────
LID_ACTION="$(grep -o '"lid_close_action"[[:space:]]*:[[:space:]]*"[^"]*"' "$DESKTOP_JSON" 2>/dev/null | sed -n 1p || true)"
if [ -z "$LID_ACTION" ]; then
 FAILURES="${FAILURES}desktop.json missing lid_close_action key; "
else
 LID_VAL="$(echo "$LID_ACTION" | grep -o '"[^"]*"$' | tr -d '"')"
 case "$LID_VAL" in
 suspend|hibernate|poweroff|lock|ignore) ;;
 *) FAILURES="${FAILURES}invalid lid_close_action '$LID_VAL'; " ;;
 esac
fi

# ── Check 4: binary has suspend and lid functions ──────────────────
HAS_SET_SUSPEND="$(strings "$SETTINGS_BIN" 2>/dev/null | grep -c 'set_suspend_timer' || true)"
HAS_SET_LID="$(strings "$SETTINGS_BIN" 2>/dev/null | grep -c 'set_lid_close_action' || true)"

if [ "$HAS_SET_SUSPEND" -eq 0 ]; then
 FAILURES="${FAILURES}binary missing set_suspend_timer function reference; "
fi
if [ "$HAS_SET_LID" -eq 0 ]; then
 FAILURES="${FAILURES}binary missing set_lid_close_action function reference; "
fi

# ── Check 5: binary references logind drop-in or session service ───
HAS_LOGIND="$(strings "$SETTINGS_BIN" 2>/dev/null | grep -ciE 'logind\.conf|IdleActionSec|HandleLidSwitch|session.*power.*service' || true)"
if [ "$HAS_LOGIND" -eq 0 ]; then
 FAILURES="${FAILURES}binary has no logind drop-in or session/power service reference; "
fi

# ── Write evidence and report ──────────────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl488-power-suspend-lid-$(date +%Y%m%d-%H%M%S).txt"
cat > "$EVIDENCE" <<EOF
desktop_json=$DESKTOP_JSON
suspend_timeout: ${SUSPEND_SECS:-${SUSPEND_KEY:-missing}}
lid_close_action: ${LID_ACTION:-missing}
set_suspend_timer_refs=$HAS_SET_SUSPEND
set_lid_close_action_refs=$HAS_SET_LID
logind_refs=$HAS_LOGIND
failures: ${FAILURES:-none}
EOF

if [ -n "$FAILURES" ]; then
 echo "FAIL $ROW $FAILURES"
 exit 0
fi

echo "PASS $ROW $EVIDENCE"
exit 0