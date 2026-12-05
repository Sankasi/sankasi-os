#!/usr/bin/env bash
# TM8: the Preferences dialog is real. Real keys: Ctrl+Shift+P, type "preferences", Return opens it; Down selects
# Font size, Right makes it 14 px (the live config applies at once: `config applied: ... 14 px`); Down x2 and Right
# raise the line height to 1.05; a screenshot is taken with the dialog open; Return saves (`prefs saved`) and
# terminal.json then holds font_size 14 and line_height 1.05. The user's terminal.json is backed up and restored.
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
ROW="tm8-preferences"
test -f "${SCRIPT_DIR}/terminal-lib.sh" && . "${SCRIPT_DIR}/terminal-lib.sh"
CFG="$HOME/.config/sankasi/terminal.json"
mkdir -p "$(dirname "$CFG")"
[ -f "$CFG" ] && cp "$CFG" "$CFG.tm8bak"
restore() { if [ -f "$CFG.tm8bak" ]; then mv "$CFG.tm8bak" "$CFG"; else rm -f "$CFG"; fi; }
trap 'restore; tm_cleanup' EXIT
rm -f "$CFG"
tm_launch
tm_keys Ctrl+Shift+p
tm_wait_log "palette open" 5 || tm_fail "the palette did not open"
for k in p r e f e r e n c e s; do tm_keys "$k"; done
tm_keys Return
tm_wait_log "prefs open" 5 || tm_fail "the Preferences entry did not open a dialog"
tm_keys Down
tm_keys Right
tm_wait_log "config applied: .* 14 px" 5 || tm_fail "Right on Font size did not apply 14 px live"
tm_keys Down
tm_keys Right
tm_wait_log "line_height=1.05" 5 || tm_fail "Right on Line height did not apply 1.05 live"
S=$(tm_screenshot); [ -n "$S" ] || tm_fail "no screenshot of the open dialog"
tm_keys Return
tm_wait_log "prefs saved" 5 || tm_fail "Return did not save the preferences"
grep -q '"font_size":14' "$CFG" || tm_fail "terminal.json does not hold font_size 14: $(cat "$CFG" 2>&1 | head -c 200)"
grep -q '"line_height":1.05' "$CFG" || tm_fail "terminal.json does not hold line_height 1.05"
echo "PASS $ROW $S"
