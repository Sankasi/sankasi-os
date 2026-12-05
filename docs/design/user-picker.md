# Sankasi OS — User Picker View Spec (Lock Screen & Greeter)

Owner: design. All values are exact logical px at 1×; compositor scales uniformly.
Colours are token names from `sankasi-themes.json`. This spec fills the roster-spec
gap identified in `lock-screen.md` §6.3 (BL2625 ruling). Where this spec conflicts
with `rows.txt` BL3076, **this spec wins** and the surviving fragments are listed in §9.

---

## 1. Scope and relationship to existing rulings

The user picker view is the full-card replacement for the lock card that appears when
the user activates the Switch User button (`lock-screen.md` §6.2). It's also the
initial view of the greeter on cold boot / logout when more than one account or a
guest session is available. The same component serves both contexts; only the entry
transition differs (§8).

This spec makes use of only tokens and values defined in:

- `look-and-feel.md` (typography §5, spacing §6, radii §7, motion §9, focus §4)
- `depth-text-glass-rev1.md` (glass materials §2.1, text-on-glass tokens §2, noise §1)
- `focus-ring-and-rulings.md` (2-colour ring geometry §2.2, glass contrast table §2.3)
- `avatars.md` (avatar sizes §5.3, border §5.2, fallback §5.4)
- `lock-screen.md` (Switch User button §6.2, crossfade ruling §6.1)

No new colour tokens are introduced. Glass text uses `text_primary_on_glass` and
`text_secondary_on_glass` as defined in `lock-screen.md` §2.

---

## 2. Container and material

| Property | Value | Source |
|---|---|---|
| Position | Same as lock card: centred on screen, vertical position per lock-card placement | `lock-screen.md` §6.3 ("inherits the lock card's position and size") |
| Width | 480 px | Derived: accommodates 4 tiles at 96 px + 3 × 16 px gap + 2 × 24 px padding = 480 px |
| Min height | 280 px | Avatar row + name labels + signed-in markers + bottom action row |
| Max height | 480 px | Ceiling before scrolling kicks in (§5) |
| Corner radius | `xl` (20 px) | `look-and-feel.md` §7: "xl \| 20 px \| Dialog, sheet, launcher, lock card" |
| Material | Darkened glass overlay (same as lock card) | `lock-screen.md` §6.3 |
| Glass treatment | `material.popover`: blur 18 px, saturation 0.95, tint α 0.68 dark / 0.74 light, luminance-only noise α 0.014 / 0.012 | `depth-text-glass-rev1.md` §2.1 table, §1.1 table |
| Perimeter edge | Edge alpha 0.10 dark / 0.14 light | `depth-text-glass-rev1.md` §4.2 (switcher/picker-class overlay edge) |
| Padding | 24 px all sides | `look-and-feel.md` §6: between `space.5` (20 px panel) and `space.6` (24 px section); matches lock-card internal padding convention |

---

## 3. Tile layout

### 3.1 Tile anatomy

Each user tile is a vertical stack, centred horizontally within the grid:

| Element | Size | Token / source | Notes |
|---|---|---|---|
| Avatar | 96 px diameter | `avatars.md` §5.3: "Lock screen user tile \| 96 px diameter" | Circular crop; 1 px `border` ring (`avatars.md` §5.2) |
| Name label | 13 px / 18 px line-height, weight 500 | `look-and-feel.md` §5: `body` role (default pointer-device text); weight 500 for emphasis over secondary metadata | `text_primary_on_glass`; single line, ellipsis truncation at tile width |
| Signed-in marker | 12 px / 16 px, weight 400 | `look-and-feel.md` §5: `caption` role | `text_secondary_on_glass`; reads "Signed in" or empty string |
| Vertical gap (avatar → name) | 8 px | `look-and-feel.md` §6: `space.2` | Consistent control-to-label gap |
| Vertical gap (name → marker) | 4 px | `look-and-feel.md` §6: `space.1` | Tight association between name and status |
| Tile width | 96 px (avatar-driven) | Avatar is the widest element; text truncates within this column | |
| Tile hit target | 96 × 140 px | Encompasses avatar + text + marker with comfortable pointer margin | Exceeds 28 × 28 px desktop minimum (`look-and-feel.md` §6) |

### 3.2 Grid arrangement

| Property | Value | Source / derivation |
|---|---|---|
| Orientation | Horizontal row, centred in container | Consistent with lock-card centred layout |
| Tile gap | 16 px | `look-and-feel.md` §6: `space.4` (group margin); matches BL3076 surviving value |
| Horizontal alignment | Centred within 480 px container | Visual balance |
| Vertical alignment | Tiles top-aligned; baseline of names aligns across tiles | Prevents jagged text when names differ in length |
| Max visible tiles without scrolling | **4** | 4 × 96 + 3 × 16 = 432 px content; fits within 480 − 48 = 432 px usable width at 24 px padding |

### 3.3 Overflow and scrolling

When the roster exceeds 4 tiles (including Guest and Other User entries):

| Property | Value | Source |
|---|---|---|
| Scroll direction | Horizontal | Row layout; vertical scroll would break tile grouping |
| Scroll indicator | Subtle 4 px tall pill scrollbar below tile row, `border` token at 40 % opacity, thumb uses `text_muted` at 60 % opacity | Consistent with launcher horizontal scroll convention (`look-and-feel.md` §1.1 running-app icons) |
| Scroll snap | Centre-snap to nearest tile | Ensures focused tile is always fully visible |
| Keyboard scroll | Arrow keys move focus; if focused tile is partially off-screen, scroll to centre it | Standard keyboard-nav contract |
| Max tiles before secondary overflow | **8** | Beyond 8 tiles, show only the first 7 plus an overflow indicator tile ("+N more") that opens a vertical list popover |
| Touch/pointer drag | Free horizontal scroll with momentum; rubber-band at edges using linear resistance 0.4× (`lock-screen.md` §3.4 swipe convention) | No springs (`look-and-feel.md` §9: "No spring animations on shell surfaces") |

---

## 4. Special entries

### 4.1 Guest account

The guest entry is invariably present when guest sessions are enabled by policy. It
appears **last** among named user tiles, before the "Other user..." entry.

| Property | Value | Source / notes |
|---|---|---|
| Avatar | Distinct guest icon: 96 px circle, `border` token ring, containing a 48 × 48 px person-outline glyph with a diagonal slash (standard "no-entry" modifier) | Glyph is `currentColor` using `text_secondary_on_glass`; background is a neutral gradient `#94A3B8` → `#64748B` matching the avatar fallback convention (`avatars.md` §5.4) |
| Name label | "Guest" | `body` 13 px / 18 px, weight 500, `text_primary_on_glass` |
| Signed-in marker | Always empty (guest cannot be pre-signed-in) | No caption rendered; space reserved to maintain alignment with other tiles |
| Position | Last named tile before "Other user..." | `rows.txt` BL3076: "Guest account shown last" — this fragment survives (§9) |
| Behaviour | Click/Enter starts a transient guest session; no password field | Standard guest-session semantics |

### 4.2 "Other user..." entry

Appears when the system supports manual username entry (domain join, LDAP, or
administrator-configured). Always the **final** tile in the row.

| Property | Value | Source / notes |
|---|---|---|
| Avatar | 96 px circle, `border` token ring, containing a 48 × 48 px "+" glyph centred, `currentColor` using `text_secondary_on_glass` | Background: same neutral gradient as Guest (`#94A3B8` → `#64748B`) |
| Name label | "Other user…" | `body` 13 px / 18 px, weight 500, `text_primary_on_glass`; ellipsis character is U+2026 |
| Signed-in marker | Always empty | Space reserved for alignment |
| Position | Final tile in row, after Guest | Distinct from named users; always reachable via End key |
| Behaviour | Click/Enter replaces the picker view with a username + password form (not specified here; separate credential-entry spec) | Transition: same 200 ms crossfade (§8) |

---

## 5. Maximum count before scrolling

| Scenario | Visible without scroll | Scroll threshold | Notes |
|---|---|---|---|
| Named users only (no guest, no other) | 4 | 5+ | Pure local accounts |
| Named users + Guest | 4 (Guest counts as a tile) | 5+ including Guest | Guest occupies one slot |
| Named users + Guest + Other user | 4 (both special entries count) | 5+ total | Both special entries occupy slots |
| Maximum before overflow indicator | 8 | 9+ | At 9+, tile 8 becomes "+N more" |

Rationale: 4 tiles at 96 px + 3 × 16 px gap = 432 px, which fits exactly within the
480 px container minus 2 × 24 px padding. A fifth tile would require either shrinking
avatars (breaking `avatars.md` §5.3) or introducing scroll. Scrolling at 5 preserves
the canonical avatar size and matches the horizontal-scroll convention already
established in the top bar's running-app row (`look-and-feel.md` §1.1).

---

## 6. Keyboard navigation and focus ring

### 6.1 Navigation model

| Key | Action | Source |
|---|---|---|
| Tab | Enters picker from Switch User button; moves focus to first tile | Standard tab order; `look-and-feel.md` §11: "All interactive elements reachable by keyboard" |
| Shift+Tab | Returns focus to Switch User button (or exits picker back to lock card) | Reverse tab order |
| Arrow Right | Move focus to next tile; wraps to first tile at end | Horizontal grid navigation; consistent with `avatars.md` §6.3 arrow-key convention |
| Arrow Left | Move focus to previous tile; wraps to last tile at start | Mirror of Right |
| Home | Jump to first tile | `avatars.md` §6.3 |
| End | Jump to last tile ("Other user..." if present, else Guest, else last named user) | `avatars.md` §6.3 |
| Enter / Space | Activate focused tile (open password field for named user, start guest, open credential form for Other user) | `look-and-feel.md` §1.4: "Enter opens" |
| Escape | Crossfade back to lock card (200 ms, §8) | `lock-screen.md` §6.3: "Exit animation: 200 ms crossfade back to lock card on Escape/back" |

Focus order matches visual order (`look-and-feel.md` §11: "focus order matches visual
order"). The picker is a single focus trap while active; Tab doesn't escape to
background elements.

### 6.2 Focus ring

The picker tiles use the 2-colour focus ring defined in `focus-ring-and-rulings.md` §2.

| Property | Value | Source |
|---|---|---|
| Ring type | 2-colour (outer + inner) | `focus-ring-and-rulings.md` §2: "single solid ring colour cannot satisfy ≥ 3:1 against both a variable glass backdrop and the light/dark text it surrounds" |
| Outer stroke | 1 px, `focus_ring_outer` (#FFFFFF dark / #000000 light) | `focus-ring-and-rulings.md` §2.1, §2.2 |
| Inner stroke | 1 px, `focus_ring_inner` (#0A1828 dark / #F0F4FA light) | `focus-ring-and-rulings.md` §2.1, §2.2 |
| Total ring width | 2 px | `focus-ring-and-rulings.md` §2.2 |
| Ring radius | Element radius − 1 px = 48 − 1 = **47 px** (avatar is circular, radius = 48 px) | `focus-ring-and-rulings.md` §2.2: "Element radius − 1 px (min 2 px)" |
| Offset | 0 px (flush inset to avatar boundary) | `focus-ring-and-rulings.md` §2.2 |
| Trigger | Keyboard navigation only; never on pointer interaction | `focus-ring-and-rulings.md` §2.2; `look-and-feel.md` §4: "Focus ring is never shown on pointer interaction" |
| Transition | Instant (no animation) | `focus-ring-and-rulings.md` §2.2; `look-and-feel.md` §4 table |
| Contrast validation | Outer vs glass surface ≥ 9.44:1 dark / 11.36:1 light; inner vs `text_primary_on_glass` ≥ 16.07:1 dark / 15.29:1 light | `focus-ring-and-rulings.md` §2.3 glass (single) rows |

The ring encircles the **avatar only**, not the full tile. The name and marker are
associated with the avatar by proximity and don't need their own ring. This matches
the Settings avatar picker convention (`avatars.md` §6.2: selection state is a ring on
the avatar circle).

### 6.3 Hover and pressed states

| State | Visual | Duration | Source |
|---|---|---|---|
| Hover | `surface_glass_hover` rgba(255,255,255,0.06) fill behind avatar circle | 140 ms ease-out | `lock-screen.md` §4.4 hover row; `look-and-feel.md` §9: `fast` token = 140 ms |
| Pressed | `surface_glass_pressed` rgba(255,255,255,0.10) fill behind avatar circle | Instant (80 ms) | `lock-screen.md` §4.4 pressed row; `look-and-feel.md` §9: `instant` token = 80 ms |
| Focus + hover | Ring visible; hover fill suppressed (ring takes precedence) | — | `look-and-feel.md` §4: focus ring persists until pointer event clears it |

---

## 7. Selected / signed-in state

### 7.1 Signed-in marker

A user who has an active session (locked but not logged out) displays the caption
"Signed in" below their name. This is the **only** signed-in indicator; no badge, dot,
or overlay appears on the avatar itself (`avatars.md` §8: "No avatar badges, status
dots, or overlays on the avatar itself").

| Property | Value | Source |
|---|---|---|
| Text | "Signed in" | Localised string |
| Role | `caption` (12 px / 16 px, weight 400) | `look-and-feel.md` §5 |
| Colour | `text_secondary_on_glass` | Glass surface; meets ≥ 4.5:1 (`lock-screen.md` §2.2) |
| Absent state | Empty string; vertical space preserved for alignment | Prevents layout shift when signing in/out |

### 7.2 Active / targeted user

When a user tile is activated (Enter/Space/click), the picker crossfades to the
password entry view for that user. There's no persistent "selected" state within the
picker itself; the picker is a transient navigation surface, not a selection widget.
This distinguishes it from the Settings avatar picker (`avatars.md` §6.2) which uses
a persistent `accent` ring for selection.

---

## 8. Transitions

All transitions use durations from `look-and-feel.md` §9. **No spring animations**
(`look-and-feel.md` §9: "No spring animations on shell surfaces; springs are reserved
for future app-level interactions").

### 8.1 Entry (lock card → picker)

| Property | Value | Source |
|---|---|---|
| Animation | Crossfade (opacity 0 → 1 for picker, 1 → 0 for lock card content) | `lock-screen.md` §6.1: "crossfades the lock card to a user-picker view" |
| Duration | 200 ms | `lock-screen.md` §6.2: "Activation: Crossfade 200 ms standard ease to user-picker view" |
| Easing | Standard cubic-bezier(0.2, 0.8, 0.2, 1) | `look-and-feel.md` §9 |
| Transform | None (pure opacity) | Crossfade, not slide or scale |
| Reduced motion | Instant swap (0 ms) | `look-and-feel.md` §9: "prefers-reduced-motion: when set, all durations become 0 ms" |

### 8.2 Exit (picker → lock card)

| Property | Value | Source |
|---|---|---|
| Trigger | Escape key, Back key, or clicking outside the picker bounds | `lock-screen.md` §6.3 |
| Animation | Crossfade (reverse of entry) | `lock-screen.md` §6.3: "200 ms crossfade back to lock card on Escape/back" |
| Duration | 200 ms | Same as entry |
| Easing | Standard cubic-bezier(0.2, 0.8, 0.2, 1) | Same as entry |
| Reduced motion | Instant swap (0 ms) | Same as entry |

### 8.3 Greeter entry (cold boot / logout)

When the picker is the initial greeter view (no lock card to crossfade from):

| Property | Value | Source |
|---|---|---|
| Animation | Opacity 0 → 1 (fade-in only, no outgoing surface) | No lock card to crossfade against |
| Duration | 200 ms | Matches lock-card crossfade duration for consistency |
| Easing | Standard cubic-bezier(0.2, 0.8, 0.2, 1) | `look-and-feel.md` §9 |
| Reduced motion | Instant appearance (0 ms) | `look-and-feel.md` §9 |

### 8.4 Tile activation transition

Activating a tile (named user → password field, Guest → session start, Other user →
credential form) uses the same 200 ms standard-ease crossfade. The picker fades out
and the target view fades in. No scale, no slide, no spring.

---

## 9. Relationship to rows.txt BL3076

Row BL3076 (`rows.txt`) requests: *"lock screen shows avatar row (max 5 users, 48 px
avatars, `md` radius, 16 px gap) below clock; selected avatar scales to 56 px over
`fast` (140 ms); click enters password field for that user. Guest account shown last
with distinct icon."*

The BL2625 ruling in `lock-screen.md` §6.1 **rejects** the always-visible avatar row
in favor of the crossfade-to-picker-view pattern. However, several BL3076 values
survive as design inputs to this spec:

| BL3076 fragment | Status in this spec | Disposition |
|---|---|---|
| "max 5 users" | Modified to **4 visible without scroll**, scroll at 5+ | §5. Rationale: 96 px avatars (per `avatars.md` §5.3) cannot fit 5 in 480 px without scroll. BL3076's 48 px avatar size is overridden by `avatars.md` §5.3's 96 px lock-screen size. |
| "48 px avatars" | **Overridden**: 96 px per `avatars.md` §5.3 | §3.1. `avatars.md` is the authoritative avatar-size spec; BL3076's 48 px conflicts with it. |
| "`md` radius" | **Not applicable**: avatars are circular (radius = 50%), not rounded-rect | §3.1. `md` (10 px) applies to rectangular controls; circles use percentage radius. |
| "16 px gap" | **Adopted verbatim** | §3.2. Matches `space.4` group margin. |
| "below clock" | **Rejected**: picker is a full-card replacement, not a sub-clock row | §1. BL2625 ruling explicitly rejects sub-card placement. |
| "selected avatar scales to 56 px over `fast` (140 ms)" | **Rejected**: no scale animation on selection | §7.2. Picker is transient navigation, not persistent selection. Scale animation would violate the no-spring/no-heavy-motion constraint (`look-and-feel.md` §9, §12). |
| "click enters password field for that user" | **Adopted** (generalised) | §6.1 Enter/Space behaviour. Extended to keyboard activation and to Guest/Other-user entries. |
| "Guest account shown last" | **Adopted verbatim** | §4.1. Guest is last named tile before "Other user...". |
| "distinct icon" (Guest) | **Specified here** for the first time | §4.1. Person-outline with diagonal slash on neutral gradient background. |

**Summary:** BL3076's gap (16 px), guest-last ordering, and click-to-authenticate
behaviour survive. Its avatar size (48 px), max-count (5), radius (`md`), placement
(below clock), and scale animation are all overridden by this spec or by prior
authoritative specs (`avatars.md`, `lock-screen.md` §6).

---

## 10. Builder checklist

| Area | Item | Spec section | Acceptance criterion |
|---|---|---|---|
| shell/picker | Container 480 px wide, xl (20 px) radius, popover glass | §2 | Measured; glass params match depth-text-glass-rev1 §2.1 |
| shell/picker | Tiles: 96 px circular avatar, 1 px border, body name, caption marker | §3.1 | Avatar size matches avatars.md §5.3 |
| shell/picker | Tile gap 16 px, 4 tiles visible without scroll | §3.2, §5 | Layout measured at 480 px container |
| shell/picker | Horizontal scroll at 5+ tiles, centre-snap | §3.3 | Scroll indicator visible; snap centres tile |
| shell/picker | Guest tile: person-slash glyph, neutral gradient, last position | §4.1 | Icon distinct from named-user avatars |
| shell/picker | Other user tile: "+" glyph, neutral gradient, final position | §4.2 | Always last in row |
| shell/picker | 2-colour focus ring on avatar: outer #FFFFFF/#000000, inner #0A1828/#F0F4FA, radius 47 px | §6.2 | Ring visible on keyboard nav only; contrast ≥ 3:1 per focus-ring §2.3 |
| shell/picker | Hover: surface_glass_hover 140 ms; Pressed: surface_glass_pressed instant | §6.3 | Timing verified |
| shell/picker | Signed-in marker: caption, text_secondary_on_glass, no avatar badge | §7.1 | No dot/badge on avatar |
| shell/picker | Entry crossfade 200 ms standard ease from lock card | §8.1 | Duration and easing verified |
| shell/picker | Exit crossfade 200 ms on Escape | §8.2 | Reverse of entry |
| shell/picker | Greeter fade-in 200 ms (no outgoing surface) | §8.3 | Matches lock-card duration |
| shell/picker | No spring animations anywhere | §8 preamble | Verified: all transitions use standard ease |
| shell/picker | Reduced motion: all durations 0 ms | §8.1–8.3 | Instant swap under prefers-reduced-motion |
| audit | BL3076 row marked as partially superseded by this spec | §9 | rows.txt annotation updated |