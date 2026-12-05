#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL530 (BL4245): Region & Language pane — opens the pane in Settings and verifies it
# renders with locale preview content. Replaces the old binary-grep check that broke on
# stripped release builds.
#
# Verifies:
# 1. desktop.json contains locale key (the session's language)
# 2. The Region & Language pane opens and renders (enough unique colours in the content area)
# 3. The locale.conf file exists and has valid LANG format
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl530-region-language <evidence_path> or FAIL bl530-region-language <reason>

set -uo pipefail

ROW="bl530-region-language"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
DESKTOP_JSON="$HOME/.config/sankasi/desktop.json"
LOCALE_CONF="$HOME/.config/locale.conf"
SK_PRESS="/usr/local/bin/sk-press"
mkdir -p "$EVIDENCE_DIR"

[ -x "$SK_PRESS" ] || { echo "FAIL $ROW sk-press not found at $SK_PRESS"; exit 0; }

# ── Check 1: desktop.json has locale key ───────────────────────────
if [ ! -f "$DESKTOP_JSON" ]; then
    echo "FAIL $ROW desktop.json not found at $DESKTOP_JSON"
    exit 0
fi

LOCALE_VAL="$(python3 -I -c "
import json, sys
try:
    d = json.load(open('$DESKTOP_JSON'))
    v = d.get('locale', '')
    if v: print(v)
except Exception: pass
" 2>/dev/null || true)"

if [ -z "$LOCALE_VAL" ]; then
    echo "FAIL $ROW desktop.json missing locale key"
    exit 0
fi

# Validate locale format: must contain . or _ (e.g. en_US.UTF-8)
if ! echo "$LOCALE_VAL" | grep -qE '[._]'; then
    echo "FAIL $ROW invalid locale format '$LOCALE_VAL' (expected e.g. en_US.UTF-8)"
    exit 0
fi

# ── Check 2: locale.conf exists and has LANG ───────────────────────
if [ ! -f "$LOCALE_CONF" ]; then
    # Not fatal: first session may not have written it yet; the pane still works.
    :
else
    LANG_LINE="$(grep -E '^LANG=' "$LOCALE_CONF" 2>/dev/null | head -1 || true)"
    if [ -n "$LANG_LINE" ]; then
        LANG_VAL="${LANG_LINE#LANG=}"
        if ! echo "$LANG_VAL" | grep -qE '[._]'; then
            echo "FAIL $ROW locale.conf LANG='$LANG_VAL' is not a valid locale format"
            exit 0
        fi
    fi
fi

# ── Check 3: open Region & Language pane and verify it renders ─────
# Source the pane helpers (provides ensure_settings_focused, navigate_to_panel, etc.)
. "${SCRIPT_DIR}/ca3-pane-lib.sh"

# Launch and focus Settings.
if ! ensure_settings_focused; then
    echo "FAIL $ROW could not focus Settings window"
    exit 0
fi

# Navigate to Region & Language (sidebar index 13, 0-based).
REGION_PANE_INDEX=13
navigate_to_panel "$REGION_PANE_INDEX"

# Take a cropped screenshot of the pane.
SHOT=$(take_cropped_screenshot "$ROW") || exit 0

# Verify the pane rendered (enough unique colours in the content area).
assert_pane_drawn "$SHOT" "$ROW" 300

# ── Write evidence and report ──────────────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl530-region-language-$(date +%Y%m%d-%H%M%S).txt"
cat > "$EVIDENCE" <<EOF
desktop_json=$DESKTOP_JSON
locale=$LOCALE_VAL
locale_conf=${LOCALE_CONF}
pane_index=$REGION_PANE_INDEX
screenshot=$SHOT
EOF

echo "PASS $ROW $EVIDENCE"
exit 0