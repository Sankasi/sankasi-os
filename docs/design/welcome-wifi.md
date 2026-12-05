# Sankasi OS — Welcome Wi-Fi Step Spec (BL3037)

Owner-approved visual specification for the first-run Welcome Wi-Fi step.
All values are exact. Builders must not interpolate. Tokens are drawn from
`look-and-feel.md` and `depth-text-glass-rev1.md`; non-token surface names
(`surface.elevated`, `surface.interactive`, `surface.overlay`, `surface.inset`)
are forbidden.

---

## 0. Rulings on A6 implementation

| A6 behaviour | Verdict | Notes |
|---|---|---|
| Reuses Account step field style for password | **Correct** | Account field is the canonical OOBE text input; reuse preserves focus-ring, radius, padding and type scale across wizard steps. |
| Reuses Account step footer button style for "Skip for now" | **Incorrect** | "Skip for now" is a *tertiary* action, not a primary/secondary. It must use ghost styling (`text_action` label, no fill) so it does not compete with Next/Connect. See §5. |
| Three-dot spinner stepping every 80 ms | **Incorrect** | The 80 ms value is the `instant` motion token (`look-and-feel.md` §9), which governs *state snaps*, not continuous animation cadence. A stepped three-dot indicator reads as a loading bar and violates the "light motion only" rule. Replace with the standard connecting spinner per §4. |
| 5 s give-up with error caption | **Correct** | Timeout matches the test contract in `rows.txt`. Error state per §6. |
| Networks sorted strongest-first | **Correct** | Matches `rows.txt` acceptance. |

---

## 1. Container and layout

The Wi-Fi step renders inside the Welcome wizard card defined by the OOBE
frame. Content area uses the wizard's body column (max-width 520 px logical,
centred). Vertical rhythm follows `space.6` (24 px) between major sections
and `space.3` (12 px) between list rows.

| Region | Height / spacing | Token |
|---|---|---|
| Step heading ("Connect to Wi-Fi") | `title2` 20 px / 26 px line, weight 600, `text_primary` | `look-and-feel.md` §5 |
| Heading → list gap | 24 px | `space.6` |
| Network row height | 44 px | Touch target minimum (`look-and-feel.md` §6) |
| Row vertical gap | 4 px | `space.1` |
| List bottom → footer gap | 24 px | `space.6` |
| Footer row height | 44 px | Matches wizard nav row |

---

## 2. Network list rows

Each row is a single selectable item representing one visible SSID.

### 2.1 Geometry

| Element | Size | Position | Token / note |
|---|---|---|---|
| Row container | 100% width × 44 px | — | Radius `md` (10 px); hover/fill uses `hover` token |
| Signal glyph | 18 × 18 px | Left, 12 px inset from row left edge | Flat arcs icon, `text_secondary`; see §2.2 for levels |
| SSID label | `body` 13 px / 18 px, weight 400 | Baseline-centred vertically, 8 px right of signal glyph | `text_primary`; truncates with ellipsis at available width minus lock + padding |
| Lock glyph | 14 × 14 px | Right-aligned, 12 px inset from row right edge | Present only for secured networks; `text_muted`; flat padlock outline, no highlight |
| Selected marker | 2 px `accent` left border | Full row height, flush left inside radius | Persistent selection state (`look-and-feel.md` §4) |

### 2.2 Signal strength levels

Four discrete levels, mapped from NetworkManager signal percentage:

| Level | Range | Glyph description |
|---|---|---|
| Excellent | ≥ 75 % | Four filled arcs |
| Good | 50–74 % | Three filled arcs |
| Fair | 25–49 % | Two filled arcs |
| Weak | < 25 % | One filled arc |

All arcs use `text_secondary`. No colour coding by strength; level is conveyed
by arc count alone (`look-and-feel.md` §11: never convey state by colour alone).

### 2.3 States

| State | Visual | Duration | Token |
|---|---|---|---|
| Default | Transparent background, `text_primary` label | — | — |
| Hover (pointer) | `hover` fill behind entire row, radius `md` | 140 ms standard | `look-and-feel.md` §4 |
| Pressed | `selected` fill | instant (80 ms) crisp | `look-and-feel.md` §4 |
| Selected (keyboard or confirmed) | 2 px `accent` left border + opaque `selected` surface | Stable | `look-and-feel.md` §4 persistent selection |
| Keyboard focus | 2-colour ring: 1 px `focus_ring_outer` + 1 px `focus_ring_inner`, inset flush, radius = element radius − 1 px (min 2 px) | Instant | `focus-ring-and-rulings.md` §2.2 |
| Disabled (connecting…) | 40 % opacity, no hover/focus | — | `look-and-feel.md` §4 |

Focus ring appears only on keyboard navigation; never on pointer interaction
(`focus-ring-and-rulings.md` §2.2).

---

## 3. Inline password panel

When a secured network is selected, an inline password panel expands directly
below that row. No popover, no dialog. The panel pushes subsequent rows down.

### 3.1 Panel geometry

| Element | Size | Token / note |
|---|---|---|
| Panel container | 100% width × auto (field + caption + button) | 12 px top padding, 16 px horizontal padding, 16 px bottom padding; background `popover` token; radius `md` (10 px); 1 px `border` stroke; elevation e2 (`look-and-feel.md` §8) |
| Password field | 100% width × 36 px height | Radius `md` (10 px); 1 px `border` stroke; `text_primary` value, `text_muted` placeholder; 12 px horizontal padding; reuses Account step field style (ruling §0) |
| Show/Hide toggle | 28 × 28 px hit target, 18 × 18 eye/eye-off glyph | Positioned inside the field right edge, 4 px inset; `text_secondary` resting, `text_primary` on hover; toggles field `type` between password and text |
| Connect button | Height 36 px, min-width 96 px, right-aligned below field with 12 px top gap | `accent` fill, `accent_fg` label, `headline` 13 px / 20 px weight 600; radius `md` (10 px); primary action styling (`look-and-feel.md` §4) |
| Error caption | `caption` 12 px / 16 px, `danger` colour | Below field, left-aligned, 4 px top gap; visible only in failure state (§6) |

### 3.2 Field states

| State | Visual | Token |
|---|---|---|
| Default | 1 px `border` stroke, transparent fill | `look-and-feel.md` §4 |
| Focused | 2-colour focus ring (same spec as §2.3), field border unchanged | `focus-ring-and-rulings.md` §2.2 |
| Error | 1 px `danger` stroke replaces `border`; error caption visible below | `danger` token |
| Disabled (during connect) | 40 % opacity, no focus ring | `look-and-feel.md` §4 |

### 3.3 Show/Hide control

- Resting: `text_secondary` eye glyph (open eye for hidden password, crossed eye for visible).
- Hover: `text_primary`.
- Focus: 2-colour ring per `focus-ring-and-rulings.md` §2.2, radius `sm` (6 px) − 1 px = 5 px.
- Toggle is instant (no transition); field content swaps immediately.

### 3.4 Connect button states

Follows primary action rules (`look-and-feel.md` §4):

| State | Visual |
|---|---|
| Resting | `accent` fill, `accent_fg` label |
| Hover | `accent_hover` fill |
| Pressed | `accent_press` fill, instant (80 ms) crisp |
| Disabled | 40 % opacity, no hover/focus |
| Keyboard focus | 2-colour ring inset, radius = `md` − 1 px = 9 px |

---

## 4. Connecting state

The A6 three-dot stepper is **rejected**. Replace with the standard connecting
spinner used elsewhere in the shell.

### 4.1 Spinner specification

| Property | Value | Source |
|---|---|---|
| Type | Circular arc spinner (single rotating arc, 270° sweep) | Consistent with top-bar Wi-Fi status menu (`look-and-feel.md` §1.3) |
| Size | 18 × 18 px | Matches signal glyph size for visual continuity |
| Stroke | 2 px, `accent` colour | Flat, no glow |
| Rotation | Continuous, 1 revolution per 1000 ms | Linear easing; duration derived from `base` (220 ms) × ~4.5 for smooth rotation; not a spring |
| Placement | Replaces the Connect button label while connecting; button retains its dimensions and disabled appearance | Avoids layout shift |
| Label during connect | "Connecting…" in `accent_fg` beside spinner, 8 px gap | `headline` 13 px / 20 px weight 600 |

### 4.2 Motion compliance

- No springs (`look-and-feel.md` §9: "No spring animations on shell surfaces").
- Rotation is continuous linear, not stepped; the `instant` (80 ms) token applies
  only to discrete state snaps, not to ongoing animation cadence.
- `prefers-reduced-motion`: spinner replaced with static "Connecting…" label,
  no rotation (`look-and-feel.md` §9).

### 4.3 Interaction during connect

- All network rows become disabled (40 % opacity, no hover/focus).
- Password field and Show/Hide toggle become disabled.
- Connect button shows spinner + "Connecting…" label, disabled state.
- Escape key cancels connection attempt and restores idle state.

---

## 5. Failure state

Triggered after 5 s timeout or explicit connection error from NetworkManager.

### 5.1 Visual treatment

| Element | Change |
|---|---|
| Password field | 1 px `danger` stroke; retains entered value |
| Error caption | Visible below field: "Could not connect. Check your password and try again." in `caption` 12 px / 16 px, `danger` colour |
| Connect button | Returns to enabled resting state (`accent` fill); user can retry |
| Network rows | Re-enabled; selection persists on the failed network |

### 5.2 Motion

- Error caption appears with `fast` (140 ms) opacity fade-in, standard ease.
- Field border colour transitions `instant` (80 ms) crisp.
- No shake, no bounce, no spring.

### 5.3 Dismissal

- Editing the password field clears the error caption immediately (instant).
- Pressing Connect again restarts the connecting state (§4).
- Selecting a different network clears the error and resets the panel.

---

## 6. Footer buttons

The wizard footer contains three actions in this left-to-right order:

| Position | Label | Style | Width | Token |
|---|---|---|---|---|
| Left | Back | Ghost button: `text_action` label, no fill, no border | Auto (min 80 px) | `depth-text-glass-rev1.md` §3.1 |
| Centre | Skip for now | Ghost button: `text_action` label, no fill, no border | Auto (min 96 px) | `depth-text-glass-rev1.md` §3.1 |
| Right | Next | Primary button: `accent` fill, `accent_fg` label | Auto (min 96 px) | `look-and-feel.md` §4 |

### 6.1 Spacing

- Buttons are right-aligned as a group within the footer row.
- 12 px horizontal gap between adjacent buttons (`space.3`).
- Footer row sits 24 px below the last content element (`space.6`).

### 6.2 Button states

All three buttons follow `look-and-feel.md` §4 and `depth-text-glass-rev1.md` §3:

| State | Ghost (Back, Skip) | Primary (Next) |
|---|---|---|
| Resting | `text_action` label, transparent fill | `accent` fill, `accent_fg` label |
| Hover | `text_action_hover` label, `hover` fill | `accent_hover` fill |
| Pressed | `selected` fill, instant (80 ms) | `accent_press` fill, instant (80 ms) |
| Disabled | 40 % opacity, no hover/focus | 40 % opacity, no hover/focus |
| Keyboard focus | 2-colour ring, radius = `md` − 1 px | 2-colour ring, radius = `md` − 1 px |

### 6.3 Behaviour

- **Back:** returns to previous wizard step. Always enabled except on first step.
- **Skip for now:** skips Wi-Fi setup entirely; proceeds to next step or desktop. Enabled whenever Next is enabled. Does *not* disable when a network is selected.
- **Next:** advances to next wizard step. Enabled when a network is connected OR when no network is selected (equivalent to skip). When a secured network is selected but not yet connected, Next is disabled and Connect is the active primary action inside the password panel.

---

## 7. Keyboard navigation

Tab order within the step:

1. First network row
2. Subsequent network rows (top to bottom)
3. Password field (when panel is open)
4. Show/Hide toggle (when panel is open)
5. Connect button (when panel is open)
6. Back button
7. Skip for now button
8. Next button

Arrow keys move between network rows without changing selection. Enter or Space
on a row selects it and opens the password panel (if secured). Enter in the
password field activates Connect. Escape closes the password panel and clears
selection.

Focus ring follows `focus-ring-and-rulings.md` §2: 2-colour ring, keyboard-only,
instant appearance, persists until blur or pointer event.

---

## 8. Accessibility

- All interactive elements have ≥ 28 × 28 px pointer targets (`look-and-feel.md` §6).
- Body text ≥ 4.5:1 contrast enforced by theme tokens (`look-and-feel.md` §5).
- Signal strength conveyed by arc count, not colour alone (`look-and-feel.md` §11).
- Lock glyph supplemented by SSID label context; screen readers announce "secured network".
- Error caption is associated with the password field via `aria-describedby` or platform equivalent.
- `prefers-reduced-motion`: all transitions become instant; spinner becomes static label.

---

## 9. Token summary

| Role | Token | Source |
|---|---|---|
| Row hover fill | `hover` | `look-and-feel.md` §4 |
| Row pressed fill | `selected` | `look-and-feel.md` §4 |
| Selected marker | `accent` | `look-and-feel.md` §4 |
| Signal glyph | `text_secondary` | `look-and-feel.md` §5 |
| Lock glyph | `text_muted` | `look-and-feel.md` §5 |
| SSID label | `text_primary` | `look-and-feel.md` §5 |
| Password field border | `border` | `look-and-feel.md` §4 |
| Password field error border | `danger` | Theme tokens |
| Error caption | `danger` | Theme tokens |
| Connect button fill | `accent` | `look-and-feel.md` §4 |
| Connect button label | `accent_fg` | `look-and-feel.md` §4 |
| Ghost button label | `text_action` | `depth-text-glass-rev1.md` §3.1 |
| Ghost button hover label | `text_action_hover` | `depth-text-glass-rev1.md` §3.3 |
| Focus ring outer | `focus_ring_outer` | `focus-ring-and-rulings.md` §2.1 |
| Focus ring inner | `focus_ring_inner` | `focus-ring-and-rulings.md` §2.1 |
| Panel background | `popover` | `look-and-feel.md` §2 |
| Panel elevation | e2 | `look-and-feel.md` §8 |
| Panel border | `border` | `look-and-feel.md` §2 |
| Spinner stroke | `accent` | `look-and-feel.md` §4 |
| Motion: hover | 140 ms standard | `look-and-feel.md` §9 |
| Motion: press | 80 ms crisp | `look-and-feel.md` §9 |
| Motion: error fade | 140 ms standard | `look-and-feel.md` §9 |
| Radius: row, field, button, panel | `md` (10 px) | `look-and-feel.md` §7 |
| Spacing: section gap | `space.6` (24 px) | `look-and-feel.md` §6 |
| Spacing: row gap | `space.1` (4 px) | `look-and-feel.md` §6 |
| Spacing: button gap | `space.3` (12 px) | `look-and-feel.md` §6 |

---

## 10. Builder checklist

| Area | Item | Spec section | Acceptance |
|---|---|---|---|
| oobe/wifi | Network rows 44 px height, radius `md` | §2.1 | Measured in render |
| oobe/wifi | Signal glyph 18 × 18 px, four arc levels | §2.2 | Arc count matches signal % |
| oobe/wifi | Lock glyph 14 × 14 px, `text_muted`, secured only | §2.1 | Absent on open networks |
| oobe/wifi | Selected row has 2 px `accent` left border | §2.3 | Visible on keyboard selection |
| oobe/wifi | Hover uses `hover` fill, 140 ms standard | §2.3 | No instant snap on hover |
| oobe/wifi | Password panel uses `popover` bg, e2, 1 px `border` | §3.1 | Matches popover treatment |
| oobe/wifi | Password field reuses Account step style | §0, §3.1 | Identical radius, padding, focus ring |
| oobe/wifi | Show/Hide toggle 28 × 28 hit target, eye glyph | §3.3 | Toggles field type instantly |
| oobe/wifi | Connect button `accent` fill, `accent_fg` label | §3.4 | Primary action styling |
| oobe/wifi | Connecting state uses circular arc spinner, 1 rev/s | §4.1 | No three-dot stepper |
| oobe/wifi | Connecting disables all rows and field | §4.3 | 40 % opacity, no hover |
| oobe/wifi | Failure shows `danger` border + caption | §5.1 | Caption text matches §5.1 |
| oobe/wifi | Error clears on field edit | §5.3 | Instant dismissal |
| oobe/wifi | Skip for now uses `text_action` ghost style | §6 | No fill, no border |
| oobe/wifi | Footer order: Back, Skip, Next; right-aligned | §6 | 12 px gaps |
| oobe/wifi | Focus ring is 2-colour, keyboard-only | §2.3, §7 | No pointer-show |
| oobe/wifi | No springs anywhere | §4.2 | Linear rotation only |
| oobe/wifi | `prefers-reduced-motion` disables spinner rotation | §4.2 | Static label shown |
| audit | No `surface.elevated/interactive/overlay/inset` usage | §0 header | Grep confirms zero hits |
| audit | No literal hex in UI code | `look-and-feel.md` §0 | All colours via token |