#!/usr/bin/env bash
# TM5: shortcuts are remappable and checked. A terminal-keys.json remaps new_tab to Ctrl+Shift+J and tries a bad remap
# (Ctrl+Alt+T is the compositor's Terminal launcher, so it is not used here) (copy -> Ctrl+C, which belongs to the shell). Real keys: Ctrl+Shift+J opens a tab (`keymap Ctrl+Shift+J -> new_tab`,
# `action new_tab done: tabs=2`), the old Ctrl+Shift+T no longer does, and the bad remap is logged as rejected.
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
ROW="tm5-remap-shortcuts"
test -f "${SCRIPT_DIR}/terminal-lib.sh" && . "${SCRIPT_DIR}/terminal-lib.sh"
KEYS="$HOME/.config/sankasi/terminal-keys.json"
mkdir -p "$(dirname "$KEYS")"
[ -f "$KEYS" ] && cp "$KEYS" "$KEYS.tm5bak"
restore() { if [ -f "$KEYS.tm5bak" ]; then mv "$KEYS.tm5bak" "$KEYS"; else rm -f "$KEYS"; fi; }
trap 'restore; tm_cleanup' EXIT
echo '{"new_tab":"Ctrl+Shift+J","copy":"Ctrl+C"}' > "$KEYS"
tm_launch
tm_wait_log "keymap rejected: copy: Ctrl+C belongs to the shell" 5 || tm_fail "the Ctrl+C remap was not rejected"
tm_keys Ctrl+Shift+t   # the old key, now unbound
sleep 1
grep -q "action new_tab done" "$TM_LOG" && tm_fail "the old Ctrl+Shift+T still opened a tab after the remap"
tm_keys Ctrl+Shift+j
tm_wait_log "keymap Ctrl+Shift+J -> new_tab" 5 || tm_fail "Ctrl+Shift+J did not resolve to new_tab"
tm_wait_log "action new_tab done: tabs=2" 5 || tm_fail "Ctrl+Shift+J did not open a second tab"
S=$(tm_screenshot); [ -n "$S" ] || tm_fail "no screenshot"
echo "PASS $ROW $S"
