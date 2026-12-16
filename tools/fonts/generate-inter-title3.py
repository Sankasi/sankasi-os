#!/usr/bin/env python3
"""Generate the exact §5 title3 weight from bundled OFL Inter (fonttools 4.69.1)."""
from pathlib import Path

from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont

root = Path(__file__).resolve().parents[2]
fonts = root / 'crates/sankasi-toolkit/fonts'
font = TTFont(fonts / 'InterVariable.ttf', recalcTimestamp=False)
axes = {a.axisTag: a.defaultValue for a in font['fvar'].axes}
axes['wght'] = 650
if 'opsz' in axes:
    axes['opsz'] = 14
font = instantiateVariableFont(font, axes, inplace=True)
font.recalcTimestamp = False
assert 'fvar' not in font and font['OS/2'].usWeightClass == 650
font.save(fonts / 'Inter-Title3.ttf')
