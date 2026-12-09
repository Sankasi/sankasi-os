#!/usr/bin/env python3
"""BL4868 (loop9/light-theme-contrast): the light theme tokens read at WCAG contrast.

Muted (mut) and faint text reach 4.5:1 on the light surfaces they sit on, and the
warn token reaches 4.5:1 on raised white (the Network Disconnect/Forget action
labels and other warning-coloured text). The knob contrast rules themselves live
in the toolkit (standard.rs tests); this test pins the token values.
"""
import json
import os

D = json.load(open(os.path.join(os.path.dirname(__file__), '..', 'tokens.json')))


def rgb(h):
    h = h.lstrip('#')
    return [int(h[i:i + 2], 16) for i in (0, 2, 4)]


def lum(c):
    lin = [(v / 255) / 12.92 if v / 255 <= 0.04045 else ((v / 255 + 0.055) / 1.055) ** 2.4 for v in c]
    return 0.2126 * lin[0] + 0.7152 * lin[1] + 0.0722 * lin[2]


def contrast(a, b):
    la, lb = lum(a), lum(b)
    if la < lb:
        la, lb = lb, la
    return (la + 0.05) / (lb + 0.05)


def light(name):
    return rgb(D['theme']['light']['base'][name])


def test_bl4868_muted_and_faint_meet_4_5_on_light_surfaces():
    for key in ('mut', 'faint'):
        fg = light(key)
        for surface in ('bg', 'side', 'panel', 'raised', 'overlay', 'window', 'sidebar'):
            bg = light(surface) if surface in ('bg', 'side', 'panel', 'raised', 'overlay') else rgb(D['theme']['light']['base'][surface])
            r = contrast(fg, bg)
            assert r >= 4.5, f'light {key}={fg} on {surface}={bg} is {r:.2f}:1'


def test_bl4868_warn_meets_4_5_on_raised_white():
    warn = light('warn')
    white = [255, 255, 255]
    r = contrast(warn, white)
    assert r >= 4.5, f'light warn={warn} on white is {r:.2f}:1'
    # the darker desktop band too (a control part needs 3:1, text 4.5:1 — hold 4.5 everywhere)
    r2 = contrast(warn, light('bg'))
    assert r2 >= 4.5, f'light warn on bg is {r2:.2f}:1'


def test_bl4868_gtk4_theme_light_block_matches_the_tokens():
    css = open(os.path.join(os.path.dirname(__file__), '..', '..',
               'themes', 'sankasi-gtk4', 'gtk-4.0', 'gtk.css')).read()
    light_block = css.split('@media (prefers-color-scheme: light)')[1]
    assert '@define-color sankasi_mut #596371;' in light_block, 'GTK4 light mut must match tokens.json'
    assert '@define-color sankasi_warning #A56812;' in light_block, 'GTK4 light warning must match tokens.json'
    assert '#737E8B' not in light_block and '#E67E22' not in light_block, 'old low-contrast light values must be gone'


if __name__ == '__main__':
    test_bl4868_muted_and_faint_meet_4_5_on_light_surfaces()
    test_bl4868_warn_meets_4_5_on_raised_white()
    test_bl4868_gtk4_theme_light_block_matches_the_tokens()
    print('ok')
