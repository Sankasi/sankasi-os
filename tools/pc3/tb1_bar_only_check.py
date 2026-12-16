#!/usr/bin/env python3
# BL740: the TB1 bar-only-shell check's logic, in one importable module so the
# shipped decision path can be tested against real-shaped inspect reports
# (tools/pc3/tests/test_tb1_bar_only_check.py) instead of only a fake one-off.
# The shell script tools/pc3/check-tb1-bar-only-shell.sh calls main() with the
# bar layout file and the screenshot; the inspect report comes from the
# compositor socket exactly as before.

import json
import os
import re
import struct


def _fail(reason):
    return 'FAIL ' + reason


def check(rep, layout_items, shot_path):
    """TB1 verdict for one inspect report `rep`, the bar's layout items and the
    screenshot path. Returns the PASS/FAIL message (without the TB1 tag; the
    caller prefixes it)."""
    out = (rep.get('outputs') or [rep.get('output') or {}])[0]
    scale = float(out.get('scale') or 1)
    ow = out.get('logical_w') or (rep.get('output') or {}).get('w') or 0
    oh = out.get('logical_h') or (rep.get('output') or {}).get('h') or 0
    bands = rep.get('bands', [])
    bars = [b for b in bands if b.get('kind') == 'TopBar']
    if len(bars) != 1:
        return _fail('expected exactly one TopBar band, found %d (namespaces: %s; one surface per bar process and output: a second one is a duplicate surface from the bar)' % (len(bars), [b.get('namespace') for b in bars]))
    bb = bars[0]['bounds']
    y, h, w = bb.get('y', 0), bb.get('h', 0), bb.get('w', 0)
    if y != 0:
        return _fail('the top bar is not at the top edge (y=%s)' % y)
    want_logical, want_physical = 28, round(28 * scale)
    if h not in (want_logical, want_physical):
        return _fail('bar height %s is neither 28 (logical) nor %s (28 x scale %s)' % (h, want_physical, scale))
    if ow and abs(w - ow) > 1 and abs(w - ow * scale) > 1:
        return _fail('the bar is %s wide, the output is %s' % (w, ow))

    bad_ns = re.compile(r'dock|panel|taskbar|desktop-icon|desktop_icon|desktopicons|desktop-surface', re.IGNORECASE)
    for b in bands:
        k, ns = b.get('kind', ''), b.get('namespace', '') or ''
        if k == 'Dock' or 'dock' in k.lower():
            return _fail('a Dock band exists (namespace %r)' % ns)
        if k == 'DesktopSurface':
            return _fail('a desktop surface band exists (namespace %r)' % ns)
        if bad_ns.search(ns):
            return _fail('a band named like a dock/panel/desktop-icons surface exists: kind %s namespace %r' % (k, ns))
        bo = b.get('bounds', {})
        if k not in ('TopBar', 'Wallpaper', 'Greeter', 'LockScreen', 'Launcher') and oh and bo.get('h', 0) < 200 \
                and abs(bo.get('y', 0) + bo.get('h', 0) - oh) <= 1 and bo.get('w', 0) > 200:
            return _fail('a short band sits on the bottom edge (a dock by position): kind %s namespace %r' % (k, ns))
    plane = (rep.get('surfaces') or {}).get('desktop_plane') or {}
    if plane.get('desktop_surfaces', 0) != 0:
        return _fail('the compositor reports %s desktop-icons surface(s)' % plane['desktop_surfaces'])

    # the file lists the right cluster right-to-left: order everything by x, the visual left-to-right order the person sees
    items = sorted(layout_items, key=lambda i: i['x'])
    kinds = [i['kind'] for i in items]
    # BL4245: the shipped right cluster uses controlcenter (replacing separate notifications + wifi tiles).
    need = ['appgrid', 'appmenu', 'appicon', 'title', 'controlcenter', 'volume', 'power', 'user', 'datetime']
    missing = [k for k in need if k not in kinds]
    if missing:
        return _fail('the bar is missing: %s (has %s)' % (', '.join(missing), kinds))
    if 'hub' in kinds:
        return _fail('the bar still has the C hub button (kind hub), which the owner had removed: %s' % kinds)
    if kinds.index('appgrid') != 0:
        return _fail('the app grid is not the leftmost element: %s' % kinds)
    pos = [kinds.index(k) for k in ('appgrid', 'appmenu', 'appicon')]
    if pos != sorted(pos):
        return _fail('left side out of order: %s' % kinds)
    # BL4245: right cluster order matches the shipped bar snapshot in bar.rs (left-to-right).
    tail = [kinds.index(k) for k in ('controlcenter', 'volume', 'power', 'user', 'datetime')]
    if tail != sorted(tail) or kinds.index('title') > min(tail):
        return _fail('title/right cluster out of order: %s' % kinds)
    for i in items:
        if i['x'] < -0.5 or i['x'] + i['w'] > (ow or 1e9) + 0.5:
            return _fail('element %s lies outside the bar (x=%s w=%s)' % (i['kind'], i['x'], i['w']))

    try:
        with open(shot_path, 'rb') as f:
            head = f.read(32)
        size = os.path.getsize(shot_path)
    except OSError:
        return _fail('no screenshot was written')
    if head[:8] != b'\x89PNG\r\n\x1a\n' or size < 20000:
        return _fail('the screenshot is not a real PNG (size %d)' % size)
    sw, sh = struct.unpack('>II', head[16:24])
    if oh and sh not in (oh, round(oh * scale)):
        return _fail('the screenshot is %dx%d, not the whole output (%sx%s at scale %s)' % (sw, sh, ow, oh, scale))
    return 'PASS one TopBar band at y=0 (%sx%s logical, scale %s => %s physical px high); no dock, panel or desktop-icons surface; bar has %s' % (w, h, scale, want_physical, ', '.join(need))


def main(layout_file, shot):
    """The shell entry: one inspect report from the compositor socket, then the
    same verdict the shipped script has always printed."""
    import socket
    import sys
    # python3 -I does not put this script's directory on sys.path, so the
    # BL4451 runtime_dir helper (a sibling file) is reached explicitly.
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
    from runtime_dir import compositor_sock  # BL4451
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(5)
    try:
        s.connect(compositor_sock())
        d = b''
        while True:
            c = s.recv(65536)
            if not c:
                break
            d += c
        rep = json.loads(d)
    except Exception as e:
        print('FAIL inspect socket unreadable: %s' % e)
        return 1
    try:
        items = json.load(open(layout_file))
    except Exception as e:
        print('FAIL layout file unreadable: %s' % e)
        return 1
    print(check(rep, items, shot))
    return 0


if __name__ == '__main__':
    import sys
    sys.exit(main(sys.argv[1], sys.argv[2]))
