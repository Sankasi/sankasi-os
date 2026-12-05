# Settings Tile Icon Glyph Fraction Fixes

Target glyph fraction: **0.61 ± 0.03** (range 0.58–0.64)
Tile size: 40 × 40 viewBox, rendered at 160 px for measurement.

| Icon | Before | After | Scale applied |
|---|---|---|---|
| settings-security | 0.463 | 0.600 | 1.3175 |
| settings-datetime | 0.512 | 0.600 | 1.1914 |
| settings-display | 0.512 | 0.600 | 1.1914 |
| settings-volume-low | 0.512 | 0.606 | 1.1914 |
| settings-volume-mute | 0.512 | 0.606 | 1.1914 |
| settings-notifications | 0.537 | 0.606 | 1.1359 |
| settings-wifi | 0.688 | 0.600 | 0.8866 |
| settings-keyboard | 0.713 | 0.600 | 0.8555 |
| settings-shield | 0.706 | 0.613 | 0.8640 |

All nine glyphs were scaled uniformly about the tile centre (20, 20) using an SVG `<g transform>` wrapper. Tile colours, gradients, corner radius and glyph semantics are unchanged. No other icons were modified.