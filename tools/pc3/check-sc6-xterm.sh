#!/bin/bash
# BL365: SC6 XWayland — start xterm, assert it maps with a server-side title
# bar (coral/amber/teal buttons) and draws text. Standalone the test machine check; never
# run on the test machine directly, the coordinator does.
#
# Usage: ./tools/pc3/check-sc6-xterm.sh
# Sources pc3-input-lock.sh for serialized input on shared the test machine.

set -uo pipefail
# CHECK-RULES: an ssh session has no DISPLAY; session apps inherit it from the compositor, which exports
# DISPLAY=:N when it starts XWayland. Use the live X socket the compositor's XWayland created (newest).
if [ -z "${DISPLAY:-}" ]; then _xs=$(ls -1t /tmp/.X11-unix/X* 2>/dev/null | sed -n 1p || true); [ -n "$_xs" ] && export DISPLAY=":${_xs##*/X}"; fi

SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"

ROW="SC6"
EVIDENCE_DIR="${HOME}/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"

SK_PRESS="/usr/local/bin/sk-press"
SCREENSHOT_DIR="${HOME}/Pictures/Screenshots"
INSPECT_SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"

# ── Pre-flight checks ───────────────────────────────────────────────────
if [ ! -x "$SK_PRESS" ]; then
    echo "FAIL $ROW sk-press not found at $SK_PRESS"
    exit 1
fi

if [ ! -S "$INSPECT_SOCK" ]; then
    echo "FAIL $ROW inspect socket not found at $INSPECT_SOCK (is /etc/sankasi/test-input enabled?)"
    exit 1
fi

if ! command -v xterm >/dev/null 2>&1; then
    echo "FAIL $ROW xterm not found (install sankasi-pc3-test-deps)"
    exit 1
fi

# ── Launch xterm via launcher keystrokes ────────────────────────────────
# BL4277: xterm is started directly, not by typing into the launcher. sk-press taps its keys one after the other (Super_L is a tap, not a held
# modifier), so "Super_L x t e r m Return" typed "xterm" into whatever the Super tap opened (Ask Sankasi or the launcher), and run-list 6c found no
# xterm process at all. How the launcher finds apps is bl100's check; this row is about an X11 window's title bar and text.
echo "[$(date +%T)] Launching xterm directly..."
if [ -z "${DISPLAY:-}" ]; then echo "FAIL $ROW no X display (DISPLAY unset and no /tmp/.X11-unix socket)"; exit 1; fi
setsid xterm -T sc6-xterm -e sh -c 'echo SC6 xterm text; sleep 60' </dev/null >/tmp/sc6-xterm.log 2>&1 &
XTERM_PID=$!
trap 'kill "$XTERM_PID" 2>/dev/null || true' EXIT
for _i in $(seq 1 20); do
    sleep 0.5
    pgrep -x xterm >/dev/null 2>&1 || continue
    if timeout 4 python3 -I -c "
import json, socket, sys
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(3)
s.connect(sys.argv[1])
d = b''
while True:
    c = s.recv(65536)
    if not c: break
    d += c
sys.exit(0 if any('xterm' in ((w.get('app_id') or '') + (w.get('title') or '')).lower() for w in json.loads(d).get('windows', [])) else 1)
" "$INSPECT_SOCK" 2>/dev/null; then break; fi
done

# ── Query inspect socket for xterm window ───────────────────────────────
XTERM_INFO=$(timeout 5 python3 -I -c "
import json, socket, sys
sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
sock.settimeout(4)
try:
    sock.connect(sys.argv[1])
    data = b''
    while True:
        chunk = sock.recv(65536)
        if not chunk:
            break
        data += chunk
    report = json.loads(data)
    for w in report.get('windows', []):
        app = (w.get('app_id') or '') or (w.get('title') or '')
        if 'xterm' in app.lower() or 'XTerm' in app:
            b = w['bounds']
            has_ssd = w.get('chrome', False)
            print(f\"{b['x']} {b['y']} {b['w']} {b['h']} {1 if has_ssd else 0}\")
            sys.exit(0)
    print('NOT_FOUND')
except Exception as e:
    print(f'ERROR:{e}', file=sys.stderr)
    print('SOCKET_ERROR')
finally:
    sock.close()
" "$INSPECT_SOCK" 2>&1)

case "$XTERM_INFO" in
    NOT_FOUND)
        echo "FAIL $ROW xterm window not found via inspect socket (process may not have spawned)"
        # Check if xterm process is running at all
        if pgrep -x xterm >/dev/null 2>&1; then
            echo "  note: xterm process IS running but no window mapped"
        else
            echo "  note: xterm process is NOT running"
        fi
        exit 1
        ;;
    SOCKET_ERROR*)
        echo "FAIL $ROW inspect socket query failed ($XTERM_INFO)"
        exit 1
        ;;
esac

read -r WIN_X WIN_Y WIN_W WIN_H HAS_SSD <<< "$XTERM_INFO"
echo "[$(date +%T)] xterm window: x=$WIN_X y=$WIN_Y w=$WIN_W h=$WIN_H ssd=$HAS_SSD"

if [ "$WIN_W" -lt 50 ] || [ "$WIN_H" -lt 50 ]; then
    echo "FAIL $ROW xterm window too small (${WIN_W}x${WIN_H}), likely did not map properly"
    exit 1
fi

# ── Take screenshot for visual analysis ─────────────────────────────────
echo "[$(date +%T)] Taking screenshot for title bar and text analysis..."
"$SK_PRESS" Print
sleep 1.0

LATEST_SCREENSHOT=$(ls -t "$SCREENSHOT_DIR"/*.png 2>/dev/null | sed -n 1p)
if [ -z "$LATEST_SCREENSHOT" ]; then
    echo "FAIL $ROW no screenshot found in $SCREENSHOT_DIR"
    exit 1
fi

cp "$LATEST_SCREENSHOT" "$EVIDENCE_DIR/sc6-xterm-screen.png"

# ── Analyse title bar buttons and text content ──────────────────────────
TITLEBAR_H=28
TB_Y=$((WIN_Y - TITLEBAR_H))
TB_X=$WIN_X
TB_W=$WIN_W

export SCRIPT_DIR   # pc3_px.py is imported by the analysis below (BL4275)
ASSERT_RESULT=$(timeout 10 python3 -I -c "
import sys, signal
def _alarm(sig, frame):
    print('TIMEOUT_PIXEL_ANALYSIS')
    sys.exit(0)
signal.signal(signal.SIGALRM, _alarm)
signal.alarm(8)
try:
    from PIL import Image
except ImportError:
    print('SKIP_NO_PIL')
    sys.exit(0)

img = Image.open(sys.argv[1])
w, h = img.size
px = img.load()

win_x = int(sys.argv[2])
win_y = int(sys.argv[3])
win_w = int(sys.argv[4])
win_h = int(sys.argv[5])
tb_h = int(sys.argv[6])  # 28

# BL4275: win_* and tb_h are LOGICAL px (inspect); the screenshot is the physical output, so scale them by the factor the inspect report gives
# (physical_w / logical_w), not by a constant: x, y, w, h of the window and the title bar strip above it
import os
sys.path.insert(0, os.environ.get('SCRIPT_DIR', '.'))
import pc3_px
_px = pc3_px.Px.from_report(pc3_px.read_report())
tb_x, tb_y, tb_w, tb_h = _px.shot_rect(win_x, win_y - tb_h, win_w, tb_h)
win_x, win_y, win_w, win_h = _px.shot_rect(win_x, win_y, win_w, win_h)
print(f'scale {_px.scale:g}: window and title bar regions in screenshot px')

print(f'Screenshot: {w}x{h}, xterm: {win_x},{win_y} {win_w}x{win_h}')
print(f'Titlebar region: x={tb_x} y={tb_y} w={tb_w} h={tb_h}')

# Validate regions are within screenshot bounds
if tb_y < 0 or tb_y + tb_h > h or tb_x < 0 or tb_x + tb_w > w:
    print(f'FAIL_BOUNDS:titlebar out of screenshot bounds')
    sys.exit(0)

if win_y < 0 or win_y + win_h > h or win_x < 0 or win_x + win_w > w:
    print(f'FAIL_BOUNDS:window out of screenshot bounds')
    sys.exit(0)

def avg_colour(x_start, x_end, y_start, y_end):
    r_sum = g_sum = b_sum = count = 0
    for yy in range(max(0, y_start), min(y_end, h)):
        for xx in range(max(0, x_start), min(x_end, w)):
            r, g, b = px[xx, yy][:3]
            r_sum += r; g_sum += g; b_sum += b; count += 1
    if count == 0:
        return (0, 0, 0)
    return (r_sum // count, g_sum // count, b_sum // count)

# Scan the middle rows of the titlebar for coral/amber/teal button circles.
# Buttons are left-aligned (macOS style) with margin 8, gap 8, diameter ~12px.
def klass(rgb):
    # BL4279: by hue, so the active circles (coral #E8645A, amber #E8B44A, teal #5ABAA8) and the muted ones of an unfocused or disabled window (60 percent saturation,
    # #81514E, #86734D, #4F726C) are all found: the old fixed RGB bands did not class the muted teal (g 114 < 160), and a dimmed or antialiased teal lost its blue margin
    r, g, b = rgb
    mx, mn = max(r, g, b), min(r, g, b)
    if mx < 70 or (mx - mn) < 0.18 * mx:
        return None
    d = mx - mn
    if mx == r:
        hue = ((g - b) / d) % 6.0
    elif mx == g:
        hue = (b - r) / d + 2.0
    else:
        hue = (r - g) / d + 4.0
    hue *= 60.0
    if hue < 20 or hue >= 340:
        return 'coral'
    if 30 <= hue < 55:
        return 'amber'
    if 150 <= hue < 190:
        return 'teal'
    return None

mid_y_start = tb_y + tb_h // 3
mid_y_end = tb_y + 2 * tb_h // 3
found_buttons = []
prev_klass = None
run_start = None

for xx in range(tb_x, min(tb_x + tb_w, w)):
    c = avg_colour(xx, xx + 1, mid_y_start, mid_y_end)
    k = klass(c)
    if k and k != prev_klass:
        if prev_klass and run_start is not None:
            run_len = xx - run_start
            if run_len >= 4:  # minimum button diameter in pixels
                found_buttons.append(prev_klass)
        run_start = xx
    elif not k:
        if prev_klass and run_start is not None:
            run_len = xx - run_start
            if run_len >= 4:
                found_buttons.append(prev_klass)
        run_start = None
    prev_klass = k

# Handle trailing run
if prev_klass and run_start is not None:
    run_len = min(tb_x + tb_w, w) - run_start
    if run_len >= 4:
        found_buttons.append(prev_klass)

print(f'Buttons found: {found_buttons}')

has_coral = 'coral' in found_buttons
has_amber = 'amber' in found_buttons
has_teal = 'teal' in found_buttons

# Check for text content in the window body. xterm draws its shell prompt in the top-left rows and leaves the rest of
# the window one flat colour, so sampling the window's centre (as this did until 26 Nov) reads a perfectly drawn xterm as
# a single colour: the test machine reported "FAIL_TEXT:unique_colours=1" for a window that was only blank where it was sampled.
# Sample the first text rows (left half, top 80 px of the client area) at full resolution instead.
body_x = win_x + 2
body_y = win_y + 2
body_w = max(8, win_w // 2)
body_h = min(80, max(8, win_h // 3))
unique_colours = set()
sample_step = 1
for yy in range(body_y, min(body_y + body_h, h), sample_step):
    for xx in range(body_x, min(body_x + body_w, w), sample_step):
        unique_colours.add(px[xx, yy][:3])

print(f'Unique colours in body sample: {len(unique_colours)}')
# xterm's default bitmap font is plain black on white with NO antialiasing, so a drawn prompt is two colours: the proof of
# text is the number of pixels that are not the background colour (the test machine 26 Nov read 'unique_colours=2' on a drawn xterm;
# a real xterm in the compositor tests holds 645 black pixels of text on 95451 white).
from collections import Counter
counts = Counter()
for yy in range(body_y, min(body_y + body_h, h)):
    for xx in range(body_x, min(body_x + body_w, w)):
        counts[px[xx, yy][:3]] += 1
ink = sum(counts.values()) - (max(counts.values()) if counts else 0)
print(f'Ink pixels (not the background colour) in the prompt rows: {ink}')
has_text = ink >= 20

if has_coral and has_amber and has_teal and has_text:
    print('PASS_ALL')
elif not (has_coral and has_amber and has_teal):
    missing = []
    if not has_coral: missing.append('coral')
    if not has_amber: missing.append('amber')
    if not has_teal: missing.append('teal')
    ms = chr(44).join(missing)  # no double quotes: this python sits inside a bash "..." string
    print(f'FAIL_BUTTONS:missing={ms},found={found_buttons}')
else:
    print(f'FAIL_TEXT:unique_colours={len(unique_colours)},ink={ink}')
" "$EVIDENCE_DIR/sc6-xterm-screen.png" "$WIN_X" "$WIN_Y" "$WIN_W" "$WIN_H" "$TITLEBAR_H" 2>&1)

echo "$ASSERT_RESULT"

# BL4277: the analysis prints its measurements first and its verdict LAST (run-list 6d: PASS_ALL after the measurements was read as an unexpected result)
ASSERT_VERDICT=$(printf '%s\n' "$ASSERT_RESULT" | tail -n 1)
case "$ASSERT_VERDICT" in
    PASS_ALL)
        echo "PASS $ROW $EVIDENCE_DIR/sc6-xterm-screen.png"
        ;;
    SKIP_NO_PIL)
        # PIL not available; fall back to SSD flag from inspect socket.
        if [ "$HAS_SSD" = "1" ]; then
            echo "PASS $ROW (SSD confirmed via inspect; PIL unavailable for button colour check) $EVIDENCE_DIR/sc6-xterm-screen.png"
        else
            echo "FAIL $ROW no server-side decorations reported and PIL unavailable for verification"
        fi
        ;;
    TIMEOUT_PIXEL_ANALYSIS)
        echo "FAIL $ROW pixel analysis timed out (>8 s)"
        ;;
    FAIL_BUTTONS*)
        echo "FAIL $ROW title bar button colours wrong ($ASSERT_RESULT)"
        ;;
    FAIL_TEXT*)
        echo "FAIL $ROW xterm window appears blank — no text drawn ($ASSERT_RESULT)"
        ;;
    FAIL_BOUNDS*)
        echo "FAIL $ROW window/titlebar region out of screenshot bounds ($ASSERT_RESULT)"
        ;;
    *)
        echo "FAIL $ROW unexpected analysis result: $ASSERT_RESULT"
        ;;
esac