#!/usr/bin/env bash
# TM4/TM5: Ctrl+Shift+P opens the command palette; typing "split" and Return runs "Split pane horizontally"
# (the active tab then has two panes). Real keys; the debug log records `palette open`, the query with its match
# count, and `palette run split_horizontal`; the screenshot shows the palette card.
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
ROW="tm4-command-palette"
test -f "${SCRIPT_DIR}/terminal-lib.sh" && . "${SCRIPT_DIR}/terminal-lib.sh"
tm_launch
tm_keys Ctrl+Shift+p
tm_wait_log "palette open" 5 || tm_fail "Ctrl+Shift+P did not open the palette (no 'palette open' in $TM_LOG)"
for k in s p l i t; do tm_keys "$k"; done
tm_wait_log 'palette query "split" matches=2' 5 || tm_fail "typing 'split' did not filter to the 2 split commands"
S=$(tm_screenshot); [ -n "$S" ] || tm_fail "no screenshot of the open palette"
tm_keys Return
tm_wait_log "palette run split_horizontal" 5 || tm_fail "Return did not run split_horizontal"
sleep 1
# running it must have changed the layout: a second pane exists (the grid resized or a split was logged)
tm_wait_log "action split_horizontal done: tabs=1 panes=2" 5 || tm_fail "running the palette action did not leave the tab with two panes"
echo "PASS $ROW $S"
