# Alt+Tab Switcher Tile Layout — Spec

Supersedes any prior switcher tile guidance. Values are exact for builders; no
guessing required. All tokens reference `depth-text-glass-rev1.md` and
`sankasi-themes.json`. This spec addresses BL1797 (preview ≥ 70 % of selected
tile) and BL1786 (aspect-fit previews, readable labels, no "— Sankasi OS" suffix).

---

## 1. Tile geometry

### 1.1 Base tile size

- **Tile width:** 328 px
- **Tile height:** derived from preview aspect ratio, clamped:
  - Let `pw × ph` be the captured preview pixel size (window interior, excluding
    window chrome).
  - Preview area inside tile = `(328 − 2 × 12) × (H − 44)` where 12 px is the
    horizontal inset and 44 px is the reserved caption band at the bottom.
  - Choose `H` so that the preview rendered with **contain** fit fills at least
    **70 % of the tile area**. For a 16:9 preview this yields `H = 236 px`
    (preview rect 304 × 171 = 51 984 px²; tile area 328 × 236 = 77 408 px²;
    ratio = 67.2 % before rounding → use **H = 228 px** giving preview
    304 × 171 in a 328 × 228 tile = 74 784 px², ratio = **69.5 %**; final
    approved value is **H = 224 px**, preview 304 × 171, tile area 73 472 px²,
    ratio = **70.7 %**). ✓
  - **Clamp range:** 192 px ≤ H ≤ 264 px. Below 192 px the caption band crowds
    the preview; above 264 px portrait windows waste horizontal space.
- **Corner radius:** 14 px (matches Settings outer corners per review §Shared).

### 1.2 Preview placement

- **Horizontal inset:** 12 px each side → preview max width = 304 px.
- **Vertical inset:** 12 px top, 32 px bottom (caption band) → preview max
  height = H − 44.
- **Fit mode:** `contain` (letterbox). Preserve exact window aspect ratio within
  ±2 % (BL1786 acceptance). Letterbox gutters show the tile surface, not black.
- **Preview corner radius:** 10 px (inset from tile radius to avoid clipping
  artifacts at the tile edge).
- **Preview border:** none. The selection treatment sits behind the preview, not
  around it.

### 1.3 Caption band (bottom 32 px)

- **Height:** 32 px fixed, full tile width minus horizontal insets.
- **Content:** icon badge + title label, left-aligned, vertically centred.
- **Background:** same as tile surface (selection fill extends behind it on
  selected tile).

---

## 2. Typography and icon badge

### 2.1 Title label

- **Position:** left edge at 12 px + 28 px (icon badge width + 8 px gap) =
  **48 px** from tile left. Vertically centred in the 32 px caption band
  (baseline offset per font metrics; Inter Medium 13 px caps height ≈ 9.4 px →
  centre line at y = H − 16 px).
- **Size/weight:** **13 px / 18 px line-height, Medium (500)**. Meets BL1786
  minimum body role (13/18 px).
- **Token:** `text_primary_on_glass` (per depth-text-glass §2 glass text roles).
  Falls back to `text_primary` if glass-specific token unavailable. Never
  `accent` (fails 4.5:1 on dark surfaces per review §Shared Tokens).
- **Truncation:** single line, ellipsis after **24 em**. Strip trailing
  " — Sankasi OS" or " - Sankasi OS" before display (BL1786).
- **Contrast:** ≥ 4.5:1 against the selected-tile fill at its specified alpha
  (§3.1). Validated worst-case in depth-text-glass §2.2.

### 2.2 Icon badge

- **Size:** **28 × 28 px** square, corner radius 6 px.
- **Position:** left edge at **12 px** from tile left, vertically centred in
  caption band (top = H − 32 + 2 = H − 30 px).
- **Source:** application icon, scaled with bilinear filtering. No drop shadow
  on the badge itself.
- **Selected state:** unchanged. Badge does not receive a highlight ring; the
  selection fill behind it provides sufficient differentiation.

---

## 3. Selected-state treatment

Addresses BL1797 directly: the selection must sit **behind** the preview and
must not outweigh it.

### 3.1 Selection fill

- **Token:** `selection` (from `sankasi-themes.json`; dark = `#3569BD`, light =
  `#3569BD`).
- **Alpha:** **0.18** dark theme, **0.16** light theme. At this alpha over the
  switcher overlay backdrop (tint α 0.64 dark / 0.70 light per
  depth-text-glass-rev1 §2.1), the resulting composite is perceptibly tinted
  but never opaque. The preview transmits through the fill unimpeded.
- **Extent:** full tile interior, corner radius 14 px. Painted **before** the
  preview and caption content in z-order.
- **No ring, no brighter border.** A 1 px inner edge definition at
  `edge_definition` α = **0.10** dark / **0.14** light
  (depth-text-glass-rev1 §4.2) provides crisp boundary without competing with
  preview content. This replaces any opaque selection outline.

### 3.2 Accent marker

- **Type:** vertical bar, 3 px wide, full caption-band height (32 px), corner
  radius 1.5 px.
- **Position:** flush with tile left edge, inside the 12 px horizontal inset
  (left = 12 px). Vertically spans the caption band only (top = H − 32).
- **Token:** `accent` at full opacity. This is the sole saturated selection
  signal; it carries identity without expanding the fill's visual weight.
- **Unselected tiles:** marker absent.

### 3.3 Preview on selected tile

- Identical size, position and corner radius as unselected (§1.2). No scale
  change, no additional shadow, no brightness boost. The selection is expressed
  entirely by the fill + accent marker behind/beside the preview.

---

## 4. Unselected tiles

- **Fill:** none. The switcher overlay backdrop (blur 26 px, sat 0.90, tint α
  0.64 dark per depth-text-glass-rev1 §2.1) is the tile surface.
- **Edge definition:** 1 px inner stroke at `edge_definition` α = **0.06** dark
  / **0.08** light. Visible enough to delineate tiles against busy backdrops
  without reading as a border.
- **Hover (pointer):** raise `edge_definition` to 0.10 dark / 0.14 light; no
  fill change. Keyboard navigation uses the selected state exclusively.
- **Opacity:** preview and caption at full opacity. No dimming of unselected
  tiles (review §23 warns against reversible focus transitions that dim
  inactive content).

---

## 5. Spacing and panel layout

### 5.1 Inter-tile gap

- **Horizontal gap:** **16 px** between adjacent tile edges.
- **Vertical gap:** N/A (single-row layout). If future multi-row is needed,
  use 16 px vertical as well.

### 5.2 Panel padding

- **Horizontal padding:** **24 px** from panel inner edge to first/last tile.
- **Vertical padding:** **20 px** top and bottom.
- **Panel corner radius:** 18 px (4 px larger than tile radius for nested
  containment hierarchy).
- **Panel material:** `material.switcher_overlay` per depth-text-glass-rev1
  §2.1 (blur 26 px, sat 0.90, tint α 0.64 dark / 0.70 light, noise α 0.016
  dark / 0.014 light luminance-only). Edge definition 0.10 dark / 0.14 light
  (§4.2). Elevation e4 per depth-text-glass §1.1.

### 5.3 Maximum tiles visible

- At 1920 px viewport width, panel max width = 1920 − 2 × 120 = 1680 px.
- Tiles per row = floor((1680 − 2 × 24 + 16) / (328 + 16)) = **4**. Beyond 4
  windows, paginate horizontally with 80 px scroll increment; do not shrink
  tiles below 328 px width.

---

## 6. Extreme aspect ratios

### 6.1 Very wide windows (> 21:9, e.g. ultrawide spreadsheets)

- Tile width remains 328 px. Preview contain-fits within 304 × (H − 44).
- Letterbox gutters appear above and below the preview. Gutters show the tile
  surface (selection fill on selected tile, overlay backdrop on unselected).
- Do **not** crop or zoom. Aspect fidelity is mandatory (BL1786 ±2 %).
- If aspect > 3:1, reduce tile height to the 192 px clamp minimum to avoid
  excessive vertical gutter.

### 6.2 Very tall / portrait windows (< 9:16, e.g. chat, code editors)

- Tile width remains 328 px. Preview contain-fits; letterbox gutters appear
  left and right.
- Do **not** stretch or crop. Portrait previews will be narrower than the tile;
  this is correct and preferred over distortion.
- Caption band remains 32 px regardless of preview width.

### 6.3 Square and near-square windows

- No special handling. Contain fit naturally centres the preview.

---

## 7. Token summary (dark theme / Obsidian Black)

| Role | Token | Value | Source |
|---|---|---|---|
| Selection fill | `selection` @ 0.18 α | #3569BD @ 18 % | sankasi-themes.json |
| Accent marker | `accent` | #3569BD | sankasi-themes.json |
| Tile edge (selected) | `edge_definition` @ 0.10 α | per theme | depth-text-glass-rev1 §4.2 |
| Tile edge (unselected) | `edge_definition` @ 0.06 α | per theme | §4 above |
| Caption text | `text_primary_on_glass` | per theme | depth-text-glass §2 |
| Overlay backdrop | `material.switcher_overlay` | blur 26, sat 0.90, tint 0.64, noise 0.016 lum | depth-text-glass-rev1 §2.1, §1.1 |
| Panel elevation | e4 | per depth-text-glass §1.1 | base spec |

Light theme substitutes corresponding `_light` values from the same sources.

---

## 8. Acceptance criteria (testable)

1. **BL1797 area ratio:** Headless switcher render with a 16:9 window selected.
   Preview rect area ÷ tile area ≥ 0.70. With H = 224 px: 304 × 171 /
   (328 × 224) = 0.707. ✓
2. **BL1797 fill token:** Sampled pixel in selected tile fill region (outside
   preview, inside tile) matches `selection` token at specified alpha within
   ±2 % per-channel tolerance. No brighter colour present.
3. **BL1786 aspect fidelity:** Preview rect aspect ratio matches source window
   aspect ratio within ±2 %.
4. **BL1786 label size:** Rendered caption text cap height ≥ 13 px equivalent
   (Inter Medium 13 px at 1× scale).
5. **BL1786 no suffix:** No displayed title ends with "Sankasi OS".
6. **Selection z-order:** Preview pixels are composited above selection fill;
   fill is never painted over preview content.
7. **Extreme aspects:** 3:1 landscape and 1:3 portrait windows render without
   crop or distortion; tile height clamps to [192, 264] px.
8. **Material compliance:** Switcher overlay blur, saturation, tint alpha and
   noise match depth-text-glass-rev1 §2.1 exactly.
---

Builder note (BL1797): section 3.2 gives the accent marker as both "flush with tile left edge" and "left = 12 px", which overlaps the 28 px icon badge at 12 px; the edge-flush reading was used (marker at the tile edge, in the caption band).

---

# Addendum (design, review screen 31 findings 2 and 3)

All values are exact for builders; where this addendum conflicts with the base
spec, **this addendum wins**.

---

## A1. Adaptive tile width by preview aspect ratio

Base spec §1.1 fixes tile width at 328 px for all windows. Review finding (2)
observes that portrait and tall windows produce narrow previews inside that
fixed width, wasting horizontal space and weakening recognition. The base
spec's preference for aspect fidelity (§6.2) is preserved; tile **width** now
adapts so the preview fills a consistent horizontal proportion of the card.

> **BL9029 supersedes the 75 % fill rule below:** the tile width is `clamp(180 x ar + 24, 208, 328)`, the preview at the well's height plus the
> 24 px side inset, so no tile carries empty bands and a portrait tile is always narrower than a landscape one. Worked widths: 16:9 328 (clamped),
> 3:2 294, 4:3 264, 5:4 249, 1:1 and taller 208 (clamped). The 75 % table in A1.2 is historical.

### A1.1 Width rule

Let `ar = pw / ph` be the captured preview aspect ratio (window interior,
excluding chrome). Let `W_max = 328 px`, `W_min = 208 px`, `H = 224 px`
(base spec §1.1). Preview max height inside tile = `H − 44 = 180 px`.

- If `ar ≥ 16/9` (landscape or standard): `W = W_max = 328 px`. No change from
  base spec. Preview fills 304 px width as before.
- If `ar < 16/9`: compute the width that lets the contain-fit preview fill at
  least **75 % of the tile width**:
  - Preview rendered width at height 180 px = `180 × ar`.
  - Required: `(180 × ar) / (W − 24) ≥ 0.75` → `W ≤ (180 × ar) / 0.75 + 24`.
  - Clamp: `W = clamp( (180 × ar) / 0.75 + 24, W_min, W_max )`.
- **Minimum width:** `W_min = 208 px`. Below this the caption band cannot hold
  icon badge (28 px) + gap (8 px) + meaningful label text at 13 px. At 208 px
  the available label width is `208 − 24 − 36 = 148 px` ≈ 11 em, sufficient
  for a truncated document name.
- **Maximum width:** `W_max = 328 px`. Never exceeds base spec.

### A1.2 Worked examples

| Window aspect | ar    | Computed W | Clamped W | Preview width | Fill ratio |
|---------------|-------|------------|-----------|---------------|------------|
| 16:9          | 1.778 | 328        | 328       | 304           | 92.7 %     |
| 4:3           | 1.333 | 328        | 328       | 240           | 78.9 %     |
| 1:1           | 1.000 | 264        | 264       | 180           | 74.4 %     |
| 3:4           | 0.750 | 208        | 208       | 135           | 73.4 %     |
| 9:16          | 0.563 | 208        | 208       | 101           | 55.1 %*    |

*At 9:16 the minimum-width floor prevents further shrinkage. The preview is
narrower than 75 % but the tile remains legible. This is acceptable per base
spec §6.2 (correctness over distortion).*

### A1.3 Height unchanged

Tile height remains `H = 224 px` for all widths. The clamp range
[192, 264] px from base spec §1.1 still applies when derived from extreme
aspects; adaptive width does not alter height computation.

### A1.4 Panel layout with variable-width tiles

- **Inter-tile gap:** 16 px (unchanged from base spec §5.1), measured between
  adjacent tile edges regardless of individual tile widths.
- **Panel padding:** 24 px horizontal (unchanged from base spec §5.2).
- **Alignment:** tiles are left-aligned within the panel row. Variable widths
  do not centre or justify; the selection accent marker (§3.2 base spec)
  provides the primary spatial anchor.
- **Maximum tiles visible:** computed dynamically. At 1920 px viewport, panel
  max width = 1680 px. Sum tile widths + gaps until the next tile would exceed
  the panel inner width. Minimum guaranteed visible = **4 tiles** (all at
  W_max). With mixed aspects, more tiles may fit; never shrink tiles below
  W_min to fit additional ones. Paginate horizontally with 80 px scroll
  increment when tiles exceed visible capacity.
- **Rearrangement:** when selection moves between tiles of different widths,
  animate the position shift over 140 ms (ease-out). Do not reflow unselected
  tiles' internal content; only their panel-relative x-position changes.

### A1.5 Acceptance criteria (additive)

9. **Adaptive width range:** headless render of a 3:4 portrait window produces
   a tile width in [208, 328] px matching the formula in §A1.1 within ±1 px.
10. **Preview fill at min width:** at W_min = 208 px, preview width ≥ 100 px
    and caption label area ≥ 140 px.
11. **Mixed-aspect row:** a row containing one 16:9, one 1:1 and two 3:4 tiles
    renders without overlap, with 16 px gaps between each adjacent pair, and
    total row width ≤ panel inner width.

---

## A2. Caption disambiguation for same-app windows

Base spec §2.1 uses the window title as the caption label. Review finding (3)
notes that multiple windows of the same application (e.g. Files) produce
identical captions, and the current "#2" suffix is neither informative nor
consistent with premium OS conventions. The caption now prioritises the
**document or location identity** over the application name.

### A2.1 Caption content rule

Let `T` be the raw window title and `A` be the application display name
(from `.desktop` Name or equivalent). Determine caption content as follows,
in priority order:

1. **If `T` contains a path separator (`/`) or ends with a known document
   extension** (`.txt`, `.md`, `.pdf`, `.png`, `.svg`, `.odt`, `.docx`,
   `.xlsx`, `.html`, `.json`, `.yaml`, `.yml`, `.toml`, `.conf`, `.log`,
   `.py`, `.js`, `.ts`, `.c`, `.cpp`, `.h`, `.rs`, `.go`, `.java`, `.sh`):
   extract the **basename** (last path component) as `D`. Display `D` as the
   primary label. Append ` · A` as secondary only if space permits (§A2.3).
2. **If `T` starts with `A` followed by a separator** (` — `, ` - `, ` · `,
   `: `, ` — `): strip `A` and the separator; display the remainder as the
   primary label. Example: `"Files — Documents"` → `"Documents"`.
3. **If `T == A`** (title equals app name exactly, e.g. a bare Terminal or
   Settings root pane): display `A` alone. No suffix, no number.
4. **If `T` differs from `A` but matches none of the above patterns:** display
   `T` as-is after stripping any trailing ` — Sankasi OS` / ` - Sankasi OS`
   (base spec §2.1). This covers cases like `"About"` in Settings.
5. **Duplicate resolution:** only if two or more visible tiles would render
   **identical** primary labels after applying rules 1–4, append ` (#N)` to
   the second and subsequent occurrences, where N is the 1-based index in
   MRU order among same-label tiles. This is a last resort; rules 1–4 should
   prevent it in normal use.

### A2.2 Examples

| Raw title                     | App name | Primary label      | Secondary  | Notes                  |
|-------------------------------|----------|--------------------| ---------- | ---------------------- |
| `Documents`                   | Files    | Documents          | Files      | Rule 2                 |
| `Downloads`                   | Files    | Downloads          | Files      | Rule 2                 |
| `/home/robin/notes/todo.md`  | Editor   | todo.md            | Editor     | Rule 1                 |
| `Terminal`                    | Terminal | Terminal           | —          | Rule 3                 |
| `About`                       | Settings | About              | Settings   | Rule 4                 |
| `Settings`                    | Settings | Settings           | —          | Rule 3                 |
| `report.pdf — Sankasi OS`     | Viewer   | report.pdf         | Viewer     | Rule 1 + strip suffix  |
| `Untitled`                    | Editor   | Untitled           | Editor     | Rule 4                 |
| `Untitled` (2nd, same app)    | Editor   | Untitled (#2)      | Editor     | Rule 5                 |

### A2.3 Truncation and line budget

The caption band is **32 px** tall. At 13 px / 18 px line-height Medium, only
**one line** fits with adequate vertical centring. Two lines at 13 px require
26 px minimum plus baseline padding, leaving insufficient clearance against
the tile bottom edge and preview boundary.

- **Single line only.** No wrapping, no two-line mode.
- **Available label width:** `W − 24 − 36 = W − 60 px` (24 px = 2 × 12 px
  horizontal inset; 36 px = 28 px icon badge + 8 px gap). At W_max = 328 px
  this is 268 px ≈ 20 em. At W_min = 208 px this is 148 px ≈ 11 em.
- **Truncation priority:** when the composed label exceeds available width:
  1. Drop the secondary app name first (keep only the primary document/location).
  2. If the primary alone still overflows, ellipsis-truncate the primary at
     the available em count.
  3. Never truncate the `(#N)` disambiguator; if it forces overflow, drop the
     secondary instead (rule 1 already takes precedence).
- **Ellipsis style:** horizontal ellipsis character `…` (U+2026), not three
  periods.

### A2.4 Typography (amends base spec §2.1)

- **Primary label:** 13 px / 18 px, Medium (500), `text_primary_on_glass`.
  Same token and size as base spec; role unchanged.
- **Secondary app name (when shown):** same size and weight, but at
  `text_secondary_on_glass` token (or `text_primary_on_glass` @ 0.60 α if
  secondary token unavailable). Separated from primary by ` · ` (middle dot
  with single spaces). This provides hierarchy within the single line without
  requiring a second line.
- **Disambiguator `(#N)`:** same style as secondary. Always at the end.

### A2.5 Acceptance criteria (additive)

12. **Same-app disambiguation:** two Files windows titled "Documents" and
    "Downloads" render captions "Documents · Files" and "Downloads · Files"
    respectively. No `#N` suffix appears.
13. **Bare-app fallback:** a Terminal window titled exactly "Terminal" renders
    caption "Terminal" with no suffix or secondary label.
14. **Truncation order:** at W_min = 208 px, a window titled
    "/home/robin/projects/sankasi-os/docs/design/very-long-document-name.md"
    in Editor renders the primary basename truncated with ellipsis, with no
    secondary app name visible.
15. **Single-line enforcement:** no caption in any tile wraps to a second line;
    sampled pixel row below the first text baseline within the 32 px band
    contains no glyph pixels.

---

## A3. Builder implementation notes

- Adaptive width (§A1) requires the switcher compositor to measure each
  window's interior aspect ratio at capture time and compute `W` before
  laying out the tile row. Cache the computed width per window handle;
  recompute only on window resize or recapture.
- Caption parsing (§A2) runs on the title string at render time. Use a pure
  function with no side effects; the same title always produces the same
  caption regardless of other open windows (except for the duplicate counter
  in rule 5, which depends on the current tile set).
- Both features are independent. Adaptive width does not affect caption
  content; caption rules do not affect tile geometry. They may be implemented
  and tested separately.
- Token references remain those in base spec §7. The addendum introduces no
  new tokens; `text_secondary_on_glass` is already defined in
  `depth-text-glass-rev1.md` §2.