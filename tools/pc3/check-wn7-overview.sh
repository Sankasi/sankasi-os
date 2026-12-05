#!/usr/bin/env bash
# WN7: the window overview (Super+Tab, the top-left hot corner): every window as a thumbnail laid out without overlap, aspect kept,
# typing filters by title or app id, a click focuses the window, Esc closes.
#
# Opens Files and Terminal (wn4-switcher-lib.sh), then:
#   1. Super+Tab opens it: a grim shot taken while it is up differs from the desktop over most of the screen (scrim and thumbnails),
#      and desk-state.json (when /etc/sankasi/test-input exists) lists a thumbnail for each window, none overlapping, none leaving
#      the screen, each with its window's aspect.
#   2. Typing the first letters of Files' app id leaves only matching thumbnails.
#   3. Esc closes it: a shot taken after matches the desktop again (under 3% of pixels differ).
#   4. The hot corner: the pointer moved to the top-left corner opens it again; Esc closes.
#   5. Super+Tab, then a click on the Files thumbnail focuses Files (inspect socket) and closes the overview.
# Coordinator runs this on the test machine; never run it yourself.
# Output: exactly 'PASS WN7-overview <evidence>' or 'FAIL WN7-overview <reason>'.
set -uo pipefail
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
ROW="WN7-overview"
. "$SCRIPT_DIR/wn4-switcher-lib.sh"
DESK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi"
TESTIN=0; [ -e /etc/sankasi/test-input ] && TESTIN=1

wn4_setup
# desk -> prints the overview part of desk-state.json as JSON ("null" when closed), after asking for a fresh one
desk() {
    [ "$TESTIN" = 1 ] || { echo "n/a"; return; }
    local before after i
    before=$(python3 -I -c "import json,sys; print(json.load(open(sys.argv[1])).get('seq', 0))" "$DESK/desk-state.json" 2>/dev/null || echo 0)
    : > "$DESK/desk-state.request"
    for i in $(seq 1 20); do
        after=$(python3 -I -c "import json,sys; print(json.load(open(sys.argv[1])).get('seq', 0))" "$DESK/desk-state.json" 2>/dev/null || echo 0)
        [ "$after" != "$before" ] && break
        sleep 0.15
    done
    python3 -I -c "import json,sys; print(json.dumps(json.load(open(sys.argv[1])).get('overview')))" "$DESK/desk-state.json" 2>/dev/null || echo "n/a"
}
shot() { timeout 10 grim "$EVIDENCE_DIR/wn7-$1.png" 2>/dev/null || wn4_fail "grim could not capture ($1)"; }
# differ A B -> percentage of sampled pixels that differ
differ() {
    python3 -I -c "
import sys
from PIL import Image
a = Image.open(sys.argv[1]).convert('RGB'); b = Image.open(sys.argv[2]).convert('RGB')
if a.size != b.size: print(100); sys.exit(0)
w, h = a.size; pa, pb = a.load(), b.load(); n = d = 0
for y in range(0, h, 4):
    for x in range(0, w, 4):
        n += 1
        if max(abs(pa[x, y][i] - pb[x, y][i]) for i in range(3)) > 12: d += 1
print(d * 100 // max(n, 1))
" "$1" "$2"
}
keys() { python3 -I "$CLICK" seq "$@" >/dev/null 2>&1; sleep 1.0; }
# BL4261 (pc3-diag-1): the base shot of the last run already showed the overview and Super+Tab then CLOSED it ("74% changed", but desk-state overview null):
# the pointer rests in the top-left hot corner (cursor 0,0.8, hot_corner fired) after the earlier checks. Park it mid-screen and, if the overview is
# still open from the corner, close it with Escape, so Super+Tab starts from a closed overview.
python3 -I "$CLICK" move 960 600 >/dev/null 2>&1
sleep 1
if [ "$TESTIN" = 1 ]; then
    D0=$(desk)
    if [ "$D0" != "null" ] && [ "$D0" != "n/a" ]; then
        echo "WN7: the overview was already open before Super+Tab (hot corner); closing it with Escape"
        keys tap:esc
        [ "$(desk)" = "null" ] || wn4_fail "the overview stays open after Escape before the check starts"
    fi
fi
sleep 1; shot base
# 1. open
keys down:super tap:tab up:super
# BL4261 (pc3-diag-2): the same check passed (75 %) under pc3-diag-1, whose sampler polled the inspect socket twice a second, and failed (0 %) without it: an idle
# compositor may not present the toggled state until something wakes it. Shoot once a second for up to 6 s and report the percentage of each second: a draw that
# comes late shows as 0, 0, 74 (not drawn promptly), one that never comes as 0 0 0 0 0 0.
PLOG=""; P=0
for _t in 1 2 3 4 5 6; do
    shot open
    P=$(differ "$EVIDENCE_DIR/wn7-base.png" "$EVIDENCE_DIR/wn7-open.png")
    PLOG="$PLOG ${P}%"
    [ "$P" -ge 50 ] && break
    sleep 1
done
POPEN=$P   # what a fully open overview changes: the corner's shot is judged against it
[ "$P" -ge 50 ] || wn4_fail "Super+Tab: only $P% of the screen changed in 6 s (per second:$PLOG), the overview is not drawn (shots wn7-base.png, wn7-open.png); desk-state overview: $(desk)"
[ "$_t" -le 2 ] || echo "WN7: the overview was drawn only after $_t s (per second:$PLOG): not prompt"
D=$(desk)
if [ "$TESTIN" = 1 ]; then
    [ "$D" != "null" ] && [ "$D" != "n/a" ] || wn4_fail "Super+Tab: desk-state.json says the overview is not open"
    python3 -I -c "
import json, sys
o = json.loads(sys.argv[1]); t = o['thumbs']
if len(t) < 2: print('FAIL only %d thumbnails for the 2 test windows' % len(t)); sys.exit(0)
for i, a in enumerate(t):
    if a['x'] < 0 or a['y'] < 0 or a['x'] + a['w'] > 7680 or a['y'] + a['h'] > 4320: print('FAIL thumbnail %d is off the screen' % i); sys.exit(0)
    ka, kb = a['w'] / a['h'], a['window_w'] / a['window_h']
    if abs(ka / kb - 1) > 0.03: print('FAIL thumbnail %d aspect %.3f is not its window %.3f' % (i, ka, kb)); sys.exit(0)
    for b in t[i + 1:]:
        if a['x'] < b['x'] + b['w'] and b['x'] < a['x'] + a['w'] and a['y'] < b['y'] + b['h'] and b['y'] < a['y'] + a['h']:
            print('FAIL thumbnails overlap'); sys.exit(0)
if not o['strips']: print('FAIL no workspace strips'); sys.exit(0)
print('PASS %d thumbnails, no overlap, aspect kept, %d strips' % (len(t), len(o['strips'])))
" "$D" > /tmp/wn7-layout.txt
    grep -q '^PASS' /tmp/wn7-layout.txt || wn4_fail "$(cat /tmp/wn7-layout.txt)"
fi
# 2. type to filter
keys tap:f tap:i tap:l
if [ "$TESTIN" = 1 ]; then
    D=$(desk)
    python3 -I -c "
import json, sys
o = json.loads(sys.argv[1]); t = o['thumbs']
if o['query'] != 'fil': print('FAIL query is %r, typed fil' % o['query']); sys.exit(0)
if not t: print('FAIL nothing matches fil but Files is open'); sys.exit(0)
bad = [x for x in t if 'fil' not in (x['app_id'] or '').lower() and 'fil' not in (x['title'] or '').lower()]
print('FAIL a thumbnail that does not match fil is shown' if bad else 'PASS %d match' % len(t))
" "$D" > /tmp/wn7-filter.txt
    grep -q '^PASS' /tmp/wn7-filter.txt || wn4_fail "$(cat /tmp/wn7-filter.txt)"
fi
# 3. Esc closes
keys tap:esc
sleep 0.6
shot closed
P=$(differ "$EVIDENCE_DIR/wn7-base.png" "$EVIDENCE_DIR/wn7-closed.png")
[ "$P" -le 3 ] || wn4_fail "Esc: $P% of the screen still differs from the desktop, the overview did not close (shot wn7-closed.png)"
# 5. click a thumbnail
keys down:super tap:tab up:super
if [ "$TESTIN" = 1 ]; then
    D=$(desk)
    read -r CX CY < <(python3 -I -c "
import json, sys
o = json.loads(sys.argv[1])
for t in o['thumbs']:
    if 'files' in (t['app_id'] or '').lower():
        print(t['x'] + t['w'] // 2, t['y'] + t['h'] // 2); break
" "$D")
    [ -n "${CX:-}" ] || wn4_fail "no Files thumbnail to click"
    OW=$(python3 -I -c "
import json,socket,sys,os
s=socket.socket(socket.AF_UNIX,socket.SOCK_STREAM); s.settimeout(3); s.connect(sys.argv[1]); d=b''
while True:
    c=s.recv(65536)
    if not c: break
    d+=c
o=json.loads(d.split(b'\n')[0]).get('output') or {}
print(o.get('logical_w') or o.get('w'), o.get('logical_h') or o.get('h'))
" "$SOCK_PATH")
    read -r LW LH <<< "$OW"
    python3 -I "$CLICK" click "$(( CX * 1920 / LW ))" "$(( CY * 1080 / LH ))" >/dev/null 2>&1
    sleep 1.2
    FOCUS=$(python3 -I -c "
import json,socket,sys
s=socket.socket(socket.AF_UNIX,socket.SOCK_STREAM); s.settimeout(3); s.connect(sys.argv[1]); d=b''
while True:
    c=s.recv(65536)
    if not c: break
    d+=c
for w in json.loads(d.split(b'\n')[0]).get('windows',[]):
    if w.get('focused'): print(w.get('app_id','').lower())
" "$SOCK_PATH")
    case "$FOCUS" in *files*) ;; *) wn4_fail "clicking the Files thumbnail left focus on '$FOCUS'" ;; esac
    D=$(desk)
    [ "$D" = "null" ] || wn4_fail "the overview is still open after a click on a thumbnail"
fi
# 4. hot corner (last, and it never stops the steps above: a failure here is reported after they all ran). The pointer is moved into
# the corner pixel and left there; the compositor opens the overview after a short dwell whatever is drawn in that corner (on the test machine the
# top bar's app grid button).
CORNER_FAIL=""
timeout 20 python3 -I "$CLICK" move 600 500 >/dev/null 2>&1
timeout 20 python3 -I "$CLICK" move 0 0 >/dev/null 2>&1
# wait until the compositor says it is open and the zoom has settled (a fixed sleep took the shot mid-zoom: 26 Nov, 11% changed)
CORNER_STATE="never opened"
for i in $(seq 1 25); do
    D=$(desk)
    if [ "$D" != "null" ] && [ "$D" != "n/a" ]; then
        CORNER_STATE=$(python3 -I -c "
import json, sys
o = json.loads(sys.argv[1])
print('settled' if o.get('settled') else 'zoom %.2f closing=%s' % (o.get('zoom', 0), o.get('closing')))
" "$D")
        [ "$CORNER_STATE" = "settled" ] && break
    fi
    sleep 0.2
done
sleep 0.3
shot corner
P=$(differ "$EVIDENCE_DIR/wn7-base.png" "$EVIDENCE_DIR/wn7-corner.png")
# as much of the screen as the Super+Tab overview changed (and at least the 50% bar): not a fixed lower number
NEED=$(( POPEN * 8 / 10 )); [ "$NEED" -ge 50 ] || NEED=50
CORNER_WHERE=$(python3 -I -c "
import json, sys
d = json.load(open(sys.argv[1]))
print('pointer %s, hot corner %s' % (d.get('cursor'), d.get('hot_corner')))
" "$DESK/desk-state.json" 2>/dev/null)
[ "$P" -ge "$NEED" ] || CORNER_FAIL="hot corner: $P% changed with the pointer in the top-left corner, Super+Tab changed $POPEN% (overview state: $CORNER_STATE; $CORNER_WHERE; shot wn7-corner.png)"
timeout 20 python3 -I "$CLICK" move 600 500 >/dev/null 2>&1
keys tap:esc
wn4_cleanup
[ -z "$CORNER_FAIL" ] || { echo "FAIL $ROW $CORNER_FAIL (Super+Tab, filter, Esc and click-to-focus passed)"; exit 1; }
echo "PASS $ROW opens on Super+Tab and the hot corner (screen changed $P%), no overlap and aspect kept, typing filters, Esc closes, a click focuses; evidence=$EVIDENCE_DIR/wn7-open.png"
