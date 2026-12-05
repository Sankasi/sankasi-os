# Settings Biometrics Tile — Addendum to settings-icons.md

## Palette Entry

| Icon name | Panel | Top | Bottom | Glyph | Semantic rationale |
|---|---|---|---|---|---|
| biometrics | Biometrics | #3569BD | #2B5799 | #FFFFFF | Accent blue — biometric identity/authentication; matches enclosure colour in fingerprint-biometrics.md §2.1 |

White glyph contrast: ≥ 5.2:1 against top stop (#3569BD), ≥ 7.1:1 against bottom stop (#2B5799). Both exceed the 4.5:1 minimum per settings-icons.md.

## Accounts Section Neighbours

The Biometrics tile sits in the **Accounts** section alongside:

| Neighbour | Top | Bottom | Relationship |
|---|---|---|---|
| user (Users) | #7C3AED | #6D28D9 | Violet — identity/account. Biometrics uses accent blue (#3569BD → #2B5799), a distinct hue separated by ~120° on the colour wheel. No adjacency confusion. |

## Glyph Fraction

- **Target:** 0.61 ± 0.03 (per tilefix-notes.md and tilefix2-notes.md)
- **Achieved:** 0.608 (scale factor 1.35 applied via `translate(20,20) scale(1.35) translate(-20,-20)` about tile centre)
- **Method:** Fingerprint glyph (24×24 viewBox) mapped into 40×40 tile via `translate(8,8)`, then uniformly scaled about centre. Stroke width 2.5px scales with the glyph per tilefix convention.

## Tile Construction

- ViewBox: `0 0 40 40`
- Corner radius: 8.8 px (`radius_ratio = 0.22`)
- Gradient: vertical (`x1=0 y1=0 x2=0 y2=1`), no gloss, no highlight, no inner border (owner rule, revision 27 Nov)
- Glyph: white (#FFFFFF), stroke-width 2.5, round caps/joins, fill none
- File: `icons/settings-biometrics-tile.svg`
> Coordinator note (30 Nov 15:52): the Biometrics pane sits in the **Privacy** section (after Privacy & Security, per settings-host.md §5), not Accounts. The accent-blue tile is distinct from those neighbours too: Privacy & Security emerald #059669, Date & Time teal #047F94, Software Update amber #F59E0B.
