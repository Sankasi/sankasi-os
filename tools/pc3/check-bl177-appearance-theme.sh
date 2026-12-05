#!/usr/bin/env bash
# BL177: Appearance pane — verify theme mode is applied live to GTK via gsettings.
#
# This check reads the current theme_mode from desktop.json and compares it
# against the gsettings org.gnome.desktop.interface color-scheme value.
# A match confirms that set_theme_mode() correctly propagated the setting.
#
# Standalone: uses only bash + tools installed on a Sankasi PC (no git/cargo).
# Does NOT require input lock (read-only config verification, no UI interaction).
# Outputs exactly: PASS bl177-appearance-theme <evidence_path>
# or:              FAIL bl177-appearance-theme <reason>

set -euo pipefail

ROW="bl177-appearance-theme"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"

DESKTOP_JSON="$HOME/.config/sankasi/desktop.json"

# ── Pre-flight checks ────────────────────────────────────────────
if [ ! -f "$DESKTOP_JSON" ]; then
    echo "FAIL $ROW desktop.json not found at $DESKTOP_JSON"
    exit 1
fi

if ! command -v gsettings >/dev/null 2>&1; then
    echo "FAIL $ROW gsettings not installed"
    exit 1
fi

# ── Read theme_mode from desktop.json ─────────────────────────────
# Extract theme_mode value using grep+sed (no jq dependency for standalone).
THEME_MODE=$(grep -o '"theme_mode"[[:space:]]*:[[:space:]]*"[^"]*"' "$DESKTOP_JSON" \
    | sed 's/.*"theme_mode"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/' \
    | sed -n 1p)

if [ -z "$THEME_MODE" ]; then
    echo "FAIL $ROW theme_mode not found in desktop.json"
    exit 1
fi

# ── Read gsettings color-scheme ───────────────────────────────────
GSETTINGS_SCHEME=$(gsettings get org.gnome.desktop.interface color-scheme 2>/dev/null \
    | tr -d "'" || echo "")

if [ -z "$GSETTINGS_SCHEME" ]; then
    echo "FAIL $ROW could not read gsettings color-scheme"
    exit 1
fi

# ── Map desktop.json theme_mode to expected gsettings value ───────
# desktop_config.rs maps: dark→prefer-dark, light→prefer-light, system→default
case "$THEME_MODE" in
    dark)   EXPECTED="prefer-dark" ;;
    light)  EXPECTED="prefer-light" ;;
    system) EXPECTED="default" ;;
    *)      EXPECTED="unknown-$THEME_MODE" ;;
esac

# ── Compare ───────────────────────────────────────────────────────
EVIDENCE_FILE="$EVIDENCE_DIR/${ROW}.txt"
{
    echo "BL177 Appearance Theme Audit — $(date -u +%Y-%m-%dT%H:%M:%SZ)"
    echo "desktop.json theme_mode: $THEME_MODE"
    echo "Expected gsettings:      $EXPECTED"
    echo "Actual gsettings:        $GSETTINGS_SCHEME"
    if [ "$GSETTINGS_SCHEME" = "$EXPECTED" ]; then
        echo "Result: MATCH"
    else
        echo "Result: MISMATCH"
    fi
} > "$EVIDENCE_FILE"

if [ "$GSETTINGS_SCHEME" = "$EXPECTED" ]; then
    echo "PASS $ROW $EVIDENCE_FILE"
    exit 0
else
    echo "FAIL $ROW gsettings=$GSETTINGS_SCHEME expected=$EXPECTED (theme_mode=$THEME_MODE)"
    exit 1
fi