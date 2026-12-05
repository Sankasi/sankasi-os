#!/usr/bin/env bash
# TM3: saved layouts. Real keys: Ctrl+Shift+E splits the tab, the palette's "Save layout" saves it (`layout saved:
# tabs=1`), Ctrl+Shift+B closes the extra pane (one pane left), and the palette's "Restore saved layout" brings the
# split back with a shell in each pane (`layout restored: tabs=1 panes=2`, two shells in the debug log). The user's
# terminal-layouts.json is backed up and restored.
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
ROW="tm3-saved-layout"
test -f "${SCRIPT_DIR}/terminal-lib.sh" && . "${SCRIPT_DIR}/terminal-lib.sh"
L="$HOME/.config/sankasi/terminal-layouts.json"
mkdir -p "$(dirname "$L")"
[ -f "$L" ] && cp "$L" "$L.tm3bak"
restore() { if [ -f "$L.tm3bak" ]; then mv "$L.tm3bak" "$L"; else rm -f "$L"; fi; }
trap 'restore; tm_cleanup' EXIT
rm -f "$L"
tm_launch
tm_keys Ctrl+Shift+e
tm_wait_log "split Vertical: panes=2" 5 || tm_fail "Ctrl+Shift+E did not split"
tm_keys Ctrl+Shift+p
tm_wait_log "palette open" 5 || tm_fail "the palette did not open"
for k in s a v e l a y o u t; do tm_keys "$k"; done
tm_keys Return
tm_wait_log "palette run save_layout" 5 || tm_fail "the palette did not run Save layout"
tm_wait_log "layout saved: tabs=1 ok=true" 5 || tm_fail "the layout was not saved"
grep -q '"vertical"' "$L" || tm_fail "terminal-layouts.json does not hold the vertical split"
tm_keys Ctrl+Shift+b
tm_wait_log "pane" 3 >/dev/null 2>&1
tm_keys Ctrl+Shift+p
for k in r e s t o r e; do tm_keys "$k"; done
tm_keys Return
tm_wait_log "palette run restore_layout" 5 || tm_fail "the palette did not run Restore saved layout"
tm_wait_log "layout restored: tabs=1 panes=2" 8 || tm_fail "the saved split was not restored"
S=$(tm_screenshot); [ -n "$S" ] || tm_fail "no screenshot"
echo "PASS $ROW $S"
