# Glass addendum (dark transmission) — BL4199 (2 Dec 2026)

## Ruling

The shipped dark glass materials read as flat grey over `fluid-default-dark` because
tint alpha 0.64 + saturation 0.80 (re-retooled by BL4916: blur 44, saturation 1.7, tint 0.32 — BL5010 raises the saturation further (owner reference 25-40% tint, sat 1.4-1.8)) transmits only ~25 % of the wallpaper's luma range
and ~33 % of its chroma. Saturation < 1.0 actively desaturates the backdrop. Re-ruled
dark materials below boost transmission while keeping text ≥ 4.5:1 (BL2386), no gloss,
no edge (dark-elevation addendum 2), and window title bars unlifted (addendum 1).
**Light theme is unchanged.**

## Revised dark-theme material values

| Material             | Blur | Sat   | Tint α | Tint RGB      | Lift  | Notes                          |
|----------------------|------|-------|--------|---------------|-------|--------------------------------|
| chrome (top bar)     | 44   | 1.7   | 0.32   | [14, 14, 20]  | +0.00 | Liquid Glass class (BL4916); BL5010: sat 1.7, tint stays 0.32 so the wallpaper colour visibly bleeds through (owner reference) |
| chrome (title bar)   | 44   | 1.7   | 0.32   | [14, 14, 20]  | +0.00 | Liquid Glass class (BL4916); BL5010 sat 1.7; unlifted per addendum 1 |
| popover              | 16   | 1.7   | 0.34   | [16, 16, 22]  | +0.00 | Menu text sharp at 16 px blur; BL5010 sat 1.7, tint 0.34  |
| status popover       | 16   | 1.7   | 0.34   | [16, 16, 22]  | +0.00 | Matches popover                |
| launcher             | 20   | 1.7   | 0.34   | [14, 14, 20]  | +0.00 | Largest area, needs colour; BL5010 sat 1.7, tint 0.34     |
| notification         | 16   | 1.7   | 0.34   | [16, 16, 22]  | +0.00 | Matches popover                |

Blur reductions preserve backdrop structure; saturation > 1.0 restores chroma lost in
the blur pass. Tint RGB shifted neutral-cool to avoid warming the Obsidian palette.
No backdrop luminance lift: lift would reduce contrast headroom against bright
wallpaper regions and risk BL2386 failures.

## Acceptance checks (over fluid-default-dark, the test machine scale 2)

| Check                        | Method                                              | Pass     |
|------------------------------|-----------------------------------------------------|----------|
| Bar luma transmission        | (bar_Y_max − bar_Y_min) / (wp_Y_max − wp_Y_min)    | ≥ 0.40   |
| Bar chroma transmission      | bar_C_mean / wp_C_mean (CIELCh)                     | ≥ 0.55   |
| Popover luma transmission    | Same ratio over popover region                      | ≥ 0.38   |
| Text contrast (bright wp)    | text_primary vs chrome over brightest wp region     | ≥ 4.5:1  |
| Text contrast (dark wp)      | text_primary vs chrome over darkest wp region       | ≥ 4.5:1  |
| No gloss / no edge           | Perimeter max−min Y ≤ ±0.005 of local Y             | pass     |
| Title-bar unlifted           | Title-bar tint lift == 0.000                        | pass     |

## WORK

WORK: Update `material.chrome`, `material.popover`, `material.launcher`,
`material.notification` dark entries in `sankasi-themes.json` to the table above.

WORK: Update compositor glass shader to accept saturation > 1.0 and apply the
neutral-cool tint RGB; verify GPU path on the test machine (BL4199 pipeline confirmation).

WORK: Add bar/popover luma and chroma transmission checks to the visual-test
suite using fluid-default-dark as the reference backdrop.

WORK: Re-run BL2386 contrast suite across all six materials; log any tint-alpha
clamp triggered by §2.2 fallback (+0.02 increments, max +0.06).

WORK: Confirm light-theme material values are untouched; add a regression test
that fails if any light-theme glass parameter changes without explicit approval.