#!/usr/bin/env bash
# WN3: move, resize and snap/tile, all read back from the compositor inspect socket.
#
# Starts an app with no tab strip in its title bar (system monitor, text editor or Files: a Terminal's title bar is its tab strip,
# and a press on a tab selects the tab instead of dragging the window; the test machine 26 Nov showed no move for that reason) (an app this check owns; windows open maximized, so Super+Down restores it first) and then:
#   1. MOVE    drag the title bar (press, move in steps, release via `sk-click.py drag`): the window's x/y move by the drag,
#              its size does not change.
#   2. RESIZE  drag the bottom-right corner inwards: width and height shrink by the drag, x/y do not change.
#   3. EDGE    drag the title bar to the left edge, the right edge and the top edge of the work area: left half, right half
#              and maximized; the rectangles are halves of the work area BELOW the bar (y = bar bottom + 28 px title bar).
#   4. KEYS    Super+Left, Super+Right: the same halves; Super+Up: maximized (each from a restored window, Super+Down).
# The pointer is positioned in output pixels (the uinput pad covers the whole output), so a scaled output works too.
# A screenshot (grim, 10 s limit) is taken at the left snap and at the end.
# Coordinator runs this on the test machine; never run it yourself.
#
# Outputs exactly: PASS WN3 <summary> or FAIL WN3 <reason>

set -uo pipefail
ROW="WN3"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
CLICK="${SCRIPT_DIR}/sk-click.py"
SK_PRESS="/usr/local/bin/sk-press"
SHOTS="$HOME/Pictures/Screenshots"
mkdir -p "$SHOTS"
TERM_PID=""
trap '[ -n "$TERM_PID" ] && kill "$TERM_PID" 2>/dev/null; true' EXIT
fail() { echo "FAIL $ROW $1"; exit 1; }

[ -n "${WAYLAND_DISPLAY:-}" ] || fail "WAYLAND_DISPLAY not set"
[ -x "$SK_PRESS" ] || fail "sk-press not found at $SK_PRESS"
APP_BIN=""; APP_WORD=""
for pair in "sankasi-system-monitor:monitor" "sankasi-text:text" "sankasi-files:files"; do
    command -v "${pair%%:*}" >/dev/null && { APP_BIN=${pair%%:*}; APP_WORD=${pair#*:}; break; }
done
[ -n "$APP_BIN" ] || fail "no app without a tab strip installed (sankasi-system-monitor, sankasi-text, sankasi-files)"

# state -> "ow oh bar_bottom wx wy ww wh  x y w h" (output, bar bottom, work area, then the terminal window's bounds) or nothing
state() {
    python3 -I -c "
import socket, json, os
p = compositor_sock()
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM); s.settimeout(5); s.connect(p)
d = b''
while True:
    c = s.recv(65536)
    if not c: break
    d += c
r = json.loads(d)
import sys
from runtime_dir import compositor_sock # BL4451
o = r.get('output') or {}
uni = {}
mx = {}
try:
    dp = os.path.join(os.path.dirname(p), 'desk-state.json')
    open(os.path.join(os.path.dirname(p), 'desk-state.request'), 'w').close()
    import time; time.sleep(0.6)
    for dw in json.load(open(dp)).get('windows', []):
        uni[dw.get('id')] = bool(dw.get('unified'))
        mx[dw.get('id')] = bool(dw.get('maximized'))
except Exception:
    pass
ow = o.get('logical_w') or o.get('w'); oh = o.get('logical_h') or o.get('h')
bar = [b for b in r.get('bands', []) if b.get('kind') == 'TopBar']
bb = (bar[0]['bounds']['y'] + bar[0]['bounds']['h']) if bar else 28
wa = o.get('work_area') or {'x': 0, 'y': 0, 'w': ow, 'h': oh}
ws = [w for w in r.get('windows', []) if w.get('kind') != 'popup' and sys.argv[1] in (w.get('app_id') or '').lower() and not w.get('minimized')]
ws.sort(key=lambda w: not w.get('focused'))  # the one under test has the keys; leftovers of other runs do not
for w in ws[:1]:
    if True:
        b = w['bounds']
        print(ow, oh, bb, wa['x'], wa['y'], wa['w'], wa['h'], b['x'], b['y'], b['w'], b['h'], 14 if uni.get(w['id']) else -14, 1 if mx.get(w['id']) else 0); break
" "$APP_WORD" 2>/dev/null
}
refresh() {
    local i
    for i in $(seq 1 20); do
        S=$(state)
        [ -n "$S" ] && { read -r OW OH BAR WAX WAY WAW WAH X Y W H TOFF MAXF <<< "$S"; return 0; }
        sleep 0.4
    done
    return 1
}
settle() { sleep 1.2; refresh || fail "the $APP_WORD window is not on the inspect socket"; }
near() { local d=$(( $1 - $2 )); [ "${d#-}" -le "${3:-3}" ]; }   # |a-b| <= tol
drag() { # logical x1 y1 x2 y2
    python3 -I "$CLICK" drag "$(( $1 * 1920 / OW ))" "$(( $2 * 1080 / OH ))" "$(( $3 * 1920 / OW ))" "$(( $4 * 1080 / OH ))" 500 || fail "sk-click drag failed"
}
shot() { timeout 10 grim "$SHOTS/wn3-$1-$(date +%s).png" 2>/dev/null; ls -t "$SHOTS"/wn3-$1-*.png 2>/dev/null | sed -n 1p; }
key() { "$SK_PRESS" "$1" 2>/dev/null; sleep 1.2; }
restore() { key Super_L+Down; refresh || fail "window lost"; }
is_max() { [ "$W" -ge "$OW" ] || [ "${MAXF:-0}" = 1 ]; }
half_l() { near "$X" 0 1 && near "$W" $(( OW / 2 )) 1 && near "$Y" $(( BAR + (TOFF > 0 ? 0 : 28) )) 2 && near "$H" $(( OH - Y )) 2; }
half_r() { near "$X" $(( OW / 2 )) 1 && near "$W" $(( OW - OW / 2 )) 1 && near "$Y" $(( BAR + (TOFF > 0 ? 0 : 28) )) 2 && near "$H" $(( OH - Y )) 2; }
full()   { near "$W" "$OW" 1 && near "$Y" $(( BAR + (TOFF > 0 ? 0 : 28) )) 2 && near "$H" $(( OH - Y )) 2; }
show()   { echo "x=$X y=$Y ${W}x${H}"; }

"$SK_PRESS" escape 2>/dev/null || true
"$APP_BIN" >/dev/null 2>&1 &
TERM_PID=$!
refresh || fail "no $APP_WORD window within 8 s"
sleep 2
refresh
for _i in $(seq 1 12); do   # wait until the new window has stopped changing (open animation, first configure)
    P="$X $Y $W $H"; sleep 1; refresh; [ "$P" = "$X $Y $W $H" ] && [ "$X" -gt 0 -o "$W" -ge "$OW" ] && break
done
if is_max; then restore; is_max && fail "Super+Down did not restore the maximized window ($(show))"; fi
[ "$W" -gt 300 ] && [ "$H" -gt 200 ] || fail "restored window is too small to test ($(show))"

# ---- 1. move
X0=$X; Y0=$Y; W0=$W; H0=$H
DX=120; DY=80
[ $(( Y0 + DY )) -gt $(( BAR + 60 )) ] || DY=$(( BAR + 60 - Y0 ))
SX=$(( X0 + W0 / 2 )); [ "$TOFF" -gt 0 ] && SX=$(( X0 + 76 )); SY=$(( Y0 + TOFF ))   # the title bar is the 28 px above the content (chrome), or the first 28 px of a unified window
drag "$SX" "$SY" $(( SX + DX )) $(( SY + DY ))
settle
compositor_log_tail() { grep -a "titlebar drag begin\|titlebar button pressed\|window tab\|tab strip" "${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.log" "$HOME/.local/state/sankasi/compositor.log" 2>/dev/null | tail -3 | tr '\n' ' '; }
near "$X" $(( X0 + DX )) 4 && near "$Y" $(( Y0 + DY )) 4 || fail "move (compositor log: $(compositor_log_tail)): dragged the title bar by ($DX,$DY) from ($X0,$Y0) but the window is at $(show)"
near "$W" "$W0" 1 && near "$H" "$H0" 1 || fail "move: the size changed while moving ($(show), was ${W0}x${H0})"
MOVED="moved ($X0,$Y0)->($X,$Y)"

# ---- 2. resize from the bottom-right corner
X1=$X; Y1=$Y; W1=$W; H1=$H
RDX=-120; RDY=-80
RESIZED=""
for off in -2 2 0; do
    drag $(( X1 + W1 + off )) $(( Y1 + H1 + off )) $(( X1 + W1 + off + RDX )) $(( Y1 + H1 + off + RDY ))
    settle
    if near "$W" $(( W1 + RDX )) 5 && near "$H" $(( H1 + RDY )) 5; then RESIZED="resized ${W1}x${H1}->${W}x${H}"; break; fi
done
[ -n "$RESIZED" ] || fail "resize: dragging the bottom-right corner by ($RDX,$RDY) left the window at $(show) (was ${W1}x${H1})"
near "$X" "$X1" 2 && near "$Y" "$Y1" 2 || fail "resize: the top-left corner moved ($(show), was $X1,$Y1)"

# ---- 3. drag to the edges
TX=$(( X + W / 2 )); [ "$TOFF" -gt 0 ] && TX=$(( X + 76 )); TY=$(( Y + TOFF ))
drag "$TX" "$TY" $(( WAX + 1 )) $(( TY + 200 ))
settle
half_l || fail "edge: dragging to the left edge did not give the left half ($(show); want x=0 ${W}x${H} -> $((OW / 2)) wide, y=$((BAR + 28)))"
SHOT_L=$(shot left)
# what the compositor says is on screen at the moment of the shot (a stray rectangle in it: 26 Nov, a blank white 240x316 area right of
# the left half): every window and popup with its bounds, kept beside the screenshot as evidence
dump_inspect() {
    python3 -I -c "
import socket, json, os, sys
p = compositor_sock()
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM); s.settimeout(5); s.connect(p)
d = b''
while True:
    c = s.recv(65536)
    if not c: break
    d += c
r = json.loads(d.split(b'\\n')[0])
for w in r.get('windows', []):
    b = w.get('bounds', {})
    print(w.get('kind', 'window'), (w.get('app_id') or ''), repr((w.get('title') or '')), b.get('x'), b.get('y'), b.get('w'), b.get('h'), 'min' if w.get('minimized') else '')
" > "${SHOT_L%.png}.windows.txt" 2>/dev/null
}
dump_inspect
restore
TX=$(( X + W / 2 )); [ "$TOFF" -gt 0 ] && TX=$(( X + 76 )); TY=$(( Y + TOFF ))
drag "$TX" "$TY" $(( WAX + WAW - 2 )) $(( TY + 200 ))
settle
half_r || fail "edge: dragging to the right edge did not give the right half ($(show))"
restore
TX=$(( X + W / 2 )); [ "$TOFF" -gt 0 ] && TX=$(( X + 76 )); TY=$(( Y + TOFF ))
drag "$TX" "$TY" "$TX" $(( WAY + 1 ))
settle
full || fail "edge: dragging to the top edge did not maximize ($(show))"

# ---- 4. keys
restore; key Super_L+Left;  refresh; half_l || fail "Super+Left did not give the left half ($(show))"
restore; key Super_L+Right; refresh; half_r || fail "Super+Right did not give the right half ($(show))"
restore; key Super_L+Up;    refresh; full   || fail "Super+Up did not maximize ($(show))"
SHOT_END=$(shot end)
[ -s "$SHOT_L" ] && [ -s "$SHOT_END" ] || fail "no screenshot was written"

echo "PASS $ROW $MOVED; $RESIZED; left/right/top edge drags and Super+Left/Right/Up gave the left half, right half and maximized below the bar (y=$((BAR + 28))) ($SHOT_L, $SHOT_END)"
exit 0
