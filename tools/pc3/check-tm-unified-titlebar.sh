#!/usr/bin/env bash
# Unified title row (sankasi_titlebar_v1): the Terminal asks for it (`unified titlebar: inset=72` in the debug log), draws
# its tabs in the 28 px row right of the compositor's buttons, takes a press on an empty part of the row as armed (`title row press: armed`; the move starts only after >4 px of motion, `title row drag: window move`) and a double click as maximize/restore (`title row double click`). Evidence:
# a screenshot of the row. A press on the buttons zone must NOT be taken (no log line for it).
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
ROW="tm-unified-titlebar"
test -f "${SCRIPT_DIR}/terminal-lib.sh" && . "${SCRIPT_DIR}/terminal-lib.sh"
tm_launch
grep -q "unified titlebar: inset=72" "$TM_LOG" || tm_fail "the Terminal did not switch to the unified title row (no 'unified titlebar: inset=72')"
S=$(tm_screenshot); [ -n "$S" ] || tm_fail "no screenshot"
read -r WX WY WW < <(timeout 6 python3 -I -c "
import socket, json, sys
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM); s.settimeout(5); s.connect(sys.argv[1])
d = b''
while True:
    c = s.recv(65536)
    if not c: break
    d += c
for w in json.loads(d.split(b'\n')[0]).get('windows', []):
    if 'terminal' in ((w.get('app_id') or '') + (w.get('title') or '')).lower():
        b = w['bounds']; print(b['x'], b['y'], b['w']); break
" "$INSPECT_SOCK")
[ -n "$WX" ] || tm_fail "no Terminal window bounds in the inspect report"
CLICK() { python3 "${SCRIPT_DIR}/sk-click.py" "$@" >/dev/null 2>&1 || sudo -n python3 "${SCRIPT_DIR}/sk-click.py" "$@" >/dev/null 2>&1; }
# empty part of the row: right of the single tab (72 + 160 px) and well inside the window
EX=$(( WX + 72 + 160 + 200 )); EY=$(( WY + 14 ))
CLICK click "$EX" "$EY"
tm_wait_log "title row press: armed" 5 || tm_fail "a press on the empty title row was not taken (clicked $EX,$EY)"
grep -q "title row drag: window move" "$TM_LOG" && tm_fail "a plain click started a window move (it must wait for >4 px of motion)"
sleep 1
CLICK double-click "$EX" "$EY"
tm_wait_log "title row double click: maximized=" 5 || tm_fail "a double click on the empty row did not ask for maximize/restore"
# a drag from the empty row moves the window
python3 "${SCRIPT_DIR}/pc3-click.py" drag "$EX" "$EY" "$(( EX + 60 ))" "$(( EY + 40 ))" 600 >/dev/null 2>&1 || sudo -n python3 "${SCRIPT_DIR}/pc3-click.py" drag "$EX" "$EY" "$(( EX + 60 ))" "$(( EY + 40 ))" 600 >/dev/null 2>&1
tm_wait_log "title row drag: window move" 5 || tm_fail "dragging from the empty row did not start a window move"
echo "PASS $ROW $S"
