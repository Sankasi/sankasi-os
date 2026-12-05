#!/usr/bin/env python3
"""BL700: window decorations (theme.<t>.chrome) and the surface roles Terminal tab chrome reads
use Obsidian Black from sankasi-themes.json, with no warm / blue-grey mix."""
import json
import os

D = json.load(open(os.path.join(os.path.dirname(__file__), '..', 'tokens.json')))
OB = {
    'desktop': '#090B0F', 'window': '#15181D', 'titlebar': '#191D23', 'sidebar': '#101318',
    'border': '#292E36', 'separator': '#303640', 'text_primary': '#F4F6F9',
    'text_secondary': '#AAB2BF', 'hover': '#252A32', 'selected': '#273A56',
}
SURFACE_CHROME = ['bar_top', 'bar_bottom', 'bar_inactive_top', 'bar_inactive_bottom', 'pod_fill',
                  'chip_top', 'chip_bottom', 'chip_pressed', 'border_active', 'border_inactive',
                  'bar_line', 'title', 'title_inactive', 'subtitle', 'glyph', 'glyph_hover', 'glyph_inactive']


def rgb(h):
    h = h.lstrip('#')
    return [int(h[i:i + 2], 16) for i in (0, 2, 4)]


def test_obsidian_base_roles_match_sankasi_themes():
    base = D['theme']['obsidian-black']['base']
    for k, v in OB.items():
        assert base[k].upper() == v, (k, base[k], v)


def test_chrome_is_cool_neutral_for_obsidian_and_dark():
    for name in ('obsidian-black', 'dark'):
        ch = D['theme'][name]['chrome']
        for k in SURFACE_CHROME:
            r, g, b = rgb(ch[k])
            assert b >= r, f'{name}.chrome.{k}={ch[k]} is warm (r>b)'
            # the old blue-grey/teal mix: surfaces with blue far above red
            if k.startswith(('bar', 'pod', 'chip', 'border')):
                assert b - r <= 16, f'{name}.chrome.{k}={ch[k]} is too blue'


def test_titlebar_chrome_equals_titlebar_role():
    for name in ('obsidian-black', 'dark'):
        t = D['theme'][name]
        tb = t['base']['titlebar'].lower()
        for k in ('bar_top', 'bar_bottom', 'bar_inactive_top', 'bar_inactive_bottom'):
            assert t['chrome'][k].lower() == tb, (name, k)


if __name__ == '__main__':
    for n, f in list(globals().items()):
        if n.startswith('test_'):
            f()
    print('ok')
