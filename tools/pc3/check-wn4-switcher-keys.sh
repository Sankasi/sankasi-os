#!/usr/bin/env bash
# WN4: Alt+Tab keyboard behaviour, asserted from the compositor inspect socket's focus (and, when the owner's test-input flag
# /etc/sankasi/test-input exists, the switcher's own state from desk-state.json: its order and highlighted index).
#
# Three apps are started one after another and each is waited for until it has focus, so the most-recently-used order is
# C, B, A (C focused). Keys are sent with `sk-click.py seq`, which keeps Alt held across Tab presses on one uinput keyboard
# (sk-press releases everything straight after a chord and cannot hold Alt). While Alt is held a background sequence waits
# 2.5 s; the check reads focus (must NOT have changed: nothing switches until the release) and the switcher state.
#   1. Alt+Tab, release        -> focus B (the window used before C); the switcher is MRU order [C, B, A], index 1.
#   2. Alt+Tab+Tab, release    -> focus A (two back in the MRU order [B, C, A]); index 2.
#   3. Shift+Alt+Tab, release  -> focus C (reverse starts at the LEAST recently used, order [A, B, C]); index 2.
#   4. Alt+Tab, Esc, release   -> switcher closes at Esc, focus stays C, and releasing Alt switches nothing.
#   5. Alt+Tab+Tab, Shift+Tab, release -> index 2 then 1: focus lands on the second window of the MRU order [C, A, B] = A.
# Coordinator runs this on the test machine; never run it yourself.
#
# Outputs exactly: PASS WN4-keys <summary> or FAIL WN4-keys <reason>

set -uo pipefail
ROW="WN4-keys"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
CLICK="${SCRIPT_DIR}/sk-click.py"
RT="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
SOCK="$RT/sankasi/compositor.sock"
DESK="$RT/sankasi"
PIDS=""
trap 'for p in $PIDS; do kill "$p" 2>/dev/null; done; true' EXIT
fail() { echo "FAIL $ROW $1"; exit 1; }

[ -n "${WAYLAND_DISPLAY:-}" ] || fail "WAYLAND_DISPLAY not set"
[ -S "$SOCK" ] || fail "inspect socket not found at $SOCK"
[ -x "$CLICK" ] || fail "sk-click.py not found"

# three different installed apps, by the word their app_id contains
APPS=()
for pair in "sankasi-files:files" "sankasi-terminal:terminal" "sankasi-system-monitor:monitor" "sankasi-text:text" "sankasi-settings:settings"; do
    bin=${pair%%:*}
    command -v "$bin" >/dev/null && APPS+=("$pair")
    [ "${#APPS[@]}" -eq 3 ] && break
done
[ "${#APPS[@]}" -eq 3 ] || fail "need three installed apps (found ${#APPS[@]}: ${APPS[*]})"
NA=${APPS[0]#*:}; NB=${APPS[1]#*:}; NC=${APPS[2]#*:}   # launch order A, B, C

focused() { # -> the focused window's app_id (lower case) or none
    python3 -I -c "
import socket, json, os
p = compositor_sock()
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM); s.settimeout(5); s.connect(p)
d = b''
while True:
    c = s.recv(65536)
    if not c: break
    d += c
for w in json.loads(d).get('windows', []):
    if w.get('kind') != 'popup' and w.get('focused'):
        print((w.get('app_id') or '').lower()); break
else:
    print('none')
" 2>/dev/null
}
is_focused() { focused | grep "$1" >/dev/null; }
wait_focus() { # word -> 0 when that app has focus within 10 s
    local i
    for i in $(seq 1 40); do is_focused "$1" && return 0; sleep 0.25; done
    return 1
}
# switcher_state -> "order|index" of desk-state.json (app ids, lower case), "closed", or "n/a" without the test-input flag
switcher_state() {
    [ -e /etc/sankasi/test-input ] || { echo "n/a"; return; }
    local before after i
    before=$(python3 -I -c "import json,sys; print(json.load(open(sys.argv[1])).get('seq', 0))" "$DESK/desk-state.json" 2>/dev/null || echo 0)
    : > "$DESK/desk-state.request"
    for i in $(seq 1 20); do
        after=$(python3 -I -c "import json,sys; print(json.load(open(sys.argv[1])).get('seq', 0))" "$DESK/desk-state.json" 2>/dev/null || echo 0)
        [ "$after" != "$before" ] && break
        sleep 0.15
    done
    python3 -I -c "
import json, sys
d = json.load(open(sys.argv[1])); s = d.get('switcher')
print('closed' if not s else ','.join(a.lower() for a in s['order']) + '|' + str(s['index']))
" "$DESK/desk-state.json" 2>/dev/null || echo "n/a"
}
# hold SEQ... : run a key sequence in the background (device start-up 2.5 s, Alt down at about 2.7 s, held ~2.5 s), return its pid
hold() { python3 -I "$CLICK" seq "$@" & SEQ_PID=$!; }
mid_check() { # expected focus word, expected state regex ("" = skip): taken while Alt is held
    sleep 3.7
    is_focused "$1" || fail "$STEP: focus changed while Alt was still held (now $(focused), wanted to stay on $1)"
    SW=$(switcher_state)
    if [ -n "$2" ] && [ "$SW" != "n/a" ]; then
        echo "$SW" | grep -E "$2" >/dev/null || fail "$STEP: the switcher showed '$SW', wanted /$2/"
    fi
}
finish() { wait "$SEQ_PID" 2>/dev/null; }

# ---- the switcher lists every window: close what earlier checks left open (Super+Q closes the focused window), so the only
# windows are this check's own three
win_count() {
    python3 -I -c "
import socket, json, os
p = compositor_sock()
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM); s.settimeout(5); s.connect(p)
d = b''
while True:
    c = s.recv(65536)
    if not c: break
    d += c
print(len([w for w in json.loads(d).get('windows', []) if w.get('kind') != 'popup' and w.get('app_id')]))
" 2>/dev/null
}
for round in 1 2 3; do
    N=$(win_count); [ "${N:-0}" -gt 0 ] || break
    steps=(down:super); for _ in $(seq 1 "$N"); do steps+=(tap:q wait:800); done; steps+=(up:super)
    python3 -I "$CLICK" seq "${steps[@]}"
    sleep 1.5
done
[ "$(win_count)" = 0 ] || fail "could not close the windows left open before this check ($(win_count) remain)"

# ---- start the three apps, each focused before the next starts: MRU = C, B, A
i=0
for pair in "${APPS[@]}"; do
    bin=${pair%%:*}; word=${pair#*:}
    "$bin" >/dev/null 2>&1 &
    PIDS="$PIDS $!"
    wait_focus "$word" || fail "$bin did not get focus within 10 s (focused: $(focused))"
    sleep 1
done
is_focused "$NC" || fail "expected $NC to be focused after starting it (focused: $(focused))"

# ---- 1. Alt+Tab, release -> B
STEP="1 (Alt+Tab, release)"
hold down:alt tap:tab wait:2500 up:alt
mid_check "$NC" "^.*${NC}.*,.*${NB}.*,.*${NA}.*\\|1\$"
finish
wait_focus "$NB" || fail "$STEP: releasing Alt did not switch to $NB (focused: $(focused))"
R1="Alt+Tab -> $NB"

# ---- 2. Alt+Tab+Tab, release -> A   (MRU now B, C, A)
STEP="2 (Alt+Tab+Tab, release)"
hold down:alt tap:tab tap:tab wait:2500 up:alt
mid_check "$NB" "^.*${NB}.*,.*${NC}.*,.*${NA}.*\\|2\$"
finish
wait_focus "$NA" || fail "$STEP: releasing Alt did not switch to $NA, two back in MRU order (focused: $(focused))"
R2="Alt+Tab+Tab -> $NA"

# ---- 3. Shift+Alt+Tab, release -> C   (MRU now A, B, C: the last is the least recently used)
STEP="3 (Shift+Alt+Tab, release)"
hold down:alt down:shift tap:tab wait:2500 up:shift up:alt
mid_check "$NA" "^.*${NA}.*,.*${NB}.*,.*${NC}.*\\|2\$"
finish
wait_focus "$NC" || fail "$STEP: reverse did not land on the least recently used window $NC (focused: $(focused))"
R3="Shift+Alt+Tab -> $NC"

# ---- 4. Alt+Tab, Esc, release: nothing switches   (MRU now C, A, B)
STEP="4 (Alt+Tab, Esc)"
hold down:alt tap:tab wait:2500 tap:esc wait:1500 up:alt
mid_check "$NC" "\\|1\$"
sleep 1.8
CLOSED=$(switcher_state)
[ "$CLOSED" = "n/a" ] || [ "$CLOSED" = closed ] || fail "$STEP: the switcher is still '$CLOSED' after Esc"
is_focused "$NC" || fail "$STEP: Esc changed focus to $(focused)"
finish
sleep 1
is_focused "$NC" || fail "$STEP: releasing Alt after Esc switched focus to $(focused); Esc must cancel"
R4="Esc cancelled, focus stayed on $NC"

# ---- 5. Alt+Tab+Tab, Shift+Tab, release -> second of the MRU order C, A, B = A
STEP="5 (Alt+Tab+Tab, Shift+Tab, release)"
hold down:alt tap:tab tap:tab down:shift tap:tab up:shift wait:2500 up:alt
mid_check "$NC" "^.*${NC}.*,.*${NA}.*,.*${NB}.*\\|1\$"
finish
wait_focus "$NA" || fail "$STEP: Tab, Tab, Shift+Tab should land on the second window $NA (focused: $(focused))"
R5="Tab,Tab,Shift+Tab -> $NA"

echo "PASS $ROW $R1; $R2; $R3; $R4; $R5 (focus from the inspect socket$( [ -e /etc/sankasi/test-input ] && echo ', switcher order and index from desk-state.json'))"
exit 0
