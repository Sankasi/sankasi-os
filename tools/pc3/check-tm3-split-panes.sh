#!/usr/bin/env bash
# TM3: split panes with a real shell each. Real keys: Ctrl+Shift+E splits (vertical), Ctrl+Shift+N moves focus to
# the new pane, Ctrl+Shift+Right moves the divider (Ctrl+Shift+Alt+Left/Right are the compositor's workspace keys), `exit` typed there closes only that pane (the original
# shell keeps running). Debug log lines: `split Vertical: panes=2`, `pane focus 1`, `pane resize: weights=`,
# `key N -> extra pane`, `pane shell exited: pane 1 closed, panes=1`. Evidence: a screenshot of the two panes.
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
ROW="tm3-split-panes"
test -f "${SCRIPT_DIR}/terminal-lib.sh" && . "${SCRIPT_DIR}/terminal-lib.sh"
tm_launch
tm_keys Ctrl+Shift+e
tm_wait_log "split Vertical: panes=2" 5 || tm_fail "Ctrl+Shift+E did not split the tab into two panes"
tm_keys Ctrl+Shift+n
tm_wait_log "pane focus 1" 5 || tm_fail "Ctrl+Shift+N did not focus the new pane"
tm_run "echo hi"
tm_wait_log "-> extra pane" 5 || tm_fail "typed keys did not go to the new pane's shell"
tm_keys Ctrl+Shift+Right
tm_wait_log "pane resize: weights=" 5 || tm_fail "Ctrl+Shift+Right did not resize the panes"
S=$(tm_screenshot); [ -n "$S" ] || tm_fail "no screenshot of the two panes"
tm_run "exit"
tm_wait_log "pane shell exited: pane 1 closed, panes=1" 8 || tm_fail "exit in the new pane did not close just that pane"
kill -0 "$TM_PID" 2>/dev/null || tm_fail "the whole terminal closed with the pane's shell"
echo "PASS $ROW $S"
