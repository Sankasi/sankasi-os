#!/usr/bin/env python3
"""Generate the Sankasi freedesktop icon theme (design/icon-theme/Sankasi).

Everything is drawn here from code (no third-party artwork):
  * colourful, layered app icons (scalable/apps, plus simplified 16/24 px variants),
  * symbolic UI icons on a 24 px grid, 1.5 px round stroke (-symbolic.svg),
  * a polished generic fallback app icon (application-x-executable and friends).
Run: python3 tools/icons/gen_icon_theme.py   (idempotent; rewrites the theme directory)
"""
import math
import os
import shutil

ROOT = os.path.normpath(os.path.join(os.path.dirname(__file__), "..", ".."))
OUT = os.environ.get("SANKASI_ICON_OUT") or os.path.join(ROOT, "design", "icon-theme", "Sankasi")

DARK = False   # set while writing the Sankasi-Dark variants

def mix(c, other, t):
    a = [int(c[i:i + 2], 16) for i in (1, 3, 5)]
    b = [int(other[i:i + 2], 16) for i in (1, 3, 5)]
    return "#" + "".join(f"{round(x + (y - x) * t):02X}" for x, y in zip(a, b))

# tiles that are light by nature get hand-picked dark tiles; the rest are the same hues, dimmed
DARK_TILES = {}

# ---------------------------------------------------------------- helpers
def squircle(x, y, w, h, n=5.0, steps=160):
    """Superellipse (macOS-like continuous corners) as an SVG path string."""
    cx, cy, a, b = x + w / 2, y + h / 2, w / 2, h / 2
    pts = []
    for i in range(steps):
        t = 2 * math.pi * i / steps
        c, s = math.cos(t), math.sin(t)
        px = cx + a * math.copysign(abs(c) ** (2 / n), c)
        py = cy + b * math.copysign(abs(s) ** (2 / n), s)
        pts.append(f"{px:.2f} {py:.2f}")
    return "M" + "L".join(pts) + "Z"

def lg(id_, c1, c2, x1=0, y1=0, x2=0, y2=1, mid=None):
    m = f'<stop offset="0.5" stop-color="{mid}"/>' if mid else ""
    return (f'<linearGradient id="{id_}" x1="{x1}" y1="{y1}" x2="{x2}" y2="{y2}">'
            f'<stop offset="0" stop-color="{c1}"/>{m}<stop offset="1" stop-color="{c2}"/></linearGradient>')

def gear_path(cx, cy, r_out, r_in, teeth=8, tooth=0.46):
    pts = []
    step = 2 * math.pi / teeth
    for i in range(teeth):
        a0 = i * step - math.pi / 2
        half = step * tooth / 2
        slope = step * 0.09
        for ang, r in ((a0 - half - slope, r_in), (a0 - half, r_out), (a0 + half, r_out), (a0 + half + slope, r_in)):
            pts.append((cx + r * math.cos(ang), cy + r * math.sin(ang)))
    return "M" + "L".join(f"{x:.2f} {y:.2f}" for x, y in pts) + "Z"

SQ = squircle(12, 12, 104, 104)       # full-detail tile
SQ_SMALL = squircle(3, 3, 122, 122)   # 16/24 px tile: fills the canvas, no shadow

# ---------------------------------------------------------------- tile builder
def tile_svg(name, top, bottom, glyph, defs="", small=False, dark_glyph_shadow=True):
    """A flat tile (BL4422, owner rule: flat, no gloss): the base colour gradient and the glyph in flat colours; the shadow, depth shade,
    gloss, rim light and glyph shadow drawn below are taken out again by flatten_icons.flatten."""
    return _flatten(_layered_tile_svg(name, top, bottom, glyph, defs, small, dark_glyph_shadow))

def _flatten(svg):
    import sys
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
    from flatten_icons import flatten
    return flatten(svg)

def _layered_tile_svg(name, top, bottom, glyph, defs="", small=False, dark_glyph_shadow=True):
    """Layered tile: shadow, base gradient, depth shade, gloss, rim light, glyph with soft shadow."""
    sq = SQ_SMALL if small else SQ
    if DARK:
        if name in DARK_TILES:
            top, bottom = DARK_TILES[name]
        else:
            top, bottom = mix(top, "#14171C", 0.30), mix(bottom, "#14171C", 0.42)
    d = [f'<path id="sq" d="{sq}"/>', lg("base", top, bottom), defs]
    d.append('<linearGradient id="shade" x1="0" y1="0" x2="0" y2="1"><stop offset="0.45" stop-color="#000" stop-opacity="0"/><stop offset="1" stop-color="#000" stop-opacity="0.22"/></linearGradient>')
    d.append(f'<radialGradient id="gloss" cx="0.5" cy="0" r="0.9" fx="0.5" fy="0"><stop offset="0" stop-color="#fff" stop-opacity="{0.28 if DARK else 0.50}"/><stop offset="0.55" stop-color="#fff" stop-opacity="0.06"/><stop offset="1" stop-color="#fff" stop-opacity="0"/></radialGradient>')
    d.append('<linearGradient id="rim" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#fff" stop-opacity="0.75"/><stop offset="0.5" stop-color="#fff" stop-opacity="0.05"/><stop offset="1" stop-color="#000" stop-opacity="0.25"/></linearGradient>')
    if not small:
        d.append('<filter id="tsh" x="-20%" y="-20%" width="140%" height="150%"><feGaussianBlur stdDeviation="3.2"/></filter>')
        d.append('<filter id="gsh" x="-20%" y="-20%" width="140%" height="150%"><feGaussianBlur stdDeviation="1.6"/></filter>')
    body = []
    if not small:
        body.append('<use href="#sq" transform="translate(0 3.5)" fill="#000" fill-opacity="0.38" filter="url(#tsh)"/>')
    body.append('<use href="#sq" fill="url(#base)"/>')
    body.append('<use href="#sq" fill="url(#shade)"/>')
    body.append('<clipPath id="clip"><use href="#sq"/></clipPath>')
    body.append('<g clip-path="url(#clip)"><ellipse cx="64" cy="14" rx="80" ry="52" fill="url(#gloss)"/></g>')
    body.append('<use href="#sq" fill="none" stroke="url(#rim)" stroke-width="1.2"/>' if not small else '<use href="#sq" fill="none" stroke="url(#rim)" stroke-width="2"/>')
    if not small and dark_glyph_shadow:
        body.append(f'<g transform="translate(0 2.2)" opacity="0.40" filter="url(#gsh)" style="mix-blend-mode:normal"><g fill="#000" stroke="none">{glyph_shadow(glyph)}</g></g>')
    body.append(f'<g>{glyph}</g>')
    return (f'<?xml version="1.0" encoding="UTF-8"?>\n<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 0 128 128" width="128" height="128">\n'
            f'<title>{name}</title>\n<defs>{"".join(d)}</defs>\n{"".join(body)}\n</svg>\n')

def glyph_shadow(glyph):
    # reuse the glyph geometry, flattened to black (gradients -> fill black, strokes kept as strokes)
    import re
    g = re.sub(r'fill="url\(#[^)]+\)"', 'fill="#000"', glyph)
    g = re.sub(r'stroke="url\(#[^)]+\)"', 'stroke="#000"', g)
    g = re.sub(r'fill="#[0-9a-fA-F]{3,6}"', 'fill="#000"', g)
    g = re.sub(r'stroke="#[0-9a-fA-F]{3,6}"', 'stroke="#000"', g)
    g = re.sub(r'(fill|stroke)-opacity="[^"]*"', '', g)
    return g

# ---------------------------------------------------------------- app glyphs (128 box)
def g_files():
    defs = (lg("fb", "#C97A10", "#9C5A06") + lg("ff", "#FFE08A", "#F5A524") + lg("fp", "#FFFFFF", "#DCE6F5") +
            lg("fl", "#FFFFFF", "#FFFFFF"))
    glyph = (
        '<path d="M26 40a7 7 0 0 1 7-7h20.5a6 6 0 0 1 4.6 2.2l4 4.8H95a7 7 0 0 1 7 7v38a7 7 0 0 1-7 7H33a7 7 0 0 1-7-7z" fill="url(#fb)"/>'
        '<g transform="rotate(-4 64 56)"><rect x="34" y="42" width="58" height="34" rx="3.5" fill="url(#fp)"/>'
        '<rect x="40" y="49" width="30" height="3.2" rx="1.6" fill="#5C7FB8" fill-opacity="0.55"/><rect x="40" y="56" width="42" height="3.2" rx="1.6" fill="#5C7FB8" fill-opacity="0.35"/></g>'
        '<path d="M24 58.5a6.5 6.5 0 0 1 6.5-6.5h67a6.5 6.5 0 0 1 6.5 6.5v28a7 7 0 0 1-7 7H31a7 7 0 0 1-7-7z" fill="url(#ff)"/>'
        '<path d="M30.5 52.5h67a6 6 0 0 1 5.8 4.5H24.7a6 6 0 0 1 5.8-4.5z" fill="#fff" fill-opacity="0.45"/>')
    return defs, glyph

def g_terminal():
    defs = lg("tg", "#7DFFC7", "#18C486") + lg("tw", "#0E1116", "#07090C") + lg("tb", "#2C323C", "#1A1E25")
    glyph = (
        '<rect x="21" y="29" width="86" height="70" rx="9" fill="url(#tw)" stroke="#5B6573" stroke-opacity="0.8" stroke-width="1.4"/>'
        '<path d="M21 38a9 9 0 0 1 9-9h68a9 9 0 0 1 9 9v5H21z" fill="url(#tb)"/>'
        '<circle cx="31" cy="36" r="2.6" fill="#FF6B57"/><circle cx="39.5" cy="36" r="2.6" fill="#FFC145"/><circle cx="48" cy="36" r="2.6" fill="#38D6A0"/>'
        '<path d="M35 55l15 11-15 11" fill="none" stroke="url(#tg)" stroke-width="7" stroke-linecap="round" stroke-linejoin="round"/>'
        '<rect x="58" y="79" width="26" height="6.5" rx="3.2" fill="url(#tg)"/>')
    return defs, glyph

def g_settings():
    # BL4422 (design/icons/tile-colors.json: glyph_color white on the slate tile; owner rule: flat, no gloss): a flat white gear, its hub the
    # tile's own slate
    hub = "#3B4657" if DARK else "#4B5A70"
    defs = ""
    glyph = (f'<path d="{gear_path(64, 64, 38, 29, 8)}" fill="#FFFFFF" fill-rule="evenodd"/>'
             f'<circle cx="64" cy="64" r="13.5" fill="{hub}"/>')
    return defs, glyph

def g_store():
    defs = lg("bg", "#FFFFFF", "#D9E0FF") + lg("bs", "#8A63FF", "#4C6BFF") + lg("hd", "#F2F4FF", "#B7C3FF")
    glyph = ('<path d="M47 52V45a17 17 0 0 1 34 0v7" fill="none" stroke="url(#hd)" stroke-width="6.5" stroke-linecap="round"/>'
             '<path d="M32 50a5 5 0 0 1 5-5h54a5 5 0 0 1 5 5l4 41a8 8 0 0 1-8 8.8H36a8 8 0 0 1-8-8.8z" fill="url(#bg)"/>'
             '<path d="M64 62l5.2 11.3 12.3 1.4-9.2 8.3 2.6 12.1L64 88.8l-10.9 6.3 2.6-12.1-9.2-8.3 12.3-1.4z" fill="url(#bs)" transform="translate(0 -3) scale(1)"/>')
    return defs, glyph

def g_welcome():
    defs = lg("sg", "#FFFFFF", "#FFE7C2") + lg("sg2", "#FFFFFF", "#FFD6C8")
    def star(cx, cy, r, f):
        k = r * 0.22
        return (f'<path d="M{cx} {cy-r}C{cx+k} {cy-k} {cx+k} {cy-k} {cx+r} {cy}C{cx+k} {cy+k} {cx+k} {cy+k} {cx} {cy+r}'
                f'C{cx-k} {cy+k} {cx-k} {cy+k} {cx-r} {cy}C{cx-k} {cy-k} {cx-k} {cy-k} {cx} {cy-r}z" fill="url(#{f})"/>')
    glyph = star(60, 66, 34, "sg") + star(94, 34, 12, "sg2") + star(97, 92, 8.5, "sg2")
    return defs, glyph

def g_installer():
    defs = lg("ia", "#FFFFFF", "#CFFBF1") + lg("it", "#EFFFFC", "#8FE6D6")
    glyph = ('<path d="M26 78h18a4 4 0 0 1 3.4 1.9l2.2 3.6a4 4 0 0 0 3.4 1.9h22a4 4 0 0 0 3.4-1.9l2.2-3.6A4 4 0 0 1 84 78h18v14a8 8 0 0 1-8 8H34a8 8 0 0 1-8-8z" fill="url(#it)"/>'
             '<path d="M26 78l8.5-17.5a6 6 0 0 1 5.4-3.4H88a6 6 0 0 1 5.4 3.4L102 78H84a4 4 0 0 0-3.400 1.900l-2.200 3.600a4 4 0 0 1-3.400 1.900H52a4 4 0 0 1-3.400-1.900l-2.200-3.600A4 4 0 0 0 43 78z" fill="#fff" fill-opacity="0.35"/>'
             '<path d="M56 24h16v26h14L64 76 42 50h14z" fill="url(#ia)"/>')
    return defs, glyph

def g_logs():
    # docs/design/icons/logs.svg (a page with a folded corner and three log lines) on the 128 canvas, white
    defs = lg("lg", "#FFFFFF", "#D9ECF7")
    glyph = ('<path d="M72 22H44a8 8 0 0 0-8 8v68a8 8 0 0 0 8 8h40a8 8 0 0 0 8-8V42z" fill="url(#lg)" fill-opacity="0.95"/>'
             '<path d="M72 22v20h20" fill="none" stroke="#0369A1" stroke-opacity="0.55" stroke-width="5" stroke-linejoin="round" stroke-linecap="round"/>'
             '<path d="M50 66h28M50 80h18M50 52h8" fill="none" stroke="#0369A1" stroke-width="6" stroke-linecap="round"/>')
    return defs, glyph

def g_text():
    hd = ("#6FA6FF", "#4B84F5") if DARK else ("#3F8CFF", "#2563EB")
    l1, l2 = ("#B9C4D8", "#8F9BB2") if DARK else ("#8A97AD", "#A5B0C2")
    defs = lg("pa", *hd) + lg("pen", "#FFC145", "#F08A24") + lg("pt", "#FFD9A0", "#F4B25A")
    glyph = ('<rect x="30" y="30" width="46" height="9" rx="4.5" fill="url(#pa)"/>'
             f'<rect x="30" y="48" width="68" height="5.5" rx="2.7" fill="{l1}"/><rect x="30" y="60" width="62" height="5.5" rx="2.7" fill="{l2}"/>'
             f'<rect x="30" y="72" width="46" height="5.5" rx="2.7" fill="{l2}"/>'
             '<g transform="rotate(40 94 90)"><rect x="88" y="66" width="12" height="38" rx="2.5" fill="url(#pen)"/><path d="M88 104h12l-6 12z" fill="url(#pt)"/><path d="M92 112h4l-2 4z" fill="#3A2A18"/>'
             '<rect x="88" y="66" width="12" height="6" rx="2" fill="#fff" fill-opacity="0.45"/></g>')
    return defs, glyph

def g_monitor():
    defs = (lg("ln", "#FF6B57", "#FFC145", 0, 0, 1, 0, mid="#FFC145") +
            '<linearGradient id="lnx" x1="0" y1="0" x2="1" y2="0"><stop offset="0" stop-color="#FF6B57"/><stop offset="0.55" stop-color="#FFC145"/><stop offset="1" stop-color="#38D6A0"/></linearGradient>' +
            '<linearGradient id="ar" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#38D6A0" stop-opacity="0.55"/><stop offset="1" stop-color="#38D6A0" stop-opacity="0"/></linearGradient>')
    pts = "24,86 40,86 48,60 58,92 70,44 80,70 88,58 104,58"
    glyph = ('<clipPath id="pan"><rect x="20" y="28" width="88" height="74" rx="10"/></clipPath>'
             '<rect x="20" y="28" width="88" height="74" rx="10" fill="#fff" fill-opacity="0.07" stroke="#fff" stroke-opacity="0.18" stroke-width="1.2"/>'
             '<g clip-path="url(#pan)"><g stroke="#fff" stroke-opacity="0.12" stroke-width="1.2"><path d="M20 46h88M20 64h88M20 82h88M44 28v74M68 28v74M92 28v74"/></g>'
             f'<path d="M20,102 L20,86 L{pts.replace(" "," L")} L108,58 L108,102z" fill="url(#ar)"/>'
             f'<path d="M20,86 L{pts.replace(" "," L")} L108,58" fill="none" stroke="url(#lnx)" stroke-width="5.5" stroke-linecap="round" stroke-linejoin="round"/></g>')
    return defs, glyph

def g_notifications():
    defs = lg("bl", "#FFFFFF", "#FFD3D3") + lg("bc", "#FFFFFF", "#FFB6B6")
    glyph = ('<path d="M64 26a5 5 0 0 1 5 5v1.6A25 25 0 0 1 89 57v15l7 10.5a3 3 0 0 1-2.5 4.5h-59A3 3 0 0 1 32 82.500L39 72V57a25 25 0 0 1 20-24.400V31a5 5 0 0 1 5-5z" fill="url(#bl)"/>'
             '<path d="M52 96h24a12 12 0 0 1-24 0z" fill="url(#bc)"/>')
    return defs, glyph

def g_screenshot():
    defs = lg("sa", "#FFFFFF", "#FFD6E6")
    glyph = ('<g fill="none" stroke="url(#sa)" stroke-width="7" stroke-linecap="round" stroke-linejoin="round">'
             '<path d="M28 48V38a10 10 0 0 1 10-10h10M80 28h10a10 10 0 0 1 10 10v10M100 80v10a10 10 0 0 1-10 10H80M48 100H38a10 10 0 0 1-10-10V80"/></g>'
             '<circle cx="64" cy="64" r="13" fill="url(#sa)"/><circle cx="64" cy="64" r="13" fill="none" stroke="#E2447D" stroke-opacity="0.35" stroke-width="2"/>')
    return defs, glyph

def g_update():
    defs = lg("ua", "#FFFFFF", "#D6F7D0")
    glyph = ('<g fill="none" stroke="url(#ua)" stroke-width="8" stroke-linecap="round">'
             '<path d="M33.5 58A31 31 0 0 1 86 41"/><path d="M94.500 70A31 31 0 0 1 42 87"/></g>'
             '<path d="M97 26l1 26-24-5z" fill="url(#ua)" stroke="url(#ua)" stroke-width="4" stroke-linejoin="round"/>'
             '<path d="M31 102l-1-26 24 5z" fill="url(#ua)" stroke="url(#ua)" stroke-width="4" stroke-linejoin="round"/>')
    return defs, glyph

def g_auth():
    defs = lg("ha", "#FFFFFF", "#D3DCEB") + lg("hk", "#4B5A74", "#2A3345")
    glyph = ('<path d="M64 24l32 12v24c0 20-13.500 35-32 44-18.500-9-32-24-32-44V36z" fill="url(#ha)"/>'
             '<path d="M64 24l32 12v24c0 20-13.500 35-32 44z" fill="#fff" fill-opacity="0.35"/>'
             '<circle cx="64" cy="58" r="9" fill="url(#hk)"/><path d="M60 62h8l3 20H57z" fill="url(#hk)"/>')
    return defs, glyph

def g_launcher():
    defs = lg("la", "#FFFFFF", "#DCE6F5")
    sq = "".join(f'<rect x="{x}" y="{y}" width="19" height="19" rx="5.5" fill="url(#la)"/>' for y in (30, 54.5, 79) for x in (30, 54.5, 79))
    return defs, sq

def g_browser():
    defs = lg("br", "#5CC0FF", "#2563EB") + lg("bw", "#FFFFFF", "#E8F0FE") + lg("ba", "#FF93B6", "#DC3F7C")
    glyph = (
        '<rect x="22" y="30" width="84" height="68" rx="10" fill="url(#bw)" stroke="#B0BEC5" stroke-opacity="0.5" stroke-width="1.2"/>'
        '<path d="M22 40a10 10 0 0 1 10-10h64a10 10 0 0 1 10 10v4H22z" fill="url(#br)"/>'
        '<circle cx="32" cy="37" r="2.8" fill="#FF6B57"/><circle cx="41" cy="37" r="2.8" fill="#FFC145"/><circle cx="50" cy="37" r="2.8" fill="#38D6A0"/>'
        '<rect x="60" y="34" width="38" height="6" rx="3" fill="#fff" fill-opacity="0.35"/>'
        '<g transform="translate(64 72)"><circle r="22" fill="none" stroke="url(#br)" stroke-width="4.5"/>'
        '<ellipse rx="22" ry="9" fill="none" stroke="url(#br)" stroke-width="3.5"/>'
        '<ellipse rx="9" ry="22" fill="none" stroke="url(#br)" stroke-width="3.5"/>'
        '<path d="M-22 0h44M0-22v44" stroke="url(#br)" stroke-width="2.5"/></g>')
    return defs, glyph

def g_mail():
    defs = lg("mb", "#5CC0FF", "#1F6FE5") + lg("me", "#FFFFFF", "#DCE6F5")
    glyph = (
        '<rect x="22" y="34" width="84" height="60" rx="10" fill="url(#mb)"/>'
        '<path d="M22 44l42 28 42-28" fill="none" stroke="#fff" stroke-width="5.5" stroke-linecap="round" stroke-linejoin="round" stroke-opacity="0.9"/>'
        '<path d="M22 44v40a10 10 0 0 0 10 10h64a10 10 0 0 0 10-10V44" fill="none" stroke="#fff" stroke-width="1.5" stroke-opacity="0.25"/>'
        '<rect x="30" y="34" width="68" height="8" rx="4" fill="url(#me)" fill-opacity="0.3"/>')
    return defs, glyph

def g_calendar():
    defs = lg("cb", "#FF6B57", "#D0214A") + lg("cw", "#FFFFFF", "#F5F5F5") + lg("ch", "#FF9E8E", "#FF6B57")
    glyph = (
        '<rect x="26" y="34" width="76" height="66" rx="10" fill="url(#cw)"/>'
        '<path d="M26 44a10 10 0 0 1 10-10h56a10 10 0 0 1 10 10v10H26z" fill="url(#cb)"/>'
        '<rect x="40" y="28" width="6" height="14" rx="3" fill="url(#ch)"/><rect x="82" y="28" width="6" height="14" rx="3" fill="url(#ch)"/>'
        # BL4792: a flat vector date grid instead of <text> glyphs, which render rough and depend on the machine's fonts
        + '<g fill="#D0214A">'
        + ''.join(f'<rect x="{x}" y="{y}" width="9" height="9" rx="2.5"/>'
                  for y in (62, 78, 94) for x in (36, 52, 68, 84))
        + '</g>')
    return defs, glyph

# BL9790: Sankasi web apps (YouTube, Teams) — flat brand-coloured tiles with a white glyph.
def g_youtube():
    defs = lg("yt", "#FF3D3D", "#CC0000") + lg("yw", "#FFFFFF", "#F2F2F2")
    glyph = (
        '<rect x="24" y="38" width="80" height="52" rx="14" fill="url(#yw)"/>'
        '<path d="M56 52l26 12-26 12z" fill="url(#yt)"/>')
    return defs, glyph

def g_teams():
    defs = lg("tm", "#7B83EB", "#464775") + lg("tw", "#FFFFFF", "#EDEFF9")
    glyph = (
        '<rect x="38" y="40" width="52" height="11" rx="3" fill="url(#tw)"/>'
        '<rect x="58" y="40" width="12" height="50" rx="3" fill="url(#tw)"/>'
        '<circle cx="92" cy="52" r="9" fill="url(#tw)" fill-opacity="0.85"/>'
        '<path d="M84 64a8 8 0 0 1 16 0v18a8 8 0 0 1-16 0z" fill="url(#tw)" fill-opacity="0.85"/>')
    return defs, glyph

def g_docs():
    defs = lg("db", "#4B84F5", "#2563EB") + lg("dp", "#FFFFFF", "#E8F0FE") + lg("dl", "#B0C4E8", "#8AA0CC")
    glyph = (
        '<path d="M34 26h38l22 22v48a8 8 0 0 1-8 8H34a8 8 0 0 1-8-8V34a8 8 0 0 1 8-8z" fill="url(#dp)"/>'
        '<path d="M72 26v16a6 6 0 0 0 6 6h16z" fill="url(#db)" fill-opacity="0.35"/>'
        '<rect x="36" y="60" width="48" height="5" rx="2.5" fill="url(#dl)"/>'
        '<rect x="36" y="71" width="40" height="5" rx="2.5" fill="url(#dl)" fill-opacity="0.7"/>'
        '<rect x="36" y="82" width="32" height="5" rx="2.5" fill="url(#dl)" fill-opacity="0.5"/>'
        '<rect x="36" y="38" width="24" height="12" rx="3" fill="url(#db)"/>')
    return defs, glyph

def g_sheets():
    defs = lg("sb", "#2FB56A", "#178A40") + lg("sp", "#FFFFFF", "#E8F5E9") + lg("sg", "#A0D8B8", "#6BBF8A")
    glyph = (
        '<path d="M34 26h38l22 22v48a8 8 0 0 1-8 8H34a8 8 0 0 1-8-8V34a8 8 0 0 1 8-8z" fill="url(#sp)"/>'
        '<path d="M72 26v16a6 6 0 0 0 6 6h16z" fill="url(#sb)" fill-opacity="0.35"/>'
        '<g stroke="url(#sg)" stroke-width="2.5" fill="none">'
        '<rect x="34" y="54" width="56" height="36" rx="3"/>'
        '<path d="M34 66h56M34 78h56M52 54v36M70 54v36"/></g>'
        '<rect x="34" y="38" width="24" height="12" rx="3" fill="url(#sb)"/>')
    return defs, glyph

def g_code():
    defs = lg("cb2", "#2C3E6B", "#0F1628") + lg("ce", "#7DFFC7", "#18C486") + lg("cy", "#FFC145", "#F08A24")
    glyph = (
        '<rect x="22" y="28" width="84" height="72" rx="10" fill="url(#cb2)"/>'
        '<path d="M22 38a10 10 0 0 1 10-10h64a10 10 0 0 1 10 10v4H22z" fill="#1A2035"/>'
        '<circle cx="32" cy="35" r="2.6" fill="#FF6B57"/><circle cx="40.5" cy="35" r="2.6" fill="#FFC145"/><circle cx="49" cy="35" r="2.6" fill="#38D6A0"/>'
        '<g fill="none" stroke-linecap="round" stroke-linejoin="round">'
        '<path d="M44 58L32 68l12 10" stroke="url(#ce)" stroke-width="5.5"/>'
        '<path d="M84 58l12 10-12 10" stroke="url(#ce)" stroke-width="5.5"/>'
        '<path d="M70 52L58 84" stroke="url(#cy)" stroke-width="5"/>'
        '</g>')
    return defs, glyph

def g_generic():
    defs = lg("ga", "#FFFFFF", "#DDE4EF") + lg("gb", "#FF7A5C", "#E8453C")
    glyph = ('<rect x="30" y="30" width="30" height="30" rx="8" fill="url(#ga)"/><rect x="68" y="30" width="30" height="30" rx="8" fill="url(#ga)" fill-opacity="0.85"/>'
             '<rect x="30" y="68" width="30" height="30" rx="8" fill="url(#ga)" fill-opacity="0.85"/><rect x="68" y="68" width="30" height="30" rx="8" fill="url(#gb)"/>'
             '<path d="M30 38a8 8 0 0 1 8-8h14a8 8 0 0 1 8 8v2H30z" fill="#fff" fill-opacity="0.45"/>')
    return defs, glyph


# ---- category tiles: what an application without artwork of its own (or with legacy art) gets, by its main category ----
def _w():
    return lg("cw", "#FFFFFF", "#DCE4F2")

def g_cat_game():
    return _w(), ('<path d="M34 50h60a14 14 0 0 1 13.600 10.600l4.600 18.400a11 11 0 0 1-19.200 9.600L86 78H42l-7 10.600a11 11 0 0 1-19.200-9.600l4.600-18.400A14 14 0 0 1 34 50z" fill="url(#cw)"/>'
                  '<path d="M44 58v16M36 66h16" stroke="#4B3FD8" stroke-width="5" stroke-linecap="round" fill="none"/>'
                  '<circle cx="84" cy="62" r="4.500" fill="#4B3FD8"/><circle cx="94" cy="70" r="4.500" fill="#4B3FD8" fill-opacity="0.65"/>')

def g_cat_science():
    return _w(), ('<g fill="none" stroke="url(#cw)" stroke-width="5.500">'
                  '<ellipse cx="64" cy="64" rx="38" ry="14"/><ellipse cx="64" cy="64" rx="38" ry="14" transform="rotate(60 64 64)"/>'
                  '<ellipse cx="64" cy="64" rx="38" ry="14" transform="rotate(-60 64 64)"/></g><circle cx="64" cy="64" r="8" fill="url(#cw)"/>')

def g_cat_utility():
    return _w(), ('<path d="M52 44v-4a6 6 0 0 1 6-6h12a6 6 0 0 1 6 6v4" fill="none" stroke="url(#cw)" stroke-width="6" stroke-linecap="round"/>'
                  '<rect x="26" y="44" width="76" height="46" rx="9" fill="url(#cw)"/><path d="M26 64h76" stroke="#3B4D6B" stroke-opacity="0.35" stroke-width="3"/>'
                  '<rect x="55" y="58" width="18" height="14" rx="4" fill="#3B4D6B"/>')

def g_cat_development():
    return _w(), ('<g fill="none" stroke="url(#cw)" stroke-width="9" stroke-linecap="round" stroke-linejoin="round">'
                  '<path d="M46 44L26 64l20 20M82 44l20 20-20 20M70 36L58 92"/></g>')

def g_cat_multimedia():
    return _w(), ('<circle cx="64" cy="64" r="36" fill="none" stroke="url(#cw)" stroke-width="7"/>'
                  '<path d="M55 47l26 17-26 17z" fill="url(#cw)" stroke="url(#cw)" stroke-width="5" stroke-linejoin="round"/>')

def g_cat_graphics():
    return _w(), ('<rect x="26" y="32" width="76" height="64" rx="9" fill="none" stroke="url(#cw)" stroke-width="6"/>'
                  '<circle cx="82" cy="52" r="7" fill="url(#cw)"/><path d="M30 90l24-26 16 16 10-9 18 19" fill="url(#cw)" stroke="url(#cw)" stroke-width="3" stroke-linejoin="round"/>')

def g_cat_network():
    return _w(), ('<g fill="none" stroke="url(#cw)" stroke-width="6" stroke-linecap="round"><circle cx="64" cy="64" r="36"/>'
                  '<path d="M28 64h72M64 28c14 14 14 58 0 72M64 28c-14 14-14 58 0 72"/></g>')

def g_cat_office():
    return _w(), ('<path d="M40 28h34l22 22v44a8 8 0 0 1-8 8H40a8 8 0 0 1-8-8V36a8 8 0 0 1 8-8z" fill="url(#cw)"/><path d="M74 28v16a6 6 0 0 0 6 6h16z" fill="#2F62E0" fill-opacity="0.35"/>'
                  '<g fill="#2F62E0"><rect x="42" y="62" width="36" height="5" rx="2.500"/><rect x="42" y="73" width="30" height="5" rx="2.500" fill-opacity="0.7"/><rect x="42" y="84" width="22" height="5" rx="2.500" fill-opacity="0.5"/></g>')

def g_cat_education():
    return _w(), ('<path d="M64 36L22 56l42 20 42-20z" fill="url(#cw)"/><path d="M40 68v14c0 6 11 12 24 12s24-6 24-12V68L64 78z" fill="url(#cw)" fill-opacity="0.85"/>'
                  '<path d="M99 61v21" stroke="url(#cw)" stroke-width="5" stroke-linecap="round"/><circle cx="99" cy="87" r="5.500" fill="url(#cw)"/>')

def g_cat_system():
    pins = "".join(f'<rect x="{x}" y="24" width="6" height="14" rx="2" /><rect x="{x}" y="90" width="6" height="14" rx="2"/>' for x in (44, 61, 78)) + \
           "".join(f'<rect x="24" y="{y}" width="14" height="6" rx="2"/><rect x="90" y="{y}" width="14" height="6" rx="2"/>' for y in (44, 61, 78))
    return _w(), (f'<g fill="url(#cw)">{pins}<rect x="36" y="36" width="56" height="56" rx="11"/></g>'
                  '<rect x="50" y="50" width="28" height="28" rx="6" fill="#434D5F"/>')

# BL4422 (owner rule: flat icons, no gloss; design/icons/tile-colors.json: a saturated tile with a WHITE glyph): Files, Text, Welcome and
# Installer in white on their tiles (the tile colours: Files the "files" entry; Text, Welcome, Installer the design team's pick, /srv/sankasi/design-review/bl4422-tiles-2015/spec.md)
def g_files():
    glyph = ('<path d="M26 40a7 7 0 0 1 7-7h20.5a6 6 0 0 1 4.6 2.2l4 4.8H95a7 7 0 0 1 7 7v38a7 7 0 0 1-7 7H33a7 7 0 0 1-7-7z" fill="#FFFFFF" fill-opacity="0.55"/>'
             '<path d="M24 58.5a6.5 6.5 0 0 1 6.5-6.5h67a6.5 6.5 0 0 1 6.5 6.5v28a7 7 0 0 1-7 7H31a7 7 0 0 1-7-7z" fill="#FFFFFF"/>')
    return "", glyph

def g_text():
    glyph = ('<rect x="30" y="30" width="46" height="9" rx="4.5" fill="#FFFFFF"/>'
             '<rect x="30" y="48" width="68" height="5.5" rx="2.7" fill="#FFFFFF" fill-opacity="0.85"/><rect x="30" y="60" width="62" height="5.5" rx="2.7" fill="#FFFFFF" fill-opacity="0.85"/>'
             '<rect x="30" y="72" width="46" height="5.5" rx="2.7" fill="#FFFFFF" fill-opacity="0.85"/>'
             '<g transform="rotate(40 94 90)"><rect x="88" y="66" width="12" height="38" rx="2.5" fill="#FFFFFF"/><path d="M88 104h12l-6 12z" fill="#FFFFFF"/></g>')
    return "", glyph

def g_welcome():
    def star(cx, cy, r):
        k = r * 0.22
        return (f'<path d="M{cx} {cy-r}C{cx+k} {cy-k} {cx+k} {cy-k} {cx+r} {cy}C{cx+k} {cy+k} {cx+k} {cy+k} {cx} {cy+r}'
                f'C{cx-k} {cy+k} {cx-k} {cy+k} {cx-r} {cy}C{cx-k} {cy-k} {cx-k} {cy-k} {cx} {cy-r}z" fill="#FFFFFF"/>')
    return "", star(60, 66, 34) + star(94, 34, 12) + star(97, 92, 8.5)

def g_installer():
    glyph = ('<path d="M26 78h18a4 4 0 0 1 3.4 1.9l2.2 3.6a4 4 0 0 0 3.4 1.9h22a4 4 0 0 0 3.4-1.9l2.2-3.6A4 4 0 0 1 84 78h18v14a8 8 0 0 1-8 8H34a8 8 0 0 1-8-8z" fill="#FFFFFF"/>'
             '<path d="M56 24h16v26h14L64 76 42 50h14z" fill="#FFFFFF"/>')
    return "", glyph

# BL4422 follow-up (coordinator): Terminal and Store follow their design/icons/tile-colors.json entries too, white glyphs
def g_terminal():
    glyph = ('<rect x="21" y="29" width="86" height="70" rx="9" fill="none" stroke="#FFFFFF" stroke-width="5"/>'
             '<path d="M37 53l14 11-14 11" fill="none" stroke="#FFFFFF" stroke-width="7" stroke-linecap="round" stroke-linejoin="round"/>'
             '<rect x="58" y="77" width="26" height="6.5" rx="3.2" fill="#FFFFFF"/>')
    return "", glyph

def g_store():
    glyph = ('<path d="M47 52V45a17 17 0 0 1 34 0v7" fill="none" stroke="#FFFFFF" stroke-width="6.5" stroke-linecap="round"/>'
             '<path d="M32 50a5 5 0 0 1 5-5h54a5 5 0 0 1 5 5l4 41a8 8 0 0 1-8 8.8H36a8 8 0 0 1-8-8.8z" fill="#FFFFFF"/>'
             '<path d="M64 62l5.2 11.3 12.3 1.4-9.2 8.3 2.6 12.1L64 88.8l-10.9 6.3 2.6-12.1-9.2-8.3 12.3-1.4z" fill="#C8102F" transform="translate(0 -3) scale(1)"/>')
    return "", glyph

# BL4444 (design apps review 5 Dec: "blank app squares"): Camera, Clock, Image Viewer, Maps, Music, Photos and Weather had a letter on a flat square
# (hand-added) or no icon at all. Each is now the family's flat white glyph on its design/icons/tile-colors.json tile, like Files and Terminal.
def _tc(app):
    import json
    with open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "design", "icons", "tile-colors.json")) as f:
        t = json.load(f)["apps"][app]
    return t["top"], t["bottom"]

def g_camera():
    # a body with a viewfinder bump; the lens is a hole through it (so it shows the tile), with a white centre
    glyph = ('<path fill-rule="evenodd" fill="#FFFFFF" d="M36 38l5-8a6 6 0 0 1 5-3h36a6 6 0 0 1 5 3l5 8h5a10 10 0 0 1 10 10v38a10 10 0 0 1-10 10H26a10 10 0 0 1-10-10V48a10 10 0 0 1 10-10zM64 52a19 19 0 1 0 0.01 0z"/>'
             '<circle cx="64" cy="71" r="9" fill="#FFFFFF"/>')
    return "", glyph

def g_clock():
    glyph = ('<circle cx="64" cy="64" r="36" fill="none" stroke="#FFFFFF" stroke-width="8"/>'
             '<path d="M64 42v23l16 10" fill="none" stroke="#FFFFFF" stroke-width="8" stroke-linecap="round" stroke-linejoin="round"/>')
    return "", glyph

def g_image_viewer():
    glyph = ('<rect x="23" y="29" width="82" height="70" rx="11" fill="none" stroke="#FFFFFF" stroke-width="7"/>'
             '<circle cx="82" cy="52" r="8" fill="#FFFFFF"/>'
             '<path d="M27 90l23-28a4 4 0 0 1 6 0l15 18 8-9a4 4 0 0 1 6 0l15 19v1a8 8 0 0 1-8 8H35a8 8 0 0 1-8-8z" fill="#FFFFFF"/>')
    return "", glyph

def g_photos():
    # eight flat petals (one translucent white each: where they overlap the tone deepens, no gradient)
    petals = "".join(f'<ellipse cx="64" cy="40" rx="12" ry="22" transform="rotate({a} 64 64)" fill="#FFFFFF" fill-opacity="0.72"/>' for a in range(0, 360, 45))
    return "", petals

def g_maps():
    # a pin (the dot is a hole through it) over a ground bar
    glyph = ('<path fill-rule="evenodd" fill="#FFFFFF" d="M64 20c-17 0-30 13-30 30 0 22 30 50 30 50s30-28 30-50c0-17-13-30-30-30zM64 40a10 10 0 1 1-.01 0z"/>'
             '<rect x="34" y="105" width="60" height="7" rx="3.5" fill="#FFFFFF" fill-opacity="0.85"/>')
    return "", glyph

def g_weather():
    rays = "".join(f'<path d="M86 {y0}v{L}" stroke="#FFFFFF" stroke-width="5" stroke-linecap="round" transform="rotate({a} 86 38)"/>' for a in range(0, 360, 45) for y0, L in ((15, 6),))
    glyph = (f'<circle cx="86" cy="38" r="12" fill="#FFFFFF"/>{rays}'
             '<path d="M38 100a18 18 0 0 1-2-35.9 24 24 0 0 1 46 5.4A15 15 0 0 1 84 100z" fill="#FFFFFF"/>')
    return "", glyph

def g_music():
    glyph = ('<ellipse cx="45" cy="92" rx="13" ry="11" fill="#FFFFFF" transform="rotate(-18 45 92)"/>'
             '<ellipse cx="85" cy="84" rx="13" ry="11" fill="#FFFFFF" transform="rotate(-18 85 84)"/>'
             '<rect x="54" y="36" width="8" height="54" rx="2" fill="#FFFFFF"/><rect x="94" y="28" width="8" height="54" rx="2" fill="#FFFFFF"/>'
             '<path d="M54 36l48-12v16L54 52z" fill="#FFFFFF"/>')
    return "", glyph

def g_keyboard():
    # a keyboard whose keys are holes through it, so they show the tile: three rows of keys with the space bar in the last
    def key(x, y, w=8):
        return f"M{x} {y}h{w}v8h-{w}z"
    keys = "".join(key(x, 49) for x in (30, 45, 60, 75, 90)) + "".join(key(x, 62) for x in (30, 45, 60, 75, 90)) + key(30, 75) + key(45, 75, 38) + key(90, 75)
    glyph = f'<path fill-rule="evenodd" fill="#FFFFFF" d="M30 38h68a10 10 0 0 1 10 10v36a10 10 0 0 1-10 10H30a10 10 0 0 1-10-10V48a10 10 0 0 1 10-10z{keys}"/>'
    return "", glyph

APPS = {
    # name: (top, bottom, glyph fn, aliases)
    "sankasi-files":          ("#1E6FF4", "#1D4ED8", g_files, ["system-file-manager", "org.sankasi.Files"]),
    "sankasi-terminal":       ("#475569", "#1E293B", g_terminal, ["utilities-terminal", "org.sankasi.Terminal", "xterm", "xterm-color", "uxterm", "mini.xterm", "filled-xterm", "zutty", "foot", "kitty", "alacritty"]),
    # BL4422: the owner's tile colours (design/icons/tile-colors.json "settings": slate, white glyph); it was a light metallic grey
    "sankasi-settings":       ("#64748B", "#334155", g_settings, ["preferences-system", "org.sankasi.Settings"]),
    "sankasi-store":          ("#E00C31", "#BE123C", g_store, ["system-software-install", "org.sankasi.Store"]),
    "sankasi-welcome":        ("#21804F", "#17663D", g_welcome, ["help-about", "org.sankasi.Welcome"]),
    "sankasi-installer":      ("#087F8C", "#086672", g_installer, ["system-installer", "org.sankasi.Installer"]),
    "sankasi-camera":         (*_tc("camera"), g_camera, ["org.sankasi.Camera"]),
    "sankasi-clock":          (*_tc("clock"), g_clock, ["org.sankasi.Clock"]),
    "sankasi-image-viewer":   (*_tc("image-viewer"), g_image_viewer, ["org.sankasi.ImageViewer"]),
    "sankasi-maps":           (*_tc("maps"), g_maps, ["org.sankasi.Maps"]),
    "sankasi-music":          (*_tc("music"), g_music, ["org.sankasi.Music"]),
    "sankasi-keyboard":       (*_tc("keyboard"), g_keyboard, ["org.sankasi.Keyboard"]),
    "sankasi-photos":         (*_tc("photos"), g_photos, ["org.sankasi.Photos"]),
    "sankasi-weather":        (*_tc("weather"), g_weather, ["org.sankasi.Weather"]),
    "sankasi-text":           ("#9B4C35", "#7F3D2D", g_text, ["accessories-text-editor", "org.sankasi.Text", "gvim", "vim", "nvim", "nano", "text-editor"]),
    "sankasi-system-monitor": ("#3A4254", "#0F1218", g_monitor, ["utilities-system-monitor", "org.sankasi.SystemMonitor", "htop", "btop", "bpytop", "top"]),
    "sankasi-logs-viewer":    ("#0A79AB", "#0369A1", g_logs, ["utilities-log-viewer", "org.sankasi.LogsViewer"]),
    "sankasi-notifications":  ("#FF6670", "#D0214A", g_notifications, ["preferences-system-notifications", "org.sankasi.Notifications"]),
    "sankasi-screenshot":     ("#FF93B6", "#DC3F7C", g_screenshot, ["applets-screenshooter", "org.sankasi.Screenshot"]),
    "sankasi-update-checker": ("#7FDC6E", "#23994A", g_update, ["system-software-update", "software-update-available"]),
    "sankasi-authentication": ("#8BA0C4", "#37476A", g_auth, ["dialog-password", "org.sankasi.PolkitAgent"]),
    "sankasi-launcher":       ("#6E8AA8", "#2C3E55", g_launcher, ["view-app-grid", "org.sankasi.Launcher"]),
    "sankasi-category-game":        ("#9A87FF", "#4B3FD8", g_cat_game, ["applications-games", "category-game"]),
    "sankasi-category-science":     ("#41D9CA", "#0F8E96", g_cat_science, ["applications-science", "category-science"]),
    "sankasi-category-utility":     ("#86A0C4", "#3B4D6B", g_cat_utility, ["applications-utilities", "category-utility"]),
    "sankasi-category-development":  ("#4FD9A0", "#12865F", g_cat_development, ["applications-development", "category-development"]),
    "sankasi-category-multimedia":   ("#FF8A78", "#D9344A", g_cat_multimedia, ["applications-multimedia", "applications-audio", "applications-video", "category-multimedia"]),
    "sankasi-category-graphics":     ("#FFAA55", "#E2502C", g_cat_graphics, ["applications-graphics", "category-graphics", "display-im7.q16", "display-im6.q16", "display-im7", "display-im6", "imagemagick", "ImageMagick"]),
    "sankasi-category-network":      ("#5CBBFF", "#2C5BE0", g_cat_network, ["applications-internet", "applications-network", "category-network"]),
    "sankasi-category-office":       ("#6FA6FF", "#2F62E0", g_cat_office, ["applications-office", "category-office"]),
    "sankasi-category-education":    ("#FFCB52", "#E08A12", g_cat_education, ["applications-education", "category-education"]),
    "sankasi-category-system":       ("#97A2B6", "#434D5F", g_cat_system, ["applications-system", "category-system", "nvidia-settings", "nvidia-settings-icon", "gpu", "cpu"]),
    "sankasi-browser":        ("#5CC0FF", "#2563EB", g_browser, ["web-browser", "browser", "internet-web-browser"]),
    # BL9790: Sankasi web apps — own Chrome profile + StartupWMClass; the bar resolves these tiles by class.
    "sankasi-youtube":        ("#FF3D3D", "#CC0000", g_youtube, ["youtube", "org.sankasi.YouTube"]),
    "sankasi-teams":          ("#7B83EB", "#464775", g_teams, ["teams", "microsoft-teams", "org.sankasi.Teams"]),
    "sankasi-mail":           ("#5CC0FF", "#1F6FE5", g_mail, ["mail", "email", "internet-mail", "emblem-mail"]),
    "sankasi-calendar":       ("#FF6B57", "#D0214A", g_calendar, ["office-calendar", "x-office-calendar", "calendar"]),
    "sankasi-docs":           ("#4B84F5", "#2563EB", g_docs, ["x-office-document", "document", "text-plain"]),
    "sankasi-sheets":         ("#2FB56A", "#178A40", g_sheets, ["x-office-spreadsheet", "spreadsheet"]),
    "sankasi-code":           ("#2C3E6B", "#0F1628", g_code, ["code", "text-x-source", "applications-development"]),
    "sankasi-generic-app":    ("#A9B4C6", "#5B6A82", g_generic, ["application-x-executable", "application-default-icon", "application-x-generic"]),
}

# ---------------------------------------------------------------- symbolic icons (24 grid, 1.5 stroke)
FG = "#bebebe"
def dots(*pts):
    return "".join(f'<path d="M{x} {y}h.01"/>' for x, y in pts)

def fdot(x, y, r=1.1):
    return f'<circle cx="{x}" cy="{y}" r="{r}" fill="{FG}" stroke="none"/>'

SPK = '<path d="M4 9.5h3.2L12 5.5v13l-4.8-4H4z"/>'
WIFI = ['<path d="M3 9.2a13.5 13.5 0 0 1 18 0"/>', '<path d="M6 12.8a9 9 0 0 1 12 0"/>', '<path d="M9 16.2a4.4 4.4 0 0 1 6 0"/>']
BAT = '<rect x="2.5" y="7" width="17" height="10" rx="2.6"/><path d="M22 10.3v3.4"/>'
def batfill(w):
    return f'<rect x="4.7" y="9.2" width="{w}" height="5.6" rx="1.1" fill="{FG}" stroke="none"/>'
FOLDER = '<path d="M3 7.2a2.6 2.6 0 0 1 2.6-2.6h3.3a2 2 0 0 1 1.5.7L11.9 7h6.5A2.6 2.6 0 0 1 21 9.6v7.8a2.6 2.6 0 0 1-2.6 2.6H5.6A2.6 2.6 0 0 1 3 17.4z"/>'
BELL = '<path d="M6 16.5V11a6 6 0 0 1 12 0v5.5l1.6 2H4.4z"/><path d="M10 21h4"/>'

# name: (context, body, aliases)
SYM = {
 # --- system / power
 "system-shutdown": ("actions", '<path d="M12 3.2v8.3"/><path d="M6.6 6.7a8.4 8.4 0 1 0 10.8 0"/>', ["power", "system-shutdown", "application-exit"]),
 "system-reboot": ("actions", '<path d="M19.3 12a7.3 7.3 0 1 1-2.2-5.2"/><path d="M18.6 3.8v4.3h-4.3"/>', ["system-restart", "view-refresh-restart", "restart", "refresh-cw"]),
 "system-suspend": ("actions", '<path d="M19.8 14.6A8.4 8.4 0 1 1 9.4 4.2a7 7 0 0 0 10.4 10.4z"/>', ["suspend", "sleep", "weather-clear-night", "moon"]),
 "system-lock-screen": ("actions", '<rect x="5" y="10.5" width="14" height="10" rx="2.6"/><path d="M8 10.5V8a4 4 0 0 1 8 0v2.5"/><path d="M12 14.6v2"/>', ["lock", "changes-prevent"]),
 "system-log-out": ("actions", '<path d="M10 4H6.6A2.6 2.6 0 0 0 4 6.6v10.800A2.600 2.600 0 0 0 6.600 20H10"/><path d="M15 8l4 4-4 4M19 12H9.5"/>', ["logout", "log-out"]),
 "power-profile": ("status", '<path d="M4.5 17.2a8 8 0 1 1 15 0"/><path d="M12 13.4l3.6-4.2"/>' + fdot(12, 14, 1.2), ["power-profile-balanced", "speedometer", "gauge"]),
 # --- bar
 "view-app-menu": ("actions", '<rect x="4" y="4" width="6.5" height="6.5" rx="2"/><rect x="13.5" y="4" width="6.5" height="6.5" rx="2"/><rect x="4" y="13.5" width="6.5" height="6.5" rx="2"/><rect x="13.5" y="13.5" width="6.5" height="6.5" rx="2"/>', ["app-menu", "applications-all", "apps", "app-grid"]),
 "view-grid-dots": ("actions", '<g stroke-width="2.4">' + dots((6, 6), (12, 6), (18, 6), (6, 12), (12, 12), (18, 12), (6, 18), (12, 18), (18, 18)) + '</g>', ["nine-dots", "apps-dots"]),
 "notification": ("status", BELL, ["notifications", "preferences-system-notifications", "bell", "notification-symbolic"]),
 "notification-disabled": ("status", BELL + '<path d="M4 4l16 16"/>', ["notifications-disabled", "bell-off", "do-not-disturb"]),
 "show-desktop": ("actions", '<rect x="3" y="4.5" width="18" height="12.5" rx="2.4"/><path d="M8 20.5h8M12 17v3.5"/><path d="M8 11h8"/>', ["user-desktop-show", "desktop-show"]),
 "battery-full": ("status", BAT + batfill(12.6), ["battery", "battery-level-100"]),
 "battery-good": ("status", BAT + batfill(8.4), ["battery-medium", "battery-level-60"]),
 "battery-low": ("status", BAT + batfill(4), ["battery-level-20"]),
 "battery-empty": ("status", BAT, ["battery-level-0", "battery-critical"]),
 "battery-charging": ("status", BAT + '<path d="M11.4 8.6l-2.9 3.9h4.1l-2.9 3.900" />', ["battery-full-charging", "battery-charged"]),
 "audio-volume-high": ("status", SPK + '<path d="M15.6 9.2a4.200 4.200 0 0 1 0 5.600"/><path d="M18.300 6.500a8 8 0 0 1 0 11"/>', ["volume-high", "audio-speakers", "speaker", "sound", "volume", "audio-volume-overamplified"]),
 "audio-volume-medium": ("status", SPK + '<path d="M15.6 9.2a4.2 4.2 0 0 1 0 5.6"/>', ["volume-medium"]),
 "audio-volume-low": ("status", SPK, ["volume-low"]),
 "audio-volume-muted": ("status", SPK + '<path d="M16 9.5l5 5M21 9.5l-5 5"/>', ["volume-muted", "audio-volume-muted-blocking"]),
 "network-wireless-signal-excellent": ("status", "".join(WIFI) + fdot(12, 19.4), ["network-wireless", "wifi-on", "wifi", "network-wireless-connected", "network-wireless-signal-good"]),
 "network-wireless-signal-weak": ("status", '<g opacity="0.35">' + WIFI[0] + WIFI[1] + '</g>' + WIFI[2] + fdot(12, 19.4), ["wifi-weak", "network-wireless-signal-low", "network-wireless-signal-none"]),
 "network-wireless-offline": ("status", "".join(WIFI) + fdot(12, 19.4) + '<path d="M4 4l16 16"/>', ["wifi-off", "network-wireless-disabled", "network-wireless-offline"]),
 "network-wired": ("status", '<rect x="8" y="3.5" width="8" height="6" rx="1.4"/><rect x="3" y="14.5" width="7" height="6" rx="1.4"/><rect x="14" y="14.5" width="7" height="6" rx="1.4"/><path d="M12 9.5v2.5M6.5 14.5V12h11v2.5"/>', ["ethernet", "network-wired-connected", "network-transmit-receive"]),
 "network-offline": ("status", '<circle cx="12" cy="12" r="9"/><path d="M12 3c2.4 2.5 3.4 5.500 3.400 9M3 12h8M4.500 4.500l15 15"/>', ["network-error", "network-wired-disconnected"]),
 "bluetooth": ("status", '<path d="M7 7.5l10 9-5 4.500V3l5 4.500-10 9"/>', ["bluetooth-active", "preferences-system-bluetooth"]),
 "display-brightness": ("status", '<circle cx="12" cy="12" r="4"/><path d="M12 2.800v2.200M12 19v2.200M2.800 12H5M19 12h2.200M5.500 5.500L7 7M17 17l1.500 1.500M5.500 18.500L7 17M17 7l1.500-1.500"/>', ["brightness-high", "sun", "weather-clear"]),
 "microphone": ("status", '<rect x="9" y="3" width="6" height="11" rx="3"/><path d="M5.500 11.500a6.500 6.500 0 0 0 13 0M12 18v3"/>', ["audio-input-microphone", "mic"]),
 "dialog-warning": ("status", '<path d="M12 4l9 16H3z"/><path d="M12 10v4.500"/>' + fdot(12, 17.200, 1), ["alert-triangle", "warning"]),
 "dialog-error": ("status", '<circle cx="12" cy="12" r="9"/><path d="M9 9l6 6M15 9l-6 6"/>', ["error", "alert-circle"]),
 "dialog-information": ("status", '<circle cx="12" cy="12" r="9"/><path d="M12 11v5.500"/>' + fdot(12, 7.800, 1), ["info", "help-about", "about", "help", "help-circle"]),
 "emblem-ok": ("status", '<circle cx="12" cy="12" r="9"/><path d="M8 12.300l2.900 2.900L16.200 9.500"/>', ["check-circle", "dialog-ok", "object-select"]),
 # --- settings panes
 "video-display": ("devices", '<rect x="3" y="4.500" width="18" height="12" rx="2.500"/><path d="M8.500 20h7M12 16.500V20"/>', ["display", "monitor", "preferences-desktop-display", "computer"]),
 "preferences-system-network": ("categories", '<circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3c2.600 2.500 3.600 5.500 3.600 9s-1 6.500-3.600 9c-2.600-2.500-3.600-5.500-3.600-9s1-6.500 3.600-9z"/>', ["network", "globe", "network-workgroup", "internet"]),
 "system-users": ("categories", '<circle cx="12" cy="8" r="3.800"/><path d="M4.500 20c.8-3.800 3.800-6 7.500-6s6.700 2.200 7.500 6"/>', ["users", "user", "account", "avatar-default", "system-user-list"]),
 "preferences-desktop-wallpaper": ("categories", '<rect x="3" y="4.500" width="18" height="15" rx="2.800"/><circle cx="8.500" cy="10" r="1.700"/><path d="M3.500 17l5-4.500 4 3.500 3-2.500 5 4"/>', ["wallpaper", "image", "folder-pictures-wall"]),
 "input-keyboard": ("devices", '<rect x="2.500" y="6" width="19" height="12" rx="2.800"/>' + dots((6.500, 10), (10, 10), (14, 10), (17.500, 10)) + '<path d="M7.500 14h9"/>', ["keyboard", "preferences-desktop-keyboard"]),
 "preferences-desktop-theme": ("categories", '<path d="M12 3a9 9 0 1 0 0 18c1.500 0 2.100-1.100 1.700-2.300-.4-1.200.4-2.400 1.800-2.400H18a3 3 0 0 0 3-3C21 7 17 3 12 3z"/>' + dots((7.500, 11), (10, 7.500), (14.500, 7.500)), ["appearance", "theme", "palette", "preferences-desktop-color"]),
 "input-mouse": ("devices", '<rect x="6.500" y="3" width="11" height="18" rx="5.500"/><path d="M12 7v3.500"/>', ["mouse", "preferences-desktop-peripherals", "input-touchpad"]),
 "preferences-system-time": ("categories", '<circle cx="12" cy="12" r="9"/><path d="M12 7v5l3.300 2"/>', ["clock", "alarm", "preferences-system-clock", "time"]),
 "security-medium": ("categories", '<path d="M12 3l7.500 3v5.500c0 4.500-3.200 8-7.500 9.500-4.300-1.500-7.500-5-7.500-9.500V6z"/><path d="M9 12l2.200 2.200L15.500 10"/>', ["shield", "security-high", "preferences-system-privacy", "privacy"]),
 "preferences-desktop-default-applications": ("categories", '<rect x="4" y="4" width="6.500" height="6.500" rx="2"/><rect x="13.500" y="4" width="6.500" height="6.500" rx="2"/><rect x="4" y="13.500" width="6.500" height="6.500" rx="2"/><circle cx="16.750" cy="16.750" r="3.250"/>', ["default-applications", "preferences-desktop-applications"]),
 "package-x-generic": ("mimetypes", '<path d="M12 3l8 4.200v9.600L12 21l-8-4.200V7.200z"/><path d="M4.500 7.500L12 12l7.500-4.500M12 12v9"/>', ["package", "software", "system-software-install-symbolic", "installer", "box"]),
 "printer": ("devices", '<path d="M7 9V3.500h10V9"/><rect x="3" y="9" width="18" height="8" rx="2.500"/><path d="M7 14.500h10V21H7z"/>', ["printer-symbolic", "document-print", "preferences-printer"]),
 "preferences-desktop-accessibility": ("categories", '<circle cx="12" cy="4.800" r="1.800"/><path d="M4 9l8 1.500L20 9M12 10.500V15l-3 5.500M12 15l3 5.500"/>', ["accessibility", "universal-access"]),
 "preferences-desktop-locale": ("categories", '<path d="M4 5h9M8.500 3v2M6 5c.5 4 3.500 7 7 8M11 5c-.5 3.500-3 6.500-7 8"/><path d="M12.500 20.500l4-9 4 9M14 17.500h5"/>', ["language", "locale", "preferences-desktop-language"]),
 "drive-harddisk": ("devices", '<rect x="3" y="13" width="18" height="7" rx="2.500"/><path d="M3.500 13l2.800-7.500A2 2 0 0 1 8.200 4h7.600a2 2 0 0 1 1.900 1.500L20.500 13"/>' + dots((7, 16.500), (10.500, 16.500)), ["hard-drive", "storage", "drive-removable-media", "media-removable", "media-flash", "drive-multidisk"]),
 "system-software-update": ("actions", '<path d="M20 11.500A8 8 0 0 0 5.800 7.200L4 9.500"/><path d="M4 4.500v5h5"/><path d="M4 12.500a8 8 0 0 0 14.200 4.300L20 14.500"/><path d="M20 19.500v-5h-5"/>', ["update", "refresh", "view-refresh", "reload", "software-update-symbolic"]),
 "network-server": ("devices", '<rect x="3" y="4" width="18" height="6.500" rx="2.200"/><rect x="3" y="13.500" width="18" height="6.500" rx="2.200"/>' + dots((7, 7.250), (7, 16.750)), ["server", "folder-remote", "network-workgroup-symbolic"]),
 "preferences-system": ("categories", '<circle cx="12" cy="12" r="3"/><path d="M12 3.500l1.500 2.300 2.700-.6.900 2.600 2.600.9-.6 2.700 2.300 1.500-2.300 1.500.6 2.700-2.600.9-.9 2.600-2.700-.6L12 20.500l-1.500-2.300-2.700.6-.9-2.600-2.600-.9.600-2.700L2.600 12l2.300-1.500-.6-2.700 2.600-.9.9-2.600 2.700.6z"/>', ["settings", "cog", "emblem-system", "preferences-other"]),
 "utilities-terminal": ("apps", '<rect x="3" y="4.500" width="18" height="15" rx="2.800"/><path d="M7.500 10l3 2.500-3 2.500M13 15h4"/>', ["terminal", "console"]),
 "system-search": ("actions", '<circle cx="10.500" cy="10.500" r="6.500"/><path d="M15.500 15.500L20 20"/>', ["search", "edit-find", "find", "system-search-symbolic"]),
 # --- places (Files sidebar)
 "user-home": ("places", '<path d="M4 11l8-7 8 7"/><path d="M6 9.500V19a1 1 0 0 0 1 1h10a1 1 0 0 0 1-1V9.500"/><path d="M10 20v-5.500h4V20"/>', ["home", "go-home"]),
 "user-desktop": ("places", '<rect x="4.500" y="5" width="15" height="10.500" rx="2"/><path d="M2.500 19h19"/>', ["desktop", "laptop", "computer-laptop"]),
 "folder": ("places", FOLDER, ["folder-symbolic", "folder-open"]),
 "folder-documents": ("places", '<path d="M6.500 3h7l5 5v11a2 2 0 0 1-2 2h-10a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z"/><path d="M13.500 3v5h5M8.500 13h7M8.500 16.500h7"/>', ["documents", "document", "file", "file-text"]),
 "folder-download": ("places", '<path d="M12 4v10.500M7.500 10.500L12 15l4.500-4.500M4.500 19.500h15"/>', ["downloads", "download", "document-save", "emblem-downloads", "install"]),
 "folder-music": ("places", '<path d="M9 18V6.500l10-2V16"/><circle cx="6.500" cy="18" r="2.500"/><circle cx="16.500" cy="16" r="2.500"/>', ["music", "folder-music-symbolic"]),
 "folder-pictures": ("places", '<rect x="3" y="4.500" width="18" height="15" rx="2.800"/><circle cx="8.500" cy="10" r="1.700"/><path d="M3.500 17l5-4.500 4 3.500 3-2.500 5 4"/>', ["pictures", "camera-photo"]),
 "folder-videos": ("places", '<rect x="3" y="5" width="18" height="14" rx="3"/><path d="M10.500 9.500l4.500 2.500-4.500 2.500z"/>', ["videos", "video", "film"]),
 "user-trash": ("places", '<path d="M4 7h16M9.500 7V4.500h5V7M6 7l1 12.500A1.500 1.500 0 0 0 8.500 21h7a1.500 1.500 0 0 0 1.500-1.500L18 7M10 11v6M14 11v6"/>', ["trash", "edit-delete", "user-trash-full", "remove", "uninstall", "edit-delete-symbolic"]),
 "document-open-recent": ("places", '<circle cx="12" cy="12" r="9"/><path d="M12 7v5l3.300 2"/>', ["recent", "history", "document-open-recent-symbolic"]),
 "starred": ("places", '<path d="M12 3.500l2.600 5.400 5.900.8-4.300 4.100 1 5.900L12 17l-5.200 2.700 1-5.900L3.500 9.700l5.900-.8z"/>', ["star", "emblem-favorite", "non-starred"]),
 "folder-new": ("actions", '<path d="M3 7.200a2.600 2.600 0 0 1 2.600-2.600h3.300a2 2 0 0 1 1.500.7L11.900 7h6.500A2.600 2.600 0 0 1 21 9.600v7.800a2.600 2.600 0 0 1-2.600 2.600H5.600A2.600 2.600 0 0 1 3 17.400z"/><path d="M12 10.500v5.500M9.250 13.250h5.500"/>', ["create-folder", "folder-add", "folder-plus"]),
 "folder-network": ("places", '<path d="M3 7.200a2.600 2.600 0 0 1 2.600-2.600h3.300a2 2 0 0 1 1.500.7L11.900 7h6.500A2.600 2.600 0 0 1 21 9.600v7.800a2.600 2.600 0 0 1-2.600 2.600H5.600A2.600 2.600 0 0 1 3 17.400z"/><path d="M8 15.500h8M12 11.500v4"/>', ["network-place", "folder-remote-symbolic"]),
 # --- toolbar actions
 "go-previous": ("actions", '<path d="M14.500 5.500L8 12l6.500 6.500"/>', ["chevron-left", "back", "pan-start"]),
 "go-next": ("actions", '<path d="M9.500 5.500L16 12l-6.500 6.500"/>', ["chevron-right", "forward", "pan-end", "arrow-right"]),
 "go-up": ("actions", '<path d="M12 19V5M6 11l6-6 6 6"/>', ["arrow-up", "up", "pan-up"]),
 "go-down": ("actions", '<path d="M5.500 9.500L12 16l6.500-6.500"/>', ["chevron-down", "arrow-down", "pan-down"]),
 "pan-up": ("actions", '<path d="M5.500 14.500L12 8l6.500 6.500"/>', ["chevron-up"]),
 "view-list": ("actions", '<path d="M8.500 6.500H20M8.500 12H20M8.500 17.500H20"/>' + dots((4.500, 6.500), (4.500, 12), (4.500, 17.500)), ["list", "view-list-symbolic", "list-bullet"]),
 "view-grid": ("actions", '<rect x="4" y="4" width="6.500" height="6.500" rx="1.600"/><rect x="13.500" y="4" width="6.500" height="6.500" rx="1.600"/><rect x="4" y="13.500" width="6.500" height="6.500" rx="1.600"/><rect x="13.500" y="13.500" width="6.500" height="6.500" rx="1.600"/>', ["grid", "view-icon", "layout-grid"]),
 "view-sort": ("actions", '<path d="M7 4.500v15M3.500 16l3.500 3.500 3.500-3.500M17 19.500v-15M13.500 8L17 4.500 20.500 8"/>', ["sort", "view-sort-ascending", "view-sort-descending", "arrow-up-down"]),
 "edit-copy": ("actions", '<rect x="8.500" y="8.500" width="11.500" height="11.500" rx="2.400"/><path d="M15.500 8.500V6.400A2.400 2.400 0 0 0 13.100 4H6.400A2.400 2.400 0 0 0 4 6.400v6.700a2.400 2.400 0 0 0 2.400 2.400h2.100"/>', ["copy", "edit-duplicate"]),
 "edit-cut": ("actions", '<circle cx="6.500" cy="17.500" r="2.800"/><circle cx="17.500" cy="17.500" r="2.800"/><path d="M8.500 15.500L19 4M15.500 15.500L5 4"/>', ["cut", "scissors"]),
 "edit-paste": ("actions", '<rect x="5" y="4.500" width="14" height="16.500" rx="2.500"/><path d="M9 4.500V4a1 1 0 0 1 1-1h4a1 1 0 0 1 1 1v.5M9 4.500v1.500h6V4.500"/>', ["paste", "clipboard", "edit-paste-symbolic"]),
 "document-properties": ("actions", '<path d="M6.500 3h7l5 5v11a2 2 0 0 1-2 2h-10a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z"/><path d="M13.500 3v5h5M12 12v5"/>' + fdot(12, 10.200, 0.9), ["properties", "document-info"]),
 "list-add": ("actions", '<path d="M12 5v14M5 12h14"/>', ["add", "plus", "tab-new", "document-new"]),
 "list-remove": ("actions", '<path d="M5 12h14"/>', ["minus", "remove-symbolic"]),
 "window-close": ("actions", '<path d="M6 6l12 12M18 6L6 18"/>', ["close", "x", "edit-clear", "process-stop"]),
 "view-more": ("actions", '<g stroke-width="2.400">' + dots((5, 12), (12, 12), (19, 12)) + '</g>', ["more", "more-horizontal", "open-menu", "view-more-horizontal"]),
 "object-select": ("actions", '<path d="M5 12.500l4.500 4.500L19 7.500"/>', ["check", "emblem-default", "checkmark"]),
 "document-open": ("actions", FOLDER, ["file-open", "folder-open-symbolic"]),
 "document-save-as": ("actions", '<path d="M5 4h11l3 3v11a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2z"/><path d="M8 4v5h7V4M8 20v-6h8v6"/>', ["save", "document-save-symbolic"]),
 "document-edit": ("actions", '<path d="M4 20l1-4.500L16.500 4a2.100 2.100 0 0 1 3 3L8 18.500z"/><path d="M14.500 6l3.500 3.500"/>', ["edit", "pencil", "pen", "accessories-text-editor-symbolic"]),
 "emblem-shared": ("actions", '<circle cx="6.500" cy="12" r="2.800"/><circle cx="17.500" cy="6" r="2.800"/><circle cx="17.500" cy="18" r="2.800"/><path d="M9 10.700l6-3.400M9 13.300l6 3.400"/>', ["share", "send"]),
 "emblem-readonly": ("actions", '<rect x="5" y="10.500" width="14" height="10" rx="2.600"/><path d="M8 10.500V8a4 4 0 0 1 8 0v2.500"/>', ["unlock-readonly"]),
 "go-top": ("actions", '<path d="M5 4.500h14M12 20V9.500M7 14l5-5 5 5"/>', ["upload", "go-top-symbolic"]),
 "calendar": ("apps", '<rect x="3.500" y="5" width="17" height="15.500" rx="2.800"/><path d="M3.500 10h17M8 3v4M16 3v4"/>', ["x-office-calendar", "office-calendar"]),
 "dialog-password": ("status", '<rect x="5" y="10.500" width="14" height="10" rx="2.600"/><path d="M8 10.500V8a4 4 0 0 1 8 0v2.500"/>' + dots((9, 15.500), (12, 15.500), (15, 15.500)), ["authentication", "password", "polkit"]),
 "camera-photo": ("devices", '<path d="M3.500 8.500a2 2 0 0 1 2-2H8l1.500-2h5l1.500 2h2.500a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2z"/><circle cx="12" cy="13" r="3.600"/>', ["screenshot", "applets-screenshooter-symbolic", "camera"]),
 "preferences-system-sharing": ("categories", '<circle cx="12" cy="12" r="2.200"/><path d="M8.200 8.200a5.600 5.600 0 0 0 0 7.600M15.800 8.200a5.600 5.600 0 0 1 0 7.600M5.600 5.600a9.300 9.300 0 0 0 0 12.800M18.400 5.600a9.300 9.300 0 0 1 0 12.800"/>', ["sharing", "network-wireless-hotspot", "hotspot"]),
 # --- first-party app symbolics (BL1522)
 "sankasi-browser-symbolic": ("apps", '<rect x="3" y="5" width="18" height="14" rx="2.500"/><path d="M3 9h18"/><circle cx="5.500" cy="7" r="0.800"/><circle cx="8" cy="7" r="0.800"/><circle cx="10.500" cy="7" r="0.800"/><circle cx="12" cy="14.500" r="3.500"/><ellipse cx="12" cy="14.500" rx="3.500" ry="1.400"/><ellipse cx="12" cy="14.500" rx="1.400" ry="3.500"/>', ["web-browser-symbolic", "browser-symbolic"]),
 "sankasi-mail-symbolic": ("apps", '<rect x="3" y="5.500" width="18" height="13" rx="2.500"/><path d="M3 8l9 6 9-6"/>', ["mail-symbolic", "email-symbolic", "internet-mail-symbolic"]),
 "sankasi-calendar-symbolic": ("apps", '<rect x="3.500" y="5" width="17" height="15.500" rx="2.800"/><path d="M3.500 10h17M8 3v4M16 3v4"/>', ["x-office-calendar-symbolic", "office-calendar-symbolic", "calendar-symbolic"]),
 "sankasi-docs-symbolic": ("apps", '<path d="M6 3h8l5 5v11a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z"/><path d="M14 3v5h5"/><path d="M7 13h10M7 16h7M7 10h5"/>', ["x-office-document-symbolic", "document-symbolic"]),
 "sankasi-sheets-symbolic": ("apps", '<path d="M6 3h8l5 5v11a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z"/><path d="M14 3v5h5"/><rect x="5" y="11" width="14" height="9" rx="1.500"/><path d="M5 14.500h14M5 17.500h14M9.500 11v9M14 11v9"/>', ["x-office-spreadsheet-symbolic", "spreadsheet-symbolic"]),
 "sankasi-code-symbolic": ("apps", '<path d="M8 7L3 12l5 5M16 7l5 5-5 5M13.500 4l-3 16"/>', ["code-symbolic", "text-x-source-symbolic"]),
    "sankasi-files-symbolic": ("apps", '<path d="M4 6.500A2.500 2.500 0 0 1 6.500 4h5.800a2 2 0 0 1 1.500.700l1.400 1.700H19a2.500 2.500 0 0 1 2.500 2.500v11a2.500 2.500 0 0 1-2.500 2.500H6.500A2.500 2.500 0 0 1 4 19.500z"/><path d="M4 10h17.500"/>', ["system-file-manager-symbolic", "folder-symbolic"]),
    "sankasi-terminal-symbolic": ("apps", '<rect x="3" y="4" width="18" height="16" rx="2.500"/><path d="M7 9l4 3.500-4 3.500"/><path d="M13 16h5"/>', ["utilities-terminal-symbolic", "terminal-symbolic"]),
    "sankasi-settings-symbolic": ("apps", '<circle cx="12" cy="12" r="3"/><path d="M12 2v3M12 19v3M4.200 4.200l2.100 2.100M17.700 17.700l2.100 2.100M2 12h3M19 12h3M4.200 19.800l2.100-2.100M17.700 6.300l2.100-2.100"/>', ["preferences-system-symbolic"]),
    "sankasi-store-symbolic": ("apps", '<path d="M9 8V6a3 3 0 0 1 6 0v2"/><path d="M5.500 8h13l1.500 11a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2z"/><path d="M12 12l2 4.500 5 .600-3.800 3.400 1.100 5L12 13.500l-4.300 2 1.100-5-3.800-3.400 5-.600z"/>', ["system-software-install-symbolic", "store-symbolic"]),
    "sankasi-welcome-symbolic": ("apps", '<path d="M12 3l2.400 6.600H21l-5.400 4.200 2.400 6.600L12 16.200l-6 4.200 2.400-6.600L3 9.600h6.600z"/>', ["help-about-symbolic", "welcome-symbolic"]),
    "sankasi-installer-symbolic": ("apps", '<path d="M12 3v12M8 11l4 4 4-4"/><path d="M4 17v2a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-2"/>', ["system-installer-symbolic", "installer-symbolic"]),
}

STROKE_16 = 1.9   # a 1.5 px stroke on the 24 grid is 1.0 px at 16 px and blurs; the 16 px set is drawn at 1.9 (1.27 px)

def sym_svg(body, stroke=1.5, size=24):
    return (f'<?xml version="1.0" encoding="UTF-8"?>\n<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="{size}" height="{size}">'
            f'<g fill="none" stroke="{FG}" stroke-width="{stroke}" stroke-linecap="round" stroke-linejoin="round">{body}</g></svg>\n')

def normalize_nums(s):
    # authored with tolerant decimals such as 3.500; keep as is (valid SVG)
    return s


# ---------------------------------------------------------------- colourful mimetype icons (Files)
def page(top, bottom, deco, defs="", extra=""):
    d = (lg("pg", "#FFFFFF", "#E6ECF5") + lg("pf", top, bottom) + defs +
         '<filter id="psh" x="-20%" y="-10%" width="140%" height="130%"><feGaussianBlur stdDeviation="2.2"/></filter>')
    body = ('<path d="M30 14h46l26 26v70a6 6 0 0 1-6 6H30a6 6 0 0 1-6-6V20a6 6 0 0 1 6-6z" transform="translate(0 3)" fill="#000" fill-opacity="0.35" filter="url(#psh)"/>'
            '<path d="M30 12h46l26 26v70a6 6 0 0 1-6 6H30a6 6 0 0 1-6-6V18a6 6 0 0 1 6-6z" fill="url(#pg)"/>'
            '<path d="M30 12h46l26 26v70a6 6 0 0 1-6 6H30a6 6 0 0 1-6-6V18a6 6 0 0 1 6-6z" fill="none" stroke="#000" stroke-opacity="0.12" stroke-width="1"/>'
            '<path d="M76 12v20a6 6 0 0 0 6 6h20z" fill="#C9D3E3"/><path d="M76 12v20a6 6 0 0 0 6 6h20z" fill="none" stroke="#000" stroke-opacity="0.10"/>'
            '<path d="M24 82h78v26a6 6 0 0 1-6 6H30a6 6 0 0 1-6-6z" fill="url(#pf)"/>'
            '<path d="M24 82h78v3H24z" fill="#fff" fill-opacity="0.35"/>' + deco)
    return (f'<?xml version="1.0" encoding="UTF-8"?>\n<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 128 128" width="128" height="128">'
            f'<defs>{d}</defs>{body}</svg>\n')

def m_text():
    return page("#8FA2BF", "#5C6F8F", '<g fill="#8A97AD"><rect x="38" y="46" width="52" height="4.5" rx="2.2"/><rect x="38" y="56" width="46" height="4.5" rx="2.2"/><rect x="38" y="66" width="52" height="4.5" rx="2.2"/></g><g stroke="#fff" stroke-width="5" stroke-linecap="round" stroke-opacity="0.9"><path d="M38 97h30"/></g>')
def m_pdf():
    return page("#FF6A5F", "#D1342E", '<path d="M40 70c8-22 18-26 12-8-4 12 10 14 24 6-14 6-26 2-36 2z" fill="none" stroke="#E8453C" stroke-width="3.5" stroke-linecap="round" stroke-linejoin="round"/><path d="M38 97h32" stroke="#fff" stroke-width="5" stroke-linecap="round" stroke-opacity="0.9"/>')
def m_image():
    return page("#4FB4FF", "#2468E0", '<rect x="36" y="44" width="56" height="32" rx="4" fill="#BFE3FF"/><circle cx="76" cy="54" r="4.5" fill="#FFD36B"/><path d="M36 72l16-16 12 12 8-7 20 16v3a4 4 0 0 1-4 4H40a4 4 0 0 1-4-4z" fill="#3E8EF0"/><path d="M38 97h24" stroke="#fff" stroke-width="5" stroke-linecap="round" stroke-opacity="0.9"/>')
def m_audio():
    return page("#B07CFF", "#6E3FD8", '<path d="M54 74V50l26-6v22" fill="none" stroke="#7B4FE0" stroke-width="4.5" stroke-linecap="round" stroke-linejoin="round"/><ellipse cx="48" cy="75" rx="7" ry="5.5" fill="#7B4FE0"/><ellipse cx="74" cy="67" rx="7" ry="5.5" fill="#7B4FE0"/><path d="M38 97h28" stroke="#fff" stroke-width="5" stroke-linecap="round" stroke-opacity="0.9"/>')
def m_video():
    return page("#FF8A5C", "#E0452E", '<rect x="36" y="46" width="52" height="30" rx="5" fill="#2B3140"/><path d="M57 54l15 7-15 7z" fill="#FFB347"/><g fill="#fff" fill-opacity="0.6"><rect x="39" y="49" width="3" height="3" rx="1"/><rect x="39" y="56" width="3" height="3" rx="1"/><rect x="39" y="63" width="3" height="3" rx="1"/><rect x="39" y="70" width="3" height="3" rx="1"/></g><path d="M38 97h26" stroke="#fff" stroke-width="5" stroke-linecap="round" stroke-opacity="0.9"/>')
def m_archive():
    return page("#FFC145", "#E08A12", '<g fill="#B9852F"><rect x="58" y="14" width="8" height="5"/><rect x="62" y="21" width="8" height="5"/><rect x="58" y="28" width="8" height="5"/><rect x="62" y="35" width="8" height="5"/></g><rect x="56" y="48" width="14" height="22" rx="4" fill="#fff" fill-opacity="0.9"/><rect x="60" y="56" width="6" height="8" rx="2" fill="#B9852F"/><path d="M38 97h24" stroke="#fff" stroke-width="5" stroke-linecap="round" stroke-opacity="0.9"/>')
def m_code():
    return page("#3DD6A0", "#12936C", '<path d="M50 52L38 62l12 10M76 52l12 10-12 10M66 48l-8 28" fill="none" stroke="#13A57A" stroke-width="4.5" stroke-linecap="round" stroke-linejoin="round"/><path d="M38 97h26" stroke="#fff" stroke-width="5" stroke-linecap="round" stroke-opacity="0.9"/>')
def m_sheet():
    return page("#4CCB7A", "#1E9A4C", '<rect x="36" y="44" width="56" height="34" rx="4" fill="#fff" stroke="#1E9A4C" stroke-opacity="0.5"/><path d="M36 55h56M36 66h56M54 44v34M72 44v34" stroke="#1E9A4C" stroke-opacity="0.55" stroke-width="2"/><rect x="36" y="44" width="56" height="11" rx="4" fill="#BDEBCB"/><path d="M38 97h28" stroke="#fff" stroke-width="5" stroke-linecap="round" stroke-opacity="0.9"/>')
def m_slides():
    return page("#FFA25C", "#E0642A", '<rect x="36" y="44" width="56" height="34" rx="4" fill="#fff" stroke="#E0642A" stroke-opacity="0.5"/><rect x="42" y="62" width="8" height="12" fill="#FFB347"/><rect x="55" y="54" width="8" height="20" fill="#FF8A5C"/><rect x="68" y="48" width="8" height="26" fill="#E0642A"/><path d="M38 97h26" stroke="#fff" stroke-width="5" stroke-linecap="round" stroke-opacity="0.9"/>')
def m_document():
    return page("#5C9CFF", "#2F62E0", '<rect x="38" y="44" width="30" height="6" rx="3" fill="#3F7BFF"/><g fill="#8A97AD"><rect x="38" y="56" width="52" height="4.5" rx="2.2"/><rect x="38" y="66" width="46" height="4.5" rx="2.2"/></g><path d="M38 97h30" stroke="#fff" stroke-width="5" stroke-linecap="round" stroke-opacity="0.9"/>')
def m_unknown():
    return page("#9AA7BC", "#66748D", '<path d="M54 58a10 10 0 1 1 14 9c-3 2-4 4-4 8" fill="none" stroke="#7A879E" stroke-width="5" stroke-linecap="round"/><circle cx="64" cy="82" r="0" /><path d="M64 74h.01" stroke="#7A879E" stroke-width="6" stroke-linecap="round"/>')
def m_folder():
    defs = lg("fb", "#E8A33A", "#B8700C") + lg("ff", "#FFE08A", "#F5A524") + lg("fp", "#FFFFFF", "#DCE6F5") + '<filter id="fsh" x="-20%" y="-20%" width="140%" height="150%"><feGaussianBlur stdDeviation="2.4"/></filter>'
    g = ('<path d="M12 36a8 8 0 0 1 8-8h28a7 7 0 0 1 5.300 2.400L58 36h50a8 8 0 0 1 8 8v52a8 8 0 0 1-8 8H20a8 8 0 0 1-8-8z" transform="translate(0 4)" fill="#000" fill-opacity="0.3" filter="url(#fsh)"/>'
         '<path d="M12 34a8 8 0 0 1 8-8h28a7 7 0 0 1 5.300 2.400L58 34h50a8 8 0 0 1 8 8v52a8 8 0 0 1-8 8H20a8 8 0 0 1-8-8z" fill="url(#fb)"/>'
         '<rect x="22" y="40" width="84" height="30" rx="3" fill="url(#fp)" transform="rotate(-2 64 55)"/>'
         '<path d="M10 54a8 8 0 0 1 8-8h92a8 8 0 0 1 8 8v42a8 8 0 0 1-8 8H18a8 8 0 0 1-8-8z" fill="url(#ff)"/>'
         '<path d="M18 46h92a8 8 0 0 1 7.500 5.500H10.500A8 8 0 0 1 18 46z" fill="#fff" fill-opacity="0.5"/>')
    return (f'<?xml version="1.0" encoding="UTF-8"?>\n<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 128 128" width="128" height="128"><defs>{defs}</defs>{g}</svg>\n')

MIMES = {
    "text-x-generic": (m_text, ["text-plain", "text-x-log"]),
    "application-pdf": (m_pdf, ["application-x-pdf"]),
    "image-x-generic": (m_image, ["image-png", "image-jpeg", "image-svg+xml", "image-gif", "image-webp"]),
    "audio-x-generic": (m_audio, ["audio-mpeg", "audio-flac", "audio-x-wav"]),
    "video-x-generic": (m_video, ["video-mp4", "video-x-matroska", "video-webm"]),
    "package-x-archive": (m_archive, ["application-zip", "application-x-tar", "application-gzip", "application-x-7z-compressed", "application-vnd.debian.binary-package"]),
    "text-x-script": (m_code, ["text-x-python", "text-x-rust", "text-x-csrc", "application-json", "text-html", "text-x-shellscript", "application-x-shellscript", "text-css", "text-javascript"]),
    "x-office-spreadsheet": (m_sheet, ["text-csv", "application-vnd.ms-excel"]),
    "x-office-presentation": (m_slides, ["application-vnd.ms-powerpoint"]),
    "x-office-document": (m_document, ["application-msword", "application-rtf", "application-vnd.oasis.opendocument.text", "application-epub+zip"]),
    "application-octet-stream": (m_unknown, ["unknown", "text-x-preview", "application-x-unknown"]),
    "inode-directory": (m_folder, ["folder-color", "folder-open-color"]),
}


# ---------------------------------------------------------------- folder variants for Files (colourful, with an emblem on the front)
def folder_variant(back, front, emblem):
    defs = (lg("fb", *back) + lg("ff", *front) + lg("fp", "#FFFFFF", "#DCE6F5") +
            '<filter id="fsh" x="-20%" y="-20%" width="140%" height="150%"><feGaussianBlur stdDeviation="2.4"/></filter>' +
            '<linearGradient id="em" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#FFFFFF"/><stop offset="1" stop-color="#FFFFFF" stop-opacity="0.82"/></linearGradient>')
    g = ('<path d="M12 36a8 8 0 0 1 8-8h28a7 7 0 0 1 5.300 2.400L58 36h50a8 8 0 0 1 8 8v52a8 8 0 0 1-8 8H20a8 8 0 0 1-8-8z" transform="translate(0 4)" fill="#000" fill-opacity="0.3" filter="url(#fsh)"/>'
         '<path d="M12 34a8 8 0 0 1 8-8h28a7 7 0 0 1 5.300 2.400L58 34h50a8 8 0 0 1 8 8v52a8 8 0 0 1-8 8H20a8 8 0 0 1-8-8z" fill="url(#fb)"/>'
         '<rect x="22" y="40" width="84" height="28" rx="3" fill="url(#fp)" transform="rotate(-2 64 55)"/>'
         '<path d="M10 54a8 8 0 0 1 8-8h92a8 8 0 0 1 8 8v42a8 8 0 0 1-8 8H18a8 8 0 0 1-8-8z" fill="url(#ff)"/>'
         '<path d="M18 46h92a8 8 0 0 1 7.500 5.500H10.500A8 8 0 0 1 18 46z" fill="#fff" fill-opacity="0.45"/>'
         '<g fill="url(#em)" stroke="none">' + emblem + '</g>')
    return (f'<?xml version="1.0" encoding="UTF-8"?>\n<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 128 128" width="128" height="128"><defs>{defs}</defs>{g}</svg>\n')

def _stroke(body, w=6):
    return f'<g fill="none" stroke="url(#em)" stroke-width="{w}" stroke-linecap="round" stroke-linejoin="round">{body}</g>'

FOLDER_VARIANTS = {
    "folder-documents-color": (("#2F63C9", "#244FA6"), ("#7FC0FF", "#3B82F0"),
        '<path d="M50 60h20l12 12v18a4 4 0 0 1-4 4H50a4 4 0 0 1-4-4V64a4 4 0 0 1 4-4z"/><path d="M70 60v10a2 2 0 0 0 2 2h10z" fill-opacity="0.55"/>'),
    "folder-download-color": (("#1F8A50", "#176E40"), ("#7DE0A0", "#2FB56A"),
        _stroke('<path d="M64 58v26M52 74l12 12 12-12"/>', 7) + '<rect x="46" y="92" width="36" height="5" rx="2.5"/>'),
    "folder-pictures-color": (("#B83A74", "#922C5C"), ("#FF9EC4", "#E0508F"),
        '<path d="M42 90V66a5 5 0 0 1 5-5h34a5 5 0 0 1 5 5v24a5 5 0 0 1-5 5H47a5 5 0 0 1-5-5z" fill-opacity="0.35"/><circle cx="73" cy="70" r="4.5"/><path d="M42 88l15-14 11 10 7-6 11 10v2a4 4 0 0 1-4 4H46a4 4 0 0 1-4-4z"/>'),
    "folder-music-color": (("#B3342B", "#8E2822"), ("#FF8F7A", "#E04A3C"),
        _stroke('<path d="M57 90V66l20-5v24"/>', 5) + '<ellipse cx="52" cy="91" rx="7" ry="5.500"/><ellipse cx="72" cy="86" rx="7" ry="5.500"/>'),
    "folder-videos-color": (("#5C39B8", "#472C92"), ("#B79BFF", "#7A4FE0"),
        '<rect x="42" y="62" width="44" height="32" rx="6" fill-opacity="0.4"/><path d="M58 70l16 8-16 8z"/>'),
    "user-desktop-color": (("#138A82", "#0E6E68"), ("#5FE3D2", "#1AAFA5"),
        '<rect x="42" y="61" width="44" height="28" rx="5" fill-opacity="0.4"/><rect x="45" y="64" width="38" height="22" rx="3"/><rect x="56" y="91" width="16" height="4" rx="2"/>'),
    "user-home-color": (("#B8650C", "#8F4E08"), ("#FFC66B", "#F08A1C"),
        '<path d="M64 58L42 76h6v16a3 3 0 0 0 3 3h10V82h6v13h10a3 3 0 0 0 3-3V76h6z"/>'),
}

# ---------------------------------------------------------------- index.theme
def index_theme(ctxs):
    raster_dirs = [f"{sz}x{sz}/apps" for sz in RASTER_SIZES]
    dirs = (["16x16/apps", "24x24/apps"] + raster_dirs + ["scalable/apps"]
            + [f"16x16/{c}" for c in ctxs if c != "apps"]
            + [f"scalable/{c}" for c in ctxs if c != "apps"])
    sec = ["[Icon Theme]", "Name=Sankasi", "Comment=Sankasi OS icon theme: layered application icons and 1.5 px symbolic UI icons",
           "Inherits=hicolor,Adwaita", "Example=sankasi-files", "Directories=" + ",".join(dirs), "FollowsColorScheme=true", ""]
    for d in dirs:
        ctx = d.split("/")[1].capitalize()
        sec.append(f"[{d}]")
        if d.startswith("scalable"):
            sec += ["Size=128", "MinSize=8", "MaxSize=1024", "Type=Scalable"]
        else:
            n = int(d.split("x")[0])
            sec += [f"Size={n}", "Type=Fixed"]
        sec += [f"Context={ctx}", ""]
    return "\n".join(sec)

DARK_OUT = OUT + "-Dark"

def dark_index():
    raster_dirs = [f"{sz}x{sz}/apps" for sz in RASTER_SIZES]
    dirs = ["16x16/apps", "24x24/apps"] + raster_dirs + ["scalable/apps"]
    sec = ["[Icon Theme]", "Name=Sankasi Dark", "Comment=Sankasi OS application icons for the dark appearance (symbolic and file-type icons come from Sankasi)",
           "Inherits=Sankasi", "Example=sankasi-files", "Directories=" + ",".join(dirs), "FollowsColorScheme=false", ""]
    for d in dirs:
        sec.append(f"[{d}]")
        sec += ["Size=128", "MinSize=8", "MaxSize=1024", "Type=Scalable", "Context=Apps", ""] if d.startswith("scalable") else [f"Size={int(d.split('x')[0])}", "Type=Fixed", "Context=Apps", ""]
    return "\n".join(sec)

# BL9646: glass icon overrides — when a matching SVG exists in the glass icon set,
# use it verbatim instead of the procedurally generated tile. The glass SVGs are
# complete raster-ready assets with gradients, shadows and highlights baked in.
GLASS_ICON_DIR = os.environ.get("SANKASI_GLASS_ICONS") or "/srv/sankasi/design-review/astra-icons-glass"
GLASS_MAP = {
    "sankasi-camera": "camera.svg",
    "sankasi-clock": "clock.svg",
    "sankasi-files": "files.svg",
    "sankasi-maps": "maps.svg",
    "sankasi-music": "music.svg",
    "sankasi-photos": "photos.svg",
    "sankasi-settings": "settings.svg",
    "sankasi-update-checker": "software-update.svg",
    "sankasi-store": "store.svg",
    "sankasi-system-monitor": "system-monitor.svg",
    "sankasi-terminal": "terminal.svg",
    "sankasi-text": "text-editor.svg",
    "sankasi-weather": "weather.svg",
}


def _glass_override(name):
    """Return the glass SVG content for `name` if available, else None."""
    svg_name = GLASS_MAP.get(name)
    if not svg_name:
        return None
    path = os.path.join(GLASS_ICON_DIR, svg_name)
    if not os.path.isfile(path):
        return None
    with open(path) as f:
        return f.read()


def write_apps(root, dark):
    global DARK
    DARK = dark
    for sub in ("scalable/apps", "16x16/apps", "24x24/apps"):
        os.makedirs(os.path.join(root, sub))
    for name, (top, bottom, fn, aliases) in APPS.items():
        glass = _glass_override(name)
        if glass is not None:
            # BL9646: use the glass SVG verbatim for all sizes; the glass assets
            # are designed to scale cleanly from 16 px to 512 px.
            for sub in ("scalable/apps", "16x16/apps", "24x24/apps"):
                with open(os.path.join(root, sub, name + ".svg"), "w") as f:
                    f.write(glass)
        else:
            defs, glyph = fn()
            full = tile_svg(name, top, bottom, glyph, defs, small=False)
            small = tile_svg(name, top, bottom, glyph, defs, small=True)
            for sub, svg in (("scalable/apps", full), ("16x16/apps", small), ("24x24/apps", small)):
                with open(os.path.join(root, sub, name + ".svg"), "w") as f:
                    f.write(svg)
        for a in aliases:
            for sub in ("scalable/apps", "16x16/apps", "24x24/apps"):
                p = os.path.join(root, sub, a + ".svg")
                if not os.path.lexists(p) and a != name:
                    os.symlink(name + ".svg", p)
    DARK = False


# ---------------------------------------------------------------- BL1522: raster PNG export
RASTER_SIZES = (16, 22, 24, 32, 48, 64, 128, 256, 512)

def rasterise_apps(root):
    import subprocess
    apps_dir = os.path.join(root, "scalable", "apps")
    if not os.path.isdir(apps_dir):
        return
    svgs = [f for f in os.listdir(apps_dir) if f.endswith(".svg") and not f.endswith("-symbolic.svg")]
    for sz in RASTER_SIZES:
        out_dir = os.path.join(root, f"{sz}x{sz}", "apps")
        os.makedirs(out_dir, exist_ok=True)
        for svg_name in svgs:
            src = os.path.join(apps_dir, svg_name)
            dst = os.path.join(out_dir, svg_name[:-4] + ".png")
            subprocess.run(["rsvg-convert", "-w", str(sz), "-h", str(sz), "-o", dst, src], check=True, capture_output=True)
    for name, (_top, _bot, _fn, aliases) in APPS.items():
        for a in aliases:
            for sz in RASTER_SIZES:
                d = os.path.join(root, f"{sz}x{sz}", "apps")
                src_png = name + ".png"
                dst_link = os.path.join(d, a + ".png")
                if not os.path.lexists(dst_link) and os.path.exists(os.path.join(d, src_png)):
                    os.symlink(src_png, dst_link)

def main():
    # cursors/ is generated by tools/icons/gen_cursors.py (Pillow); keep it across a regeneration of the SVGs
    import tempfile
    keep = {}
    stash = tempfile.mkdtemp(prefix="sankasi-cursors-")
    for i, d in enumerate((OUT, DARK_OUT)):
        c = os.path.join(d, "cursors")
        if os.path.isdir(c):
            keep[d] = os.path.join(stash, str(i))
            shutil.move(c, keep[d])
    if os.path.isdir(OUT):
        shutil.rmtree(OUT)
    ctxs = sorted({c for c, _, _ in SYM.values()} | {"apps"})
    for sub in ("scalable/apps", "16x16/apps", "24x24/apps"):
        os.makedirs(os.path.join(OUT, sub))
    for c in ctxs:
        os.makedirs(os.path.join(OUT, "scalable", c), exist_ok=True)
    taken = {}
    def link(dirpath, target, alias):
        p = os.path.join(dirpath, alias + ".svg")
        if os.path.lexists(p) or alias == target[:-4]:
            return
        os.symlink(target, p)
    for sub in ("scalable/apps", "16x16/apps", "24x24/apps"):
        shutil.rmtree(os.path.join(OUT, sub))
    write_apps(OUT, False)
    rasterise_apps(OUT)
    if os.path.isdir(DARK_OUT):
        shutil.rmtree(DARK_OUT)
    os.makedirs(DARK_OUT)
    write_apps(DARK_OUT, True)
    rasterise_apps(DARK_OUT)
    with open(os.path.join(DARK_OUT, "index.theme"), "w") as f:
        f.write(dark_index())
    # BL4345: the Sankasi OS mark is the owner's logo (design/brand/logo, chosen 3 Dec 2026): the 256 px PNG wrapped in an SVG, under the names the distro looks up
    # (os-release LOGO=sankasi-logo, distributor-logo, start-here). It is a brand mark: gradient and depth, the same for both themes.
    import base64
    logo = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "design", "brand", "logo", "sankasi-logo-256.png")
    b64 = base64.b64encode(open(logo, "rb").read()).decode()
    wrapper = ('<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="256" height="256" viewBox="0 0 256 256">'
               '<!-- the Sankasi OS mark (BL4345, design/brand/logo, owner choice 3 Dec 2026) --><image width="256" height="256" xlink:href="data:image/png;base64,' + b64 + '"/></svg>\n')
    for root in (OUT, DARK_OUT):
        for sub in ("scalable/apps", "16x16/apps", "24x24/apps"):
            d = os.path.join(root, sub)
            os.makedirs(d, exist_ok=True)
            with open(os.path.join(d, "sankasi-logo.svg"), "w") as f:
                f.write(wrapper)
            for alias in ("distributor-logo", "start-here", "sankasi"):
                a = os.path.join(d, alias + ".svg")
                if not os.path.lexists(a):
                    os.symlink("sankasi-logo.svg", a)
    for c in ctxs:
        if c != "apps":
            os.makedirs(os.path.join(OUT, "16x16", c), exist_ok=True)
    for name, (ctx, body, aliases) in SYM.items():
        d = os.path.join(OUT, "scalable", ctx)
        fname = name + "-symbolic.svg"
        with open(os.path.join(d, fname), "w") as f:
            f.write(sym_svg(body))
        with open(os.path.join(OUT, "16x16", ctx, fname), "w") as f:
            f.write(sym_svg(body, STROKE_16, 16))
    # aliases second pass (so a real icon always wins over an alias of another)
    for name, (ctx, body, aliases) in SYM.items():
        d = os.path.join(OUT, "scalable", ctx)
        for a in aliases:
            a = a if a.endswith("-symbolic") else a
            # symbolic alias and plain alias
            base = a.removesuffix("-symbolic")
            for al in (base + "-symbolic", base):
                p = os.path.join(d, al + ".svg")
                if os.path.lexists(p) or al + ".svg" == name + "-symbolic.svg":
                    continue
                if al == name:   # the plain primary name: also reachable
                    pass
                os.symlink(name + "-symbolic.svg", p)
        plain = os.path.join(d, name + ".svg")
        if not os.path.lexists(plain):
            os.symlink(name + "-symbolic.svg", plain)
    md = os.path.join(OUT, "scalable", "mimetypes")
    for name, (fn, aliases) in MIMES.items():
        with open(os.path.join(md, name + ".svg"), "w") as f:
            f.write(fn())
        for a in aliases:
            link(md, name + ".svg", a)
    pd = os.path.join(OUT, "scalable", "places")
    for name, (back, front, emblem) in FOLDER_VARIANTS.items():
        with open(os.path.join(pd, name + ".svg"), "w") as f:
            f.write(folder_variant(back, front, emblem))
    with open(os.path.join(OUT, "index.theme"), "w") as f:
        f.write(index_theme(ctxs))
    for d, k in keep.items():
        os.makedirs(d, exist_ok=True)
        shutil.move(k, os.path.join(d, "cursors"))
    shutil.rmtree(stash, ignore_errors=True)
    n = sum(len(fs) for _, _, fs in os.walk(OUT))
    n += sum(len(fs) for _, _, fs in os.walk(DARK_OUT))
    print(f"wrote {n} files under {OUT} and {DARK_OUT}")

if __name__ == "__main__":
    main()

# ---------------------------------------------------------------- BL1522: raster PNG export at all freedesktop-required sizes
