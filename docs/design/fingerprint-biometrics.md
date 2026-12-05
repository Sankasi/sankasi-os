# Sankasi OS — Fingerprint Authentication Visuals (BL3507)

Owner: design. All values are exact logical px at 1×; compositor scales uniformly.
Colours are token names from `sankasi-themes.json` unless a literal hex is given for
an identity colour. Where this spec conflicts with `rows.txt`, **this spec wins**.
This spec extends `lock-screen.md` and `lock-smartcard.md`; all lock-screen tokens,
typography, elevation and motion rules apply unless overridden here.

---

## 0. Scope

BL3507 requires two surfaces that no existing spec covers:

1. A fingerprint glyph on the lock screen password field, with five states,
   tooltip text per state, and motion using only `look-and-feel.md` §9 durations.
2. A Settings > Biometrics pane (`settings://pane/biometrics`) following the
   pane contract in `settings-host.md`.

Both surfaces use only tokens defined in `look-and-feel.md`,
`depth-text-glass-rev1.md`, `focus-ring-and-rulings.md`, and `lock-screen.md`.
**`surface.elevated`, `surface.interactive`, and `surface.overlay` are not tokens
and must not appear in any render code.**

---

## 1. Lock-screen fingerprint glyph

### 1.1 Icon asset

| Property | Value | Source |
|---|---|---|
| File | `icons/fingerprint.svg` | New asset |
| ViewBox | `0 0 24 24` | Shell glyph grid per `lock-screen.md` §5.2 |
| Stroke width | 1.5 px | Matches shell glyph stroke weight (`lock-screen.md` §5.2) |
| Stroke caps | round | Consistent with shell outline glyphs |
| Stroke joins | round | Consistent with shell outline glyphs |
| Fill | none | Outline-only glyph |
| Colour | `currentColor` | Inherits from parent token |
| Rendered size | 20 × 20 px | Per `rows.txt` BL3507 |

The glyph depicts a simplified fingerprint: three concentric arcs opening
upward with a vertical stem, readable at 20 px. No highlight, no gloss, no
gradient — flat outline only per owner rule.

### 1.2 Position on the lock card

The fingerprint glyph sits **inside** the password field row, positioned
relative to both the field and the smart-card indicator defined in
`lock-smartcard.md`:

| Property | Value | Source |
|---|---|---|
| Horizontal position | 8 px left of the password field's left inner edge | `rows.txt` BL3507; `look-and-feel.md` §6 space.2 |
| Vertical alignment | Centred within the 36 px field height | Matches PIN field height (`lock-smartcard.md` §2.1) |
| Z-order | Above field background, below focus ring | Glyph is content, not chrome |
| Right-side clearance | When smart-card indicator is present (§3.2 of `lock-smartcard.md`), fingerprint glyph remains left; no overlap | Smart-card indicator occupies right end of field row |
| Hit target | 28 × 28 px centred on the 20 px glyph | `look-and-feel.md` §6 pointer target minimum |

When the smart-card reading state is active (`lock-smartcard.md` §1.1), the
fingerprint glyph is **hidden** — the card reader indicator replaces the
entire credential input region. The glyph reappears when the UI crossfades
back to the password field.

### 1.3 States and colours

Five states, each with a distinct token colour and tooltip. State is never
conveyed by colour alone (`look-and-feel.md` §5): the tooltip provides the
semantic label.

| State | Token colour | Dark hex | Light hex | Tooltip text | Trigger |
|---|---|---|---|---|---|
| No reader | `text_muted` | theme-derived | theme-derived | "No fingerprint reader detected" | Kernel reports no biometric device |
| Reader present, not enrolled | `text_secondary_on_glass` | #C8CCD2 | #3E4450 | "Enroll fingerprint in Settings" | Device present, zero enrolled prints |
| Enrolled, listening | `accent` | #3569BD | #3569BD | "Touch to unlock" | ≥1 print enrolled, sensor idle/waiting |
| Scan failed | `danger` | #D94F4F | #C53030 | "Not recognized. Try again." | Sensor returned no-match or error |
| Scan accepted | `accent` | #3569BD | #3569BD | "Authenticated" | Sensor matched enrolled print |

Token sources: `text_muted` (`look-and-feel.md` §5), `text_secondary_on_glass`
(`lock-screen.md` §2.3), `accent` (`look-and-feel.md` §4), `danger`
(`lock-screen.md` §5.2).

### 1.4 Tooltip behaviour

| Property | Value | Source |
|---|---|---|
| Delay before show | 400 ms hover/focus | `look-and-feel.md` §3.2 tooltip delay convention |
| Entry animation | Opacity 0 → 1 over `motion.duration.fast` (140 ms) | `look-and-feel.md` §9 fast token; matches `rows.txt` BL3507 |
| Exit animation | Opacity 1 → 0 over `motion.duration.instant` (80 ms) | `look-and-feel.md` §9 instant token |
| Background | `popover` token | `look-and-feel.md` §2 popover convention |
| Text role | caption 12 px / 16 px, weight 400 | `look-and-feel.md` §5 caption row |
| Text colour | `text_primary` on opaque popover | Standard tooltip treatment |
| Radius | `sm` (6 px) | `look-and-feel.md` §7 radius.sm for tooltip |
| Elevation | e2 (`surface.popover`) | `look-and-feel.md` §8 |
| Link in tooltip | "Enroll fingerprint in Settings" state: tooltip text is a clickable link to `settings://pane/biometrics` | `rows.txt` BL3507 |
| Link colour | `text_link_on_glass` (#7EB8FF dark / #0B4F8A light) | `depth-text-glass-rev1.md` §2 / Appendix A |

Only the "not enrolled" tooltip contains an actionable link. All other
tooltips are informational text only.

### 1.5 State transitions

All transitions use `standard` cubic-bezier(0.2, 0.8, 0.2, 1) easing.
**No springs.** Reduced motion: all durations → 0 ms.

| Transition | Duration | Easing | Source |
|---|---|---|---|
| No reader → not enrolled (reader plugged in) | 140 ms (fast) crossfade | standard | `look-and-feel.md` §9 |
| Not enrolled → listening (first print enrolled via Settings) | 140 ms (fast) crossfade | standard | `look-and-feel.md` §9 |
| Listening → scan accepted | 140 ms (fast) crossfade | standard | `look-and-feel.md` §9 |
| Listening → scan failed | 140 ms (fast) crossfade | standard | `look-and-feel.md` §9 |
| Scan failed → listening (retry ready) | 140 ms (fast) crossfade | standard | `look-and-feel.md` §9 |
| Scan accepted → session unlock dissolve | 220 ms (base) opacity 1→0 | standard | `look-and-feel.md` §9 base; matches `lock-smartcard.md` §2.4 |
| Any state → hidden (smart card inserted) | 140 ms (fast) crossfade | standard | `lock-smartcard.md` §0.1 mode switch |
| Hidden → restored (smart card removed) | 140 ms (fast) crossfade + auto-focus password | standard | `lock-smartcard.md` §3.1 |

The scan-accepted hold duration before unlock proceeds is 400 ms, matching
the smart-card success hold (`lock-smartcard.md` §2.4).

### 1.6 Keyboard and focus

The fingerprint glyph itself is **not** a keyboard-focusable element. It is
a status indicator. The password field retains focus as specified in
`lock-switch-user.md`. When the glyph is in the "not enrolled" state and
its tooltip link is visible, Tab moves focus to the link; Enter activates
`settings://pane/biometrics`. Focus ring on the tooltip link uses the
2-colour ring per `focus-ring-and-rulings.md` §2.2 (outer
`focus_ring_outer` + inner `focus_ring_inner`, radius = text bounding box − 1 px).

---

## 2. Settings > Biometrics pane

### 2.1 Pane declaration

Per `settings-host.md` §3:

| Field | Value |
|---|---|
| Current identity | `biometrics` |
| Previous identity | (none — new pane) |
| Roam policy | Preference: "Use fingerprint to unlock". Machine fact: enrolled finger IDs. Secret: biometric templates (never roam, stored in Vault) |
| Search vocabulary | fingerprint, biometric, touch, unlock, enroll, scan, reader, sensor |
| Symbol | `fingerprint` (reuses `icons/fingerprint.svg` glyph name) |
| Enclosure colour | `#3569BD` (accent blue, theme-invariant) |

### 2.2 Pane header (host-rendered)

The host renders the header per `settings-host.md` §4. The pane does not
draw its own title.

| Property | Value | Source |
|---|---|---|
| Symbol | 24 × 24 fingerprint glyph in accent enclosure | `settings-host.md` §3.4 |
| Title | "Biometrics" | Declared by pane |
| Summary | "Fingerprint reader and enrolled prints" | Declared by pane; one-line |

### 2.3 Pane body sections

The body has three sections, rendered top-to-bottom in the detail area.
Sections are visible together; the detail area scrolls (`settings-host.md`
§8.1). No tabs, no apply button.

#### 2.3.1 Section: Reader status

A single non-interactive row communicating hardware state.

| Property | Value | Source |
|---|---|---|
| Row height | `row` (28 px) | `look-and-feel.md` §6 |
| Leading icon | 18 × 18 fingerprint glyph | Shell icon slot convention |
| Label | "Fingerprint reader" | body 13 px / 18 px, weight 400, `text_primary` |
| Trailing status text | One of: "Connected", "Not connected", "Error" | caption 12 px / 16 px, weight 400 |
| Status colour (connected) | `accent` | Positive state |
| Status colour (not connected) | `text_muted` | Neutral/absent state |
| Status colour (error) | `danger` | Fault state |
| Section gap above | `space.6` (24 px) from pane header bottom | `look-and-feel.md` §6 |

#### 2.3.2 Section: Enrolled fingerprints

A list of enrolled fingers with removal capability.

| Property | Value | Source |
|---|---|---|
| Section heading | "Enrolled fingerprints" | overline 11 px / 14 px, weight 600, uppercase, +8% tracking, `text_secondary` |
| Heading spacing | `space.6` (24 px) above, `space.3` (12 px) below | `look-and-feel.md` §6 |
| List container | Vertical stack, no border, no background | Flat list on pane surface |
| Row height | `row` (28 px) | `look-and-feel.md` §6 |
| Row leading | 18 × 18 fingerprint glyph, `text_secondary` | Identifies row type |
| Row label | Finger name (e.g., "Right index finger") | body 13 px / 18 px, `text_primary` |
| Row trailing action | "Remove" ghost text | caption 12 px / 16 px, `text_action` (`depth-text-glass-rev1.md` §3.1) |
| Remove hover | `text_action_hover` (#7AB8E8 dark / #155A96 light) | `depth-text-glass-rev1.md` §3.3 |
| Remove focus ring | 2-colour ring per `focus-ring-and-rulings.md` §2.2; radius = caption bbox − 1 px | Opaque-pane values |
| Empty state | "No fingerprints enrolled" in `text_muted`, body 13 px, centred vertically in 56 px area | Shown when list is empty |
| Remove confirmation | Inline replacement: row text changes to "Removed" in `text_muted` for 600 ms, then row disappears. No modal dialog. | Immediate write per `settings-host.md` §8.1 |

#### 2.3.3 Section: Add fingerprint

An inline enrollment flow, not a separate dialog.

| Property | Value | Source |
|---|---|---|
| Trigger | "Add fingerprint" button | Filled button: `accent` fill, `accent_fg` label, `md` radius (10 px) |
| Button size | Height 36 px (`row` + 8 px padding), min-width 120 px | `look-and-feel.md` §6 |
| Button position | Left-aligned below enrolled list, `space.4` (16 px) gap | `look-and-feel.md` §6 |

**Enrollment sub-states:**

| Sub-state | Visual | Duration | Notes |
|---|---|---|---|
| Idle | "Add fingerprint" button visible | — | Default |
| Scanning | Button replaced by horizontal progress bar (200 × 4 px, pill radius, `accent` fill on `border` track) + "Touch the sensor…" label in body 13 px `text_secondary` | Progress animates over sensor feedback; label static | No spring; linear fill |
| Success | Progress bar replaced by checkmark glyph (24 × 24, `accent`) + "Fingerprint added" label in body 13 px `text_primary` | Hold 1200 ms, then return to idle with new finger in list | Confirmation window |
| Failure | Progress bar replaced by warning triangle (24 × 24, `danger`) + "Could not read fingerprint. Try again." label in body 13 px `text_primary` + "Try again" ghost button in `text_action` | Hold until dismissed or retry clicked | Actionable failure |

All sub-state transitions: 140 ms (fast) crossfade, standard ease, no spring.

**Finger naming:** On success, the pane assigns a default name ("Fingerprint N"
where N is the next integer) and adds it to the enrolled list immediately.
Renaming is out of scope for v1.

#### 2.3.4 Section: Unlock toggle

| Property | Value | Source |
|---|---|---|
| Row height | `row` (28 px) | `look-and-feel.md` §6 |
| Label | "Use fingerprint to unlock" | body 13 px / 18 px, `text_primary` |
| Switch | 40 × 22 px pill track, 18 px white knob | `look-and-feel.md` Controls section |
| Switch on-state | `accent` track, white thumb | `look-and-feel.md` Controls |
| Switch off-state | `muted` track, white thumb | `look-and-feel.md` Controls; `switch_off` token per BL1813 |
| Disabled condition | Switch disabled (40% opacity, no activation target) when enrolled list is empty | Cannot enable without enrolled prints |
| Section gap | `space.6` (24 px) above | `look-and-feel.md` §6 |
| Write timing | Immediate on toggle; no apply button | `settings-host.md` §8.1 |

### 2.4 Keyboard navigation and focus

All interactive elements in the pane body follow `focus-ring-and-rulings.md`
§2.2. The pane sits on an opaque surface (`surface` token), so focus rings
use `focus_ring_opaque_outer` (#FFFFFF dark / #000000 light) +
`focus_ring_opaque_inner` (#0E1420 dark / #F0F4FA light).

Tab order: enrolled finger "Remove" links (top to bottom) → "Add fingerprint"
button → "Use fingerprint to unlock" switch. Arrow keys do not navigate
within the list (it is not a selection list). Escape from any focused element
returns focus to the sidebar.

### 2.5 Token compliance audit

Every colour in this spec resolves to a defined token. **No literal hex in
render code.** `surface.elevated`, `surface.interactive`, and
`surface.overlay` are not used.

| Token used | Defined in | Theme values (dark / light) |
|---|---|---|
| `text_primary` | look-and-feel.md §5 | theme-derived |
| `text_secondary` | look-and-feel.md §5 | theme-derived |
| `text_muted` | look-and-feel.md §5 | theme-derived |
| `text_action` | depth-text-glass-rev1.md §3.1 | #5A9FD4 / #1B6AAF |
| `text_action_hover` | depth-text-glass-rev1.md §3.3 | #7AB8E8 / #155A96 |
| `text_secondary_on_glass` | lock-screen.md §2.3 | #C8CCD2 / #3E4450 |
| `text_link_on_glass` | depth-text-glass-rev1.md §2 / Appendix A | #7EB8FF / #0B4F8A |
| `accent` | look-and-feel.md §4 | #3569BD / #3569BD |
| `accent_fg` | look-and-feel.md §4 | white |
| `danger` | lock-screen.md §5.2 | #D94F4F / #C53030 |
| `muted` (switch off) | look-and-feel.md Controls | theme-derived (`switch_off` token) |
| `border` | look-and-feel.md §1 | theme-derived |
| `popover` | look-and-feel.md §2 | theme-derived |
| `focus_ring_opaque_outer` | focus-ring-and-rulings.md §2.1 | #FFFFFF / #000000 |
| `focus_ring_opaque_inner` | focus-ring-and-rulings.md §2.1 | #0E1420 / #F0F4FA |
| `spacing.space.2` | look-and-feel.md §6 | 8 px |
| `spacing.space.3` | look-and-feel.md §6 | 12 px |
| `spacing.space.4` | look-and-feel.md §6 | 16 px |
| `spacing.space.6` | look-and-feel.md §6 | 24 px |
| `radius.sm` | look-and-feel.md §7 | 6 px |
| `radius.md` | look-and-feel.md §7 | 10 px |
| `motion.duration.instant` | look-and-feel.md §9 | 80 ms |
| `motion.duration.fast` | look-and-feel.md §9 | 140 ms |
| `motion.duration.base` | look-and-feel.md §9 | 220 ms |

---

## 3. Motion summary

All motion uses `look-and-feel.md` §9 durations and `standard`
cubic-bezier(0.2, 0.8, 0.2, 1) easing. **No springs anywhere.**

| Transition | Duration | Easing | Source |
|---|---|---|---|
| Lock glyph state change (any) | 140 ms (fast) | standard | look-and-feel.md §9 |
| Lock glyph tooltip entry | 140 ms (fast) | standard | look-and-feel.md §9 |
| Lock glyph tooltip exit | 80 ms (instant) | standard | look-and-feel.md §9 |
| Scan accepted → unlock dissolve | 220 ms (base) | standard | look-and-feel.md §9 |
| Settings enrollment sub-state change | 140 ms (fast) | standard | look-and-feel.md §9 |
| Settings remove confirmation fade | 140 ms (fast) | standard | look-and-feel.md §9 |
| Reduced motion | All durations → 0 ms | — | look-and-feel.md §9 prefers-reduced-motion |

---

## 4. Builder checklist

| Area | Item | Spec section | Acceptance |
|---|---|---|---|
| shell/lock/fingerprint | Fingerprint glyph renders at 20 px, 8 px left of password field | §1.2 | Position measured |
| shell/lock/fingerprint | Five states with correct token colours | §1.3 | Token sampled per state |
| shell/lock/fingerprint | Tooltip shows after 400 ms hover/focus with correct text | §1.4 | Delay and content verified |
| shell/lock/fingerprint | "Not enrolled" tooltip links to settings://pane/biometrics | §1.4 | Link activates pane |
| shell/lock/fingerprint | State transitions use fast (140 ms) crossfade, no spring | §1.5 | Animation inspector confirms |
| shell/lock/fingerprint | Glyph hidden during smart-card reading/PIN states | §1.2 | Zero glyph pixels rendered |
| shell/lock/fingerprint | Scan accepted holds 400 ms before unlock | §1.5 | Timing verified |
| settings/biometrics | Pane declared with identity, symbol, enclosure colour | §2.1 | Host loads pane |
| settings/biometrics | Reader status row shows connected/not-connected/error | §2.3.1 | Three states render |
| settings/biometrics | Enrolled list shows finger names with Remove action | §2.3.2 | List populated from backend |
| settings/biometrics | Remove writes immediately, no confirmation dialog | §2.3.2 | Row disappears after 600 ms feedback |
| settings/biometrics | Add fingerprint flow: scanning → success/failure | §2.3.3 | Sub-states transition correctly |
| settings/biometrics | Unlock toggle disabled when no prints enrolled | §2.3.4 | Switch non-interactive |
| settings/biometrics | All focus rings use 2-colour opaque-pane values | §2.4 | Ring sampled |
| settings/biometrics | No surface.elevated / surface.interactive / surface.overlay | §0, §2.5 | Grep confirms zero references |
| settings/biometrics | All colours resolve to listed tokens | §2.5 | Token audit passes |
| icons | fingerprint.svg: 24x24 viewBox, 1.5 px stroke, round caps, currentColor | §1.1 | SVG validates |