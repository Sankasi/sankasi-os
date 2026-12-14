# Sankasi OS — Frosted Card on Clear Glass Window Spec

**Date:** 2026-12-10
**Design request:** "Windows will have cards that are frosted glass, and in between the cards it will be clear glass. Do it for all windows."
**Target feel:** macOS Tahoe Liquid Glass; readable text on any wallpaper, light and dark themes.
**Status:** Approved for implementation.

All values are exact at scale factor 1. The compositor scales uniformly. Colours use theme token names unless a literal hex is given. This spec is additive to `depth-text-glass.md`, `glass-dark-transmission.md`, `dark-elevation.md` (addenda 1–4), and `fluid.md` Appendix C; where values here differ from those documents for the *card* material specifically, this spec takes precedence for card surfaces only. Window chrome, top bar, popovers, launcher, HUD, and notifications remain governed by their existing specs.

---

## 1. Card Material

### 1.1 Frosted card parameters

| Parameter | Dark (Obsidian Black) | Light (Sankasi Silver) | Notes |
|---|---|---|---|
| Backdrop blur radius | 28 px | 24 px | Tighter than popover (60/48) to keep card content sharp against frosted field; looser than chrome (44/48) so cards read as distinct from title bar |
| Saturation | 1.8 | 1.6 | BL9151 bright glass (was 1.5/1.3); preserves wallpaper chroma through frost so the wallpaper colour shows brightly |
| Tint colour | [18, 18, 24] | [240, 242, 246] | Neutral-cool dark / neutral-warm light; avoids warming Obsidian or cooling Silver |
| Tint opacity | 0.30 | 0.38 | BL9151 bright glass (was 0.42/0.48, which read grey-brown); still higher than popover (0.18/0.30) because cards are larger and need more text contrast headroom; lower than old pre-BL4916 values (0.68+) so wallpaper still reads through |
| Noise alpha | 0.018 | 0.014 | Monochromatic, static, post-tint; breaks banding without visible grain at 1× |
| Rim highlight width | 1 px | 1 px | Inner stroke, uniform all four sides; never directional |
| Rim highlight colour | white × 0.45 | white × 0.50 | BL9151 specular rim (`material.card.rim_light`, was 0.08/0.10): a bright 1 px inner highlight, softer at the bottom (`bottom_shadow`); never a dark outer stroke |
| Rim highlight edges | All four | All four | Uniform perimeter only; no top-only catch-light |
| Inner shadow | None | None | Banned per look-and-feel §11; depth via elevation tokens only |
| Outer shadow (dark) | Contact: 1/2/0.18; Ambient: 4/12/0.16 | — | e1 dark shadow from dark-elevation addendum 2; shadow colour [12,12,18] |
| Outer shadow (light) | — | Contact: 1/2/0.10; Ambient: 2/6/0.08 | e1 light shadow from depth-text-glass §1.1 |
| Corner radius (card) | 12 px | 12 px | Matches `radius.md` medium; consistent with popover |
| Corner radius (nested card) | 8 px | 8 px | One step smaller than parent card; matches `radius.md` small |
| Corner radius (sidebar panel) | 12 px | 12 px | Same as card when sidebar is rendered as a card |
| Tint lift (dark only) | +0.028 linear | — | e1 lift from dark-elevation addendum 4; relative to page luminance |

### 1.2 Why these values

- **Blur 28/24 px:** Enough to obscure wallpaper detail behind text while preserving colour and luminance variation. At 28 px dark / 24 px light, 13 px body text achieves ≥ 4.5:1 against worst-case bright wallpaper region without requiring tint > 0.50.
- **BL9151 (owner P0, 12 Dec):** cards are now 0.30/0.38 tint, saturation 1.8/1.6 and rim 0.45/0.50 so they read as bright frost instead of muddy grey-brown housings; the shared bright-glass set lives in `design/tokens.json` and depth-text-glass.md §4.5. Text keeps 4.5:1 through the bright-wallpaper clamp (§3) and the local tint boost under text (§4.2), not by darkening the whole card. Gutters are unchanged (12 px sides and bottom, 8 px top).
- **Tint 0.42/0.48 (pre-BL9151 rationale):** Transmits ~58%/52% of backdrop luma. Below 0.40, text contrast fails on bright wallpaper regions; above 0.52, the surface reads as opaque panel rather than frosted glass. These values sit in the perceptual "glass" window validated in BL4916/BL5010 owner reference (25–40% tint range for liquid glass class, adjusted upward for card's larger area and text density).
- **BL9059 (newer, loop 73 P0 #1):** the shell's own cards drawn by top-bar-native `card_glass_fill` (Control Centre tiles and groups, popover cards, Notification Centre cards) are a light frost, 0.20 dark / 0.28 light (`draw::SHELL_CARD_ALPHA_*`), because they sit on the popover's own glass and 0.42/0.48 read as dense grey-brown housings against the owner reference. Their text keeps 4.5:1 through the popover tint, its bright-wallpaper clamp and the glass-ink shadow (BL9003). In-window app cards keep 0.42/0.48.
- **Saturation 1.5/1.3:** Compensates for saturation loss in the blur pass. Cards transmit enough chroma that wallpaper hue shifts are visible but not distracting. Matches popover saturation per theme.
- **Rim 0.08/0.10 α:** Below the outline-perception threshold (0.035 peak-row ΔY cap from dark-elevation addendum 2) when composited additively over frosted output. Defines edge for shape recognition without reading as a border or gloss. Uniform on all sides to avoid directional light-source implication.
- **No inner shadow:** Consistent with look-and-feel §11 ban on inner bevels and directional highlights. Depth is conveyed solely by outer shadow + tint lift (dark) or outer shadow alone (light).

### 1.3 Validation requirement

Every card material parameter must pass the worst-case backdrop test: render a card over the brightest and darkest regions of `fluid-default-dark` and `fluid-default-light` wallpapers at 4K, then measure `text_primary` and `text_link_on_glass` contrast at 13 px. Both must meet ≥ 4.5:1. If a wallpaper change breaks this, the compositor clamps tint alpha upward in +0.02 increments, max +0.06, and logs the adjustment. This clamp is the only permitted runtime deviation.

---

## 2. Clear Gutters

### 2.1 Gutter widths

| Gutter | Width (px at 1×) | Notes |
|---|---|---|
| Card-to-card horizontal | 8 px | Between adjacent cards in a grid or column |
| Card-to-card vertical | 8 px | Between stacked cards |
| Card-to-window-edge (left/right) | 12 px | From card outer edge to window inner content boundary |
| Card-to-window-edge (top) | 8 px | Below title bar / toolbar bottom edge |
| Card-to-window-edge (bottom) | 12 px | Above window bottom edge or footer top edge |
| Sidebar-to-content gutter | 8 px | When sidebar is a card adjacent to content cards |
| Nested card gutter | 6 px | Inside a parent card, between nested cards |

### 2.2 Window background (clear glass)

The window body between cards is **clear glass**: the compositor draws the cached wallpaper-only backdrop (BL5146/BL5147/BL5148) with zero blur, zero tint, zero noise. No vignette. No gradient overlay. The sharp wallpaper shows through gutters and around card edges unmodified.

Window chrome (title bar, borders, resize handles) remains governed by `depth-text-glass.md` §1.2 and `dark-elevation.md` addendum 1 ruling 1. Title bar uses `material.chrome` at its specified parameters; this spec does not alter chrome.

### 2.3 Rationale

- **8 px card-to-card:** Wide enough that the clear glass channel is perceptually distinct from card edges at all scale factors; narrow enough that cards read as grouped within one window rather than floating independently. At 8 px, the wallpaper stripe between cards is visible but does not compete with card content.
- **12 px outer margins:** Provides breathing room from window edges; prevents cards from appearing cramped against the resize border. Asymmetric top (8 px) accounts for title bar already providing visual separation above.
- **No vignette:** Vignettes imply a light source or focal point that conflicts with the uniform clear-glass aesthetic. The wallpaper itself provides natural luminance variation; adding a vignette would reduce contrast at edges where cards already sit.

---

## 3. What Is a Card

### 3.1 Rules

A surface inside a window is rendered as a frosted card if and only if it meets **all** of the following:

1. It is a self-contained content region with its own semantic grouping (settings section, list container, media tile, sidebar navigation pane, dialog body).
2. It has a minimum dimension of 120 px in both axes at 1× (smaller surfaces use flat `surface` or `surface_elevated` tokens instead).
3. It contains interactive controls, readable text, or media content that benefits from a contrast substrate.
4. It is not the window's root canvas (Terminal text area, Text Editor document, image viewer viewport, code editor buffer). Root canvases use `window_canvas` (+0.000 lift) per dark-elevation addendum 4.
5. It is not a transient overlay (tooltip, context menu, popover). Those use their own materials per `depth-text-glass.md`.

Surfaces that do **not** become cards:

- Title bars (remain `material.chrome`).
- Toolbars directly attached to title bars (remain flat `surface`; see per-app table below for exceptions).
- Scrollbar tracks and thumbs.
- Resize borders and window shadows.
- Status bars / footers that are single-line metadata strips (< 32 px tall).
- Tab strips (remain flat or use `material.chrome` variant per app).

### 3.2 Per-app table

| App | Cards | Not cards (flat / clear / other material) |
|---|---|---|
| Settings | Each settings section group (Appearance, Network, Sound, Power, Users, About panes); sidebar navigation pane | Title bar; search bar (flat `surface`); section headers within cards (inherit card material); footer links strip |
| Files | Sidebar (locations, bookmarks); file list/grid container; preview pane; breadcrumb bar as card when detached | Title bar; toolbar row (flat `surface` attached to title bar); status bar; path entry when inline |
| Store | App tiles; category sections; featured banner; review summary card; install progress card | Title bar; search bar (flat); tab strip; footer |
| Terminal | None — entire canvas is `window_canvas` | Tab strip (flat `surface`); title bar; scrollbar |
| Calendar | Month/week/day view container; event detail sidebar; mini-calendar card | Title bar; toolbar (flat); status line |
| Clock | Alarm/timer/stopwatch cards; world clock list card | Title bar; tab strip (flat) |
| Weather | Current conditions card; forecast list card; map card; hourly chart card | Title bar; location search bar (flat) |
| System Monitor | CPU/memory/disk/network graph cards; process list card | Title bar; toolbar (flat); tab strip |
| Music | Library list card; album art card; queue card; player controls card | Title bar; mini-player bar when docked (flat) |
| Photos | Thumbnail grid card; photo info sidebar; album list card; edit tools panel | Title bar; toolbar (flat); slideshow overlay (HUD material) |
| Text | None — document canvas is `window_canvas` | Toolbar (flat); status bar; find bar (flat) |
| Calculator | Display card; keypad card; history card | Title bar |
| Maps | Map viewport card; search results sidebar; place detail card | Title bar; zoom controls overlay (flat) |
| Media Player | Video viewport card; playlist sidebar; controls card | Title bar; subtitle overlay (flat) |
| Image Viewer | None — image viewport is `window_canvas` | Toolbar (flat); thumbnail strip card when docked; info panel card |
| Document Viewer | Page viewport card; outline/bookmarks sidebar; annotation panel card | Title bar; toolbar (flat); search bar (flat) |
| Help | Article content card; topic tree sidebar; related articles card | Title bar; search bar (flat) |
| Welcome | Feature showcase cards; setup step cards; action button card | Title bar |
| Installer | Step content card; progress card; partition map card; language picker card | Title bar; navigation buttons bar (flat) |
| Dialogs | Dialog body card; confirmation message card; input form card | Dialog title bar (inherits `material.chrome` at e4); button row (flat within dialog card) |

### 3.3 Toolbar decision

Toolbars are **flat** (`surface` token, no frost) when directly attached to the title bar, forming a continuous chrome zone. Toolbars become **cards** only when they are visually detached from the title bar by ≥ 8 px of clear gutter and contain grouped controls that benefit from a contrast substrate (e.g., Files breadcrumb bar when repositioned below title bar, System Monitor filter toolbar when floating). Default assumption: toolbar = flat unless the per-app table says otherwise.

---

## 4. Text and Control Contrast on Frosted Cards

### 4.1 Minimum contrast

| Text role | Minimum ratio | Measured against | Token |
|---|---|---|---|
| Body / primary (≤ 13 px) | 4.5:1 | Worst-case bright wallpaper through card tint 0.42 dark / 0.48 light | `text_primary` |
| Link / accent (≤ 13 px) | 4.5:1 | Same worst-case backdrop | `text_link_on_glass` |
| Secondary / caption (≤ 11 px) | 4.5:1 | Same | `text_secondary_on_glass` (new token; see §4.3) |
| Large text (≥ 14 px bold or ≥ 18 px regular) | 3.0:1 | Same | `text_primary` |
| Icon labels (≥ 10 px) | 4.5:1 | Same | `text_secondary_on_glass` |
| Filled button label | 4.5:1 | Button fill (`accent`), not card backdrop | `accent_fg` |

### 4.2 Stronger tint trigger

If runtime contrast measurement on a specific card region falls below 4.5:1 for `text_primary` after the standard +0.06 tint clamp is exhausted, the compositor applies a **local tint boost** of +0.08 to that card's tint alpha (clamped total ≤ 0.58 dark / 0.62 light). This boost is logged and triggers a design-review flag. It is a safety valve, not a design target; if triggered frequently for a given app, that app's card layout must be revised.

### 4.3 New tokens required

Add to `sankasi-themes.json` (both themes):

```
text_secondary_on_glass       // §4.1 secondary/caption on frosted card
card_material                 // §1.1 card glass parameters bundle
card_rim                      // §1.1 rim highlight base (multiplied by α)
```

### 4.4 Focus and selection on cards

| State | Visual treatment | Token |
|---|---|---|
| Keyboard focus on control within card | 2 px inset ring, `focus_ring` token; ≥ 3:1 against card surface | `focus_ring` |
| Selected list row within card | `selected` token fill at 0.18 α dark / 0.14 α light over card surface; text remains `text_primary` | `selected` |
| Active/focused card (keyboard navigation between cards) | Rim highlight α increases to 0.14 dark / 0.18 light; outer shadow elevates to e2 parameters | `card_rim` + e2 shadow |
| Drag-target card | Rim highlight α increases to 0.16 dark / 0.20 light; subtle scale 1.005× | `card_rim` |

Focus ring is always inset so it does not extend into the clear gutter. Selection fill is composited over the frosted card surface, not replacing it.

---

## 5. Interactive States and Accessibility Fallback

### 5.1 Card states

| State | Change from rest | Duration | Curve |
|---|---|---|---|
| Rest | Baseline §1.1 values | — | — |
| Hover (pointer) | Rim α → 0.12 dark / 0.16 light; outer shadow α ×1.15; tint lift +0.038 dark only | 120 ms | ease-out |
| Pressed (pointer down) | Rim α → 0.06 dark / 0.08 light; scale 0.995×; shadow α ×0.85 | 80 ms | ease-out |
| Selected (persistent) | Rim α → 0.14 dark / 0.18 light; e2 shadow; tint lift +0.042 dark only | 140 ms | standard ease |
| Disabled | Opacity 0.50×; rim α → 0.00; shadow removed | 140 ms | standard ease |
| Focus-enter (keyboard) | Rim α → 0.14 dark / 0.18 light; e2 shadow | 140 ms | standard ease |
| Focus-exit | Return to rest | 140 ms | standard ease |

Hover and pressed states affect only the individual card under the pointer. Selection state persists until deselected. Focus state follows keyboard navigation and is independent of hover.

### 5.2 Reduced-transparency fallback

When `prefers-reduced-transparency` is active:

- Cards resolve to opaque `surface_elevated` token (dark: #23262D; light: #EDEFF3).
- Blur, saturation, tint, noise, and rim highlight are all bypassed.
- Outer shadows are removed.
- Tint lift is removed.
- Gutters remain at the same widths but show the opaque `surface` token (the window background becomes opaque `surface` as well, matching existing reduced-transparency behaviour).
- Text tokens switch to their opaque-pane variants (`text_primary`, `text_link`, `text_secondary` on `surface_elevated`).
- Hover/pressed/selected states use opacity and border changes only, no shadow or lift.

This matches the existing contract in `depth-text-glass.md` §4.4 and `fluid.md` §15. No new reduced-transparency behaviour is introduced.

---

## 6. ASCII Mockups

### 6.1 Settings — Appearance pane

```
┌─────────────────────────────────────────────────────────────────────┐
│ ← Appearance                                          [─][□][×]   │ ← title bar (chrome, 36px)
├─────────────────────────────────────────────────────────────────────┤
│                                                                     │
│  ┌──────────────────┐  8px  ┌────────────────────────────────────┐  │
│  │                  │       │                                    │  │
│  │   SIDEBAR CARD   │       │     THEME SECTION CARD             │  │
│  │   (frosted,      │       │     (frosted, 12px radius)         │  │
│  │    12px radius)  │       │                                    │  │
│  │                  │       │   ● Dark    ○ Light    ○ Auto      │  │
│  │  ▸ Appearance    │       │                                    │  │
│  │    Network       │       │   Accent colour: [████]            │  │
│  │    Sound         │       │                                    │  │
│  │    Power         │       │   Font size:  [████████]           │  │
│  │    Users         │       │                                    │  │
│  │    About         │       │   ┌──────────────────────────────┐ │  │
│  │                  │       │   │ NESTED CARD (8px radius)     │ │  │
│  │                  │       │   │ Wallpaper preview            │ │  │
│  │                  │       │   │ [thumbnail]                  │ │  │
│  │                  │       │   └──────────────────────────────┘ │  │
│  │                  │       │                                    │  │
│  └──────────────────┘       └────────────────────────────────────┘  │
│  ↑ 12px margin              ↑ 8px gutter    ↑ 12px right margin    │
│                                                                     │
│  ┌──────────────────────────────────────────────────────────────┐   │
│  │     WALLPAPER SECTION CARD (frosted, 12px radius)            │   │
│  │                                                              │   │
│  │   [thumb] [thumb] [thumb] [thumb] [thumb] [thumb]           │   │
│  │                                                              │   │
│  └──────────────────────────────────────────────────────────────┘   │
│  ↑ 8px vertical gutter                                             │
│                                                                     │
│ 12px bottom margin                                                  │
└─────────────────────────────────────────────────────────────────────┘
```

**Key dimensions:**
- Sidebar card: full height minus 8px top + 12px bottom margins; width determined by content + 24px internal padding.
- Content cards: left edge aligned 8px from sidebar card right edge; right edge 12px from window right edge.
- Nested card (wallpaper preview): 6px gutter from parent card inner edges; 8px corner radius.
- Vertical gutter between Theme and Wallpaper cards: 8px.
- All gutters show clear glass (sharp wallpaper).

### 6.2 Files — Grid view

```
┌─────────────────────────────────────────────────────────────────────┐
│ 📁 Home > Documents                                   [─][□][×]    │ ← title bar (chrome)
├─────────────────────────────────────────────────────────────────────┤
│ [New Folder] [Upload] [⋮]                                          │ ← toolbar (flat surface, NOT a card)
├─────────────────────────────────────────────────────────────────────┤
│ 8px gutter                                                         │
│ ┌──────────────┐ 8px ┌──────────────┐ 8px ┌──────────────┐        │
│ │              │     │              │     │              │        │
│ │  SIDEBAR     │     │  FILE GRID   │     │  PREVIEW     │        │
│ │  CARD        │     │  CARD        │     │  CARD        │        │
│ │  (frosted)   │     │  (frosted)   │     │  (frosted)   │        │
│ │              │     │              │     │              │        │
│ │ ▸ Home       │     │ [📄][📄][📄] │     │ name.pdf     │        │
│ │ ▸ Documents  │     │ [📄][📄][📄] │     │ 2.4 MB       │        │
│ │ ▸ Downloads  │     │ [📄][📄][📄] │     │ Modified:    │        │
│ │ ▸ Pictures   │     │ [📄][📄][📄] │     │ 10 Dec 14:32 │        │
│ │ ▸ Music      │     │ [📄][📄][📄] │     │              │        │
│ │              │     │ [📄][📄][📄] │     │ [Open]       │        │
│ │ Bookmarks:   │     │              │     │ [Share]      │        │
│ │  ★ Projects  │     │              │     │              │        │
│ │  ★ Work      │     │              │     │              │        │
│ │              │     │              │     │              │        │
│ └──────────────┘     └──────────────┘     └──────────────┘        │
│ ↑12px                ↑8px gutter          ↑8px gutter   ↑12px     │
│                                                                     │
│ 12px bottom margin                                                  │
└─────────────────────────────────────────────────────────────────────┘
```

**Key dimensions:**
- Toolbar is flat `surface`, not a card (attached to title bar zone).
- 8px clear gutter between toolbar bottom and first row of cards.
- Sidebar, file grid, and preview are three separate frosted cards with 8px gutters between them.
- File grid card contains file thumbnails on the clear glass background *within* the card's frosted surface; individual file items are not themselves cards.
- All three cards share the same top alignment (8px below toolbar) and bottom alignment (12px above window bottom).
- Sidebar width: content-driven + 24px padding. Preview width: content-driven + 24px padding. Grid takes remaining space.

---

## Appendix A — Builder Checklist

| Area | Item | Spec section | Acceptance |
|---|---|---|---|
| compositor/card | Frosted card material parameters (blur, sat, tint, noise) | §1.1 | Exact match per theme; tint ≤ 0.42 dark / 0.48 light at rest |
| compositor/card | Rim highlight (1px, uniform, additive, post-tint) | §1.1 | Peak-row ΔY ≤ 0.035; no directional variation |
| compositor/card | Outer shadow e1 per theme | §1.1 | Matches dark-elevation addendum 2 (dark) / depth-text-glass §1.1 (light) |
| compositor/card | Corner radii (12/8 px) | §1.1 | Verified at all scale factors |
| compositor/gutter | Clear glass channels (zero blur/tint/noise) | §2.1–2.2 | Wallpaper pixel-identical to desktop behind window |
| compositor/gutter | Gutter widths (8/12/6 px) | §2.1 | Measured at 1×; scales uniformly |
| theme/token | `text_secondary_on_glass`, `card_material`, `card_rim` | §4.3 | Present in both themes; contrast ≥ 4.5:1 |
| theme/token | Contrast validation suite | §4.1 | Passes worst-case backdrop for both themes at 13 px |
| compositor/card | Runtime tint clamp (+0.02 steps, max +0.06) | §1.3 | Logged when triggered |
| compositor/card | Local tint boost (+0.08, max 0.58/0.62) | §4.2 | Logged + design-review flag |
| compositor/card | Hover/pressed/selected/focus state transitions | §5.1 | Duration and curve match table; no velocity discontinuity |
| compositor/card | Reduced-transparency fallback | §5.2 | Opaque `surface_elevated`; no blur/tint/noise/shadow/rim |
| toolkit/apps | Per-app card mapping | §3.2 | Each app's surfaces classified correctly; no root canvas as card |
| toolkit/apps | Toolbar classification | §3.3 | Attached toolbars flat; detached toolbars as cards only when specified |
| compositor/card | Nested card radius 8 px + 6 px gutter | §1.1, §2.1 | Verified in Settings wallpaper preview, Files preview-in-grid |

## Appendix B — Relationship to Existing Specs

| Existing spec | How this spec relates |
|---|---|
| `depth-text-glass.md` §4.1 | Card material is a new entry; chrome/popover/launcher/HUD/notification/switcher values unchanged |
| `glass-dark-transmission.md` | Card dark tint (0.42) is higher than popover (0.34) due to larger area and text density; card sat (1.5) matches popover |
| `dark-elevation.md` addendum 2 | Card uses e1 shadow and +0.028 lift exactly as specified; no edge |
| `dark-elevation.md` addendum 4 | Card lift is relative to page luminance; `window_canvas` exemption applies to Terminal/Text/viewers |
| `fluid.md` Appendix C | Card is a new semantic material `card` at cost class 3; grouping rules apply (adjacent cards do NOT merge — gutters keep them separate) |
| `look-and-feel.md` §11 | No outline, no gloss, no inner shadow on cards; rim highlight is below perception threshold |
| BL5146/BL5147/BL5148 | Clear gutter relies on cached wallpaper-only backdrop; cards composite over it |

## Appendix C — Deprecated / Superseded Values for Cards Only

| Old pattern | Replacement | Scope |
|---|---|---|
| Flat `surface` fill for settings sections | Frosted card §1.1 | Settings app only |
| Opaque card backgrounds in Store | Frosted card §1.1 | Store app only |
| Popover material reused for in-window panels | Dedicated `card` material §1.1 | All apps |
| 0.68+ tint alpha for in-window surfaces | 0.42/0.48 §1.1 | All cards |

These deprecations apply **only** to card surfaces. Popovers, menus, HUD, chrome, and other materials retain their existing specifications.