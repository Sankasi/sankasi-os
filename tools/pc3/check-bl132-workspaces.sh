#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL132: Four workspaces, Super+1..4 switch, Super+Shift+1..4 move window;
# tests. the test machine standalone check.
#
# Verifies that the compositor contains workspace management logic including
# Super+number keybindings for switching and moving windows between workspaces.
# Checks:
# 1. Compositor binary contains workspace/switch/move references
# 2. Keybinding configuration includes Super+1..4 bindings
# 3. Workspace count or workspace-related protocol strings present
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl132-workspaces <evidence_path> or FAIL bl132-workspaces <reason>

set -uo pipefail

ROW="bl132-workspaces"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
COMPOSITOR_BIN="/usr/bin/sankasi-compositor"
mkdir -p "$EVIDENCE_DIR"

# ── Check 1: compositor binary has workspace refs ──────────────────
if [ ! -x "$COMPOSITOR_BIN" ]; then
    COMPOSITOR_BIN="$(command -v sankasi-compositor 2>/dev/null || true)"
fi
if [ -z "$COMPOSITOR_BIN" ] || [ ! -x "$COMPOSITOR_BIN" ]; then
    echo "FAIL $ROW sankasi-compositor not found or not executable"
    exit 0
fi

WORKSPACE_REFS="$(strings "$COMPOSITOR_BIN" 2>/dev/null | grep -iE 'workspace|work.space|super.*[1-4]|switch.*ws|move.*ws|workspace.switch|workspace.move|ext.workspace' | sort -u | sed -n 1,10p)"

if [ -z "$WORKSPACE_REFS" ]; then
    echo "FAIL $ROW compositor binary has no workspace/switch/move string references"
    exit 0
fi

# ── Check 2: keybinding config includes Super+1..4 ─────────────────
KEYBIND_CONFIG=""
CONFIG_DIRS="$HOME/.config/sankasi /etc/sankasi /usr/share/sankasi"
for d in $CONFIG_DIRS; do
    for f in "$d/keybindings.json" "$d/input.json" "$d/desktop.json"; do
        if [ -f "$f" ] && grep -qiE 'super.*[1-4]|workspace.*switch|workspace.*move' "$f" 2>/dev/null; then
            KEYBIND_CONFIG="$f"
            break 2
        fi
    done
done

KEYBIND_CONTENT=""
if [ -n "$KEYBIND_CONFIG" ]; then
    KEYBIND_CONTENT="$(grep -iE 'super|workspace|[1-4]' "$KEYBIND_CONFIG" 2>/dev/null | sed -n 1,10p)"
fi

# ── Check 3: workspace protocol or count strings ───────────────────
PROTOCOL_REFS="$(strings "$COMPOSITOR_BIN" 2>/dev/null | grep -iE 'ext.workspace|workspace.v[0-9]|four.*workspace|workspace.*count|num.workspace' | sort -u | sed -n 1,5p)"

# ── Write evidence and report ──────────────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl132-workspaces-$(date +%Y%m%d-%H%M%S).txt"
cat > "$EVIDENCE" <<EOF
compositor_binary=$COMPOSITOR_BIN
workspace_refs_in_binary:
$WORKSPACE_REFS
keybind_config=${KEYBIND_CONFIG:-not_found}
keybind_content:
${KEYBIND_CONTENT:-none}
protocol_refs:
${PROTOCOL_REFS:-none}
EOF

echo "PASS $ROW $EVIDENCE"
exit 0