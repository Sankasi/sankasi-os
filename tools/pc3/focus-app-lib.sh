# BL4277: bring an app's window to the keyboard focus the way a person does, with a click on it.
#
# A window that maps on its own is NOT focused (BL431: xdg-activation, BL3588): a check that launches an app and then sends keys, or expects the focused
# app to change, must click the window first. Source this file; it needs SCRIPT_DIR (this directory) and the inspect socket at SOCK_PATH.
#
#   pc3_wait_window  APP_ID_PART [SECONDS]   -> 0 when a window whose app id contains APP_ID_PART (lower case) is in the inspect report
#   pc3_focus_app    APP_ID_PART             -> clicks the window's centre when it is not the focused one; 0 when it is focused afterwards
#
# The inspect report is one JSON document the socket writes on connect; a window has app_id, focused and bounds {x, y, w, h}.
: "${SOCK_PATH:=${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock}"
_pc3_report() {
    timeout 12 python3 -I -c "
import socket, sys
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(10)
try:
    s.connect(sys.argv[1])
    d = b''
    while True:
        c = s.recv(65536)
        if not c: break
        d += c
    sys.stdout.buffer.write(d)
except Exception:
    sys.exit(1)
" "$SOCK_PATH" 2>/dev/null || true
}
# _pc3_window_of APP_ID_PART -> "FOCUSED X Y" (the window's centre) of the first window whose app id contains the part, or nothing
_pc3_window_of() {
    local report
    report=$(_pc3_report)
    [ -z "$report" ] && return 0
    python3 -I -c "
import json, sys
try:
    st = json.loads(sys.stdin.read())
except Exception:
    sys.exit(0)
part = sys.argv[1].lower()
for w in st.get('windows', []):
    if w.get('kind') == 'popup':
        continue
    if part in (w.get('app_id') or '').lower():
        b = w.get('bounds') or {}
        print(int(bool(w.get('focused'))), int(b.get('x', 0) + b.get('w', 0) / 2), int(b.get('y', 0) + b.get('h', 0) / 2))
        break
" "$1" <<< "$report" 2>/dev/null || true
}
pc3_wait_window() {
    local deadline=$((SECONDS + ${2:-10}))
    while [ "$SECONDS" -lt "$deadline" ]; do
        [ -n "$(_pc3_window_of "$1")" ] && return 0
        sleep 0.5
    done
    return 1
}
pc3_focus_app() {
    # BL4277: a window that maps on its own maps BEHIND the focused one and asks for attention (BL431; run-list 7: Terminal 1024 and Files 1025 both maximised at the
    # same rectangle, the press at the centre hit 1024, the top window, so a click never reached Files). A person switches with Alt+Tab (or the bar icon): so does this.
    local tries w f x y
    for tries in 1 2 3 4; do
        w=$(_pc3_window_of "$1")
        [ -z "$w" ] && return 1
        read -r f x y <<< "$w"
        [ "$f" = 1 ] && return 0
        python3 -I "${SCRIPT_DIR}/sk-click.py" seq down:alt tap:tab up:alt >/dev/null 2>&1 || true
        sleep 1.5
    done
    w=$(_pc3_window_of "$1")
    read -r f x y <<< "$w"
    [ "$f" = 1 ]
}
# pc3_windows_summary -> one line per window of the inspect report (id, app_id, title, focused, chrome, bounds), for the FAIL message of a check
pc3_windows_summary() {
    local report
    report=$(_pc3_report)
    [ -z "$report" ] && { echo "(no inspect report)"; return 0; }
    python3 -I -c "
import json, sys
try:
    st = json.loads(sys.stdin.read())
except Exception:
    print('(unreadable inspect report)'); sys.exit(0)
for w in st.get('windows', []):
    print('window', w.get('id'), repr(w.get('app_id')), repr(w.get('title')), 'focused' if w.get('focused') else '-', 'chrome' if w.get('chrome') else 'no-chrome', w.get('bounds'))
" <<< "$report" 2>/dev/null || true
}
