# Screen Recording Visual Spec — BL2681–BL2684

Owner: design (visual design). Source docs: `look-and-feel.md`, `depth-text-glass-rev1.md`,
`focus-ring-and-rulings.md`, `shell-micro-visuals.md`, `portal-readonly-and-loupe.md`.
All values are exact; quoted sections are normative. Dark theme (Obsidian Black) is the
rendering baseline.

---

## BL2681 — Region selection border and scrim

### Ruling: white ring, not accent

The row requests "2 px accent border" for region selection. **This is overridden.**
Recording region selection uses the **same white ring** as screenshot region selection
(`portal-readonly-and-loupe.md` §BL2502 Token Usage table: "Selection ring (region) |
white [255,255,255] | `capture_ui.rs` line 575").

**Rationale:**

1. **Consistency with screenshot picker.** Screenshot and screen-recording region
   selection share the same portal screencast infrastructure and the same user mental
   model ("I am defining a rectangle on screen"). Using different ring colours for the
   same gesture would create an arbitrary visual distinction that users must relearn
   per mode. The white ring is already established as the region-selection affordance.
2. **Contrast on any backdrop.** White at full luminance provides ≥ 3:1 contrast against
   both dark and bright wallpaper regions (`focus-ring-and-rulings.md` §2.3 confirms
   `#FFFFFF` achieves 9.44:1+ against worst-case glass surfaces). Accent `#3569BD`
   achieves only ~2.8:1 against mid-grey backdrops and fails the non-text contrast
   requirement for a selection boundary.
3. **Accent is reserved for semantic meaning.** In Sankasi OS, `accent` signals
   interactive focus, active state, and primary action (`look-and-feel.md` §4). A
   selection rectangle is a *spatial* affordance, not a *stateful* one; using accent
   would imply the rectangle is a focused control rather than a transient geometric
   guide.

### Exact specification

| Property | Value | Source |
|---|---|---|
| Ring colour | `#FFFFFF` (white) | `portal-readonly-and-loupe.md` §BL2502 Token Usage |
| Ring width | 2 px | Row BL2681 (retained; matches loupe border weight) |
| Ring opacity | 92 % | `portal-readonly-and-loupe.md` §BL2502 Loupe ruling: "2 px white ring at 92 % opacity" |
| Corner radius | 0 px (sharp) | Selection rectangles are axis-aligned; no radius |
| Scrim (outside region) | `#000000` at 40 % opacity | Derived from `look-and-feel.md` §4 Disabled opacity (40 %) applied to black overlay; standard dimming convention for region pickers |
| Min region size | 64 × 64 px | Row BL2681 |
| Corner handles | White fill, `accent` ring, 8 × 8 px | `portal-readonly-and-loupe.md` §BL2502 Token Usage: "Corner handles \| white fill, `accent` ring" |

### Scrim rationale

The scrim is not specified in the existing capture docs because the screenshot picker
operates over a live desktop where the white ring alone provides sufficient figure/ground
separation. For recording, the user may hold the selection longer (adjusting bounds while
previewing the loupe), so a dimmed outside region reinforces the selected area as the
*active* zone. The 40 % black scrim matches the disabled-state opacity convention
(`look-and-feel.md` §4) and provides clear separation without obscuring backdrop context
needed for alignment decisions.

---

## BL2682 — Crosshair cursor during region selection

### Ruling: precision crosshair with contrast outline

The row requests a crosshair cursor. This is appropriate for recording region selection
(unlike the screenshot loupe's centre-pixel box, which serves pixel inspection). The
crosshair communicates "drag to define bounds" rather than "inspect this pixel."

### Exact specification

| Property | Value | Source / rationale |
|---|---|---|
| Shape | Crosshair (horizontal + vertical lines meeting at centre) | Standard precision-selection cursor; distinct from default pointer and text I-beam |
| Size | 24 × 24 px (logical) | Large enough to remain visible during drag motion; small enough to not obscure selection edge |
| Line width | 1.5 px | Matches glyph stroke convention (`shell-micro-visuals.md` §5.1–5.3) |
| Inner colour | `#FFFFFF` (white) | Maximum contrast against dark scrim and bright content |
| Outline | 1 px `#000000` at 80 % opacity | Ensures visibility on white/bright backdrops; mirrors the loupe's "1 px black + 1 px white double ring" pattern (`portal-readonly-and-loupe.md` §BL2502 Centre pixel box) |
| Hotspot | Centre (12, 12) | Crosshair centre is the selection origin |
| Cursor during drag | Same crosshair | No state change between hover and drag; continuous feedback |
| Reduced motion | No change | Cursor shape is static; no animation to suppress |

### Contrast verification

The dual-stroke construction (white core + dark outline) guarantees ≥ 3:1 contrast against
any backdrop luminance, matching the 2-colour ring strategy from `focus-ring-and-rulings.md`
§2. Pure white alone would vanish on light wallpaper; pure black alone would vanish on dark
content. The outline approach is proven in the loupe's centre-pixel marker.

---

## BL2683 — Microphone toggle on record toolbar

### Ruling: use the status-menu switch (36 × 20 px), not the Settings switch (40 × 22 px)

The row proposes a 36 × 20 px switch. The existing system has two switch sizes:

- **Status-menu switch:** 36 × 20 px track, 16 px thumb (`look-and-feel.md` §2.4 Toggle rows)
- **Settings switch:** 40 × 22 px track, 18 px thumb (`look-and-feel.md` Controls section)

**Decision: use the 36 × 20 px status-menu switch.** The record toolbar is a transient HUD
overlay, not a settings pane. It shares context with the status-menu toggles (Wi-Fi, Bluetooth,
Do Not Disturb) which are all 36 × 20 px. Using the larger Settings switch would break
horizontal rhythm in the compact toolbar and introduce an inconsistent size for a control
that is functionally identical to the status-menu toggles.

### Reconciliation note for builders

`look-and-feel.md` §2.4 states: "trailing switch (pill, 36 × 20 px track, 16 px thumb)."
The Controls section states: "40 × 22 px pill track and an 18 px circular white knob."
These are **two distinct components** for two distinct contexts. The record toolbar uses
the §2.4 variant. No token or component change is required.

### Exact specification

| Property | Value | Source |
|---|---|---|
| Track size | 36 × 20 px | `look-and-feel.md` §2.4 Toggle rows |
| Thumb size | 16 px diameter | `look-and-feel.md` §2.4 |
| Track radius | `pill` (999 px) | `look-and-feel.md` §7 Radii table |
| On-state track | `accent` | `look-and-feel.md` §2.4: "On-state: `accent` track, white thumb" |
| Off-state track | `switch_off` | `look-and-feel.md` §2.4: "Off-state: the `switch_off` track"; BL1813 unified off-state |
| Thumb colour | White | `look-and-feel.md` §2.4 |
| Position | Left of Record button | Row BL2683 |
| Gap to Record button | 8 px | `look-and-feel.md` §6 space.2 (control internal padding / small gaps) |

### Muted glyph

When the microphone is off, the toggle itself communicates state via position and track
colour. An additional muted glyph is shown **inside the toolbar** (not on the toggle) to
reinforce the off state when the user's attention is on the Record button:

| Property | Value | Source |
|---|---|---|
| Glyph | Mic-off icon (capsule with diagonal slash) | Standard mute indicator |
| Size | 16 × 16 px | `shell-micro-visuals.md` §5 glyph convention |
| Colour | `text_muted` | `look-and-feel.md` §0; matches disabled/muted semantic |
| Position | 4 px left of the toggle track | Tight association without merging with the switch hit target |
| Visibility | Only when mic is off | Disappears instantly on toggle-on (binary state, no animation per `portal-readonly-and-loupe.md` §BL2501 Badge behaviour) |

### Tooltip

| Property | Value | Source |
|---|---|---|
| Content (on) | "Microphone on · M" | State + shortcut hint |
| Content (off) | "Microphone off · M" | Row BL2683 tooltip text + shortcut |
| Material | `material.tooltip` (e2, radius `sm` = 6 px) | `shell-micro-visuals.md` §1.3 Hover tooltip |
| Delay | 300 ms | `shell-micro-visuals.md` §1.3 |
| Anchor | 4 px below toggle hit target, horizontally centred | `shell-micro-visuals.md` §1.3 |
| Motion | `fast` (140 ms) standard ease, translateY −2 → 0 + opacity 0 → 1 | `shell-micro-visuals.md` §1.3 |

### Keyboard shortcut

| Property | Value |
|---|---|
| Key | `M` |
| Scope | Active only while record toolbar is visible |
| Action | Toggles microphone on/off |
| Hint display | Shown in tooltip after "·" separator |

---

## BL2684 — Top-bar recording indicator

### Placement ruling

`focus-ring-and-rulings.md` §3.1 resolves the placement conflict:

> **Ruling: BL1885 wins.** The clock is the anchor element of the right cluster. All status
> indicators — including the recording chip — sit to the **left** of the clock. The recording
> chip appears as the leftmost status item when active, immediately right of the notification
> bell. When inactive, it is absent (no reserved space). The clock never moves.

This supersedes `shell-micro-visuals.md` §3.1's earlier placement description. The indicator
is a transient status item in the standard status-item sequence, not a special-position element.

### Row correction: fade duration

The row specifies "200 ms fades." **This is overridden.** Sankasi OS uses only four motion
durations (`look-and-feel.md` §9): `instant` (80 ms), `fast` (140 ms), `base` (220 ms),
`slow` (360 ms). There is no 200 ms token. The recording indicator uses:

- **Enter:** `fast` (140 ms) — matches popover open and other status-indicator appearances
- **Exit:** `instant` (80 ms) — matches OSD exit and menu close; recording stop is a decisive action that should not linger

`shell-micro-visuals.md` §3.1 confirms: "Enter with `fast` (140 ms) standard ease" and
"Exit with `instant` (80 ms) opacity out."

### Exact specification

| Property | Value | Source |
|---|---|---|
| Shape | Pill, height 28 px, auto-width, radius `pill` | `shell-micro-visuals.md` §3.1 |
| Background | `danger` at 16 % opacity | `shell-micro-visuals.md` §3.1 |
| Foreground colour | `danger` | `shell-micro-visuals.md` §3.1 |
| Danger dot | 8 × 8 px circle, `danger`, solid fill | `shell-micro-visuals.md` §3.1; row BL2684 |
| Time label | `mono` 12 px, tabular-nums, `danger` foreground | `shell-micro-visuals.md` §3.1; format MM:SS per row BL2684 |
| Stop button | `stop-square` glyph (§5.5), 16 × 16 px in 28 × 28 hit target | `shell-micro-visuals.md` §3.1 |
| Internal padding | 8 px left/right | `shell-micro-visuals.md` §3.1 |
| Element gap | 6 px between dot, time, and stop button | `shell-micro-visuals.md` §3.1 |
| Stop button margin | 4 px left margin from time label | `shell-micro-visuals.md` §3.1 |
| Position | Left of clock, right of notification bell | `focus-ring-and-rulings.md` §3.1 |
| Enter motion | `fast` (140 ms) standard ease, opacity + scale 0.96 → 1.0 | `shell-micro-visuals.md` §3.1 |
| Exit motion | `instant` (80 ms) opacity out | `shell-micro-visuals.md` §3.1 |
| Time update | Every 1 s, no animation (tabular-nums prevent layout shift) | `shell-micro-visuals.md` §3.1 |
| Reduced motion | Instant enter/exit, no scale | `shell-micro-visuals.md` §3.1 |

### Accessibility

| Property | Value | Source |
|---|---|---|
| Role | `button` | Clickable stop affordance |
| Accessible name | "Stop recording, 0 minutes 4 seconds elapsed" | Dynamic; includes current elapsed time for screen readers |
| Focus ring | 2-colour inset ring: outer `focus_ring_outer` (#FFFFFF), inner `focus_ring_inner` (#0A1828), radius = pill radius − 1 px | `focus-ring-and-rulings.md` §2.1–2.2 |
| Keyboard activation | Enter or Space stops recording | Standard button behaviour |
| Shortcut | Ctrl+Alt+Shift+R | Row BL2681 references BL1823 |

### Typography note

The row specifies "text_primary 13 px" for the time label. **This is overridden.**
`shell-micro-visuals.md` §3.1 specifies `mono` 12 px tabular-nums. The `mono` role
(12 px / 18 px line-height, `look-and-feel.md` §5) is designed for fixed-width numeric
displays and prevents layout jitter as digits change. The `danger` foreground colour
(rather than `text_primary`) maintains the recording-active semantic established by
the chip's background tint and dot.

---

## Token usage summary

| Element | Token | Source |
|---|---|---|
| Selection ring | `#FFFFFF` at 92 % | `portal-readonly-and-loupe.md` §BL2502 |
| Selection scrim | `#000000` at 40 % | Derived from `look-and-feel.md` §4 Disabled |
| Corner handle fill | White | `portal-readonly-and-loupe.md` §BL2502 |
| Corner handle ring | `accent` | `portal-readonly-and-loupe.md` §BL2502 |
| Crosshair inner | `#FFFFFF` | §BL2682 above |
| Crosshair outline | `#000000` at 80 % | §BL2682 above |
| Mic toggle on-track | `accent` | `look-and-feel.md` §2.4 |
| Mic toggle off-track | `switch_off` | `look-and-feel.md` §2.4; BL1813 |
| Mic toggle thumb | White | `look-and-feel.md` §2.4 |
| Muted glyph | `text_muted` | `look-and-feel.md` §0 |
| Tooltip material | `material.tooltip` | `shell-micro-visuals.md` §1.3 |
| Recording chip bg | `danger` at 16 % | `shell-micro-visuals.md` §3.1 |
| Recording chip fg | `danger` | `shell-micro-visuals.md` §3.1 |
| Recording time label | `mono` 12 px tabular-nums | `shell-micro-visuals.md` §3.1 |
| Stop glyph | `stop-square` | `shell-micro-visuals.md` §5.5 |
| Focus ring outer | `focus_ring_outer` (#FFFFFF dark) | `focus-ring-and-rulings.md` §2.1 |
| Focus ring inner | `focus_ring_inner` (#0A1828 dark) | `focus-ring-and-rulings.md` §2.1 |

---

## Builder checklist additions

| Backlog | Item | Spec section | Acceptance criterion |
|---|---|---|---|
| BL2681 | Region selection white ring | §BL2681 | 2 px white at 92 %; not accent; corner handles white+accent |
| BL2681 | Region selection scrim | §BL2681 | Black at 40 % outside selection; sharp rect boundary |
| BL2682 | Crosshair cursor | §BL2682 | 24 × 24 px; 1.5 px white core + 1 px dark outline; centre hotspot |
| BL2683 | Mic toggle size | §BL2683 | 36 × 20 px track, 16 px thumb (status-menu variant) |
| BL2683 | Mic toggle colours | §BL2683 | On: accent track; Off: switch_off track; white thumb |
| BL2683 | Muted glyph | §BL2683 | Mic-off 16 px in text_muted; visible only when off |
| BL2683 | Tooltip with shortcut | §BL2683 | "Microphone on/off · M"; 300 ms delay; material.tooltip |
| BL2684 | Recording chip position | §BL2684 | Left of clock, right of bell; clock never moves |
| BL2684 | Recording chip motion | §BL2684 | Enter 140 ms fast; Exit 80 ms instant (not 200 ms) |
| BL2684 | Time label typography | §BL2684 | mono 12 px tabular-nums in danger colour (not text_primary 13 px) |
| BL2684 | Stop button accessibility | §BL2684 | role=button; dynamic aria-label with elapsed time; focus ring 2-colour |