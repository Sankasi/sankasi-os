#!/usr/bin/env bash
# BL1522: Sankasi colour icon theme lint. Asserts:
#   1. index.theme has Inherits=hicolor,Adwaita
#   2. Every first-party app (Files, Terminal, Settings, Store, Browser, Mail,
#      Calendar, Docs, Sheets, Code, Welcome, Installer) ships a colour SVG and
#      a -symbolic SVG in scalable/apps, 16x16/apps and 24x24/apps of the
#      Sankasi icon theme.
#   3. Colour icons are real SVGs (contain <svg), not empty files.
#   4. Symbolic icons are real SVGs.
#   5. No stray -symbolic-symbolic.svg duplicates exist for first-party apps.
set -euo pipefail
REPO_ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
THEME="$REPO_ROOT/design/icon-theme/Sankasi"
fail() { echo "FAIL: $*" >&2; exit 1; }

# --- 1. index.theme Inherits ---
INDEX="$THEME/index.theme"
[ -f "$INDEX" ] || fail "index.theme not found at $INDEX"
inherits="$(sed -n 's/^Inherits=//p' "$INDEX" | head -1)"
case "$inherits" in
    *hicolor*Adwaita*|*Adwaita*hicolor*) : ;;
    *) fail "index.theme Inherits=$inherits does not contain both hicolor and Adwaita" ;;
esac
echo "ok: index.theme Inherits=$inherits"

# --- 2-5. Per-app icon audit ---
APPS=(sankasi-files sankasi-terminal sankasi-settings sankasi-store
      sankasi-browser sankasi-mail sankasi-calendar sankasi-docs
      sankasi-sheets sankasi-code sankasi-welcome sankasi-installer)
DIRS=(scalable/apps 16x16/apps 24x24/apps)
errors=0
for app in "${APPS[@]}"; do
    for dir in "${DIRS[@]}"; do
        colour="$THEME/$dir/$app.svg"
        sym="$THEME/$dir/$app-symbolic.svg"
        # colour icon must exist and be a real SVG
        if [ ! -s "$colour" ]; then
            echo "MISSING colour: $dir/$app.svg" >&2; ((errors++))
        elif ! grep -q '<svg' "$colour"; then
            echo "INVALID colour (not SVG): $dir/$app.svg" >&2; ((errors++))
        fi
        # symbolic icon must exist and be a real SVG
        if [ ! -s "$sym" ]; then
            echo "MISSING symbolic: $dir/$app-symbolic.svg" >&2; ((errors++))
        elif ! grep -q '<svg' "$sym"; then
            echo "INVALID symbolic (not SVG): $dir/$app-symbolic.svg" >&2; ((errors++))
        fi
        # no -symbolic-symbolic duplicates for first-party apps
        dup="$THEME/$dir/$app-symbolic-symbolic.svg"
        if [ -e "$dup" ]; then
            echo "STRAY duplicate: $dir/$app-symbolic-symbolic.svg" >&2; ((errors++))
        fi
    done
done

if [ "$errors" -gt 0 ]; then
    fail "$errors icon lint errors found"
fi
echo "PASS: BL1522 icon theme lint (${#APPS[@]} apps × ${#DIRS[@]} sizes, colour + symbolic)"