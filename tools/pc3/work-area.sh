#!/usr/bin/env bash
# Work area of the primary output as the compositor reports it, for window-geometry checks.
# Sets WORK_Y (top bar height + 28 px title bar), WORK_H (output height - WORK_Y), OUT_W.
# the test machine 25 Nov: checks hard-coded a 32 px bar (y=60, h=1020) while the native bar is 28 px (y=56, h=1024).
_wa=$(python3 - "${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock" <<'PY'
import json, socket, sys
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.connect(sys.argv[1])
d = b''
while True:
    c = s.recv(65536)
    if not c:
        break
    d += c
j = json.loads(d.split(b'\n')[0])
bar = max([b['bounds']['h'] for b in j.get('bands', []) if b.get('kind') == 'TopBar'] or [0])
out = j.get('output', {})
y = bar + 28
print(y, out.get('logical_h', out.get('h', 1080)) - y, out.get('logical_w', out.get('w', 1920)))
PY
)
read -r WORK_Y WORK_H OUT_W <<< "${_wa:-60 1020 1920}"
export WORK_Y WORK_H OUT_W
