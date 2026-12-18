# Sankasi OS — Image Viewer & Camera Visual Spec

Dark theme (Obsidian Black). All values are logical pixels at scale 2 unless noted.
Every value cites its source section. No gloss, no glare; depth from shadows and blur only
(`depth-text-glass-rev1.md` preamble).

---

## Part 1 — Image Viewer (BL2879)

### 1.1 Window chrome

| Property | Value | Source |
|---|---|---|
| Title bar height | 28 px | `look-and-feel.md` §3 |
| Title bar background | `title_bar` token, SSD frost: blur 32 px, sat 0.65, tint α 0.72, noise α 0.010 luminance-only | `depth-text-glass-rev1.md` §2.1 (Window title bar row); `look-and-feel.md` §3 |
| Traffic-light controls | 12 px diameter, 8 px gap (20 px c-to-c), 20 px hit inset; close `#FF5F57`, minimise `#FEBC2E`, maximise `#28C840` (BL9984 macOS set); icons 8 px white 90 % on hover/focus | `look-and-feel.md` §3.1 |
| Active window border | 1 px `border` outline | `look-and-feel.md` §3.3 |
| Active elevation | e4: (1/2/0.22, 4/8/0.16, 16/32/0.30, 40/80/0.32) | `look-and-feel.md` §8 |
| Corner radius | `lg` = 14 px, squircle smoothing 0.6 | `look-and-feel.md` §7 |
| App identity | Shown in top bar centre as `Image Viewer — Sankasi OS` (headline 13/20 weight 600, `text_primary`); **no** app name in window title bar | `look-and-feel.md` §1.2, §3.2, WN1 |

### 1.2 Dark image canvas

| Property | Value | Source |
|---|---|---|
| Canvas fill | `surface` token (`#1A1D23` dark) | `look-and-feel.md` §0 (theme reference); `depth-text-glass-rev1.md` §3.1 surface |
| Content area | Window interior minus 28 px title bar; no additional padding — image fills to edges | Derived from §3 (SSD) |
| Letterboxing | When image aspect ≠ canvas aspect, centre the image with `surface` bands on two sides; no vignette, no gradient | Flat aesthetic per owner rule |

### 1.3 Zoom-from-thumbnail open animation (BL2879)

| Property | Value | Source |
|---|---|---|
| Duration | 200 ms ±30 ms | `rows.txt` BL2879 |
| Easing | Standard cubic-bezier(0.2, 0.8, 0.2, 1) | `look-and-feel.md` §9 |
| Origin | Bounding rect of the source thumbnail in the library grid | `rows.txt` BL2879 |
| Transform | Scale from thumbnail size → final canvas size; opacity 0 → 1 over same duration | Motion token family `look-and-feel.md` §9 (between fast 140 ms and base 220 ms; 200 ms is row-mandated) |
| Reduced motion | Instant placement at final position, no scale or fade | `look-and-feel.md` §9 |

### 1.4 Navigation arrows (hover reveal)

| Property | Value | Source |
|---|---|---|
| Arrow glyph size | 48 × 48 px | `rows.txt` BL2879 |
| Hit target | 48 × 48 px (≥ 28 × 28 pointer minimum) | `look-and-feel.md` §6 |
| Position | Vertically centred in canvas; left arrow 16 px from left canvas edge, right arrow 16 px from right canvas edge | `space.4` = 16 px (`look-and-feel.md` §6) |
| Resting state | Opacity 0; pointer-events none | Hover-reveal pattern per `look-and-feel.md` §4 |
| Hover/focus state | Opacity 1; `hover` token fill behind glyph, radius `md` = 10 px | `look-and-feel.md` §4, §7 |
| Pressed state | `selected` token fill, instant 80 ms | `look-and-feel.md` §4 |
| Glyph colour | `text_primary` (`#F1F3F4` dark) | `look-and-feel.md` §5 |
| Keyboard focus ring | 2-colour: 1 px `focus_ring_outer` `#FFFFFF` + 1 px `focus_ring_inner` `#0A1828`, radius = element radius − 1 px (min 2 px) | `focus-ring-and-rulings.md` §2.1–2.2 |
| Transition | 140 ms standard ease opacity | `look-and-feel.md` §4, §9 (fast) |

### 1.5 Info button and info panel

#### 1.5.1 Info button (ⓘ)

| Property | Value | Source |
|---|---|---|
| Position | Top-right of canvas area, 16 px from right edge, 16 px below title bar bottom | `space.4` = 16 px |
| Size | 28 × 28 px hit target, 18 × 18 glyph | `look-and-feel.md` §1.3 (status button convention) |
| Glyph colour | `text_secondary` resting; `text_primary` on hover | `look-and-feel.md` §4 |
| Toggle state | When panel open, button uses `selected` fill | `look-and-feel.md` §4 (persistent selection) |

#### 1.5.2 Info panel

| Property | Value | Source |
|---|---|---|
| Width | 240 px | `rows.txt` BL2879 |
| Height | Full canvas height (window height − 28 px title bar) | Derived |
| Background | `surface` token (`#1A1D23`) — opaque pane, not glass (info panel is a data surface, not a floating overlay) | `look-and-feel.md` §0; `depth-text-glass-rev1.md` §3.1 |
| Left edge | 1 px `divider` at 40 % opacity separating panel from canvas | `look-and-feel.md` §1 (hairline convention) |
| Padding | 16 px horizontal, 16 px vertical top | `space.4` = 16 px |
| Slide animation | 220 ms standard ease translateX (+240 → 0) on open; reverse on close | `look-and-feel.md` §9 (base) |
| Row layout | Vertical stack, 12 px vertical gap between rows | `section_gap` = 12 px (`look-and-feel.md` §6) |

#### 1.5.3 Info panel rows

Six rows in fixed order: Name, Size, Dimensions, Date, Camera, Location.

| Element | Style | Token / Source |
|---|---|---|
| Label | `caption` 12 px / 16 px line, weight 400, `text_muted` | `look-and-feel.md` §5 |
| Value | `body` 13 px / 18 px line, weight 400, `text_primary` | `look-and-feel.md` §5 |
| Value (mono fields: dimensions, file size) | `mono` 12 px / 18 px line, weight 400, `text_primary` | `look-and-feel.md` §5 (paths, hashes, IDs — numeric data uses mono for alignment) |
| Missing value | Em dash `—` in `text_muted` | Accessibility: never blank |
| Row height | Auto (label + value stacked vertically, 4 px internal gap) | `space.1` = 4 px tight gap |

### 1.6 Zoom controls

| Property | Value | Source |
|---|---|---|
| Position | Bottom-right of canvas, 16 px from right edge, 16 px from bottom edge | `space.4` |
| Layout | Horizontal row: [−] [percentage label] [+] [Fit] [1:1], 4 px gap between elements | `space.1` = 4 px tight inner gap |
| Button size | 28 × 28 px hit target each | `look-and-feel.md` §6 (pointer target min) |
| Button style | Ghost: `border` stroke, `text_action` label (`#5A9FD4` dark ≥ 4.5:1 on surface) | `depth-text-glass-rev1.md` §3.1, §3.3 |
| Percentage label | `mono` 12 px / 18 px, `text_primary`, tabular-nums, min-width 48 px centred | `look-and-feel.md` §5; §0 (tabular lining figures) |
| Hover | `hover` fill behind button, radius `sm` = 6 px | `look-and-feel.md` §4, §7 |
| Pressed | `selected` fill, instant 80 ms | `look-and-feel.md` §4 |
| Focus ring | 2-colour per `focus-ring-and-rulings.md` §2 | Keyboard only |
| Disabled (e.g., 1:1 when already 100 %) | 40 % opacity, no hover/focus | `look-and-feel.md` §4 |

### 1.7 Empty state

| Property | Value | Source |
|---|---|---|
| Illustration | 120 × 120 px centred line icon in `text_muted`, 2 px stroke | Consistent with Photos empty state (`rows.txt` BL2878 illustration convention) |
| Heading | `title3` 18 px / 24 px weight 650, `text_secondary`, "No image open" | `look-and-feel.md` §5 |
| Action | Ghost button "Open file…" using `text_action` label, 28 px height, `md` radius | `depth-text-glass-rev1.md` §3.3 |
| Vertical centring | Group centred in canvas area | — |

### 1.8 Loading state

| Property | Value | Source |
|---|---|---|
| Spinner | 24 × 24 px, 2 px stroke, `accent` colour, rotating at 1 rev/s | System spinner convention; accent for active progress |
| Label | `caption` 12 px `text_muted` below spinner, "Loading…" | `look-and-feel.md` §5 |
| Position | Centred in canvas | — |

### 1.9 Unsupported-format error state

| Property | Value | Source |
|---|---|---|
| Icon | 48 × 48 px warning triangle, `danger` colour | Status-never-colour-alone rule: icon + label (`look-and-feel.md` §11) |
| Heading | `title3` 18 px / 24 px weight 650, `text_primary`, "Format not supported" | `look-and-feel.md` §5 |
| Body | `body` 13 px / 18 px, `text_secondary`, names the format and suggests conversion | `look-and-feel.md` §5 |
| Action | Ghost button "Choose another file" with `text_action` label | `depth-text-glass-rev1.md` §3.3 |

---

## Part 2 — Camera (BL2869, BL2870, BL2872)

### 2.1 Window chrome

Identical to Image Viewer §1.1 except:
- Top bar centre: `Camera — Sankasi OS`
- Default window size: 800 × 600 px logical (4:3 preview-friendly)

### 2.2 Live preview area and letterboxing

| Property | Value | Source |
|---|---|---|
| Preview area | Full window interior below title bar (height = window − 28 px) | Derived from §3 SSD |
| Background | `surface` token (`#1A1D23`) | Same as viewer canvas |
| Letterboxing | When sensor aspect ≠ window aspect, centre the live feed with `surface` bands; no crop, no stretch | Flat aesthetic; preserves true framing |
| Mirror toggle effect | Front camera: CSS `scaleX(-1)` on preview element when mirror on; rear camera: always unflipped | `rows.txt` BL2872 |

### 2.3 Shutter button

| Property | Value | Source |
|---|---|---|
| Size | 64 × 64 px | `rows.txt` BL2869 |
| Position | Horizontally centred, 24 px from bottom edge of preview area | `space.6` = 24 px section separation |
| Idle state | `accent` fill (`#3569BD`), white inner circle 52 px diameter (6 px ring), radius `pill` | `look-and-feel.md` §4 (primary action); §7 pill |
| Pressed state | Scale 0.92 over 200 ms standard ease; fill shifts to `accent_press` | `rows.txt` BL2869 (200 ms press animation); `look-and-feel.md` §4 |
| Recording state | Hidden; replaced by stop button (§2.6) | `rows.txt` BL2870 |
| Focus ring | 2-colour: outer `#FFFFFF` + inner `#0A1828`, radius = pill − 1 px | `focus-ring-and-rulings.md` §2 |
| Capture sound | Enabled by default; toggleable in settings (not a visual property) | `rows.txt` BL2869 |

### 2.4 Photo / Video segmented control

| Property | Value | Source |
|---|---|---|
| Position | Directly above shutter button, centred, 12 px gap | `section_gap` = 12 px |
| Segment size | Each segment 72 × 32 px; total 144 × 32 px | Fits within shutter column; 32 px = `row_compact` + padding |
| Track | `border` token stroke, radius `pill`, 1 px | `look-and-feel.md` §7 pill |
| Active segment | `selected` fill, `text_primary` label, `headline` 13 px weight 600 | `look-and-feel.md` §4, §5 |
| Inactive segment | Transparent fill, `text_secondary` label | `look-and-feel.md` §4 |
| Transition | 140 ms standard ease fill slide | `look-and-feel.md` §9 (fast) |
| Labels | "Photo" / "Video" | `rows.txt` BL2870 |

### 2.5 Recording indicator

| Property | Value | Source |
|---|---|---|
| Red dot | 12 px diameter, `danger` colour, pulsing at 1 Hz (opacity 1.0 ↔ 0.4) | `rows.txt` BL2870 |
| Elapsed time | `mono` 12 px / 18 px, `text_primary`, tabular-nums, format `MM:SS` | `look-and-feel.md` §5 mono; §0 tabular-nums |
| Position | Top-left of preview area, 16 px from left, 16 px from top | `space.4` |
| Layout | Dot + 8 px gap + time label, vertically centred | `space.2` = 8 px small gap |
| Visibility | Only during active recording | `rows.txt` BL2870 |

### 2.6 Stop button (replaces shutter during recording)

| Property | Value | Source |
|---|---|---|
| Size | 64 × 64 px (same footprint as shutter) | `rows.txt` BL2870 |
| Position | Same as shutter (centred, 24 px from bottom) | Consistency |
| Appearance | `danger` fill, white square icon 24 × 24 px centred, radius `pill` | Distinct from shutter; danger signals destructive/stop action |
| Hover | Brighten 20 % in linear-light sRGB | Same formula as traffic lights `look-and-feel.md` §3.1 |
| Pressed | Darken 8 %, instant 80 ms | `look-and-feel.md` §4 |

### 2.7 Last-capture review thumbnail

| Property | Value | Source |
|---|---|---|
| Size | 80 × 80 px | `rows.txt` BL2869 |
| Position | Bottom-left corner of preview area, 16 px from left, 16 px from bottom | `space.4` |
| Border | 2 px `border` token, radius `md` = 10 px | `look-and-feel.md` §7 |
| Entrance animation | Slide in from left (translateX −80 → 0) over 220 ms standard ease; auto-dismiss after 3 s | `look-and-feel.md` §9 (base); `rows.txt` BL2869 |
| Tap/click action | Opens Image Viewer to that capture | `rows.txt` BL2869 |
| Shadow | e1 (1/1/0.12, 2/6/0.08) for subtle lift off canvas | `look-and-feel.md` §8 |

### 2.8 Mirror toggle (BL2872)

| Property | Value | Source |
|---|---|---|
| Icon | Mirror icon 24 × 24 px | `rows.txt` BL2872 |
| Hit target | 28 × 28 px | `look-and-feel.md` §6 |
| Position | Top-right of preview area, 16 px from right, 16 px from top | `space.4` |
| Active state | `selected` fill, `text_primary` icon | `look-and-feel.md` §4 |
| Inactive state | Transparent fill, `text_secondary` icon | `look-and-feel.md` §4 |
| Scope | Front camera only; rear camera ignores toggle | `rows.txt` BL2872 |
| Persistence | Per-session only | `rows.txt` BL2872 |

### 2.9 Permission-denied state

| Property | Value | Source |
|---|---|---|
| Icon | 48 × 48 px camera-with-slash, `text_muted` | Status icon convention |
| Heading | `title3` 18 px / 24 px weight 650, `text_primary`, "Camera access denied" | `look-and-feel.md` §5 |
| Body | `body` 13 px / 18 px, `text_secondary`, "Grant camera permission in Settings to use Camera." | `look-and-feel.md` §5 |
| Action | Filled button "Open Settings" with `accent` fill + `accent_fg` label (primary, prominent) | `look-and-feel.md` §4 (primary action) |
| Secondary action | Outlined neutral button "Check Again" (`Kind::Secondary`), stacked 8 px below Open Settings — re-asks the permission broker and reopens the camera so a grant in Settings goes live without restarting (BL9753) | `look-and-feel.md` §4 (secondary action) |
| Layout | Centred vertically and horizontally in preview area; both actions are 36 px buttons inside the frosted recovery card (BL9721) | — |

### 2.10 No-camera state

| Property | Value | Source |
|---|---|---|
| Icon | 48 × 48 px camera-outline, `text_muted` | Distinct from permission-denied |
| Heading | `title3` 18 px / 24 px weight 650, `text_primary`, "No camera detected" | `look-and-feel.md` §5 |
| Body | `body` 13 px / 18 px, `text_secondary`, "Connect an external camera or check device drivers." | `look-and-feel.md` §5 |
| Action | None (informational only) | No actionable fix from within app |
| Layout | Centred vertically and horizontally in preview area | — |

---

## Token summary (dark theme, Obsidian Black)

| Token | Value | Used by |
|---|---|---|
| `surface` | `#1A1D23` | Canvas, info panel bg |
| `title_bar` | Theme token | Window chrome |
| `text_primary` | `#F1F3F4` | Values, glyphs, labels |
| `text_secondary` | Theme token | Secondary text, inactive segments |
| `text_muted` | Theme token | Labels, missing values, disabled |
| `text_action` | `#5A9FD4` | Ghost button labels (≥ 4.5:1 on surface) |
| `accent` | `#3569BD` | Shutter idle, filled buttons, spinner |
| `accent_press` | Darkened 8 % | Shutter pressed |
| `accent_fg` | White | Filled button labels |
| `border` | Theme token | Panel divider, segment track, thumbnail border |
| `divider` | Theme token @ 40 % | Info panel left edge |
| `hover` | Theme token | Hover fills |
| `selected` | Theme token | Active segment, toggle active, info button open |
| `danger` | Theme token | Recording dot, stop button, warning icon |
| `focus_ring_outer` | `#FFFFFF` | Keyboard focus outer stroke |
| `focus_ring_inner` | `#0A1828` | Keyboard focus inner stroke |
| Radius `sm` | 6 px | Hover pills, scrollbar |
| Radius `md` | 10 px | Buttons, controls, thumbnail |
| Radius `lg` | 14 px | Window corners |
| Radius `pill` | 999 px | Shutter, stop, segmented track |
| Elevation e1 | 1/1/0.12, 2/6/0.08 | Review thumbnail |
| Elevation e4 | 1/2/0.22, 4/8/0.16, 16/32/0.30, 40/80/0.32 | Active window |
| Motion fast | 140 ms standard | Hover, segment slide, arrow reveal |
| Motion base | 220 ms standard | Info panel slide, thumbnail entrance |
| Motion custom | 200 ms standard | Shutter press, zoom-from-thumbnail (row-mandated) |