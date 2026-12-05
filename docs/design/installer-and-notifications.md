# Sankasi OS — Installer & Notifications Visual Spec (BL2543, BL2544, BL2546, BL2547, BL2555, BL2557)

Owner-approved visual contract for six blocked backlog rows. All values are exact logical pixels at scale 1; the compositor scales uniformly. Colours are token references from `sankasi-themes.json` (Obsidian Black dark theme is the render baseline). Never use literal hex in UI code.

All installer screens share a single window frame: 800 × 600 px content area, `surface` background, 32 px horizontal padding (`space.8`), 24 px vertical padding (`space.6`). Title uses `title2` (20 px / 26 px, weight 600, `text_primary`). Footer is a 64 px tall bar pinned to the bottom with Back/Next buttons right-aligned, 12 px gap (`space.3`).

---

## 1. BL2543 — Disk Selection

### 1.1 Row height decision: keep 92 px

The existing 92 px row already ships with three text lines, a size bar and an amber "Has X" pill. **Keep 92 px.** Rationale: reducing to the §2.4 list default of 48 px would force the partition layout line and the capacity bar to collapse into tooltips, losing the at-a-glance comparison that disk selection requires. The 92 px height accommodates:

- Line 1: model name (`headline`, 13 px / 20 px, weight 600, `text_primary`)
- Line 2: capacity + partition summary (`caption`, 12 px / 16 px, `text_secondary`)
- Line 3: capacity bar (6 px tall, `border` track, `accent` fill for used space)
- Amber pill: right-aligned on line 1 when an OS is detected

Changing to 48 px would violate the information-density requirement in the acceptance test ("verify both appear, warning renders only on populated disk").

### 1.2 Row anatomy (92 px tall, 100% width minus 64 px horizontal padding)

| Element | Size | Position | Token / Style | Source |
|---|---|---|---|---|
| Device icon | 22 × 22 px | Left-aligned, vertically centred (35 px from top) | `text_secondary` glyph; HDD/SSD/NVMe variant by device type | look-and-feel.md §2.4 ("device icon 22 px left-aligned") |
| Model name | headline 13/20 w600 | 12 px right of icon (`space.3`), baseline at y=32 | `text_primary` | look-and-feel.md §5 |
| Capacity + partitions | caption 12/16 | Below model, 4 px gap (`space.1`), baseline at y=52 | `text_secondary`; format: "480 GB · 2 partitions (ext4, swap)" | look-and-feel.md §5 |
| Capacity bar | 6 px tall, full row width minus icon/text column | Below text, 8 px gap (`space.2`), y=64 to y=70 | Track: `border`; Fill: `accent` proportional to used space; radius `pill` | look-and-feel.md §2.4 slider track convention |
| Amber "Has OS" pill | 18 px tall, variable width (8 px horizontal pad each side) | Right-aligned on line 1, vertically centred on model baseline | Background: `warning` token at 20% alpha; Text: `warning`, `caption` 12 px w600; Radius: `pill` | Derived from danger/warning family; rows.txt BL2543 |
| Selection indicator | Full-row `hover` fill on pointer; persistent `selected` fill + 2 px left `accent` marker on selection | Entire row, radius `md` (10 px) | look-and-feel.md §4 persistent selection | look-and-feel.md §4 |

Row gap: 8 px (`space.2`) between rows. List scrolls vertically if > 5 disks visible.

### 1.3 Amber warning banner (existing-OS disk selected)

Appears below the disk list, above the footer, only when the selected disk has an existing OS.

| Property | Value | Source |
|---|---|---|
| Height | 48 px | Sufficient for icon + two-line text |
| Padding | 16 px horizontal (`space.4`), 12 px vertical (`space.3`) | look-and-feel.md §6 |
| Background | `warning` at 12% alpha on `surface` | Warning-banner convention |
| Border | 1 px `warning` at 40% alpha, radius `md` (10 px) | Consistent with popover edge treatment |
| Icon | 18 × 18 px triangle-exclamation, `warning` colour, left-aligned | look-and-feel.md §2.3 icon slot |
| Text line 1 | "This disk contains Sankasi OS 24.11." — `body` 13/18, `text_primary` | rows.txt BL2543 verbatim |
| Text line 2 | "Erasing will delete all user data." — `caption` 12/16, `text_secondary` | rows.txt BL2543 verbatim |
| Gap icon-to-text | 12 px (`space.3`) | look-and-feel.md §6 |

### 1.4 "Erase and Install" danger button

Replaces the standard Next button in the footer when the warning banner is visible.

| Property | Value | Source |
|---|---|---|
| Label | "Erase and Install" | rows.txt BL2543 |
| Style | Filled `danger` background, white (`accent_fg`) label | look-and-feel.md §4 primary action pattern, substituting `danger` for `accent` |
| Height | 36 px | Standard button height (look-and-feel.md §6 `row` = 28 px control + padding) |
| Min-width | 140 px | Accommodates label at headline 13 px w600 + 32 px horizontal padding |
| Radius | `md` (10 px) | look-and-feel.md §7 |
| Hover | Brighten 20% in linear-light sRGB | look-and-feel.md §3.1 hover rule |
| Pressed | Darken 8% | look-and-feel.md §3.1 pressed rule |
| Focus ring | 2-colour ring per focus-ring-and-rulings.md §2.2 | Outer `focus_ring_outer`, inner `focus_ring_opaque_inner` |
| Keyboard order | Tab order: disk list → warning banner (read-only) → Erase and Install button → Back button | look-and-feel.md §11 keyboard order matches visual |

When no OS is detected on the selected disk, the standard Next button (`accent` fill) appears instead.

---

## 2. BL2544 — User Creation

### 2.1 Form layout

Centred column, 400 px max-width, vertically centred in the 800 × 600 content area. Fields stack with 16 px gap (`space.4`).

| Field | Label | Input height | Notes |
|---|---|---|---|
| Full Name | `body` 13/18 `text_secondary` above, 4 px gap | 36 px | Accepts Unicode including Indic scripts (look-and-feel.md §0 `type.indic`) |
| Username | Same label style | 36 px | POSIX validation `[a-z_][a-z0-9_-]*` |
| Password | Same label style | 36 px | Masked input; strength meter below |
| Confirm Password | Same label style | 36 px | Match validation |

Input field style: `surface` background, 1 px `border` stroke, radius `md` (10 px), 12 px horizontal padding (`space.3`). Focus: 2-colour ring per focus-ring-and-rulings.md §2.2.

### 2.2 Inline username error

| Property | Value | Source |
|---|---|---|
| Trigger | Real-time on input change (within 1 frame) | rows.txt BL2544 |
| Position | Directly below the username field, 4 px gap (`space.1`) | look-and-feel.md §6 |
| Text role | `caption` 12/16 | look-and-feel.md §5 |
| Colour | `danger` token | rows.txt BL2544 ("inline error below field in `danger` caption role") |
| Icon | 12 × 12 px circle-exclamation, `danger`, inline left of text, 4 px gap | Status-never-colour-alone rule (look-and-feel.md §11) |
| Animation | Fade in over `instant` (80 ms) | look-and-feel.md §9 |
| Dismissal | Clears within 1 frame of valid input | rows.txt BL2544 |
| Example text | "Username must start with a–z or _ and contain only a–z, 0–9, _ or -" | Derived from POSIX rule in rows.txt |

### 2.3 Three-segment password-strength meter

The builder uses the existing three-level heuristic (no zxcvbn). The meter has exactly three segments.

| Property | Value | Source |
|---|---|---|
| Total width | Matches password field width (400 px max) | Aligned to form column |
| Segment height | 4 px | Thin indicator, not a progress bar |
| Segment gap | 4 px (`space.1`) between segments | look-and-feel.md §6 |
| Segment radius | `pill` (999 px) | look-and-feel.md §7 |
| Segment widths | Equal thirds: each segment = (field_width − 2 × 4) / 3 | Three equal segments |

#### Segment colours by strength level

| Level | Segments lit | Lit colour | Unlit colour | Label (right-aligned, caption 12 px) |
|---|---|---|---|---|
| Weak | 1 of 3 | `danger` | `border` at 40% alpha | "Weak" in `danger` |
| Fair | 2 of 3 | `warning` | `border` at 40% alpha | "Fair" in `warning` |
| Strong | 3 of 3 | `success` | n/a | "Strong" in `success` |

Colour tokens: `danger`, `warning`, `success` from `sankasi-themes.json`. These are distinct from `accent` to avoid conflating password quality with primary actions. The three-level mapping replaces the zxcvbn score ≥3 reference in rows.txt BL2544 (the builder's heuristic produces three discrete levels, not a continuous score).

Label position: 8 px right of the meter (`space.2`), vertically centred on the meter, `caption` 12/16.

Transition between levels: `instant` (80 ms) snap, no interpolation. Per look-and-feel.md §9 state-snap timing.

---

## 3. BL2546 — Privacy Consent

### 3.1 Step order position

Privacy consent appears **after** user creation (BL2544) and **before** the installation progress screen. This ensures the user has an identity before being asked about telemetry, and the choice is recorded before any data could be collected during install.

Wizard step sequence: Welcome → Disk Selection (BL2543) → User Creation (BL2544) → **Privacy Consent (BL2546)** → Confirm & Install → Progress → Complete.

### 3.2 Screen layout

Centred column, 480 px max-width, vertically centred.

| Element | Spec | Source |
|---|---|---|
| Title | "Privacy" — `title2` 20/26 w600, `text_primary`, centred | look-and-feel.md §5 |
| Subtitle | "Your choices help improve Sankasi OS." — `body` 13/18, `text_secondary`, centred, 8 px below title (`space.2`) | look-and-feel.md §5 |
| Telemetry card | 480 × auto, `surface` background, 1 px `border`, radius `lg` (14 px), 20 px padding (`space.5`), 24 px below subtitle (`space.6`) | look-and-feel.md §7 lg radius for cards |
| Switch row | Inside card, full width | See §3.3 |
| Description | Below switch row inside card, 12 px gap (`space.3`) | See §3.3 |
| Next button | Disabled until explicit choice made | rows.txt BL2546 |

### 3.3 Telemetry toggle row

| Element | Size / Style | Source |
|---|---|---|
| Switch track | **40 × 22 px**, pill radius | look-and-feel.md Controls section ("40 × 22 px pill track") |
| Switch knob | 18 px diameter, white, inset 2 px from track edge | look-and-feel.md Controls section |
| Off-state track | `switch_off` token | look-and-feel.md §2.4 ("off-state: the `switch_off` track"); rows.txt BL2546 |
| On-state track | `accent` token | look-and-feel.md Controls section |
| Knob position | Left when off, right when on | look-and-feel.md Controls section |
| Label | "Share anonymous usage statistics" — `body` 13/18, `text_primary`, 12 px right of switch (`space.3`) | rows.txt BL2546 (adapted for brevity) |
| Description | "Share anonymous usage statistics to improve Sankasi OS. No personal data is collected. You can change this anytime in Settings." — `caption` 12/16, `text_secondary`, 4 px below label (`space.1`) | rows.txt BL2546 verbatim core phrase + context |
| Row alignment | Switch vertically centred to label first line | Visual alignment convention |

### 3.4 Next-button gating logic

| State | Button appearance | Enabled? |
|---|---|---|
| Screen entry (no interaction) | Ghost style, `text_muted` label, 40% opacity | ❌ Disabled |
| Toggle turned ON | `accent` fill, `accent_fg` label | ✅ Enabled |
| Toggle turned OFF after being ON | Ghost style, `text_action` label, full opacity | ✅ Enabled (choice was made) |
| Toggle turned OFF then ON again | `accent` fill, `accent_fg` label | ✅ Enabled |

The button transitions between disabled and enabled states with `instant` (80 ms) opacity change. Once enabled, it remains enabled regardless of subsequent toggle changes (rows.txt: "disabling again keeps it enabled (choice made)").

### 3.5 Persistence

The chosen value writes to the installed system's privacy config at install time. Default is unchecked (opt-in model). No telemetry is sent during installation regardless of choice.

---

## 4. BL2547 — Installation Failure Modal

### 4.1 Dialog container

| Property | Value | Source |
|---|---|---|
| Type | Modal dialog (blocks all underlying interaction) | rows.txt BL2547 |
| Width | 420 px | Sufficient for error code + message + buttons |
| Max-height | 320 px | Prevents oversized dialogs |
| Radius | **10 px** (`md`) | rows.txt BL2547 ("material.popover radius md=10 px"); look-and-feel.md §7 |
| Background | `popover` token | look-and-feel.md §2 |
| Glass | `material.popover`: blur 18 px, saturation 0.95, tint α 0.68 dark | depth-text-glass-rev1.md §2.1 |
| Noise | Luminance-only, α 0.014 dark | depth-text-glass-rev1.md §1.1 |
| Elevation | e4: contact 1/3/0.18, ambient 18/48/0.30 (Settings-dark override) | depth-text-glass-rev1.md §4.1 |
| Border | 1 px `border` at 12% alpha (edge definition 0.10 dark) | depth-text-glass-rev1.md §4.2; look-and-feel.md §2 |
| Padding | 24 px all sides (`space.6`) | look-and-feel.md §6 |
| Entry animation | Scale 0.96 → 1.0 + opacity 0 → 1 over `slow` (360 ms) standard ease | look-and-feel.md §9 dialog enter |

### 4.2 Content layout (top to bottom, 24 px padding)

| Element | Spec | Source |
|---|---|---|
| Error icon | 32 × 32 px circle-x, `danger` colour, centred | Status-shape convention |
| Error code | "ERR_DISK_WRITE_0x1A" — `mono` 12/18, `text_secondary`, centred, 12 px below icon (`space.3`) | rows.txt BL2547 example; look-and-feel.md §5 mono role |
| Error message | "Could not write to /dev/sda2. The disk may be full or damaged." — `body` 13/18, `text_primary`, centred, 8 px below code (`space.2`), max-width 360 px | rows.txt BL2547 verbatim |
| Button row | Horizontal, right-aligned, 12 px gap (`space.3`), 24 px below message (`space.6`) | look-and-feel.md §6 |

### 4.3 Buttons

| Button | Style | Width | Label | Token | Source |
|---|---|---|---|---|---|
| Retry (primary) | Filled `accent`, `accent_fg` label | Auto (min 100 px) | "Retry" | `accent` fill | rows.txt BL2547 ("accent fill") |
| Save Log (secondary) | Ghost: transparent bg, 1 px `border`, `text_action` label | Auto (min 100 px) | "Save Log" | `text_action` label, `border` stroke | depth-text-glass-rev1.md §3.3 ghost button convention |

Both buttons: height 36 px, radius `md` (10 px), `headline` 13/20 w600 label. Hover/pressed/focus per look-and-feel.md §4.

Note: rows.txt mentions "Abort Installation" as ghost danger, but the task brief specifies "Save Log" as the secondary button. **Save Log is the secondary action.** Abort is available from the top-bar session menu during installation and is not duplicated in this dialog.

### 4.4 Keyboard order and behaviour

| Tab order | Element | Action on Enter/Space |
|---|---|---|
| 1 | Retry button (focused by default on dialog open) | Re-attempts the failed operation; preserves all prior form state (rows.txt BL2547) |
| 2 | Save Log button | Opens file-save dialog for installer log; dialog remains open |

Escape key: does **not** dismiss the dialog (installation cannot proceed without user action). The user must explicitly choose Retry or Save Log. This prevents accidental dismissal during a critical failure state.

Focus ring: 2-colour ring per focus-ring-and-rulings.md §2.2, using `focus_ring_opaque_outer` / `focus_ring_opaque_inner` since the dialog background resolves to an opaque popover surface.

---

## 5. BL2555 — Actionable Notifications

### 5.1 Banner notification (transient, top-right)

| Property | Value | Source |
|---|---|---|
| Width | 360 px | Notification convention |
| Min-height | Auto (content-driven) | Adapts to body + actions |
| Padding | 16 px all sides (`space.4`) | look-and-feel.md §6 |
| Radius | `lg` (14 px) | look-and-feel.md §7 notification radius |
| Background | `material.notification`: blur 18 px, sat 0.95, tint α 0.68 dark, noise α 0.014 | depth-text-glass-rev1.md §1.1, §2.1 |
| Elevation | e3 | look-and-feel.md §8 notifications |
| Border | 1 px `border` at 12% alpha | Edge definition |

#### Banner content layout

| Element | Spec | Source |
|---|---|---|
| App icon | 22 × 22 px, left-aligned | look-and-feel.md §2.4 icon size |
| App name | `caption` 12/16, `text_muted`, 8 px right of icon (`space.2`) | look-and-feel.md §5 |
| Timestamp | `caption` 12/16, `text_muted`, right-aligned on same line as app name | Convention |
| Title | `headline` 13/20 w600, `text_primary`, full width, 8 px below header (`space.2`) | look-and-feel.md §5 |
| Body | `body` 13/18, `text_secondary`, full width, 4 px below title (`space.1`), max 3 lines with ellipsis | look-and-feel.md §5 |
| Action row | Below body, 12 px gap (`space.3`), horizontal, left-aligned, 8 px gap between buttons (`space.2`) | rows.txt BL2555 |

#### Action buttons in banner

| Property | Value | Source |
|---|---|---|
| Max actions | **2** | rows.txt BL2555 ("up to two inline action buttons") |
| Height | **28 px** | rows.txt BL2555 |
| Style | Ghost: transparent background, no border, `accent` text | rows.txt BL2555 ("ghost style and `accent` text") |
| Label | `headline` 13/20 w600, truncated at **12 characters** with ellipsis | rows.txt BL2555 |
| Hover | `hover` fill behind label, radius `sm` (6 px) | look-and-feel.md §4 |
| Click | Invokes XDG notification action callback; notification slides out with `instant` (80 ms) ease | rows.txt BL2555 |
| Overflow | If > 2 actions provided by the app, only the first 2 are shown; remaining are accessible via the notification centre entry | Convention; centre is the full-fidelity view |

#### Inline reply field

Not included in banners. Inline reply is available only in the notification centre (§5.2) where vertical space permits. Banners prioritise glanceability and dismissal speed.

### 5.2 Notification centre entry

Same content layout as the banner with these additions:

| Addition | Spec | Source |
|---|---|---|
| Inline reply field | Appears below action row when the notification includes a reply action. Height 32 px, `surface` bg, 1 px `border`, radius `md` (10 px), placeholder "Reply…" in `text_muted`. Send button (arrow icon, 22 × 22, `accent`) right-aligned inside field. | New; derived from input field conventions in look-and-feel.md §6 |
| Reply submission | Enter key or send-button click invokes the reply XDG action callback with the field text; notification dismissed with 80 ms slide-out | Consistent with banner action behaviour |
| Expanded body | Up to 6 lines before ellipsis (vs 3 in banner) | Centre has more vertical space |
| Action buttons | Same 2-action limit, same 28 px ghost style, same 12-char truncation | Consistent with banner |

### 5.3 Slide-out animation

| Property | Value | Source |
|---|---|---|
| Duration | **80 ms** (`instant`) | rows.txt BL2555 ("80 ms instant ease") |
| Easing | Standard cubic-bezier(0.2, 0.8, 0.2, 1) | look-and-feel.md §9 |
| Direction | TranslateX +100% (slide right off screen for banners; slide right for centre entries) | Convention |
| Reduced motion | Instant removal, no animation | look-and-feel.md §9 prefers-reduced-motion |

---

## 6. BL2557 — Per-App Notification Settings

### 6.1 Settings pane location

Accessible from the notification centre group header gear icon (rows.txt BL2557). Opens as a Settings pane within the existing Settings window framework.

### 6.2 Pane layout

| Region | Width | Content |
|---|---|---|
| App list (left) | 240 px | Scrollable list of apps that have posted notifications |
| Detail panel (right) | Remaining width (min 320 px) | Per-app toggles for the selected app |

Separator: 1 px `divider` vertical line between list and detail.

### 6.3 App list rows

| Property | Value | Source |
|---|---|---|
| Row height | **36 px** | rows.txt BL2557 ("Toggle rows use 36 px height per look-and-feel.md §2.4") |
| Icon | 22 × 22 px app icon, left-aligned, 12 px left padding (`space.3`) | look-and-feel.md §2.4 |
| App name | `body` 13/18, `text_primary`, 8 px right of icon (`space.2`), truncates with ellipsis | look-and-feel.md §5 |
| Selected row | `selected` fill, 2 px left `accent` marker | look-and-feel.md §4 persistent selection |
| Hover | `hover` fill, radius `md` (10 px) | look-and-feel.md §4 |
| Focus | 2-colour ring per focus-ring-and-rulings.md §2.2 | Ring on keyboard nav only |

### 6.4 Detail panel toggles

Four toggle rows, stacked with 0 px gap (dividers between), inside a grouped card with `surface` background, 1 px `border`, radius `lg` (14 px), 16 px padding (`space.4`).

| Toggle | Label | Default | GSettings key |
|---|---|---|---|
| Banners | "Banners" | On | `org.sankasi.notifications.app.<id>.banners` |
| Sounds | "Sounds" | On | `org.sankasi.notifications.app.<id>.sounds` |
| Badges | "Badges" | On | `org.sankasi.notifications.app.<id>.badges` |
| Lock Screen | "Lock Screen" | On | `org.sankasi.notifications.app.<id>.lock-screen` |

#### Toggle row anatomy

| Element | Spec | Source |
|---|---|---|
| Row height | 36 px | rows.txt BL2557 |
| Label | `body` 13/18, `text_primary`, left-aligned, 16 px left padding | look-and-feel.md §5 |
| Switch | **40 × 22 px** track, 18 px white knob, right-aligned, 16 px right padding | look-and-feel.md Controls section |
| Off-state track | `switch_off` token | look-and-feel.md §2.4; depth-text-glass-rev1.md confirms unified token |
| On-state track | `accent` token | look-and-feel.md Controls section |
| Divider | 1 px `divider` between rows, full width minus 32 px padding | look-and-feel.md §6 |
| Immediate apply | Changes persist to GSettings on toggle; no save button | rows.txt BL2557 |

#### Banner style sub-selector

When "Banners" is on, a secondary row appears below it:

| Property | Value |
|---|---|
| Label | "Banner Style" — `caption` 12/16, `text_secondary` |
| Control | Segmented control: "Transient" \| "Persistent", 28 px tall, `md` radius, `selected` fill on active segment |
| Default | Transient |
| GSettings key | `org.sankasi.notifications.app.<id>.banner-style` |

This sub-selector is indented 24 px from the toggle label to communicate hierarchy.

---

## Appendix A — Token cross-reference

| Token | Used in | Defined in |
|---|---|---|
| `danger` | BL2543 warning pill, erase button, BL2544 error, BL2547 icon | sankasi-themes.json |
| `warning` | BL2543 banner bg/border/icon, BL2544 Fair meter | sankasi-themes.json |
| `success` | BL2544 Strong meter | sankasi-themes.json |
| `accent` | BL2543 bar fill, BL2546 on-switch, BL2547 Retry btn, BL2555 action text | sankasi-themes.json |
| `switch_off` | BL2546 off-switch, BL2557 off-switch | sankasi-themes.json; look-and-feel.md §2.4 |
| `text_action` | BL2547 Save Log btn, disabled-then-chosen Next | depth-text-glass-rev1.md §3.1 |
| `focus_ring_outer` / `focus_ring_inner` | All keyboard-focused elements | focus-ring-and-rulings.md §2.1 |
| `material.popover` | BL2547 dialog glass | depth-text-glass-rev1.md §2.1 |
| `material.notification` | BL2555 banner glass | depth-text-glass-rev1.md §2.1 |
| `border` | Field strokes, meter unlit, dividers | sankasi-themes.json |
| `surface` | Pane backgrounds | sankasi-themes.json |
| `popover` | Dialog background | sankasi-themes.json |

## Appendix B — Builder verification matrix

| BL | Criterion | Spec section | Pass condition |
|---|---|---|---|
| BL2543 | Two virtual disks appear, warning only on populated | §1.3 | Amber banner conditional on OS detection |
| BL2543 | Erase button uses danger token | §1.4 | Filled danger, white label |
| BL2544 | Invalid username shows error within 1 frame | §2.2 | Danger caption with icon |
| BL2544 | Three-segment meter maps to three heuristic levels | §2.3 | Weak=danger/1, Fair=warning/2, Strong=success/3 |
| BL2546 | Next disabled at entry, enabled after any toggle | §3.4 | Gating logic table |
| BL2546 | Choice persists to installed system | §3.5 | Config written at install |
| BL2547 | Dialog radius 10 px | §4.1 | md radius |
| BL2547 | Retry preserves form state | §4.4 | No state reset on retry |
| BL2555 | Max 2 actions, 28 px ghost, accent text | §5.1 | Action button spec |
| BL2555 | Slide-out 80±5 ms | §5.3 | Instant duration |
| BL2557 | Toggle rows 36 px | §6.4 | Row height |
| BL2557 | Changes apply immediately, no save button | §6.4 | GSettings write on toggle |