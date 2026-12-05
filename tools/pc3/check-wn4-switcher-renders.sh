#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# WN4 clause 1: the Alt+Tab switcher renders (a panel drawn over the windows).
#
# Opens Files and Terminal, takes a grim shot, holds Alt+Tab with `sk-click.py seq` (Alt stays down while the second grim shot is
# taken), and judges the switcher rect (the box of pixels that changed) on its own pixels. Shared code: wn4-switcher-lib.sh.
# Output: exactly 'PASS WN4-switcher-renders <evidence>' or 'FAIL WN4-switcher-renders <reason>'.
set -uo pipefail
ROW="WN4-switcher-renders"
. "$SCRIPT_DIR/wn4-switcher-lib.sh"
wn4_setup
wn4_shots wn4-switcher-renders
R=$(wn4_judge renders)
# clause 2: releasing Alt switches focus to the window the switcher had highlighted (inspect socket focus before and after the release;
# the highlighted one from desk-state.json when /etc/sankasi/test-input exists)
FOCUS_NOTE="focus $FOCUS_BEFORE -> $FOCUS_AFTER after the Alt release"
case "$R" in
    PASS:*)
        [ -n "$FOCUS_BEFORE" ] && [ -n "$FOCUS_AFTER" ] || { wn4_cleanup; echo "FAIL $ROW clause 2: no focused window on the inspect socket (before '$FOCUS_BEFORE', after '$FOCUS_AFTER')"; exit 1; }
        [ "$FOCUS_AFTER" != "$FOCUS_BEFORE" ] || { wn4_cleanup; echo "FAIL $ROW clause 2: Alt+Tab and release left the focus on $FOCUS_BEFORE (the switcher highlighted '${SW_SELECTED:-?}')"; exit 1; }
        if [ -n "$SW_SELECTED" ] && [ "$FOCUS_AFTER" != "$SW_SELECTED" ]; then
            wn4_cleanup; echo "FAIL $ROW clause 2: the switcher highlighted $SW_SELECTED but focus went to $FOCUS_AFTER"; exit 1
        fi
        FOCUS_NOTE="$FOCUS_NOTE${SW_SELECTED:+ (the highlighted one: $SW_SELECTED)}" ;;
esac
wn4_cleanup
case "$R" in
    PASS:*) cp -- "$DURING" "$EVIDENCE_DIR/wn4-switcher-renders.png"; echo "PASS $ROW switcher rendered (${R#PASS:}); $FOCUS_NOTE, evidence=$EVIDENCE_DIR/wn4-switcher-renders.png" ;;
    *) echo "FAIL $ROW ${R#FAIL:} (shots: $BEFORE $DURING)"; exit 1 ;;
esac
