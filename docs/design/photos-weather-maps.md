# Sankasi OS — Photos, Weather & Maps Window Spec

Dark theme (Obsidian Black). All values are logical pixels at scale 2. Every value cites its source section. No gloss, no glare; depth from shadows and blur only (`depth-text-glass-rev1.md` preamble). Motion uses only `look-and-feel.md` §9 durations (80/140/220/360 ms, standard cubic-bezier(0.2, 0.8, 0.2, 1), Reduce Motion = 0 ms); no springs.

---

## Part 1 — Photos

### 1.1 Window chrome

| Property | Value | Source |
|---|---|---|
| Title bar height | 28 px | `look-and-feel.md` §3 |
| Title bar background | `title_bar` token, SSD frost: blur 32 px, sat 0.65, tint α 0.72, noise α 0.010 luminance-only | `depth-text-glass-rev1.md` §2.1; `look-and-feel.md` §3 |
| Traffic-light controls | 12 px diameter, 8 px gap (20 px c-to-c), 20 px hit inset; close `#FF5F57`, minimise `#FEBC2E`, maximise `#28C840` (BL9984 macOS set); icons 8 px white 90 % on hover/focus | `look-and-feel.md` §3.1 |
| Active window border | 1 px `border` outline | `look-and-feel.md` §3.3 |
| Active elevation | e4: (1/2/0.22, 4/8/0.16, 16/32/0.30, 40/80/0.32) | `look-and-feel.md` §8 |
| Corner radius | `lg` = 14 px, squircle smoothing 0.6 | `look-and-feel.md` §7 |
| App identity | Top bar centre: `Photos — Sankasi OS` (headline 13/20 weight 600, `text_primary`); no app name in window title bar | `look-and-feel.md` §1.2, §3.2, WN1 |
| Default size | 1200 × 800 px logical | Accommodates sidebar + grid comfortably |

### 1.2 Sidebar

| Property | Value | Source |
|---|---|---|
| Width | 240 px | Consistent with Settings sidebar convention |
| Background | `surface` token (`#1A1D23`) — opaque pane | `depth-text-glass-rev1.md` §3.1 |
| Right edge | 1 px `divider` at 40 % opacity | `look-and-feel.md` §1 hairline convention |
| Padding | 16 px horizontal, 12 px vertical top | `space.4`, `section_gap` (`look-and-feel.md` §6) |
| Items | Library, Albums, Favourites, Recently Deleted, Imports — vertical list | Rows BL2878, BL3011 |
| Row height | 36 px | `look-and-feel.md` §2.4 list row convention |
| Row icon | 18 px leading slot, `text_secondary` resting, `text_primary` active | `look-and-feel.md` §2.3 |
| Row label | `body` 13 px / 18 px weight 400, `text_primary` | `look-and-feel.md` §5 |
| Active row | `selected` fill, radius `md` = 10 px | `look-and-feel.md` §4, §7; BL3011 |
| Hover | `hover` fill, radius `md`, 140 ms standard ease | `look-and-feel.md` §4, §9 (fast) |
| Transition on album click | Grid content cross-fades over 220 ms standard ease | `look-and-feel.md` §9 (base); BL3011 |
| Context menu (right-click) | Rename / Delete; popover per `look-and-feel.md` §2 | BL3011 |
| Focus ring | 2-colour: 1 px `focus_ring_outer` `#FFFFFF` + 1 px `focus_ring_inner` `#0A1828`, radius = element radius − 1 px (min 2 px) | `focus-ring-and-rulings.md` §2.1–2.2 |

### 1.3 Library grid (date-grouped)

| Property | Value | Source |
|---|---|---|
| Tile size (desktop) | 120 × 120 px | BL2878 |
| Tile size (mobile-width < 600 px) | 80 × 80 px | BL2878 |
| Gap | 4 px | BL2878 |
| Section header | `title3` 18 px / 24 px weight 650, `text_primary`, e.g. "November 28, 2026" | BL2878; `look-and-feel.md` §5 |
| Header spacing | 24 px above first tile of section, 12 px below header to tiles | `space.6`, `section_gap` (`look-and-feel.md` §6) |
| Lazy loading | 2-screen prefetch; no tile pop-in within viewport | BL2878 |
| Selection mode trigger | Long-press or Ctrl+click | BL2878 |
| Selection overlay | Checkmark icon 24 px, `accent` filled circle background 32 px, bottom-right corner of tile | BL2878; `look-and-feel.md` §4 primary action |
| Empty state | 120 × 120 px centred line icon `text_muted` + `title3` heading + ghost button "Import photos" (`text_action` label) | BL2878; `depth-text-glass-rev1.md` §3.3 |
| Content area | Right of sidebar, full remaining width, scrolls vertically | Derived |

### 1.4 Album grid and album detail

| Property | Value | Source |
|---|---|---|
| Album thumbnail | 160 × 160 px, radius `md` = 10 px | Card tile convention; `look-and-feel.md` §7 |
| Album label | `body` 13 px weight 500, `text_primary`, centred below thumbnail | `look-and-feel.md` §5 |
| Album count | `caption` 12 px `text_muted` below label | `look-and-feel.md` §5 |
| Grid gap | 16 px horizontal, 24 px vertical | `space.4`, `space.6` |
| Album detail view | Same tile layout as library grid (§1.3) but filtered to album contents; header shows album name in `title2` 20 px / 26 px weight 600 | `look-and-feel.md` §5; BL3011 |
| Back navigation | Breadcrumb or back arrow in toolbar area, `text_action` label | `depth-text-glass-rev1.md` §3.3 |

### 1.5 Import sheet

| Property | Value | Source |
|---|---|---|
| Trigger | Import button in toolbar opens file portal filtered to `image/*` | BL3013 |
| Progress bar | Height 4 px, `accent` fill on `border` track, radius `pill` | `look-and-feel.md` §7 pill; BL3013 |
| Progress animation | Bar fill steps use instant token (80 ms) | BL3013; `look-and-feel.md` §9 |
| Duplicate handling | SHA-256 match skips silently; no visual feedback for skipped files | BL3013 |
| Destination | `~/Pictures/Photos/<YYYY-MM>/` | BL3013 |

### 1.6 Share sheet

| Property | Value | Source |
|---|---|---|
| Container | `material.popover`: blur 18 px, sat 0.95, tint α 0.68 dark, noise α 0.014 luminance-only | `depth-text-glass-rev1.md` §2.1 |
| Size | 360 × 400 px | BL2882 |
| Radius | `md` = 10 px | `look-and-feel.md` §7; §2 popover |
| Elevation | e2: (1/2/0.36, 6/14/0.26) | `look-and-feel.md` §8 |
| Preview thumbnail | 120 × 120 px centred at top, radius `md` | BL2882 |
| Selected items count | `body` 13 px `text_primary`, e.g. "3 items" | BL2882 |
| Share targets list | Vertical rows 36 px tall, leading icon 18 px, label `body` | `look-and-feel.md` §2.4 |
| Cancellation | Dismiss with 150 ms fade (between fast 140 ms and base 220 ms; closest valid token is fast 140 ms) | BL2882; `look-and-feel.md` §9 |
| Enter animation | 140 ms standard ease translateY −4 → 0, opacity 0 → 1 | `look-and-feel.md` §2, §9 (fast) |

### 1.7 Image Viewer hand-off (BL3012)

| Property | Value | Source |
|---|---|---|
| Trigger | Double-click library thumbnail | BL3012 |
| Process spawn | `sankasi-image-viewer --origin=<photo-uri>` | BL3012; `viewer-camera.md` §1.3 |
| Viewer open animation | Scale 0.96 → 1.0 over 360 ms standard ease (slow token) | BL3012; `look-and-feel.md` §9 |
| Zoom-from-thumbnail | 200 ms ±30 ms standard ease, origin = thumbnail bounding rect | `viewer-camera.md` §1.3; BL2879 |
| Close behaviour | Focus returns to Photos with same thumbnail selected | BL3012 |
| Viewer info panel | 240 px right panel, slides in 220 ms standard ease (base) | `viewer-camera.md` §1.5.2; `look-and-feel.md` §9 |

### 1.8 Delete confirmation

| Property | Value | Source |
|---|---|---|
| Dialog enter | 360 ms standard ease (slow) | BL3014; `look-and-feel.md` §9 |
| Undo toast duration | 5 s | BL3014 |
| Undo dismiss | Instant 80 ms | BL3014; `look-and-feel.md` §9 |
| Trash destination | `~/.local/share/Trash/files/` with `.trashinfo` metadata | BL3014 |

---

## Part 2 — Weather

### 2.1 Window chrome

Identical to Photos §1.1 except:
- Top bar centre: `Weather — Sankasi OS`
- Default size: 1000 × 700 px logical

### 2.2 Saved-locations sidebar

| Property | Value | Source |
|---|---|---|
| Width | 220 px | Narrower than Photos sidebar; weather has fewer nav items |
| Background | `surface` token (`#1A1D23`) — opaque pane | `depth-text-glass-rev1.md` §3.1 |
| Right edge | 1 px `divider` at 40 % opacity | `look-and-feel.md` §1 |
| Location search field | Pill shape, `search` radius (`pill` = 999 px), height 32 px, `border` stroke, `text_primary` input, placeholder `text_muted` | `look-and-feel.md` §2.2, §7 |
| Saved locations list | Vertical rows 36 px tall, city name `body` 13 px `text_primary`, "Auto" or "Manual" badge `caption` 12 px `text_muted` | BL2893; `look-and-feel.md` §5 |
| Active location | `selected` fill, radius `md` = 10 px | `look-and-feel.md` §4, §7 |
| Location change refresh | 300 ms skeleton loading state (between base 220 ms and slow 360 ms; closest valid token is base 220 ms) | BL2893; `look-and-feel.md` §9 |

### 2.3 Current-conditions hero

| Property | Value | Source |
|---|---|---|
| Temperature | `display` 40 px / 44 px weight 500, `text_primary` | BL3050; `look-and-feel.md` §5 |
| Condition phrase | `title3` 18 px / 24 px weight 650, `text_secondary` | BL3050; `look-and-feel.md` §5 |
| High / low | `body` 13 px / 18 px weight 400, `text_muted` | BL3050; `look-and-feel.md` §5 |
| Weather icon | 64 × 64 px, tinted with `accent` token | BL3050 |
| Layout | Centred vertically in top half of content area | BL3050 |
| Stale-data indicator | `caption` 11 px / 16 px italic `text_muted`, e.g. "Updated 3h ago"; appears when cached data > 2 h old | BL3053 |

### 2.4 Hourly forecast strip

| Property | Value | Source |
|---|---|---|
| Card size | 72 px wide × 96 px tall | BL3051 |
| Card radius | `md` = 10 px | BL3051; `look-and-feel.md` §7 |
| Card background | `surface.elevated` (e1: 1/1/0.12, 2/6/0.08) | BL3051; `look-and-feel.md` §8 |
| Time label | `caption` 12 px / 16 px (note: BL3051 says 11/16 but `look-and-feel.md` §5 caption is 12/16; using spec token 12/16), `text_muted` | BL3051; `look-and-feel.md` §5 |
| Temperature | `body` 13 px / 18 px weight 600, `text_primary` | BL3051; `look-and-feel.md` §5 |
| Condition icon | 24 px | BL3051 |
| Current hour highlight | 2 px `accent` border | BL3051 |
| Highlight shift animation | Border colour transitions over 140 ms standard ease (fast) | BL3051; `look-and-feel.md` §9 |
| Scroll | Horizontal, platform physics momentum | BL3051 |
| Strip position | Below hero, full content width, 24 px vertical gap from hero | `space.6` |

### 2.5 Ten-day forecast list

| Property | Value | Source |
|---|---|---|
| Row height | 48 px | BL3052 |
| Day name | `body` 13 px / 18 px weight 500, `text_primary` | BL3052; `look-and-feel.md` §5 |
| Condition icon | 20 px | BL3052 |
| High / low temps | `body` 13 px / 18 px, right-aligned, `text_secondary` | BL3052 |
| Divider | 1 px `border` token between rows | BL3052 |
| Expanded row | Precipitation % and wind details; expands over 220 ms standard ease (base) | BL3052; `look-and-feel.md` §9 |
| List position | Below hourly strip, 24 px gap | `space.6` |

### 2.6 Units toggle

| Property | Value | Source |
|---|---|---|
| Control type | Segmented control | BL3082 |
| Height | 32 px | BL3082 |
| Radius | `pill` = 999 px | BL3082; `look-and-feel.md` §7 |
| Selected segment | `accent` fill, `accent_fg` text | BL3082; `look-and-feel.md` §4 |
| Unselected segment | Transparent fill, `text_secondary` text | BL3082 |
| Position | Settings header area or toolbar | BL3082 |
| Value update | Instant, no animation | BL3082 |
| Conversion | Temperature: standard formula; wind: exact factor 1.60934 | BL2895 |

### 2.7 Location-permission prompt state

| Property | Value | Source |
|---|---|---|
| Icon | 64 × 64 px location-pin-with-question, `text_muted` | Status icon convention |
| Heading | `title3` 18 px / 24 px weight 650, `text_primary`, "Allow location access?" | BL2893; `look-and-feel.md` §5 |
| Body | `body` 13 px / 18 px, `text_secondary`, explains geoclue2 accuracy ≤ 1 km | BL2893 |
| Actions | Filled button "Allow" (`accent` fill + `accent_fg`) + ghost button "Choose manually" (`text_action` label) | `look-and-feel.md` §4; `depth-text-glass-rev1.md` §3.3 |
| Layout | Centred in content area | — |

### 2.8 Offline / cached banner with retry

| Property | Value | Source |
|---|---|---|
| Banner position | Top of content area, full width | BL2896, BL3005 |
| Banner background | `surface_glass` with `warning` tint for alert state; `surface` for offline overlay | BL2896 |
| Banner text | `body` 13 px `text_primary`, e.g. "Offline — showing last update {timestamp}" | BL2896 |
| Retry button | `accent` fill, 32 px height, `md` radius, label "Retry" | BL3005; `look-and-feel.md` §4 |
| Cached data behind overlay | Opacity 0.5 (greyed) | BL3005 |
| Overlay heading | `title3` 18 px / 24 px weight 650, `text_primary`, "Can't reach weather service" | BL3005 |
| Overlay body | `body` 13 px / 18 px, `text_secondary`, "Last updated: <timestamp>" | BL3005 |
| Retry success | Overlay fades out 220 ms standard ease (base; closest valid token to row's 200 ms) | BL3005; `look-and-feel.md` §9 |
| Cache TTL | 24 h; beyond shows "Data too old" with retry | BL2896 |
| Timestamp format | Relative ("2 hours ago") if < 24 h, absolute otherwise | BL3005 |

---

## Part 3 — Maps

### 3.1 Window chrome

Identical to Photos §1.1 except:
- Top bar centre: `Maps — Sankasi OS`
- Default size: 1200 × 800 px logical

### 3.2 Map canvas

| Property | Value | Source |
|---|---|---|
| Background | `surface` token as base | BL3054 |
| Water bodies | `accent` at 20 % alpha | BL3054 |
| Parks | `success` at 15 % alpha | BL3054 |
| Roads | `border` token | BL3054 |
| Zoom levels | 3–18 | BL3054 |
| Zoom animation | 220 ms standard ease (base) camera transition | BL3054; `look-and-feel.md` §9 |
| Canvas area | Full window interior below title bar | Derived |

### 3.3 Zoom controls

| Property | Value | Source |
|---|---|---|
| Position | Bottom-right of canvas, 16 px from right, 16 px from bottom | `space.4`; consistent with viewer zoom placement |
| Layout | Vertical column: [+] [−], 4 px gap | `space.1` |
| Button size | 36 × 36 px hit target, radius `md` = 10 px | `look-and-feel.md` §6, §7 |
| Button style | Ghost: `border` stroke, `text_action` label | `depth-text-glass-rev1.md` §3.3 |
| Hover | `hover` fill, 140 ms standard ease | `look-and-feel.md` §4, §9 (fast) |
| Pressed | `selected` fill, instant 80 ms | `look-and-feel.md` §4 |
| Focus ring | 2-colour per `focus-ring-and-rulings.md` §2 | Keyboard only |

### 3.4 Search field and results list

| Property | Value | Source |
|---|---|---|
| Search field position | Top-left of canvas, 16 px from left, 16 px from top | `space.4` |
| Search field | Pill shape (`pill` radius), height 36 px, `border` stroke, 240 px width | `look-and-feel.md` §2.2, §7 |
| Results sheet | Bottom sheet overlaying map | BL3055 |
| Sheet height | 40 % viewport height | BL3055 |
| Sheet material | `material.sheet`: blur 18 px, sat 0.95, tint α 0.68 dark, noise α 0.014 luminance-only | `depth-text-glass-rev1.md` §2.1; BL3055 |
| Sheet radius | `xl` = 20 px top corners only | BL3055; `look-and-feel.md` §7 |
| Drag handle | 4 × 32 px `border` pill centred at top of sheet | BL3055 |
| Result row height | 56 px | BL3055 |
| Result icon | 24 px leading | BL3055 |
| Result name | `body` 13 px weight 500, `text_primary` | BL3055; `look-and-feel.md` §5 |
| Result address | `caption` 12 px `text_muted` | BL3055; `look-and-feel.md` §5 |
| Sheet slide-up | 360 ms standard ease (slow) | BL3055; `look-and-feel.md` §9 |
| Offline results label | `caption` 12 px `text_muted` below search field reading "Offline results" when offline | BL3006 |

### 3.5 Place pin and info card

| Property | Value | Source |
|---|---|---|
| Pin marker | 32 × 40 px teardrop shape | BL3056 |
| Pin fill | `accent` token | BL3056 |
| Pin stroke | 2 px `surface` token | BL3056 |
| Pin shadow | e2: (1/2/0.36, 6/14/0.26) | BL3056; `look-and-feel.md` §8 |
| Label bubble | Above pin, 8 px offset from pin tip | BL3056 |
| Label background | `surface.elevated` (e1) | BL3056 |
| Label radius | `sm` = 6 px | BL3056; `look-and-feel.md` §7 |
| Label text | `caption` 12 px / 16 px weight 600, `text_primary` | BL3056; `look-and-feel.md` §5 |
| Pin drop animation | Single bounce using crisp ease over 220 ms (base); no spring | BL3056; `look-and-feel.md` §9 |

### 3.6 Directions hand-off panel

| Property | Value | Source |
|---|---|---|
| Panel type | Route summary card overlaid on map or as bottom sheet | BL3057 |
| Distance & ETA | `body` 13 px `text_primary` | BL3057; `look-and-feel.md` §5 |
| Transport mode icons | 20 px each | BL3057 |
| Navigate button | `accent` fill, 32 px height, `md` radius, `accent_fg` label | BL3057; `look-and-feel.md` §4 |
| Handler | Launches external nav via `xdg-open` | BL3057 |
| Fallback | Error toast if no handler installed | BL3057 |
| Routing disabled offline | Toast "Routing requires connection" | BL3006 |

### 3.7 Offline-area download sheet

| Property | Value | Source |
|---|---|---|
| Sheet container | Same as search results sheet (§3.4): `material.sheet`, `xl` top radius, 360 ms slide-up | BL3058; `look-and-feel.md` §9 |
| Region list | Vertical rows, region name `body` 13 px `text_primary`, size `body` 13 px `text_secondary` | BL3058 |
| Download progress | Circular indicator 24 px diameter, `accent` stroke on `border` track, 3 px stroke width | BL3058 |
| Completed state | Checkmark icon `success` token, fades in 140 ms standard ease (fast) | BL3058; `look-and-feel.md` §9 |
| Progress rotation | Continuous; not a timed motion token (animation loop, not transition) | BL3058 |

### 3.8 Offline / cached tiles banner

| Property | Value | Source |
|---|---|---|
| Banner position | Top of canvas, full width, 40 px height | Consistent with Weather banner |
| Banner background | `surface` token, 1 px `border` bottom | Opaque status bar |
| Banner text | `body` 13 px `text_primary`, e.g. "Showing cached tiles" | BL3006 |
| Uncached area placeholder | Checkerboard pattern using `border` colour with centred `caption` 12 px `text_muted` "No cached tiles" | BL3006 |
| Online restoration | Seamless blend; no visible seam transition | BL3006 |

---

## Token reference (dark theme, Obsidian Black)

| Token | Value | Used by |
|---|---|---|
| `surface` | `#1A1D23` | Sidebar, canvas, panels |
| `surface.elevated` | e1 lift | Hourly cards, pin label |
| `title_bar` | Theme token | Window chrome |
| `text_primary` | `#F1F3F4` | Primary labels, values |
| `text_secondary` | Theme token | Secondary text, condition phrases |
| `text_muted` | Theme token | Captions, timestamps, placeholders |
| `text_action` | `#5A9FD4` | Ghost button labels (≥ 4.5:1 on surface) |
| `accent` | `#3569BD` | Filled buttons, selection, pin, icons |
| `accent_fg` | White | Filled button labels |
| `success` | Theme token | Parks tint, checkmarks |
| `warning` | Theme token | Alert banners |
| `danger` | Theme token | Destructive actions |
| `border` | Theme token | Dividers, strokes, roads |
| `divider` | Theme token @ 40 % | Panel separators |
| `hover` | Theme token | Hover fills |
| `selected` | Theme token | Active rows, segments |
| `focus_ring_outer` | `#FFFFFF` | Keyboard focus outer stroke |
| `focus_ring_inner` | `#0A1828` | Keyboard focus inner stroke |
| Radius `sm` | 6 px | Badges, pin label |
| Radius `md` | 10 px | Buttons, controls, cards, sidebar items |
| Radius `lg` | 14 px | Window corners |
| Radius `xl` | 20 px | Sheets, dialogs |
| Radius `pill` | 999 px | Search fields, toggles, progress |
| Elevation e1 | 1/1/0.12, 2/6/0.08 | Cards, thumbnails |
| Elevation e2 | 1/2/0.36, 6/14/0.26 | Popovers, pin shadow |
| Elevation e4 | 1/2/0.22, 4/8/0.16, 16/32/0.30, 40/80/0.32 | Active windows |
| Motion instant | 80 ms | Press feedback, undo dismiss |
| Motion fast | 140 ms | Hover, popover open, highlight shift, checkmark fade |
| Motion base | 220 ms | Album transition, info panel slide, zoom, retry fade |
| Motion slow | 360 ms | Window open, sheet slide-up, dialog enter |
| Material popover | Blur 18 px, sat 0.95, tint α 0.68, noise α 0.014 lum | Share sheet, results sheet |
| Material chrome | Blur 14 px, sat 1.0, tint α 0.72, noise α 0.012 lum | Top bar |
| SSD title bar | Blur 32 px, sat 0.65, tint α 0.72, noise α 0.010 lum | Window title bar |