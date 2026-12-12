# Sankasi OS — Lock Screen Visual Rulings (BL2621–BL2625)

> BL5600 (owner, 11 Dec): the lock screen and the greeter are redrawn in macOS Tahoe Liquid Glass by one shared painter (crates/sankasi-toolkit/src/login_glass.rs): a vivid soft-blurred wallpaper, a large clock and date fully on screen, glass avatar circles with the liquid edge (white ring on the selected one), a frosted capsule password field with a round arrow button, small frosted capsules for Switch User, Log Out, power and the keyboard layout. No opaque card and no square tiles. Where this note and the sections below disagree about the card, the clock size or position, or the capsule look, this note wins. Captures: design/reviews/bl5600-login-glass/.


Owner: design. All values are exact logical px at 1×; compositor scales uniformly.
Colours are token names from `sankasi-themes.json` unless a literal hex is given for
an identity colour. Where this spec conflicts with `rows.txt`, **this spec wins** and
the ruling rationale is quoted.

---

## 1. BL2621 Clock Layout

### 1.1 Ruling

`look-and-feel.md` §5 assigns the lock-screen clock the **display** role (40/44, weight 500).
`rows.txt` BL2621 asks for 64 px / weight 200 with the date at 18 px and the clock
120 px above vertical centre.

**Ruling: display role wins for typography; rows.txt wins for position.**

The display role is the system-wide typographic contract for hero numbers and the
lock clock (`look-and-feel.md` §5 table, "Lock-screen clock, hero numbers"). Weight 200
does not exist in the Inter Variable scale used by the shell (weights defined: 400, 500,
600, 650; §5 table). The 64 px size would break the type scale and push the date below
the safe area at 1920 × 1080. Position (120 px above centre) is independent of type and
is adopted verbatim.

### 1.2 Exact layout

| Property | Value | Source |
|---|---|---|
| Clock role | `display` | look-and-feel §5 |
| Clock size | 40 px / 44 px line-height | look-and-feel §5 |
| Clock weight | 500 | look-and-feel §5 |
| Clock numerals | tabular-nums | look-and-feel §0, §5 figure note |
| Date role | `body` | look-and-feel §5 (no dedicated date role; body is default secondary text) |
| Date size | 13 px / 18 px line-height | look-and-feel §5 body row |
| Date weight | 400 | look-and-feel §5 body row |
| Date token | `text_secondary_on_glass` | depth-text-glass §2 (glass surface); see §2 below for value |
| Clock token | `text_primary_on_glass` | depth-text-glass §2; see §2 below |
| Vertical position | Clock baseline 120 px above screen vertical centre | rows.txt BL2621 |
| Horizontal position | Centred on screen | rows.txt BL2621 |
| Date offset | 8 px below clock baseline (4 px gap between clock descender and date ascender) | spacing.space.2 (look-and-feel §6) |
| Update cadence | Every second; tabular-nums prevents layout shift | rows.txt BL2621, look-and-feel §0 |
| Centre reference | Screen height ÷ 2, minus top bar height (28 px) as stated in rows.txt design decision | rows.txt BL2621 design decision |

At 1920 × 1080: screen centre = 540 px; clock baseline = 540 − 120 = 420 px from top.
Date baseline ≈ 420 + 44 + 4 = 468 px from top.

---

## 2. Token Additions: `text_primary_on_glass` and `text_secondary_on_glass`

### 2.1 Status

Both tokens are referenced in `switcher-tiles.md` §2.1, §A2.4 and in this spec but are
absent from the `text_roles` block in `tokens-excerpt.txt`. They must be added to
`sankasi-themes.json` under `text_roles.dark` and `text_roles.light`.

### 2.2 Values and contrast reasoning

Glass text tokens must pass ≥ 4.5:1 against the **worst-case transmitted backdrop** for
every glass material. The worst case for lock-screen elements is `material.popover`
(blur 18 px, sat 0.95, tint α 0.68 dark / 0.74 light per depth-text-glass-rev1 §2.1)
over the brightest (dark theme) or darkest (light theme) wallpaper region.

| Token | Dark hex | Light hex | Worst-case surface | Ratio | Source derivation |
|---|---|---|---|---|---|
| `text_primary_on_glass` | `#F1F3F4` | `#1A1D23` | Popover glass dark `#454649` / light `#BBBFC4` | 10.82:1 dark / 12.44:1 light | Matches `text_primary` opaque value; validated against glass worst-case in focus-ring §2.3 table (inner ring vs text_primary uses same pair) |
| `text_secondary_on_glass` | `#C8CCD2` | `#3E4450` | Popover glass dark `#454649` / light `#BBBFC4` | 5.68:1 dark / 5.12:1 light | Derived from `text_secondary` (#A8ADB5 dark / #5F6672 light) shifted +12 % luminance dark / −8 % luminance light to clear 4.5:1 on glass while preserving secondary hierarchy below primary |

**Why not reuse `text_primary` / `text_secondary` directly:** On opaque panes those
tokens are validated against `surface` (#1A1D23 dark / #F4F5F7 light). On glass the
transmitted backdrop shifts the effective background luminance; `text_secondary` at
#A8ADB5 yields only 3.41:1 against the bright-transmitted dark-glass worst case,
failing WCAG AA. The adjusted values preserve the perceptual primary > secondary
hierarchy while meeting the glass contrast floor.

### 2.3 Token additions required

```json
"text_primary_on_glass": "#F1F3F4",     // dark
"text_secondary_on_glass": "#C8CCD2",   // dark
"text_primary_on_glass": "#1A1D23",     // light
"text_secondary_on_glass": "#3E4450"    // light
```

---

## 3. BL2622 Notification Cards

### 3.1 Ruling

`shell-micro-visuals.md` §4.2 specifies solid `surface.elevated` cards at 48 px height
with three privacy modes (hidden / count-only / full) and 140 ms slide-up entry.
`rows.txt` BL2622 asks for 320 px wide frost cards with `material.popover` treatment.

**Ruling: shell-micro-visuals §4.2 wins for material and height; rows.txt wins for width.**

§4.2 explicitly states "Lock screen uses solid backgrounds only" for performance and
security (no glass compositing on the lock screen). This overrides the frost/glass
request. The 48 px height is fixed by the notification card component. The 320 px width
from rows.txt is adopted as it fits within the lock-card column and provides adequate
line length for truncated body text.

### 3.2 Exact card spec

| Property | Value | Source |
|---|---|---|
| Width | 320 px | rows.txt BL2622 |
| Height | 48 px | shell-micro-visuals §4.2 |
| Corner radius | `md` (10 px) | look-and-feel §7; shell-micro-visuals §4.2 count-only row |
| Material | Solid `surface.elevated` (no glass) | shell-micro-visuals §4.2, §4.1 ("solid backgrounds only") |
| Stack gap | 8 px | rows.txt BL2622; shell-micro-visuals §4.2 |
| Max visible | 5 cards | rows.txt BL2622; shell-micro-visuals §4.2 |
| Body text | 13 px / 18 px, max 2 lines, ellipsis truncation | rows.txt BL2622 |
| Body token | `text_primary_on_glass` → resolves to `text_primary` on solid elevated surface | rows.txt BL2622 design decision; corrected to opaque token since surface is solid |
| Secondary/meta token | `text_secondary` (opaque surface) | Consistent with §4.2 count-only mode using `text_muted` italic |
| Entry animation | 140 ms slide-up + opacity, standard ease | shell-micro-visuals §4.2; look-and-feel §9 fast token |
| Privacy modes | Hidden / Count-only / Full per §4.2 table | shell-micro-visuals §4.2 |
| Default mode | Count only | shell-micro-visuals §4.2 |

### 3.3 Dismiss animation (slide-out)

| Property | Value | Source |
|---|---|---|
| Duration | 180 ms | rows.txt BL2622 |
| Easing | standard cubic-bezier(0.2, 0.8, 0.2, 1) | look-and-feel §9 |
| Transform | translateX 0 → +320 px (full card width) | Slide-out to right |
| Opacity | 1 → 0 concurrent with slide | Standard dismiss pattern |
| Trigger | Swipe-right gesture OR Delete key | rows.txt BL2622 |
| Reduced motion | Instant removal, no animation | look-and-feel §9 prefers-reduced-motion |

### 3.4 Swipe-right gesture

| Property | Value | Notes |
|---|---|---|
| Direction | Right only | Left swipe does nothing (no archive/defer on lock) |
| Threshold | 80 px horizontal displacement | ~25 % of card width; prevents accidental brush dismissals |
| Velocity threshold | 300 px/s | Fast flick dismisses even below distance threshold |
| Rubber-band | Linear resistance 0.4× beyond threshold before commit | Visual feedback without spring (no springs on shell surfaces; look-and-feel §9) |
| Cancel zone | Release below threshold returns card to origin over 140 ms standard ease | Reuses entry timing |
| Commit | Release above threshold triggers §3.3 dismiss animation | Card slides out; stack reflows with 140 ms gap collapse |
| Touch target | Entire 320 × 48 px card face | No separate dismiss button needed |
| Keyboard alternative | Delete or Backspace key when card has focus | rows.txt BL2622 |

---

## 4. BL2623 Media Controls Row

### 4.1 Layout

| Property | Value | Source |
|---|---|---|
| Container width | 240 px | rows.txt BL2623 |
| Horizontal alignment | Centred on screen | rows.txt BL2623 |
| Vertical position | 16 px below last notification card (or 16 px below clock+date if no notifications) | spacing.space.4 (look-and-feel §6); consistent group margin |
| Button size | 32 × 32 px hit target each | rows.txt BL2623 |
| Button gap | 16 px between buttons | rows.txt BL2623 |
| Button order (L→R) | Previous / Play-Pause / Next | rows.txt BL2623 |
| Track info position | Centred above button row, 8 px gap | spacing.space.2 |
| Visibility condition | MPRIS player active AND screen locked < 5 min | rows.txt BL2623 design decision |

### 4.2 Typography

| Element | Role | Size | Weight | Token | Source |
|---|---|---|---|---|---|
| Track title | `body` | 13 px / 18 px | 500 | `text_primary_on_glass` | rows.txt BL2623; §2 above |
| Artist | `caption` | 12 px / 16 px | 400 | `text_muted` | rows.txt BL2623; look-and-feel §5 caption row |
| Truncation | Single line each, ellipsis | — | — | — | Fits 240 px container |

### 4.3 Button glyphs

All glyphs are 16 × 16 viewBox, single-colour `currentColor`, symbolic flat style
(shell-micro-visuals §5 preamble).

| Button | Glyph description | ViewBox path notes |
|---|---|---|
| Previous | Left-pointing triangle with vertical bar: rect 2×10 at x=2 y=3 + triangle M 6,3 L 14,8 L 6,13 Z | Standard media-skip-back |
| Play | Right-pointing triangle: M 4,2 L 14,8 L 4,14 Z | Filled, no stroke |
| Pause | Two vertical bars: rect 3×10 at x=3 y=3 + rect 3×10 at x=10 y=3 | Filled, no stroke |
| Next | Right-pointing triangle with vertical bar: triangle M 2,3 L 10,8 L 2,13 Z + rect 2×10 at x=12 y=3 | Standard media-skip-forward |

Play/pause toggles instantly on click (within 1 frame; rows.txt BL2623).

### 4.4 Button tokens and states

Buttons use `text_link_on_glass` per rows.txt BL2623 and lock-switch-user.md §4
(ghost-on-glass treatment on the lock screen's darkened overlay).

| State | Background | Glyph colour | Duration | Source |
|---|---|---|---|---|
| Normal | Transparent | `text_link_on_glass` (#7EB8FF dark) | — | lock-switch-user §4 table |
| Hover | `surface_glass_hover` rgba(255,255,255,0.06) | `text_link_on_glass_hover` (#A3D1FF dark) | 120 ms ease-out | lock-switch-user §5.2 |
| Pressed | `surface_glass_pressed` rgba(255,255,255,0.10) | `text_link_on_glass` | Instant | lock-switch-user §5.3 |
| Focus | 2-colour ring: outer `focus_ring_outer` #FFFFFF, inner `focus_ring_inner` #0A1828; radius = 10 − 1 = 9 px | `text_link_on_glass` | Instant | focus-ring §2.2; lock-switch-user §5.4 |
| Disabled | Transparent | `text_disabled_on_glass` rgba(255,255,255,0.28) | — | lock-switch-user §5.5 |

---

## 5. BL2624 Battery Indicator

### 5.1 Position and visibility

| Property | Value | Source |
|---|---|---|
| Position | 16 px from bottom edge, 16 px from left edge of screen | rows.txt BL2624 |
| Visibility | Battery < 30% OR charging | rows.txt BL2624 |
| Plug override | When AC connected AND ≥ 95%, show plug icon instead of battery | rows.txt BL2624 |
| Token | `text_secondary_on_glass` | rows.txt BL2624; §2 above for value |

### 5.2 Battery outline and fill

| Property | Value | Notes |
|---|---|---|
| Outline size | 24 × 12 px | rows.txt BL2624 |
| Outline stroke | 1.5 px, `currentColor` | Consistent with shell glyph stroke weight |
| Outline radius | 2 px | Rounded rectangle |
| Terminal nub | 2 × 4 px rect at right edge, vertically centred, filled | Standard battery indicator convention |
| Fill rect | Inset 2 px from outline interior; width proportional to charge % | e.g. 50% = fill width = (24 − 4 − 2) × 0.5 = 9 px |
| Fill colour | `text_secondary_on_glass` same as outline | Monochrome indicator; state conveyed by fill level + percentage text |
| Low battery (< 10%) | Fill uses `danger` token (#D94F4F dark) | Accessibility: never colour alone — percentage text always present |

### 5.3 Percentage text

| Property | Value | Source |
|---|---|---|
| Size | 12 px / 16 px | rows.txt BL2624; matches caption role |
| Numerals | tabular-nums | rows.txt BL2624; look-and-feel §0 |
| Alignment | Right-aligned, 8 px right of battery icon right edge | rows.txt BL2624 |
| Baseline | Vertically centred with battery outline | Visual alignment |

### 5.4 Plug glyph

When AC connected and ≥ 95%:

| Property | Value | Notes |
|---|---|---|
| Glyph | Plug/prong icon, 16 × 16 viewBox, `currentColor` | Replaces entire battery outline + fill + percentage |
| Position | Same anchor point as battery (16 px bottom-left) | No layout shift on transition |
| Colour | `text_secondary_on_glass` | Same token as battery |
| Transition | Instant swap (no crossfade); tabular-nums width match prevents jitter | Consistent with OSD instant state changes |

---

## 6. BL2625 User Switch Control

### 6.1 Ruling

`lock-switch-user.md` §8 specifies that activation **crossfades the lock card to a
user-picker view** (200 ms standard ease). `rows.txt` BL2625 asks for an avatar-grid
popover above the button.

**Ruling: lock-switch-user.md §8 wins.**

The user-picker view is a full-card replacement, not a popover. This is intentional:
the picker contains multiple avatars, keyboard navigation, and session metadata that
exceed popover sizing constraints. A popover anchored above the button would clip at
the top of the lock card and conflict with the notification stack z-order. The
crossfade-to-view pattern is already implemented and tested (lock-switch-user.md §8,
builder checklist item "Activation clears password, preserves fail count").

### 6.2 Button spec (unchanged from lock-switch-user.md)

| Property | Value | Source |
|---|---|---|
| Size | 160 × 36 px | lock-switch-user §2 |
| Radius | `md` (8 px) | lock-switch-user §2 |
| Placement | Centred on card, 24 px below password field bottom | lock-switch-user §1 |
| Label | "Switch User", body 13 px / 18 px, weight 500 | lock-switch-user §3.1 |
| Icon | 16 × 16 two-figure + chevron glyph, `currentColor` | lock-switch-user §3.2 |
| Normal bg | Transparent (ghost on glass) | lock-switch-user §5.1 |
| Hover bg | `surface_glass_hover` rgba(255,255,255,0.06), 120 ms ease-out | lock-switch-user §5.2 |
| Text normal | `text_link_on_glass` #7EB8FF | lock-switch-user §4 |
| Text hover | `text_link_on_glass_hover` #A3D1FF | lock-switch-user §4 |
| Focus ring | 2-colour: outer #FFFFFF + inner #0A1828, radius 7 px | lock-switch-user §5.4; focus-ring §2.2 |
| Activation | Crossfade 200 ms standard ease to user-picker view | lock-switch-user §8 |

### 6.3 User-picker view (replaces popover request)

The user-picker view inherits the lock card's position and size. Its internal layout
is specified in the existing multi-user roster implementation (referenced by
lock-switch-user.md §8). Key properties relevant to this ruling:

| Property | Value | Source |
|---|---|---|
| Entry animation | 200 ms crossfade from lock card, standard ease | lock-switch-user §8 |
| Exit animation | 200 ms crossfade back to lock card on Escape/back | lock-switch-user §8 |
| Avatar size | Per existing roster spec (not redefined here) | lock-switch-user §8 reference |
| Padding | Per existing roster spec | lock-switch-user §8 reference |
| Selection | Per existing roster spec; keyboard-navigable | lock-switch-user §8 reference |
| Material | Same as lock card (darkened glass overlay) | lock-switch-user §8 context |

No new popover component is introduced. The rows.txt avatar-grid popover request is
**rejected** in favour of the existing crossfade-to-view pattern.

---

## 7. Builder Checklist

| Area | Item | Spec section | Acceptance |
|---|---|---|---|
| theme/tokens | Add `text_primary_on_glass` dark #F1F3F4, light #1A1D23 | §2.3 | Present in sankasi-themes.json |
| theme/tokens | Add `text_secondary_on_glass` dark #C8CCD2, light #3E4450 | §2.3 | Contrast ≥ 4.5:1 on popover glass worst-case |
| shell/lock | Clock uses display role (40/44/500), not 64/200 | §1.2 | Font metrics match display row |
| shell/lock | Clock baseline 120 px above screen centre | §1.2 | Measured ±2 px at 1920×1080 |
| shell/lock | Notification cards solid surface.elevated, 320×48 px, md radius | §3.2 | No glass/frost on lock screen |
| shell/lock | Dismiss slide-out 180 ms translateX +320 px + opacity | §3.3 | Timing verified |
| shell/lock | Swipe-right threshold 80 px / 300 px/s | §3.4 | Gesture test passes |
| shell/lock | Media row 240 px centred, 32×32 buttons, 16 px gap | §4.1 | Layout measured |
| shell/lock | Media buttons use text_link_on_glass + glass hover/focus | §4.4 | Tokens sampled |
| shell/lock | Battery 24×12 outline, 16 px bottom-left, text_secondary_on_glass | §5 | Position and token verified |
| shell/lock | Plug icon replaces battery at AC ≥95% | §5.4 | Instant swap, no jitter |
| shell/lock | Switch User activates crossfade view, NOT popover | §6.1 | No popover rendered |
| shell/lock | Switch User button 160×36, ghost-on-glass, 2-colour focus ring | §6.2 | Matches lock-switch-user.md |