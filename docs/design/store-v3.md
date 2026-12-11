# Sankasi OS — App Store Advanced Redesign Spec

**Date:** 2026-12-11
**Design request (10 Dec 9:40 PM):** "I do not like the App Store design, do an advanced design."
**Reference captures:** `./12-store.png`, `./12-store-grid.png` (current state: plain repetitive rows of same-size cards, generic summaries, source badges louder than app names).
**Target quality:** macOS App Store / modern Microsoft Store level, rendered entirely in Sankasi Liquid Glass.
**Governing specs:** `card-glass.md` (frosted card material), `owner-reference/liquid-glass.md` (shell glass aesthetic), `store-page-camera-mute-glyphs.md` §1 (app detail scroll/carousel), `look-and-feel.md`, `depth-text-glass-rev1.md`, `focus-ring-and-rulings.md`, `dark-elevation.md`.
**Status:** Draft for owner review. No code.

---

## 0. Design Principles

1. **Editorial, not catalog.** The store is a curated publication first and a package list second. Every screen has a point of view: featured apps tell stories, shelves are named and ordered, categories have colour and art.
2. **Hierarchy through size, not decoration.** Three card sizes (hero, medium, compact) create rhythm. Source badges never outrank app names. Ratings are stars, not numbers-in-badges.
3. **Liquid Glass as atmosphere, not obstacle.** Cards are frosted per `card-glass.md`; gutters are clear glass showing the wallpaper; the sidebar is a single frosted panel. Content is always readable at ≥ 4.5:1 against worst-case backdrop.
4. **Motion is calm and finite.** Only `instant` (80 ms), `fast` (140 ms), `base` (220 ms), `slow` (360 ms) from `look-and-feel.md` §9. No springs. Auto-advance uses cross-fade, never slide.
5. **Keyboard-first parity.** Every interactive element is focusable with 2-colour focus rings. Arrow keys navigate shelves and carousels. Enter activates. Esc exits overlays. Tab order follows visual reading order.
6. **Source is a choice, not a brand.** Debian, Flathub, and Sankasi are equal options in a picker on the detail page. On cards and shelves, source is secondary metadata in `text_secondary_on_glass`, never a coloured badge.

---

## 1. Materials and Tokens

### 1.1 Card material (all app cards, editorial cards, category tiles, sidebar)

Exact values from `card-glass.md` §1.1. Re-stated here so this spec is self-contained for builders:

| Parameter | Dark (Obsidian Black) | Light (Sankasi Silver) |
|---|---|---|
| Backdrop blur | 28 px | 24 px |
| Saturation | 1.5 | 1.3 |
| Tint colour | [18, 18, 24] | [240, 242, 246] |
| Tint opacity | 0.42 | 0.48 |
| Noise alpha | 0.018 | 0.014 |
| Rim highlight | 1 px inner, `text_primary` × 0.08 α | 1 px inner, `text_primary` × 0.10 α |
| Corner radius | 12 px (standard), 8 px (nested) | 12 px / 8 px |
| Outer shadow | e1 dark ([12,12,18], contact 1/2/0.18, ambient 4/12/0.16) | e1 light (contact 1/2/0.10, ambient 2/6/0.08) |
| Tint lift (dark only) | +0.028 linear relative to page luminance | — |

Runtime tint clamp: +0.02 steps, max +0.06 (`card-glass.md` §1.3). Local tint boost +0.08 (max total 0.58 dark / 0.62 light) triggers design-review flag (`card-glass.md` §4.2).

### 1.2 Clear gutters

From `card-glass.md` §2.1:

| Gutter | Width |
|---|---|
| Card-to-card horizontal / vertical | 8 px |
| Card-to-window-edge left/right | 12 px |
| Card-to-window-edge top | 8 px (below title bar) |
| Card-to-window-edge bottom | 12 px |
| Sidebar-to-content | 8 px |
| Nested card gutter | 6 px |

Window background between cards is zero-blur, zero-tint, zero-noise cached wallpaper (`card-glass.md` §2.2).

### 1.3 Sidebar material

The sidebar is a single frosted card spanning full height minus 8 px top / 12 px bottom margins. Same §1.1 parameters as content cards. Width: 220 px at 1×. Right edge forms one side of the 8 px sidebar-to-content gutter.

### 1.4 Typography scale (at 1×)

| Token | Size / line-height | Weight | Use |
|---|---|---|---|
| `hero_title` | 32 / 38 px | 700 | Hero carousel headline |
| `title1` | 24 / 30 px | 600 | Section shelf titles |
| `title2` | 20 / 26 px | 600 | App name on hero card, detail header |
| `title3` | 17 / 22 px | 600 | App name on medium card, editorial card title |
| `body` | 15 / 20 px | 400 | Taglines, descriptions, review text |
| `caption` | 13 / 16 px | 400 | Source, version, date, secondary metadata |
| `small` | 11 / 14 px | 400 | Permissions list items, footnote |

All body/caption text on frosted cards must meet ≥ 4.5:1 against worst-case bright wallpaper through card tint (`card-glass.md` §4.1). Large text (≥ 14 px bold or ≥ 18 px regular) ≥ 3.0:1.

### 1.5 Colour tokens (both themes)

Existing tokens reused: `text_primary`, `text_secondary_on_glass`, `text_link_on_glass`, `accent`, `accent_fg`, `focus_ring`, `selected`, `border`, `danger`, `success`.

New tokens required for this spec:

| Token | Dark value | Light value | Purpose |
|---|---|---|---|
| `store_hero_overlay` | #000000 @ 0.35 α | #FFFFFF @ 0.28 α | Gradient overlay behind hero text for contrast guarantee |
| `store_star_filled` | #F5C542 | #D4A017 | Rating star filled state |
| `store_star_empty` | `text_secondary_on_glass` @ 0.40 α | `text_secondary_on_glass` @ 0.35 α | Rating star empty state |
| `store_progress_track` | `text_secondary_on_glass` @ 0.20 α | `text_secondary_on_glass` @ 0.18 α | Install progress ring track |
| `store_progress_fill` | `accent` | `accent` | Install progress ring fill |
| `store_skeleton_base` | `text_primary` @ 0.06 α | `text_primary` @ 0.05 α | Loading skeleton shimmer base |
| `store_skeleton_shine` | `text_primary` @ 0.12 α | `text_primary` @ 0.10 α | Loading skeleton shimmer highlight |
| `store_category_art_<n>` | Per-category hue, sat 0.6, lum 0.45 dark / 0.55 light | Per-category hue, sat 0.5, lum 0.60 | Category tile background tint (see §6.4) |

### 1.6 Motion constants

| Name | Duration | Curve | Use |
|---|---|---|---|
| `instant` | 80 ms | crisp ease | Button press, icon swap, toast exit |
| `fast` | 140 ms | standard ease | Thumbnail cross-fade, hover state, filter apply |
| `base` | 220 ms | standard ease | Card hover rim/shadow transition, shelf scroll deceleration |
| `slow` | 360 ms | standard ease | Hero auto-advance cross-fade, full-screen viewer entry |

No springs. No velocity discontinuities. All transitions use these four durations only (`look-and-feel.md` §9).

---

## 2. Window Layout

### 2.1 Overall structure

```
┌──────────────────────────────────────────────────────────────────────────┐
│ 🏪 Store                                                    [─][□][×]   │ ← title bar (chrome, 36 px)
├──────────────────────────────────────────────────────────────────────────┤
│ ┌────────────┐ 8px ┌──────────────────────────────────────────────────┐ │
│ │            │      │                                                  │ │
│ │  SIDEBAR   │      │              CONTENT AREA                        │ │
│ │  CARD      │      │         (scrollable, clear glass bg)             │ │
│ │  (frosted, │      │                                                  │ │
│ │   220 px)  │      │   [hero / shelves / search / library / updates]  │ │
│ │            │      │                                                  │ │
│ │            │      │                                                  │ │
│ │            │      │                                                  │ │
│ │            │      │                                                  │ │
│ └────────────┘      └──────────────────────────────────────────────────┘ │
│ ↑12px L        ↑8px gutter                            ↑12px R           │
│ 8px top                                                                  │
│ 12px bottom                                                              │
└──────────────────────────────────────────────────────────────────────────┘
```

- Title bar: `material.chrome`, 36 px height. Traffic lights left. Window title centred or left-aligned per shell convention. Not a card.
- Sidebar: frosted card, 220 px wide, full content height minus margins. See §3.
- Content area: clear glass background (wallpaper visible). Contains whichever screen is active (Discover, Search, Library, Updates, Category, Detail). Vertically scrollable with overlay scrollbar (6 px, thumb radius 6 px, `border` @ 60% α, track transparent; appears on hover/scroll only, per `store-page-camera-mute-glyphs.md` §1.2).
- Minimum window width: 1024 px. Below this, sidebar collapses to icons-only (56 px) with tooltip labels. Below 768 px, sidebar becomes a bottom tab bar (out of scope for this desktop-first spec; noted for future mobile adaptation).

### 2.2 Content area padding

Content cards sit on the clear glass background with these margins from the content area edges:

| Edge | Margin |
|---|---|
| Top (below title bar zone) | 8 px |
| Bottom | 12 px |
| Left (from sidebar gutter) | 0 px (cards start flush with the 8 px gutter's right edge) |
| Right | 12 px |

Horizontal shelves (§5) extend edge-to-edge within the content area (left margin 0, right margin 12 px). The hero carousel (§4) also extends edge-to-edge.

---

## 3. Frosted Sidebar

### 3.1 Structure

The sidebar is a single frosted card (`card-glass.md` §1.1) containing navigation items in a vertical list. Internal padding: 12 px top, 12 px bottom, 12 px left, 12 px right.

### 3.2 Navigation items

| Item | Icon (24×24) | Label | Position |
|---|---|---|---|
| Discover | `compass` | Discover | Top group |
| Create | `palette` | Create | Top group |
| Work | `briefcase` | Work | Top group |
| Play | `gamepad` | Play | Top group |
| Develop | `code` | Develop | Top group |
| — | — | *8 px divider gap* | Separator |
| Categories | `grid-3x3` | Categories | Middle group |
| — | — | *8 px divider gap* | Separator |
| Updates | `arrow-down-circle` | Updates | Bottom group (with badge) |
| Library | `books` | Library | Bottom group |

### 3.3 Item dimensions and states

| Property | Value |
|---|---|
| Item height | 36 px |
| Item corner radius | 8 px |
| Icon size | 20 × 20 px, left-aligned, 12 px from item left edge |
| Label | `body` (15/20), weight 500, left-aligned, 8 px from icon right edge |
| Resting state | Transparent fill, `text_secondary_on_glass` label and icon |
| Hover | `selected` @ 0.10 α fill, `text_primary` label and icon, 120 ms ease-out |
| Active (current page) | `selected` @ 0.18 α fill, `accent` icon, `text_primary` label, 140 ms standard ease |
| Focus (keyboard) | 2 px inset `focus_ring`, ≥ 3:1 against card surface |
| Updates badge | 16 × 16 circle, `accent` fill, `accent_fg` number in `small` (11/14), positioned right-aligned within item, vertically centred. Hidden when count = 0. |

### 3.4 ASCII mockup

```
┌────────────────────┐
│                    │ ← 12 px top padding
│  [🧭] Discover     │ ← active: selected fill, accent icon
│  [🎨] Create       │
│  [💼] Work         │
│  [🎮] Play         │
│  [💻] Develop      │
│                    │ ← 8 px divider gap
│  [▦] Categories    │
│                    │ ← 8 px divider gap
│  [↓] Updates   ③  │ ← badge
│  [📚] Library      │
│                    │ ← 12 px bottom padding
└────────────────────┘
 220 px wide, frosted card
 12 px internal padding all sides
```

---

## 4. Discover Screen

The Discover screen is the default landing page. It is a single vertical scroll container composed of five sections in order: Hero Carousel → Editorial Stories → Horizontal Shelves → Category Tiles → Footer Spacer.

### 4.1 Hero Carousel

#### 4.1.1 Dimensions

| Property | Value |
|---|---|
| Height | 420 px (fixed) |
| Width | Full content area width (edge-to-edge) |
| Corner radius | 12 px (standard card) |
| Material | Frosted card (`card-glass.md` §1.1) with artwork as background image composited *under* the frost layer |
| Artwork treatment | Background image fills the card, blurred by the card's own 28/24 px blur. A gradient overlay (`store_hero_overlay`) runs from bottom (full opacity) to 60% height (zero opacity) to guarantee text contrast. |
| Content zone | Bottom-left aligned, 32 px left padding, 32 px bottom padding, max-width 560 px |

#### 4.1.2 Content elements (per slide)

| Element | Token | Notes |
|---|---|---|
| App icon | 64 × 64 px, radius 14 px (`lg`), e1 shadow | Positioned bottom-left of content zone |
| App name | `title2` (20/26), weight 600, `text_primary` | 16 px right of icon, baseline-aligned to icon centre |
| Tagline | `body` (15/20), `text_primary` | Below name, 4 px gap, max 2 lines, ellipsis overflow |
| Get button | `accent` fill, `accent_fg` label, 32 × height pill (radius = height/2), 88 px min-width, 32 px height | Right-aligned within content zone, vertically centred to icon/name block. States per §7.3. |

#### 4.1.3 Auto-advance and indicators

- Auto-advance interval: 6 seconds. Pauses on hover or keyboard focus within the carousel. Resumes 3 seconds after pointer leave or focus exit.
- Transition: cross-fade over `slow` (360 ms) standard ease. No slide, no parallax.
- Dot indicators: centred horizontally, 12 px above card bottom edge. Each dot: 6 × 6 px circle, 8 px gap. Inactive: `text_primary` @ 0.30 α. Active: `text_primary` @ 0.90 α, scale 1.3×. Transition: `fast` (140 ms).
- Dot hit target: 20 × 20 px invisible area around each dot for pointer interaction. Clicking a dot jumps to that slide (cross-fade).
- Keyboard: Left/Right arrows advance/retreat when carousel has focus. Tab moves focus into the Get button of the current slide.

#### 4.1.4 Slide count

Minimum 3, maximum 7 slides. Content sourced from editorial curation (not algorithmic). Each slide features a distinct app with unique artwork.

#### 4.1.5 ASCII mockup

```
┌─────────────────────────────────────────────────────────────────────┐
│                                                                     │
│                                              ● ○ ○ ○ ○             │ ← dots, 12px from bottom
│                                                                     │
│                                      ┌──────────┐                   │
│                                      │  ██████  │ ← Get button      │
│                                      └──────────┘                   │
│  ┌──────┐  App Name                                                │
│  │ ICON │  Tagline describing what this app does                   │
│  └──────┘                                                           │
│ ▸                                               ◂                   │ ← nav arrows (appear on hover/focus)
└─────────────────────────────────────────────────────────────────────┘
 420 px tall, full width, frosted card with artwork under frost
 Gradient overlay from bottom ensures text contrast
```

Navigation arrows: 32 × 32 px circles, `surface` @ 80% α fill, pill radius, chevron icon 18 × 18 `text_primary`. Hover: `hover` fill. Pressed: `selected` fill, `instant`. Hidden when ≤ 1 slide. Appear on hover or keyboard focus with `fast` fade.

### 4.2 Editorial Story Cards

#### 4.2.1 Layout

Below the hero carousel, separated by 24 px vertical gutter (clear glass). Displayed as a 2-column grid (on ≥ 1200 px content width) or single column (below). Each story card is a frosted card.

#### 4.2.2 Card dimensions

| Property | Value |
|---|---|
| Width | Flex, equal columns, 8 px horizontal gutter between columns |
| Height | 200 px (fixed) |
| Corner radius | 12 px |
| Internal padding | 20 px all sides |

#### 4.2.3 Content

| Element | Token | Notes |
|---|---|---|
| Story title | `title3` (17/22), weight 600, `text_primary` | Top-left, max 2 lines |
| Story excerpt | `caption` (13/16), `text_secondary_on_glass` | Below title, 6 px gap, max 3 lines |
| Featured app icon(s) | 32 × 32 px each, radius 8 px, 8 px gap between | Bottom-right cluster, up to 3 icons overlapping by −8 px (stacked) |
| Story category label | `small` (11/14), `accent`, uppercase tracking +0.5 px | Top-right corner |

#### 4.2.4 Interaction

Hover: rim α increases per `card-glass.md` §5.1. Click navigates to a story detail page (out of scope for this spec; treated as a future extension). Keyboard: entire card is a single focus target with 2 px inset ring.

#### 4.2.5 ASCII mockup

```
┌──────────────────────────────┐  8px  ┌──────────────────────────────┐
│ DESIGN                       │       │ PRODUCTIVITY                 │
│                              │       │                              │
│ Apps that redefine           │       │ Tools for deep work          │
│ how you think about          │       │ without distraction          │
│ colour and form              │       │                              │
│                              │       │                  [📊][📝][✏] │
│                     [🎨][🖌] │       │                              │
└──────────────────────────────┘       └──────────────────────────────┘
 200 px tall each, frosted cards, 2-column grid
```

### 4.3 Horizontal Shelves

Five named shelves appear below editorial stories, each separated by 24 px vertical gutter. Each shelf has a title row and a horizontally scrollable card strip.

#### 4.3.1 Shelf title row

| Element | Token | Notes |
|---|---|---|
| Title | `title1` (24/30), weight 600, `text_primary` | Left-aligned |
| "See all" link | `caption` (13/16), `text_link_on_glass` | Right-aligned, same baseline as title. Hover: underline. Click navigates to full list view. |
| Row height | 36 px | Vertical space for title + link |
| Bottom gap to card strip | 12 px | |

#### 4.3.2 Shelf names and content

| Shelf | Content source | Card size used |
|---|---|---|
| New and Updated | Apps updated in last 14 days, sorted by update date desc | Medium |
| Top Free | Download count ranking, free apps only | Medium |
| Essentials | Curated "must-have" list, editorially maintained | Medium |
| Made for Sankasi | Apps built natively for Sankasi OS / using Sankasi APIs | Medium |
| Windows Apps via VM | Apps packaged for Sankasi's Windows compatibility layer | Compact |

#### 4.3.3 Horizontal scroll behaviour

- Scroll container: horizontal, overflow hidden, snap to card leading edge.
- Scrollbar: none (horizontal shelves use edge-fade + arrow buttons, not visible scrollbars).
- Edge fade: 40 px gradient from card surface to transparent at left/right edges when content overflows in that direction. Uses `store_hero_overlay` token adapted to card tint.
- Arrow buttons: appear on hover or keyboard focus. 32 × 32 px circles, positioned vertically centred on the card strip, 4 px inset from content area edge. Same styling as hero arrows (§4.1.5). Click scrolls by one viewport width. Keyboard: Left/Right arrows when shelf has focus.
- Scroll snap: each card snaps to its leading edge. Partial cards are visible at the trailing edge to indicate more content.

#### 4.3.4 ASCII mockup (single shelf)

```
 New and Updated                                    See all →

 ┌──────────────┐ 8px ┌──────────────┐ 8px ┌──────────────┐ 8px ┌──
 │ [screenshot] │     │ [screenshot] │     │ [screenshot] │     │ [sc
 │              │     │              │     │              │     │
 │ App Name     │     │ App Name     │     │ App Name     │     │ App
 │ ★★★★★  Get  │     │ ★★★★☆  Open │     │ ★★★★★  [↻]  │     │ ★★
 └──────────────┘     └──────────────┘     └──────────────┘     └──
 ◂                                                       ▸
 ← edge fade                                        edge fade →
```

### 4.4 Category Tiles

Below shelves, separated by 24 px vertical gutter. A grid of category tiles providing visual browsing entry points.

#### 4.4.1 Grid layout

| Breakpoint | Columns | Tile size |
|---|---|---|
| ≥ 1200 px content width | 5 columns | 160 × 120 px |
| ≥ 960 px | 4 columns | 160 × 120 px |
| < 960 px | 3 columns | 160 × 120 px |

Horizontal gutter: 8 px. Vertical gutter: 8 px.

#### 4.4.2 Tile design

Each tile is a frosted card with a category-specific colour tint composited under the frost layer (using `store_category_art_<n>` token). This gives each category a distinct hue while maintaining the glass aesthetic.

| Element | Token | Notes |
|---|---|---|
| Category icon | 32 × 32 px, `text_primary`, centred horizontally, 24 px from top | Flat line icon, 1.5 px stroke |
| Category name | `caption` (13/16), weight 600, `text_primary`, centred, 8 px below icon | Single line, truncate with ellipsis |
| Background tint | `store_category_art_<n>` @ 0.25 α | Composited under frost; provides hue differentiation |

Categories: Productivity, Creativity, Development, Communication, Entertainment, Education, Utilities, Finance, Health & Fitness, Games, Music & Audio, Photo & Video, News, Shopping, Travel.

#### 4.4.3 ASCII mockup

```
 ┌──────────┐ 8px ┌──────────┐ 8px ┌──────────┐ 8px ┌──────────┐ 8px ┌──────────┐
 │   [📊]   │     │   [🎨]   │     │   [💻]   │     │   [💬]   │     │   [🎮]   │
 │Productiv.│     │Creativity│     │Developm. │     │Communic. │     │Entertain.│
 └──────────┘     └──────────┘     └──────────┘     └──────────┘     └──────────┘
 8px
 ┌──────────┐ 8px ┌──────────┐ 8px ┌──────────┐ 8px ┌──────────┐ 8px ┌──────────┐
 │   [📚]   │     │   [🔧]   │     │   [💰]   │     │   [❤]   │     │   [🎵]   │
 │Education │     │Utilities │     │ Finance  │     │Health&Fit│     │Music&Aud.│
 └──────────┘     └──────────┘     └──────────┘     └──────────┘     └──────────┘
```

---

## 5. App Cards — Three Sizes

### 5.1 Hero Card

Used only in the hero carousel (§4.1). Dimensions and content defined there. Not reused elsewhere.

### 5.2 Medium Card

Primary card for shelves and grid views.

#### 5.2.1 Dimensions

| Property | Value |
|---|---|
| Width | 220 px (fixed in shelves), flex in grid (min 200 px, max 260 px) |
| Height | 280 px (fixed) |
| Corner radius | 12 px |
| Material | Frosted card (`card-glass.md` §1.1) |

#### 5.2.2 Internal layout (top to bottom)

| Zone | Height | Content |
|---|---|---|
| Screenshot | 140 px | App screenshot, radius 8 px (nested), 12 px margin from card top/left/right. Aspect ratio preserved, cropped to fill. Lazy-load placeholder: `store_skeleton_base` fill, fades out over 120 ms. |
| Metadata | 100 px | App name, developer, rating, install button. 12 px left/right padding, 8 px top padding from screenshot bottom. |
| Bottom padding | 40 px | Breathing room; no content. |

#### 5.2.3 Metadata zone detail

| Element | Token | Position | Notes |
|---|---|---|---|
| App name | `title3` (17/22), weight 600, `text_primary` | Top of metadata zone, left-aligned | Max 1 line, ellipsis |
| Developer | `caption` (13/16), `text_secondary_on_glass` | Below name, 2 px gap | Max 1 line, ellipsis |
| Rating stars | 5 × 12 px stars, 2 px gap | Below developer, 6 px gap | Filled: `store_star_filled`. Empty: `store_star_empty`. Half-stars supported (left-half fill). |
| Install-state button | See §7.3 | Bottom-right of metadata zone, right-aligned | Vertically aligned with rating stars row |
| Source label | `small` (11/14), `text_secondary_on_glass` | Below button, right-aligned, 4 px gap | e.g., "Flathub" — never a coloured badge |

#### 5.2.4 ASCII mockup

```
┌────────────────────┐
│ ┌────────────────┐ │ ← 12px margin
│ │                │ │
│ │  SCREENSHOT    │ │ 140px
│ │  (8px radius)  │ │
│ │                │ │
│ └────────────────┘ │
│                    │
│ App Name           │ ← title3
│ Developer          │ ← caption
│ ★★★★★       [Get] │ ← stars + button
│            Flathub │ ← source label
│                    │
└────────────────────┘
 220 × 280 px, frosted card
```

### 5.3 Compact Card (List Row)

Used in search results, "Windows Apps via VM" shelf, Library list view, and Update queue.

#### 5.3.1 Dimensions

| Property | Value |
|---|---|
| Height | 64 px (fixed) |
| Width | Full content width (edge-to-edge within content area) |
| Corner radius | 12 px |
| Material | Frosted card |
| Vertical gutter between rows | 4 px (tighter than standard 8 px to maintain list density) |

#### 5.3.2 Internal layout (left to right)

| Zone | Width | Content |
|---|---|---|
| Rank indicator | 32 px | Number in `body` weight 700, `text_secondary_on_glass`, vertically centred. Only shown in ranked lists (Top Free, search results). Hidden otherwise. |
| App icon | 40 × 40 px | Radius 10 px, e1 shadow. 8 px right margin. |
| Text block | Flex | App name (`body`, weight 600), developer (`caption`), stacked with 2 px gap. Left-aligned, vertically centred. |
| Rating | 5 × 10 px stars | Right of text block, 12 px gap. Same star tokens as medium card. |
| Install-state button | 80 px fixed | Right-aligned, vertically centred. See §7.3. |
| Right padding | 16 px | |

#### 5.3.3 ASCII mockup

```
┌─────────────────────────────────────────────────────────────────────┐
│  1  [ICON]  App Name                          ★★★★★        [Get]  │
│         Developer Name                                          │
└─────────────────────────────────────────────────────────────────────┘
 64 px tall, full width, frosted card
 Rank number optional (shown in ranked lists only)
```

### 5.4 Card interactive states

All three card sizes share the state table from `card-glass.md` §5.1:

| State | Rim α (dark/light) | Shadow | Scale | Duration |
|---|---|---|---|---|
| Rest | 0.08 / 0.10 | e1 | 1.0 | — |
| Hover | 0.12 / 0.16 | e1 × 1.15 α | 1.0 | 120 ms ease-out |
| Pressed | 0.06 / 0.08 | e1 × 0.85 α | 0.995 | 80 ms ease-out |
| Focus (keyboard) | 0.14 / 0.18 | e2 | 1.0 | 140 ms standard ease |
| Selected (persistent) | 0.14 / 0.18 | e2 | 1.0 | 140 ms standard ease |
| Disabled | 0.00 | none | 1.0, opacity 0.50 | 140 ms standard ease |

Click on any card navigates to the app detail page (§8). The entire card surface is clickable. The install-state button is independently clickable and does not trigger navigation.

---

## 6. Search

### 6.1 Search activation

Search is triggered by:
- Clicking the search icon in the title bar (if present), or
- Keyboard shortcut `Ctrl+F` / `Cmd+F` when the Store window is focused.

When activated, the content area transitions to the Search screen with `fast` (140 ms) cross-fade. The sidebar remains visible and unchanged.

### 6.2 Search input

Positioned at the top of the content area, full width minus 24 px left/right padding.

| Property | Value |
|---|---|
| Height | 44 px |
| Corner radius | Pill (height/2 = 22 px) |
| Material | Flat `surface` (NOT a frosted card; attached to top of content area) |
| Left icon | `search` 20 × 20, `text_secondary_on_glass`, 14 px from left edge |
| Placeholder | "Search apps, games, and more…" in `body`, `text_secondary_on_glass` |
| Text | `body` (15/20), `text_primary` |
| Clear button | `×` 16 × 16, appears when input non-empty, 14 px from right edge |
| Focus ring | 2 px inset `focus_ring` |

### 6.3 Instant results

Results appear after 200 ms debounce. No "Search" button. Results replace the content area below the search input with `fast` cross-fade.

#### 6.3.1 Result layout

- Top section: "Suggestions" (if query matches known terms) — horizontal pill chips, 28 px height, pill radius, `selected` @ 0.14 α fill, `body` text. Click replaces query.
- Main section: compact card list (§5.3) sorted by relevance. No rank numbers in search results.
- Result count: `caption` `text_secondary_on_glass` above the list, e.g., "42 results".

#### 6.3.2 Filters

Filter bar sits between search input and results, 36 px height, horizontal scroll if needed.

| Filter | Type | Options |
|---|---|---|
| Category | Dropdown pill | All, Productivity, Creativity, Development, … (same as §4.4 categories) |
| Source | Multi-select pill | Debian, Flathub, Sankasi (checkboxes inside dropdown) |
| Price | Toggle pill | All / Free only |

Active filters show `accent` fill with `accent_fg` text. Inactive filters show `selected` @ 0.10 α fill with `text_primary` text. Changing a filter re-queries instantly with `fast` cross-fade.

### 6.4 Empty and no-results states

| State | Content |
|---|---|
| No query yet (search just opened) | Show "Recent searches" list (compact cards, max 5) + "Trending" shelf (medium cards, horizontal) |
| No results | Centred illustration (64 × 64, `text_secondary_on_glass` @ 0.40 α), `title3` "No apps found", `caption` "Try different keywords or remove filters". 200 px vertical centring. |
| Offline | See §11.3 |

### 6.5 ASCII mockup

```
┌─────────────────────────────────────────────────────────────────────┐
│ 🔍  Search apps, games, and more…                               ✕  │ ← 44px pill input
├─────────────────────────────────────────────────────────────────────┤
│ [Category ▾] [Source ▾] [Free only]                                │ ← filter bar
├─────────────────────────────────────────────────────────────────────┤
│ 42 results                                                         │
│ ┌─────────────────────────────────────────────────────────────────┐ │
│ │  [ICON]  App Name                           ★★★★★      [Get]  │ │
│ │          Developer                                             │ │
│ └─────────────────────────────────────────────────────────────────┘ │
│ 4px                                                                │
│ ┌─────────────────────────────────────────────────────────────────┐ │
│ │  [ICON]  Another App                        ★★★★☆      [Open] │ │
│ │          Developer                                             │ │
│ └─────────────────────────────────────────────────────────────────┘ │
│ ...                                                                │
└─────────────────────────────────────────────────────────────────────┘
```

---

## 7. Install-State Button

A unified button component used across all card sizes and the detail page. Its appearance and label change based on the app's installation state.

### 7.1 States

| State | Label | Appearance | Width | Behaviour |
|---|---|---|---|---|
| Not installed | "Get" | `accent` fill, `accent_fg` text, pill radius | 80 px (medium/compact), 88 px (hero) | Click initiates install |
| Installing / Updating | "" (empty) | Circular progress ring (see §7.2), no text | 32 × 32 px (replaces button) | Non-interactive during progress |
| Installed, no update | "Open" | `selected` @ 0.18 α fill, `text_primary` text, pill radius | 80 px | Click launches app |
| Update available | "Update" | `accent` fill, `accent_fg` text, pill radius | 80 px | Click initiates update |
| Queued | "Waiting" | `selected` @ 0.10 α fill, `text_secondary_on_glass` text, pill radius | 80 px | Non-interactive; waiting for other installs |
| Error | "Retry" | `danger` @ 0.15 α fill, `danger` text, pill radius | 80 px | Click retries |

### 7.2 Progress ring

| Property | Value |
|---|---|
| Outer diameter | 32 px |
| Stroke width | 3 px |
| Track colour | `store_progress_track` |
| Fill colour | `store_progress_fill` |
| Animation | Indeterminate spinner when progress unknown; determinate arc when percentage known. Rotation: 1 revolution per 1.2 s, linear. Arc transition: `instant` (80 ms). |
| Cancel tap | Single tap on progress ring cancels install (with confirmation popover). |

### 7.3 Button states (interaction)

| State | Change | Duration |
|---|---|---|
| Hover (Get/Open/Update/Retry) | Fill brightness +8%, rim α +0.04 | 120 ms ease-out |
| Pressed | Scale 0.97, fill brightness −5% | 80 ms ease-out |
| Focus | 2 px inset `focus_ring` | 140 ms standard ease |
| Disabled (Queued) | Opacity 0.50, no hover/focus | — |
| State transition (e.g., Get → progress ring) | Cross-fade `fast` (140 ms) | — |

---

## 8. App Detail Page

Replaces the current detail page. Governed by `store-page-camera-mute-glyphs.md` §1 for scroll container and carousel mechanics; this spec adds the full content layout, source picker, and information architecture.

### 8.1 Scroll container

Per `store-page-camera-mute-glyphs.md` §1.2: vertical scroll, overlay scrollbar (6 px, thumb radius 6 px, `border` @ 60% α), fills from title bar bottom to window bottom. Width: content area between window padding.

### 8.2 Pinned header

Per `store-page-camera-mute-glyphs.md` §1.3, modified for the new design:

| Row | Height | Content |
|---|---|---|
| App identity | 64 px | Icon (48 × 48, radius 12 px, e1), app name (`title2`), developer (`caption` `text_secondary_on_glass`), rating stars (5 × 14 px), size (`caption`). Bottom: 1 px `divider` @ 40% α. |
| Action bar | 44 px | Primary install-state button (§7.1, 96 px wide in detail context), Share button (icon-only, 32 × 32), More menu (⋯, 32 × 32). |

Total pinned height: 108 px. Background: frosted card material (NOT opaque `surface` as in the previous spec — updated to match the Liquid Glass directive). Blur ensures readability over scrolling content beneath.

### 8.3 Content sections (in scroll order)

#### 8.3.1 Screenshot gallery

Per `store-page-camera-mute-glyphs.md` §1.4–1.6. Main image 800 × 450, thumbnails 120 × 68, full-screen viewer. Unchanged from that spec except: main image radius is now 12 px (matching card radius) instead of 14 px, for consistency with the new card system.

#### 8.3.2 Description

| Property | Value |
|---|---|
| Container | Frosted card, full width, auto height, 20 px internal padding |
| Title | "Description" in `title3`, weight 600 |
| Body | `body` (15/20), `text_primary`, rich text (bold, italic, links) |
| Truncation | Max 6 lines initially. "More" link in `text_link_on_glass` expands to full height with `base` (220 ms) height animation. |
| Bottom margin | 24 px to next section |

#### 8.3.3 What's New

Same card treatment as Description. Shows version number (`caption`), release date (`caption`), and changelog text. Only shown when the app is already installed OR when the latest version was released within 30 days.

#### 8.3.4 Ratings and Reviews

| Element | Detail |
|---|---|
| Summary card | Frosted card. Left: large average rating (`hero_title` 32/38, weight 700) + 5 × 20 px stars. Right: distribution bars (5 rows, each bar 120 px wide × 8 px tall, `store_progress_fill` for filled portion, `store_progress_track` for empty). |
| Review list | Below summary, each review in a nested card (8 px radius, 6 px gutter from parent). Reviewer avatar (32 × 32 circle), name (`body` weight 600), rating stars, date (`caption`), review text (`body`). Max 5 reviews shown; "See all reviews" link at bottom. |

#### 8.3.5 Information table

Frosted card containing a two-column key-value table.

| Key | Value example |
|---|---|
| Version | 2.4.1 |
| Updated | 8 Dec 2026 |
| Size | 48.2 MB |
| Compatibility | Sankasi 1.0+ |
| Age Rating | Everyone |
| License | GPL-3.0 |
| Homepage | link |

Keys: `caption`, `text_secondary_on_glass`. Values: `body`, `text_primary`. Links: `text_link_on_glass`. Row height: 36 px. Alternating row backgrounds: even rows get `selected` @ 0.04 α fill for scanability.

#### 8.3.6 Source picker

A dedicated frosted card allowing the user to choose which package source to install from.

| Element | Detail |
|---|---|
| Title | "Install from" in `title3` |
| Source options | Radio-style list: Debian, Flathub, Sankasi. Each row: source icon (24 × 24), source name (`body` weight 600), version available (`caption`), permissions summary (`caption` `text_secondary_on_glass`). Selected row: `selected` @ 0.18 α fill, `accent` radio indicator. |
| Version dropdown | Appears when a source has multiple versions. Pill dropdown, `caption` text. |
| Permissions link | "View permissions" in `text_link_on_glass`, opens expandable list within the card. Each permission: `small` text, icon prefix. |
| Default selection | Sankasi source preferred when available; otherwise Flathub; otherwise Debian. User's choice persists per-app. |

#### 8.3.7 Related apps

Horizontal shelf identical to §4.3 shelves, titled "You might also like". Medium cards. Max 10 apps. Same scroll behaviour.

### 8.4 ASCII mockup

```
┌─────────────────────────────────────────────────────────────────────┐
│ ┌──────┐  App Name                                    [Get/Open]  │ ← pinned header
│ │ ICON │  Developer · ★★★★★ · 48 MB                    [Share][⋯] │
│ └──────┘─────────────────────────────────────────────────────────── │
├─────────────────────────────────────────────────────────────────────┤
│ ┌─────────────────────────────────────────────────────────────────┐ │
│ │                                                                 │ │
│ │              MAIN SCREENSHOT (800 × 450)                        │ │
│ │                                                                 │ │
│ └─────────────────────────────────────────────────────────────────┘ │
│   [thumb] [thumb] [thumb] [thumb] [thumb]                          │
│                                                                     │
│ ┌─────────────────────────────────────────────────────────────────┐ │
│ │ Description                                                     │ │
│ │ This app does remarkable things with your workflow… [More]      │ │
│ └─────────────────────────────────────────────────────────────────┘ │
│                                                                     │
│ ┌─────────────────────────────────────────────────────────────────┐ │
│ │ What's New                                                      │ │
│ │ v2.4.1 · 8 Dec 2026                                            │ │
│ │ • Fixed crash on export                                         │ │
│ │ • Added dark mode support                                       │ │
│ └─────────────────────────────────────────────────────────────────┘ │
│                                                                     │
│ ┌─────────────────────────────────────────────────────────────────┐ │
│ │ Ratings & Reviews                                               │ │
│ │  4.7  ★★★★★    ████████████░░ 5★  68%                          │ │
│ │                         ██████████░░░░ 4★  22%                  │ │
│ │                         ████░░░░░░░░░░ 3★   7%                  │ │
│ │                         ██░░░░░░░░░░░░ 2★   2%                  │ │
│ │                         ░░░░░░░░░░░░░░ 1★   1%                  │ │
│ └─────────────────────────────────────────────────────────────────┘ │
│                                                                     │
│ ┌─────────────────────────────────────────────────────────────────┐ │
│ │ Information                                                     │ │
│ │ Version          2.4.1                                          │ │
│ │ Updated          8 Dec 2026                                     │ │
│ │ Size             48.2 MB                                        │ │
│ │ License          GPL-3.0                                        │ │
│ └─────────────────────────────────────────────────────────────────┘ │
│                                                                     │
│ ┌─────────────────────────────────────────────────────────────────┐ │
│ │ Install from                                                    │ │
│ │ ● Sankasi    2.4.1    Network, Files                           │ │
│ │ ○ Flathub    2.4.0    Network, Files, Camera                   │ │
│ │ ○ Debian     2.3.8    Network                                  │ │
│ │ View permissions                                                │ │
│ └─────────────────────────────────────────────────────────────────┘ │
│                                                                     │
│ You might also like                                     See all →   │
│ ┌──────────────┐ 8px ┌──────────────┐ 8px ┌──────────────┐        │
│ │ [screenshot] │     │ [screenshot] │     │ [screenshot] │        │
│ │ App Name     │     │ App Name     │     │ App Name     │        │
│ │ ★★★★★ [Get] │     │ ★★★★☆ [Get] │     │ ★★★★★ [Open]│        │
│ └──────────────┘     └──────────────┘     └──────────────┘        │
└─────────────────────────────────────────────────────────────────────┘
```

---

## 9. Library and Updates

### 9.1 Library screen

Accessed via sidebar "Library" item. Shows all installed apps.

#### 9.1.1 View toggle

Top-right of content area: two icon buttons (grid / list), 32 × 32 px each, pill radius. Active view: `selected` @ 0.18 α fill. Grid view uses medium cards (§5.2) in a responsive grid. List view uses compact cards (§5.3).

#### 9.1.2 Sort and filter

Sort dropdown: "Name", "Recently updated", "Size", "Source". Filter pills: "All", "Updates available", "Sankasi", "Flathub", "Debian".

#### 9.1.3 Empty state

If no apps installed: centred illustration (64 × 64), `title3` "Your library is empty", `caption` "Discover apps in the Store", "Browse Store" button (`accent` fill).

### 9.2 Updates screen

Accessed via sidebar "Updates" item. Shows apps with available updates.

#### 9.2.1 Layout

- Top: "Update all" button (`accent` fill, 120 px wide, pill) + count (`caption`). Right-aligned.
- Below: compact card list (§5.3), each showing current version → new version in `caption`. Install-state button shows "Update" state.
- When updating: button becomes progress ring (§7.2). "Update all" triggers sequential updates with individual progress rings.

#### 9.2.2 Empty state

"All apps are up to date" with checkmark illustration. `title3` + `caption`. Last checked timestamp in `small`.

### 9.3 ASCII mockup (Updates)

```
┌─────────────────────────────────────────────────────────────────────┐
│                                                        [Update all] │
│ 3 updates available                                                 │
│                                                                     │
│ ┌─────────────────────────────────────────────────────────────────┐ │
│ │  [ICON]  App Name                           v2.3 → v2.4 [Update]│ │
│ │          Developer                                             │ │
│ └─────────────────────────────────────────────────────────────────┘ │
│ 4px                                                                 │
│ ┌─────────────────────────────────────────────────────────────────┐ │
│ │  [ICON]  Another App                        v1.0 → v1.1 [Update]│ │
│ │          Developer                                             │ │
│ └─────────────────────────────────────────────────────────────────┘ │
│ 4px                                                                 │
│ ┌─────────────────────────────────────────────────────────────────┐ │
│ │  [ICON]  Third App                          v3.2 → v3.3 [⟳]   │ │
│ │          Developer                              (in progress)   │ │
│ └─────────────────────────────────────────────────────────────────┘ │
└─────────────────────────────────────────────────────────────────────┘
```

---

## 10. Loading Skeletons

Skeleton screens replace spinners for all content areas. They match the exact layout of the expected content.

### 10.1 Skeleton material

| Property | Value |
|---|---|
| Base fill | `store_skeleton_base` |
| Shimmer highlight | `store_skeleton_shine` |
| Shimmer animation | Linear gradient sweep left-to-right, 1.5 s cycle, infinite |
| Corner radius | Matches the element being skeletonized (12 px for cards, 8 px for nested, pill for buttons) |

### 10.2 Skeleton layouts

| Screen | Skeleton |
|---|---|
| Discover | Hero rectangle (420 px tall) + 2 editorial card rectangles + 3 shelf title bars + shelf card outlines + category tile grid |
| Search results | Search input (real) + filter bar (real) + 6 compact card row skeletons |
| Detail page | Pinned header (real) + screenshot rectangle + description block + info table rows |
| Library | Grid or list skeleton matching current view toggle |
| Updates | Compact card row skeletons matching expected count |

### 10.3 Transition

Skeleton → real content: `fast` (140 ms) cross-fade. No layout shift. Skeleton dimensions are exact matches for final content dimensions.

---

## 11. Empty, Offline, and Error States

### 11.1 Empty states

Centred vertically in the available content area. Pattern:

| Element | Spec |
|---|---|
| Illustration | 64 × 64 px, line art style, `text_secondary_on_glass` @ 0.40 α |
| Title | `title3` (17/22), weight 600, `text_primary`, 16 px below illustration |
| Description | `caption` (13/16), `text_secondary_on_glass`, 8 px below title, max 2 lines |
| Action button | Optional, `accent` fill, pill, 16 px below description |

Used in: Library (no apps), Updates (all current), Search (no results), Category (no apps).

### 11.2 Error states

Same centred layout as empty states but with `danger`-tinted illustration and "Retry" button. Error message in `caption` below description. Specific errors:

| Error | Message | Action |
|---|---|---|
| Network failure | "Can't connect to the store" | Retry |
| Source unavailable | "Flathub is temporarily unavailable" | Retry / Switch source |
| Install failed | "Installation failed: disk space" | Retry / Open Storage settings |
| Parse error | "Something went wrong loading this page" | Retry |

### 11.3 Offline state

When network is unavailable:

- Hero carousel shows cached content with "Offline" banner (32 px tall, `danger` @ 0.15 α fill, `danger` text, full width, pinned below title bar).
- Shelves show cached content where available; uncached shelves show offline empty state.
- Search returns only locally cached results with "Showing offline results" note.
- Detail page shows cached content; install/update buttons disabled with tooltip "Available when online".
- Library and Updates work fully offline (local data).

---

## 12. Keyboard Navigation

### 12.1 Global shortcuts

| Key | Action |
|---|---|
| `Ctrl+F` / `Cmd+F` | Focus search input |
| `Esc` | Close search / full-screen viewer / popover; return to previous screen |
| `Alt+1` – `Alt+5` | Navigate to sidebar items 1–5 (Discover through Develop) |
| `Alt+U` | Navigate to Updates |
| `Alt+L` | Navigate to Library |
| `Tab` / `Shift+Tab` | Move focus forward/backward through interactive elements |
| `Enter` / `Space` | Activate focused element |

### 12.2 Carousel navigation

When hero carousel has focus (via Tab):
- Left/Right arrows: previous/next slide
- Enter on Get button: install
- Tab moves focus to Get button within current slide

### 12.3 Shelf navigation

When a shelf has focus:
- Left/Right arrows: scroll by one card width
- Tab enters the first visible card in the shelf
- Within a card: Tab moves to install-state button; Enter activates

### 12.4 Grid navigation

Arrow keys move focus between cards in grid layouts (Discover categories, Library grid). Focus wraps at row boundaries. Home/End jump to first/last card.

### 12.5 List navigation

Up/Down arrows move focus between compact card rows. Enter opens detail page. Right arrow moves focus to the install-state button within the focused row.

### 12.6 Focus visibility

All focus rings use the 2-colour system from `focus-ring-and-rulings.md` §2:
- On frosted cards: `focus_ring_outer` + `focus_ring_inner`, 2 px total, inset, radius = element radius − 1 px.
- On flat surfaces (search input, toolbar buttons): opaque-pane variant.
- Minimum contrast ≥ 3:1 against the surface they're on.

---

## 13. Motion Specification

### 13.1 Transition inventory

| Transition | Duration | Curve | Trigger |
|---|---|---|---|
| Screen change (Discover ↔ Search ↔ Library ↔ Updates) | `fast` (140 ms) | Standard ease | Sidebar nav click |
| Hero auto-advance cross-fade | `slow` (360 ms) | Standard ease | Timer (6 s) |
| Hero manual advance | `slow` (360 ms) | Standard ease | Arrow click / key |
| Thumbnail selection cross-fade | `fast` (140 ms) | Standard ease | Thumbnail click |
| Full-screen viewer entry | `slow` (360 ms) | Standard ease, scale 0.96→1.0 | Main image click |
| Full-screen viewer exit | `instant` (80 ms) | Crisp ease | Esc / close click |
| Card hover rim/shadow | `base` (220 ms) | Ease-out | Pointer enter |
| Card press | `instant` (80 ms) | Ease-out | Pointer down |
| Button state change | `fast` (140 ms) | Standard ease | Install state change |
| Description expand/collapse | `base` (220 ms) | Standard ease | More/Less click |
| Filter apply | `fast` (140 ms) | Standard ease | Filter change |
| Skeleton → content | `fast` (140 ms) | Cross-fade | Data load complete |
| Sidebar item active state | `fast` (140 ms) | Standard ease | Nav click |
| Progress ring rotation | 1.2 s/rev | Linear | During install |
| Toast entry/exit | `fast` (140 ms) | Standard ease | System event |

### 13.2 Reduced motion

When `prefers-reduced-motion` is active:
- All transitions become instant (0 ms) except screen changes which use a simple cut.
- Hero auto-advance pauses permanently.
- Progress ring becomes a static partial arc (no rotation).
- Skeleton shimmer stops (static fill).
- Hover states still apply (colour/opacity changes are not motion).

### 13.3 Reduced transparency

Per `card-glass.md` §5.2: cards resolve to opaque `surface_elevated` (#23262D dark / #EDEFF3 light). Blur, saturation, tint, noise, rim highlight bypassed. Gutters show opaque `surface`. Text tokens switch to opaque-pane variants. All interactive states preserved via opacity and border changes only.

---

## 14. Colour Palette Note

This spec deliberately avoids specifying a brand accent colour. The `accent` token is theme-defined and user-customizable per Sankasi OS personalization settings. Category tile hues (§4.4.2) are derived from the accent hue rotated through HSL colour space at fixed intervals, ensuring harmony regardless of the user's chosen accent. The store does not impose its own palette on the user's desktop.

Star colour (`store_star_filled`: #F5C542 dark / #D4A017 light) is the sole fixed semantic colour, chosen for universal recognition as a rating indicator independent of accent.

---

## 15. Builder Checklist

| Area | Item | Spec section | Acceptance |
|---|---|---|---|
| Layout | Sidebar 220 px frosted card, 8 px gutter to content | §2, §3 | Measured at 1× |
| Layout | Content area clear glass background | §2.1 | Wallpaper visible, zero blur/tint |
| Hero | 420 px tall, frosted card with artwork under frost | §4.1.1 | Gradient overlay guarantees text contrast |
| Hero | Auto-advance 6 s, pause on hover/focus, resume 3 s after | §4.1.3 | Timer verified |
| Hero | Cross-fade 360 ms, no slide | §4.1.3 | No horizontal translation |
| Hero | Dot indicators 6 px, 8 px gap, 20 px hit target | §4.1.3 | Clickable, accessible |
| Editorial | 2-column grid, 200 px cards, 8 px gutter | §4.2 | Responsive to single column |
| Shelves | 5 named shelves, horizontal scroll, snap, edge fade | §4.3 | Arrows appear on hover/focus |
| Shelves | Title row with "See all" link | §4.3.1 | Navigates to full list |
| Categories | 5/4/3 column responsive grid, 160×120 tiles | §4.4.1 | Hue-differentiated backgrounds |
| Medium card | 220×280 px, screenshot 140 px, metadata zone | §5.2 | Exact dimensions |
| Compact card | 64 px tall, full width, 4 px vertical gutter | §5.3 | Rank number conditional |
| Card states | Hover/pressed/focus/selected per card-glass §5.1 | §5.4 | Duration and curve match |
| Install button | 6 states, progress ring 32 px | §7 | State transitions cross-fade |
| Detail header | Pinned 108 px, frosted card background | §8.2 | Scrolls with content beneath |
| Detail carousel | 800×450 main, 120×68 thumbs, full-screen viewer | §8.3.1 | Per store-page spec |
| Source picker | 3 sources, radio selection, version dropdown, permissions | §8.3.6 | Default: Sankasi > Flathub > Debian |
| Search | Instant results, 200 ms debounce, filters | §6 | No search button |
| Library | Grid/list toggle, sort, filter | §9.1 | Both views functional |
| Updates | Update all, individual progress rings | §9.2 | Sequential execution |
| Skeletons | Match final layout, shimmer 1.5 s, cross-fade 140 ms | §10 | No layout shift |
| Empty/offline/error | Centred layout, specific messages | §11 | All states covered |
| Keyboard | Full navigation, 2-colour focus rings | §12 | All elements reachable |
| Motion | Only 4 durations, no springs | §13 | Code audit |
| Reduced motion | Instant transitions, paused auto-advance | §13.2 | Verified |
| Reduced transparency | Opaque fallback per card-glass §5.2 | §13.3 | Verified |
| Contrast | All text ≥ 4.5:1 on frosted cards | §1.4 | Worst-case backdrop test |
| Tokens | 7 new tokens added to both themes | §1.5 | Present in sankasi-themes.json |

---

## Appendix A — Relationship to Existing Specs

| Existing spec | How this spec relates |
|---|---|
| `card-glass.md` | All app cards, editorial cards, category tiles, sidebar, and detail sections use §1.1 card material exactly. No deviations. |
| `owner-reference/liquid-glass.md` | Shell glass aesthetic applied throughout. Rim highlights, translucency, saturation boost all per card-glass implementation of liquid glass. |
| `store-page-camera-mute-glyphs.md` §1 | Detail page scroll container, pinned header, screenshot carousel, and full-screen viewer follow §1.2–1.8. Modified: pinned header uses frosted card instead of opaque `surface`. Main image radius changed from 14 px to 12 px. |
| `look-and-feel.md` | Typography scale, spacing tokens, elevation levels, motion durations, accessibility requirements all followed. |
| `depth-text-glass-rev1.md` | Glass material parameters for non-card glass surfaces (if any) follow this spec. Card surfaces use card-glass instead. |
| `focus-ring-and-rulings.md` | 2-colour focus ring system used throughout. Opaque-pane variant for flat surfaces, glass variant for frosted cards. |
| `dark-elevation.md` | Card shadows and tint lift follow addenda 2 and 4. |

## Appendix B — Deprecated Patterns

| Old pattern | Replacement | Scope |
|---|---|---|
| Same-size card grid throughout store | Three card sizes (hero, medium, compact) | All screens |
| Source badge as primary visual element | Source as secondary `caption` text | All cards |
| Numeric rating in badge | Star rating (5-star system) | All cards and detail |
| Opaque card backgrounds | Frosted card material | All store cards |
| Flat category list | Colour-tinted category tiles with icons | Discover screen |
| No editorial content | Editorial story cards + curated shelves | Discover screen |
| Single install button label | 6-state install-state button with progress ring | All views |
| No source choice | Source picker with Debian/Flathub/Sankasi | Detail page |
| Spinner loading | Layout-matched skeleton screens | All screens |
| No keyboard navigation | Full keyboard parity with 2-colour focus rings | All screens |