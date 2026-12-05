#!/usr/bin/env bash
# Shared by the two WN4 switcher checks (renders, obsidian-tokens). Source it after setting ROW and SCRIPT_DIR.
# 26 Nov: the old checks (a) took the grim shot after `sk-press` had already let go of Alt, so the "PASS" evidence showed the Files
# window and no switcher; (b) counted windows with a python snippet whose indentation was lost, so it always printed 0.
# Here Alt is held by ONE `sk-click.py seq` process (down:alt tap:tab wait:N up:alt) while grim takes the shot, and the switcher
# is found as the bounding box of the pixels that changed against a shot taken just before, then judged on its own pixels.
EVIDENCE_DIR="${HOME}/.local/state/sankasi/evidence"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
CLICK="${SCRIPT_DIR}/sk-click.py"
mkdir -p "$EVIDENCE_DIR"
wn4_fail() { echo "FAIL $ROW $*"; wn4_cleanup; exit 1; }
# BL4261 (pc3-diag-2): a bare `wait` also waits for the the test machine input-lock holder (a child of this shell that only ends in _pc3_cleanup_lock, after this), so a check
# that FAILED early hung here until the run-list's 240 s cap ("TIMEOUT 240" with a FAIL line). Wait for the two windows' processes only.
wn4_cleanup() { [ -n "${PID1:-}" ] && kill "$PID1" 2>/dev/null; [ -n "${PID2:-}" ] && kill "$PID2" 2>/dev/null; [ -n "${PID1:-}" ] && wait "$PID1" 2>/dev/null; [ -n "${PID2:-}" ] && wait "$PID2" 2>/dev/null; return 0; }
win_count() { # real windows on the inspect socket: not popups, with an app_id
    python3 -I -c "
import json, socket, sys
try:
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM); s.settimeout(3); s.connect(sys.argv[1])
    d = b''
    while True:
        c = s.recv(65536)
        if not c: break
        d += c
    j = json.loads(d.split(b'\n')[0])
    print(len([w for w in j.get('windows', []) if w.get('kind') != 'popup' and w.get('app_id') and not w.get('minimized')]))
except Exception:
    print(0)
" "$SOCK_PATH" 2>/dev/null
}
# focused_app -> the app id (lower case) of the window with the keyboard, from the inspect socket
focused_app() {
    python3 -I -c "
import json, socket, sys
try:
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM); s.settimeout(3); s.connect(sys.argv[1])
    d = b''
    while True:
        c = s.recv(65536)
        if not c: break
        d += c
    for w in json.loads(d.split(b'\\n')[0]).get('windows', []):
        if w.get('focused') and w.get('kind') != 'popup': print((w.get('app_id') or '').lower()); break
except Exception:
    pass
" "$SOCK_PATH" 2>/dev/null
}
# switcher_selected -> the app id (lower case) the open switcher has highlighted, from desk-state.json (needs /etc/sankasi/test-input), or nothing
switcher_selected() {
    [ -e /etc/sankasi/test-input ] || return 0
    local desk="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi" before after i
    before=$(python3 -I -c "import json,sys; print(json.load(open(sys.argv[1])).get('seq', 0))" "$desk/desk-state.json" 2>/dev/null || echo 0)
    : > "$desk/desk-state.request"
    for i in $(seq 1 20); do
        after=$(python3 -I -c "import json,sys; print(json.load(open(sys.argv[1])).get('seq', 0))" "$desk/desk-state.json" 2>/dev/null || echo 0)
        [ "$after" != "$before" ] && break
        sleep 0.15
    done
    python3 -I -c "
import json, sys
s = json.load(open(sys.argv[1])).get('switcher')
if s: print(str(s['order'][s['index']]).lower())
" "$desk/desk-state.json" 2>/dev/null
}
wn4_setup() {
    [ -S "$SOCK_PATH" ] || wn4_fail "inspect socket not found at $SOCK_PATH"
    [ -f "$CLICK" ] || wn4_fail "sk-click.py not found"
    command -v grim >/dev/null 2>&1 || wn4_fail "grim not installed"
    local f="" t=""
    for c in /usr/bin/sankasi-files /usr/local/bin/sankasi-files; do [ -x "$c" ] && { f=$c; break; }; done
    for c in /usr/bin/sankasi-terminal /usr/local/bin/sankasi-terminal; do [ -x "$c" ] && { t=$c; break; }; done
    [ -n "$f" ] && [ -n "$t" ] || wn4_fail "sankasi-files or sankasi-terminal not installed"
    local base; base=$(win_count)
    "$f" >/dev/null 2>&1 & PID1=$!
    sleep 1
    "$t" >/dev/null 2>&1 & PID2=$!
    local i
    for i in $(seq 1 24); do
        sleep 0.5
        [ "$(win_count)" -ge $(( base + 2 )) ] && return 0
    done
    wn4_fail "this check's Files and Terminal windows did not both appear within 12 s (windows before: $base, now: $(win_count))"
}
# wn4_shots PREFIX: takes PREFIX-before.png (no keys held), then holds Alt+Tab with one seq process and takes PREFIX-during.png
wn4_shots() {
    BEFORE="$EVIDENCE_DIR/$1-before.png"; DURING="$EVIDENCE_DIR/$1-during.png"
    rm -f "$BEFORE" "$DURING"
    sleep 0.8
    timeout 10 grim "$BEFORE" 2>/dev/null || wn4_fail "grim could not capture the screen (allow_user_screencopy off?)"
    # sk-click.py takes about 2.5 s to create its keyboard device (the test machine 26 Nov: Alt went down at about 2.7 s, so a shot at 1.8 s was
    # taken BEFORE Alt+Tab and showed no switcher), so Alt is held for 7 s and the shot is taken at 4 s, with Alt down since 2.7 s
    FOCUS_BEFORE=$(focused_app)
    python3 "$CLICK" seq down:alt wait:150 tap:tab wait:7000 up:alt >/dev/null 2>&1 &
    local seqpid=$!
    sleep 4
    timeout 10 grim "$DURING" 2>/dev/null || { wait "$seqpid" 2>/dev/null; wn4_fail "grim could not capture while the switcher was up"; }
    SW_SELECTED=$(switcher_selected)
    wait "$seqpid" 2>/dev/null
    # Alt is up: the highlighted window has the keyboard (WN4 clause 2)
    sleep 1.2
    FOCUS_AFTER=$(focused_app)
}
# wn4_judge MODE: MODE renders | tokens. Prints "PASS:..." or "FAIL:..."
wn4_judge() {
    python3 -I -c "
import sys
try:
    from PIL import Image
except ImportError:
    print('FAIL:PIL is not installed, cannot judge the pixels'); sys.exit(0)
mode = sys.argv[1]
a = Image.open(sys.argv[2]).convert('RGB'); b = Image.open(sys.argv[3]).convert('RGB')
if a.size != b.size:
    print('FAIL:before and during shots differ in size'); sys.exit(0)
w, h = a.size
pa, pb = a.load(), b.load()
# the switcher rect: the largest block of cells that changed (cells of 16 px, changed when over half their samples differ), found by
# flood fill: a clock tick, a cursor blink or a window repainting elsewhere is a few stray cells and does not stretch the rect (26 Nov: on
# a dark desktop the old 96-percent box of all changed pixels was 748x616 around a 760x216 panel and only 25% of it differed)
CELL = 16
step = 2
gw, gh = w // CELL, h // CELL
cnt = [[0] * gw for _ in range(gh)]
for y in range(0, gh * CELL, 2):
    for x in range(0, gw * CELL, 2):
        r1, g1, b1 = pa[x, y]; r2, g2, b2 = pb[x, y]
        if abs(r1-r2) > 12 or abs(g1-g2) > 12 or abs(b1-b2) > 12:
            cnt[y // CELL][x // CELL] += 1
on = [[cnt[j][i] > (CELL // 2) * (CELL // 2) // 2 for i in range(gw)] for j in range(gh)]
seen = [[False] * gw for _ in range(gh)]
best = None
for j0 in range(gh):
    for i0 in range(gw):
        if not on[j0][i0] or seen[j0][i0]:
            continue
        stack = [(i0, j0)]; seen[j0][i0] = True; cells = []
        while stack:
            i1, j1 = stack.pop(); cells.append((i1, j1))
            for di, dj in ((1, 0), (-1, 0), (0, 1), (0, -1)):
                i2, j2 = i1 + di, j1 + dj
                if 0 <= i2 < gw and 0 <= j2 < gh and on[j2][i2] and not seen[j2][i2]:
                    seen[j2][i2] = True; stack.append((i2, j2))
        if best is None or len(cells) > len(best):
            best = cells
if not best or len(best) < 20:
    print('FAIL:no switcher on screen: the largest changed block is %d cells of %dx%d px' % (len(best or []), CELL, CELL)); sys.exit(0)
x0 = min(c[0] for c in best) * CELL; x1 = (max(c[0] for c in best) + 1) * CELL
y0 = min(c[1] for c in best) * CELL; y1 = (max(c[1] for c in best) + 1) * CELL
rw, rh = x1 - x0, y1 - y0
if rw < w // 8 or rh < 40:
    print('FAIL:changed area %dx%d is too small to be the switcher' % (rw, rh)); sys.exit(0)
changed = tot = 0
sr = sg = sb = 0
for y in range(y0, y1, step):
    for x in range(x0, x1, step):
        tot += 1
        r1, g1, b1 = pa[x, y]; r2, g2, b2 = pb[x, y]
        sr += r2; sg += g2; sb += b2
        if abs(r1-r2) > 12 or abs(g1-g2) > 12 or abs(b1-b2) > 12:
            changed += 1
share = changed * 100 // max(tot, 1)
if share < 40:
    print('FAIL:in the switcher rect (%d,%d %dx%d) only %d%% of the pixels differ from the window behind' % (x0, y0, rw, rh, share)); sys.exit(0)
if (x0 + x1) // 2 < w // 4 or (x0 + x1) // 2 > w * 3 // 4:
    print('FAIL:the switcher rect (%d,%d %dx%d) is not near the screen centre' % (x0, y0, rw, rh)); sys.exit(0)
m = (sr + sg + sb) / 3 / max(tot, 1)
if mode == 'tokens':
    if m < 10:
        print('FAIL:switcher surface is pure black (mean %d), not the Obsidian surface' % m); sys.exit(0)
    if m > 180:
        print('FAIL:switcher surface is light (mean %d), expected the dark Obsidian theme' % m); sys.exit(0)
print('PASS:switcher rect (%d,%d %dx%d), %d%% of its pixels differ from the window behind, mean brightness %d' % (x0, y0, rw, rh, share, m))
" "$1" "$BEFORE" "$DURING" 2>&1
}
