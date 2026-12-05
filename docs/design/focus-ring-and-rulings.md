# Sankasi OS — Focus Ring & Pending Rulings Spec

Owner-approved addendum to `depth-text-glass.md` and `look-and-feel.md`.
Resolves the focus-ring contrast failure against `text_link` tokens and
settles two pending backlog conflicts. All values are exact; builders must
not interpolate.

---

## 1. Problem statement

The existing `focus_ring` token (`#95C3F6` dark, `#0F3F8F` light) was tuned
against the old accent-derived text colours. The new `text_link` family
introduced in `depth-text-glass.md` §2 sits much closer in luminance:

| Theme | Old ring vs text_link | Old ring vs text_link_on_glass | Old ring vs text_primary |
|---|---|---|---|
| Dark | **1.28:1** | **1.12:1** | **1.65:1** |
| Light | **1.46:1** | **1.17:1** | **1.71:1** |

WCAG 2.2 SC 1.4.11 (Non-text Contrast) requires ≥ 3:1 for UI components
against adjacent colours. A focused link or field is effectively invisible.
A single solid ring colour cannot satisfy ≥ 3:1 against *both* a variable
glass backdrop and the light/dark text it surrounds, so this spec introduces
a **2-colour (inner/outer) ring** for all materials.

---

## 2. New focus ring design

### 2.1 Token definitions

Four new tokens replace the single `focus_ring` for rendering purposes.
The old `focus_ring` token is **retained in the theme file** as a fallback
for high-contrast and legacy consumers but must not be used for keyboard
focus rendering on standard surfaces.

| Token | Dark hex | Light hex | Role |
|---|---|---|---|
| `focus_ring_outer` | `#FFFFFF` | `#000000` | Outer stroke: contrasts with the surface |
| `focus_ring_inner` | `#0A1828` | `#F0F4FA` | Inner stroke: contrasts with adjacent text/content |
| `focus_ring_opaque_outer` | `#FFFFFF` | `#000000` | Same as above; aliased for opaque-pane clarity |
| `focus_ring_opaque_inner` | `#0E1420` | `#F0F4FA` | Slightly warmer dark inner for opaque surfaces |

### 2.2 Geometry

| Property | Value | Notes |
|---|---|---|
| Total ring width | 2 px | Unchanged from `look-and-feel.md` §4 |
| Outer stroke | 1 px | Painted first, against the surface |
| Inner stroke | 1 px | Painted inside the outer, against the content |
| Offset / gap | 0 px | Ring is inset flush to the element boundary |
| Radius | Element radius − 1 px (min 2 px) | Concentric with the element; outer edge follows element boundary |
| Appearance trigger | Keyboard navigation only | Never on pointer interaction; persists until blur or pointer event |
| Transition | Instant (no animation) | Per `look-and-feel.md` §4 table |

### 2.3 Measured contrast ratios

All ratios computed via WCAG 2.x relative luminance. Glass surface colours
are worst-case transmitted tones derived from `depth-text-glass.md` §4.1
tint parameters over bright/dark wallpaper extremes.

#### Dark theme (Obsidian Black)

| Material | Ring layer | Against | Ratio | Pass? |
|---|---|---|---|---|
| Opaque pane | Outer `#FFFFFF` | Surface `#1A1D23` | **16.88:1** | ✅ ≥ 3:1 |
| Opaque pane | Inner `#0E1420` | `text_link` `#6AAFE6` | **7.80:1** | ✅ ≥ 3:1 |
| Opaque pane | Inner `#0E1420` | `text_primary` `#F1F3F4` | **16.56:1** | ✅ ≥ 3:1 |
| Glass (single) | Outer `#FFFFFF` | Glass surface `#454649` | **9.44:1** | ✅ ≥ 3:1 |
| Glass (single) | Inner `#0A1828` | `text_link_on_glass` `#7EB8FF` | **8.68:1** | ✅ ≥ 3:1 |
| Glass (single) | Inner `#0A1828` | `text_primary` `#F1F3F4` | **16.07:1** | ✅ ≥ 3:1 |
| Glass (stacked) | Outer `#FFFFFF` | Stacked surface `#343538` | **12.26:1** | ✅ ≥ 3:1 |
| Glass (stacked) | Inner `#0A1828` | `text_link_on_glass_stacked` `#9CCAFF` | **10.48:1** | ✅ ≥ 3:1 |

#### Light theme (Sankasi Silver)

| Material | Ring layer | Against | Ratio | Pass? |
|---|---|---|---|---|
| Opaque pane | Outer `#000000` | Surface `#F4F5F7` | **19.25:1** | ✅ ≥ 3:1 |
| Opaque pane | Inner `#F0F4FA` | `text_link` `#0E5CA8` | **6.11:1** | ✅ ≥ 3:1 |
| Opaque pane | Inner `#F0F4FA` | `text_primary` `#1A1D23` | **15.29:1** | ✅ ≥ 3:1 |
| Glass (single) | Outer `#000000` | Glass surface `#BBBFC4` | **11.36:1** | ✅ ≥ 3:1 |
| Glass (single) | Inner `#F0F4FA` | `text_link_on_glass` `#0B4F8A` | **7.61:1** | ✅ ≥ 3:1 |
| Glass (single) | Inner `#F0F4FA` | `text_primary` `#1A1D23` | **15.29:1** | ✅ ≥ 3:1 |
| Glass (stacked) | Outer `#000000` | Stacked surface `#C5C9CE` | **12.62:1** | ✅ ≥ 3:1 |
| Glass (stacked) | Inner `#F0F4FA` | `text_link_on_glass_stacked` `#0A4274` | **9.31:1** | ✅ ≥ 3:1 |

### 2.4 High-contrast mode

High-contrast themes (`hc_dark`, `hc_light`) retain their existing
`focus_ring` values (`#ff8a5c` dark, `#5a1a0a` light from `tokens.json`).
These already exceed 3:1 against HC backgrounds and text. The 2-colour
ring is **not applied** in high-contrast mode; the single solid ring
remains sufficient because HC palettes have greater luminance separation.

### 2.5 Reduce-transparency mode

When `prefers-reduced-transparency` is active, all surfaces resolve to
opaque tokens. The 2-colour ring still applies using the opaque-pane
values (`focus_ring_opaque_outer` / `focus_ring_opaque_inner`). No
special override is needed.

### 2.6 Owner-rule compliance

- **No gloss or glare:** The ring uses flat solid strokes only. No gradient,
  no glow, no bloom, no directional highlight. Depth continues to come from
  shadows and blur exclusively.
- **No specular appearance:** The outer white/black stroke is a uniform
  perimeter line, identical on all sides. It reads as a definition boundary,
  not a catch-light.
- **Consistent with `edge_definition`:** The inner stroke serves the same
  perceptual role as the `edge_definition` token in `depth-text-glass.md` §3
  but at higher contrast for accessibility. They are independent tokens.

---

## 3. Pending rulings

### 3.1 Recording chip position (shell-micro-visuals §3.1 vs BL1885)

**Conflict:** `shell-micro-visuals.md` §3.1 places the recording indicator
chip between the clock and Show Desktop. BL1885 states the clock is fixed
at the right edge with all status items positioned to its left.

**Ruling: BL1885 wins.**

The clock is the anchor element of the right cluster (`look-and-feel.md`
§1.3). Its position is fixed at the rightmost edge of the status area,
immediately left of Show Desktop. All status indicators — including the
recording chip — sit to the **left** of the clock in the standard status
item sequence. The recording chip is a transient status indicator, not a
permanent shell control; it joins the status item row and scrolls with
other indicators when space is constrained.

**Exact placement:** The recording chip appears as the leftmost status item
when active, immediately right of the notification bell. When inactive, it
is absent (no reserved space). The clock never moves.

### 3.2 Launcher labels (BL1795 vs BL1705, resolved by BL2091)

**Conflict:** BL1795 requests launcher app labels; BL1705 specifies
two-line labels for disambiguation. BL2091 has already been implemented.

**Ruling: BL2091 stands. Labels are one line at 13 px with tooltip.**

- Launcher tiles use a single-line `body` label (13 px / 18 px line-height),
  truncating with ellipsis. This matches `look-and-feel.md` §2.2.
- Full app name is available via tooltip on hover/focus after 400 ms delay.
- Two-line labels (BL1705) are **rejected**: they increase tile height from
  88 px to ~106 px, reducing visible apps in the 480 px max-height launcher
  from 5 rows to 4. The tooltip provides the same information without
  sacrificing grid density.
- BL1795 is satisfied by the existing one-line label; no further action needed.

### 3.3 Switcher card layout (BL1797)

**Ruling: Exact layout values for the Alt+Tab switcher card.**

The switcher overlay uses elevation e4 (`depth-text-glass.md` §1.2) and
the `material.switcher` glass treatment (§4.1). Card layout:

| Property | Value | Notes |
|---|---|---|
| Card size | 192 × 144 px | 4:3 aspect ratio; accommodates window thumbnail + label |
| Card radius | `lg` (14 px) | Matches window/card radius role |
| Thumbnail area | 192 × 120 px | Top region; clipped to card radius top corners |
| Label area | 192 × 24 px | Bottom strip; app name centred, `caption` 12 px `text_primary` |
| Card gap | 16 px | Horizontal and vertical spacing between cards |
| Selected card | 2 px `focus_ring_outer` + 1 px `focus_ring_inner` ring | Uses the new 2-colour ring; outer against overlay surface, inner against thumbnail |
| Overlay padding | 32 px | Minimum margin from screen edge to nearest card |
| Max columns | 5 | Wraps to next row beyond this; centres horizontally |
| Max rows | 3 | Scrolls vertically if exceeded |
| Active indicator | `accent` dot (6 px) centred below label | Matches top-bar active-app dot convention |
| Inactive card opacity | 0.70 | Visual hierarchy without shadow change |
| Entry animation | Scale 0.96 → 1.0 over 140 ms standard ease | Consistent with popover open timing |

---

## 4. Builder checklist

| Area | Item | Spec section | Acceptance criterion |
|---|---|---|---|
| theme/tokens | Add `focus_ring_outer` token (dark `#FFFFFF`, light `#000000`) | §2.1 | Present in both theme variants |
| theme/tokens | Add `focus_ring_inner` token (dark `#0A1828`, light `#F0F4FA`) | §2.1 | Present in both theme variants |
| theme/tokens | Add `focus_ring_opaque_outer` / `focus_ring_opaque_inner` | §2.1 | Aliased or distinct per material |
| compositor/focus | Render 2-colour ring (1 px outer + 1 px inner) | §2.2 | Total 2 px; outer painted first |
| compositor/focus | Ring radius = element radius − 1 px, min 2 px | §2.2 | Concentric; no clipping at small radii |
| compositor/focus | Keyboard-only trigger; no pointer-show | §2.2 | Ring absent on mouse/touch interaction |
| compositor/focus | Contrast ≥ 3:1 outer vs surface (all materials) | §2.3 | Automated test passes for all six material/theme combos |
| compositor/focus | Contrast ≥ 3:1 inner vs text_link and text_primary | §2.3 | Automated test passes for all six material/theme combos |
| compositor/focus | High-contrast mode retains single solid ring | §2.4 | HC themes unchanged; 2-colour bypassed |
| compositor/focus | Reduce-transparency uses opaque-pane ring values | §2.5 | Verified under `prefers-reduced-transparency` |
| shell/topbar | Recording chip left of clock, right of notifications | §3.1 | Clock position unchanged; chip is transient status item |
| shell/launcher | One-line 13 px labels with tooltip (BL2091) | §3.2 | No two-line labels; tooltip shows full name |
| shell/switcher | Card 192 × 144 px, 16 px gap, lg radius | §3.3 | Matches table exactly |
| shell/switcher | Selected card uses 2-colour focus ring | §3.3 | Outer + inner visible on keyboard nav |
| shell/switcher | Max 5 columns, 3 rows, 32 px overlay padding | §3.3 | Centred; scrolls if exceeded |
| audit | Remove direct `focus_ring` usage in standard-theme renderers | §2.1 | Grep confirms zero standard-theme single-ring draws |
| audit | Verify old `focus_ring` retained for HC fallback | §2.4 | Token present in hc_dark and hc_light |

---

## Appendix A — Token additions required

Add to `sankasi-themes.json` (both dark and light):

```
focus_ring_outer            // §2.1 outer stroke against surface
focus_ring_inner            // §2.1 inner stroke against content
focus_ring_opaque_outer     // §2.1 opaque-pane outer (may alias focus_ring_outer)
focus_ring_opaque_inner     // §2.1 opaque-pane inner (#0E1420 dark / #F0F4FA light)
```

Existing `focus_ring` token: **retained** for high-contrast themes and
legacy fallback. Do not delete.

## Appendix B — Deprecated usage

| Old usage | Replacement |
|---|---|
| Single `focus_ring` stroke on standard-theme surfaces | 2-colour `focus_ring_outer` + `focus_ring_inner` |
| Recording chip between clock and Show Desktop | Chip as leftmost status item, right of bell, left of clock |
| Two-line launcher labels (BL1705) | One-line 13 px + tooltip (BL2091) |