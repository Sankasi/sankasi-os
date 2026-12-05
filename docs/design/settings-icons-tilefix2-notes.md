# Settings Tile Icon Glyph Fraction Fixes

Target fraction: **0.61 ± 0.03** (glyph bbox size / tile size)

Method: uniform `<g transform="translate(20,20) scale(S) translate(-20,-20)">` wrapping all glyph elements, scaling about tile centre. Tile colours, gradients, corner radius and glyph meaning preserved. Stroke weights scale uniformly with the glyph.

## Fixed Icons

| Icon | Before | After | Scale |
|---|---|---|---|
| settings-desktop | 0.5563 | 0.6062 | 1.0965 |
| settings-do-not-disturb | 0.5563 | 0.6062 | 1.0965 |
| settings-language | 0.5563 | 0.6062 | 1.0965 |
| settings-privacy | 0.5563 | 0.6062 | 1.0965 |
| settings-storage | 0.5563 | 0.6062 | 1.0965 |
| settings-update | 0.5563 | 0.6062 | 1.0965 |
| settings-accessibility | 0.6500 | 0.6000 | 0.9385 |
| settings-airplane-mode | 0.6562 | 0.6062 | 0.9296 |
| settings-bluetooth | 0.6562 | 0.6062 | 0.9296 |
| settings-brightness | 0.6562 | 0.6062 | 0.9296 |
| settings-clock | 0.6562 | 0.6062 | 0.9296 |
| settings-globe | 0.6562 | 0.6062 | 0.9296 |
| settings-image | 0.6562 | 0.6062 | 0.9296 |
| settings-info | 0.6562 | 0.6062 | 0.9296 |
| settings-mouse | 0.6562 | 0.6062 | 0.9296 |
| settings-palette | 0.6500 | 0.6062 | 0.9385 |
| settings-play | 0.6562 | 0.6062 | 0.9296 |
| settings-printer | 0.6562 | 0.6062 | 0.9296 |
| settings-settings | 0.6562 | 0.6062 | 0.9296 |

## Previously Fixed (not touched this round)

settings-security, settings-datetime, settings-display, settings-volume-low, settings-volume-mute, settings-notifications, settings-wifi, settings-keyboard, settings-shield

## Measurement Method

Rendered each SVG at 160×160 px via `rsvg-convert -w 160`, decoded PNG with a stdlib-only decoder, identified white pixels (R>240, G>240, B>240, A>200), computed bounding box of white pixel extent, converted back to 40×40 tile coordinates, and reported max(bbox_w, bbox_h) / 40 as the fraction.