# BL3792 — Settings Sidebar Ethernet Glyph

## Asset

- **File:** `ethernet.svg` (glyph-only, no tile)
- **Load as:** `icons/ethernet.svg` via the existing Settings sidebar icon loader
  (same path convention as `eye.svg`, `leaf.svg`, `logs.svg`)
- **Motif:** RJ45 plug — rectangular body with clip tab on top and three contact
  pins inside; readable at 16–20 px

## Style contract

| Property        | Value                                                    |
|-----------------|----------------------------------------------------------|
| viewBox         | `0 0 24 24`                                              |
| Stroke          | `currentColor`, weight `1.5`, round cap/join             |
| Fill            | `none`                                                   |
| Glyph fraction  | ~0.61 of tile (body spans 10 × 11 in a 24-unit frame)   |
| Optical centre  | Centred at (12, 12); visual centroid aligns to tile mid  |

Matches `eye.svg`, `logs.svg`, `leaf.svg` conventions exactly. The compositor
applies the tile background separately; this file carries only the white glyph.

## Tile hue

**sky** — same category hue as Wi-Fi per `colourful-everywhere.md` §1:

| Theme | Top stop  | Bottom stop |
|-------|-----------|-------------|
| Dark  | `#4A9FF5` | `#4594E5`   |
| Light | `#5DA1DF` | `#5696D1`   |

Stops from `palette-addendum-1.md`. White glyph contrast ≥ 3:1 against both
stops (verified: 3.04 / 3.56 dark, 3.02 / 3.52 light).

## Where it goes

Settings sidebar → **Network** row. Show this glyph when a wired Ethernet
connection is active; fall back to the existing Wi-Fi tile otherwise. The tile
renderer uses the sky hue for both states (network category).

## Acceptance check

Run against the production render at scale 2, linear-light sampling:

1. **Glyph renders:** `ethernet.svg` loads without error; white strokes visible
   against the sky tile at 20 px slot size.
2. **Stroke weight:** thickest stem measures 1.5 ± 0.25 px at rendered size
   (`palette-addendum-1.md` §check 7).
3. **Contrast floor:** white glyph Y / bottom_stop_Y ≥ 3.0 for both dark and
   light sky stops.
4. **Gloss ban:** tile passes `palette-addendum-1.md` §check 3 — no highlight
   band, no horizontal gradient component > 0.005 ΔY.
5. **Category coherence:** Network row hue resolves to `sky` via the §1
   category map; automated lookup confirms match (`colourful-everywhere.md`
   §check 8).
6. **Visual parity:** glyph optical size is 0.61 ± 0.03 of the 20 px tile
   (12.2 ± 0.6 px), matching adjacent Settings sidebar glyphs.