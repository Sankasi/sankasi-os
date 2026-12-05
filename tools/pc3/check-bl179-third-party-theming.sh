#!/usr/bin/env bash
# BL179: Third-party theming — verify GTK and Qt apps follow Sankasi light/dark.
#
# MEASURED ASSERTION: reads theme_mode from desktop.json, then checks that
# gsettings org.gnome.desktop.interface color-scheme matches (GTK3/GTK4 path)
# and that QT_QPA_PLATFORMTHEME or gtk3 settings.ini reflects the same mode
# (Qt path). PASS only when both propagation channels carry the correct value.
#
# Standalone: uses only bash + gsettings + standard tools on a Sankasi PC.
# Does NOT require input lock (read-only config verification, no UI interaction).
# Outputs exactly: PASS bl179-third-party-theming <evidence_path>
# or:              FAIL bl179-third-party-theming <reason>

set -euo pipefail

ROW="bl179-third-party-theming"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"

DESKTOP_JSON="$HOME/.config/sankasi/desktop.json"
SETTINGS_INI="$HOME/.config/gtk-3.0/settings.ini"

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
THEME_MODE=$(grep -o '"theme_mode"[[:space:]]*:[[:space:]]*"[^"]*"' "$DESKTOP_JSON" \
    | sed 's/.*"theme_mode"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/' \
    | sed -n 1p)

if [ -z "$THEME_MODE" ]; then
    echo "FAIL $ROW theme_mode not found in desktop.json"
    exit 1
fi

# ── Map desktop.json theme_mode to expected values ────────────────
case "$THEME_MODE" in
    dark)   EXPECTED_GSETTINGS="prefer-dark";  EXPECTED_GTK_THEME="Adwaita-dark" ;;
    light)  EXPECTED_GSETTINGS="prefer-light"; EXPECTED_GTK_THEME="Adwaita" ;;
    system) EXPECTED_GSETTINGS="default";      EXPECTED_GTK_THEME="" ;;
    *)      EXPECTED_GSETTINGS="unknown";      EXPECTED_GTK_THEME="" ;;
esac

# ── Check 1: gsettings color-scheme (GTK3/GTK4 propagation) ──────
GSETTINGS_SCHEME=$(gsettings get org.gnome.desktop.interface color-scheme 2>/dev/null \
    | tr -d "'" || echo "")

GTK_MATCH=false
if [ "$GSETTINGS_SCHEME" = "$EXPECTED_GSETTINGS" ]; then
    GTK_MATCH=true
fi

# ── Check 2: GTK3 settings.ini gtk-theme-name (legacy GTK3 path) ─
GTK_INI_THEME=""
if [ -f "$SETTINGS_INI" ]; then
    GTK_INI_THEME=$(grep -E '^gtk-theme-name=' "$SETTINGS_INI" 2>/dev/null \
        | sed 's/^gtk-theme-name=//' | tr -d '"' | sed -n 1p || echo "")
fi

# For system mode, we accept any theme or no settings.ini.
INI_MATCH=false
if [ "$THEME_MODE" = "system" ]; then
    INI_MATCH=true
elif [ -n "$EXPECTED_GTK_THEME" ] && [ "$GTK_INI_THEME" = "$EXPECTED_GTK_THEME" ]; then
    INI_MATCH=true
fi

# ── Check 3: Qt platform theme environment variable ──────────────
# The session should export QT_QPA_PLATFORMTHEME=gtk3 so Qt apps read
# gsettings. We check the compositor's environment or the session log.
QT_PLATFORM=""
SESSION_LOG="$HOME/.local/state/sankasi/session.log"
if [ -f "$SESSION_LOG" ]; then
    QT_PLATFORM=$(tail -c 5000000 "$SESSION_LOG" 2>/dev/null \
        | grep -o 'QT_QPA_PLATFORMTHEME=[^ ]*' | tail -1 \
        | sed 's/QT_QPA_PLATFORMTHEME=//' || echo "")
fi

# Also check current environment as fallback.
if [ -z "$QT_PLATFORM" ]; then
    QT_PLATFORM="${QT_QPA_PLATFORMTHEME:-}"
fi

QT_MATCH=false
if [ "$QT_PLATFORM" = "gtk3" ]; then
    QT_MATCH=true
fi

# ── Write evidence ────────────────────────────────────────────────
EVIDENCE_FILE="$EVIDENCE_DIR/${ROW}.txt"
{
    echo "BL179 Third-Party Theming Audit — $(date -u +%Y-%m-%dT%H:%M:%SZ)"
    echo ""
    echo "desktop.json theme_mode:     $THEME_MODE"
    echo ""
    echo "=== GTK propagation ==="
    echo "Expected gsettings:          $EXPECTED_GSETTINGS"
    echo "Actual gsettings:            $GSETTINGS_SCHEME"
    echo "GTK match:                   $GTK_MATCH"
    echo ""
    echo "Expected gtk-theme-name:     ${EXPECTED_GTK_THEME:-(any for system)}"
    echo "Actual gtk-theme-name:       ${GTK_INI_THEME:-(not set)}"
    echo "INI match:                   $INI_MATCH"
    echo ""
    echo "=== Qt propagation ==="
    echo "QT_QPA_PLATFORMTHEME:        ${QT_PLATFORM:-(not set)}"
    echo "Qt match (gtk3):             $QT_MATCH"
    echo ""
    if [ "$GTK_MATCH" = true ] && [ "$QT_MATCH" = true ]; then
        echo "Result: PASS — both GTK and Qt follow Sankasi theme"
    elif [ "$GTK_MATCH" = true ]; then
        echo "Result: PARTIAL — GTK follows theme but Qt does not"
    else
        echo "Result: FAIL — theme not propagated correctly"
    fi
} > "$EVIDENCE_FILE"

# ── Verdict ───────────────────────────────────────────────────────
# PASS requires GTK gsettings match AND Qt platform theme set to gtk3.
# The INI check is informational (gsettings is the primary GTK3 path on
# modern systems; settings.ini is a fallback).
if [ "$GTK_MATCH" = true ] && [ "$QT_MATCH" = true ]; then
    echo "PASS $ROW $EVIDENCE_FILE"
    exit 0
else
    REASONS=""
    if [ "$GTK_MATCH" != true ]; then
        REASONS="gsettings=$GSETTINGS_SCHEME(expected $EXPECTED_GSETTINGS)"
    fi
    if [ "$QT_MATCH" != true ]; then
        [ -n "$REASONS" ] && REASONS="$REASONS; "
        REASONS="${REASONS}QT_QPA_PLATFORMTHEME=${QT_PLATFORM:-(unset)}(expected gtk3)"
    fi
    echo "FAIL $ROW $REASONS"
    exit 1
fi