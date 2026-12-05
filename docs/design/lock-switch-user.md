# Sankasi OS — Lock Screen "Switch User" Control Spec

Owner: design (visual design). Scope: lock screen user card. This spec defines
the Switch User button's geometry, material, states, accessibility contract,
and visibility rules. All values are exact; builders must not interpolate.

---

## 1. Placement

| Property | Value | Reference frame | Notes |
|---|---|---|---|
| Horizontal position | Centred on card | Card horizontal centre axis | Button is centred within the lock card width |
| Vertical offset from password field bottom | 24 px | Bottom edge of password input → top edge of button | Matches `spacing.lg` (24 px) from look-and-feel grid |
| Margin to card bottom edge | 32 px | Bottom edge of button → card interior bottom | Ensures breathing room inside card padding |
| Screen fallback | Centred horizontally, 64 px above screen bottom | Only when card is absent (error state) | Not used in normal flow |

The button sits **inside** the lock card, below the password field, as the
card's terminal action. It does not float outside the card boundary.

---

## 2. Size & Geometry

| Property | Value | Notes |
|---|---|---|
| Width | 160 px | Fixed; accommodates icon + label with balanced whitespace |
| Height | 36 px | Matches `control.md` small-button height; consistent with password field submit affordance |
| Corner radius | `md` (8 px) | Standard control radius per look-and-feel §3 |
| Icon size | 16 × 16 px | Left-aligned inside button, 12 px left padding |
| Icon-to-label gap | 8 px | Between icon right edge and text left edge |
| Label padding right | 12 px | Symmetric visual weight with icon side |
| Content alignment | Centre (icon + label group centred within button) | Group is 16 + 8 + text-width; centred as a unit |

---

## 3. Label & Icon

### 3.1 Label text

- **String:** `Switch User` (title case, two words)
- **Font role:** `body` (13 px / 18 px line-height)
- **Weight:** 500 (medium)
- **Letter-spacing:** 0.01 em
- **Truncation:** None; string is fixed and fits at all supported scales

### 3.2 Icon glyph description

A simple vector glyph representing two overlapping person silhouettes with a
directional arrow, drawable as a single-path SVG:

- **Left figure:** Circle head (r=2.5 px, cy=4 px, cx=5 px) + rounded-shoulder
  torso arc (M 2,9 Q 5,7 8,9 L 8,13 Q 5,14 2,13 Z). Solid fill.
- **Right figure:** Identical shape offset +5 px on x-axis (cx=10 px), rendered
  at 0.6 opacity to indicate "other user".
- **Arrow:** Right-pointing chevron (M 13,6 L 15.5,8 L 13,10) with 1.5 px
  stroke, no fill. Positioned to the right of both figures, vertically centred.
- **Viewbox:** 0 0 18 16. No raster elements. Single colour inherited from
  button text token via `currentColor`.

This glyph reads as "switch between people" at 16 px without requiring detail
that would blur at small sizes or high DPI.

---

## 4. Material & Colour Tokens

The button uses the **ghost button on glass** treatment. It does not use a
filled accent background (which would compete with the primary password-submit
affordance). All tokens are from `depth-text-glass-rev1.md` §3 and
`focus-ring-and-rulings.md` §2.

| Property | Token (dark) | Hex | Token (light) | Hex | Source |
|---|---|---|---|---|---|
| Background (normal) | Transparent | — | Transparent | — | Ghost on glass; no fill |
| Background (hover) | `surface_glass_hover` | rgba(255,255,255,0.06) | `surface_glass_hover` | rgba(0,0,0,0.04) | Glass hover overlay |
| Background (pressed) | `surface_glass_pressed` | rgba(255,255,255,0.10) | `surface_glass_pressed` | rgba(0,0,0,0.08) | Glass pressed overlay |
| Text + icon (normal) | `text_link_on_glass` | `#7EB8FF` | `text_link_on_glass` | `#0B4F8A` | depth-text-glass §2; ≥4.5:1 on glass |
| Text + icon (hover) | `text_link_on_glass_hover` | `#A3D1FF` | `text_link_on_glass_hover` | `#0A4274` | depth-text-glass §2 hover variant |
| Text + icon (pressed) | `text_link_on_glass` | `#7EB8FF` | `text_link_on_glass` | `#0B4F8A` | Returns to normal token; press is signalled by bg only |
| Text + icon (disabled) | `text_disabled_on_glass` | rgba(255,255,255,0.28) | `text_disabled_on_glass` | rgba(0,0,0,0.28) | Below interactive threshold; non-interactive |
| Focus ring outer | `focus_ring_outer` | `#FFFFFF` | `focus_ring_outer` | `#000000` | focus-ring §2.1 |
| Focus ring inner | `focus_ring_inner` | `#0A1828` | `focus_ring_inner` | `#F0F4FA` | focus-ring §2.1 |

**Why `text_link_on_glass` and not `text_action`:** The lock card is a glass
surface (`material.popover` treatment per existing lock-card spec). `text_action`
(§3 of depth-text-glass-rev1) is for **opaque** panes only. On glass, the
contrast-validated token is `text_link_on_glass` (≥4.5:1 against worst-case
transmitted backdrop). Using `text_action` here would fail contrast.

---

## 5. States

### 5.1 Normal (default)

- Background: transparent
- Text/icon: `text_link_on_glass`
- Border: none
- Shadow: none
- Cursor: default (not pointer; this is a keyboard-first control)

### 5.2 Hover (pointer only)

- Background: `surface_glass_hover` overlay
- Text/icon: `text_link_on_glass_hover`
- Transition: 120 ms ease-out on background and colour
- Cursor: pointer
- **No focus ring** (ring is keyboard-only per focus-ring §2.2)

### 5.3 Pressed (pointer down or Enter/Space keydown)

- Background: `surface_glass_pressed` overlay
- Text/icon: `text_link_on_glass` (same as normal; press feedback is bg only)
- Transition: instant (no animation on press-in)
- Release returns to hover (if pointer still over) or normal (if pointer left)

### 5.4 Focused (keyboard Tab arrival)

- **2-colour focus ring** per focus-ring §2.2:
  - Outer: 1 px `focus_ring_outer`, painted flush to button boundary
  - Inner: 1 px `focus_ring_inner`, painted inside outer
  - Radius: button radius − 1 px = 7 px
- Background: transparent (same as normal; ring alone signals focus)
- Text/icon: `text_link_on_glass` (unchanged)
- Ring appears instantly on Tab arrival; persists until blur or pointer event
- **Ring is visible against the glass card surface**; outer white contrasts
  with dark glass (≥9.44:1), inner dark contrasts with light text (≥8.68:1)
  per focus-ring §2.3 measurements

### 5.5 Disabled

- Trigger: only one user account exists on the system
- Background: transparent
- Text/icon: `text_disabled_on_glass`
- Cursor: default
- Focusable: **no** (removed from tab order via `tabindex="-1"` or equivalent)
- `aria-disabled="true"` set
- Pointer events: none
- No hover, pressed, or focus states apply

---

## 6. Visibility Rules

| Condition | Visible? | Enabled? | Notes |
|---|---|---|---|
| Multiple users exist on system | Yes | Yes | Always shown; primary use case |
| Single user, < 20 failed attempts | No | N/A | Button hidden entirely; no reserved space |
| Single user, ≥ 20 failed attempts | Yes | Yes | Emergency escape; matches current policy |
| Guest/kiosk mode active | No | N/A | Switching is meaningless in single-session modes |
| `prefers-reduced-transparency` | Yes | Per above | Button uses opaque-pane ring values; glass bg resolves to solid surface |
| High-contrast theme | Yes | Per above | Uses HC `focus_ring` single solid ring; text uses HC link token |

Visibility is evaluated on lock-screen mount and re-evaluated after each
authentication failure. The button does not animate in/out; it appears or
disappears instantly with the card layout reflowing to close/open the 24 px
gap.

---

## 7. Tab Order & Accessibility

### 7.1 Tab sequence within the lock card

1. Avatar (focusable if clickable for webcam/auth-method switch; otherwise skipped)
2. Password input (`type="password"`, autofocus on card mount)
3. **Switch User button** ← this control
4. (No further elements; submit is implicit via Enter in password field)

The Switch User button is the **last focusable element** in the card. After it,
Tab wraps to the top-bar session indicator (if present) or exits the lock
screen focus trap. Shift+Tab from the button returns to the password field.

### 7.2 ARIA & screen reader

- Element: `<button>` (native; not `<div role="button">`)
- `aria-label`: `Switch User` (matches visible label; redundant but safe)
- `aria-describedby`: optional, pointing to a live region that announces
  "N users available" when > 1 user exists
- Disabled state: `aria-disabled="true"` + removed from tab order
- Focus announcement: screen reader reads "Switch User, button" on focus
- Activation: Enter and Space both trigger; standard button semantics

### 7.3 Keyboard activation

- **Enter:** Activates immediately (same as click)
- **Space:** Activates on keyup (standard button behaviour; prevents scroll)
- **Escape:** Moves focus back to password field (does not activate)
- No modifier keys required

---

## 8. Interaction Behaviour

On activation (click, Enter, or Space):

1. Lock card transitions to the user-picker view (existing multi-user roster)
2. Current password field value is cleared (security: never persist across user context)
3. Failed-attempt counter is **not** reset (prevents brute-force bypass via switching)
4. Animation: card crossfade 200 ms standard ease to picker; button does not
   have its own exit animation

On picker dismissal (Escape or back navigation):

1. Returns to lock card with original user pre-selected
2. Password field is empty and focused
3. Switch User button returns to its prior state (focused if dismissed via
   keyboard, unfocused if dismissed via pointer)

---

## 9. Builder Checklist

| Area | Item | Spec section | Acceptance criterion |
|---|---|---|---|
| shell/lock | Button placed 24 px below password field, centred | §1 | Measured from field bottom to button top |
| shell/lock | Button 160 × 36 px, 8 px radius | §2 | Exact dimensions |
| shell/lock | Icon is vector, 16 × 16, two-figure + chevron glyph | §3.2 | No raster; renders crisp at 1× and 2× |
| shell/lock | Label is "Switch User", body/13 px/500 | §3.1 | String and typography match |
| theme/tokens | Uses `text_link_on_glass` (not `text_action`) on glass card | §4 | Contrast ≥ 4.5:1 verified |
| compositor/focus | 2-colour ring on keyboard focus only | §5.4 | Outer + inner visible; no ring on hover |
| shell/lock | Hidden when single user + < 20 failures | §6 | No reserved space; card reflows |
| shell/lock | Visible when single user + ≥ 20 failures | §6 | Appears instantly |
| a11y | Native `<button>`, correct tab order (after password) | §7.1 | Verified with keyboard nav |
| a11y | `aria-disabled` + tabindex removal when disabled | §5.5 | Not focusable when single-user/no-failures |
| a11y | Enter and Space activate; Escape returns to password | §7.3 | Tested with keyboard only |
| shell/lock | Activation clears password, preserves fail count | §8 | Security invariant |

---

## Appendix A — Token dependencies

This control requires these tokens to be present in `sankasi-themes.json`:

```
text_link_on_glass           // depth-text-glass §2
text_link_on_glass_hover     // depth-text-glass §2
text_disabled_on_glass       // new; rgba(255,255,255,0.28) dark / rgba(0,0,0,0.28) light
surface_glass_hover          // glass hover overlay
surface_glass_pressed        // glass pressed overlay
focus_ring_outer             // focus-ring §2.1
focus_ring_inner             // focus-ring §2.1
```

If `text_disabled_on_glass` does not yet exist, add it. Do not substitute
`text_disabled` (opaque-pane token); it fails contrast on glass.
---

## Placement note (BL2221)

The design team's mock had no Unlock button, so "24 px below the password field" is read as "24 px below the card's last control": below the
Unlock button, or below the error line when it shows (the line is 18 px high and starts 240 px below the card content top, so the button
sits at 244 px without an error and 282 px with one). The glass card grows so that 32 px remain under the button in both cases; it is
324 px high (as before) when the button is hidden. The error line and the button never overlap.

## Implementation notes (BL2221)

- Code: `compositor/src/session/lock_switch.rs` (layout, visibility, tokens, painting, the icon), the lock frame in `shell::lock_frame`,
  keys and pointer in `InputSeat::locked_event`, the tree in `session::lock_a11y`. Test: `compositor/tests/bl2221_switch_user.rs`.
- Tokens: `text_link_on_glass_hover`, `text_disabled_on_glass`, `surface_glass_hover` and `surface_glass_pressed` were added to
  `design/tokens.json` `text_roles` (dark and light); the lock screen always uses the dark values (its card is a darkened glass).
- Activation runs `loginctl deactivate-self`, the action the session menus' Switch User uses: the greeter is the user picker, and the
  lock stays in force. The typed password is wiped and the failed-attempt count is kept.
- Disabled (section 5.5) never occurs: with a single user and fewer than 20 failures the button is hidden (section 6), so there is no
  disabled look to paint. The label's 0.01 em letter-spacing is not applied (the lock frame's text path has no tracking; the
  difference is about 1 px over the label). Guest/kiosk sessions are not detected; the pointer hit test uses the primary output.
