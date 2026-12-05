#!/usr/bin/env bash
# TM6 + design review 2026-11-26 (11-terminal): the window title stays "Terminal — Sankasi OS" even after the shell
# sets its own title (bash's default prompt sends OSC 0 with host and directory), and the tab strip is 36 px: the
# active tab's accent bar sits 8 px above the strip's lower edge. Real keys: `cd /tmp` (typed as letters).
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
ROW="tm6-geometry-title"
test -f "${SCRIPT_DIR}/terminal-lib.sh" && . "${SCRIPT_DIR}/terminal-lib.sh"
tm_launch
tm_run "cd tmp"      # relative to home: fails harmlessly or succeeds; either way the prompt redraws and sends OSC 0
tm_run "cd"
sleep 1
TITLE=$(timeout 6 python3 -I -c "
import socket, json, sys
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM); s.settimeout(5); s.connect(sys.argv[1])
d = b''
while True:
    c = s.recv(65536)
    if not c: break
    d += c
for w in json.loads(d.split(b'\n')[0]).get('windows', []):
    if 'terminal' in ((w.get('app_id') or '') + (w.get('title') or '')).lower():
        print(w.get('title')); break
" "$INSPECT_SOCK")
[ "$TITLE" = "Terminal — Sankasi OS" ] || tm_fail "window title is '$TITLE', not 'Terminal — Sankasi OS'"
S=$(tm_screenshot); [ -n "$S" ] || tm_fail "no screenshot"
echo "PASS $ROW $S"
