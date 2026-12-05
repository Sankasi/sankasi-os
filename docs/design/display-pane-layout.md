# Settings > Display Pane — Unified Vertical Layout (BL3750)

Viewport: 900 × 508 logical (scale 2). Footer clearance: 32 px (§6.1). Reset band sits at y 476–508.
Supersedes conflicting heights in BL4010/BL4039/BL4062; satisfies BL4070 containment.

## Layout table (logical px)

| Element | 1 monitor | 2 monitors | Notes |
|---|---|---|---|
| Pane top padding | 16 | 16 | space.4 |
| Arrangement card height | 136 | 152 | BL4423 (design bl4423-sizes, 4 Dec): was 152 / 184; displays in more than one row (one above another) keep 184; a lone monitor's caption may be 200 px wide; includes tile + stand + caption + pad (2 monitors 192 until BL4295: the Refresh Rate row ended 6 px into the 32 px clearance; the arithmetic below leaves out the two section headings; design to confirm 184) |
| Card internal padding | 12 | 12 | card_pad, all sides |
| Tile screen (16:9) | 96 × 54 | 112 × 63 each | true aspect; max-width 320 |
| Bezel | 3 | 3 | uniform, radius sm |
| Stand (neck+base) | 10 | 10 | omitted for built-in; space reserved |
| Caption block (2 lines) | 34 | 34 | 6 px gap from stand, 2 px between lines |
| Caption bottom clearance | ≥ 8 | ≥ 8 | BL4062 / BL4070 |
| Section gap after card | 24 | 24 | space.6 |
| Resolution row | 28 | 28 | row token |
| Orientation row | 28 | 28 | row token |
| Refresh Rate row | 28 | 28 | row token |
| Scale row | 28 | 28 | row token |
| Brightness row | 28 | 28 | slider row |
| Identify button row | 28 | 28 | primary action |
| Row-to-row gap | 8 | 8 | space.2 between control rows |

## First-screen visibility and scroll rule

- **First screen MUST show Resolution and Refresh Rate without scrolling** at 900×508.
  - 1-mon bottom of Refresh Rate: 16+136+24+28+8+28+8+28 = **276 px** (well above fold).
  - 2-mon bottom of Refresh Rate: 16+152+24+28+8+28+8+28 = **292 px**.
- Controls below the fold (Scale, Brightness, Identify) may scroll.
- At END of scroll, last row bottom ≤ 476 px (508 − 32 footer clearance).
- Scrollbar thumb always visible when content exceeds viewport (§6.1).

## Acceptance checks (render test at 900×508 scale 2)

1. All caption ink lies inside arrangement card with ≥ 8 px bottom clearance (1-mon & 2-mon).
2. Tile screen aspect matches reported mode (post-rotation); bezel = 3 px uniform.
3. Stand present for external connectors, absent for built-in; baseline aligns across mixed sets.
4. Resolution + Refresh Rate rows fully visible at scroll offset 0.
5. Last control row bottom ≤ 476 px at max scroll.
6. Row heights = 28 px; gaps = 8 px; section gap after card = 24 px.
7. Primary monitor shows 4 px accent strip at screen top; non-primary has none.
8. Number badge: 20 × 20 circle, inset 6 px from screen top-left, below strip.

## WORK

- [ ] Update `apps/settings/src/panels/mod.rs` Display pane to use these exact sizes.
- [ ] Add render tests asserting checks 1–8 at 900×508 scale 2 for 1-mon and 2-mon.
- [ ] Close BL4070; annotate BL4010/BL4039/BL4062 as superseded by this spec.
- [ ] Verify on next tour with pixel comparison against reference crops.