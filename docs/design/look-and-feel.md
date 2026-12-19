# Sankasi OS Lightweight Desktop — Look and Feel

Owner-approved visual contract for the lightweight desktop shell. This document is the single source of truth for rendered appearance; code must match these values exactly. All colours are token references from `/data/sk-design-ref/themes/sankasi-themes.json` (Obsidian Black dark, Sankasi Silver light). Never use literal hex in UI code.

## 0. Scope and constraints

- **Lightweight desktop = top bar + wallpaper + windows only.** No dock, no Ask Sankasi panel or field, no widgets, no chat sidebar, no Home cards, no heavy motion. A test in LT1 proves none of those are built in.
- **Default theme:** Obsidian Black (dark) and Sankasi Silver (light). Both ship; dark is the factory default.
- **Target rendering:** 3840 × 2160 at scale 2 (logical 1920 × 1080). Every size below is in *logical* pixels; the compositor multiplies by the output scale.
- **Typography:** Inter Variable, body 13 px / 18 px line-height, compact density. Tabular lining figures for clock, amounts and counters (`font-variant-numeric: tabular-nums`). Indic scripts follow `type.indic` rules in `design/tokens.json`.
- **Never show the word "Linux" in any UI string.**
- **Judge by rendered images, not code.** The mockups in `design/mockups/` at 3840 × 2160 scale 2 are the acceptance baseline.

## 1. Top bar

The top bar is the only permanent shell chrome. Height **28 px** logical, full-width, elevation `surface.top_bar` (= e3). Background uses the theme's `title_bar` token with Aurora Glass `material.chrome`: blur **38 px**, saturate **0.80**, tint alpha **0.64 dark / 0.70 light** (BL3983 design uplift plan item 3; superseded BL2910's 0.72/0.78), and no additional lift or luminance adaptation. Text and icons are composited sharply above the backdrop blur. Reduce transparency makes the tint opaque. Bottom edge: 1 px hairline using `border` token at 40 % opacity, with a 1 px hairline highlight above it at **18 % dark / 22 % light** alpha (BL3983). Popovers retain their separate `material.popover` frost. BL1316 measures the production bar painter through CPU and GPU composition; its exact chrome role supersedes the earlier `material.bar` treatment and its stronger transmission requirement for the permanent bar.

### 1.1 Left cluster (left-to-right)

| Element | Size (logical) | Spacing | Behaviour | Token |
|---|---|---|---|---|
| ~~C logo (hub button)~~ | removed from the bar on 26 Nov (owner request); BL10050 (owner, 17 Dec): the Sankasi brand mark is the leftmost element | | |
| Launcher button (BL10050, supersedes the 17 Dec nine-dot reading) | Sankasi brand mark, 24 × 24 flat inside 32 × 32 hit target (BL9645's mark; the nine-dot glyph of bb5ab9b02c is retired — owner: "did you replace the Sankasi logo with 9 dots?") | 4 px right margin | Opens App Grid popover anchored below the button, left edge aligned. Same hover/pressed/focus as hub. One mark in both looks; hover/press: the black bar's own solid tones (BL10023/BL10072) |
| App menu (☰) | 18 × 18 hamburger inside 28 × 28 hit target | 4 px right margin | Opens active app's menu popover anchored below, left-aligned to the button. Disabled (50 % opacity, no hover) when no window is focused. | `text_primary` |
| Running/pinned app icons | 22 × 22 visible artwork inside 28 × 28 hit targets; 6 px gap between targets (34 px centre pitch) | 8 px left margin from app-menu button; row scrolls horizontally if > 12 icons | Click focuses/opens. Active app: 2 px `accent` dot centred below icon. Hover: `hover` pill behind icon (radius `sm` = 6 px). Drag reorders. | icon from app; dot `accent` |

### 1.2 Centre title

- Text: `<App Name> — Sankasi OS` (en dash U+2014 with spaces). When no window is focused: `Sankasi OS` alone in `text_muted`.
- Type: `headline` (13 px / 20 px, weight 600), `text_primary`. Truncates with ellipsis at 480 px max width, centred in available space between left and right clusters.
- No background, no border. Updates within one frame of focus change.

### 1.3 Right cluster (right-to-left from edge)

All items are 28 × 28 hit targets with 4 px gap between them; the cluster sits 8 px from the right screen edge. Each is a status menu trigger except Show Desktop.

| Element | Icon/content | Popover | Notes |
|---|---|---|---|
| Show Desktop | 18 × 18 rect-with-arrow icon | none | Far-right button. Click → minimize all; click again → restore. Super+D also triggers. Hover/pressed like other buttons. |
| Date & time | Tabular-nums text, e.g. `Mon 24 Nov 14:32`, 13 px medium | Calendar & upcoming-events popover | Always visible. Uses `text_primary`. |
| User avatar | 20 px circle, initials or image | Session menu (lock, switch user, log out, suspend, restart, shut down) | 1 px `border` ring. |
| Power / battery | Battery outline + fill or plug icon | Power popover (same entries as session minus lock) | Shows percentage only when < 20 % or charging. |
| Volume | Speaker icon with level bars | Horizontal slider popover, 200 px wide | Scroll wheel adjusts without opening. Mute icon when 0. |
| Wi-Fi / network | Signal-strength arcs | Network popover (available networks, toggle) | Spinner during connect. |
| Notifications | Bell icon; badge dot (6 px, `danger`) when unread | Notification centre panel (e3 overlay) | Badge disappears on open. |

### 1.4 Top-bar states

- **Inactive monitor:** entire bar uses `text_muted` for glyphs and 60 % opacity on the hairline; background token unchanged so glass still reads correctly over wallpaper.
- **Menu open:** the triggering button stays in `selected` fill; the bar itself does not dim. Only one top-bar popover is open at a time; opening another closes the first.
- **Keyboard focus:** visible 2 px `focus_ring` inset ring on the focused button, radius `sm`. Focus moves left/right with arrow keys, Enter opens, Esc closes and returns focus to the trigger.

## 2. Popover menus

All popovers share: radius `md` = 10 px, elevation e2 (`surface.popover`), background `popover` token, 1 px `border` stroke, no drop-shadow glow. Appear 4 px below the trigger, horizontally clamped to screen edges with 8 px gutter. Animate in with `motion.duration.fast` (140 ms) standard ease, translateY −4 → 0 and opacity 0 → 1; out is the reverse at `instant` (80 ms).

Popover perimeter rings use `material.popover`: edge alpha 0.12 dark / 0.16 light and inner catch-light 0.035 dark / 0.05 light. The e2 contact layer separates the edge; its softer ambient layers supply depth without a wide halo. Fill, perimeter, row selection and focus rings use the same circular corner path. CPU, GPU and fractional composition use the same 10 px corner cutout for popover shadows (20 px for the launcher), matching the native perimeter rather than the backdrop blur radius. Full-width launcher search rows use 4 px corners at their 16 px inset inside the 20 px launcher, consistently for selection, hover and press.

### 2.1 Hub (C logo): REMOVED 26 Nov (owner request); kept for reference only, no bar button opens it

Width 320 px. Three sections separated by `divider` lines, 8 px vertical padding between sections, 12 px horizontal padding.

1. **Workspaces** — horizontal row of 64 × 40 px workspace thumbnails, radius `sm`, 6 px gap. Active workspace: 2 px `accent` border. Click switches; drag reorders. "+" tile at end opens new workspace.
2. **Quick actions** — 2-column grid of 48 × 48 px tiles, radius `md`: Settings, Files, Terminal, Lock. Icon 22 px centred, label `caption` below. Hover: `hover` fill.
3. **System** — vertical list rows 36 px tall: Shut Down, Restart, Suspend, Log Out. Leading icon 18 px, trailing shortcut `caption` in `text_muted`. Destructive actions (Shut Down, Restart) use `danger` icon colour.

### 2.2 App launcher (opened from the brand-mark launcher button, §1.1)

Width **584 px** (7 × 72 + 6 × 8 + 2 × 16; this was written as 560, which cannot hold the tile values below: an arithmetic correction, 28 Nov), max-height 480 px, scrollable. 7-column grid of 72 × 92 px tiles (BL9015: 92 px holds the two-line label; it was 88 px for one line), 8 px gap, 16 px padding. Each tile: 32 × 32 px slot with 28 × 28 px flat-fill single-tone glyph optically centred (§iconography), `body` label (13 px / 18 px line-height) below on up to **two centred lines**, broken at spaces; a name that does not fit two lines is shortened in the **middle** of its second line (its start and end survive), never shrunk; the full name is the tooltip (BL9015, coordinator ruling 12 Dec (BL9015 wins)). Hover: `hover` fill, radius `md`. Click launches and closes. Search field at top (pill shape, `search` radius), auto-focused on open.

### 2.3 App menu (☰)

Variable width (min 200 px, max 320 px). Vertical list of menu items from the focused app's exported menu model. Each row: 32 px height, 12 px left padding, 18 px icon slot (may be empty), label, trailing shortcut in `caption` `text_muted`. Submenu indicator: 12 px chevron-right; submenu opens to the right (or left if near edge), same style. Separator: 1 px `divider`, 4 px vertical margin. Disabled item: 40 % opacity, no hover.

### 2.4 Status menus (Wi-Fi, volume, power/battery, user, notifications, date)

Same container as §2. BL3988: status popovers (Power, User, Volume, Wi-Fi) use `e2_lifted` shadow — same geometry as e2 with 1.25× alpha multiplier for stronger visual separation from the top bar. Volume popover heading shows percentage inline ("Volume · 75%") instead of a separate caption row. Shared patterns:

- **Toggle rows** (Wi-Fi, Bluetooth, Do Not Disturb): 36 px height, leading icon, label, trailing switch (pill, 36 × 20 px track, 16 px thumb). On-state: `accent` track, white thumb. Off-state: the `switch_off` track (the muted tone, `theme.token("switch_off")`), white thumb. BL1813: one decision for every switch: the shell's status switches (Wi-Fi, Bluetooth, Do Not Disturb) and Settings' 40 × 22 switch read the same `switch_off` token, so an off switch is the same colour in both. The earlier `border` track with a `text_muted` thumb was dropped: `border` is near the panel colour (an off switch nearly vanished on the glass) and the thumb must read as one white knob in both surfaces.
- **Sliders** (volume, brightness): 200 px wide, 20 px track height, pill thumb 16 × 16. Track fill `accent`, unfilled `border`.
- **Lists** (networks, calendar events, sessions): same row spec as app menu.
- **Calendar** (date popover): month grid, 28 × 28 px day cells, today = `accent` filled circle, selected = `selected` fill. Header with month/year `headline` and nav arrows.
- **Notification centre**: overflow menu (⋮) per group replaces inline Clear group button and gear icon; space.3 (12 px) inter-group gap; History button row at the bottom of the list opens the full notification history view.

### 2.5 Iconography (BL3982)

All application and system icons across Launcher, Store grid cards, and Files sidebar use a unified flat-fill single-tone glyph treatment:

- **Slot**: 32 × 32 px logical bounding box.
- **Optical size**: 28 × 28 px glyph centred within the slot (2 px inset on each side).
- **Style**: flat fill background with single-tone white glyph. No gloss, glare, specular highlights, drop shadows, or inner bevels. Background uses a subtle vertical gradient from the app's accent colour to a 10 % darker variant. Corner radius 8 px (20 % of slot).
- **Fallback**: when no themed icon is available, render a lettermark tile using the same flat-fill style with the app's initial in white on an accent-derived background.
- **Prohibited**: photorealistic artwork, 3D rendering, glossy reflections, metallic gradients, outer glows, and any effect that introduces specular highlights. The owner rule bans gloss, glare and specular highlights (depth-text-glass-rev1 preamble).
- **Surfaces**: Launcher grid tiles (§2.2), Store grid cards and featured hero, Files sidebar navigation icons. Status bar and session action icons follow their own surface-specific specs but share the no-gloss prohibition.
- **Colourful icons everywhere** (BL4096): extends this treatment to every surface that still uses monochrome outlines. See [`docs/design/icons/colourful-everywhere.md`](icons/colourful-everywhere.md) for the 14-hue palette, surface inventory, size/contrast contract, acceptance checks and migration work lines. Uses the shared `icon_tile` primitive from BL4083/BL4084. No gloss, glare or specular highlights (owner rule).

## 3. Window title bar and controls

Server-side decoration, always present (including maximized and XWayland). Height **28 px**. Background `title_bar` token. No app name displayed (owner rule WN1). Bottom edge: 1 px `divider` when window is active; absent when inactive.

Decoration frost uses `material.chrome` per `depth-text-glass-rev1.md §2.1`: blur 32 px, saturation 0.65, tint α 0.72 dark / 0.78 light, noise α 0.010 luminance-only; lift and luminance adaptation are not applied. Chrome retains its own theme opacity and sharp controls, text and perimeter lines. CPU and GPU use the same material; Reduce transparency and high contrast keep the title bar solid.

### 3.1 Traffic-light controls (left side)

Three round buttons, 12 px diameter, 8 px gap (centre-to-centre 20 px), the first button's hit area inset 20 px from the title bar edge (the 12 px disc sits centred in it, so its visible left edge is at 24 px). Each has its own non-overlapping 20 × 20 px pointer target, as required by §6; adjacent targets tile with no dead gap. Unified clients reserve 96 px for the cluster and its following gap. Colours are fixed identity tokens — the macOS set the maintainers chose in BL9984 (16 Dec 2026), not theme-derived:

| Button | Resting | Hover | Pressed | Inactive |
|---|---|---|---|---|
| Close | red `#FF5F57` | brighten 20 % | darken 8 % | neutral macOS grey |
| Minimize | amber `#FEBC2E` | brighten 20 % | darken 8 % | neutral macOS grey |
| Maximize / restore | green `#28C840` | brighten 20 % | darken 8 % | neutral macOS grey |

Hover brightness is a 20 % increase in linear-light sRGB relative luminance: decode each identity channel, multiply by 1.20, then encode again. This preserves the current identity hues without uneven channel clipping.

Inactive (BL9053, coordinator decision 12 Dec, macOS behaviour): an inactive window's three traffic lights are one neutral grey (`macos_buttons.inactive_grey`: `#85858C` dark, `#CDCDD0` light) — not a desaturated identity colour.

These values supersede the first §3.1 set (coral `#E8645A`, amber `#E8B44A`, teal `#5ABAA8`, 16 px gap, 28 px centre-to-centre), which BL5292's loop #99 review (2026-12-17-0226) found the paint no longer matched.

Icons (×, −, □ / ⧉) are 8 px, drawn in white; a focused window shows them at 50 % alpha at rest (BL9668: never "tiny unlabeled dots"), rising to 90 % on hover or when the pointer is within the title bar; an unfocused window shows none at rest. Hit target per button: 20 × 20 px centred on the glyph.

### 3.2 Title area

The SSD title area has no app-name, window-title or subtitle label (WN1; see §12). App identity is shown in the top bar. Actionable tab labels and toolbar actions may occupy the decoration. The remaining title area stays available for dragging and double-click to maximize; controls retain their hit targets.

### 3.3 Window states

- **Active:** full token colours, 1 px `border` outline on the whole window, elevation e4 shadow.
- **Inactive:** title bar and controls use muted palette (§3.1), shadow drops to e3, border becomes `divider`. Content is untouched.
- **Maximized:** title bar remains visible below the top bar; corner radii become 0 on the top two corners; traffic lights stay in place. Shadow removed (window is flush).
- **Tiled / snapped:** same as maximized for the occupied half; divider line on the shared edge.
- **Focus transition:** 140 ms standard ease cross-fade between active and inactive palettes. No scale or slide.

## 4. Focus, hover and pressed states

These apply everywhere unless a component specifies otherwise.

| State | Visual | Duration | Easing |
|---|---|---|---|
| Hover | `hover` token fill behind element, radius matches element | 140 ms | standard |
| Pressed | `selected` token fill | instant (80 ms) | crisp |
| Persistent selection | Opaque `selected` surface, narrow accent marker, normal foreground | stable until selection changes | sharp |
| Primary action | Full `accent` fill, `accent_fg` label | button states | sharp |
| Keyboard focus | 2 px `focus_ring` inset, radius = element radius − 2 px (min 2 px) | instant | — |
| Disabled | 40 % opacity, no hover/focus ring, pointer-events none | — | — |
| Drag source | 80 % opacity, elevation e3 shadow follows pointer | — | — |

Focus ring is never shown on pointer interaction; it appears only on keyboard navigation and persists until the next pointer event or blur.

When the focused control becomes disabled, clear its keyboard focus and accessible focused state immediately. Re-enabling it does not restore an old ring or activation target; fresh keyboard navigation can focus it again.

The selection marker derives from the current accent and adjusts toward readable selection ink to maintain 3:1 contrast on its body.

Primary hover and press use `accent_hover` and `accent_press`, with label contrast kept at 4.5:1. Keyboard focus keeps at least 3:1 contrast against the primary accent and the neutral, hover and selected surfaces in Obsidian Black and Sankasi Silver. Settings actions capture a press until release and remove pressed emphasis when dragged outside the button.

## Controls

Settings toggle switches have a **40 × 22 px pill track** and an **18 px circular
white knob**, inset 2 px from the track. The off track uses `muted`; the on track
uses `accent`. The knob moves between the left and right ends, so position also
communicates state. All dimensions are logical pixels and scale uniformly,
including at fractional display scales. Disabled switches keep the same shape
with the shared disabled veil and no activation target.

### Unified account row (Settings > Users)

Each user account is rendered as a 56 px tall row with:

- **Avatar**: 32 px circle at the left edge, 12 px card padding, with a 1 px `border` ring. Shows the user's picture when available, otherwise centred initials on a per-user accent-derived colour.
- **Name + role stack**: two lines vertically centred with the avatar. The top line is the display name in headline weight; the bottom line is the account type ("Administrator" or "Standard") in caption weight and `muted` colour. When the real name equals the username, only the username appears on the top line.
- **Flex spacer**: empty space between the name+role stack and the trailing controls, pushing the badge pill and Manage affordance toward the right edge.
- **Inline badge pill**: 18 px tall pill with `lg` radius (14 px per §7), accent fill, white text. Positioned before the Manage label with an 8 px gap. For the signed-in account, a second "You" pill follows the account-type pill with a 4 px gap.
- **Manage affordance**: right-aligned text action that opens the account detail expansion.

The autologin-selected account carries a 2 px accent left-border marker and its name renders in `fg` instead of `muted`.

### Sound device row reserved-column layout (BL3985)

Settings > Sound device rows use a fixed reserved-column layout to prevent overlap between icon, name, description, Test button, and waveform meter:

| Column | Width (logical px) | Notes |
|---|---|---|
| Icon | 24 | Port-type vector glyph, centred vertically in row |
| Gap | 8 | space.2 |
| Name stack | ≥180 | Primary name + secondary description; truncates with ellipsis |
| Gap | 8 | space.2 |
| Status | 72 | Latency/sample-rate caption in muted colour |
| Gap | 8 | space.2 |
| Test button | 64 | Right-aligned within column |
| Gap | 8 | space.2 |
| Waveform meter | 80 | Live input level visualisation |
| Pad | 16 | CARD_PAD on each side |

The right-reserved width is the sum of status + test + meter + gaps + pad. Rows that overflow truncate the name stack first; the reserved columns never shrink below their minimum widths. This supersedes the partial BL3936/BL3937 fixes where Sound rows still overlapped.

## 5. Typography scale

All sizes are logical px at scale factor 1; the compositor scales uniformly.

| Role | Size | Line | Weight | Use |
|---|---|---|---|---|
| display | 40 | 44 | 500 | Lock-screen clock, hero numbers |
| large_title | 26 | 32 | 600 | Full-screen surface titles (launcher "Applications") |
| title1 | 22 | 28 | 600 | Large page headline |
| title2 | 20 | 26 | 600 | Page title |
| title3 | 18 | 24 | 650 | Card title, sheet title |
| headline | 13 | 20 | 600 | List row title, button label, top-bar centre |
| body | 13 | 18 | 400 | Default pointer-device text |
| callout | 14 | 20 | 400 | Secondary body |
| caption | 12 | 16 | 400 | Metadata, hints, shortcuts |
| overline | 11 | 14 | 600 | Section label, uppercase, +8 % tracking |
| mono | 12 | 18 | 400 | Paths, hashes, IDs |
| figure | 32 | 36 | 500 | Tabular lining amounts, counts |

Body text contrast ≥ 4.5:1 on its surface in both themes (enforced by theme tokens). Never convey state by colour alone; every status carries a label or shape.

## 6. Spacing grid

Base unit **4 px**. Named spacings from `design/tokens.json` `space`:

| Token | Value | Use |
|---|---|---|
| space.1 | 4 | Tight inner padding, icon-to-text gap |
| space.2 | 8 | Control internal padding, small gaps |
| space.3 | 12 | Card padding, section gap |
| space.4 | 16 | Group margin, popover padding |
| space.5 | 20 | Panel padding |
| space.6 | 24 | Section separation |
| space.8 | 32 | Page margin on PC |
| row | 28 | Standard control row height |
| row_compact | 26 | Dense list row |
| card_pad | 12 | Card internal padding |
| section_gap | 12 | Between sections in a popover |

Grid: 12 columns on PC, 24 px gutter, 32 px margin. Touch target minimum 44 × 44 px (phone/tablet); pointer target minimum 28 × 28 px (desktop).

### 6.1 Settings pane density and scroll boundaries (BL3989)

All Settings panes follow these density rules per design uplift plan item 10:

- **Footer clearance**: every pane reserves `space.8` (32 px) below its last content row before the viewport bottom. This ensures scrollable content never crowds the window edge and provides adequate breathing room for dense panes (Sound, Keyboard, Network). Supersedes the earlier `space.5` (20 px) from BL3901.
- **Visible scroll indicator**: when pane content exceeds the viewport height, the scrollbar thumb is always visible (not only during hover or active scrolling). The track respects the footer clearance so the thumb stays within the padded area.
- **Overline margins / section gap**: SECTION_GAP = `space.6` (24 px) between heading groups and their cards. Section headings use `space.3` (12 px) top margin above the overline label and `space.2` (8 px) gap between the overline and the first card or control below it.
- **Card gaps**: CARD_GAP = `space.2` (8 px) between adjacent format cards in grid layouts. Adjacent cards within a pane use `space.3` (12 px) vertical separation; cards within a grouped section use `space.2` (8 px).

## 7. Radii

From `design/tokens.json` `radius.role`. Every corner in the OS uses one of these scale steps; nested corners are concentric (inner = outer − inset, with the shared 2 px minimum). Popover menu rows use `md` (10 px). When a row approaches a curved outer popover corner, cap its radius at outer minus inset (minimum 2 px); rows beside straight edges or fully inside the popover retain their 10 px corners.

| Role | Radius | Examples |
|---|---|---|
| xs | 4 px | Checkbox, focus inner |
| sm | 6 px | Badge, tooltip, chip, scrollbar thumb |
| md | 10 px | Menu, popover, control, field, tab, sidebar item |
| lg | 14 px | Card, window, notification, tile |
| xl | 20 px | Dialog, sheet, launcher, lock card |
| pill | 999 px | Switch, slider, progress, search field |

Squircle smoothing 0.6 for continuous corners on window (lg) and dialog (xl); menus and controls use circular arcs.

## 8. Shadows and elevation

### Dark-theme elevation addendum (BL3736 / BL4054)

On dark themes, elevation is communicated by a uniform 1 px **additive inside edge** plus a surface **tint lift**, both defined per level in `sankasi-themes.json` (`elevation.dark_edge`, `elevation.dark_lift`). Values are specified in linear light:

| Level | Edge α | Tint lift |
|-------|--------|-----------|
| e1    | 0.07   | +0.018    |
| e2    | 0.10   | +0.030    |
| e2_l  | 0.11   | +0.034    |
| e3    | 0.13   | +0.045    |
| e4    | 0.16   | +0.060    |

Light-theme rendering is unchanged; multiplicative shadow passes remain authoritative for light surfaces. Directional highlights or gloss on any elevated surface are prohibited — see `docs/design/dark-elevation.md` for the full acceptance checks and flat/gloss ban.

One elevation scale e0–e4, shadows tinted by the theme's `shadow` token (never pure black). From `design/tokens.json` `elevation.levels`:

| Level | Layers (y, blur, α) | Use |
|---|---|---|
| e0 | none | Flat surfaces, sidebars, toolbars |
| e1 | 1/1/0.12, 2/6/0.08 | Raised controls, cards, hover lift |
| e2 | 1/2/0.36, 6/14/0.26 (light 0.22, 0.18: depth-text-glass.md 1.1) | Menus, popovers, tooltips |
| e3 | 1/2/0.22, 4/8/0.14, 12/24/0.24, 32/64/0.30 | Top bar, notifications, launcher |
| e2_lifted | 1/2/0.36, 6/14/0.26, 16/32/0.14 (light 0.22, 0.18, 0.10) | BL3981: status popovers (Power, User, Volume, Wi-Fi), a soft ambient spread; `elevation.levels.2_lifted` |
| e4 | 1/2/0.24, 24/56/0.36 (light 0.18, 0.28: `design/tokens.json`, BL3981) | Active windows, dialogs, sheets |

BL3981 (design uplift plan): `material.bar` is blur 38, saturation 0.80, tint alpha 0.64 dark / 0.70 light. No catch-light, inner highlight or specular stroke is defined for windows: the owner rule bans gloss and glare (depth-text-glass-rev1 preamble); `material.window_catchlight` from the plan is deliberately not defined (coordinator ruling).

Inactive windows use e3 (a visibly smaller, softer shadow than the active window's e4; the ambient layers were raised 26 Nov so they read over a dark wallpaper). No glow under any surface. Reduce-transparency mode makes all materials solid and removes shadows. A focus reversal continues from the current rendered elevation and ring blend, including when another focus change arrives before the fade settles.

## 9. Motion

Lightweight desktop uses only *light* motion. No spring animations on shell surfaces; springs are reserved for future app-level interactions.

| Token | Duration | Use |
|---|---|---|
| instant | 80 ms | Press feedback, menu close, state snap |
| fast | 140 ms | Hover fill, popover open, focus ring |
| base | 220 ms | Window minimize/restore, workspace switch |
| slow | 360 ms | Window open, dialog enter, sheet slide |

Window open scales from 0.96 to 1.0 over the slow token (360 ms), with no overshoot.

Easing: `standard` cubic-bezier(0.2, 0.8, 0.2, 1) for all shell transitions. `crisp` for press release. No overshoot. Respect `prefers-reduced-motion`: when set, all durations become 0 ms and popovers appear instantly at final position.

## 10. Wallpaper

- Default wallpaper ships at native 4K resolution and tiles/stretches to fill every monitor independently.
- Wallpaper renders as the deepest layer; top bar glass tints against it.
- Changeable from Settings → Wallpaper; persisted across reboots (checklist WP2).
- No parallax, no video, no live effects (lightweight constraint).
- **Luminance validation**: shipped wallpapers must have ≥30% of pixels above CIE L* 25 so frosted glass surfaces (top bar, popovers, title bars) have visible backdrop structure to blur against. Validated at compositor startup via `wallpaper_luminance_ok()`; images below threshold log a warning.

## 11. Accessibility and internationalisation

- Body text ≥ 4.5:1 contrast in both themes (enforced by token audit).
- Status is never colour alone: badges carry text and shape; traffic-light buttons have distinct positions and icons on hover.
- Large-text scales (1.0, 1.15, 1.3, 1.5, 2.0) reflow all layouts; nothing clips.
- Indic scripts: line-height multiplied by script factor, min size 13 px, no letter-spacing, no italics, bold capped at 650.
- Arabic/Urdu: RTL layout mirrored; guillemets for quotes.
- All interactive elements reachable by keyboard; focus order matches visual order.

## App patterns

### Terminal chrome

- **Title bar**:  vibrancy region (blur 14 px, saturation 1.0, tint α 0.72 dark / 0.78 light) via  with .
- **Selected tab**: filled pill in  token with a 2 px accent indicator bar at the bottom of the active tab's pill.
- **Split icons**: 16 × 16 px SVG glyphs () for split-horizontal and split-vertical buttons.
- **Minimum tab width**: 120 px logical minimum enforced by  with  clamping in strip layout.

### Store cards and featured banner (BL3992)

- **Card material**: `material.popover` glass — blur 18 px, saturation 0.95, tint α 0.68 dark / 0.74 light per depth-text-glass-rev1.md §2.1. Tint colour `[20, 20, 25]` dark / `[240, 240, 245]` light, lifted 4 % on hover. Implemented in `apps/store/src/design.rs::card_surface()`.
- **Card shadow**: e1 elevation at rest; hover cards ease from e0 → e1 over the `shell.hover` token (140 ms). No outline in normal mode; hairline border only when shadows are disabled (reduce transparency, high contrast).
- **Card radius**: lg tier (14 px) from §7 Radii.
- **Featured banner**: compact height 120 px (reduced from 160 px), positioned above the app grid with a 12 px gap. Layout computed in `apps/store/src/browse_model.rs::featured_rect_w()`.
- **Lettermark fallback icons**: apps without an installed icon render a glass-tinted tile with the app's initial centred in body-large type. Tint derived from a stable hash of the app ID for visual identity. Implemented in `apps/store/src/design.rs::lettermark_tile()`.
- **Content area**: uses `material.popover` glass (blur 18 px, saturation 0.95, tint α 0.68 dark) instead of flat opaque background. See `apps/store/src/design.rs::content_area_glass()`.

## 12. What is explicitly excluded

These are removed from the lightweight desktop and must not appear in any render or build:

- Dock / Launch Rail
- Ask Sankasi panel, composer, field or chat sidebar
- Widgets, Home cards, Timeline
- Heavy spring animations, parallax, live wallpapers
- App-name labels in window title bars
- Any string containing "Linux"

A test in LT1 enforces this list.


## 13. Terminal Safety

Clipboard text waits for confirmation before any bytes reach the shell when it contains `sudo` (case-insensitive, anywhere) or meets the configured logical-line threshold. CR, LF and CRLF separate lines; a final terminator finishes its line without adding an empty copied row.

`paste_confirm_lines` in `terminal.json` defaults to 2. Setting it to 0 disables only the line-count check; the existing dangerous-command checks still apply. A higher threshold permits shorter multi-line pastes.

Paste again (normally Ctrl+Shift+V) accepts the captured offer, even if the clipboard has since changed. Other terminal input or a non-paste keyboard action cancels it; modifier presses alone retain it so the confirmation chord can be entered. Bracketed-paste markers and content are sent together only after acceptance.


### Terminal URL navigation

Hovering a detected link paints a 1 px accent underline over its visible text. Ctrl+left-click opens it with the system handler; ordinary clicks retain text-selection behaviour. Detection and input use the visible pane, text inset and scrollback position. OSC 8 labels activate their URI target, and scheme-less `www.` links open using HTTPS.


## 14. Welcome

The progress row places a numbered current-step/total label beside the active marker. Use Inter Semibold 600 at 11 px in a 14 px line box, independently of the body font, and keep the complete marker/label group centred. The total includes the summary step and follows the actual wizard flow. Completed and upcoming markers retain their distinct tones; the readable number supplies context beyond colour.

## Coordinator notes

### Review 2026-11-29-0934 (design 3.2/5): three claims checked against the spec and the screens

- **"Settings sidebar tiles: gradient backgrounds non-compliant" (20-28 settings screens): design wrong: owner rule allows flat gradient.** The owner's rule is flat icon tiles: a
  flat gradient with a white glyph and no gloss. `settings-icons.md` (the design team's own spec) specifies a colourful rounded-square tile with "a soft vertical
  gradient (flat tile)", a white glyph, theme-invariant colours, and no highlight rect or inner white border (the owner rejected the glare). The build's
  tiles are exactly that (measured on 23-settings-appearance: one soft vertical gradient per tile, white glyph, no gloss). No change.
- **"Launcher panel and grid tiles read as an opaque dark fill" (02/03 launcher): not real.** `material.launcher` in design/tokens.json is blur 22, saturation 0.95, tint alpha
  0.66 dark / 0.72 light, noise 0.014 / 0.012, as depth-text-glass-rev1 2.1 asks, and the compositor's glass tests assert them. Measured on 03-launcher-grid: the panel's
  pixels follow the wallpaper under it with a slope of 0.37 to 0.40 (a tint of alpha 0.66 transmits 0.34, plus the 5 % lift), so the glass is translucent at the specified
  strength; it reads dark because the wallpaper under it is dark navy. The grid tiles have no fill at all, only icons and labels. No change.
- **"Title bar shows the app name, violating WN1" (10/11/12/30): not real.** WN1 (section 3.2, section 12) bans an app name, window title or subtitle in the server-side title
  area. The "Files - Sankasi OS" text in 30-two-windows is the top bar's centre label (section 1: `<App Name> - Sankasi OS`), which the spec requires; the window decorations
  carry only the traffic lights, the Terminal's actionable tab and the Files toolbar, which section 3.2 allows. No change.

### Review 2026-11-29-1136 (Reviewer 2.7/5): the four lowest screens checked against the spec and the pixels

Real (fixed, rows BL2804 and BL2805): Settings > Power "Balanced" marker overlapping its title and captions crowding the titles (the profile rows now have an indicator
column, a title and a caption that never share a pixel); the volume popover track measured 16 px against section 2.4's 20 px (now 20 px, radius 10, thumb 16 px inside the end caps).

False or already ruled, no change:
- **Overview "Workspa..." truncates identity, repeated "Empty":** overview-strip section 6 is explicit: a tile text may be at most 56 px, "Workspace N" ellipsizes at that width, an
  unnamed empty workspace reads "Empty" alone and is never truncated. The build matches it (measured 02-overview: the active tile's caption is clipped at 56 px, the three others read
  "Empty" in the muted tone). The compound "Workspace 4 Empty" was rejected in the same section because it cannot fit 64 px.
- **Launcher "Firefox E...", "ImageMa...", "NVIDIA X...":** superseded. Section 2.2 now gives the label two centred lines and a middle ellipsis only when a
  name does not fit two (BL9015, coordinator ruling 12 Dec (BL9015 wins)); the one-line rule this note defended is retired.
- **Launcher "artwork appears small":** section 2.2 asks a 32 x 32 px icon in a 72 x 88 tile; measured 32 px. The glyphs inside the art carry their own padding.
- **Launcher Terminal count "floats below the label":** BL2445 placed the 18 px badge in the tile's bottom-right corner on purpose (so it never crowds the artwork); no spec text puts
  it on the icon. If the maintainers wants it attached to the icon corner, design must specify that first.
- **Volume "percentage on an awkward line":** BL1814 ruled it: the 232 px panel cannot hold the value beside a 200 px track, so the percentage is a right-aligned slot on the slider
  row's top edge. Still open as a design question, not a defect: moving it onto the heading row.
- **"Shadow gives little suspension", "perimeter texture", background texture comments:** material and elevation opinions with no measurable spec value; tracked by the compositor material rows.

### Review 2026-11-29-1818 (design 3.4/5): the four measured claims, checked with PIL on the review's own PNGs

None of the four holds; no code changes.

- **"Launcher panel 960 px against 584 px" (02, 03 launcher): wrong.** The measurement script assumed a *centred* panel and diffed against a desktop whose wallpaper moves; the
  launcher is anchored under the nine-dots button (section 2.2). A row scan at y 250 of 03-launcher-grid.png puts the panel's left edge at x 8 to 10 and its right edge at x 590 to 591:
  584 px outer width, as specified.
- **"Traffic lights 10 px against 12 px" (10, 11, 12, 30): wrong.** The 10 px came from a colour threshold that dropped the anti-aliased rim. Counting every coloured pixel of each button in
  10-files, 11-terminal and 12-store gives 12 x 12 px (x 8..19, 36..47 for the red one), centres 13.5, 41.5 and 69.5: 28 px apart, as specified.
- **"Settings sidebar icon fraction 0.76 against 0.61 +- 0.03" (20 to 25): wrong.** The 20 px sidebar tiles (all 20 x 20 on every row) carry glyphs of 10 to 12 px (the largest
  side over the tile): mean 0.58 with a generous white threshold and 0.56 with a strict one, rows with a 12 px glyph at 0.60, inside the 0.58 to 0.64 band of the tile-fix notes.
- **"Switcher tiles must be 328 x 224, gap 16, padding 24, selection 0.18, 3 px marker" (31): wrong in all five parts.** Measured on 31-switcher.png: tile height 224 (the overlay's
  263 px is 224 plus the 2 x 20 px vertical padding); gaps 16 px between every pair of tiles; 24 px from the panel edge to the first and last tile; the selected tile's fill over the
  unselected tile's surface estimates alpha 0.17 to 0.18 (blue and green channels); the accent marker is 3 px wide (x 496..498). Tile *widths* differ (243, 243, 240, 329, 328) because
  switcher-tiles.md's addendum A1.1 ("this addendum wins") makes the width follow the preview's aspect, 208 to 328 px, height 224: the review quoted the base spec's fixed 328 and
  missed the addendum (BL2365).

### Review 2026-12-18-1143 (loop #130): screen 11-terminal's two claims, checked against the owner and the pixels

Neither is a pixel defect on current main; no code changes.

- **"The title occupies the header despite the written no-title rule": the owner's own treatment, not a WN1 breach.** WN1 (§3.2, §12) bans an app-name label in the window title bar; the
  Terminal's window decoration carries none (the app name lives in the top bar, §1). What the header shows is what the owner ordered: BL9984 (16 Dec) — "ONE unified title bar, no tab
  strip for a single session: traffic lights at macOS size and spacing, then a folder icon + "<cwd> — <shell> — <cols>×<rows>" title in medium weight" — against the owner's macOS
  reference (design-review/mac-ref-terminal.png), which shows exactly that line as plain text after the traffic lights. The line is the session label, the same string the 2+ tab bar's
  tab label carries and §3.2 allows in the decoration as an actionable tab label — not an app-name or subtitle label. Its slot (after the traffic lights, ellipsis-clipped to the slot) is
  pinned by apps/terminal/src/bl5292_loop95_tests.rs.
- **"Terminal text is large relative to UI text" and "the tall default window": the capture ran the pre-owner defaults.** BL10085 (18 Dec 08:38) set the default to 11 px monospace
  opening 80×24. The capture's prompt glyphs measure 40 px tall at 2× (≈20 px logical) with a 68 px cell pitch in a 79×18 grid — the pre-BL10085 18/20 px era in a user-saved frame, not
  the default. A fresh window on main is 80×24 at 11 px; apps/terminal/src/bl10085_tests.rs pins both the font and the frame.

## Overview (BL3993)

The window overview (Super+Tab, hot corner, three-finger swipe up) uses these layout values per design uplift plan item 14:

- **Workspace strip height**: 80 px (`STRIP_H`). Provides vertical breathing room for workspace labels above the preview grid. Width remains 64 px (`STRIP_W`).
- **Preview max scale**: 60% of each window's own size (`MAX_SCALE = 0.6`). Smaller previews give more visual separation between windows and reduce the "wall of windows" effect. Was 90%.
- **Preview shadow**: active window casts e4 elevation; all other previews cast e3 elevation. Shadow is rendered only beneath the preview thumbnail, never as an outline. Implemented in `compositor/src/shell/overview.rs::preview_shadow()`.
- **Grid gap**: 24 px between preview cells (`GRID_GAP`). Workspace strips have 12 px gap (`STRIP_GAP`).
- **Label height**: 30 px reserved below each preview row for window title text (`LABEL_H`).

## Switcher (BL3993)

The Alt+Tab switcher overlay uses these framing values per design uplift plan item 14:

- **Card fill + marker only**: selected tile uses a filled background with a 3 px accent marker on the leading edge. No border, no outline, no additional decoration. Fill alpha ~0.18 over unselected surface.
- **App:title labels**: each switcher card shows the application name followed by the window title, separated by a colon (e.g. "Files: Documents"). Implemented via `card_label()` in `compositor/src/shell/switcher.rs`. Falls back to app_id when title is empty.
- **Tile dimensions**: height 224 px fixed; width follows preview aspect ratio (208–328 px). Gap 16 px between tiles, 24 px panel padding.
- **Shadow**: e3 elevation beneath each tile for suspension from the backdrop.

## App patterns

### Iconography (BL3982)

All application and navigation icons follow a flat, single-tone style:

- **Optical size**: 28 × 28 px glyph centred within a 32 × 32 px slot. The 2 px inset on each side provides optical breathing room and prevents edge clipping at fractional display scales.
- **Fill**: flat solid colour from the current palette role (`accent` for unselected app icons, `fg` for selected/focused, sidebar nav icons use `fg`). No gradients, gloss, glare, specular highlights or inner shadows.
- **Glyph**: single-tone silhouette or outline derived from the SVG source. Multi-colour or photorealistic icons are not used in Launcher tiles, Store cards or Files sidebar rows.
- **Surfaces**: Launcher grid tiles (72 × 88 px), Store app cards, and Files sidebar nav rows all apply these rules. Top-bar notification and volume icons retain their existing sizing but follow the same flat-fill treatment.

### Files composition (BL3990)

The Files app list view follows these layout rules:

- **Name column**: at most 40 % of the list pane width and at most 400 px (`NAME_CAP`), so metadata columns are never compressed by long filenames.
- **Metadata min-widths**: Size 90 px, Type 140 px, Modified 170 px. Columns hide gracefully from right to left when the pane is too narrow to fit them alongside Name.
- **Merged contextual bar**: the toolbar and contextual help share a single horizontal band; F1 toggles the help pane as an overlay rather than a separate stacked region.
- **Glass sidebar**: the sidebar uses the compositor's frosted glass material (`adapts_backdrop("sidebar")` returns true) with a soft vertical tint and a 1 px `divider` right edge. High-contrast mode replaces glass with a solid surface.
- **Bolder nav icons**: sidebar navigation icons are 24 × 24 px (was 20 × 20), centred vertically in the 36 px row, for improved recognisability at a glance.

