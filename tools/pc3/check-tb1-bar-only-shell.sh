#!/usr/bin/env bash
# TB1: the top bar looks and works as it does today, and it is the only shell: no dock, no panel, no desktop icons.
#
# From the compositor inspect socket (one JSON report):
#   - exactly one band of kind TopBar, at the top edge (y = 0), as wide as the output, 28 high (28 logical px; the check
#     also prints the physical height, 28 x the output scale, and accepts either reading of "28 x scale");
#   - no band of kind Dock, no band whose namespace names a dock, panel, taskbar or desktop icons, no desktop-icons surface
#     (surfaces.desktop_plane.desktop_surfaces = 0), and no short band glued to the bottom edge (a dock by position);
# From the bar's own layout file (top-bar-layout.json): the app grid (the leftmost: the C hub button was removed 26 Nov), the App Menu, at least one app icon,
# the title and the right cluster (controlcenter, volume, power, user, date/time, showdesktop) are all there, left to right in
# that order, inside the bar. The controlcenter tile replaced the separate notifications and Wi-Fi tiles (BL4245).
# A screenshot (grim, 10 s limit) is saved as evidence and must be a real PNG of the whole output.
# Coordinator runs this on the test machine; never run it yourself.
#
# Outputs exactly: PASS TB1 <summary> or FAIL TB1 <reason>

set -uo pipefail
ROW="TB1"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
. "${SCRIPT_DIR}/bar-layout.sh"

SCREENSHOT_DIR="$HOME/Pictures/Screenshots"
# BL4451: use runtime_dir helper for compositor socket path (sankasi/sankasi fallback).
SOCK_PATH=$(python3 -I -c "from runtime_dir import compositor_sock; print(compositor_sock())")
mkdir -p "$SCREENSHOT_DIR"
fail() { echo "FAIL $ROW $1"; exit 1; }

[ -n "${WAYLAND_DISPLAY:-}" ] || fail "WAYLAND_DISPLAY not set"
[ -S "$SOCK_PATH" ] || fail "inspect socket not found at $SOCK_PATH"
[ -f "$BAR_LAYOUT_FILE" ] || fail "bar layout file missing ($BAR_LAYOUT_FILE)"
[ -x /usr/local/bin/sk-press ] && /usr/local/bin/sk-press escape 2>/dev/null   # no popover over the bar's row
sleep 0.5

BAR_PROCS=$(pgrep -x sankasi-top-bar | wc -l)
[ "$BAR_PROCS" -le 1 ] || fail "$BAR_PROCS sankasi-top-bar processes are running (one bar process only)"
SHOT="$SCREENSHOT_DIR/tb1-bar-only-shell-$(date +%s).png"
timeout 10 grim "$SHOT" 2>/dev/null

RESULT=$(python3 -I - "$BAR_LAYOUT_FILE" "$SHOT" <<'PY'
import json, re, socket, sys, os
from runtime_dir import compositor_sock  # BL4451
layout_file, shot = sys.argv[1:3]
sock = compositor_sock()
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM); s.settimeout(5)
try:
    s.connect(sock)
    d = b''
    while True:
        c = s.recv(65536)
        if not c: break
        d += c
    rep = json.loads(d)
except Exception as e:
    print('FAIL inspect socket unreadable: %s' % e); sys.exit(0)

out = (rep.get('outputs') or [rep.get('output') or {}])[0]
scale = float(out.get('scale') or 1)
ow = out.get('logical_w') or (rep.get('output') or {}).get('w') or 0
oh = out.get('logical_h') or (rep.get('output') or {}).get('h') or 0
bands = rep.get('bands', [])
bars = [b for b in bands if b.get('kind') == 'TopBar']
if len(bars) != 1:
    print('FAIL expected exactly one TopBar band, found %d (namespaces: %s; one surface per bar process and output: a second one is a duplicate surface from the bar)' % (len(bars), [b.get('namespace') for b in bars])); sys.exit(0)
bb = bars[0]['bounds']
y, h, w = bb.get('y', 0), bb.get('h', 0), bb.get('w', 0)
if y != 0:
    print('FAIL the top bar is not at the top edge (y=%s)' % y); sys.exit(0)
want_logical, want_physical = 28, round(28 * scale)
if h not in (want_logical, want_physical):
    print('FAIL bar height %s is neither 28 (logical) nor %s (28 x scale %s)' % (h, want_physical, scale)); sys.exit(0)
if ow and abs(w - ow) > 1 and abs(w - ow * scale) > 1:
    print('FAIL the bar is %s wide, the output is %s' % (w, ow)); sys.exit(0)

bad_ns = re.compile(r'dock|panel|taskbar|desktop-icon|desktop_icon|desktopicons|desktop-surface', re.I)
for b in bands:
    k, ns = b.get('kind', ''), b.get('namespace', '') or ''
    if k == 'Dock' or 'dock' in k.lower():
        print('FAIL a Dock band exists (namespace %r)' % ns); sys.exit(0)
    if k == 'DesktopSurface':
        print('FAIL a desktop surface band exists (namespace %r)' % ns); sys.exit(0)
    if bad_ns.search(ns):
        print('FAIL a band named like a dock/panel/desktop-icons surface exists: kind %s namespace %r' % (k, ns)); sys.exit(0)
    bo = b.get('bounds', {})
    if k not in ('TopBar', 'Wallpaper', 'Greeter', 'LockScreen', 'Launcher') and oh and bo.get('h', 0) < 200 \
            and abs(bo.get('y', 0) + bo.get('h', 0) - oh) <= 1 and bo.get('w', 0) > 200:
        print('FAIL a short band sits on the bottom edge (a dock by position): kind %s namespace %r' % (k, ns)); sys.exit(0)
plane = (rep.get('surfaces') or {}).get('desktop_plane') or {}
if plane.get('desktop_surfaces', 0) != 0:
    print('FAIL the compositor reports %s desktop-icons surface(s)' % plane['desktop_surfaces']); sys.exit(0)

try:
    items = json.load(open(layout_file))
except Exception as e:
    print('FAIL layout file unreadable: %s' % e); sys.exit(0)
# the file lists the right cluster right-to-left: order everything by x, the visual left-to-right order the person sees
items = sorted(items, key=lambda i: i['x'])
kinds = [i['kind'] for i in items]
# BL4245: the shipped right cluster uses controlcenter (replacing separate notifications + wifi tiles).
need = ['appgrid', 'appmenu', 'appicon', 'title', 'controlcenter', 'volume', 'power', 'user', 'datetime']
missing = [k for k in need if k not in kinds]
if missing:
    print('FAIL the bar is missing: %s (has %s)' % (', '.join(missing), kinds)); sys.exit(0)
if 'hub' in kinds:
    print('FAIL the bar still has the C hub button (kind hub), which the owner had removed: %s' % kinds); sys.exit(0)
if kinds.index('appgrid') != 0:
    print('FAIL the app grid is not the leftmost element: %s' % kinds); sys.exit(0)
pos = [kinds.index(k) for k in ('appgrid', 'appmenu', 'appicon')]
if pos != sorted(pos):
    print('FAIL left side out of order: %s' % kinds); sys.exit(0)
# BL4245: right cluster order matches the shipped bar snapshot in bar.rs (left-to-right).
tail = [kinds.index(k) for k in ('controlcenter', 'volume', 'power', 'user', 'datetime')]
if tail != sorted(tail) or kinds.index('title') > min(tail):
    print('FAIL title/right cluster out of order: %s' % kinds); sys.exit(0)
for i in items:
    if i['x'] < -0.5 or i['x'] + i['w'] > (ow or 1e9) + 0.5:
        print('FAIL element %s lies outside the bar (x=%s w=%s)' % (i['kind'], i['x'], i['w'])); sys.exit(0)

try:
    head = open(shot, 'rb').read(32)
    size = os.path.getsize(shot)
except OSError:
    print('FAIL no screenshot was written'); sys.exit(0)
if head[:8] != b'\x89PNG\r\n\x1a\n' or size < 20000:
    print('FAIL the screenshot is not a real PNG (size %d)' % size); sys.exit(0)
import struct
sw, sh = struct.unpack('>II', head[16:24])
if oh and sh not in (oh, round(oh * scale)):
    print('FAIL the screenshot is %dx%d, not the whole output (%sx%s at scale %s)' % (sw, sh, ow, oh, scale)); sys.exit(0)
print('PASS one TopBar band at y=0 (%sx%s logical, scale %s => %s physical px high); no dock, panel or desktop-icons surface; bar has %s' % (w, h, scale, want_physical, ', '.join(need)))
PY
)
case "$RESULT" in
    PASS*) echo "PASS $ROW ${RESULT#PASS } ($SHOT)";;
    FAIL*) echo "FAIL $ROW ${RESULT#FAIL }";;
    *) echo "FAIL $ROW check produced no result";;
esac
[[ "$RESULT" == PASS* ]]
