# BL3736 — Dark-surface elevation (design ruling, 2 Dec 2026)

## Ruling

Multiplicative shadows cannot read on near-black surfaces: multiplying
near-black yields near-black. On Obsidian Black, elevation is instead
communicated by a **1 px additive perimeter edge** at a level-scaled white
alpha, plus a **surface tint lift** that makes higher surfaces measurably
lighter than the page. Shadows (§8) remain in the compositor for light-theme
parity and reduce-transparency fallback, but they are not the depth signal on
dark. This stays flat: no gloss, glare, specular highlight, inner bevel or
directional top-edge-only stroke. The edge is uniform on all four sides so it
never reads as a light source.

Light theme is **unchanged**: Sankasi Silver's surface luminance (~0.92) gives
multiplicative shadows ample headroom; adding an edge there would double the
depth cue and violate the existing approved look.

## Per-level values (dark only)

Applies to every elevated surface on Obsidian Black: Store cards (§11),
Settings cards, popovers (§2), status popovers (§2.4), windows (§3), dialogs
and sheets. e0 is the page/content plane and carries neither edge nor lift.

| Level | Edge α (white, additive) | Surface tint lift | Applies to                      |
|-------|--------------------------|-------------------|---------------------------------|
| e0    | 0.00                     | +0.00             | Page, sidebars, flat controls   |
| e1    | 0.07                     | +0.018            | Store cards, Settings cards     |
| e2    | 0.10                     | +0.030            | Popovers, tooltips              |
| e2_l  | 0.11                     | +0.034            | Status popovers (Power/User/Vol/Wi-Fi) |
| e3    | 0.13                     | +0.045            | Top bar, notifications, launcher|
| e4    | 0.16                     | +0.060            | Active windows, dialogs, sheets |

Edge is rendered as a 1 px inside stroke composited **additively** over the
surface fill (not multiplied). Tint lift is applied to the surface's base
token colour before glass/tint compositing; for glass surfaces it adds to the
tint channel, for opaque surfaces it lifts the fill directly. Both values are
linear-light; encode back to sRGB for the compositor.

## Acceptance checks (900×508 @ scale 2 → 1800×1016 physical)

Each check samples a 4 px band centred on the stated location, averages
luminance (Y from linear RGB), and compares against the reference. All must
pass on the production render of the named screen.

| Level | Screen / surface                         | Check                                                          | Pass        |
|-------|------------------------------------------|----------------------------------------------------------------|-------------|
| e1    | Store card vs page                       | ΔY(card_inner_edge − page_adjacent)                            | ≥ 0.045     |
| e1    | Store card hover                         | Edge α rises to 0.10; tint lift +0.028                         | within ±0.005 |
| e2    | App-menu popover vs top-bar backdrop     | ΔY(popover_inner_edge − bar_below)                             | ≥ 0.065     |
| e2_l  | Volume popover vs top-bar backdrop       | ΔY ≥ e2 check + 0.008                                          | ≥ 0.073     |
| e3    | Top bar vs wallpaper                     | ΔY(bar_bottom_edge − wallpaper_just_below)                     | ≥ 0.085     |
| e4    | Active window vs desktop                 | ΔY(window_inner_edge − desktop_adjacent)                       | ≥ 0.10      |
| e4→e3 | Active → inactive window focus change    | Edge α falls 0.16 → 0.13; lift 0.060 → 0.045 over 140 ms std | monotonic   |
| flat  | Any elevated surface                     | No pixel exceeds local tangent-plane luminance by > edge α+0.01| no gloss    |

The flat check bans directional highlights: sample eight points around the
perimeter; max − min luminance must stay within ±0.008 of the nominal edge α.

## Work items

WORK: Add `elevation.dark_edge` and `elevation.dark_lift` tokens per level to
`sankasi-themes.json` (Obsidian Black only; Sankasi Silver entries are 0.00).

WORK: Update the compositor's surface painter to draw the 1 px additive
inside stroke and apply the tint lift before glass compositing; gate on the
active theme being dark. Keep multiplicative shadow passes intact for light.

WORK: Update Store card painter (`apps/store/src/design.rs::card_surface`) to
read the new tokens and emit the edge + lift at rest and at hover (e1 → e1
hover values above). Verify with the e1 acceptance check on the Store screen.

WORK: Update popover and window painters to consume the same tokens at their
respective levels; add the e2/e2_l/e3/e4 acceptance checks to the compositor
visual-test suite.

WORK: Add the flat/gloss ban check to the per-render CI gate so no future
change reintroduces a directional highlight under the guise of "edge".

WORK: Document this ruling in `look-and-feel.md` §8 as a dark-theme addendum
so future reviewers do not re-file BL3736; link back to this spec.

# dark-elevation.md addendum — BL3742 / BL3736 / BL4052 (2 Dec 2026)

## Ruling 1 — BL3742: title-bar tint lift dropped; edge kept

The e4/e3 tint lift (+0.060 / +0.045 linear) is **not applied to window
title bars**. Title text must keep ≥ 4.5:1 contrast over the chrome and any
bright wallpaper behind it (BL2386); lifting the translucent chrome pushes
the worst-case luminance above that floor. The 1 px additive edge still
draws at full e4/e3 α on the title bar perimeter so focus separation reads.

Surfaces that keep the full tint lift: Store/Settings cards (e1), popovers
(e2), status popovers (e2_l), top bar, notifications, launcher (e3),
dialogs and sheets (e4). Only the window title bar (`material.chrome` on
SSDs) is exempted. Title ink stays `text_primary`; do not darken it to
compensate.

## Ruling 2 — BL3736: sampling method and per-level thresholds

Replace "4 px band average" with **peak-row ΔY**: sample the single
physical pixel row/column on the inside edge with the highest Y, compare
against the median Y of a 4 px band centred 4 px outside the surface
boundary (away from corners), both in linear light. This captures the
edge without dilution and is scale-invariant.

Updated acceptance thresholds (peak-row vs outer-band median):

| Level | Surface                         | Min ΔY |
|-------|---------------------------------|--------|
| e1    | Store card vs page              | 0.045  |
| e1 h  | Store card hover                | 0.065  |
| e2    | Popover vs top-bar backdrop     | 0.065  |
| e2_l  | Status popover vs top-bar       | 0.073  |
| e3    | Top bar vs wallpaper            | 0.085  |
| e4    | Active window vs desktop        | 0.10   |

Flat/gloss ban unchanged: eight perimeter samples, max − min ≤ ±0.008 of
nominal edge α.

## Ruling 3 — BL4052/BL3741: glass-surface edge ordering

Confirmed. On glass surfaces (popovers, top bar, notifications, launcher),
the compositor glass pass re-tints client pixels. The additive edge MUST
be drawn **by the compositor glass pass after tinting**, composited
additively over the already-tinted output. Drawing the edge before tint
would have it attenuated by the tint alpha and fail the ΔY thresholds.

## WORK

WORK: Update compositor SSD painter to skip tint lift on `material.chrome`
title bars; keep the e4/e3 additive edge at full α. Re-run BL2386 contrast
suite; four previously-failing tests should now pass.

WORK: Replace the 4 px band-average sampler in the visual-test harness
with peak-row-vs-outer-band-median; update thresholds to the table above.

WORK: Move edge draw call into the compositor glass pass for all
`material.popover`, `material.chrome` (top bar only), `material.launcher`
and notification surfaces; assert edge renders post-tint in GPU tests.

WORK: Add a regression test that fails if title-bar tint lift > 0.000 or
if glass-surface edge is drawn pre-tint.

# Dark-elevation addendum 2 — BL3736 revision (2 Dec 2026)

## Decision

The 1 px additive inside edge specified in addendum 1 **is rescinded** for all
dark-theme surfaces. On Obsidian Black glass (`material.popover`, `chrome`,
`launcher`) the edge's peak-row ΔY of 0.045–0.10 crosses the outline-perception
threshold (~0.035 on near-black) and dominates the e4 shadow, violating
look-and-feel §11 ("no outline in normal mode"). §11 **stands unamended**.

Depth on dark is now conveyed by **tint lift alone** plus **strengthened
multiplicative shadows tuned for dark backdrops**. No perimeter stroke, no
directional highlight, no gloss. Flat ban unchanged: eight perimeter samples,
max − min luminance ≤ ±0.005 of local surface Y.

## Per-level values (dark only, replaces addendum 1 table)

| Level | Edge α | Tint lift | Dark shadow: contact (y/blur/α) | Dark shadow: ambient (y/blur/α) | Applies to |
|-------|--------|-----------|----------------------------------|----------------------------------|------------|
| e0    | 0.00   | +0.000    | —                                | —                                | Page, sidebars |
| e1    | 0.00   | +0.028    | 1 / 2 / 0.18                     | 4 / 12 / 0.16                    | Store/Settings cards |
| e2    | 0.00   | +0.042    | 1 / 2 / 0.22                     | 8 / 20 / 0.22                    | Popovers, tooltips |
| e2_l  | 0.00   | +0.048    | 1 / 2 / 0.24                     | 10 / 24 / 0.26                   | Status popovers |
| e3    | 0.00   | +0.058    | 1 / 2 / 0.26                     | 14 / 32 / 0.30                   | Top bar, notifications, launcher |
| e4    | 0.00   | +0.074    | 2 / 3 / 0.30                     | 28 / 64 / 0.42                   | Active windows, dialogs, sheets |

Tint lift is linear-light, applied before glass compositing. Shadows use the
theme `shadow` token tinted to `[12, 12, 18]` on dark (never pure black).
Light theme is **unchanged**: Sankasi Silver keeps multiplicative shadows from
§8 and zero edge/lift.

## Acceptance checks (peak-row sampler, 900×508 @ scale 2)

| Level | Surface                      | Check                                       | Pass      |
|-------|------------------------------|---------------------------------------------|-----------|
| e1    | Store card vs page           | ΔY(card_inner − page_adjacent)              | ≥ 0.025   |
| e1 h  | Store card hover             | Lift +0.038; shadow α ×1.15                 | ±0.004    |
| e2    | Popover vs top-bar backdrop  | ΔY(popover_inner − bar_below)               | ≥ 0.038   |
| e2_l  | Status popover vs top-bar    | ΔY ≥ e2 + 0.006                             | ≥ 0.044   |
| e3    | Top bar vs wallpaper         | ΔY(bar_bottom − wallpaper_below)            | ≥ 0.052   |
| e4    | Active window vs desktop     | ΔY(window_inner − desktop_adjacent)         | ≥ 0.068   |
| flat  | Any elevated surface         | Perimeter max−min Y ≤ ±0.005 of local Y     | no edge   |
| outline | Any elevated surface       | Peak-row edge ΔY vs adjacent surface        | ≤ 0.035   |

The outline cap (≤ 0.035) is the binding constraint: any render exceeding it
fails CI regardless of other metrics.

## WORK

WORK: Remove `elevation.dark_edge` token and the compositor's 1 px additive
inside-stroke pass for all dark-theme surfaces. Keep `elevation.dark_lift`.

WORK: Update `sankasi-themes.json` Obsidian Black `elevation.levels` with the
dark shadow layers above; Sankasi Silver entries unchanged.

WORK: Update Store card painter (`apps/store/src/design.rs::card_surface`) to
drop edge draw, apply new lift, and emit e1 dark shadow at rest / hover.

WORK: Update popover, status-popover, top-bar, launcher and window painters
to consume new lift + dark shadow values; remove glass-pass edge ordering
from addendum 1 (edge no longer exists).

WORK: Replace visual-test suite thresholds with the table above; add the
outline-cap check (peak-row ΔY ≤ 0.035) as a hard CI gate.

WORK: Re-run BL2386 title-bar contrast suite with new e4/e3 lift (+0.074 /
+0.058); confirm ≥ 4.5:1 still holds over bright wallpaper.

# Dark-elevation addendum 3 — BL3764 window depth (2 Dec 2026)

## Decision

The compositor cannot lift an active window's body (app-drawn) or title bar
(BL2386 contrast exemption). Active-window depth on dark is carried by the
**toolkit `window_bg` token**, not by the compositor. The e4 ΔY inner-vs-desktop
check is **replaced** by a shadow-visibility check; no edge, no gloss, title
bar stays at base chrome luminance.

## Token values (Obsidian Black only)

| State    | Token                | Lift (linear) | Notes                              |
|----------|----------------------|---------------|------------------------------------|
| Active   | `window_bg.focused`  | +0.074        | Matches addendum 2 e4 tint lift    |
| Inactive | `window_bg.unfocused`| +0.028        | Matches addendum 2 e1; recedes     |

Apps read this token for their root panel fill. Title bars (`material.chrome`)
remain unlifted per addendum 1 ruling 1. Sankasi Silver entries are unchanged.

## Acceptance checks (replaces addendum 2 e4 row)

| Check                          | Method                                                        | Pass      |
|--------------------------------|---------------------------------------------------------------|-----------|
| Active window shadow visibility| ΔY(desktop @ 8 px outside edge − desktop @ 64 px outside)     | ≥ 0.032   |
| Active vs inactive focus change| `window_bg` transitions +0.074 → +0.028 over 140 ms std ease | monotonic |
| Title-bar contrast (BL2386)    | Text vs chrome over bright wallpaper                          | ≥ 4.5:1   |
| Outline cap                    | Peak-row edge ΔY at window perimeter vs adjacent desktop      | ≤ 0.035   |

The shadow-visibility check samples linear Y on the desktop along the window's
longest edge, 8 px and 64 px from the boundary, avoiding corners. Threshold
0.032 is derived from the e4 dark shadow ambient layer (28/64/0.42) against
Obsidian Black.

## WORK

WORK: Add `window_bg.focused` (+0.074) and `window_bg.unfocused` (+0.028) to
`sankasi-themes.json` under Obsidian Black; Sankasi Silver = 0.00.

WORK: Update toolkit root-panel painters (GTK/Qt/Sankasi toolkit) to read
`window_bg` instead of hard-coded dark fills; wire focus-state listener to
swap tokens on activate/deactivate with 140 ms std ease.

WORK: Replace the e4 `window_inner − desktop_adjacent ≥ 0.068` test in the
visual-test suite with the shadow-visibility check above; keep outline cap.

WORK: Re-run BL2386 contrast suite to confirm title bar still passes at 4.5:1
(no lift applied there).

WORK: Update `docs/backlog.md` BL3764 to reference this addendum and close.

# Dark-elevation addendum 4 — BL3764 regression fix (2 Dec 2026)

## Decision

Addendum 3's `window_bg.focused` +0.074 linear lift raised every app PAGE above
its in-app cards (+0.028 e1), inverting hierarchy: cards read as recesses.
Terminal canvas lifted to grey, destroying Obsidian depth. **Rescinded.**

## Token values (Obsidian Black only, replaces addendum 3 table)

| Token                    | Lift (linear) | Scope                                   |
|--------------------------|---------------|-----------------------------------------|
| `window_bg.focused`      | +0.018        | Active window outer frame/chrome only   |
| `window_bg.unfocused`    | +0.000        | Inactive window frame                   |
| `window_canvas`          | +0.000        | Content canvases (Terminal, editor)     |
| `page_bg`                | +0.000        | App page/sidebar base (no global lift)  |
| Card/panel inside page   | page + e1     | RELATIVE: card = page_Y + 0.028 always  |

Cards are **always lighter than their immediate page**. The e1 lift (+0.028)
is applied relative to the local page luminance, not to a fixed token. This
guarantees card ΔY ≥ 0.025 vs page regardless of theme tuning.

## Terminal canvas

`window_canvas` = +0.000 for Terminal and any text-primary content surface.
Canvas stays at base Obsidian Black (Y ≤ 0.012 linear). Text contrast is
preserved; depth comes from chrome shadow, not canvas lift.

## Active vs inactive window distinction

Conveyed by **shadow only** (addendum 2 e4 dark shadow: contact 2/3/0.30,
ambient 28/64/0.42 active; e1 shadow inactive). Frame lift delta is +0.018
vs +0.000 — visible on close inspection but not the primary signal. Title
bar text stays `text_primary`, unlifted per addendum 1 ruling 1. No edge.

## Acceptance checks (replaces addendum 3 checks)

| Check                        | Method                                      | Pass     |
|------------------------------|---------------------------------------------|----------|
| Card vs page (every app)     | ΔY(card_inner − page_adjacent), peak-row    | ≥ 0.025  |
| Terminal canvas luminance    | Y(canvas_centre), linear                    | ≤ 0.012  |
| Active window shadow         | ΔY(desktop@8px − desktop@64px outside edge) | ≥ 0.032  |
| Active/inactive focus change | Shadow transitions e4→e1 over 140 ms std    | monotonic|
| Outline cap                  | Peak-row edge ΔY at any perimeter           | ≤ 0.035  |

## WORK

WORK: Revert `window_bg.focused` from +0.074 to +0.018; set
`window_bg.unfocused` to +0.000 in `sankasi-themes.json` Obsidian Black.

WORK: Add `window_canvas` token (+0.000); bind Terminal and text-canvas
painters to it instead of `window_bg`. Verify canvas Y ≤ 0.012.

WORK: Change card/panel painters to compute fill as `page_Y + 0.028`
(relative) instead of reading a fixed e1 token. Assert card > page in CI.

WORK: Update visual-test suite: replace addendum 3 checks with the five
acceptance checks above; add per-app card-vs-page sweep across Store,
Settings panes, Files, and Terminal.

WORK: Re-run design review; target score recovery ≥ 3.1 with no card-recess
findings and Terminal canvas restored to Obsidian black.