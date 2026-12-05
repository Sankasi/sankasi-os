#!/usr/bin/env python3
"""TB9: the light theme (tokens theme.light, what the bar and apps wear in light mode) is Sankasi Silver of
sankasi-themes.json: cool neutral surfaces, not the old warm #eceae8 set."""
import json
import os

D = json.load(open(os.path.join(os.path.dirname(__file__), '..', 'tokens.json')))
SILVER = {'desktop': '#E9EDF2', 'window': '#FBFCFD', 'titlebar': '#F6F7F9', 'sidebar': '#F0F2F5',
          'text_primary': '#20242B', 'accent': '#2868C7', 'border': '#DCE1E7'}


def rgb(h):
    h = h.lstrip('#')
    return [int(h[i:i + 2], 16) for i in (0, 2, 4)]


def test_light_base_roles_are_sankasi_silver():
    base = D['theme']['light']['base']
    for k, v in SILVER.items():
        assert base[k].upper() == v, (k, base[k], v)


def test_light_chrome_is_cool_neutral():
    ch = D['theme']['light']['chrome']
    for k in ('bar_top', 'bar_bottom', 'bar_inactive_top', 'bar_inactive_bottom', 'bar_line', 'border_active'):
        r, g, b = rgb(ch[k])
        assert b >= r, f'light chrome {k}={ch[k]} is warm'
    assert ch['bar_top'].upper() == SILVER['titlebar']


if __name__ == '__main__':
    test_light_base_roles_are_sankasi_silver()
    test_light_chrome_is_cool_neutral()
    print('ok')
