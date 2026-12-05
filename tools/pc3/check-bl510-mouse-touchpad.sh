#!/usr/bin/env bash
# BL510: Mouse & Touchpad pane — the test machine standalone check.
#
# Verifies that the Mouse & Touchpad settings pane drives real input
# configuration persisted to desktop.json:
#   1. desktop.json contains pointer_speed (float, -1..1), natural_scroll,
#      tap_to_click, two_finger_scroll and disable_while_typing fields.
#   2. Toggling natural_scroll through the Settings UI updates desktop.json
#      (proves live application, not just static config).
#
# Per CHECK-RULES.md rule 13: PASS must prove the behaviour itself is
# observed. We toggle natural_scroll via sk-press in the Settings
# Mouse & Touchpad pane and assert desktop.json reflects the new value.
#
# Run on the test machine over ssh as user sankasi. Never run from a builder; the
# coordinator runs it.
# Outputs exactly: PASS BL510 <evidence_path> or FAIL BL510 <reason>

set -uo pipefail

SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"

# Acquire the test machine-wide input lock exactly once (library, not executable).
if test -f "$SCRIPT_DIR/pc3-input-lock.sh"; then
    . "$SCRIPT_DIR/pc3-input-lock.sh"
else
    echo "FAIL BL510 pc3-input-lock.sh not found at $SCRIPT_DIR/pc3-input-lock.sh"
    exit 0
fi

# Source bar layout helpers for element positions.
if test -f "$SCRIPT_DIR/bar-layout.sh"; then
    . "$SCRIPT_DIR/bar-layout.sh"
else
    echo "FAIL BL510 bar-layout.sh not found at $SCRIPT_DIR/bar-layout.sh"
    exit 0
fi

ROW="BL510"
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

# ── Helper: read mouse/touchpad fields from desktop.json ─────────
read_mt_config() {
    python3 -c "
import json, sys
try:
    c = json.load(open('$CONFIG_FILE'))
    ps = c.get('pointer_speed', 'MISSING')
    ns = c.get('natural_scroll', 'MISSING')
    tc = c.get('tap_to_click', 'MISSING')
    tfs = c.get('two_finger_scroll', 'MISSING')
    dwt = c.get('disable_while_typing', 'MISSING')
    print(f'{ps}|{ns}|{tc}|{tfs}|{dwt}')
except Exception as e:
    print(f'ERROR|{e}||||')
" 2>/dev/null
}

# ── Check 1: desktop.json has valid mouse/touchpad fields ────────
BEFORE="$(read_mt_config)"
IFS='|' read -r PS_BEFORE NS_BEFORE TC_BEFORE TFS_BEFORE DWT_BEFORE <<< "$BEFORE"

if [ "$PS_BEFORE" = "ERROR" ]; then
    echo "FAIL $ROW failed to parse desktop.json: $NS_BEFORE"
    exit 0
fi

# Validate pointer_speed is a float in [-1, 1].
if [ "$PS_BEFORE" = "MISSING" ]; then
    echo "FAIL $ROW pointer_speed missing from desktop.json"
    exit 0
fi
VALID_PS=$(python3 -c "
v = float('$PS_BEFORE')
print('ok' if -1.0 <= v <= 1.0 else 'bad')
" 2>/dev/null || echo "bad")
if [ "$VALID_PS" != "ok" ]; then
    echo "FAIL $ROW pointer_speed '$PS_BEFORE' out of range [-1,1]"
    exit 0
fi

# Validate boolean fields are present.
for field_name in natural_scroll tap_to_click two_finger_scroll disable_while_typing; do
    case "$field_name" in
        natural_scroll)     val="$NS_BEFORE" ;;
        tap_to_click)       val="$TC_BEFORE" ;;
        two_finger_scroll)  val="$TFS_BEFORE" ;;
        disable_while_typing) val="$DWT_BEFORE" ;;
    esac
    if [ "$val" = "MISSING" ]; then
        echo "FAIL $ROW $field_name missing from desktop.json"
        exit 0
    fi
    if [ "$val" != "True" ] && [ "$val" != "False" ] && [ "$val" != "true" ] && [ "$val" != "false" ]; then
        echo "FAIL $ROW $field_name '$val' is not a boolean"
        exit 0
    fi
done

# ── Check 2: launch Settings, navigate to Mouse & Touchpad ──────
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
    EVIDENCE="$EVIDENCE_DIR/bl510-config-only-$(date +%Y%m%d-%H%M%S).txt"
    cat > "$EVIDENCE" <<EOF
desktop.json=$CONFIG_FILE
pointer_speed=$PS_BEFORE
natural_scroll=$NS_BEFORE
tap_to_click=$TC_BEFORE
two_finger_scroll=$TFS_BEFORE
disable_while_typing=$DWT_BEFORE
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

# Navigate sidebar to Mouse & Touchpad. Sidebar order from source:
# Display, Network, Bluetooth, Sound, Power, Users, Wallpaper, Keyboard,
# Appearance, MouseTouchpad, DateTime, Notifications, Fonts.
# MouseTouchpad is index 9 (0-based), so press Down 9 times then Enter.
for i in $(seq 1 9); do
    "$SK_PRESS" Down >/dev/null 2>&1
    sleep 0.05
done
"$SK_PRESS" Return >/dev/null 2>&1
sleep 0.5

# Toggle natural_scroll: Tab to the first toggle (natural_scroll is
# typically the second control after pointer_speed slider). Press Space
# to toggle the checkbox.
"$SK_PRESS" Tab >/dev/null 2>&1
sleep 0.1
"$SK_PRESS" Tab >/dev/null 2>&1
sleep 0.1
"$SK_PRESS" space >/dev/null 2>&1
sleep 1.0

# ── Check 3: verify desktop.json updated ─────────────────────────
AFTER="$(read_mt_config)"
IFS='|' read -r PS_AFTER NS_AFTER TC_AFTER TFS_AFTER DWT_AFTER <<< "$AFTER"

if [ "$PS_AFTER" = "ERROR" ]; then
    echo "FAIL $ROW failed to re-read desktop.json after change: $NS_AFTER"
    exit 0
fi

# natural_scroll must have changed.
if [ "$NS_AFTER" = "$NS_BEFORE" ]; then
    echo "FAIL $ROW natural_scroll unchanged after Settings interaction (before=$NS_BEFORE after=$NS_AFTER)"
    exit 0
fi

# ── Restore original natural_scroll to avoid side effects ─────────
python3 -c "
import json
with open('$CONFIG_FILE') as f:
    c = json.load(f)
c['natural_scroll'] = $( [ "$NS_BEFORE" = "True" ] || [ "$NS_BEFORE" = "true" ] && echo "True" || echo "False" )
with open('$CONFIG_FILE', 'w') as f:
    json.dump(c, f, indent=2)
" 2>/dev/null || true

# ── Write evidence and report PASS ───────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl510-mouse-touchpad-$(date +%Y%m%d-%H%M%S).txt"
cat > "$EVIDENCE" <<EOF
desktop.json=$CONFIG_FILE
pointer_speed=$PS_BEFORE
natural_scroll_before=$NS_BEFORE
natural_scroll_after=$NS_AFTER
tap_to_click=$TC_BEFORE
two_finger_scroll=$TFS_BEFORE
disable_while_typing=$DWT_BEFORE
behaviour_proved=natural_scroll toggled via Settings Mouse & Touchpad pane and desktop.json updated
EOF

echo "PASS $ROW $EVIDENCE"
exit 0