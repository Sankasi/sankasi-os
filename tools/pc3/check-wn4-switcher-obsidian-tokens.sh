#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# WN4 clause 3: the switcher panel uses the dark Obsidian surface (not pure black, not light).
#
# Opens Files and Terminal, takes a grim shot, holds Alt+Tab with `sk-click.py seq` (Alt stays down while the second grim shot is
# taken), and judges the switcher rect (the box of pixels that changed) on its own pixels. Shared code: wn4-switcher-lib.sh.
# Output: exactly 'PASS WN4-switcher-obsidian-tokens <evidence>' or 'FAIL WN4-switcher-obsidian-tokens <reason>'.
set -uo pipefail
ROW="WN4-switcher-obsidian-tokens"
. "$SCRIPT_DIR/wn4-switcher-lib.sh"
wn4_setup
wn4_shots wn4-switcher-obsidian-tokens
R=$(wn4_judge tokens)
wn4_cleanup
case "$R" in
    PASS:*) cp -- "$DURING" "$EVIDENCE_DIR/wn4-switcher-obsidian-tokens.png"; echo "PASS $ROW switcher uses dark Obsidian tokens (${R#PASS:}), evidence=$EVIDENCE_DIR/wn4-switcher-obsidian-tokens.png" ;;
    *) echo "FAIL $ROW ${R#FAIL:} (shots: $BEFORE $DURING)"; exit 1 ;;
esac
