# Sankasi OS — App Permission Prompts Spec

Owner-approved visual spec for first-use permission dialogs, top-bar capture
indicators, and Settings > Privacy. All values are **exact logical px at 1×**;
the compositor scales uniformly. Colours are theme token names from
`sankasi-themes.json` (Obsidian Black dark, Sankasi Silver light). Code must match
these values exactly. Security rule F05: camera, microphone and screen-capture
grants never outlive the session; location and file grants may persist until
revoked.

---

## 1. Shared first-use dialog

### 1.1 Container

| Property | Value | Source |
|---|---|---|
| Width | 400 px | rows.txt BL2840 |
| Min height | 240 px (expands for variants) | rows.txt BL2840 |
| Material | `material.popover` | depth-text-glass-rev1.md §2.1 |
| Blur | 18 px | depth-text-glass-rev1.md §2.1 |
| Saturation | 0.95 | depth-text-glass-rev1.md §2.1 |
| Tint α dark / light | 0.68 / 0.74 | depth-text-glass-rev1.md §2.1 |
| Noise α dark / light | 0.014 / 0.012 luminance-only | depth-text-glass-rev1.md §1.1 |
| Radius | `xl` = 20 px, squircle smoothing 0.6 | look-and-feel.md §7 |
| Elevation | e4 | look-and-feel.md §8 |
| Border | 1 px `border` stroke | look-and-feel.md §2 |
| Perimeter ring | edge alpha 0.12 dark / 0.16 light, inner catch-light 0.035 dark / 0.05 light | look-and-feel.md §2 |
| Padding | 24 px horizontal, 20 px vertical | space.6 + space.5, look-and-feel.md §6 |
| Entry motion | scale 0.96 → 1.0 over `slow` (360 ms) standard ease + opacity 0 → 1 | look-and-feel.md §9 |
| Exit motion | reverse at `instant` (80 ms) | look-and-feel.md §9 |
| Reduced motion | instant placement, no scale | look-and-feel.md §9 |

### 1.2 Layout (top to bottom)

| Element | Size / type | Spacing below | Token / style | Source |
|---|---|---|---|---|
| App icon | 48 × 48 px | 16 px (`space.4`) | App-supplied icon, radius `md` (10 px) | rows.txt BL2840; look-and-feel.md §7 |
| Title | `title3` 18/24 w650 | 8 px (`space.2`) | `text_primary` | look-and-feel.md §5 |
| Body | `body` 13/18 w400 | 16 px (`space.4`) | `text_secondary`; includes cleaned purpose string from manifest | look-and-feel.md §5; rows.txt BL2840 |
| Remember checkbox | 16 × 16 box, label `body` | 20 px (`space.5`) | Checkbox radius `xs` (4 px); label `text_secondary` | look-and-feel.md §7, §5 |
| Button row | Deny + Allow, right-aligned | — | 8 px gap (`space.2`) between buttons | look-and-feel.md §6 |

### 1.3 Buttons

| Button | Role | Fill | Label | Radius | Height | Min width |
|---|---|---|---|---|---|---|
| Deny | Secondary | Transparent | `text_action` | `md` (10 px) | 32 px | 80 px |
| Allow | Primary | `accent` | `accent_fg` | `md` (10 px) | 32 px | 80 px |

Hover/pressed/focus states per look-and-feel.md §4. Keyboard focus uses the
2-colour ring (focus-ring-and-rulings.md §2): 1 px `focus_ring_outer` + 1 px
`focus_ring_inner`, inset, radius = element radius − 1 px (min 2 px).

### 1.4 Remember checkbox semantics (F05)

| Permission kind | Checkbox label | Persistence |
|---|---|---|
| Camera | "Remember for this session" | Until logout or app quit |
| Microphone | "Remember for this session" | Until logout or app quit |
| Screen capture | "Remember for this session" | Until logout or app quit |
| Location | "Remember this choice" | Until revoked in Settings |
| Files | "Remember this choice" | Until revoked in Settings |

Default state: unchecked for camera/microphone/screen; checked for folder-specific
file grants; unchecked for all-files grants (rows.txt BL2843).

### 1.5 Dark and light appearance

Both themes use identical geometry. Glass parameters differ per
depth-text-glass-rev1.md §2.1. Text tokens resolve per theme:
- Dark: `text_primary` #F1F3F4, `text_secondary` #A8ACB2, `text_action` #5A9FD4,
  `accent` #3569BD, `accent_fg` #FFFFFF.
- Light: `text_primary` #1A1D23, `text_secondary` #5F6368, `text_action` #1B6AAF,
  `accent` #3569BD, `accent_fg` #FFFFFF.

Body text contrast ≥ 4.5:1 on the glass surface in both themes
(look-and-feel.md §11).

---

## 2. Microphone variant

Extends the shared dialog (§1) with two additions below the body text.

### 2.1 Level meter

| Property | Value | Source |
|---|---|---|
| Height | 6 px | rows.txt BL2841 |
| Width | 100% of dialog content width (352 px after padding) | Derived from §1.2 |
| Track | `border` token, radius `pill` (999 px) | look-and-feel.md §7 |
| Fill | `accent` token, proportional to input level, left-aligned | rows.txt BL2841 |
| Position | 8 px below body text (replaces §1.2 body spacing of 16 px) | Adaptation |
| Animation | Real-time, updates within 100 ms of audio input change | rows.txt BL2841 test criterion |
| Active only | While dialog is visible; stops on dismiss | rows.txt BL2841 |

Empty state: track shows `border` only, no fill. Loud state: `accent` fill
extends proportionally. No peak indicator or clipping marker.

### 2.2 Test microphone link

| Property | Value | Source |
|---|---|---|
| Label | "Test microphone" | rows.txt BL2841 |
| Style | `text_action` with optional hover underline | depth-text-glass-rev1.md §3.3 |
| Position | 4 px below level meter | space.1, look-and-feel.md §6 |
| Action | Opens Sound Settings test panel | rows.txt BL2841 |
| Focus ring | 2-colour ring per focus-ring-and-rulings.md §2 | — |

Dialog min-height expands to accommodate meter + link (~280 px total).

---

## 3. Location variant

Replaces the shared dialog's body and remember checkbox with granularity
radios, a map thumbnail, and a persistence toggle.

### 3.1 Granularity radios

| Option | Description | Caption | Source |
|---|---|---|---|
| Precise location | GPS/WiFi positioning | "Within 10 metres" | rows.txt BL2842 |
| Approximate location | City-level positioning | "Within 5 kilometres" | rows.txt BL2842 |
| Deny | No location access | — | rows.txt BL2842 |

Each radio: 16 × 16 circle, `border` track, `accent` fill when selected.
Label `body` 13/18 `text_primary`. Description `caption` 12/16
`text_secondary`. Vertical stack, 12 px gap (`space.3`) between options.
Radio radius follows `xs` (4 px) for the inner dot; outer circle uses full
16 px. Focus ring per focus-ring-and-rulings.md §2.

### 3.2 Map thumbnail

| Property | Value | Source |
|---|---|---|
| Size | 200 × 120 px | rows.txt BL2842 |
| Radius | `md` (10 px) | look-and-feel.md §7 |
| Border | 1 px `border` | look-and-feel.md §2 |
| Content | Approximate-area map showing city-level region | rows.txt BL2842 |
| Offline fallback | Non-map illustration: concentric circles representing signal range on a solid `surface.elevated` background, with a centred pin glyph (`privacy.location` colour) | Design decision: offline availability required; abstract range illustration conveys "approximate" without tile dependency |
| Position | 16 px below radio group | space.4 |

When precise location is selected, the thumbnail shows a smaller inner circle
(higher precision). When approximate is selected, the outer circle is
emphasised. Deny hides the thumbnail.

### 3.3 Persistence toggle

| Property | Value | Source |
|---|---|---|
| Options | "Only this time" / "Always" | rows.txt BL2842 |
| Style | Segmented control or radio pair, `body` label | Adaptation |
| Default | "Only this time" | Security-conservative default |
| Position | 16 px below map thumbnail | space.4 |
| Persistence | Per-app, stored in privacy settings | rows.txt BL2842 |

Dialog height expands to ~380 px to accommodate radios + map + toggle.

---

## 4. Files variant

Extends the shared dialog with a scope preview and access-level radios.

### 4.1 Scope preview

| Property | Value | Source |
|---|---|---|
| Folder icon | 24 × 24 px, `text_secondary` | rows.txt BL2843 |
| Path preview | `mono` 12/18, `text_secondary`, truncated with ellipsis at 320 px | rows.txt BL2843; look-and-feel.md §5 |
| Position | 8 px below title, before body | space.2 |
| Format | "{AppName} wants to access {scope}" where scope = "your Documents folder", "your Pictures folder", or "all files" | rows.txt BL2843 |

### 4.2 Access-level radios

| Option | Description |
|---|---|
| Read only | App can view files but not modify |
| Read and write | App can view and modify files |
| Deny | No file access |

Same radio styling as §3.1. Vertical stack, 12 px gap. Default selection:
none (user must choose). Dialog height expands to ~300 px.

### 4.3 Remember checkbox

Per F05 and rows.txt BL2843: defaults **checked** for folder-specific grants
(Documents, Pictures), **unchecked** for all-files grants. Label: "Remember
this choice" (files may persist until revoked).

---

## 5. Screen-capture variant

Uses a distinct warning treatment due to sensitivity.

### 5.1 Warning icon

| Property | Value | Source |
|---|---|---|
| Icon | Shield-eye composite glyph | rows.txt BL2844 |
| Size | 48 × 48 px | rows.txt BL2844 |
| Colour | `warning` token | rows.txt BL2844 |
| Position | Replaces app icon slot in §1.2 | Adaptation |

### 5.2 Warning body

| Property | Value | Source |
|---|---|---|
| Text | "This app will be able to see everything on your display, including passwords and private messages." | rows.txt BL2844 |
| Style | `body` 13/18, `text_primary` (not `text_secondary`) for emphasis | rows.txt BL2844 |
| Weight | 400 (emphasis via colour role, not weight increase) | look-and-feel.md §5 |

### 5.3 Capture options

| Option | Behaviour |
|---|---|
| Entire screen | Captures all displays |
| Single window | Opens window picker thumbnail grid |
| Deny | No capture |

Same radio styling as §3.1. When "Single window" is selected, a thumbnail
grid appears below the radios:

| Property | Value |
|---|---|
| Grid | 3 columns, 96 × 72 px thumbnails, 8 px gap |
| Thumbnail | Window preview, radius `sm` (6 px), 1 px `border` |
| Selection | 2 px `accent` border on selected thumbnail |
| Max visible | 6 thumbnails (2 rows); scrollable if exceeded |
| Position | 12 px below radio group |

Dialog height expands to ~420 px when picker is visible.

### 5.4 Session-only remember

Checkbox label: "Remember for this session" (F05). Default unchecked.

---

## 6. Top-bar capture indicator

Reconciles rows.txt BL2844 with shell-micro-visuals.md §1 and §3.

### 6.1 Privacy indicators (shell-micro-visuals.md §1)

When camera, microphone, screen sharing, or location is active, a **glyph**
(not a dot) appears in the top bar right cluster. Each glyph is 14 × 14 px
in a 28 × 28 hit target, using identity colours:

| Resource | Token | Dark / Light | Shape |
|---|---|---|---|
| Microphone | `privacy.mic` | #F28B82 / #C53D34 | Mic capsule with stand |
| Camera | `privacy.camera` | #FDD663 / #B07A1E | Rounded rect + circle lens |
| Screen sharing | `privacy.screen` | #8AB4F8 / #1A5FB4 | Monitor with outward arrow |
| Location | `privacy.location` | #A8DAB5 / #2D7A4F | Teardrop pin with inner dot |

Order: mic → camera → screen → location, left to right, 4 px gap. Hover
shows tooltip after 300 ms with resource name and app name(s).

### 6.2 Screen recording chip (shell-micro-visuals.md §3.1)

When screen recording is active, a **recording chip** replaces the
screen-sharing glyph (mutually exclusive). The chip contains:

| Element | Size | Token | Notes |
|---|---|---|---|
| Red dot | 8 × 8 px | `danger` solid fill | rows.txt BL2844 "8 px warning dot" reconciled as the recording chip's red circle per shell-micro-visuals.md §3.1 |
| Elapsed time | `mono` 12 px tabular-nums | `danger` | e.g. "00:04:32" |
| Stop button | 16 × 16 icon, 28 × 28 hit target | `currentColor` (`danger`) | `stop-square` glyph; hover shows `hover` fill |
| Container | Pill, height 28 px, auto-width | `danger` at 16% opacity bg | Radius `pill` |
| Internal padding | 8 px left/right | — | 6 px gap between elements |

Position: same slot as privacy indicators (right cluster, left of Show
Desktop). Enter: `fast` (140 ms) scale 0.96 → 1.0 + opacity. Exit:
`instant` (80 ms) opacity out. Clicking stop terminates capture within
200 ms (rows.txt BL2844 test criterion) and removes the chip.

### 6.3 Reconciliation

The rows.txt "8 px warning dot" is the red circle **inside** the recording
chip defined by shell-micro-visuals.md §3.1. There is no separate standalone
dot; the chip is the single indicator for active screen capture. For
non-recording screen sharing (e.g. remote desktop without local recording),
the `privacy.screen` glyph (§6.1) is used instead. Revoking capture from
Settings or the chip's stop button immediately terminates the stream and
removes the indicator.

---

## 7. Settings > Privacy

### 7.1 Layout

Settings window uses the standard Settings frame (depth-text-glass-rev1.md
§4.1 shadow override for dark theme). Privacy pane is a vertical list of
permission-kind sections, each with a header and app rows.

| Section | Header | Content |
|---|---|---|
| Camera | "Camera" `title3` | List of apps with camera grants |
| Microphone | "Microphone" `title3` | List of apps with microphone grants |
| Location | "Location" `title3` | List of apps with location grants |
| Files | "Files and folders" `title3` | List of apps with file grants |
| Screen capture | "Screen capture" `title3` | List of apps with screen grants |

Section gap: 24 px (`space.6`). Header-to-list gap: 12 px (`space.3`).

### 7.2 App row

| Element | Size / Style | Notes |
|---|---|---|
| App icon | 32 × 32 px, radius `sm` | Leading |
| App name | `body` 13/18 `text_primary` | After icon, 12 px gap |
| Grant detail | `caption` 12/16 `text_secondary` | Below name: "Allowed", "Approximate only", "Read only", etc. |
| Revoke control | Switch (40 × 22 px) or dropdown | Trailing edge |
| Row height | 48 px | Standard settings row |
| Separator | 1 px `divider` between rows | Full width minus icon inset |

### 7.3 Location granularity change

For location-granted apps, the trailing control is a **dropdown** (not a
switch) with options: "Precise", "Approximate", "Denied". Changing the
selection takes effect immediately; no confirmation dialog. The current
granularity is reflected in the grant-detail caption.

### 7.4 File scope change

For file-granted apps, the trailing control shows the current scope
("Documents — Read only", "Pictures — Read and write", etc.). Clicking
opens a sub-menu to change scope or revoke entirely.

### 7.5 Session-only grants

Camera, microphone, and screen-capture rows show "This session only" in
`caption` `text_muted` beneath the grant detail. These grants disappear
from the list when the session ends or the app quits. The revoke control
for these rows is a "Revoke now" button (immediate termination) rather
than a persistent switch.

---

## 8. Motion summary

| Transition | Duration | Easing | Source |
|---|---|---|---|
| Dialog enter | 360 ms (`slow`) | standard cubic-bezier(0.2, 0.8, 0.2, 1) | look-and-feel.md §9 |
| Dialog exit | 80 ms (`instant`) | standard | look-and-feel.md §9 |
| Hover fill | 140 ms (`fast`) | standard | look-and-feel.md §4 |
| Press feedback | 80 ms (`instant`) | crisp | look-and-feel.md §4 |
| Focus ring | Instant | — | look-and-feel.md §4 |
| Level meter update | ≤ 100 ms | Linear | rows.txt BL2841 |
| Recording chip enter | 140 ms (`fast`) | standard | shell-micro-visuals.md §3.1 |
| Recording chip exit | 80 ms (`instant`) | standard | shell-micro-visuals.md §3.1 |
| Privacy indicator enter/exit | 80 ms (`instant`) | standard | shell-micro-visuals.md §1.1 |
| Reduced motion | All durations → 0 ms | — | look-and-feel.md §9 |

---

## 9. Accessibility

- Body text ≥ 4.5:1 contrast on glass in both themes (look-and-feel.md §11).
- Status never conveyed by colour alone: level meter has position/length;
  warning body uses `text_primary` emphasis; radio selections have distinct
  filled/unfilled states; recording chip includes elapsed-time text and stop
  icon.
- All interactive elements reachable by keyboard; focus order matches visual
  order (look-and-feel.md §11).
- Focus ring: 2-colour (focus-ring-and-rulings.md §2), ≥ 3:1 against all
  adjacent surfaces.
- Large-text scales (1.0–2.0) reflow all layouts; nothing clips
  (look-and-feel.md §11).
- Indic scripts: line-height multiplied by script factor, min 13 px, no
  letter-spacing (look-and-feel.md §11).

---

## 10. Builder checklist

| Area | Item | Spec section | Acceptance |
|---|---|---|---|
| dialog/container | 400 × 240 min, material.popover, xl radius, e4 | §1.1 | Matches exact values |
| dialog/container | Glass params: blur 18, sat 0.95, tint 0.68/0.74, noise 0.014/0.012 | §1.1 | depth-text-glass-rev1 §2.1/§1.1 |
| dialog/layout | 48 px icon, title3, body, checkbox, button row | §1.2 | Correct spacing and tokens |
| dialog/buttons | Deny secondary, Allow accent-filled | §1.3 | Correct roles |
| dialog/F05 | Session-only labels for camera/mic/screen | §1.4 | Checkbox label differs by kind |
| mic/meter | 6 px accent level meter below body | §2.1 | Real-time ≤ 100 ms |
| mic/link | "Test microphone" text_action link | §2.2 | Opens Sound Settings |
| location/radios | Precise/approximate/deny with captions | §3.1 | Correct descriptions |
| location/map | 200 × 120 thumbnail or offline illustration | §3.2 | Shows approximate area |
| location/persist | Only this time / Always toggle | §3.3 | Per-app storage |
| files/scope | Folder icon + mono path preview | §4.1 | Truncates with ellipsis |
| files/access | Read only / Read and write / Deny radios | §4.2 | Sandboxed portal token |
| screen/warning | 48 px shield-eye, warning colour, text_primary body | §5.1–5.2 | Emphasised warning |
| screen/options | Entire/single/deny + window picker grid | §5.3 | Picker appears on single select |
| topbar/privacy | Glyph indicators, identity colours, 14 × 14 in 28 × 28 | §6.1 | shell-micro-visuals §1 |
| topbar/recording | Chip with 8 px danger dot, elapsed time, stop button | §6.2 | shell-micro-visuals §3.1 |
| settings/privacy | Per-kind sections, app rows, revoke controls | §7 | Granularity change for location |
| motion | All durations match table | §8 | Reduced motion = 0 ms |
| a11y | Contrast ≥ 4.5:1 body, ≥ 3:1 focus ring | §9 | Both themes |

## Coordinator notes (A4, 29 Nov)

Where the build reads the spec, and where it cannot follow it to the letter:

- **Heights are the sum of the listed spacings.** Section 1.2's stack gives camera 240 exactly (the checkbox row is the label's 18 px line, the
  box centred in it); the other variants' "~280 / ~380 / ~300 / ~420" are rough estimates and the exact stack is longer: microphone 276,
  location 498, files 366, screen 352 (516 with the window picker). Tests pin the exact sums.
- **The perimeter ring's inner highlight is not drawn** (1.1): BL2244 removed that highlight from the compositor and the owner rejected glare; a test fails
  the build if it comes back. The edge ring (0.12 / 0.16) and the border are drawn.
- **The glass is real on the trusted surface.** The dialog blurs the (dimmed) frame under it (blur 18 as three box passes of 9 px), tints with
  the popover role at 0.68 / 0.74, takes saturation 0.95 and luminance noise 0.014 / 0.012. Under Reduce transparency it is the opaque popover.
- **No mono face ships**, so the files path preview (`mono` 12/18) is Inter 12 px until the mono face is added.
- **Allow stays dead until an option is chosen** where the dialog has options (files, location, screen; single window also needs a picked
  window), the same arming rules as every trusted-surface question (750 ms, pointer comes to Allow, Enter needs a Tab-chosen control).
- **The window picker lists the compositor's own windows** (never an app's list), by title; a picture of each is not drawn yet (the title is).
- **Top bar (section 6) was already built** by BL1832 / BL1823 and measures to the spec (14 px glyphs in 28 px targets in identity colours,
  the 28 px recording chip with the 8 px danger dot, time and the 28 px stop target); a portal share shows the `privacy.screen` glyph and the
  compositor's own Sharing pill with Stop. No change.
- **Settings > Privacy (section 7):** sections in the spec's order with `title3` headers (12 px to the list, 24 px between sections), 48 px rows,
  32 px icon tiles, name over caption. Three reconciliations: the 48 px row holds two lines, so "This session only" sits beside the grant
  detail on the caption line instead of under it; the location dropdown cycles Precise, Approximate, Denied on each press (a popup list is not
  built); a granted folder has "Revoke" (the scope sub-menu of 7.4 is not built: a scope is changed by revoking and answering the prompt
  again). Apps that could use a device but have no decision are still listed, with the switch off, so a person can turn one on from
  Settings (limited in time for the live devices, F05).

