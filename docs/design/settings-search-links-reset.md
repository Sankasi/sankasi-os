# Sankasi OS Settings — Visual Spec for BL3470–BL3474

Owner-approved visual addendum covering five Settings behaviours that have no prior visual contract. All values are exact; builders must not interpolate. Tokens are quoted from `look-and-feel.md` and `depth-text-glass-rev1.md`; the non-tokens `surface.elevated`, `surface.interactive` and `surface.overlay` are **not** used. Motion uses only `look-and-feel.md §9` durations with `standard` cubic-bezier(0.2, 0.8, 0.2, 1) easing and no springs. Focus rings follow `focus-ring-and-rulings.md §2` (2-colour ring, keyboard-only).

Palette: Sankasi OS uses Obsidian Black (dark, default) and Sankasi Silver (light). This spec is rendered in dark theme; light theme mirrors token swaps per `sankasi-themes.json`. Accent-derived UI here reads as a calm teal-blue (`accent #3569BD` dark) consistent with an OS settings surface rather than finance/health/food/gaming palettes.

---

## 1. BL3470 — Search empty state with "browse categories" suggestion

### 1.1 Layout

The search results area occupies the right pane of Settings below the search field. When zero results match:

| Element | Value | Token / ref |
|---|---|---|
| Vertical centre of empty state | Centred in available results viewport height | — |
| Icon | 48 × 48 px magnifying glass with diagonal slash, stroke 2 px, centred | `text_muted` |
| Heading | "No settings match", `headline` (13 px / 20 px, weight 600), `text_primary` | look-and-feel §5 |
| Body | "Try a different term, or browse categories.", `body` (13 px / 18 px, weight 400), `text_secondary` | look-and-feel §5 |
| Spacing icon → heading | 16 px (`space.4`) | look-and-feel §6 |
| Spacing heading → body | 8 px (`space.2`) | look-and-feel §6 |
| "Browse categories" link | Inline text action at end of body sentence, `text_action` (#5A9FD4 dark) | depth-text-glass-rev1 §3.1 |
| Link hover | `text_action_hover` (#7AB8E8 dark), optional underline appears on hover only | depth-text-glass-rev1 §3.3 |
| Link focus | 2-colour ring per focus-ring-and-rulings §2.2 around the link's tight bounding box (radius `xs` = 4 px, ring radius 3 px) | focus-ring-and-rulings §2.2 |
| Link activation | Opens the sidebar category list and focuses the first category tile; transition `fast` (140 ms) standard ease | look-and-feel §9 |

### 1.2 Behaviour

- Empty state appears within `fast` (140 ms) of the keystroke that produced zero matches (matches the existing result latency budget in BL3470).
- No animation on appearance beyond opacity 0 → 1 over `fast` (140 ms); no slide, no scale, no spring.
- Reduce Motion (`prefers-reduced-motion`): empty state appears instantly at final position, 0 ms duration (look-and-feel §9).
- Keyboard: Tab from the search field lands on "Browse categories" link; Enter activates. Esc returns focus to the search field.

### 1.3 Accessibility

- Body text ≥ 4.5:1 contrast enforced by `text_secondary` token audit (look-and-feel §5).
- Status is never colour alone: the slashed magnifier icon plus heading text convey emptiness independent of hue.
- Link has accessible name "Browse categories"; screen reader announces it as a link.

---

## 2. BL3471 — Error toast for invalid deep link

### 2.1 Toast container

Uses the shell notification toast pattern (elevation e3 per look-and-feel §8; `material.notification` glass per depth-text-glass-rev1 §2.1). Positioned bottom-centre of the screen, 24 px (`space.6`) above the bottom edge, horizontally centred.

| Property | Value | Ref |
|---|---|---|
| Width | Auto-fit content, max 480 px | — |
| Height | Auto-fit, single-line default 44 px (icon + text + padding) | — |
| Radius | `md` (10 px) | look-and-feel §7 |
| Background | `material.notification`: blur 18 px, saturation 0.95, tint α 0.68 dark, luminance-only noise α 0.014 | depth-text-glass-rev1 §2.1, §1.1 |
| Border | 1 px `border` token at 40 % opacity | look-and-feel §1 |
| Shadow | e3 per look-and-feel §8 | — |
| Padding | 12 px vertical, 16 px horizontal (`space.3` / `space.4`) | look-and-feel §6 |

### 2.2 Content

| Element | Value | Token |
|---|---|---|
| Leading icon | 18 × 18 px circle-exclamation, stroke 2 px | `danger` |
| Label | "Can't open that settings link", `headline` (13 px / 20 px, weight 600) | `text_primary` |
| Sublabel | "The pane or setting doesn't exist.", `caption` (12 px / 16 px) | `text_secondary` |
| Icon → label gap | 8 px (`space.2`) | look-and-feel §6 |
| Label → sublabel gap | 4 px (`space.1`) | look-and-feel §6 |

### 2.3 Motion

- Enter: translateY +8 → 0 and opacity 0 → 1 over `fast` (140 ms) standard ease. The toast enters from below.
- Exit: reverse over `instant` (80 ms) after auto-dismiss.
- Auto-dismiss timer: 4 s from enter-complete. Dismiss resets if pointer enters the toast.
- Invalid URI landing: Settings home opens concurrently with toast enter using `base` (220 ms) standard ease (per BL3471 row). Toast and home transition are independent; neither blocks the other.
- Reduce Motion: toast appears instantly at final position; no translate, no opacity fade. Home still opens (instant).

### 2.4 Focus and keyboard

- Toast is **not** focusable by default. It carries `role="alert"` and `aria-live="assertive"` for screen readers.
- If the toast includes a dismiss button (optional, not shown in mock), it receives the 2-colour focus ring per focus-ring-and-rulings §2.2.

---

## 3. BL3472 — Per-pane "Reset to defaults"

Three sub-components: footer tertiary button, confirmation dialog, undo toast.

### 3.1 Footer tertiary button

Positioned right-aligned in the pane footer, 16 px (`space.4`) from the right edge and vertically centred in the 44 px footer band.

| Property | Value | Ref |
|---|---|---|
| Style | Tertiary (ghost): no fill, 1 px `border` stroke, label `text_action` | depth-text-glass-rev1 §3.3 |
| Height | 28 px (`row`) | look-and-feel §6 |
| Padding | 12 px horizontal (`space.3`) | look-and-feel §6 |
| Radius | `md` (10 px) | look-and-feel §7 |
| Label | "Reset to Defaults", `headline` (13 px / 20 px, weight 600) | look-and-feel §5 |
| Hover | `hover` token fill behind button, radius `md`; label becomes `text_action_hover` | look-and-feel §4, depth-text-glass-rev1 §3.3 |
| Pressed | `selected` token fill, `instant` (80 ms) crisp ease | look-and-feel §4, §9 |
| Focus | 2-colour ring: outer `focus_ring_opaque_outer` (#FFFFFF dark), inner `focus_ring_opaque_inner` (#0E1420 dark); ring radius = button radius − 1 px = 9 px | focus-ring-and-rulings §2.1–2.2 |
| Disabled | 40 % opacity, no hover/focus ring, pointer-events none | look-and-feel §4 |

### 3.2 Confirmation dialog

Opens with `slow` (360 ms) standard ease enter (scale 0.96 → 1.0 + opacity 0 → 1) per look-and-feel §9. Uses elevation e4 with Settings dark shadow override (contact 1/3/0.18, ambient 18/48/0.30 per depth-text-glass-rev1 §4.1).

| Property | Value | Ref |
|---|---|---|
| Width | 420 px | — |
| Radius | `xl` (20 px), squircle smoothing 0.6 | look-and-feel §7 |
| Padding | 24 px (`space.6`) all sides | look-and-feel §6 |
| Title | "Reset Sound to defaults?", `title3` (18 px / 24 px, weight 650), `text_primary` | look-and-feel §5 |
| Body intro | "These settings will change:", `body`, `text_secondary` | look-and-feel §5 |
| Changed-settings list | Bulleted list, each item `body` `text_primary`, bullet `text_muted`, 4 px (`space.1`) left indent, 8 px (`space.2`) between items | look-and-feel §6 |
| List top margin | 12 px (`space.3`) below body intro | look-and-feel §6 |
| Button row top margin | 24 px (`space.6`) below last list item | look-and-feel §6 |
| Cancel button | Secondary style, left of confirm, `headline` label "Cancel" | look-and-feel §4 |
| Confirm button | Filled `accent` background, `accent_fg` label "Reset" | look-and-feel §4 |
| Button gap | 8 px (`space.2`) | look-and-feel §6 |
| Button alignment | Right-aligned in dialog | — |

Focus order: Cancel → Reset → (list is read-only). Initial focus lands on Cancel (safe default). Both buttons receive the 2-colour ring per focus-ring-and-rulings §2.2 when focused.

Reduce Motion: dialog appears instantly at final size and opacity; no scale, no fade.

### 3.3 Undo toast (30 s)

Appears immediately after reset commits, same container spec as §2.1 but with different content and a longer auto-dismiss.

| Element | Value | Token |
|---|---|---|
| Leading icon | 18 × 18 px circular arrow (undo), stroke 2 px | `accent` |
| Label | "Sound reset to defaults", `headline`, `text_primary` | look-and-feel §5 |
| Action | "Undo" inline text action, `text_action`, right-aligned in toast | depth-text-glass-rev1 §3.1 |
| Auto-dismiss | 30 s (per BL3472 row); resets on pointer enter | — |
| Undo activation | Restores previous values atomically; toast exits `instant` (80 ms) | look-and-feel §9 |
| Motion | Same enter/exit as §2.3 | — |
| Focus | "Undo" link is focusable; 2-colour ring per focus-ring-and-rulings §2.2 | — |

---

## 4. BL3473 — "Copy Link" on search results

### 4.1 Icon button

Each search result row gains a trailing icon button for copying the deep link.

| Property | Value | Ref |
|---|---|---|
| Icon size | 16 × 16 px glyph inside 24 × 24 px hit target | BL3473 row (16 px icon) |
| Position | Right edge of result row, 12 px (`space.3`) from right padding, vertically centred | — |
| Glyph | `icons/link.svg` (chain-link, 2 px stroke, round caps/joins) | — |
| Resting colour | `text_muted` | look-and-feel §4 |
| Hover | `hover` fill behind 24 × 24 target (radius `sm` = 6 px); icon becomes `text_primary` | look-and-feel §4 |
| Focus | 2-colour ring on 24 × 24 target: outer `focus_ring_opaque_outer`, inner `focus_ring_opaque_inner`; ring radius = 6 − 1 = 5 px | focus-ring-and-rulings §2.2 |
| Pressed | `selected` fill, `instant` (80 ms) crisp | look-and-feel §4, §9 |
| Tooltip | "Copy link" on hover/focus after 400 ms delay, `caption` on `popover` surface | look-and-feel §2 |

### 4.2 Checkmark confirmation (80 ms)

On click/Enter, the link icon cross-fades to `icons/check.svg` over `instant` (80 ms) standard ease. The checkmark uses `accent` colour. After 1.5 s, it cross-fades back to the link icon over `instant` (80 ms). No translation, no scale, no bounce, no spring.

Reduce Motion: icon swaps instantly (0 ms cross-fade); the 1.5 s hold remains.

### 4.3 Icons

Both icons are drawn on the 24 × 24 line set at `./icons/`:

- `icons/link.svg` — chain-link, 2 px stroke, round caps and joins, `currentColor`.
- `icons/check.svg` — checkmark polyline, 2 px stroke, round caps and joins, `currentColor`.

See `./icons/link.svg` and `./icons/check.svg` for exact paths.

---

## 5. BL3474 — Reduce Motion live preview in Accessibility

### 5.1 Preview container

Embedded inline in the Accessibility pane, directly below the Reduce Motion toggle row.

| Property | Value | Ref |
|---|---|---|
| Size | 120 × 120 px logical | BL3474 row |
| Radius | `md` (10 px) | BL3474 row design decision |
| Background | `surface` token (opaque pane base) | look-and-feel §8 e0 |
| Border | 1 px `border` token at 40 % opacity | look-and-feel §1 |
| Internal padding | 16 px (`space.4`) | look-and-feel §6 |
| Label below | "Preview" centred, `caption`, `text_muted`, 8 px (`space.2`) below container | look-and-feel §5, §6 |

### 5.2 Animated content (motion ON)

A miniature window representation animates inside the preview square to demonstrate the shell's `base` (220 ms) window-open transition:

- A 64 × 48 px rounded rect (`radius sm` = 6 px) representing a window starts at scale 0.96, opacity 0.
- Over `base` (220 ms) standard ease, it transitions to scale 1.0, opacity 1.
- After a 600 ms hold, it reverses over `base` (220 ms) to the start state.
- Cycle repeats every 1.4 s (220 + 600 + 220 + 360 pause).
- Window fill: `accent` at 20 % opacity; stroke: `accent` at 60 % opacity. This keeps the preview readable without competing with real UI.

### 5.3 Reduced motion state (motion OFF)

When Reduce Motion is toggled ON:

- The preview window appears **static** at its final position (scale 1.0, opacity 1). No animation runs.
- Toggle response applies within `instant` (80 ms) per BL3474 row: the animated cycle stops and the static frame appears within 80 ms of toggle activation.
- A small label overlay "Reduced" appears in the preview's bottom-right corner, `caption` `text_muted`, to confirm the state visually even without motion.

Reduce Motion system preference (`prefers-reduced-motion`): the preview respects the actual system setting in real time. If the system preference changes externally, the preview updates within `instant` (80 ms).

### 5.4 Focus

The preview square itself is **not** interactive and receives no focus ring. The Reduce Motion toggle above it follows standard switch focus rules (2-colour ring on the 40 × 22 track per focus-ring-and-rulings §2.2).

---

## 6. Global constraints

| Constraint | Rule | Source |
|---|---|---|
| Motion durations | Only `instant` (80 ms), `fast` (140 ms), `base` (220 ms), `slow` (360 ms) | look-and-feel §9 |
| Easing | `standard` cubic-bezier(0.2, 0.8, 0.2, 1); `crisp` for press release only | look-and-feel §9 |
| Springs | Never on shell surfaces | look-and-feel §9 |
| Focus ring | 2-colour (outer + inner), keyboard-only, instant appearance | focus-ring-and-rulings §2 |
| Glass materials | Only `material.chrome`, `material.popover`, `material.launcher`, `material.hud`, `material.notification`, `material.switcher` | depth-text-glass-rev1 §2.1 |
| Forbidden tokens | `surface.elevated`, `surface.interactive`, `surface.overlay` do not exist | task constraint |
| Text contrast | ≥ 4.5:1 body, ≥ 3:1 focus ring vs adjacent | look-and-feel §5, focus-ring-and-rulings §2.3 |
| Colour-only state | Never; every status carries label or shape | look-and-feel §5 |
| Render target | 3840 × 2160 at scale 2 (logical 1920 × 1080) | look-and-feel §0 |

---

## 7. Builder checklist

| Area | Item | Spec section | Acceptance |
|---|---|---|---|
| search | Empty state icon 48 px slashed magnifier, `text_muted` | §1.1 | Rendered |
| search | "Browse categories" uses `text_action` / `text_action_hover` | §1.1 | Token audit |
| search | Empty state enter ≤ 140 ms, no spring | §1.2 | Timing test |
| toast | Error toast uses `material.notification` glass, e3 shadow | §2.1 | Material audit |
| toast | Enter `fast` (140 ms), exit `instant` (80 ms) | §2.3 | Timing test |
| reset | Footer button tertiary style, right-aligned, `text_action` label | §3.1 | Visual + token |
| reset | Dialog enter `slow` (360 ms), e4 Settings dark shadow override | §3.2 | Timing + shadow |
| reset | Dialog lists changed settings as bulleted `body` items | §3.2 | Content |
| reset | Undo toast 30 s auto-dismiss, `accent` undo icon | §3.3 | Timer test |
| copy-link | Icon 16 px in 24 × 24 target, right of row | §4.1 | Measurement |
| copy-link | Checkmark cross-fade `instant` (80 ms), no spring | §4.2 | Timing test |
| copy-link | `icons/link.svg` and `icons/check.svg` on 24 × 24 line set | §4.3 | File exists |
| motion-preview | 120 × 120 px, `md` radius, `surface` background | §5.1 | Measurement |
| motion-preview | Window animates `base` (220 ms) scale 0.96 → 1.0 | §5.2 | Timing test |
| motion-preview | Reduced state static within `instant` (80 ms) of toggle | §5.3 | Timing test |
| global | No `surface.elevated` / `surface.interactive` / `surface.overlay` | §6 | Grep |
| global | Focus ring 2-colour on all interactive elements | §6 | Visual audit |