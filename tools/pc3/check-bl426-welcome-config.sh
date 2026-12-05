#!/usr/bin/env bash
# BL426: First-login Welcome flow saves language, theme, wallpaper and
# keyboard layout to desktop.json; never shows again after Finish.
#
# This check verifies that the welcome wizard's output artefacts exist
# and contain the expected fields. On a fresh the test machine install the wizard
# runs automatically on first login; on an already-completed system we
# verify the persisted state (the done marker and desktop.json).
#
# PASS criteria (all must hold):
#   1. ~/.config/sankasi/welcome-done exists (wizard completed).
#   2. ~/.config/sankasi/desktop.json exists and is valid JSON.
#   3. desktop.json contains theme_mode ("dark" or "light").
#   4. desktop.json contains a non-empty wallpaper string.
#   5. desktop.json contains a non-empty keyboard_layout string.
#   6. desktop.json contains keyboard_layouts as a non-empty array.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl426-welcome-config <evidence_path>
#              or: FAIL bl426-welcome-config <reason>

set -uo pipefail

ROW="bl426-welcome-config"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"

CONFIG_DIR="$HOME/.config/sankasi"
DONE_MARKER="$CONFIG_DIR/welcome-done"
DESKTOP_JSON="$CONFIG_DIR/desktop.json"

# ── 1. Done marker must exist ──────────────────────────────────────────
if [ ! -f "$DONE_MARKER" ]; then
    echo "FAIL $ROW welcome-done marker not found at $DONE_MARKER (wizard has not completed)"
    exit 0
fi

# ── 2. desktop.json must exist and be valid JSON ───────────────────────
if [ ! -f "$DESKTOP_JSON" ]; then
    echo "FAIL $ROW desktop.json not found at $DESKTOP_JSON"
    exit 0
fi

# Validate JSON syntax.
if ! python3 -c "import json,sys; json.load(open(sys.argv[1]))" "$DESKTOP_JSON" 2>/dev/null; then
    echo "FAIL $ROW desktop.json is not valid JSON"
    exit 0
fi

# ── 3-6. Required fields present with valid values ────────────────────
# Use python3 for reliable JSON field extraction (jq may not be installed).
RESULT=$(python3 -c "
import json, sys

with open(sys.argv[1]) as f:
    cfg = json.load(f)

errors = []

# theme_mode
tm = cfg.get('theme_mode', '')
if tm not in ('dark', 'light'):
    errors.append(f'theme_mode invalid: {tm!r} (expected dark or light)')

# wallpaper
wp = cfg.get('wallpaper', '')
if not isinstance(wp, str) or not wp.strip():
    errors.append(f'wallpaper missing or empty: {wp!r}')

# keyboard_layout
kl = cfg.get('keyboard_layout', '')
if not isinstance(kl, str) or not kl.strip():
    errors.append(f'keyboard_layout missing or empty: {kl!r}')

# keyboard_layouts
kls = cfg.get('keyboard_layouts', [])
if not isinstance(kls, list) or len(kls) == 0:
    errors.append(f'keyboard_layouts missing or empty: {kls!r}')

if errors:
    print('ERRORS:' + ';'.join(errors))
else:
    print(f'OK theme={tm} wallpaper={wp} kbd={kl} layouts={kls}')
" "$DESKTOP_JSON" 2>&1)

if [[ "$RESULT" == ERRORS:* ]]; then
    REASON="${RESULT#ERRORS:}"
    echo "FAIL $ROW $REASON"
    exit 0
fi

# ── Save evidence ──────────────────────────────────────────────────────
EVIDENCE_FILE="$EVIDENCE_DIR/bl426-welcome-config.txt"
{
    echo "=== welcome-done marker ==="
    ls -la "$DONE_MARKER"
    echo ""
    echo "=== desktop.json ==="
    cat "$DESKTOP_JSON"
    echo ""
    echo "=== validation result ==="
    echo "$RESULT"
} > "$EVIDENCE_FILE" 2>&1

echo "PASS $ROW $EVIDENCE_FILE"
exit 0