# Monitor Arrangement Tile — Visual Spec

Design request: replace the plain outlined box in Settings → Display → MONITOR ARRANGEMENT with a monitor-shaped tile that reads as a physical display while staying inside the Sankasi OS flat/glass contract. All values below are exact; builders must not interpolate. Colours are token references from `sankasi-themes.json`; never use literal hex in UI code.

## 1. Geometry and sizing

- **Sizing basis:** resolution, not physical size. Physical DPI varies per panel and is unreliable without EDID; resolution is always known and matches the arrangement canvas's coordinate space. Tiles are scaled proportionally to their native resolution after applying rotation.
- **Canvas fit:** the arrangement canvas is padded by `space.4` (16 px) on all sides (`look-and-feel.md` §6). The set of tiles is uniformly scaled so the bounding box of all monitors (including bezels and stands) fits within `(canvas_width − 32, canvas_height − 32)` while preserving relative resolution ratios. Minimum tile width: 96 px logical. Maximum tile width: 320 px logical.
- **Aspect ratio:** each tile's screen area uses the monitor's true aspect ratio derived from its current mode: `width / height` when rotation is 0° or 180°, `height / width` when 90° or 270°. The bezel and stand sit outside this rect.
- **Bezel:** 3 px uniform border around the screen area. Radius `sm` (6 px) on outer corners, concentric inner radius 3 px (`look-and-feel.md` §7). Colour token `border` at 100 % opacity. No highlight, no gradient, no inner shadow.
- **Stand:** a flat trapezoidal neck + base drawn below the bezel, centred horizontally. Neck: 12 px wide × 6 px tall. Base: 32 px wide × 4 px tall, radius `xs` (4 px). Fill token `text_muted` at 40 % opacity. When the monitor's reported connector type is "built-in" (laptop panel), omit the stand entirely and bottom-align the bezel to the tile's baseline. Stand-less tiles reserve the same vertical space so baselines align across mixed sets.
- **Single-monitor layout:** when only one monitor is present, centre it in the canvas and hide drag affordances (no hover lift, no snap guides). The tile remains interactive for selection and Identify.

## 2. Screen content

- **Wallpaper thumbnail:** fill the screen rect with a scaled crop of that monitor's current wallpaper, preserving aspect ratio and cropping from centre. Rendering: bilinear downscale, no sharpening, no vignette. The thumbnail updates when the wallpaper changes or when the monitor's resolution/rotation changes.
- **Fallback:** when no wallpaper is set (or the thumbnail fails to load), fill the screen rect with token `surface` at 100 % overlaid with token `text_muted` at 12 % opacity. This produces a dimmed neutral field that still reads as a screen rather than an empty box.
- **No gloss, glare or specular highlight** on the screen surface. Depth comes from the bezel boundary and the elevation shadow only (`depth-text-glass-rev1.md` preamble).

## 3. Number badge

- **Position:** inset 6 px from the screen's top-left corner (inside the bezel), anchored to the screen rect's inner edge.
- **Size:** 20 × 20 px circle (`radius.pill`).
- **Fill:** token `accent` at 90 % opacity. Provides ≥ 4.5:1 contrast for the white label against both dark and light wallpapers when combined with the backdrop-dimming thumbnail.
- **Label:** monitor index (1, 2, …) in `caption` (12 px / 16 px line-height), weight 600, token `accent_fg`. Tabular lining figures (`font-variant-numeric: tabular-nums`, `look-and-feel.md` §0).
- **Z-order:** badge paints above the wallpaper thumbnail but below the focus ring and the primary strip.

## 4. Primary indication

Decision: **menu-bar strip** across the top of the screen, matching macOS's spatial metaphor and reinforcing that this monitor carries the active menu bar. A star icon competes with the number badge for the same corner; a "Primary" caption duplicates information already in the name line. The strip is unambiguous at small sizes and survives rotation.

- **Geometry:** full-width rect inside the screen area, flush to the top inner edge of the bezel. Height 4 px. Bottom edge is sharp (no radius); top edge coincides with the screen's inner top edge.
- **Colour:** token `accent` at 100 % opacity.
- **Non-primary monitors:** no strip. The absence is the negative signal.
- **Interaction with badge:** the badge sits *below* the strip, still inset 6 px from the top of the strip (i.e., badge top = strip bottom + 6 px). This prevents overlap and keeps the badge readable.

## 5. Caption below the tile

Centred horizontally under the stand (or under the bezel baseline for stand-less tiles). Two lines, tight vertical spacing:

| Line | Role | Size | Token | Content |
|---|---|---|---|---|
| Name | `caption` | 12 px / 16 px lh, weight 500 | `text_primary` | Connector name (e.g., "DP-1", "eDP-1"). Truncates with ellipsis at tile width − 16 px. |
| Resolution | `caption` | 12 px / 16 px lh, weight 400 | `text_muted` | `W×H` in tabular lining figures. When rotated, shows the *effective* (post-rotation) dimensions. |

Vertical gap between caption lines: 2 px. Gap from stand base (or bezel bottom) to first caption line: 6 px.

## 6. States

All state visuals use tokens and motion values from `look-and-feel.md` §4 and §9. No state introduces gloss, glow or specular highlights.

### 6.1 Idle
Elevation e0 (flat on canvas). Bezel `border` at 100 %. Screen thumbnail at 100 % opacity.

### 6.2 Hover (pointer only, not keyboard)
- Elevation lifts to e1 (`look-and-feel.md` §8): shadow layers `1/1/0.12, 2/6/0.08`.
- Bezel stroke transitions to `text_secondary` over `motion.duration.fast` (140 ms, standard ease).
- Thumbnail brightens by +4 % luminance in linear light (subtle life signal without glare).
- Cursor: default pointer. Drag does not begin on hover.

### 6.3 Selected (keyboard focus or click-to-select)
Uses the 2-colour focus ring from `focus-ring-and-rulings.md` §2, **not** a thick blue box:

- Outer stroke: 1 px `focus_ring_outer` (dark `#FFFFFF`, light `#000000`).
- Inner stroke: 1 px `focus_ring_inner` (dark `#0A1828`, light `#F0F4FA`).
- Ring radius: element outer radius − 1 px = `sm − 1 = 5 px` (min 2 px satisfied).
- Ring is inset flush to the bezel's outer boundary. Appears instantly on keyboard nav; persists until blur or next pointer event (`focus-ring-and-rulings.md` §2.2).
- On pointer-click selection (not keyboard), the ring does **not** appear; instead the bezel takes `text_primary` and the caption name takes `accent` to indicate selection without violating the keyboard-only ring rule.

### 6.4 Dragging
Begins on pointer-down + 4 px movement threshold. While dragging:

- Tile lifts to elevation e2 (`look-and-feel.md` §8): shadow layers `1/2/0.36, 6/14/0.26` (dark; light uses `0.22, 0.18` per `depth-text-glass-rev1.md` §1.1 note on e2).
- Tile opacity drops to 80 % (`look-and-feel.md` §4 drag source).
- Snap guides appear: 1 px dashed lines in `accent` at 50 % opacity, extending horizontally and vertically from each tile edge to the canvas bounds. Guides vanish on drop.
- Drop target highlighting: when the dragged tile's edge comes within 8 px of another tile's edge, that edge lights up as a 2 px solid `accent` line for the duration of proximity.
- Motion: position follows pointer with no spring (lightweight desktop excludes springs, `look-and-feel.md` §9). Release animates settle-to-grid over `motion.duration.fast` (140 ms, standard ease).

### 6.5 Identify flash
Triggered by the Identify button or shortcut. Per-monitor effect:

- Screen thumbnail cross-fades to `accent` at 30 % opacity over `motion.duration.instant` (80 ms), holds for 400 ms, then cross-fades back over `motion.duration.fast` (140 ms). Total duration ≈ 620 ms.
- Bezel pulses once: `border` → `accent` → `border`, same timing as the screen flash.
- No sound, no scale pulse, no strobe. Respects `prefers-reduced-motion`: when set, the flash is replaced by a single 200 ms `accent` border tint with no screen overlay.

## 7. Accessibility

- Number badge label maintains ≥ 4.5:1 contrast against `accent` fill (white on `#3569BD` = 4.56:1).
- Focus ring meets ≥ 3:1 against both the bezel surface and adjacent text per `focus-ring-and-rulings.md` §2.3 tables.
- Primary indication is never colour alone: the menu-bar strip is a distinct shape (full-width rect) absent on non-primary monitors. Screen readers announce "Monitor 1, primary, 1920 by 1080, DP-1".
- All interactive states are reachable by keyboard: Tab cycles tiles, Space/Enter selects, arrow keys nudge position when in edit mode, Escape cancels drag.

## 8. Token summary

| Element | Token | Source |
|---|---|---|
| Bezel stroke | `border` | `look-and-feel.md` §3 |
| Stand fill | `text_muted` @ 40 % | `look-and-feel.md` §5 |
| Badge fill | `accent` @ 90 % | `look-and-feel.md` §4 |
| Badge label | `accent_fg` | `look-and-feel.md` §4 |
| Primary strip | `accent` | `look-and-feel.md` §4 |
| Caption name | `text_primary` | `look-and-feel.md` §5 |
| Caption resolution | `text_muted` | `look-and-feel.md` §5 |
| Fallback screen | `surface` + `text_muted` @ 12 % | `look-and-feel.md` §5 |
| Hover bezel | `text_secondary` | `look-and-feel.md` §4 |
| Selected bezel (pointer) | `text_primary` | `look-and-feel.md` §4 |
| Focus ring outer | `focus_ring_outer` | `focus-ring-and-rulings.md` §2.1 |
| Focus ring inner | `focus_ring_inner` | `focus-ring-and-rulings.md` §2.1 |
| Drag shadow | e2 | `look-and-feel.md` §8 |
| Hover shadow | e1 | `look-and-feel.md` §8 |
| Snap guide | `accent` @ 50 % | derived from `look-and-feel.md` §4 |
| Radii: bezel outer | `sm` (6 px) | `look-and-feel.md` §7 |
| Radii: stand base | `xs` (4 px) | `look-and-feel.md` §7 |
| Radii: badge | `pill` | `look-and-feel.md` §7 |
| Motion durations | instant 80 ms, fast 140 ms | `look-and-feel.md` §9 |
| Motion easing | standard cubic-bezier(0.2, 0.8, 0.2, 1) | `look-and-feel.md` §9 |

## 9. What this replaces

The current plain outlined box with "1 / Primary / 1920×1080" text and a star glyph (`20-settings-display.png`) is fully superseded. The star is removed (replaced by the menu-bar strip). The inline text label is removed (replaced by the structured caption below the tile). The outlined-box silhouette is replaced by the bezel+screen+stand form. No backward-compatible fallback rendering is needed; the old tile is deleted.