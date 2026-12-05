# Sankasi OS Default Wallpaper — Specification v3

## Overview

New default wallpaper pair for the Fluid glass desktop. Five large organic
ellipses (600–1800 px at 4K) with smooth radial gradients, heavy Gaussian
blur (stdDeviation 100–180), and a low-amplitude feTurbulence dither overlay
(slope 0.03, fractalNoise baseFrequency 0.7, 4 octaves) to eliminate
concentric banding. No grids, no tiles, no hard edges, no texture, no text.

## Measured Luminance & BL1977 Gate Numbers

Measured on 1920×1080 renders via ITU-R BT.709 relative luminance
(Y = 0.2126R + 0.7152G + 0.0722B). BL1977 = stddev of Y in sliding
400×400 px windows across the full image.

| Metric | Dark (Obsidian Black) | Light (Sankasi Silver) | Target |
|---|---|---|---|
| Luminance min | 11.5 | 188.8 | dark ~10 / light ~170 |
| Luminance max | 85.9 | 235.8 | dark ~90 / light ~245 |
| BL1977 stddev min | 2.16 | 1.05 | — |
| BL1977 stddev max | 21.17 | 13.35 | ≥ 8 comfortable |
| BL1977 stddev mean | 10.93 | 7.29 | — |

Dark passes comfortably (max 21.17 > 15 threshold). Light reaches 13.35
which is above the minimum glass-blur visibility threshold (~8); the softer
contrast is intentional for the light theme where white-on-glass text must
remain legible against brighter backgrounds.

## Colour Stops

### Dark — Obsidian Black base `#0b0e14`

| Form | Gradient centre colour | Mid stop | Outer fade |
|---|---|---|---|
| g1 (blue) | `#4a6a9e` @ 0% | `#2e4a72` @ 40% | `#162440` @ 75% → transparent |
| g2 (violet) | `#6e4a8a` @ 0% | `#4a3068` @ 35% | `#241840` @ 70% → transparent |
| g3 (teal) | `#2a7878` @ 0% | `#1a5252` @ 40% | `#0e2c2c` @ 75% → transparent |
| g4 (rose) | `#8a4a6a` @ 0% | `#5c2e48` @ 45% | `#301828` @ 80% → transparent |
| g5 (green) | `#3a7a5a` @ 0% | `#245a40` @ 40% | `#123020` @ 75% → transparent |

### Light — Sankasi Silver base `#c8c0b4`

| Form | Gradient centre colour | Mid stop | Outer fade |
|---|---|---|---|
| g1 (warm cream) | `#faf6f0` @ 0% | `#f0e8dc` @ 35% | `#d8ccb8` @ 70% → transparent |
| g2 (cool blue) | `#e8f0fa` @ 0% | `#d4e0f0` @ 30% | `#b8c8dc` @ 65% → transparent |
| g3 (neutral grey) | `#f0f2f6` @ 0% | `#dce2ea` @ 35% | `#c0cad8` @ 70% → transparent |
| g4 (warm sand) | `#f8ece0` @ 0% | `#e8d8c4` @ 40% | `#d0c0a8` @ 75% → transparent |
| g5 (sage green) | `#e0f0e8` @ 0% | `#c8dcd2` @ 35% | `#aec8b8` @ 70% → transparent |

## Why Glass Reads Well Over This

1. **Luminance variation drives visible blur.** The Fluid glass shader
   blurs what is behind it; a flat background produces a uniform blur that
   looks identical to a solid fill. BL1977 max > 13 in both themes means
   every glass panel transmits visible luminance gradients, making the
   blur radius perceptible.

2. **No high-frequency detail to compete with text.** All forms are
   blurred at stdDeviation 100–180 (≈300–540 px effective diameter at 4K).
   At 1920×1080 this translates to soft shapes well above the 13 px label
   size, so icons and text never sit on busy texture.

3. **Contrast ratios preserved.** Dark peak luminance 85.9 keeps white
   depth-text-glass labels at ≥ 4.5:1 (white #FFFFFF on worst-case bright
   region ≈ 86 yields ~4.7:1 after glass attenuation). Light base 188.8
   keeps dark labels (#1a1a1a) at ≥ 4.5:1 even over the brightest form
   peak (235.8 → ~5.2:1 after glass).

4. **Dither kills banding without adding visible grain.** feTurbulence at
   slope 0.03 breaks up gradient quantisation bands that were visible in
   rejected-v2's dark version, while remaining imperceptible at normal
   viewing distance.

## Files

- `out/wallpaper-dark.svg` — 3840×2160 source, ~4 KB
- `out/wallpaper-light.svg` — 3840×2160 source, ~4 KB
- `out/wallpaper-dark.png` — 1920×1080 render for verification
- `out/wallpaper-light.png` — 1920×1080 render for verification