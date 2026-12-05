# Shared helpers for the App Store the test machine checks (AS1, AS2, AS5): start the Store, find its window, calibrate pointer coordinates
# against the Store's own click log, click at Store-surface coordinates, read store.log. Source after pc3-input-lock.sh.
#   store_start          -> STORE_PID, OX, OY (screen = surface + OX/OY); 0 on success, else 1 with STORE_ERR set
#   store_click SX SY    real pointer click at surface coordinates
#   store_type WORD      types lower-case letters (and a space) with the uinput keyboard
#   slog_wait PATTERN [SECONDS]  -> the last store.log line matching the extended regex, once it appears
#   slog_after_mark / slog_mark  restrict slog_wait to lines written after the mark
STORE_LOG="$HOME/.local/state/sankasi/store.log"
STORE_PID=""
STORE_ERR=""
_STORE_MARK=0
store_cleanup() { [ -n "$STORE_PID" ] && kill "$STORE_PID" 2>/dev/null; pkill -x sankasi-store 2>/dev/null; true; }

_store_bounds() {
    python3 -I -c "
import json, os, socket
p = compositor_sock()
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM); s.settimeout(5); s.connect(p)
d = b''
while True:
    c = s.recv(65536)
    if not c: break
    d += c
for w in json.loads(d).get('windows', []):
    if w.get('kind') != 'popup' and 'sankasi-store' in (w.get('app_id') or ''):
        b = w['bounds']; print(b['x'], b['y'], b['w'], b['h']); break
" 2>/dev/null
}

store_start() {
    pkill -x sankasi-store 2>/dev/null; sleep 0.7
    command -v sankasi-store >/dev/null || { STORE_ERR="sankasi-store is not installed"; return 1; }
    WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}" setsid sankasi-store </dev/null >/tmp/store-check.out 2>&1 &
    STORE_PID=$!
    local i b
    for i in $(seq 1 60); do
        b=$(_store_bounds); [ -n "$b" ] && break; sleep 0.5
    done
    [ -n "$b" ] || { STORE_ERR="the Store opened no window within 30 s (stderr: $(tail -3 /tmp/store-check.out | tr '\n' ' '))"; return 1; }
    read -r WX WY WW WH <<< "$b"
    # wait for the catalogue line, then calibrate with a click in the blank lower-right corner
    for i in $(seq 1 60); do grep -a -q "catalog: " "$STORE_LOG" 2>/dev/null && break; sleep 0.5; done
    local cx=$((WX + WW - 40)) cy=$((WY + WH - 80)) clk
    python3 -I "$SCRIPT_DIR/pc3-click.py" click "$cx" "$cy" || { STORE_ERR="sk-click failed for the calibration click"; return 1; }
    sleep 1
    clk=$(grep -a ' click at (' "$STORE_LOG" | tail -1)
    [ -n "$clk" ] || { STORE_ERR="the Store never received the calibration click (log: $(tail -3 "$STORE_LOG" | tr '\n' ' '))"; return 1; }
    local px py
    px=$(printf '%s' "$clk" | sed -n 's/.*click at (\([0-9-]*\), \([0-9-]*\)).*/\1/p')
    py=$(printf '%s' "$clk" | sed -n 's/.*click at (\([0-9-]*\), \([0-9-]*\)).*/\2/p')
    OX=$((cx - px)); OY=$((cy - py))
    return 0
}

store_click() { python3 -I "$SCRIPT_DIR/pc3-click.py" click $((OX + $1)) $((OY + $2)); sleep "${3:-1.5}"; }

store_type() { # lower-case word; the uinput keyboard types it into the Store's search box
    local steps=() c
    for c in $(printf '%s' "$1" | sed 's/./& /g'); do steps+=("tap:$c"); done
    python3 -I "$SCRIPT_DIR/sk-click.py" seq "${steps[@]}" wait:600
}

slog_mark() { _STORE_MARK=$(wc -l < "$STORE_LOG" 2>/dev/null || echo 0); }
slog_wait() { # PATTERN [SECONDS] -> last matching line after the mark
    local i n=$(( ${2:-10} * 4 )) l
    for i in $(seq 1 "$n"); do
        l=$(tail -n +"$((_STORE_MARK + 1))" "$STORE_LOG" 2>/dev/null | grep -a -E "$1" | tail -1)
        [ -n "$l" ] && { printf '%s\n' "$l"; return 0; }
        sleep 0.25
    done
    return 1
}
