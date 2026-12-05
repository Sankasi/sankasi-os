#!/usr/bin/env bash
# TM2: the session rail. Real keys and a real click: Ctrl+Shift+R shows the rail expanded (`rail expanded width=200`),
# the screenshot shows it; a click on its "Local shell" row opens a second tab (`rail open "Local shell"`,
# `tab running ... title=bash`); two more Ctrl+Shift+R collapse it to 52 px and hide it again. The user's
# terminal.json (which remembers the rail) is backed up and restored.
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
ROW="tm2-session-rail"
test -f "${SCRIPT_DIR}/terminal-lib.sh" && . "${SCRIPT_DIR}/terminal-lib.sh"
CFG="$HOME/.config/sankasi/terminal.json"
mkdir -p "$(dirname "$CFG")"
[ -f "$CFG" ] && cp "$CFG" "$CFG.tm2bak"
restore() { if [ -f "$CFG.tm2bak" ]; then mv "$CFG.tm2bak" "$CFG"; else rm -f "$CFG"; fi; }
trap 'restore; tm_cleanup' EXIT
rm -f "$CFG"
tm_launch
tm_keys Ctrl+Shift+r
tm_wait_log "rail expanded width=200" 5 || tm_fail "Ctrl+Shift+R did not show the expanded rail"
S=$(tm_screenshot); [ -n "$S" ] || tm_fail "no screenshot of the rail"
# the Terminal window's top-left from the inspect report; the rail's first row ("Local shell") is 10 px header-less
# padding + a 30 px LOCAL header + half a 34 px row below the tab strip (36 px)
read -r WX WY < <(timeout 6 python3 -I -c "
import socket, json, sys
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM); s.settimeout(5); s.connect(sys.argv[1])
d = b''
while True:
    c = s.recv(65536)
    if not c: break
    d += c
for w in json.loads(d.split(b'\n')[0]).get('windows', []):
    if 'terminal' in ((w.get('app_id') or '') + (w.get('title') or '')).lower():
        b = w['bounds']; print(b['x'], b['y']); break
" "$INSPECT_SOCK")
[ -n "$WX" ] || tm_fail "no Terminal window bounds in the inspect report"
CX=$(( WX + 70 )); CY=$(( WY + 36 + 10 + 30 + 17 ))
python3 "${SCRIPT_DIR}/pc3-click.py" click "$CX" "$CY" >/dev/null 2>&1 || sudo -n python3 "${SCRIPT_DIR}/pc3-click.py" click "$CX" "$CY" >/dev/null 2>&1
tm_wait_log 'rail open "Local shell"' 5 || tm_fail "clicking the Local shell row opened nothing (clicked $CX,$CY, window at $WX,$WY)"
tm_wait_log "tab running" 5 || tm_fail "the rail entry did not open a tab"
tm_keys Ctrl+Shift+r
tm_wait_log "rail collapsed width=52" 5 || tm_fail "the second Ctrl+Shift+R did not collapse the rail to 52 px"
tm_keys Ctrl+Shift+r
tm_wait_log "rail hidden width=0" 5 || tm_fail "the third Ctrl+Shift+R did not hide the rail"
echo "PASS $ROW $S"
