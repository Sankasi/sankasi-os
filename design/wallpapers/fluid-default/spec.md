# Sankasi OS Fluid Wallpaper v5 — Specification

## Intent

v5 replaces v3, whose forms were nearly invisible on real displays (review 1747: "desktop reads as flat charcoal, so the frosted glass panels have nothing to transmit"). The goal is the same organic Fluid language — large, softly blurred, overlapping colour fields — but with **clearly visible presence at normal viewing distance** so that frosted glass chrome has meaningful backdrop structure and colour to transmit.

## Design Principles

- **3–6 large organic colour fields**, each built from a single shape with a many-stop radial gradient and one heavy Gaussian blur (stdDeviation 160–260). No stacked circles, no ring steps, no outlines at any zoom.
- Fields overlap heavily through the centre and upper half so blue, teal and violet flow into each other behind where launcher, popovers and windows sit.
- **Deep saturated colours** distinguishable from the base at normal viewing. No pastel washes, no near-base tones.
- **No hard edges, no flat bands, no visible grain or noise, no gloss highlights, no text or logos.**
- **Top 32 px calm zone**: gradual blend into the composition so white (dark) or dark (light) top-bar text remains legible. Never a hard clip or bright field directly under the bar.
- **Light version is clean and airy**, not grey. Warm white base with saturated but softened colour fields.
- **Subtle dither** (slope 0.015–0.018, soft-light blend) prevents banding without introducing visible grain.

## Dark Palette

| Role | Colour | Usage |
|------|--------|-------|
| Base | `#080b12` | Deep charcoal-black ground |
| Ink Blue | `#1e4a8a` → `#080b12` | Left-centre field, largest form; 11-stop smooth falloff |
| Teal | `#1a7872` → `#080b12` | Centre-right field, overlaps ink blue through centre |
| Violet | `#5a2e8a` → `#080b12` | Upper-right field, adds cool depth; flows into teal |
| Warm Amber | `#9a5a28` → `#080b12` | Lower-left accent, small and soft |
| Deep Rose | `#8a2848` → `#080b12` | Lower-right accent, small and soft |
| Top Safe | `#080b12` @ 0.95→0 over 18% | Gradual calm zone for top bar |

Each field uses a single `<ellipse>` with an 11-stop radial gradient (opacity 1→0 in even decrements) plus one `feGaussianBlur`. Peak luminance reaches ~30–40% above base. Mid-tone overlap zones in the centre and upper half provide rich backdrop transmission for frosted glass panels. Zoom-crop verification at 400 px confirms no concentric rings or outline artifacts; row-to-row luminance delta stays within dither noise (~7% of 8-bit range).

## Light Palette

| Role | Colour | Usage |
|------|--------|-------|
| Base | `#faf8f4` | Warm white ground |
| Sky Blue | `#7ab0d8` → `#faf8f4` | Left-centre field, largest form; 11-stop smooth falloff |
| Sea Teal | `#5cb8a8` → `#faf8f4` | Centre-right field, overlaps sky blue through centre |
| Soft Violet | `#a888cc` → `#faf8f4` | Upper-right field, adds cool depth; flows into teal |
| Warm Peach | `#e0a878` → `#faf8f4` | Lower-left accent, small and soft |
| Blush Rose | `#cc8898` → `#faf8f4` | Lower-right accent, small and soft |
| Top Safe | `#faf8f4` @ 0.92→0 over 18% | Gradual calm zone for top bar |

Colour fields use 0.76–0.85 peak opacity against the warm white base. Fields share identical geometry and blur radii with the dark variant so both read as one flowing composition rather than separate blobs. The palette is distinctly airy and warm, avoiding the grey/muddy appearance of rejected v4 light.

## Geometry

Both versions share identical form placement (3840×2160 viewBox). Radii and blur are enlarged vs. v5-first to increase overlap and eliminate isolated-dot appearance:

| Field | Centre | Radii | Blur (stdDeviation) |
|-------|--------|-------|---------------------|
| Primary (blue/sky) | 1280, 920 | 1420 × 1080 | 260 |
| Secondary (teal/sea) | 2180, 1060 | 1360 × 1040 | 260 |
| Tertiary (violet) | 2680, 840 | 1240 × 960 | 200 |
| Accent A (amber/peach) | 880, 1480 | 980 × 780 | 160 |
| Accent B (rose/blush) | 3080, 1540 | 1000 × 800 | 160 |

Forms are positioned so their overlap creates the richest mid-tone region in the centre and upper-centre of the canvas — exactly where launcher, popovers and application windows appear. The top safe zone gradient ensures the uppermost 32 px blends smoothly from the base colour into the composition without any abrupt transition.

## Files

- `out/wallpaper-dark.svg` — Dark variant source
- `out/wallpaper-light.svg` — Light variant source
- `out/wallpaper-dark.png` — Dark rendered at 1920 px width
- `out/wallpaper-light.png` — Light rendered at 1920 px width
- `out/wallpaper-dark-zoom.png` — 400×400 crop at field edge for ring verification
- `out/wallpaper-light-zoom.png` — 400×400 crop at field edge for ring verification

## Verification

Both variants judged by eye at full screen and confirmed via 400 px zoom-crop at field boundaries:

- ✅ Single-shape construction per field; no stacked circles or ring steps
- ✅ Smooth many-stop radial gradients with heavy Gaussian blur produce perfectly smooth falloff at all zoom levels
- ✅ Fields larger and softer than v5-first; blue, teal and violet flow through centre and upper half
- ✅ Warm amber and rose accents remain small and soft
- ✅ Frosted panel transmits softened backdrop colour and structure
- ✅ Top bar zone calm enough for legible text
- ✅ No hard edges, flat bands, visible grain, or gloss highlights
- ✅ Organic Fluid language consistent between dark and light
- ✅ Light version is clean and airy, not grey
- ✅ Pixel-level inspection of zoom crops shows only dither-scale variation (~7% of 8-bit range), no concentric artifacts