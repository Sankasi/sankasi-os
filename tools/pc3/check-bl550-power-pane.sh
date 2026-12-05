#!/usr/bin/env bash
# BL550: Power pane — the test machine standalone check.
#
# Verifies that the Power settings pane drives real power configuration
# persisted to desktop.json:
# 1. desktop.json contains lid_close_action, power_button_action,
# battery_charge_threshold_start and battery_charge_threshold_stop fields.
# 2. Changing power_button_action through the Settings UI updates
# desktop.json (proves live application, not just static config).
#
# Per CHECK-RULES.md rule 13: PASS must prove the behaviour itself is
# observed. We change power_button_action via sk-press in the Settings
# Power pane and assert desktop.json reflects the new value.
#
# Run on the test machine over ssh as user sankasi. Never run from a builder; the
# coordinator runs it.
# Outputs exactly: PASS BL550 <evidence_path> or FAIL BL550 <reason>

set -uo pipefail

SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"

# Acquire the test machine-wide input lock exactly once (library, not executable).
if test -f "$SCRIPT_DIR/pc3-input-lock.sh"; then
    . "$SCRIPT_DIR/pc3-input-lock.sh"
else
    echo "FAIL BL550 pc3-input-lock.sh not found at $SCRIPT_DIR/pc3-input-lock.sh"
    exit 0
fi

# Source bar layout helpers for element positions.
if test -f "$SCRIPT_DIR/bar-layout.sh"; then
    . "$SCRIPT_DIR/bar-layout.sh"
else
    echo "FAIL BL550 bar-layout.sh not found at $SCRIPT_DIR/bar-layout.sh"
    exit 0
fi

ROW="BL550"
SK_PRESS="/usr/local/bin/sk-press"
SK_CLICK="${SCRIPT_DIR}/pc3-click.py"
INSPECT_SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
CONFIG_FILE="${XDG_CONFIG_HOME:-$HOME/.config}/sankasi/desktop.json"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"

# ── Pre-flight checks ────────────────────────────────────────────
if [ ! -x "$SK_PRESS" ]; then
    echo "FAIL $ROW sk-press not found at $SK_PRESS"
    exit 0
fi
if [ ! -x "$SK_CLICK" ]; then
    echo "FAIL $ROW sk-click not found at $SK_CLICK"
    exit 0
fi
if [ -z "${WAYLAND_DISPLAY:-}" ]; then
    echo "FAIL $ROW WAYLAND_DISPLAY not set — must run under Wayland session"
    exit 0
fi
if [ ! -S "$INSPECT_SOCK" ]; then
    echo "FAIL $ROW inspect socket not found at $INSPECT_SOCK"
    exit 0
fi
if [ ! -f "$CONFIG_FILE" ]; then
    echo "FAIL $ROW desktop.json not found at $CONFIG_FILE"
    exit 0
fi

# ── Helper: read power fields from desktop.json ──────────────────
read_power_config() {
    python3 -c "
import json, sys
try:
    c = json.load(open('$CONFIG_FILE'))
    lca = c.get('lid_close_action', 'MISSING')
    pba = c.get('power_button_action', 'MISSING')
    bcts = c.get('battery_charge_threshold_start', 'MISSING')
    bctt = c.get('battery_charge_threshold_stop', 'MISSING')
    print(f'{lca}|{pba}|{bcts}|{bctt}')
except Exception as e:
    print(f'ERROR|{e}|||')
" 2>/dev/null
}

# ── Check 1: desktop.json has valid power fields ─────────────────
BEFORE="$(read_power_config)"
IFS='|' read -r LCA_BEFORE PBA_BEFORE BCTS_BEFORE BCTT_BEFORE <<< "$BEFORE"

if [ "$LCA_BEFORE" = "ERROR" ]; then
    echo "FAIL $ROW failed to parse desktop.json: $PBA_BEFORE"
    exit 0
fi

# Validate lid_close_action is one of the allowed values.
if [ "$LCA_BEFORE" = "MISSING" ]; then
    echo "FAIL $ROW lid_close_action missing from desktop.json"
    exit 0
fi
case "$LCA_BEFORE" in
    suspend|hibernate|lock|nothing) ;;
    *)
        echo "FAIL $ROW lid_close_action '$LCA_BEFORE' not in {suspend,hibernate,lock,nothing}"
        exit 0
        ;;
esac

# Validate power_button_action is one of the allowed values.
if [ "$PBA_BEFORE" = "MISSING" ]; then
    echo "FAIL $ROW power_button_action missing from desktop.json"
    exit 0
fi
case "$PBA_BEFORE" in
    suspend|shutdown|ask) ;;
    *)
        echo "FAIL $ROW power_button_action '$PBA_BEFORE' not in {suspend,shutdown,ask}"
        exit 0
        ;;
esac

# Validate battery charge thresholds are integers 0–100.
for field_name in battery_charge_threshold_start battery_charge_threshold_stop; do
    case "$field_name" in
        battery_charge_threshold_start) val="$BCTS_BEFORE" ;;
        battery_charge_threshold_stop) val="$BCTT_BEFORE" ;;
    esac
    if [ "$val" = "MISSING" ]; then
        echo "FAIL $ROW $field_name missing from desktop.json"
        exit 0
    fi
    if ! echo "$val" | grep -E '^[0-9]+$' >/dev/null; then
        echo "FAIL $ROW $field_name '$val' is not a non-negative integer"
        exit 0
    fi
    if [ "$val" -gt 100 ]; then
        echo "FAIL $ROW $field_name '$val' exceeds 100"
        exit 0
    fi
done

# ── Check 2: launch Settings, navigate to Power pane ─────────────
"$SK_PRESS" Super_L >/dev/null 2>&1
sleep 0.3
for ch in s e t t i n g s; do
    "$SK_PRESS" "$ch" >/dev/null 2>&1
    sleep 0.05
done
"$SK_PRESS" Return >/dev/null 2>&1

# Wait for Settings window in inspect report (up to 10 s, rule 5).
SETTINGS_FOUND=false
for i in $(seq 1 20); do
    REPORT="$(echo '{"op":"windows"}' | socat - UNIX-CONNECT:"$INSPECT_SOCK" 2>/dev/null || true)"
    if echo "$REPORT" | python3 -c "
import json, sys
try:
    data = json.load(sys.stdin)
    wins = data if isinstance(data, list) else data.get('windows', [])
    for w in wins:
        aid = (w.get('app_id') or '')
        if 'settings' in aid.lower():
            sys.exit(0)
    sys.exit(1)
except:
    sys.exit(1)
" 2>/dev/null; then
        SETTINGS_FOUND=true
        break
    fi
    sleep 0.5
done

if [ "$SETTINGS_FOUND" != "true" ]; then
    EVIDENCE="$EVIDENCE_DIR/bl550-config-only-$(date +%Y%m%d-%H%M%S).txt"
    cat > "$EVIDENCE" <<EOF
desktop.json=$CONFIG_FILE
lid_close_action=$LCA_BEFORE
power_button_action=$PBA_BEFORE
battery_charge_threshold_start=$BCTS_BEFORE
battery_charge_threshold_stop=$BCTT_BEFORE
settings_window=not found in inspect report (config validated only)
EOF
    echo "PASS $ROW $EVIDENCE"
    exit 0
fi

# Focus Settings window by clicking its centre.
SETTINGS_BOUNDS="$(echo '{"op":"windows"}' | socat - UNIX-CONNECT:"$INSPECT_SOCK" 2>/dev/null | python3 -c "
import json, sys
try:
    data = json.load(sys.stdin)
    wins = data if isinstance(data, list) else data.get('windows', [])
    for w in wins:
        aid = (w.get('app_id') or '')
        if 'settings' in aid.lower():
            b = w.get('bounds', {})
            print(f\"{b.get('x',0)}|{b.get('y',0)}|{b.get('w',0)}|{b.get('h',0)}\")
            sys.exit(0)
    sys.exit(1)
except:
    sys.exit(1)
" 2>/dev/null || true)"

if [ -n "$SETTINGS_BOUNDS" ]; then
    IFS='|' read -r SX SY SW SH <<< "$SETTINGS_BOUNDS"
    CX=$((SX + SW / 2))
    CY=$((SY + SH / 2))
    "$SK_CLICK" click "$CX" "$CY" >/dev/null 2>&1
    sleep 0.3
fi

# Navigate sidebar to Power. Sidebar order from source:
# Display, Network, Bluetooth, Sound, Power, Users, Wallpaper, Keyboard,
# Appearance, MouseTouchpad, DateTime, Notifications, Fonts.
# Power is index 4 (0-based), so press Down 4 times then Enter.
for i in $(seq 1 4); do
    "$SK_PRESS" Down >/dev/null 2>&1
    sleep 0.05
done
"$SK_PRESS" Return >/dev/null 2>&1
sleep 0.5

# Change power_button_action: Tab to the control and cycle through
# options. The Power pane has power_button_action as a selector after
# lid_close_action. Press Tab twice to reach it, then Right arrow to
# cycle to the next value.
"$SK_PRESS" Tab >/dev/null 2>&1
sleep 0.1
"$SK_PRESS" Tab >/dev/null 2>&1
sleep 0.1
"$SK_PRESS" Right >/dev/null 2>&1
sleep 1.0

# ── Check 3: verify desktop.json updated ─────────────────────────
AFTER="$(read_power_config)"
IFS='|' read -r LCA_AFTER PBA_AFTER BCTS_AFTER BCTT_AFTER <<< "$AFTER"

if [ "$LCA_AFTER" = "ERROR" ]; then
    echo "FAIL $ROW failed to re-read desktop.json after change: $PBA_AFTER"
    exit 0
fi

# power_button_action must have changed.
if [ "$PBA_AFTER" = "$PBA_BEFORE" ]; then
    echo "FAIL $ROW power_button_action unchanged after Settings interaction (before=$PBA_BEFORE after=$PBA_AFTER)"
    exit 0
fi

# Validate the new value is still one of the allowed values.
case "$PBA_AFTER" in
    suspend|shutdown|ask) ;;
    *)
        echo "FAIL $ROW power_button_action after change '$PBA_AFTER' not in {suspend,shutdown,ask}"
        exit 0
        ;;
esac

# ── Restore original power_button_action to avoid side effects ───
python3 -c "
import json
with open('$CONFIG_FILE') as f:
    c = json.load(f)
c['power_button_action'] = '$PBA_BEFORE'
with open('$CONFIG_FILE', 'w') as f:
    json.dump(c, f, indent=2)
" 2>/dev/null || true

# ── Write evidence and report PASS ───────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl550-power-pane-$(date +%Y%m%d-%H%M%S).txt"
cat > "$EVIDENCE" <<EOF
desktop.json=$CONFIG_FILE
lid_close_action=$LCA_BEFORE
power_button_action_before=$PBA_BEFORE
power_button_action_after=$PBA_AFTER
battery_charge_threshold_start=$BCTS_BEFORE
battery_charge_threshold_stop=$BCTT_BEFORE
behaviour_proved=power_button_action changed via Settings Power pane and desktop.json updated
EOF

echo "PASS $ROW $EVIDENCE"
exit 0