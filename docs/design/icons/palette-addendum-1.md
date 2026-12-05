# Palette Addendum 1 — Corrected Icon Tile Stops (2 Dec 2026)

Supersedes §1 and §5 checks 3/4/5/7 of `colourful-everywhere.md`. All 14 hues now
pass white-glyph ≥ 3:1 on **both** stops and 10–18 % luminance step. Glyph ink is
white for every hue; no dark-ink fallback needed (amber/lime/teal darkened to meet
the floor while retaining hue identity). No gloss, no highlight band, ever.

## Corrected stops (sRGB hex) and measured contrast

| Hue       | Dark top / bottom   | D CW-t / CW-b | D step | Light top / bottom  | L CW-t / CW-b | L step |
|-----------|---------------------|---------------|--------|---------------------|---------------|--------|
| sky       | #4A9FF5 / #4594E5   | 3.04 / 3.56   | 14.4 % | #5DA1DF / #5696D1   | 3.02 / 3.52   | 14.3 % |
| indigo    | #7B8CFF / #7383EF   | 3.31 / 3.83   | 13.5 % | #8996EA / #808CDB   | 3.02 / 3.51   | 13.9 % |
| violet    | #B07CFF / #A474EF   | 3.24 / 3.76   | 13.8 % | #B08AE5 / #A481D6   | 3.02 / 3.52   | 14.0 % |
| magenta   | #EB72B8 / #DC6AAC   | 3.02 / 3.51   | 14.0 % | #D680B3 / #C877A7   | 3.03 / 3.54   | 14.3 % |
| coral     | #E87D6E / #D97566   | 3.04 / 3.52   | 13.7 % | #D4887C / #C67F74   | 3.02 / 3.52   | 14.0 % |
| amber     | #C59245 / #B88840   | 3.04 / 3.55   | 14.3 % | #BA965B / #AE8C55   | 3.03 / 3.52   | 13.9 % |
| lime      | #81A83A / #789D36   | 3.03 / 3.52   | 14.0 % | #8BA550 / #829A4A   | 3.03 / 3.53   | 14.0 % |
| teal      | #3DAD92 / #38A288   | 3.03 / 3.51   | 13.6 % | #52AA98 / #4C9F8E   | 3.05 / 3.54   | 13.8 % |
| cyan      | #3FAAB2 / #3A9FA6   | 3.03 / 3.52   | 13.8 % | #54A8AE / #4E9DA3   | 3.04 / 3.52   | 13.9 % |
| blue      | #5B9CFC / #5592EC   | 3.03 / 3.50   | 13.6 % | #6D9DE2 / #6693D3   | 3.04 / 3.52   | 13.6 % |
| emerald   | #3DAF6F / #38A367   | 3.05 / 3.57   | 14.6 % | #53AC7D / #4DA175   | 3.05 / 3.53   | 13.6 % |
| rose      | #E57C8F / #D67485   | 3.03 / 3.51   | 13.8 % | #D28695 / #C47D8B   | 3.04 / 3.54   | 14.1 % |
| tangerine | #D28B59 / #C48253   | 3.04 / 3.53   | 13.9 % | #C4916A / #B78763   | 3.03 / 3.53   | 14.3 % |
| slate     | #8A96A8 / #818C9D   | 3.33 / 3.87   | 13.9 % | #919CAD / #8792A2   | 3.05 / 3.53   | 13.7 % |

CW = white-glyph contrast ratio (1.0 / Y_stop, linear-light). Step = (Y_top − Y_bot) / Y_top.

## Corrected acceptance checks (replace §5 checks 3, 4, 5, 7)

**Check 3 — Gloss ban (reworded).** Sample every row of the tile interior outside
the glyph bounding box. No row may have a pixel brighter than the gradient's own
interpolated Y at that row by more than 0.010 (highlight-band detector). Across
each row, left-to-right ΔY ≤ 0.005 (no horizontal gradient). The old "max−min ≤
0.010 of top Y" clause is deleted: it was incompatible with any visible gradient.

**Check 4 — Contrast floor.** White glyph Y / stop_Y ≥ 3.0 in linear light against
**both** the top and bottom stops. Verified values in table above; all ≥ 3.00.

**Check 5 — Gradient step.** Top stop lighter than bottom by 10–18 % relative
luminance: (Y_top − Y_bot) / Y_top ∈ [0.10, 0.18]. Verified values in table above;
all 13.5–14.6 %. Reject flat (0 %) or inverted gradients.

**Check 7 — Glyph stroke (scoped).** Applies only to Sankasi's own glyph set
(`design/icons/sankasi/*.svg`). Measure thickest stem at rendered size; must equal
spec weight ±0.25 px. Third-party and system-theme glyphs are exempt — their stroke
weights are owned by their respective themes, not by this primitive.