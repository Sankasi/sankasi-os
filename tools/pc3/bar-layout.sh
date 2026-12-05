# Shared by top-bar checks (25 Nov). Source after SOCK_PATH/XDG_RUNTIME_DIR are known.
# bx KIND [APP]      -> centre x of the bar element KIND (for appicon, the one whose app id contains APP, e.g.
#                       `bx appicon files`), from the layout the bar itself writes
#                       ($XDG_RUNTIME_DIR/sankasi/top-bar-layout.json); exits the check with FAIL if missing.
# bar_popup_ns       -> namespaces of open bar popups (one per line) from the compositor inspect socket.
# Hard-coded x positions went stale when the bar layout changed: TB7 clicked Wi-Fi for the bell and gaps for
# volume/Wi-Fi, and a pixel fallback "passed" on any change.
BAR_LAYOUT_FILE="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/top-bar-layout.json"
bx() {
    python3 -I -c "
import json, sys
want = sys.argv[3].lower() if len(sys.argv) > 3 else ''
for e in json.load(open(sys.argv[1])):
    if e['kind'] == sys.argv[2] and want in e.get('app', '').lower():
        print(int(e['x'] + e['w'] / 2)); break
else:
    sys.exit(1)
" "$BAR_LAYOUT_FILE" "$1" "${2:-}" || { echo "FAIL ${ROW:-TB} bar layout has no '$1${2:+ ($2)}' element ($BAR_LAYOUT_FILE)"; exit 1; }
}
# bx_left KIND [APP] -> left edge x of the element (the popover anchors there)
bx_left() {
    python3 -I -c "
import json, sys
want = sys.argv[3].lower() if len(sys.argv) > 3 else ''
for e in json.load(open(sys.argv[1])):
    if e['kind'] == sys.argv[2] and want in e.get('app', '').lower():
        print(int(e['x'])); break
else:
    sys.exit(1)
" "$BAR_LAYOUT_FILE" "$1" "${2:-}" || { echo "FAIL ${ROW:-TB} bar layout has no '$1' element ($BAR_LAYOUT_FILE)"; exit 1; }
}
# The bar is 28 px tall: the vertical centre of every bar element (bx gives only x).
BAR_CENTRE_Y=14
bar_popup_ns() {
    python3 -I -c "
import socket, json, os
p = compositor_sock()
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM); s.settimeout(5); s.connect(p)
d = b''
while True:
    c = s.recv(65536)
    if not c: break
    d += c
for b in json.loads(d).get('bands', []):
    ns = b.get('namespace', '')
    if ns.startswith('sankasi-') and ns != 'sankasi-top-bar':
        print(ns)
" 2>/dev/null
}
# bands_diag -> every band namespace on the inspect socket (the top bar too), or the error reading it, for FAIL messages
# (bar_popup_ns hides errors and the top bar, so "bands: " empty could mean no popup OR an unreadable socket).
bands_diag() {
    python3 -I -c "
import socket, json, os
p = compositor_sock()
try:
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM); s.settimeout(5); s.connect(p)
    d = b''
    while True:
        c = s.recv(65536)
        if not c: break
        d += c
    print('socket ok, namespaces: ' + ','.join(b.get('namespace', '?') for b in json.loads(d).get('bands', [])))
except Exception as e:
    print('inspect socket error (%s): %r' % (p, e))
" 2>&1
}
