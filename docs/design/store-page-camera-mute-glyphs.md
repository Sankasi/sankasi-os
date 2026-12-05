# Sankasi OS — Store App Page Scroll, Camera Mute Control & 24 px Glyphs

Owner-approved visual spec for BL3253 (Store screenshot carousel), BL3141 (Camera mute control) and the 24 × 24 line-icon additions. All values reference `look-and-feel.md`, `depth-text-glass-rev1.md` and `focus-ring-and-rulings.md`. No gloss, no highlight, no springs. `surface.elevated` is not a token and is not used.

---

## 1. Store app page scroll and screenshot carousel (BL3253)

### 1.1 Problem

The current app detail page does not scroll. Adding an 800 × 450 main screenshot with a 120 × 68 thumbnail strip would push About, Details and Permissions below the visible window on the target 1920 × 1080 logical viewport (`look-and-feel.md` §0). The page needs a scroll container, pinned header treatment, carousel placement and a full-screen viewer.

### 1.2 Scroll container

- The app detail content lives in a single vertical scroll container that fills the window from the bottom of the title bar to the window's bottom edge. Width: content area between the window's left/right padding (`space.8` = 32 px, `look-and-feel.md` §6).
- Scrollbar: overlay style, 6 px wide when hovered or scrolling, 0 px otherwise; thumb radius `sm` (6 px, `look-and-feel.md` §7); thumb colour `border` at 60 % opacity, track transparent. Matches the lightweight-desktop "no permanent chrome" rule (`look-and-feel.md` §0).
- Scroll position restores per-app when returning to a previously viewed detail page within the same session.

### 1.3 Pinned header

The following elements stay pinned to the top of the scroll container (sticky, z-index above content but below popovers):

| Element | Height | Background | Notes |
|---|---|---|---|
| App icon + name + version row | 64 px | `surface` (opaque pane token) | Icon 48 × 48, name `title2` (20/26, weight 600), version `caption` `text_muted`. Bottom edge: 1 px `divider` at 40 % opacity. |
| Action bar (Install / Open / Update button + secondary actions) | 44 px | Same as above | Buttons use `accent` fill + `accent_fg` label for primary action (`look-and-feel.md` §4). Secondary actions use `text_action` (`depth-text-glass-rev1.md` §3.1). |

Total pinned height: 108 px. Below this, content scrolls freely. The pinned header uses the opaque-pane focus ring tokens (`focus_ring_opaque_outer` / `focus_ring_opaque_inner`, `focus-ring-and-rulings.md` §2.1) when any child receives keyboard focus.

### 1.4 Screenshot carousel placement

The carousel sits immediately below the pinned header, before About/Details/Permissions.

| Property | Value | Source |
|---|---|---|
| Main image size | 800 × 450 px logical | BL3253 row |
| Main image radius | `lg` (14 px) | `look-and-feel.md` §7 |
| Main image elevation | e1 (`look-and-feel.md` §8) | Raised control / card hover lift |
| Thumbnail strip height | 68 px + 8 px top/bottom padding = 84 px total | BL3253 row + `space.2` |
| Thumbnail size | 120 × 68 px | BL3253 row |
| Thumbnail radius | `md` (10 px) | `look-and-feel.md` §7 |
| Thumbnail gap | `space.2` (8 px) | `look-and-feel.md` §6 |
| Thumbnail strip alignment | Centred horizontally under the main image; max-width matches main image width (800 px) | Visual balance |
| Selected thumbnail | 2 px `accent` border inset, no scale change | Persistent selection (`look-and-feel.md` §4) |
| Unselected thumbnail | 40 % opacity veil on hover removed; resting state is full opacity with `border` outline at 40 % | Disabled-state opacity not applied; resting is readable |
| Lazy-load placeholder | Solid `border` fill at 20 % opacity; fades out over `light.fade` (120 ms) when the real image arrives | BL3253 row, `fluid.md` Appendix B |
| Max screenshots | 8 | BL3253 row |

### 1.5 Carousel navigation

#### Arrows

- Two circular arrow buttons, 32 × 32 px, positioned vertically centred on the main image, 12 px inset from the left/right edges of the 800 px frame.
- Button background: `surface` at 80 % opacity, radius `pill` (999 px). Icon: chevron-left / chevron-right, 18 × 18, `text_primary`.
- Hover: `hover` fill (`look-and-feel.md` §4). Pressed: `selected` fill, `instant` (80 ms) crisp ease.
- Hidden when only one screenshot exists. Hidden at the respective end when at first/last slide and wrap is disabled.
- Keyboard: Left/Right arrow keys advance/retreat when the carousel has focus. Focus ring uses the 2-colour opaque-pane ring (`focus-ring-and-rulings.md` §2.1): 1 px `focus_ring_opaque_outer` + 1 px `focus_ring_opaque_inner`, radius = element radius − 1 px.

#### Thumbnail strip interaction

- Click a thumbnail → main image cross-fades (`fast` 140 ms standard ease, `look-and-feel.md` §9) to the selected screenshot.
- Horizontal overflow: if > 6 thumbnails (6 × 120 + 5 × 8 = 760 px < 800 px; 7+ exceeds), the strip becomes horizontally scrollable with the same overlay-scrollbar style as §1.2. Arrow keys also scroll the strip when it has focus.
- Keyboard focus on a thumbnail shows the 2-colour ring; Enter selects.

### 1.6 Full-screen screenshot viewer

Triggered by clicking the main image or pressing Enter when the main image has focus.

| Property | Value | Source |
|---|---|---|
| Overlay background | `surface` at 92 % opacity (near-opaque, respects reduce-transparency) | Consistent with dialog backdrop |
| Image size | Fits within viewport minus 64 px margin on all sides; maintains aspect ratio | Responsive |
| Image radius | `md` (10 px) | Matches popover/card convention |
| Close control | Top-right × button, 32 × 32 hit target, `text_primary` icon | Matches traffic-light hit-target size (`look-and-feel.md` §3.1) |
| Nav arrows | Same as §1.5 arrows, repositioned to overlay edges | Reuse |
| Entry animation | Scale 0.96 → 1.0 over `slow` (360 ms) standard ease | `look-and-feel.md` §9 window-open timing |
| Exit animation | Reverse at `instant` (80 ms) | `look-and-feel.md` §9 menu-close timing |
| Keyboard | Esc closes; Left/Right navigates; Tab cycles close → prev → next → image | Accessible (`look-and-feel.md` §11) |
| Focus ring | 2-colour glass ring (`focus_ring_outer` + `focus_ring_inner`) on overlay controls since the overlay is a glass surface | `focus-ring-and-rulings.md` §2.1 |

### 1.7 Motion budget

All carousel transitions use only `look-and-feel.md` §9 durations:

- Thumbnail selection cross-fade: `fast` (140 ms) standard ease.
- Full-screen entry: `slow` (360 ms) standard ease, scale 0.96 → 1.0.
- Full-screen exit: `instant` (80 ms).
- Placeholder fade-out: `light.fade` (120 ms) per BL3253 row.
- No springs anywhere (`look-and-feel.md` §9: "No spring animations on shell surfaces").

### 1.8 Accessibility

- All interactive elements (arrows, thumbnails, main image, close button) are keyboard-focusable with visible 2-colour focus rings.
- Status is never colour alone: selected thumbnail carries a 2 px border shape change, not just a colour shift (`look-and-feel.md` §11).
- Body text contrast ≥ 4.5:1 enforced by token audit (`look-and-feel.md` §11).
- Large-text scales reflow: the 800 px main image scales down proportionally; thumbnails wrap to a second row if needed rather than clipping.

---

## 2. Camera mute control for video recording (BL3141)

### 2.1 Constraint

BL3141 row states: "ffmpeg cannot be muted mid-run reliably, tested; mute only through AudioCaptureConfig at start." The mute control is therefore **honoured only at recording start**. This spec defines its placement, appearance and disabled-during-recording behaviour accordingly.

### 2.2 Placement

The mute toggle sits in the Camera app's recording toolbar, immediately to the left of the Record button. Spacing: `space.2` (8 px) from the Record button, `space.3` (12 px) from any adjacent control. Toolbar height matches the standard control row (`row` = 28 px, `look-and-feel.md` §6); the toggle itself is a 28 × 28 hit target with a 20 × 20 icon area.

### 2.3 Icon and states

Uses the new `mic-off` glyph from §3 (or the existing mic glyph with a diagonal slash overlay rendered as part of the same SVG). States:

| State | Icon | Fill / stroke | Tooltip | Notes |
|---|---|---|---|---|
| Audio enabled (default) | `mic` | Stroke `text_primary`, 1.5 px, round caps | "Microphone on" | Resting state when permission granted |
| Audio muted (before recording) | `mic-off` | Stroke `text_muted`, 1.5 px, round caps | "Microphone muted" | User toggled before pressing Record |
| Recording in progress (audio was enabled at start) | `mic` | Stroke `text_primary`, 40 % opacity | "Audio active — mute unavailable during recording" | Disabled; see §2.4 |
| Recording in progress (audio was muted at start) | `mic-off` | Stroke `text_muted`, 40 % opacity | "Audio muted — unmute unavailable during recording" | Disabled; see §2.4 |
| Microphone permission denied | `mic-off` | Stroke `danger` at 60 % opacity | "Microphone access denied" | Non-interactive; no toggle action |

Icon rendering follows §3 rules: 24 × 24 viewBox, 1.5 px stroke, round caps/joins, `currentColor`.

### 2.4 Behaviour during recording

- **The control is disabled for the entire duration of an active recording.** Rationale: ffmpeg's PulseAudio input cannot be hot-muted without restarting the encoder, which would create an audible glitch or desynchronisation (BL3141 row confirms this was tested).
- Disabled state: 40 % opacity, no hover fill, no focus ring, `pointer-events: none` (`look-and-feel.md` §4). The tooltip explains why.
- When recording stops, the control re-enables in whatever state it was in at recording start (the user's pre-recording choice persists across recordings within the same session).
- Toggling mid-recording attempt (e.g., via keyboard shortcut) is ignored; the shortcut shows a brief OSD toast using `material.hud` (`depth-text-glass-rev1.md` §2.1) reading "Cannot change audio during recording" for 1.5 s.

### 2.5 Motion

- State change (enabled ↔ muted before recording): icon cross-fade `instant` (80 ms) crisp ease (`look-and-feel.md` §9 press feedback timing).
- Disabled transition: opacity change `instant` (80 ms). No scale, no slide.
- Toast entry/exit: `fast` (140 ms) standard ease, matching popover open/close.

### 2.6 Accessibility

- Toggle is keyboard-focusable with 2-colour opaque-pane focus ring when enabled.
- Disabled state removes focus ring and activation target (`focus-ring-and-rulings.md` §2.2: "Keyboard-only trigger; no pointer-show"; `look-and-feel.md` §4: "Disabled: no hover/focus ring").
- Tooltip provides text alternative; icon shape distinguishes mic vs mic-off without relying on colour alone (`look-and-feel.md` §11).

---

## 3. 24 × 24 line glyphs

### 3.1 Shared rules

All glyphs in this set share:

| Property | Value | Source |
|---|---|---|
| ViewBox | `0 0 24 24` | Standard icon grid |
| Stroke width | 1.5 px | Task spec |
| Stroke linecap | `round` | Task spec |
| Stroke linejoin | `round` | Consistent with round caps |
| Fill | `none` (line icons) or `currentColor` (filled variant only) | Task spec |
| Colour | `currentColor` | Task spec; inherits `text_primary`, `text_muted`, etc. |
| Optical padding | ~2 px inset from viewBox edge | Matches existing 24 px icons |
| Style | Flat, no gloss, no highlight, no inner shadow | Design rule; `depth-text-glass-rev1.md` preamble |

### 3.2 Glyph specifications

#### `heart.svg` (outline)

- Path: symmetric heart, two cubic Bézier lobes meeting at a bottom point. Top cleft centred at (12, 7.5). Bottom point at (12, 20). Left/right extremes at x ≈ 3.5 and 20.5.
- Stroke: 1.5 px, round caps/joins, `fill="none" stroke="currentColor"`.

#### `heart-filled.svg`

- Identical path to `heart.svg` but `fill="currentColor" stroke="none"`.
- Used for "favourite" active state. Same bounding box as outline for seamless swap.

#### `crop.svg`

- Two perpendicular L-shaped corners forming a crop frame: top-left corner from (4, 8) to (4, 4) to (8, 4); bottom-right corner from (20, 16) to (20, 20) to (16, 20).
- Stroke: 1.5 px, round caps/joins, `fill="none" stroke="currentColor"`.
- Open corners convey "adjustable frame" without extra geometry.

#### `pause.svg`

- Two vertical bars: left bar x=7, right bar x=15, both y=5 to y=19, width 3 px (rendered as stroked lines at x=8.5 and x=16.5 with 1.5 px stroke, or as filled rects — implemented as stroked lines for consistency).
- Stroke: 1.5 px, round caps, `fill="none" stroke="currentColor"`.

#### `flip-horizontal.svg`

- Central vertical axis: dashed line at x=12, y=4 to y=20, dash pattern 2 2.
- Left arrow: triangle pointing left, tip at (5, 12), base from (9, 9) to (9, 15).
- Right arrow: mirrored, tip at (19, 12), base from (15, 9) to (15, 15).
- Stroke: 1.5 px, round caps/joins, `fill="none" stroke="currentColor"`. Axis dashed to distinguish from solid glyph strokes.

### 3.3 Icons sheet

`icons-sheet.svg` arranges the five glyphs in a single row at 48 × 48 cells (2× display size for review clarity), 16 px gap, centred vertically. Total sheet width: 5 × 48 + 4 × 16 = 304 px; height: 48 px. Each cell contains the 24 × 24 glyph centred. Rendered to `icons-sheet.png` at 1200 px width via `rsvg-convert -w 1200` for pixel inspection.

---

## 4. Token compliance notes

- **No `surface.elevated`:** This token does not exist in the spec. All elevated surfaces use named elevation levels (e0–e4, `look-and-feel.md` §8) and material tokens (`surface`, `popover`, `chrome`, etc.).
- **Motion:** Only `instant` (80 ms), `fast` (140 ms), `base` (220 ms) and `slow` (360 ms) from `look-and-feel.md` §9. No springs.
- **Focus rings:** 2-colour design from `focus-ring-and-rulings.md` §2. Opaque-pane variants for the Store page header and Camera toolbar; glass variants for the full-screen viewer overlay.
- **Glass materials:** If any carousel or viewer surface uses glass, parameters follow `depth-text-glass-rev1.md` §2.1. The pinned header and toolbar are opaque panes, not glass.
- **Text contrast:** All text uses theme tokens; `text_action` for secondary action labels (`depth-text-glass-rev1.md` §3.1); body text ≥ 4.5:1 (`look-and-feel.md` §11).

---

## 5. Builder checklist

| Area | Item | Spec section | Acceptance |
|---|---|---|---|
| Store/scroll | Vertical scroll container, overlay scrollbar 6 px | §1.2 | Scrollbar appears on hover/scroll only |
| Store/scroll | Pinned header 108 px (icon row + action bar) | §1.3 | Stays fixed while content scrolls |
| Store/carousel | Main image 800 × 450, radius lg, elevation e1 | §1.4 | Matches dimensions exactly |
| Store/carousel | Thumbnails 120 × 68, radius md, 8 px gap | §1.4 | Selected = 2 px accent border |
| Store/carousel | Lazy-load placeholder fades over 120 ms | §1.4 | No layout shift on load |
| Store/carousel | Arrow buttons 32 × 32, pill, hover/pressed states | §1.5 | Hidden at bounds when no wrap |
| Store/carousel | Keyboard nav: arrows, Enter, Esc | §1.5, §1.6 | All interactive elements focusable |
| Store/viewer | Full-screen overlay, scale 0.96→1.0 over 360 ms | §1.6 | Exit at 80 ms |
| Camera/mute | Toggle left of Record, 28 × 28 hit target | §2.2 | 8 px from Record button |
| Camera/mute | Three visual states + disabled + denied | §2.3 | Icons match §3 glyphs |
| Camera/mute | Disabled during recording, 40 % opacity, no focus | §2.4 | Cannot toggle mid-recording |
| Camera/mute | Toast on blocked toggle attempt | §2.4 | HUD material, 1.5 s |
| Icons | Five SVGs, 24 × 24, 1.5 px stroke, round caps, currentColor | §3.1–3.2 | Pass visual review at 1200 px |
| Icons | Sheet SVG renders to PNG at 1200 px width | §3.3 | All five glyphs legible |
| Global | No surface.elevated token used | §4 | Grep confirms zero references |
| Global | Motion uses only §9 durations, no springs | §4 | Code audit |
| Global | Focus rings use 2-colour tokens | §4 | Outer + inner present |