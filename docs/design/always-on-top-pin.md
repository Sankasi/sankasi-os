# Sankasi OS — Always-On-Top Pin & Launcher Recent Apps Spec

Owner-approved visual addendum to `look-and-feel.md`, `depth-text-glass-rev1.md`
and `focus-ring-and-rulings.md`. Resolves BL3375 (title-bar pin indicator) and
BL3328 (launcher recent-apps header). All values are exact; builders must not
interpolate. Tokens `surface.elevated`, `surface.interactive` and
`surface.overlay` do not exist in this system and must not be used.

---

## 1. Always-on-top pin indicator (BL3375)

### 1.1 Position

The pin sits in the server-side title bar (`look-and-feel.md` §3), on the left
cluster immediately after the traffic-light controls:

| Property | Value | Source |
|---|---|---|
| Horizontal position | 8 px visible right padding from the maximize/restore button's 20 × 20 hit target edge; i.e. the pin's 28 × 28 hit target begins at traffic-light cluster right edge + 8 px | `look-and-feel.md` §3.1 (BL9984 macOS metrics: 20 × 20 targets, 20 px hit inset; same spacing rhythm applies between clusters) |
| Vertical position | Centred in the 28 px title-bar height (hit target vertically centred; glyph centred within hit target) | `look-and-feel.md` §3 |
| Order | Traffic lights → **pin** → draggable title area | Extends §3.1 left cluster; does not intrude on §3.2 title area |
| Reserved width | 28 px (one standard pointer target per `look-and-feel.md` §6) | §6 pointer target minimum 28 × 28 px |

Unified clients that reserve 96 px for the traffic-light cluster and its
following gap (`look-and-feel.md` §3.1) must extend that reservation to
**132 px** (96 + 8 + 28) when the window is always-on-top-capable so the pin
never overlaps client-drawn toolbar content. When the window is not AOT-capable
(e.g. a dialog with no toggle), the pin is absent and the 96 px reservation
stands.

### 1.2 Size

| Property | Value | Notes |
|---|---|---|
| Hit target | 28 × 28 px | Matches top-bar and title-bar control targets (`look-and-feel.md` §1.3, §3.1) |
| Glyph canvas | 24 × 24 px line set | Per task brief; centred in hit target with 2 px optical padding per side |
| Stroke | 1.5 px, round caps, round joins | Per task brief; `currentColor` so the glyph inherits state colour |
| Visual size | 18 × 18 px bounding box inside the 24 × 24 canvas | Matches other title-bar glyphs (`look-and-feel.md` §3.1 icons are 8 px inside 12 px buttons; the pin is larger because it is a standalone indicator, not a traffic-light micro-glyph) |

Two glyphs ship:

- `icons/pin.svg` — outline pin (diagonal pin with ring head), stroke only,
  `fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"
  stroke-linejoin="round"`. Used for the **inactive** (not always-on-top) state.
- `icons/pin-filled.svg` — solid pin, `fill="currentColor" stroke="none"`. Used
  for the **active** (always-on-top) state. The filled form reads as "engaged"
  without introducing a second colour or a gloss highlight, per owner rule
  (flat, no gloss).

Both SVGs declare `viewBox="0 0 24 24"`, `width="24"`, `height="24"` and no
embedded style blocks so they inherit `color` from the compositor.

### 1.3 Colour

The pin uses existing text tokens; no new token is introduced.

| State | Token | Rationale |
|---|---|---|
| Inactive (normal stacking) | `text_muted` | Reads as a dormant affordance; matches inactive-window treatment (`look-and-feel.md` §3.3) where controls use the muted palette |
| Active (always-on-top) | `accent` | Communicates engaged persistent state without adding a new colour; `accent` is already the identity token for active indicators (top-bar app dot, calendar today, workspace border — `look-and-feel.md` §1.1, §2.4) |
| Hover (either state) | Inherits state token; background receives `hover` fill behind the 28 × 28 target | Per `look-and-feel.md` §4 hover row |
| Pressed | `selected` fill behind target; glyph colour unchanged | Per `look-and-feel.md` §4 pressed row |
| Keyboard focus | 2-colour ring (`focus_ring_outer` + `focus_ring_inner`) inset on the 28 × 28 target, radius `xs` (4 px) − 1 px = 3 px (min 2 px satisfied) | `focus-ring-and-rulings.md` §2.2; keyboard-only, never on pointer interaction |
| Inactive window | Entire pin (glyph + any hover/focus) uses muted palette at 60 % opacity, matching traffic-light inactive treatment (`look-and-feel.md` §3.1 table) | §3.3 inactive state |

`accent` against the title-bar `title_bar` token meets ≥ 3:1 for non-text
components (the pin is an icon ≥ 16 px, not body text); `text_muted` meets the
same threshold as a dormant indicator. Neither role requires 4.5:1 text contrast
because the pin is never the sole conveyance of state — the window menu carries
a redundant textual label (§1.6) and the stacking behaviour itself is the
primary signal (`look-and-feel.md` §5 / §11 "never convey state by colour
alone").

### 1.4 State change

The swap between outline and filled glyphs, and any accompanying colour
transition, uses **only** durations from `look-and-feel.md` §9:

| Transition | Duration | Easing | Notes |
|---|---|---|---|
| Toggle (AOT on ↔ off) | `instant` (80 ms) | `crisp` | Matches §9 "state snap" and the row's own "instant (80 ms) icon swap" requirement; cross-fade outline ↔ filled over 80 ms with no scale or slide |
| Hover enter | `fast` (140 ms) | `standard` | §9 hover fill |
| Hover leave | `fast` (140 ms) | `standard` | Symmetric with enter |
| Press | `instant` (80 ms) | `crisp` | §9 press feedback |
| Focus ring appear/disappear | Instant (0 ms) | — | `focus-ring-and-rulings.md` §2.2 |
| Active ↔ inactive window | `fast` (140 ms) | `standard` | `look-and-feel.md` §3.3 focus transition |

No spring, no overshoot, no bounce. `prefers-reduced-motion` collapses all
durations to 0 ms and swaps glyphs instantly at final state (`look-and-feel.md`
§9).

### 1.5 Tooltip

| Property | Value |
|---|---|
| Text (AOT active) | `Always on top — press Alt+F5 to disable` |
| Text (AOT inactive) | `Keep on top — press Alt+F5 to enable` |
| Style | `caption` (12 px / 16 px), `text_primary` on `popover` background, radius `sm` (6 px), elevation e2 (`look-and-feel.md` §2, §5, §8) |
| Delay | 400 ms hover before show, matching launcher tile tooltip convention (`focus-ring-and-rulings.md` §3.2) |
| Dismiss | On pointer leave, key press, or toggle action |

The shortcut named is **Alt+F5**, which the verified A3 build already uses
(`rows.txt` BL3375 note: "Alt+F5 and the window menu toggle it"). The row's
original `Super+T` conflicts with Terminal (BL184) and is explicitly rejected;
this spec does not rebind it. The tooltip text provides discoverability for the
correct shortcut without introducing a new binding.

### 1.6 Window-menu item

The window menu (opened via Alt+Space or the title-bar context action) gains a
toggle row:

| Property | Value |
|---|---|
| Label | `Always on Top` |
| Leading icon | `pin.svg` (outline) when unchecked; `pin-filled.svg` (filled) when checked; 18 × 18 px rendered, `text_primary` colour |
| Trailing shortcut | `Alt+F5` in `caption` `text_muted` |
| Row height | 32 px (`look-and-feel.md` §2.3 app-menu row) |
| Checked state | Opaque `selected` surface + narrow `accent` marker on the leading edge, normal foreground (`look-and-feel.md` §4 persistent-selection row) |
| Position | Immediately below `Maximize` / `Restore`, above any separator before `Close` | Groups stacking-related actions together |

The menu item is the authoritative textual label for the feature; the title-bar
pin is a secondary visual indicator. This satisfies `look-and-feel.md` §11
("status is never colour alone").

### 1.7 Accessibility

- Keyboard: Alt+F5 toggles AOT regardless of focus; when the pin has keyboard
  focus, Enter or Space also toggles. Focus ring uses the 2-colour treatment
  (`focus-ring-and-rulings.md` §2).
- Screen reader: the pin exposes `role="button"`, `aria-pressed="true|false"`,
  and `aria-label="Always on top"` so the state is announced independently of
  colour.
- High contrast: HC themes retain their existing `focus_ring` single solid ring
  (`focus-ring-and-rulings.md` §2.4); the pin glyph stays `currentColor` so it
  follows HC text colour automatically.
- Reduce transparency: glass materials resolve to opaque tokens; the pin's
  colour tokens are unchanged. Motion durations collapse to 0 ms.

---

## 2. Launcher recent-apps section (BL3328)

### 2.1 Ruling

**The recent-apps section requires a header and a divider.** Without them the
five tiles read as indistinguishable search results and the user cannot tell
where recency ends and ranked matches begin when the query is empty. The A3
build ships plain grid tiles with no separation; this spec adds the minimum
structure needed while preserving the existing tile geometry.

### 2.2 Header

| Property | Value | Source |
|---|---|---|
| Label | `Recent` | Single word; sentence case; no colon |
| Typography | `overline` (11 px / 14 px, weight 600, uppercase, +8 % tracking) | `look-and-feel.md` §5 overline role: "Section label, uppercase, +8 % tracking" |
| Colour | `text_muted` | Section labels are secondary chrome; matches popover section separators' visual weight |
| Left padding | 16 px | Aligns with launcher grid left padding (`look-and-feel.md` §2.2: 16 px padding) |
| Bottom margin | 8 px (`space.2`) | Tight separation between label and first tile row; consistent with popover section-gap rhythm (`look-and-feel.md` §6) |
| Top margin | 0 px on first appearance; 12 px (`section_gap`) when reappearing after search clear | Avoids double-spacing at panel open; restores breathing room after content swap |
| Max width | Same as grid content width (584 − 2 × 16 = 552 px) | Stays inside launcher padding |
| Truncation | None (single word never truncates) | — |

The header is **not** a clickable element and has no hover/focus state. It is
pure labelling chrome.

### 2.3 Divider

| Property | Value | Source |
|---|---|---|
| Orientation | Horizontal, full content width (552 px) | Spans the grid column extent |
| Height | 1 px hairline | Matches top-bar bottom edge and popover separator convention (`look-and-feel.md` §1, §2.3) |
| Colour | `divider` token at 40 % opacity | Same treatment as inactive top-bar hairline (`look-and-feel.md` §1.4); visible but subordinate to content |
| Vertical position | 4 px below the last recent-app tile row, 4 px above the next section (search results or bottom padding) | Symmetric breathing room; matches popover separator vertical margin (`look-and-feel.md` §2.3: 4 px vertical margin around separators) |
| Appearance | Present only when ≥ 1 recent app is shown; absent when section is hidden (search active or no history) | No orphaned divider |

The divider uses the `divider` token, not `border`. `border` is reserved for
window and control outlines; `divider` is the section-separation token
(`look-and-feel.md` §2.1, §2.3).

### 2.4 Tile treatment

Tiles themselves are **unchanged** from the A3 build and from
`look-and-feel.md` §2.2: 72 × 88 px, 32 × 32 px icon, one-line `body` label,
`hover` fill on pointer, instant press feedback, keyboard navigation over the
same list. No additional badge, timestamp, or "recent" marker is added to
individual tiles — the section header carries that semantics. Adding per-tile
markers would crowd the 72 px tile and conflict with the existing label
truncation contract.

### 2.5 Interaction with search

Per BL3328 and the A3 implementation: typing a search query hides the entire
recent-apps section (header, divider and tiles) and replaces it with ranked
matches. Clearing the query restores the section with the top-margin rule from
§2.2. The transition uses `instant` (80 ms) opacity cross-fade
(`look-and-feel.md` §9) so the swap feels immediate and does not introduce
layout motion.

### 2.6 Accessibility

- The `Recent` header is exposed as a group label (`role="group"`,
  `aria-labelledby`) for the tile list so screen readers announce the section
  before reading tile names.
- The divider is `aria-hidden="true"` (decorative).
- Keyboard navigation enters the tile grid from the search field with Down
  arrow; the header is not focusable.

---

## 3. Builder checklist

| Area | Item | Spec section | Acceptance criterion |
|---|---|---|---|
| shell/titlebar | Pin hit target 28 × 28 px, positioned 8 px right of traffic-light cluster | §1.1 | Measured in compositor; does not overlap client toolbar |
| shell/titlebar | Pin glyph 24 × 24 canvas, 1.5 px stroke, round caps/joins, currentColor | §1.2 | SVGs match; renders crisply at scale 2 |
| shell/titlebar | Inactive pin uses `text_muted`; active pin uses `accent` | §1.3 | Token audit; no literal hex |
| shell/titlebar | Toggle cross-fade 80 ms crisp; hover 140 ms standard | §1.4 | Frame capture confirms duration |
| shell/titlebar | Tooltip shows correct Alt+F5 shortcut, 400 ms delay | §1.5 | Hover test; text matches |
| shell/windowmenu | "Always on Top" row with pin icon, Alt+F5 shortcut, checked state | §1.6 | Menu opens; toggle works; icon swaps |
| shell/titlebar | Unified clients reserve 132 px when AOT-capable | §1.1 | Toolbar content does not underlap pin |
| launcher | "Recent" overline header, 11 px, uppercase, +8 % tracking, text_muted | §2.2 | Rendered label matches typography spec |
| launcher | 1 px divider at 40 % opacity, 4 px below tiles, 4 px above next section | §2.3 | Measured; absent when section hidden |
| launcher | Section hides on search, reappears on clear with 80 ms cross-fade | §2.5 | Type/clear cycle verified |
| accessibility | Pin exposes aria-pressed; Recent header labels tile group | §1.7, §2.6 | Screen-reader inspection |
| tokens | No use of surface.elevated / surface.interactive / surface.overlay | global | Grep confirms zero references |

---

## Appendix A — Files delivered

- `icons/pin.svg` — outline pin glyph, 24 × 24, 1.5 px stroke, currentColor
- `icons/pin-filled.svg` — filled pin glyph, 24 × 24, currentColor fill
- `icons-sheet.svg` — combined reference sheet (both glyphs at 1:1 and 2×)
- `icons-sheet.png` — rasterised sheet at 1200 px width (rsvg-convert output)

## Appendix B — Superseded / rejected values

| Rejected | Reason |
|---|---|
| Super+T shortcut for AOT | Conflicts with Terminal (BL184); Alt+F5 retained from A3 build |
| New `pin_active` / `pin_inactive` tokens | Unnecessary; `accent` and `text_muted` already satisfy contrast and semantic roles |
| Per-tile "recent" badge or timestamp | Crowds 72 px tile; section header carries semantics |
| Two-line launcher labels for recent apps | Rejected by `focus-ring-and-rulings.md` §3.2 (BL2091 stands) |
| surface.elevated / surface.interactive / surface.overlay tokens | Do not exist in this token system |