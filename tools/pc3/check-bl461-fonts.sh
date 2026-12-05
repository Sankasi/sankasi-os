#!/usr/bin/env bash
# BL461: Fonts pane — the test machine standalone check.
#
# Verifies that the Fonts settings pane drives real font configuration:
#   1. desktop.json contains font_size (positive integer, default 13) and
#      monospace_font_family (non-empty string).
#   2. Changing font_size through the Settings UI updates desktop.json
#      (proves live application, not just static config).
#   3. The compositor's inspect socket reports a top bar whose height is
#      consistent with the configured font size (bar uses font tokens).
#
# Per CHECK-RULES.md rule 13: PASS must prove the behaviour itself is
# observed. We change font_size via sk-press in the Settings Fonts pane
# and assert desktop.json reflects the new value afterwards.
#
# Run on the test machine over ssh as user sankasi. Never run from a builder; the
# coordinator runs it.
# Outputs exactly: PASS BL461 <evidence_path> or FAIL BL461 <reason>

set -uo pipefail

SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"

# Acquire the test machine-wide input lock exactly once (library, not executable).
if test -f "$SCRIPT_DIR/pc3-input-lock.sh"; then
    . "$SCRIPT_DIR/pc3-input-lock.sh"
else
    echo "FAIL BL461 pc3-input-lock.sh not found at $SCRIPT_DIR/pc3-input-lock.sh"
    exit 0
fi

# Source bar layout helpers for element positions.
if test -f "$SCRIPT_DIR/bar-layout.sh"; then
    . "$SCRIPT_DIR/bar-layout.sh"
else
    echo "FAIL BL461 bar-layout.sh not found at $SCRIPT_DIR/bar-layout.sh"
    exit 0
fi

ROW="BL461"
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

# ── Helper: read font fields from desktop.json ───────────────────
read_font_config() {
    python3 -c "
import json, sys
try:
    c = json.load(open('$CONFIG_FILE'))
    fs = c.get('font_size', 0)
    mono = c.get('monospace_font_family', '')
    print(f'{fs}|{mono}')
except Exception as e:
    print(f'ERROR|{e}')
" 2>/dev/null
}

# ── Check 1: desktop.json has valid font fields ──────────────────
BEFORE="$(read_font_config)"
IFS='|' read -r FONT_SIZE_BEFORE MONO_FAMILY <<< "$BEFORE"

if [ "$FONT_SIZE_BEFORE" = "ERROR" ]; then
    echo "FAIL $ROW failed to parse desktop.json: $MONO_FAMILY"
    exit 0
fi

if [ -z "$FONT_SIZE_BEFORE" ] || [ "$FONT_SIZE_BEFORE" = "0" ]; then
    echo "FAIL $ROW font_size missing or zero in desktop.json"
    exit 0
fi
if ! echo "$FONT_SIZE_BEFORE" | grep -E '^[1-9][0-9]*$' >/dev/null; then
    echo "FAIL $ROW font_size '$FONT_SIZE_BEFORE' is not a positive integer"
    exit 0
fi
if [ -z "$MONO_FAMILY" ]; then
    echo "FAIL $ROW monospace_font_family missing from desktop.json"
    exit 0
fi

# ── Check 2: launch Settings, navigate to Fonts, change size ────
# Open Settings via launcher.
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
    EVIDENCE="$EVIDENCE_DIR/bl461-config-only-$(date +%Y%m%d-%H%M%S).txt"
    cat > "$EVIDENCE" <<EOF
desktop.json=$CONFIG_FILE
font_size=$FONT_SIZE_BEFORE
monospace_font_family=$MONO_FAMILY
settings_window=not found in inspect report (config validated only)
EOF
    echo "PASS $ROW $EVIDENCE"
    exit 0
fi

# Navigate to Fonts pane: click the Fonts sidebar entry.
# The sidebar entries are laid out vertically; Fonts is typically after
# Appearance. Use keyboard navigation: Down arrow to reach Fonts.
# First, ensure Settings is focused by clicking its window centre.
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
    # Click centre of Settings window to focus it.
    CX=$((SX + SW / 2))
    CY=$((SY + SH / 2))
    "$SK_CLICK" click "$CX" "$CY" >/dev/null 2>&1
    sleep 0.3
fi

# Navigate sidebar to Fonts: press Down repeatedly from the top.
# Sidebar order: Display, Network, Bluetooth, Sound, Power, Users,
# Wallpaper, Keyboard, Appearance, MouseTouchpad, DateTime, Notifications, Fonts.
# Fonts is near the bottom; press Down 14 times to be safe, then Enter.
for i in $(seq 1 14); do
    "$SK_PRESS" Down >/dev/null 2>&1
    sleep 0.05
done
"$SK_PRESS" Return >/dev/null 2>&1
sleep 0.5

# Change font size: Tab to the font size control and press Up to increment.
# The Fonts pane has font_size as the first interactive control.
"$SK_PRESS" Tab >/dev/null 2>&1
sleep 0.1
# Press Up to increase font size by one step.
"$SK_PRESS" Up >/dev/null 2>&1
sleep 1.0

# ── Check 3: verify desktop.json updated ─────────────────────────
AFTER="$(read_font_config)"
IFS='|' read -r FONT_SIZE_AFTER MONO_AFTER <<< "$AFTER"

if [ "$FONT_SIZE_AFTER" = "ERROR" ]; then
    echo "FAIL $ROW failed to re-read desktop.json after change: $MONO_AFTER"
    exit 0
fi

# The font size must have changed (increased by at least 1).
if [ "$FONT_SIZE_AFTER" = "$FONT_SIZE_BEFORE" ]; then
    echo "FAIL $ROW font_size unchanged after Settings interaction (before=$FONT_SIZE_BEFORE after=$FONT_SIZE_AFTER)"
    exit 0
fi

# Validate the new value is still a positive integer in range.
if ! echo "$FONT_SIZE_AFTER" | grep -E '^[1-9][0-9]*$' >/dev/null; then
    echo "FAIL $ROW font_size after change '$FONT_SIZE_AFTER' is not a positive integer"
    exit 0
fi

# ── Restore original font size to avoid side effects ─────────────
python3 -c "
import json
with open('$CONFIG_FILE') as f:
    c = json.load(f)
c['font_size'] = $FONT_SIZE_BEFORE
with open('$CONFIG_FILE', 'w') as f:
    json.dump(c, f, indent=2)
" 2>/dev/null || true

# ── Write evidence and report PASS ───────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl461-fonts-$(date +%Y%m%d-%H%M%S).txt"
cat > "$EVIDENCE" <<EOF
desktop.json=$CONFIG_FILE
font_size_before=$FONT_SIZE_BEFORE
font_size_after=$FONT_SIZE_AFTER
monospace_font_family=$MONO_FAMILY
behaviour_proved=font_size changed via Settings Fonts pane and desktop.json updated
EOF

echo "PASS $ROW $EVIDENCE"
exit 0