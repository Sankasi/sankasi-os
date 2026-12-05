# Overview Workspace Strip — Visual Spec

Owner-approved values for the workspace strip drawn by `overview.rs`. All sizes are logical pixels at scale factor 1; the compositor multiplies by output scale.

## 1. Code status (verified 2026-11-29)

`overview.rs` lines 12–15 define the strip today:

```rust
// BL1410: hub workspace thumbnails are 64 × 40 px tiles in a horizontal row.
const STRIP_H: u32 = 40;
const STRIP_W: u32 = 64;
const STRIP_GAP: u32 = 12;
```

The earlier 164 × 92 size is gone. BL1410 landed; BL2493 (requesting 64 × 40) is satisfied by current code. The gap remains 12 px, not the 6 px cited from the removed Hub section.

## 2. Tile geometry

| Property | Value | Source | Rationale |
|---|---|---|---|
| Width | 64 px | `overview.rs:14`, look-and-feel §2.1 | Matches the Hub thumbnail width that BL1410 adopted; preserves aspect ratio for 16:10 window previews at this scale. |
| Height | 40 px | `overview.rs:13`, look-and-feel §2.1 | Same source; keeps the tile compact enough to leave room for the window grid below. |
| Corner radius | 6 px | look-and-feel §7 `radius.sm` | §2.1 explicitly assigns `radius sm` to workspace thumbnails; `sm` = 6 px per §7 table. |
| Gap between tiles | 12 px | `overview.rs:15`, look-and-feel §6 `space.3` | Code value; equals the `card_pad` / `section_gap` token, appropriate for separating interactive tiles without crowding. Not changed to 6 px because the strip is a top-level navigation element, not an inline chip row. |
| Top margin | 12 px | `overview.rs:16` (`STRIP_TOP`) | Separates the strip from the top bar reserve; matches `space.3`. |

## 3. Active-workspace indicator

| Property | Value | Source |
|---|---|---|
| Border width | 2 px | look-and-feel §2.1 ("Active workspace: 2 px `accent` border") |
| Border colour | `accent` token | look-and-feel §2.1 |
| Border position | Inset, inside the tile's corner radius | look-and-feel §4 keyboard-focus rule ("inset ring … radius = element radius − 2 px"); applied here so the accent border follows the 6 px outer curve with a concentric 4 px inner curve. |
| Hover state | `hover` fill behind tile content, no border change | look-and-feel §4 hover row |
| Keyboard focus | 2 px `focus_ring` inset, shown only on keyboard navigation | look-and-feel §4 focus row |

Inactive tiles have no border; their glass fill and perimeter edge definition (§4 below) provide shape.

## 4. Glass treatment

The strip tiles sit on the overview scrim, which uses the switcher overlay material. Per depth-text-glass-rev1 §2.1:

| Parameter | Value | Source |
|---|---|---|
| Blur | 26 px | depth-text-glass-rev1 §2.1 switcher overlay |
| Saturation | 0.90 | depth-text-glass-rev1 §2.1 switcher overlay |
| Tint α (dark) | 0.64 | depth-text-glass-rev1 §2.1 switcher overlay |
| Tint α (light) | 0.70 | depth-text-glass-rev1 §2.1 switcher overlay |
| Noise α (dark) | 0.016 luminance-only | depth-text-glass-rev1 §1.1 switcher overlay |
| Noise α (light) | 0.014 luminance-only | depth-text-glass-rev1 §1.1 switcher overlay |
| Edge definition α (dark) | 0.10 | depth-text-glass-rev1 §4.2 |
| Edge definition α (light) | 0.14 | depth-text-glass-rev1 §4.2 |

No gloss, no specular highlight, no drop shadow on individual tiles. Depth comes from the scrim's backdrop blur and the tile's perimeter edge definition only.

## 5. "+" new-workspace tile

| Property | Value | Source / rationale |
|---|---|---|
| Size | 64 × 40 px (same as workspace tiles) | Uniform strip rhythm; look-and-feel §2.1 places "+" at end of the same row. |
| Corner radius | 6 px (`radius.sm`) | Matches workspace tiles. |
| Content | 18 × 18 plus glyph centred | look-and-feel §1.3 icon slot size; centred in the 64 × 40 tile. |
| Glyph colour | `text_muted` at rest, `text_primary` on hover | Consistent with launcher dots (§1.1) and other secondary actions. |
| Background | Transparent at rest; `hover` fill on hover | No permanent fill distinguishes it from workspace tiles; the glyph alone signals the action. |
| Border | None (no accent border) | Only existing workspaces carry the active indicator. |
| Position | Immediately after the last workspace tile, same gap (12 px) | look-and-feel §2.1 row structure. |

## 6. Caption rule

At 64 px width with 6 px radius and the body type size (13 px), the string "Workspace 4  Empty" does not fit. The caption is therefore **name-only with contextual empty-state substitution**, never a compound label.

| Condition | Displayed text | Type | Colour | Truncation | Source |
|---|---|---|---|---|---|
| Named workspace | User-assigned name (e.g. "Work", "Dev") | `caption` 12 px / 16 px line | `text_primary` | Single-line ellipsis at tile width minus 8 px inset (4 px each side) | look-and-feel §5 caption role; §2.1 truncation pattern |
| Unnamed + has windows | "Workspace N" where N is the 1-based index | `caption` 12 px / 16 px line | `text_primary` | Ellipsis if name exceeds available width | look-and-feel §5 caption |
| Unnamed + empty | "Empty" alone | `caption` 12 px / 16 px line | `text_muted` | Never truncated (single word fits within 64 px − 8 px inset at 12 px) | look-and-feel §5 caption + `text_muted` for de-emphasised state |
| Active workspace caption | Same text as above | `caption` 12 px / 16 px line | `text_primary` (even when empty-state would normally be muted) | Same truncation | Active tile's accent border already signals selection; caption stays readable at full contrast |

Caption placement: centred horizontally in the tile, baseline 6 px above the tile bottom edge (inside the radius safe area). No caption background or pill.

### Why not "Workspace 4  Empty"

The compound form requires ~110 px at 12 px caption weight 400. At 64 px tile width with 4 px side insets, only ~56 px of text fits — roughly 7–8 characters before ellipsis. Showing both words forces truncation of the more useful one (the index or the name). The empty state is better served by substituting the entire label with "Empty" in `text_muted`, which reads clearly and avoids ellipsis noise. When the user names the workspace, the name always wins; the index is a fallback, not a prefix.

## 7. Acceptance checklist

- [ ] Tile renders at 64 × 40 px logical, radius 6 px, gap 12 px.
- [ ] Active tile shows 2 px inset `accent` border following the corner curve.
- [ ] Hover shows `hover` fill; keyboard focus shows 2 px `focus_ring` inset.
- [ ] Glass uses switcher overlay parameters (blur 26, sat 0.90, tint 0.64/0.70, noise 0.016/0.014 luminance-only, edge 0.10/0.14).
- [ ] "+" tile is 64 × 40, 18 px centred plus glyph, `text_muted` → `text_primary` on hover, no border.
- [ ] Caption is name-only; unnamed-empty shows "Empty" in `text_muted`; truncation uses ellipsis at 56 px max text width.
- [ ] No gloss, no specular, no per-tile shadow.
- [ ] Mock matches these values at 1600 px render width.