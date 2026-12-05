<!-- From the design team's design review design-photos2 (29 Nov 2026), copied here by A3 on the coordinator's instruction. Icons: design/photos-icons/. -->

# Sankasi OS — Photos Addendum Spec (Edit, Slideshow, Gaps, Icons)

Dark theme (Obsidian Black). All values are logical pixels at scale 2. Every value cites its source section. No gloss, no glare; depth from shadows and blur only (`depth-text-glass-rev1.md` preamble). Motion uses only `look-and-feel.md` §9 durations (80/140/220/360 ms, standard cubic-bezier(0.2, 0.8, 0.2, 1), Reduce Motion = 0 ms); no springs. `surface.elevated` is NOT a token; use elevation level names (e1, e2, e3, e4) with their layer values.

---

## 1. Edit Mode (BL2880)

The edit mode is a full-window overlay inside the Image Viewer (or Photos viewer pane), not a separate window. It replaces the viewer content area while active.

### 1.1 Toolbar

| Property | Value | Source |
|---|---|---|
| Position | Top of viewer content area, below title bar | Derived from viewer layout |
| Height | 48 px | Consistent with toolbar row convention |
| Background | `surface` token (`#1A1D23`) — opaque pane | `depth-text-glass-rev1.md` §3.1 |
| Bottom edge | 1 px `divider` at 40 % opacity | `look-and-feel.md` §1 hairline convention |
| Tool buttons | 36 × 36 px hit target, radius `md` = 10 px, 4 px gap between buttons | `look-and-feel.md` §6 row height, §7, §6 space.1 |
| Tool button style | Ghost: transparent fill, `text_secondary` icon resting | `look-and-feel.md` §4 |
| Tool button hover | `hover` fill, `text_primary` icon, 140 ms standard ease | `look-and-feel.md` §4, §9 (fast) |
| Tool button active | `selected` fill, `accent` icon, instant 80 ms | `look-and-feel.md` §4, §9 (instant) |
| Tool button focus ring | 2-colour: 1 px `focus_ring_outer` `#FFFFFF` + 1 px `focus_ring_inner` `#0A1828`, radius = element radius − 1 px (min 2 px) | `focus-ring-and-rulings.md` §2.1–2.2 |
| Tools (left-to-right) | Crop, Rotate, Flip-H, Flip-V, Adjustments | BL2880 |
| Right cluster | Revert (ghost, `text_action` label), Cancel (ghost, `text_action` label), Apply (filled, `accent` fill + `accent_fg` label) | BL2880; `look-and-feel.md` §4; `depth-text-glass-rev1.md` §3.1 |
| Apply button size | 32 px height, `md` radius, min-width 80 px | `look-and-feel.md` §4 primary action |
| Revert disabled state | 40 % opacity, no hover, pointer-events none when no edits pending | `look-and-feel.md` §4 disabled |

### 1.2 Crop Overlay

| Property | Value | Source |
|---|---|---|
| Overlay background | Semi-transparent `surface` at 60 % opacity over non-selected region | Darkens uncropped area |
| Crop border | 2 px `accent` stroke, radius 0 (sharp rectangle) | `look-and-feel.md` §4 primary action colour |
| Rule-of-thirds guides | 1 px `text_muted` at 50 % opacity, two horizontal + two vertical lines dividing crop rect into 3×3 grid | BL2880 design decision |
| Corner handles | 12 × 12 px square, `accent` fill, positioned at each corner of crop rect, 6 px outside the border | Touch-friendly handle size |
| Edge midpoint handles | 8 × 12 px rectangle, `accent` fill, centred on each edge midpoint | Edge resize affordance |
| Handle hover | Scale 1.2 over 140 ms standard ease | `look-and-feel.md` §9 (fast) |
| Preset ratio buttons | Row below toolbar: Free, 1:1, 4:3, 16:9; each is a ghost button 32 px height, `md` radius, `body` 13 px label | BL2880; `look-and-feel.md` §5, §7 |
| Active preset | `selected` fill, `text_primary` label | `look-and-feel.md` §4 persistent selection |
| Crop drag feedback | Crop rect updates in real-time; no animation lag | Direct manipulation |
| Minimum crop size | 64 × 64 px logical | Prevents degenerate crops |

### 1.3 Rotate and Flip

| Property | Value | Source |
|---|---|---|
| Rotate increments | 90° CW and CCW buttons in toolbar; each click rotates instantly (80 ms) | BL2880; `look-and-feel.md` §9 (instant) |
| Free rotation slider | Appears when Rotate tool is active; range −45° to +45°, 1° snap, 200 px wide track, pill thumb 16 × 16 px | BL2880; `look-and-feel.md` §2.4 slider convention |
| Slider track | `border` unfilled, `accent` filled portion, height 4 px, radius `pill` | `look-and-feel.md` §7 pill |
| Rotation preview | Image rotates in real-time during slider drag; canvas expands to fit rotated bounds without clipping | Direct manipulation |
| Flip-H / Flip-V | Instant mirror transform (80 ms); toggle state shown by active tool button | BL2880; `look-and-feel.md` §9 (instant) |

### 1.4 Adjustments Panel

| Property | Value | Source |
|---|---|---|
| Panel position | Right side of viewer content area, 240 px wide | Consistent with viewer info panel width (`photos-weather-maps.md` §1.7) |
| Panel background | `surface` token (`#1A1D23`) — opaque pane | `depth-text-glass-rev1.md` §3.1 |
| Left edge | 1 px `divider` at 40 % opacity | `look-and-feel.md` §1 |
| Slide-in animation | 220 ms standard ease (base) from right | `look-and-feel.md` §9 (base) |
| Adjustment sliders | Vertical list: Exposure, Contrast, Highlights, Shadows, Saturation, Warmth; each row 48 px tall | Standard adjustment set |
| Slider label | `caption` 12 px / 16 px `text_secondary`, left-aligned | `look-and-feel.md` §5 |
| Slider value | `caption` 12 px / 16 px `text_primary`, right-aligned, tabular-nums | `look-and-feel.md` §5, §1 tabular-nums |
| Slider track | 200 px wide, 4 px height, `border` unfilled, `accent` filled, radius `pill`, thumb 16 × 16 px | `look-and-feel.md` §2.4, §7 |
| Histogram | 200 × 64 px, positioned above adjustment sliders, `border` stroke outline | BL2880 |
| Histogram bars | Luminance distribution, 64 bins, `text_secondary` fill at 60 % opacity | Standard luminance histogram |
| Histogram clip indicators | Red (`danger`) triangle 6 px at left/right edge when shadows/highlights clipped | Visual warning |

### 1.5 Edited Badge

| Property | Value | Source |
|---|---|---|
| Position | Top-right corner of thumbnail in library grid, 4 px inset from corner | Consistent with selection badge placement |
| Size | 16 × 16 px | Small indicator |
| Shape | Circle, radius 8 px | `look-and-feel.md` §7 derived |
| Fill | `accent` token | `look-and-feel.md` §4 primary action |
| Icon | Pencil glyph 10 px, `accent_fg` white | Indicates edited state |
| Visibility | Present only when sidecar JSON exists for the image | BL2880 non-destructive edit |

### 1.6 Non-Destructive Edit Storage

| Property | Value | Source |
|---|---|---|
| Sidecar format | JSON, stored beside original as `<filename>.edit.json` | BL2880 |
| Apply behaviour | Writes edited output to new file preserving original; sidecar retained for re-edit | BL2880 |
| Undo stack | 20 levels deep; Ctrl+Z / Ctrl+Shift+Z within edit session | BL2880 |
| Revert | Discards all pending edits, restores original view; instant 80 ms | BL2880; `look-and-feel.md` §9 (instant) |

---

## 2. Slideshow (BL2881)

The slideshow runs full-screen within the Photos window content area (not system fullscreen). It overlays the grid and sidebar.

### 2.1 Start Control

| Property | Value | Source |
|---|---|---|
| Trigger location | Toolbar play button (▶ icon 18 px) in album detail or library view | BL2881 |
| Button style | Ghost: 36 × 36 px hit target, `md` radius, `text_secondary` icon | `look-and-feel.md` §4, §7 |
| Hover | `hover` fill, `text_primary` icon, 140 ms standard ease | `look-and-feel.md` §4, §9 (fast) |
| Context start | If selection exists, slideshow starts from selection; otherwise entire album/library | BL2881 |

### 2.2 Interval Picker

| Property | Value | Source |
|---|---|---|
| Control type | Segmented control in slideshow on-screen controls | BL2881 |
| Options | 3 s, 5 s, 10 s, 30 s | BL2881 |
| Height | 32 px | `look-and-feel.md` §2.4 segmented control convention |
| Radius | `pill` = 999 px | `look-and-feel.md` §7 |
| Selected segment | `accent` fill, `accent_fg` text | `look-and-feel.md` §4 |
| Unselected segment | Transparent fill, `text_secondary` text | `look-and-feel.md` §2.4 |
| Value change | Instant, no animation; takes effect on next transition | BL2881 |

### 2.3 Ken Burns Toggle

| Property | Value | Source |
|---|---|---|
| Control type | Toggle switch in on-screen controls | BL2881 |
| Track size | 40 × 22 px pill | `look-and-feel.md` Controls section |
| Knob | 18 px circular white, inset 2 px | `look-and-feel.md` Controls section |
| On state | `accent` track, white knob | `look-and-feel.md` Controls section |
| Off state | `muted` track, white knob | `look-and-feel.md` Controls section; BL1813 unified switch_off |
| Effect | Scale 1.0 → 1.15 over interval duration, linear interpolation, centred on image | BL2881 |
| Label | `caption` 12 px `text_secondary` "Ken Burns" left of switch | `look-and-feel.md` §5 |

### 2.4 Cross-Fade Transition

| Property | Value | Source |
|---|---|---|
| Duration | **360 ms** (slow token) | `look-and-feel.md` §9; **ruling: BL2881's 500 ms is not a valid section 9 value; slow 360 ms is the closest permitted duration** |
| Easing | Standard cubic-bezier(0.2, 0.8, 0.2, 1) | `look-and-feel.md` §9 |
| Type | Opacity cross-fade: outgoing image fades 1.0 → 0.0, incoming fades 0.0 → 1.0, simultaneous | BL2881 fade transition |
| Reduced motion | 0 ms; instant cut | `look-and-feel.md` §9 |

### 2.5 On-Screen Controls

| Property | Value | Source |
|---|---|---|
| Container | Bottom-centre floating bar, 48 px height, `md` radius = 10 px | Consistent with toolbar height |
| Background | `material.popover`: blur 18 px, sat 0.95, tint α 0.68 dark, noise α 0.014 luminance-only | `depth-text-glass-rev1.md` §2.1 |
| Elevation | e2: (1/2/0.36, 6/14/0.26) | `look-and-feel.md` §8 |
| Padding | 16 px horizontal, 8 px vertical | `space.4`, `space.2` |
| Controls (left-to-right) | Previous (◀), Play/Pause (▶/❚❚), Next (▶), separator 1 px `divider`, Interval picker, separator, Ken Burns toggle, separator, Exit (✕) | BL2881 |
| Button size | 32 × 32 px hit target, `sm` radius = 6 px | `look-and-feel.md` §7 |
| Button style | Ghost: `text_primary` icon on glass | `look-and-feel.md` §4 |
| Auto-hide | Controls fade out after 3 s of no pointer movement; 220 ms standard ease (base) | `look-and-feel.md` §9 (base) |
| Re-show | Pointer movement or key press brings controls back; 140 ms standard ease (fast) | `look-and-feel.md` §9 (fast) |
| Progress bar | 2 px height, `accent` fill on `border` track, full width at bottom edge of slideshow area, radius 0 | BL2881 |
| Exit | Escape key or ✕ button; instant 80 ms dismiss | BL2881; `look-and-feel.md` §9 (instant) |

---

## 3. Photos Gaps

### 3.1 Share Button

| Property | Value | Source |
|---|---|---|
| Position | Toolbar right cluster, left of Import button | Consistent with toolbar layout |
| Icon | Share glyph 18 px (box with upward arrow) | Standard share iconography |
| Button style | Ghost: 36 × 36 px hit target, `md` radius, `text_secondary` icon | `look-and-feel.md` §4, §7 |
| Hover | `hover` fill, `text_primary` icon, 140 ms standard ease | `look-and-feel.md` §4, §9 (fast) |
| Disabled | 40 % opacity when no items selected | `look-and-feel.md` §4 |
| Action | Opens share sheet per `photos-weather-maps.md` §1.6 | Existing spec |

### 3.2 New Album Control

| Property | Value | Source |
|---|---|---|
| Position | Albums sidebar section header, trailing "+" button | BL3011 sidebar context menu extension |
| Button size | 28 × 28 px hit target, `sm` radius = 6 px | `look-and-feel.md` §7 |
| Icon | "+" 18 px, `text_secondary` | `look-and-feel.md` §2.3 |
| Hover | `hover` fill, `text_primary` icon, 140 ms standard ease | `look-and-feel.md` §4, §9 (fast) |
| Action | Creates untitled album, enters rename mode inline | Standard album creation flow |
| Rename field | `body` 13 px input, `border` stroke, `md` radius, auto-focused | `look-and-feel.md` §5, §7 |

### 3.3 Album Grid View (Part 1.4 Supplement)

| Property | Value | Source |
|---|---|---|
| Tile corner radius | `md` = 10 px | `look-and-feel.md` §7; **explicit ruling: album thumbnails use `md`, not `lg`** |
| Tile size | 160 × 160 px | `photos-weather-maps.md` §1.4 |
| Gap | 16 px horizontal, 24 px vertical | `photos-weather-maps.md` §1.4 |
| Hover lift | e1 shadow appears on hover, 140 ms standard ease | `look-and-feel.md` §8 e1, §9 (fast) |
| Empty album | Centred `text_muted` icon 48 px + `body` label "No photos" | Consistent with empty state convention |

### 3.4 Selected Thumbnail Look

| Property | Value | Source |
|---|---|---|
| Border | 2 px `accent` stroke, inset 0 px (on tile edge) | `look-and-feel.md` §4 persistent selection |
| Corner radius | Matches tile radius (`md` = 10 px for albums, 0 for library grid tiles which are square-joined) | Concentric with tile |
| Checkmark overlay | 24 px checkmark icon, `accent` filled circle background 32 px, bottom-right corner, 4 px inset | `photos-weather-maps.md` §1.3 |
| Focus ring (keyboard) | 2-colour: 1 px `focus_ring_outer` `#FFFFFF` + 1 px `focus_ring_inner` `#0A1828`, radius = tile radius − 1 px (min 2 px) | `focus-ring-and-rulings.md` §2.1–2.2 |
| Multi-select | Same border + checkmark; Shift+click extends range, Ctrl+click toggles | `photos-weather-maps.md` §1.3 |

### 3.5 Favourites Place Content

| Property | Value | Source |
|---|---|---|
| Source | All images tagged with favourite flag in sidecar metadata | Derived from BL2878 favourites concept |
| Grid layout | Identical to library grid (§1.3): 120 × 120 px tiles, 4 px gap, date-grouped sections | `photos-weather-maps.md` §1.3 |
| Empty state | Heart icon 48 px `text_muted` + `title3` "No favourites yet" + `body` caption "Mark photos as favourite to see them here" | Consistent with empty state convention |
| Header | `title2` 20 px / 26 px weight 600, `text_primary`, "Favourites" | `look-and-feel.md` §5 |

### 3.6 Recently Deleted Place Content

| Property | Value | Source |
|---|---|---|
| Source | Images moved to `~/.local/share/Trash/files/` via Photos delete action | `photos-weather-maps.md` §1.8 |
| Retention | 30 days; auto-purged after | BL3014 trash convention |
| Grid layout | Identical to library grid: 120 × 120 px tiles, 4 px gap | `photos-weather-maps.md` §1.3 |
| Per-tile metadata | `caption` 12 px `text_muted` below tile showing "Expires {date}" | Trash expiry indication |
| Restore action | Right-click → Restore; returns to original album/location | BL3014 |
| Permanent delete | Right-click → Delete Permanently; requires confirmation dialog (360 ms slow enter) | `look-and-feel.md` §9 (slow) |
| Empty state | Trash icon 48 px `text_muted` + `title3` "Recently Deleted is empty" | Consistent with empty state convention |
| Header | `title2` 20 px / 26 px weight 600, `text_primary`, "Recently Deleted" + `caption` count | `look-and-feel.md` §5 |

### 3.7 Imports Place Content

| Property | Value | Source |
|---|---|---|
| Source | Images imported via Import sheet (`photos-weather-maps.md` §1.5), grouped by import date | BL3013 |
| Grid layout | Identical to library grid: 120 × 120 px tiles, 4 px gap, sections labelled by import date | `photos-weather-maps.md` §1.3 |
| Section header | `title3` 18 px / 24 px weight 650, `text_primary`, e.g. "Imported November 28, 2026" | `look-and-feel.md` §5 |
| Empty state | Import icon 48 px `text_muted` + `title3` "No imports yet" + ghost button "Import photos" (`text_action` label) | `photos-weather-maps.md` §1.3 empty state; `depth-text-glass-rev1.md` §3.3 |
| Header | `title2` 20 px / 26 px weight 600, `text_primary`, "Imports" | `look-and-feel.md` §5 |

### 3.8 Right-Click Menu Material

| Property | Value | Source |
|---|---|---|
| Container | Popover per `look-and-feel.md` §2 | Standard context menu |
| Radius | `md` = 10 px | `look-and-feel.md` §7 |
| Elevation | e2: (1/2/0.36, 6/14/0.26) | `look-and-feel.md` §8 |
| Background | `popover` token with `material.popover` frost: blur 18 px, sat 0.95, tint α 0.68 dark, noise α 0.014 luminance-only | `depth-text-glass-rev1.md` §2.1 |
| Perimeter ring | Edge alpha 0.12 dark, inner catch-light 0.035 dark | `look-and-feel.md` §2 |
| Row height | 32 px | `look-and-feel.md` §2.3 |
| Row padding | 12 px left | `look-and-feel.md` §2.3 |
| Row icon slot | 18 px leading | `look-and-feel.md` §2.3 |
| Row label | `body` 13 px `text_primary` | `look-and-feel.md` §5 |
| Row shortcut | `caption` 12 px `text_muted`, trailing | `look-and-feel.md` §2.3 |
| Separator | 1 px `divider`, 4 px vertical margin | `look-and-feel.md` §2.3 |
| Hover | `hover` fill, radius `md`, 140 ms standard ease | `look-and-feel.md` §4, §9 (fast) |
| Destructive row | `danger` icon colour (Delete, Delete Permanently) | `look-and-feel.md` §2.1 |
| Animation | 140 ms standard ease translateY −4 → 0, opacity 0 → 1; out reverse at 80 ms | `look-and-feel.md` §2, §9 |
| Library grid items | Open, Edit, Favourite, Share, Move to Album, Delete | Derived from BL2878, BL3014 |
| Album sidebar items | Rename, Delete | `photos-weather-maps.md` §1.2 |
| Recently Deleted items | Restore, Delete Permanently | §3.6 above |

---

## 4. Line Icons (24 × 24 Set)

### 4.1 Glyph Specification

| Property | Value | Source |
|---|---|---|
| Canvas | 24 × 24 px viewBox | Standard line icon grid |
| Stroke width | 1.5 px | Owner-specified line weight |
| Stroke cap | Round | Owner-specified |
| Stroke join | Round | Owner-specified |
| Fill | `none` (stroke-only glyphs) | Line icon convention |
| Colour | `currentColor` (inherits from parent token) | Theme-adaptive |
| Optical padding | ~2 px internal margin; glyphs occupy ~20 × 20 px live area | Visual balance |

### 4.2 Glyph Inventory

| Name | File | Description |
|---|---|---|
| walk | `icons/walk.svg` | Stylized walking figure: head circle, torso, angled arms and legs in stride pose |
| bike | `icons/bike.svg` | Bicycle outline: two wheels, frame triangle, handlebars, seat post, rider head circle |
| location-unknown | `icons/location-unknown.svg` | Teardrop map pin outline with question mark inside (vertical stroke + dot) |

### 4.3 Usage Contexts

| Glyph | Use in Photos | Token colour |
|---|---|---|
| walk | Directions hand-off transport mode (future Maps integration) | `text_secondary` |
| bike | Directions hand-off transport mode (future Maps integration) | `text_secondary` |
| location-unknown | Location-permission prompt state icon (`photos-weather-maps.md` §2.7) | `text_muted` |

### 4.4 Icons Sheet

| Property | Value |
|---|---|
| Source | `icons-sheet.svg` |
| Rendered | `icons-sheet.png` at 1200 px width (10× scale for inspection) |
| Layout | Three glyphs in a row, 36 px pitch, centred vertically on `surface` background |
| Verification | All three glyphs render with uniform 1.5 px stroke, round caps/joins, no fill, correct proportions |

---

## Token Reference (Dark Theme, Obsidian Black)

| Token | Value | Used By |
|---|---|---|
| `surface` | `#1A1D23` | Edit toolbar, adjustments panel, slideshow bg |
| `title_bar` | Theme token | Window chrome |
| `text_primary` | `#F1F3F4` | Primary labels, active icons |
| `text_secondary` | Theme token | Resting icons, captions, slider labels |
| `text_muted` | Theme token | Guides, placeholders, timestamps |
| `text_action` | `#5A9FD4` | Ghost button labels (Revert, Cancel) |
| `accent` | `#3569BD` | Crop border, handles, filled buttons, badges |
| `accent_fg` | White | Filled button labels, badge icons |
| `danger` | Theme token | Destructive menu rows, histogram clip |
| `border` | Theme token | Slider tracks, dividers |
| `divider` | Theme token @ 40 % | Panel separators, toolbar edges |
| `hover` | Theme token | Hover fills |
| `selected` | Theme token | Active presets, persistent selection |
| `muted` | Theme token | Switch off track |
| `focus_ring_outer` | `#FFFFFF` | Keyboard focus outer stroke |
| `focus_ring_inner` | `#0A1828` | Keyboard focus inner stroke |
| Radius `sm` | 6 px | On-screen control buttons |
| Radius `md` | 10 px | Toolbar buttons, panels, popovers, album tiles |
| Radius `lg` | 14 px | Window corners |
| Radius `pill` | 999 px | Sliders, segmented controls |
| Elevation e1 | 1/1/0.12, 2/6/0.08 | Hover lift on album tiles |
| Elevation e2 | 1/2/0.36, 6/14/0.26 | Popovers, context menus, slideshow controls |
| Elevation e4 | 1/2/0.22, 4/8/0.16, 16/32/0.30, 40/80/0.32 | Active windows |
| Motion instant | 80 ms | Rotate/flip, revert, exit slideshow |
| Motion fast | 140 ms | Hover, popover open, controls re-show |
| Motion base | 220 ms | Adjustments panel slide, controls auto-hide |
| Motion slow | 360 ms | **Slideshow cross-fade**, dialog enter |
| Material popover | Blur 18 px, sat 0.95, tint α 0.68, noise α 0.014 lum | Context menus, slideshow controls |