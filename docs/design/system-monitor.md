# System Monitor — Visual Spec (Dark / Obsidian Black)

Owner-approved window design for Sankasi OS System Monitor. All colours are token
references from `sankasi-themes.json` (Obsidian Black). No literal hex in UI code.
No gloss, no springs. Motion uses only `look-and-feel.md §9` durations.

---

## 1. Frame and navigation

- **Window size:** 960 × 640 px logical. Radius `lg` = 14 px (`look-and-feel.md §7`).
- **Elevation:** Active window e4 (`look-and-feel.md §8`): layers (1/2/0.22, 4/8/0.16,
  16/32/0.30, 40/80/0.32), shadow tinted by theme `shadow` token.
- **Title bar:** Server-side decoration, height 28 px, background `title_bar` token.
  Bottom edge: 1 px `divider` when active (`look-and-feel.md §3`). Traffic-light
  controls left-aligned per §3.1 (close coral `#E8645A`, minimize amber `#E8B44A`,
  maximize teal `#5ABAA8`; 12 px diameter, 16 px gap, 8 px visible left padding).
  No app name in title bar (WN1, §3.2); identity shown in top bar centre as
  "System Monitor — Sankasi OS" (§1.2).
- **Navigation:** Horizontal tab bar directly below the title bar, full width,
  height 40 px, background `surface` token, bottom edge 1 px `divider`. Three tabs
  left-aligned with 4 px left padding and 0 px inter-tab gap:
  - **Processes** (default), **Performance**, **Energy**.
  - Tab label: `headline` 13 px / 20 px weight 600, `text_primary`.
  - Selected tab: 2 px `accent` underline flush to bottom edge of tab bar; label
    remains `text_primary`. Unselected label: `text_secondary`.
  - Hover (unselected): `hover` fill behind label, radius `md` = 10 px inset 4 px
    vertically within the 40 px bar (`look-and-feel.md §4`).
  - Focus ring: 2-colour ring per `focus-ring-and-rulings.md §2`: 1 px outer
    `focus_ring_outer` (#FFFFFF dark) + 1 px inner `focus_ring_opaque_inner`
    (#0E1420 dark), radius = element radius − 1 px (min 2 px). Keyboard-only;
    instant appearance.

## 2. Toolbar (Processes view)

Sits below the tab bar, height 40 px, background `surface`, bottom edge 1 px
`divider`. Left-to-right layout with 12 px horizontal padding:

| Element | Size | Token | Notes |
|---|---|---|---|
| Search field | 240 × 28 px, radius `pill` | Background `surface`, border 1 px `border`, text `body` 13 px `text_primary`, placeholder `text_muted` | Leading 16 px search icon slot (18 px, `text_muted`); trailing clear button appears when non-empty. Focus: 2-colour ring per §2.2. |
| End Process button | Height 28 px, min-width 96 px, radius `md` | Destructive variant: `error` fill, `accent_fg` (white) label `headline` 13 px w600 | Disabled at 40 % opacity when no row selected (`look-and-feel.md §4`). Hover: brighten 20 % in linear-light sRGB. Press: darken 8 %. |

Spacing between search and button: auto-expands to push button to right edge
minus 12 px padding.

## 3. Processes table

Fills remaining vertical space below toolbar. Background `surface`. No
`surface.elevated` banding (not a token; owner rule: flat surfaces only).

### 3.1 Header row

- Height 32 px, background `surface`, bottom edge 1 px `divider`.
- Columns left-to-right with 12 px horizontal cell padding:

| Column | Width | Alignment | Label style | Sort indicator |
|---|---|---|---|---|
| Name | Flex (fills remaining) | Left | `caption` 12 px / 16 px w400 `text_secondary` | 12 px triangle `accent`, right-aligned in header cell, appears on active sort column |
| PID | 72 px | Right | same | same |
| CPU % | 72 px | Right | same | same |
| Memory | 96 px | Right | same | same |
| Energy (µW) | 96 px | Right | same | same |

- Default sort: CPU % descending (BL3260). Click toggles asc/desc; indicator
  flips direction at `instant` (80 ms) per `look-and-feel.md §9`.
- Header hover: `hover` fill behind cell, radius 0 (full-width strip).

### 3.2 Data rows

- Row height **36 px** (BL3064). No alternating bands.
- Cell typography per BL3064:
  - Name: `body` 13 px / 18 px w500 `text_primary`, left-aligned, truncates with
    ellipsis.
  - PID: `caption` 12 px / 16 px w400 `text_muted`, right-aligned, tabular-nums.
  - CPU %: `body` 13 px / 18 px monospace `text_primary`, right-aligned,
    tabular-nums, one decimal place.
  - Memory: `body` 13 px / 18 px monospace `text_secondary`, right-aligned,
    tabular-nums, formatted as MiB/GiB.
  - Energy: `body` 13 px / 18 px monospace `text_secondary`, right-aligned,
    tabular-nums. Top 3 consumers: leading 12 px leaf icon `success` (BL3264).
    Desktop without battery: em-dash "—" in `text_muted`.
- Selected row: opaque `selected` surface fill, 2 px left-edge `accent` marker
  flush to row left (`look-and-feel.md §4`). Text colours unchanged.
- Hover (unselected): `hover` fill, full row width.
- Focus ring on keyboard-navigated row: 2-colour ring inset 1 px from row edges,
  outer `focus_ring_outer`, inner `focus_ring_opaque_inner`, radius 2 px (row
  has square corners inside the table clip).

### 3.3 Empty state

When search yields no matches (BL3261): centred in the table area, `body` 13 px
`text_secondary` reading "No matching processes". No icon. Appears at `fast`
(140 ms) opacity fade.

### 3.4 Right-click context menu

Anchored to pointer position, clamped to screen edges with 8 px gutter
(`look-and-feel.md §2`). Width 160 px, radius `md` = 10 px, elevation e2
(`surface.popover`), background `popover` token, 1 px `border` stroke, noise
α 0.014 luminance-only (`depth-text-glass-rev1.md §1.1`). Perimeter ring:
edge alpha 0.12 dark, inner catch-light 0.035 dark (§2 popover rules).

Two items, each 32 px height, 12 px left padding, `body` 13 px `text_primary`:
- **End Process** — triggers confirmation dialog (§5).
- **Kill Process** — SIGKILL variant; same confirmation dialog with title
  "Kill process" and body "Force-kill 'name' (PID)? This cannot be undone."

Separator: 1 px `divider`, 4 px vertical margin. Hover: `hover` fill, radius
capped at outer minus inset per §2 corner rule. Entry animation: `fast`
(140 ms) translateY −4 → 0 + opacity 0 → 1 standard ease (`look-and-feel.md §9`).

## 4. Performance view

Replaces table area when Performance tab is active. Background `surface`,
padding 16 px (`space.4`). Four graphs stacked vertically with 16 px gap
(`space.4`, BL3263).

### 4.1 Graph card (each)

- Height **120 px** content + 24 px title/badge row = 144 px total.
- Title row: left-aligned `headline` 13 px w600 `text_primary` (e.g. "CPU");
  right-aligned value badge: `caption` 11 px on `hover` background (opaque
  surface token, not glass), radius `sm` = 6 px, 8 px horizontal padding,
  4 px vertical padding. Badge updates every 1 s.
- Chart area: 120 px height, full width minus 0 padding.
- Y-axis: 4 gridlines at 25 % intervals, 1 px dashed `border` token. Labels
  `caption` 12 px `text_muted` left-aligned outside chart area (32 px gutter).
- X-axis: 60 s rolling window scrolling left; no tick labels (time is implicit).
- Line stroke: 2 px. Semantic colours (BL3263):
  - CPU: `accent`
  - Memory: `success`
  - Disk: `warning`
  - Network Upload: `accent`; Download: `success` (dual-line, BL3068)
- Fill: gradient from line colour at 30 % alpha to transparent, downward.
- Tooltip (BL3068): on hover, `caption` 12 px on `popover` background with e2
  shadow, appears at `fast` (140 ms) opacity fade. Shows exact value + unit.
- Motion: graph redraw uses direct.track response 0.15 (BL3263); new data points
  append without transition. No springs.

### 4.2 Memory-specific (BL3066)

Stacked area chart: Used (`accent`), Cached (`success` at 60 % alpha), Free
(`surface` at 40 % alpha — not `surface.elevated`). Total memory horizontal
reference line: 1 px dashed `text_muted`. Legend below chart: 12 px colour
swatches + `caption` labels, left-aligned, 8 px gap.

## 5. End/Kill confirmation dialog

- Size: **320 × 180 px** (BL3262). Radius `md` = 10 px. Elevation e4
  (`look-and-feel.md §8`). Background `popover` token with
  `material.popover` frost: blur 18 px, saturation 0.95, tint α 0.68 dark,
  noise α 0.014 luminance-only (`depth-text-glass-rev1.md §1.1, §2.1`).
  Perimeter ring: edge alpha 0.12, inner catch-light 0.035.
- Padding: 16 px (`space.4`) all sides.
- Layout (top to bottom):
  - Warning icon: 24 px, `error` token, centred horizontally.
  - Title: `headline` 13 px w600 `text_primary`, centred, 8 px below icon.
    "End process" or "Kill process".
  - Body: `body` 13 px `text_secondary`, centred, 4 px below title. Includes
    process name and PID. Wraps within 288 px content width.
  - Button row: right-aligned, 16 px above bottom edge, 8 px gap.
    - Cancel: secondary button, `border` stroke, `text_action` label
      (`depth-text-glass-rev1.md §3.1`), height 28 px, min-width 72 px,
      radius `md`. Focused by default (2-colour ring).
    - End Process / Kill: destructive button, `error` fill, `accent_fg`
      label, same dimensions.
- Entry animation: `slow` (360 ms) scale 0.96 → 1.0 standard ease
  (`look-and-feel.md §9`). Exit: `instant` (80 ms) reverse.
- Escape key activates Cancel. Enter activates focused button.

## 6. Energy view

Replaces table area when Energy tab is active. Background `surface`, padding
16 px.

- **Per-app aggregate list:** Same row spec as Processes table (§3.2) but
  columns are App Name (flex, left), Session Duration (96 px, right, `caption`
  `text_muted`), Average µW (96 px, right, monospace `body` `text_primary`).
  Top 3 consumers: leading 12 px leaf icon `success`. Sorted by average µW
  descending by default.
- **Desktop without battery (BL3264):** Entire Energy view shows a single
  centred line: `body` 13 px `text_secondary` reading "—" (em-dash). No
  table, no graphs. Value is em-dash, not zero.
- Motion: leaf icon appearance `instant` (80 ms) snap (`look-and-feel.md §9`).

## 7. Keyboard and focus

- Tab order: Traffic lights → Tabs → Search → End Process → Table rows (or
  graph area) → Dialog buttons (when open).
- Arrow keys navigate table rows and tab bar.
- Enter on selected row opens context menu; Delete triggers End Process.
- Focus ring always 2-colour per `focus-ring-and-rulings.md §2`: outer
  `focus_ring_outer` + inner `focus_ring_opaque_inner` on opaque panes.
  Radius = element radius − 1 px, min 2 px. Instant appearance, no animation.
- Pointer interaction never shows focus ring (`look-and-feel.md §4`).

## 8. Token compliance notes

- **No `surface.elevated`**: Not a token in `sankasi-themes.json`. Banding and
  badge backgrounds use `surface` or `hover` instead.
- **Glass materials**: Only `material.popover` used (dialog, context menu).
  Window itself is opaque `surface` with SSD title bar.
- **Noise**: Luminance-only, post-tint, clamped ±(α × 0.5) linear light
  (`depth-text-glass-rev1.md §1.2`).
- **Motion durations**: `instant` 80 ms, `fast` 140 ms, `base` 220 ms,
  `slow` 360 ms (`look-and-feel.md §9`). No springs anywhere.
- **Text contrast**: All text ≥ 4.5:1 on its surface. Action text uses
  `text_action` not `accent` (`depth-text-glass-rev1.md §3`).