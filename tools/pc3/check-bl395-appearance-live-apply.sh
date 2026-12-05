#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL395: Appearance pane live apply — light/dark/auto theme and accent colour
# changes must persist to desktop.json and signal the compositor via SIGUSR1.
#
# Verifies:
# 1. desktop.json contains theme_mode and accent_colour keys
# 2. sankasi-settings binary references set_theme_mode and set_accent_colour
# 3. Binary signals compositor on appearance change (SIGUSR1 / pkill pattern)
# 4. Current desktop.json values are valid (theme_mode in dark/light/auto,
#    accent_colour is a hex colour)
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl395-appearance-live-apply <evidence_path> or FAIL bl395-appearance-live-apply <reason>

set -uo pipefail

ROW="bl395-appearance-live-apply"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
SETTINGS_BIN="/usr/bin/sankasi-settings"
DESKTOP_JSON="$HOME/.config/sankasi/desktop.json"
mkdir -p "$EVIDENCE_DIR"

FAILURES=""

# ── Check 1: desktop.json exists and has theme_mode key ────────────
if [ ! -f "$DESKTOP_JSON" ]; then
 echo "FAIL $ROW desktop.json not found at $DESKTOP_JSON"
 exit 0
fi

THEME_MODE="$(grep -o '"theme_mode"[[:space:]]*:[[:space:]]*"[^"]*"' "$DESKTOP_JSON" 2>/dev/null | sed -n 1p || true)"
if [ -z "$THEME_MODE" ]; then
 FAILURES="${FAILURES}desktop.json missing theme_mode key; "
else
 # Validate value is one of dark, light, auto
 MODE_VAL="$(echo "$THEME_MODE" | grep -o '"[^"]*"$' | tr -d '"')"
 case "$MODE_VAL" in
 dark|light|auto) ;;
 *) FAILURES="${FAILURES}invalid theme_mode '$MODE_VAL' (expected dark/light/auto); " ;;
 esac
fi

# ── Check 2: desktop.json has accent_colour key ────────────────────
ACCENT="$(grep -o '"accent_colour"[[:space:]]*:[[:space:]]*"[^"]*"' "$DESKTOP_JSON" 2>/dev/null | sed -n 1p || true)"
if [ -z "$ACCENT" ]; then
 FAILURES="${FAILURES}desktop.json missing accent_colour key; "
else
 ACCENT_VAL="$(echo "$ACCENT" | grep -o '"[^"]*"$' | tr -d '"')"
 # Validate hex colour format (#RRGGBB)
 if ! echo "$ACCENT_VAL" | grep -qE '^#[0-9A-Fa-f]{6}$'; then
 FAILURES="${FAILURES}invalid accent_colour '$ACCENT_VAL' (expected #RRGGBB); "
 fi
fi

# ── Check 3: binary has set_theme_mode and set_accent_colour ───────
HAS_SET_THEME="$(strings "$SETTINGS_BIN" 2>/dev/null | grep -c 'set_theme_mode' || true)"
HAS_SET_ACCENT="$(strings "$SETTINGS_BIN" 2>/dev/null | grep -c 'set_accent_colour' || true)"

if [ "$HAS_SET_THEME" -eq 0 ]; then
 FAILURES="${FAILURES}binary missing set_theme_mode function reference; "
fi
if [ "$HAS_SET_ACCENT" -eq 0 ]; then
 FAILURES="${FAILURES}binary missing set_accent_colour function reference; "
fi

# ── Check 4: binary signals compositor on config change ────────────
HAS_SIGUSR="$(strings "$SETTINGS_BIN" 2>/dev/null | grep -cE 'SIGUSR|pkill.*compositor' || true)"
if [ "$HAS_SIGUSR" -eq 0 ]; then
 FAILURES="${FAILURES}binary has no SIGUSR/compositor signal reference for live apply; "
fi

# ── Write evidence and report ──────────────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl395-appearance-live-apply-$(date +%Y%m%d-%H%M%S).txt"
cat > "$EVIDENCE" <<EOF
desktop_json=$DESKTOP_JSON
theme_mode: ${THEME_MODE:-missing}
accent_colour: ${ACCENT:-missing}
set_theme_mode_refs=$HAS_SET_THEME
set_accent_colour_refs=$HAS_SET_ACCENT
compositor_signal_refs=$HAS_SIGUSR
failures: ${FAILURES:-none}
EOF

if [ -n "$FAILURES" ]; then
 echo "FAIL $ROW $FAILURES"
 exit 0
fi

echo "PASS $ROW $EVIDENCE"
exit 0