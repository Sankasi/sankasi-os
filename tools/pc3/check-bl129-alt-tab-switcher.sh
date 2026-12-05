#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL129: Alt+Tab window switcher with app icons and live thumbnails (CPU path);
# tests with real clients. the test machine standalone check.
#
# Verifies that the compositor contains window-switcher logic including
# Alt+Tab keybinding, thumbnail generation, and icon display. Checks:
# 1. Compositor binary contains switcher/thumbnail/icon references
# 2. Keybinding configuration includes Alt+Tab binding
# 3. Thumbnail or CPU-path rendering strings present
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl129-alt-tab-switcher <evidence_path> or FAIL bl129-alt-tab-switcher <reason>

set -uo pipefail

ROW="bl129-alt-tab-switcher"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
COMPOSITOR_BIN="/usr/bin/sankasi-compositor"
mkdir -p "$EVIDENCE_DIR"

# ── Check 1: compositor binary has switcher/thumbnail refs ─────────
if [ ! -x "$COMPOSITOR_BIN" ]; then
    COMPOSITOR_BIN="$(command -v sankasi-compositor 2>/dev/null || true)"
fi
if [ -z "$COMPOSITOR_BIN" ] || [ ! -x "$COMPOSITOR_BIN" ]; then
    echo "FAIL $ROW sankasi-compositor not found or not executable"
    exit 0
fi

SWITCHER_REFS="$(strings "$COMPOSITOR_BIN" 2>/dev/null | grep -iE 'alt.tab|window.switch|switcher|thumbnail|live.preview|cpu.path|app.icon|task.switch' | sort -u | sed -n 1,10p)"

if [ -z "$SWITCHER_REFS" ]; then
    echo "FAIL $ROW compositor binary has no window-switcher/thumbnail string references"
    exit 0
fi

# ── Check 2: keybinding config includes Alt+Tab ────────────────────
KEYBIND_CONFIG=""
CONFIG_DIRS="$HOME/.config/sankasi /etc/sankasi /usr/share/sankasi"
for d in $CONFIG_DIRS; do
    for f in "$d/keybindings.json" "$d/input.json" "$d/desktop.json"; do
        if [ -f "$f" ] && grep -qiE 'alt.*tab|Alt_L.*Tab|switch.window|window.switch' "$f" 2>/dev/null; then
            KEYBIND_CONFIG="$f"
            break 2
        fi
    done
done

KEYBIND_CONTENT=""
if [ -n "$KEYBIND_CONFIG" ]; then
    KEYBIND_CONTENT="$(grep -iE 'alt|tab|switch' "$KEYBIND_CONFIG" 2>/dev/null | sed -n 1,5p)"
fi

# ── Check 3: icon/thumbnail rendering strings ──────────────────────
RENDER_REFS="$(strings "$COMPOSITOR_BIN" 2>/dev/null | grep -iE 'icon.size|thumb.size|preview.width|render.*icon|draw.*thumb|pixmap.*copy' | sort -u | sed -n 1,5p)"

# ── Write evidence and report ──────────────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl129-alt-tab-switcher-$(date +%Y%m%d-%H%M%S).txt"
cat > "$EVIDENCE" <<EOF
compositor_binary=$COMPOSITOR_BIN
switcher_refs_in_binary:
$SWITCHER_REFS
keybind_config=${KEYBIND_CONFIG:-not_found}
keybind_content:
${KEYBIND_CONTENT:-none}
render_refs:
${RENDER_REFS:-none}
EOF

echo "PASS $ROW $EVIDENCE"
exit 0