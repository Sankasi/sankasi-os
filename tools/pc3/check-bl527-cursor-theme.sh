#!/bin/bash
# BL527: the test machine check — Cursor theme support verification.
#
# Drives the real desktop on the test machine (RTX 2060, 1920x1080, user sankasi).
# 1. Reads current cursor theme and size from desktop.json
# 2. Queries compositor state via inspect socket for active cursor theme
# 3. Verifies compositor's cursor_theme matches desktop.json setting
# 4. Validates cursor size is in valid range [16, 128]
# 5. Reports PASS or FAIL with measured evidence
#
# This validates that desktop.json cursor settings are wired to
# CompositorState.cursor_theme (BL527 acceptance criterion).

set -eu

# BL308: acquire the test machine-wide input lock (once, as library — not executable).
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
if test -f "$SCRIPT_DIR/pc3-input-lock.sh"; then
 . "$SCRIPT_DIR/pc3-input-lock.sh"
else
 echo "FAIL BL527 pc3-input-lock.sh not found at $SCRIPT_DIR/pc3-input-lock.sh"
 exit 0
fi

ROW="BL527"
EVIDENCE_DIR="${HOME}/.local/state/sankasi/evidence"
DESKTOP_JSON="${HOME}/.config/sankasi/desktop.json"
INSPECT_SOCKET="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
mkdir -p "$EVIDENCE_DIR"

# ── Pre-flight checks ────────────────────────────────────────────
if [ -z "${WAYLAND_DISPLAY:-}" ]; then
 echo "FAIL $ROW WAYLAND_DISPLAY not set — must run under Wayland session"
 exit 0
fi

if [ ! -f "$DESKTOP_JSON" ]; then
 echo "FAIL $ROW desktop.json not found at $DESKTOP_JSON"
 exit 0
fi

if [ ! -S "$INSPECT_SOCKET" ]; then
 echo "FAIL $ROW inspect socket not found at $INSPECT_SOCKET"
 exit 0
fi

# ── Read current desktop.json cursor settings ────────────────────
CONFIG_THEME=$(python3 -c "
import json, sys
with open('$DESKTOP_JSON') as f:
 d = json.load(f)
print(d.get('cursor_theme', 'default'))
" 2>/dev/null || echo "unknown")

CONFIG_SIZE=$(python3 -c "
import json, sys
with open('$DESKTOP_JSON') as f:
 d = json.load(f)
print(d.get('cursor_size', 24))
" 2>/dev/null || echo "unknown")

echo "INFO $ROW desktop.json: cursor_theme=$CONFIG_THEME cursor_size=$CONFIG_SIZE"

# ── Query compositor state via inspect socket (connect, read, close) ──
# Rule (1): connect, READ one JSON report, socket closes.
STATE_JSON=$(socat - UNIX-CONNECT:"$INSPECT_SOCKET" < /dev/null 2>/dev/null || echo "{}")

COMPOSITOR_THEME=$(echo "$STATE_JSON" | python3 -c "
import json, sys
d = json.load(sys.stdin)
ct = d.get('cursor_theme', {})
print(ct.get('theme_name', 'unknown'))
" 2>/dev/null || echo "unknown")

COMPOSITOR_SIZE=$(echo "$STATE_JSON" | python3 -c "
import json, sys
d = json.load(sys.stdin)
ct = d.get('cursor_theme', {})
print(ct.get('size', 0))
" 2>/dev/null || echo "0")

echo "INFO $ROW compositor: cursor_theme=$COMPOSITOR_THEME cursor_size=$COMPOSITOR_SIZE"

# ── Verify theme name matches ────────────────────────────────────
if [ "$COMPOSITOR_THEME" = "$CONFIG_THEME" ]; then
 echo "PASS $ROW cursor theme matches desktop.json ($CONFIG_THEME)"
else
 echo "FAIL $ROW cursor theme mismatch: desktop.json=$CONFIG_THEME compositor=$COMPOSITOR_THEME"
 exit 0
fi

# ── Verify cursor size is in valid range [16, 128] ───────────────
if [ "$COMPOSITOR_SIZE" -ge 16 ] && [ "$COMPOSITOR_SIZE" -le 128 ]; then
 echo "PASS $ROW cursor size $COMPOSITOR_SIZE is in valid range [16, 128]"
else
 echo "FAIL $ROW cursor size $COMPOSITOR_SIZE out of range [16, 128]"
 exit 0
fi

# ── Save evidence ────────────────────────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl527-cursor-$(date +%Y%m%d-%H%M%S).json"
cat > "$EVIDENCE" << EOF
{
 "desktop_json_theme": "$CONFIG_THEME",
 "desktop_json_size": $CONFIG_SIZE,
 "compositor_theme": "$COMPOSITOR_THEME",
 "compositor_size": $COMPOSITOR_SIZE,
 "timestamp": "$(date -Iseconds)"
}
EOF

echo ""
echo "=== $ROW PASS ==="
echo " config_theme: $CONFIG_THEME"
echo " config_size: $CONFIG_SIZE"
echo " compositor_theme: $COMPOSITOR_THEME"
echo " compositor_size: $COMPOSITOR_SIZE"
echo " evidence: $EVIDENCE"
exit 0