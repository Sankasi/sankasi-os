# Logs Viewer — Visual Spec (Dark / Obsidian Black)

Owner-approved window design for Sankasi OS Logs Viewer (BL2838, BL2839). All
colours are token references from `sankasi-themes.json` (Obsidian Black). No
literal hex in UI code. No gloss, no springs. Motion uses only
`look-and-feel.md §9` durations.

---

## 1. Frame and navigation

- **Window size:** 960 × 640 px logical. Minimum size: 720 × 480 px. Radius
  `lg` = 14 px (`look-and-feel.md §7`).
- **Elevation:** Active window e4 (`look-and-feel.md §8`): layers
  (1/2/0.22, 4/8/0.16, 16/32/0.30, 40/80/0.32), shadow tinted by theme
  `shadow` token. Inactive: e3.
- **Title bar:** Server-side decoration, height 28 px, background `title_bar`
  token. Bottom edge: 1 px `divider` when active (`look-and-feel.md §3`).
  Traffic-light controls left-aligned per §3.1 (close `#FF5F57`, minimize
  `#FEBC2E`, maximize `#28C840` — the BL9984 macOS set; 12 px diameter,
  8 px gap, 20 px centre-to-centre). No app name in title bar (WN1, §3.2);
  identity shown in top bar centre as "Logs Viewer — Sankasi OS"
  (`look-and-feel.md §1.2`).

---

## 2. Toolbar

Sits directly below the title bar, height 40 px, background `surface` token,
bottom edge 1 px `divider`. Left-to-right layout with 12 px horizontal
padding. Elements follow System Monitor toolbar conventions
(`system-monitor.md §2`) adapted for log filtering.

| Element | Size | Token | Notes |
|---|---|---|---|
| Search field | 220 × 28 px, radius `pill` | Background `surface`, border 1 px `border`, text `body` 13 px `text_primary`, placeholder `text_muted` | Leading 16 px search icon slot (18 px, `text_muted`); trailing clear button appears when non-empty. Focus: 2-colour ring per `focus-ring-and-rulings.md §2`. |
| Level filter (BL4448, design 5 Dec) | 168 × 28 px (120 at the least), radius `md` | Dropdown trigger like Time range and App: 1 px `border`, `surface` bg, `body` label `text_primary`, 12 px chevron. Label: "All levels" by default, else the chosen threshold (e.g. "Warning & above"). Menu, most severe first: Emergency only; Alert & above; Critical & above; Error & above; Warning & above; Notice & above; Info & above; All levels (Debug); the current one checked. | Shows entries at the chosen level *and above*. Default: all levels. A choice is exact (choosing the current one keeps it). In the overflow menu the same eight rows are check rows. |
| Time range | Height 28 px, min-width 96 px, radius `md` | Dropdown trigger: `surface` bg, 1 px `border`, `body` 13 px `text_primary`, trailing chevron-down 12 px `text_muted`. Options: Last 5 min, Last 15 min, Last hour, Last 24 h, Last 7 days, Custom… | Opens popover menu anchored below, left-aligned. Custom opens a date-range dialog. |
| App selector (BL2839) | Height 28 px, min-width 140 px, max-width 220 px, radius `md` | Same style as time range dropdown. Label: selected app name or "All Apps". Leading 16 px app icon slot (16 × 16, from .desktop file). Trailing chevron-down. | Populated from installed `.desktop` files. Selecting an app filters to its systemd unit name and child processes. "All Apps" is the default. |
| Follow toggle (BL4448) | 96 × 28 px, radius `md` | A 14 px play triangle and the word "Follow" (`body`, `text_primary`). Off: `surface` bg, 1 px `border`, icon `text_muted`. On: `accent` tinted fill (16 %), `accent` border and icon, label unchanged. Name/tooltip: "Follow new entries". | When on, table auto-scrolls to newest entry. New entries appear at bottom without animation. Default: off. |
| Export button | Height 28 px, min-width 72 px, radius `md` | Secondary variant: `surface` bg, 1 px `border`, `text_action` label `headline` 13 px w600 (`depth-text-glass-rev1.md §3.1`). Icon: download 16 px leading. | Opens save dialog; format picker (.txt / .json). Disabled at 40 % opacity when table is empty. |

Spacing: 8 px gap between each element. Search field and export button pinned
to left and right edges respectively; middle elements flow left-to-right with
auto-expanding spacer between time range and app selector.

---

## 3. Log entries table

Fills remaining vertical space below toolbar. Background `surface`. No
alternating row bands (owner rule: flat surfaces only; `surface.elevated` is
not a token).

### 3.1 Header row

- Height 32 px, background `surface`, bottom edge 1 px `divider`.
- Columns left-to-right with 12 px horizontal cell padding:

| Column | Width | Alignment | Label style | Sort indicator |
|---|---|---|---|---|
| Time | 140 px | Left | `caption` 12 px / 16 px w400 `text_secondary` | 12 px triangle `accent`, right-aligned in header cell, appears on active sort column |
| Level (BL4448) | 112 px | Left | same | same |
| Source | 160 px | Left | same | same |
| Message | Flex (fills remaining) | Left | same | same |

- Default sort: Time descending (newest first). Click toggles asc/desc;
  indicator flips direction at `instant` (80 ms) per `look-and-feel.md §9`.
- Header hover: `hover` fill behind cell, radius 0 (full-width strip).

### 3.2 Data rows

- Row height **36 px** (matches System Monitor `system-monitor.md §3.2`).
- Cell typography:
  - **Time:** `mono` 12 px / 18 px w400 `text_muted`, left-aligned,
    tabular-nums, ISO 8601 truncated to seconds (e.g. `2026-11-30 14:15:03`).
  - **Level (BL4448, design 5 Dec):** an 8 px filled dot at the column's start and
    the level's word (`caption`), both in the level's token, taken from the
    journal's priority alone (never inferred from the message):
    | Level(s) | Word | Token |
    |---|---|---|
    | emerg, alert, crit, err | Emergency, Alert, Critical, Error | `danger` |
    | warning | Warning | `warning` |
    | notice | Notice | `accent` |
    | info, debug | Info, Debug | `text_muted` |
    Green never stands for a level.
  - **Source:** `headline` 13 px / 20 px w600 `text_primary`, left-aligned,
    truncates with ellipsis. Unit name (e.g. `text-editor.service`).
  - **Message:** `body` 13 px / 18 px w400 `text_primary`, left-aligned,
    truncates with ellipsis. Monospace only when message contains code paths
    or hex addresses (detected heuristically); otherwise proportional.
- Selected row: opaque `selected` surface fill, 2 px left-edge `accent`
  marker flush to row left (`look-and-feel.md §4`). Text colours unchanged.
- Hover (unselected): `hover` fill, full row width.
- Focus ring on keyboard-navigated row: 2-colour ring inset 1 px from row
  edges, outer `focus_ring_outer`, inner `focus_ring_opaque_inner`, radius
  2 px (`focus-ring-and-rulings.md §2.2`).

### 3.3 Detail pane (selected entry)

When a row is selected, a detail pane slides up from the bottom of the table
area, replacing the last N rows. Height: 160 px (fixed), background `surface`,
top edge 1 px `divider`. Entry animation: `fast` (140 ms) translateY 8 → 0 +
opacity 0 → 1 standard ease (`look-and-feel.md §9`). Exit: reverse at
`instant` (80 ms).

Layout (left-to-right, 16 px padding):

- **Left column (metadata, 240 px):**
  - Full timestamp: `mono` 12 px `text_muted`, one line.
  - Level label: `headline` 13 px w600, coloured per §3.2 token mapping
    (e.g. "Error" in `danger`). When the message's words say error/failed but
    the journal logged it at Notice or Info, a `caption` `text_muted` note under
    it: "Level comes from journal metadata. Error wording in the message does
    not change it." (BL4448)
  - Unit: `body` 13 px `text_primary`.
  - PID / Comm: `mono` 12 px `text_muted`.
  - Transport: `caption` 12 px `text_muted` (e.g. "journal", "syslog").
- **Right column (message body, flex):**
  - Full untruncated message: `mono` 12 px / 18 px `text_primary`, wrapping,
    scrollable vertically if exceeds pane height. Scrollbar: 4 px wide,
    `border` track, `text_muted` thumb, radius `sm`.
  - Selectable (BL4448): a drag selects text (`selected` fill behind the
    characters); Ctrl+C copies the selection, or the whole message when nothing
    is selected; Ctrl+A selects the whole message. "Copy message" (copy icon,
    `body` `text_action`, 1 px `border`, 28 px, radius `md`) at the pane's top
    right copies the complete message.
  - Stack traces or structured fields rendered with 4 px left gutter bar in
    `border` token.

### 3.4 Crash and restart markers (BL2839)

In per-app filtered view, the detail pane's left gutter shows:

- **Crash marker:** 3 px wide bar, `danger` token, aligned to the timestamp
  row where `_SYSTEMD_COREDUMP` or abnormal exit is recorded. Extends full
  height of that row's metadata block.
- **Restart marker:** 3 px wide bar, `success` token, aligned to service
  start/restart entries.

Markers appear only in per-app mode. In "All Apps" mode, no gutter markers.

---

## 4. Empty state

When filters yield no matching entries (`system-monitor.md §3.3` pattern):
centred in the table area, `body` 13 px `text_secondary` reading "No matching
log entries". No icon. Appears at `fast` (140 ms) opacity fade.

---

## 5. Loading state

On initial load or when switching time ranges: centred spinner (18 px,
`accent` token, rotating at 1 rev/s linear) with `caption` 12 px `text_muted`
label "Loading journal…" 8 px below. Spinner uses direct.track response; no
spring. Disappears at `instant` (80 ms) when data arrives.

---

## 6. No-permission state (system logs)

When the current user lacks `systemd-journal` group membership and polkit
denies read access to `/var/log/journal`:

- Table area replaced entirely with centred content block, max-width 320 px.
- Lock icon: 32 px, `text_muted`, centred.
- Title: `headline` 13 px w600 `text_primary`, centred, 12 px below icon.
  "System logs require permission".
- Body: `body` 13 px `text_secondary`, centred, 4 px below title. "Your user
  journal is shown below. To view system-wide logs, grant access through
  the authentication prompt."
- Button row: centred, 16 px below body.
  - **Show User Journal Only**: secondary button, `border` stroke,
    `text_action` label, height 28 px, min-width 120 px, radius `md`.
    Focused by default.
  - **Unlock System Logs**: primary button, `accent` fill, `accent_fg`
    label, same dimensions. Triggers polkit authentication dialog. On
    success, reloads table with system journal. On cancel/failure, remains
    on this state.
- User journal entries still display normally below this banner if the
  table has any user-scope entries; otherwise the empty state (§4) shows
  within the reduced area.

---

## 7. Keyboard and focus

- Tab order: Traffic lights → Search → Level filter → Time range →
  App selector → Follow toggle → Export → Table rows → Detail pane
  (when open).
- Arrow keys navigate table rows (up/down) and, in an open dropdown (Level,
  Time range, App), its rows; Enter on the Level filter opens its menu.
- Enter on selected row expands detail pane; Escape collapses it.
- `/` focuses search field from anywhere in the window.
- Focus ring always 2-colour per `focus-ring-and-rulings.md §2`: outer
  `focus_ring_outer` + inner `focus_ring_opaque_inner` on opaque panes.
  Radius = element radius − 1 px, min 2 px. Instant appearance, no
  animation.
- Pointer interaction never shows focus ring (`look-and-feel.md §4`).

---

## 8. Motion

All motion uses `look-and-feel.md §9` durations only. No springs.

| Transition | Duration | Easing |
|---|---|---|
| Row hover fill | fast (140 ms) | standard |
| Row selection change | instant (80 ms) | crisp |
| Detail pane enter | fast (140 ms) | standard |
| Detail pane exit | instant (80 ms) | standard |
| Empty/loading state fade | fast (140 ms) | standard |
| Sort indicator flip | instant (80 ms) | standard |
| Follow toggle press | instant (80 ms) | crisp |
| Popover open (time range, app selector) | fast (140 ms) | standard |
| Popover close | instant (80 ms) | standard |
| Window open | slow (360 ms) scale 0.96 → 1.0 | standard |

---

## 9. Token compliance notes

- **No `surface.elevated`, `surface.interactive`, `surface.overlay`,
  `surface.inset`:** None are tokens in `sankasi-themes.json`. All surfaces
  use `surface`, `hover`, `selected`, or `popover` only.
- **Glass materials:** Window itself is opaque `surface` with SSD title bar.
  No glass on the Logs Viewer window. Popovers (time range, app selector)
  use `material.popover` frost: blur 18 px, saturation 0.95, tint α 0.68
  dark, noise α 0.014 luminance-only (`depth-text-glass-rev1.md §1.1, §2.1`).
- **Noise:** Luminance-only, post-tint, clamped ±(α × 0.5) linear light
  (`depth-text-glass-rev1.md §1.2`).
- **Text contrast:** All text ≥ 4.5:1 on its surface. Action text uses
  `text_action` not `accent` (`depth-text-glass-rev1.md §3`).
- **Priority colours:** Semantic tokens only (`danger`, `warning`,
  `success`, `text_muted`). Never literal hex for priority indicators.

---

## 10. App icon tile

Per `settings-icons.md` tile rules:

| Property | Value |
|---|---|
| Tile logical size | 20 × 20 px |
| Tile physical size | 40 × 40 px (SVG viewBox `0 0 40 40`) |
| Corner radius | 8.8 px (at 40px, ratio 0.22) |
| Gradient | Vertical, top `#0A79AB` → bottom `#0369A1` (cyan-blue, semantic: diagnostic/system utility) |
| Glyph | White `#FFFFFF`, stroke-width 2.5 px, round caps/joins, bounding box ~23 px centred |
| Glyph source | `icons/logs.svg` scaled to tile glyph area |
| Theme behaviour | Theme-invariant (same gradient in dark and light) |
| Selection | Selection pill behind tile; tile colour unchanged |

The glyph depicts a document page with three horizontal text lines, matching
the 24×24 line icon at `icons/logs.svg` but rendered at tile scale with the
tile stroke weight.

---

## 11. Line icon specification (icons/logs.svg)

- Canvas: 24 × 24 px, viewBox `0 0 24 24`.
- Stroke: 1.5 px, round caps, round joins, `currentColor`.
- Fill: none.
- Motif: Document page with folded corner and three text lines. Represents
  log file / journal entries.
- Usage: Toolbar icons, sidebar, file type association. Rendered at 16 px,
  18 px, or 24 px; scales cleanly via currentColor inheritance.