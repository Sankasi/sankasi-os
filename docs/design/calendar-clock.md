# Sankasi OS — Calendar & Clock Visual Spec (Dark Theme)

Owner-approved visual contract for the Calendar and Clock apps. All values are
logical pixels at scale factor 1; the compositor scales uniformly. Every colour
is a token reference from `sankasi-themes.json` (Obsidian Black dark). No literal
hex in UI code. This spec quotes the source section for every value.

---

## 0. Shared app chrome

Both apps use the standard window frame from `look-and-feel.md` §3.

| Property | Value | Source |
|---|---|---|
| Title bar height | 28 px | `look-and-feel.md` §3 |
| Title bar background | `title_bar` token | `look-and-feel.md` §3 |
| Traffic-light buttons | 12 px diameter, 8 px gap (20 px c-to-c), 20 px hit inset | `look-and-feel.md` §3.1 |
| Active window shadow | e4 (`depth-text-glass-rev1.md` §1.1) | `look-and-feel.md` §8 |
| Window radius | `lg` = 14 px | `look-and-feel.md` §7 |
| Body text | 13 px / 18 px line-height, weight 400 | `look-and-feel.md` §5 |
| Headline text | 13 px / 20 px line-height, weight 600 | `look-and-feel.md` §5 |
| Caption text | 12 px / 16 px line-height, weight 400 | `look-and-feel.md` §5 |
| Mono text | 12 px / 18 px line-height, weight 400 | `look-and-feel.md` §5 |
| Focus ring | 2-colour: 1 px `focus_ring_outer` + 1 px `focus_ring_inner`, inset, radius = element radius − 1 px (min 2 px) | `focus-ring-and-rulings.md` §2.1–2.2 |
| Hover fill | `hover` token, 140 ms standard ease | `look-and-feel.md` §4 |
| Pressed fill | `selected` token, instant (80 ms) crisp | `look-and-feel.md` §4 |
| Disabled | 40 % opacity, no hover/focus | `look-and-feel.md` §4 |
| Spacing base unit | 4 px | `look-and-feel.md` §6 |
| Radii scale | xs=4, sm=6, md=10, lg=14, xl=20, pill=999 | `look-and-feel.md` §7 |

Glass materials used inside these apps (popovers, dialogs):

| Material | Blur | Saturation | Tint α dark | Noise α dark | Source |
|---|---|---|---|---|---|
| `material.popover` | 18 px | 0.95 | 0.68 | 0.014 luminance-only | `depth-text-glass-rev1.md` §2.1, §1.1 |
| `material.notification` | 18 px | 0.95 | 0.68 | 0.014 luminance-only | `depth-text-glass-rev1.md` §2.1, §1.1 |

Popover perimeter: edge alpha 0.12 dark, inner catch-light 0.035 dark (`look-and-feel.md` §2).

---

## 1. Calendar app

### 1.1 Main window

| Property | Value | Source / notes |
|---|---|---|
| Default size | 960 × 720 px | Fits month view with sidebar |
| Min size | 800 × 600 px | Below this, hide sidebar |
| Background | `surface` token (opaque pane) | `look-and-feel.md` §8 e0 |
| Sidebar width | 280 px (BL9752, was 240) | Left panel for mini-cal + calendar list; 8 px card margins/padding, 32 px mini cells, callout dates/names, body week numbers, title3 headings |
| Sidebar divider | 1 px `divider` vertical line | `look-and-feel.md` §6 |
| Toolbar height | 44 px | Below title bar; contains view switcher + nav |
| View switcher | 3 segmented tabs (Month / Week / Day), each 80 × 32 px, `md` radius, `selected` fill on active | `look-and-feel.md` §4 persistent selection |
| Nav arrows | 28 × 28 hit targets, 18 × 18 icon, flanking the month/year headline | `look-and-feel.md` §1.3 button sizing |
| Month/year label | `headline` (13/20, weight 600), `text_primary`, centred in toolbar | `look-and-feel.md` §5 |

#### Month view grid

| Property | Value | Source |
|---|---|---|
| Column count | 7 | Standard week |
| Day header row height | 28 px | `look-and-feel.md` §6 `row` |
| Day header text | `caption` (12/16), `text_muted`, uppercase, +8 % tracking | `look-and-feel.md` §5 `overline` style applied to day names |
| Day cell size | Fluid; minimum 100 × 100 px | Grid divides available width equally |
| Day number | `body` (13/18), `text_primary`; today = `accent` filled circle (28 × 28 px) behind number | `look-and-feel.md` §2.4 calendar convention |
| Selected day | `selected` fill behind cell content | `look-and-feel.md` §4 |
| Event chip | Height 20 px, radius `xs` (4 px), left-aligned 4 px inset from cell edge; background = calendar colour at 20 % alpha, text `body` truncated | Derived from `look-and-feel.md` §6 `space.1` inset |
| Event chip hover | `hover` fill overlay | `look-and-feel.md` §4 |
| Overflow indicator | `caption` "+N more" in `text_muted` when > 3 events | `look-and-feel.md` §5 |

#### Week view

| Property | Value | Source |
|---|---|---|
| Time gutter width | 64 px | Left column for hour labels |
| Hour label | `caption` (12/16), `text_muted`, right-aligned, baseline on the hour line | `look-and-feel.md` §5 |
| Hour row height | 64 px | Per-hour slot |
| Current-time indicator | 1 px `danger` horizontal line spanning all columns, with 6 px dot at left edge | Status-by-shape rule `look-and-feel.md` §5 |
| Event block | Radius `sm` (6 px), 4 px horizontal inset from column edge, min-height 24 px; background = calendar colour at 25 % alpha, 1 px left border in full calendar colour | `look-and-feel.md` §7 radii |

#### Day view

Same as week view but single column; event blocks may overlap with 4 px vertical offset per concurrent event, max 3 visible then "+N more" chip.

### 1.2 Event editor popover (BL2884)

| Property | Value | Source |
|---|---|---|
| Size | 400 × 480 px | Task requirement |
| Container | `material.popover` glass, radius `xl` (20 px), elevation e2 | `look-and-feel.md` §2, §7, §8; `depth-text-glass-rev1.md` §2.1 |
| Padding | 16 px all sides | `look-and-feel.md` §6 `space.4` |
| Title field | `headline` input, full width, 36 px height, `md` radius, `border` stroke | `look-and-feel.md` §6 `row`, §7 |
| Datetime pickers | Two rows (Start / End), each 36 px height, `md` radius; time uses tabular-nums `body` | `look-and-feel.md` §0, §7 |
| Location field | `body` input, 36 px height | Same as above |
| Description field | Multi-line `body` input, min-height 72 px, `md` radius | `look-and-feel.md` §7 |
| Calendar selector | Dropdown trigger 36 px height, shows colour dot (12 px) + calendar name | `look-and-feel.md` §6 `row` |
| Recurrence row | Label `body` + dropdown trigger 36 px; options: None / Daily / Weekly / Monthly / Yearly | `look-and-feel.md` §5, §6 |
| Recurrence end | Sub-row appears when recurrence ≠ None: radio "After N occurrences" (number input 64 px wide) or "On date" (date picker); both `caption` labels | `look-and-feel.md` §5 |
| Conflict banner | Full-width inside popover, 36 px height, `warning` background at 15 % alpha, `warning` left border 3 px, icon 18 px + `body` text listing overlapping event titles; appears above Save button | Yellow/warning per task; dimensions from `look-and-feel.md` §6 `row` |
| Action buttons | Save (filled `accent` + `accent_fg`, 36 × 80 px, `md` radius) and Cancel (ghost, `text_action` label, same size); right-aligned, 8 px gap | `look-and-feel.md` §4 primary action; `depth-text-glass-rev1.md` §3.1 ghost label |
| Button row margin-top | 16 px from last field | `look-and-feel.md` §6 `space.4` |

### 1.3 .ics import preview dialog (BL2886)

| Property | Value | Source |
|---|---|---|
| Container | Dialog, radius `xl` (20 px), elevation e4, opaque `surface` background | `look-and-feel.md` §7, §8 |
| Size | 560 × 480 px | Fits preview list |
| Header | `title3` (18/24, weight 650) "Import events", 16 px top padding | `look-and-feel.md` §5 |
| Summary row | `body` "42 events, 1 Jan – 28 Feb 2027", `text_secondary`, 8 px below header | `look-and-feel.md` §5, §6 `space.2` |
| Preview list | Scrollable area, each row 36 px, checkbox (18 × 18, `xs` radius) + `body` title + `caption` date; duplicate UID rows show `warning` icon | `look-and-feel.md` §6 `row`, §7 |
| Duplicate policy | Segmented control (Skip / Update / Ask), 36 px height, `md` radius, above list | `look-and-feel.md` §7 |
| Progress bar | 6 px height, `pill` radius, `accent` fill on `border` track, full width minus padding; appears during import with `caption` "Importing 12/42…" below | `look-and-feel.md` §7 pill, §5 caption |
| Footer buttons | Import (filled `accent`) and Cancel (ghost `text_action`), right-aligned, 8 px gap, 16 px bottom padding | `look-and-feel.md` §4, §6 `space.4` |

### 1.4 Recurring-edit dialog (BL2887)

| Property | Value | Source |
|---|---|---|
| Container | Dialog, radius `xl` (20 px), elevation e4, opaque `surface` | `look-and-feel.md` §7, §8 |
| Size | 360 × 240 px | Compact choice dialog |
| Header | `title3` "Edit recurring event", 16 px top padding | `look-and-feel.md` §5 |
| Radio group | Three options stacked vertically, 36 px row height each, 8 px gap: "This occurrence" / "All future" / "All occurrences"; radio circle 18 px, label `body` | `look-and-feel.md` §6 `row`, §6 `space.2` |
| Footer | OK (filled `accent`) and Cancel (ghost `text_action`), right-aligned | `look-and-feel.md` §4 |

### 1.5 Reminder notification (BL2885)

Uses the system notification style from `installer-and-notifications.md` §4, rendered with `material.notification`.

| Property | Value | Source |
|---|---|---|
| Container | `material.notification` glass, radius `lg` (14 px), elevation e3 | `look-and-feel.md` §8; `depth-text-glass-rev1.md` §2.1 |
| Width | 360 px | Standard notification width |
| Padding | 12 px | `look-and-feel.md` §6 `card_pad` |
| Icon | Calendar icon 24 × 24 px, `accent` fill | App identity |
| Title | `headline` event title, `text_primary` | `look-and-feel.md` §5 |
| Body | `body` "Today 14:00 · Conference Room A", `text_secondary` | `look-and-feel.md` §5 |
| Action button | "Snooze 15 min" ghost button, `text_action` label, 28 px height, `sm` radius, right-aligned | `depth-text-glass-rev1.md` §3.1; `look-and-feel.md` §4 |
| Dismiss | Swipe-right or × button 28 × 28 px top-right | Shell notification convention |

---

## 2. Clock app

### 2.1 Main window

| Property | Value | Source |
|---|---|---|
| Default size | 480 × 640 px | Tall portrait for lists |
| Min size | 400 × 480 px | |
| Background | `surface` token (opaque pane) | `look-and-feel.md` §8 e0 |
| Tab bar | 4 tabs (World / Alarms / Timers / Stopwatch), each fluid width, 44 px height, `headline` label, active = `accent` underline 2 px + `text_primary`, inactive = `text_muted` | `look-and-feel.md` §4 persistent selection, §5 |
| Content area padding | 16 px | `look-and-feel.md` §6 `space.4` |

### 2.2 World clock tab (BL2888)

| Property | Value | Source |
|---|---|---|
| Row height | 72 px | Accommodates 64 px dial + padding |
| Row layout | Left: city name `body` `text_primary` + UTC offset `caption_mono` `text_muted`; Right: analog dial 64 × 64 px | Task requirement |
| Analog dial | 64 × 64 px circle, 1 px `border` stroke, hour markers 2 px × 6 px at 12/3/6/9, minute hand 2 px × 28 px `text_primary`, hour hand 3 px × 20 px `text_primary`, centre dot 4 px `accent` | Derived from `look-and-feel.md` §5, §7 |
| Local time row | Always first, pinned, no drag handle; `headline` for time display | Task requirement |
| Add button | "+" icon button 28 × 28 px top-right of tab, opens timezone picker | `look-and-feel.md` §1.3 button sizing |
| Drag reorder | Grip icon 18 × 18 px left of city name, `text_muted`, visible on hover | `look-and-feel.md` §4 |
| Row separator | 1 px `divider` at bottom of each row except last | `look-and-feel.md` §6 |

### 2.3 Timezone picker (BL2892)

| Property | Value | Source |
|---|---|---|
| Container | Popover, `material.popover`, radius `xl` (20 px), elevation e2 | `look-and-feel.md` §2, §7 |
| Size | 360 × 400 px | Fits search + results |
| Search field | Pill shape (`pill` radius), 36 px height, auto-focused, `body` placeholder "Search city or zone" | `look-and-feel.md` §2.2, §7 |
| Recent chips | Horizontal row below search, 28 px height chips, `sm` radius, `hover` fill on hover, `body` label, 4 px gap, scrollable | `look-and-feel.md` §7 sm, §6 `space.1` |
| Results list | Each row 44 px, `body` zone name + `caption` local time + `caption_mono` UTC offset; hover = `hover` fill; selected = `selected` fill | `look-and-feel.md` §4, §5 |
| Fuzzy match highlight | Matched substring in `text_action` weight 600 | `depth-text-glass-rev1.md` §3.1 emphasis level |

### 2.4 Alarms tab (BL2889)

#### Alarm list

| Property | Value | Source |
|---|---|---|
| Row height | 64 px | Accommodates time + toggle |
| Time display | `figure` (32/36, weight 500) tabular-nums, `text_primary` | `look-and-feel.md` §5 |
| Label | `caption` below time, `text_muted` | `look-and-feel.md` §5 |
| Toggle switch | 40 × 22 px pill track, 18 px white knob, right-aligned; on = `accent` track, off = `muted` track | `look-and-feel.md` Controls section |
| Row separator | 1 px `divider` | `look-and-feel.md` §6 |
| Add button | "+" icon button 28 × 28 px top-right | Same as world clock |

#### Alarm editor popover

| Property | Value | Source |
|---|---|---|
| Container | Popover, `material.popover`, radius `xl` (20 px), elevation e2 | `look-and-feel.md` §2, §7 |
| Size | 360 × 420 px | Fits all fields |
| Time picker | Large `display` (40/44, weight 500) HH:MM centred, tabular-nums, 80 px height area | `look-and-feel.md` §5 |
| Repeat days | 7 circular toggles (Mon–Sun), each 32 × 32 px, `sm` radius, active = `accent` fill + white label, inactive = `border` stroke + `text_muted` label, 4 px gap | `look-and-feel.md` §7 sm, §6 `space.1` |
| Snooze selector | Dropdown 36 px height, options 5/10/15/30 min, `body` label | `look-and-feel.md` §6 `row` |
| Tone selector | Dropdown 36 px height, `body` label, preview icon 18 px | Same |
| Label field | `body` input, 36 px height | Same |
| Footer | Save (filled `accent`) + Cancel (ghost `text_action`), right-aligned | `look-and-feel.md` §4 |

#### Fullscreen alarm (firing)

| Property | Value | Source |
|---|---|---|
| Overlay | Full-screen, `surface` background at 95 % opacity, elevation e4 | `look-and-feel.md` §8 |
| Time display | `display` (40/44, weight 500) tabular-nums, centred, `text_primary` | `look-and-feel.md` §5 |
| Label | `title2` (20/26, weight 600) below time, `text_secondary` | `look-and-feel.md` §5 |
| Dismiss button | Filled `accent`, 48 × 160 px, `md` radius, `headline` label, centred | `look-and-feel.md` §4 primary action, §7 |
| Snooze button | Ghost `text_action`, 48 × 160 px, `md` radius, `headline` label, 16 px below Dismiss | `depth-text-glass-rev1.md` §3.1, `look-and-feel.md` §6 `space.4` |

### 2.5 Timers tab (BL2890)

| Property | Value | Source |
|---|---|---|
| Timer card | 200 × 200 px, `lg` radius (14 px), `surface` background, 1 px `border`, 16 px gap between cards | `look-and-feel.md` §7, §6 `space.4` |
| Countdown display | `figure`-derived 48 px tabular-nums, weight 500, centred, `text_primary` | Task requirement; base from `look-and-feel.md` §5 |
| Progress ring | 6 px stroke, `accent` colour, circular, outer diameter 160 px, centred in card; unfilled portion = `border` token at 30 % alpha | Task requirement; `look-and-feel.md` §4 accent usage |
| Pause/Resume button | 36 × 36 px circle, `md` radius, ghost style, centred below display | `look-and-feel.md` §7 |
| Preset buttons | Row of 5 pills (1/3/5/10/30 min), each 48 × 28 px, `pill` radius, `hover` fill, `caption` label, 4 px gap, centred below card | `look-and-feel.md` §7 pill, §5 caption |
| Complete state | Ring turns `success` (or `accent` pulsing), notification fires | Status never colour alone: ring + notification `look-and-feel.md` §5 |
| Add button | "+" icon button 28 × 28 px top-right of tab content area, 16 px right inset, ghost `text_action`, `md` radius hover | design-icons2 ruling §2.2; `look-and-feel.md` §1.3 |
| Add button focus | 2-colour ring per `focus-ring-and-rulings.md` §2.1–2.2 | design-icons2 ruling §2.2 |
| New timer default | Last-used duration; 5 min on first use | design-icons2 ruling §2.2 |
| New timer initial state | Paused, full countdown visible, progress ring at 100 % | design-icons2 ruling §2.2 |
| Keyboard shortcut | `Ctrl+N` creates new timer while tab is focused | design-icons2 ruling §2.2 |
| Preset strip scope | Per-card, centred below each timer card | design-icons2 ruling §2.2 (supersedes earlier global-strip reading) |

### 2.6 Stopwatch tab (BL2891)

| Property | Value | Source |
|---|---|---|
| Main display | Mono font 56 px, tabular-nums, weight 400, MM:SS.cc format, centred, `text_primary` | Task requirement; mono from `look-and-feel.md` §5 |
| Display area height | 80 px | Clearance for 56 px type |
| Lap / Split button | 48 × 120 px, `md` radius, filled `accent` + `accent_fg`; Reset button same size, ghost `text_action`; side by side, 8 px gap, centred | `look-and-feel.md` §4, §6 `space.2` |
| Lap list | Below buttons, full width, each row 36 px: index `caption_mono` (32 px wide), split delta `body` tabular-nums, cumulative `body` tabular-nums `text_muted`; alternating rows use `hover` at 50 % alpha for readability | `look-and-feel.md` §5, §6 `row` |
| Export button | Ghost `text_action`, `caption` "Copy CSV", right-aligned above lap list | `depth-text-glass-rev1.md` §3.1 |

---

## 3. Files grid tile correction

The earlier ruling incorrectly applied launcher tile dimensions (72 × 88 px) to the
Files grid. The Files grid uses its own tile sizes. Medium is confirmed at 160 × 110 px
with a 48 px icon. Small and Large are derived proportionally, maintaining the
~1.45:1 aspect ratio and icon-to-tile scaling.

| Size | Tile (w × h) | Icon | Notes |
|---|---|---|---|
| Small | 120 × 84 px | 36 px | For dense views; icon ≈ 30 % of tile width |
| Medium | 160 × 110 px | 48 px | Confirmed baseline; icon = 30 % of tile width |
| Large | 200 × 138 px | 64 px | Larger than Medium per correction; icon = 32 % of tile width |

All tiles use `md` radius (10 px) per `look-and-feel.md` §7. Label is `caption`
(12/16) centred below icon, truncating with ellipsis. Hover uses `hover` fill
behind the tile. Selection uses `selected` fill + 2 px `focus_ring_outer` /
1 px `focus_ring_inner` ring on keyboard focus per `focus-ring-and-rulings.md` §2.2.

---

## 4. Motion

All transitions use `standard` cubic-bezier(0.2, 0.8, 0.2, 1) unless noted.

| Transition | Duration | Source |
|---|---|---|
| Popover open/close | 140 ms / 80 ms | `look-and-feel.md` §9 fast/instant |
| Tab switch crossfade | 140 ms | `look-and-feel.md` §9 fast |
| Hover fill | 140 ms | `look-and-feel.md` §4 |
| Press feedback | 80 ms | `look-and-feel.md` §4 |
| Timer ring animation | Continuous linear | Not a shell motion token |
| Stopwatch digit update | Instant | No transition on numeric change |
| Dialog enter | 360 ms slow, scale 0.96 → 1.0 | `look-and-feel.md` §9 |
| Notification slide-in | 220 ms base | `look-and-feel.md` §9 |

Respect `prefers-reduced-motion`: all durations become 0 ms (`look-and-feel.md` §9).

---

## 5. Accessibility

- All body text ≥ 4.5:1 contrast on its surface (`look-and-feel.md` §5).
- Status never conveyed by colour alone: conflict banner has icon + text; timer
  complete fires notification + sound; alarm fullscreen has large text labels
  (`look-and-feel.md` §5).
- All interactive elements have ≥ 28 × 28 px pointer target (`look-and-feel.md` §6).
- Keyboard focus visible via 2-colour ring on all controls (`focus-ring-and-rulings.md` §2).
- Tabular-nums on all numeric displays to prevent jitter (`look-and-feel.md` §0).
- Indic scripts: line-height multiplied by script factor, min 13 px, no letter-spacing
  (`look-and-feel.md` §11).