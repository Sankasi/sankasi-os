# Sankasi OS — Micro-Visual Spec (Privacy, OSD, Capture, Lock, Glyphs)

Owner-approved addendum to `look-and-feel.md` and `fluid.md`. All sizes are
**logical px at 1×**; the compositor scales uniformly. Colours are theme token
names unless a literal hex is given for an identity colour that does not vary
by theme. Code must match these values exactly.

---

## 1. Privacy indicators (top bar, right cluster)

### 1.1 Order and grouping

When one or more privacy-sensitive resources are in use, a **privacy group**
appears inside the right cluster, immediately to the left of the Show Desktop
button and to the right of the date/time label. The group is a horizontal row
with 4 px gap between items, 8 px right margin from the Show Desktop button.
Items appear in this fixed order (left → right):

1. Microphone
2. Camera
3. Screen sharing
4. Location

Only active resources render; inactive ones take no space. When no resource is
active the entire group collapses to zero width with an `instant` (80 ms) exit.

### 1.2 Glyph vs dot

Each indicator is a **glyph**, not a dot. Dots do not convey which resource is
active and fail the "never colour alone" rule (§11 look-and-feel). Each glyph
is 14 × 14 logical px, centred in a 28 × 28 hit target. The glyph uses
`currentColor` so it inherits the per-kind colour below.

| Resource | Token name | Colour (dark / light) | Shape description |
|---|---|---|---|
| Microphone | `privacy.mic` | `#F28B82` / `#C53D34` | Classic mic capsule with stand |
| Camera | `privacy.camera` | `#FDD663` / `#B07A1E` | Rounded rectangle body + circle lens |
| Screen sharing | `privacy.screen` | `#8AB4F8` / `#1A5FB4` | Monitor outline with outward arrow |
| Location | `privacy.location` | `#A8DAB5` / `#2D7A4F` | Teardrop pin with inner dot |

These colours are **identity colours** (not accent-derived); they remain stable
across themes to preserve learned association. They meet ≥ 3:1 contrast against
both `title_bar` backgrounds when composited above Aurora Glass.

### 1.3 Hover tooltip

Hovering any indicator shows a tooltip after 300 ms delay using
`material.tooltip` (e2, radius `sm` = 6 px). Content:

- Line 1: resource name ("Microphone", "Camera", "Screen sharing", "Location")
- Line 2: app name(s) using it, comma-separated, truncated at 24 chars with ellipsis

Tooltip anchors 4 px below the glyph, horizontally centred on the hit target,
clamped to screen edges with 8 px gutter. Enter/exit: `fast` (140 ms) standard
ease, translateY −2 → 0 + opacity 0 → 1.

### 1.4 Reduced motion

When `prefers-reduced-motion` is set:

- Indicators appear/disappear instantly (no fade).
- Tooltip appears instantly at final position.
- No pulsing or breathing animation on active indicators (there is none by
  default; this prohibits adding one).

### 1.5 Z-order and stacking

Privacy indicators live in the top bar's own layer tree at z-index 0 (same as
other right-cluster items). Tooltips are e2 popovers and stack above the bar.
The privacy group never overlaps the date/time label; if the available space
between the date label and Show Desktop is < `(count × 28 + (count−1) × 4)` px,
the centre title truncates further to make room rather than letting indicators
collide.

---

## 2. On-screen display (OSD)

### 2.1 Shared container

All OSDs share one visual treatment:

- **Material:** `material.hud` (Heavy blur class, cost 4). Background token
  `hud` with tint alpha 0.92 dark / 0.94 light, blur 24 px, saturation 0.8.
- **Shape:** Pill, radius `pill` = 999 px. Height 48 px. Width varies by content
  (see below). No border, no shadow glow. Elevation e3.
- **Position:** Centred horizontally on the primary output, 64 px above the
  bottom edge of the screen (logical). On multi-monitor setups, the OSD
  appears on the display that currently has keyboard focus.
- **Typography:** `headline` (13 px / 20 px, weight 600), `text_primary`,
  tabular-nums for numeric values. Icon slot 20 × 20 px left-aligned with
  12 px internal padding from the pill edge; text follows with 8 px gap.
- **Enter motion:** `fast` (140 ms) standard ease, scale 0.96 → 1.0 + opacity
  0 → 1, anchored at vertical centre.
- **Exit motion:** `instant` (80 ms) standard ease, opacity 1 → 0 only (no
  scale-out; avoids visual noise on rapid key repeats).
- **Dwell time:** 1200 ms after the last triggering event. Each repeat resets
  the dwell timer. After dwell expires, exit motion plays.
- **Reduced motion:** enter/exit are instant opacity-only; no scale.

### 2.2 Keyboard layout name (Super+Space)

- **Trigger:** Super+Space press (and release, to confirm selection).
- **Content:** Layout icon (16 × 16 globe-with-letter glyph, `currentColor`) +
  layout display name (e.g. "English (US)", "日本語", "हिन्दी"). Max width
  280 px; truncate with ellipsis.
- **Width:** Auto-fit to content, min 120 px, max 280 px.
- **Stacking:** OSD renders above notifications (z-index +1 relative to
  notification layer). A notification arriving during OSD dwell queues behind
  the OSD and appears after the OSD exits.

### 2.3 Caps Lock / Num Lock state

- **Trigger:** Caps Lock or Num Lock key toggle.
- **Content:** Lock icon (16 × 16, `currentColor`) + "Caps Lock On" /
  "Caps Lock Off" / "Num Lock On" / "Num Lock Off". The word "On" uses
  `accent`; "Off" uses `text_muted`.
- **Width:** Auto-fit, min 140 px.
- **Note:** The lock icon is the same glyph for both; the label disambiguates.

### 2.4 Volume and brightness

- **Trigger:** Volume up/down/mute keys; brightness up/down keys.
- **Content:** Leading icon (speaker-with-waves or sun-with-rays, 20 × 20,
  `currentColor`) + horizontal progress bar (120 × 6 px, pill track, `border`
  unfilled, `accent` filled) + percentage label (tabular-nums, 36 px wide,
  right-aligned). Mute state: speaker-slash icon, bar at 0 %, label "Muted"
  in `text_muted`.
- **Width:** Fixed 220 px.
- **Brightness note:** Brightness icon uses the sun glyph; the bar and label
  behave identically to volume.

### 2.5 Stacking with notifications

OSDs and notifications occupy separate layers:

| Layer | Z-order | Contents |
|---|---|---|
| Top bar | base | Status items, privacy indicators |
| OSD | base + 2 | Volume, brightness, caps/num, layout |
| Notifications | base + 1 | Toast banners, notification panel |
| Popovers | base + 3 | Menus, tooltips |

An OSD appearing while a notification toast is visible renders above it. The
notification does not dismiss; it remains at its lower z-order and reasserts
visually once the OSD exits.

---

## 3. Screen recording indicator and capture toolbar

### 3.1 Recording indicator (top bar)

When screen recording is active, a **recording chip** replaces the privacy
indicators' screen-sharing glyph (screen sharing and recording are mutually
exclusive states of the same resource; recording takes priority).

- **Shape:** Pill, height 28 px, auto-width, radius `pill`. Background
  `danger` at 16 % opacity; foreground `danger`.
- **Content:** Red circle (8 × 8, `danger`, solid fill) + elapsed time in
  `mono` 12 px tabular-nums (e.g. "00:04:32") + stop button.
- **Stop affordance:** 16 × 16 square icon (`stop-square` glyph,
  `currentColor`), 28 × 28 hit target, 4 px left margin from the time label.
  Hover: `hover` fill behind the stop icon. Click stops recording.
- **Spacing:** 8 px internal padding left/right, 6 px gap between elements.
- **Position:** Same slot as privacy indicators (right cluster, left of Show
  Desktop). When recording is active, the chip occupies the privacy group
  position and other privacy indicators shift left or hide (recording implies
  screen-sharing privacy).
- **Motion:** Enter with `fast` (140 ms) standard ease, opacity + scale 0.96 →
  1.0. Exit with `instant` (80 ms) opacity out. Elapsed time updates every
  second with no animation (tabular-nums prevent layout shift).
- **Reduced motion:** instant enter/exit, no scale.

### 3.2 Screenshot flash (`screenshot.flash` token)

When a screenshot is captured (Print Screen, Super+Shift+S, or capture toolbar
button), a full-screen flash provides immediate feedback.

- **Token:** `screenshot.flash`
- **Colour:** `text_primary` (white in dark theme, near-black in light theme).
- **Opacity curve:** 0 → 0.6 over 40 ms (linear), then 0.6 → 0 over 120 ms
  (ease-out). Total duration 160 ms.
- **Z-order:** Above everything except the cursor. Rendered as a dedicated
  overlay surface, not composited through the top bar.
- **Reduced motion:** flash is suppressed entirely; the shutter sound (if
  enabled) and the save confirmation toast provide non-visual feedback.

### 3.3 Pointer-visibility toggle glyph

The capture toolbar includes a toggle to show/hide the pointer in screenshots.

- **Glyph:** `pointer-toggle` (see §5 SVG). 16 × 16, `currentColor`.
- **States:**
  - Pointer visible (default): glyph at 100 % opacity, no badge.
  - Pointer hidden: glyph at 50 % opacity + 12 × 12 circle-slash badge in
    `text_muted` at bottom-right corner of the 28 × 28 hit target.
- **Hit target:** 28 × 28 px. Toggle on click. State persists per-session.
- **Tooltip:** "Show pointer" / "Hide pointer" on hover, same treatment as
  privacy indicator tooltips.

---

## 4. Lock screen

### 4.1 Input-method / Caps Lock state mark

When the user has an active input method (IME) or Caps Lock is on at the lock
screen, a small state mark appears below the password field:

- **Position:** Centred horizontally, 16 px below the password field's bottom
  edge.
- **Size:** Auto-width pill, height 24 px, radius `pill`.
- **Material:** Opaque `surface.elevated` (no glass on lock screen for
  performance and security; the lock screen uses solid backgrounds only).
- **Content:**
  - IME active: IME icon (14 × 14, `currentColor`) + layout name in `caption`
    (12 px / 16 px), `text_secondary`. Example: "あ Japanese".
  - Caps Lock on: Lock icon (14 × 14) + "Caps Lock" in `caption`,
    `text_secondary`.
  - Both active: two pills side by side with 4 px gap, IME first.
- **Motion:** `fast` (140 ms) opacity fade in/out. No slide.
- **Reduced motion:** instant appearance.

### 4.2 Notification preview treatment

Lock-screen notifications respect the user's lock-screen privacy setting. Three
modes, each with distinct rendering:

| Mode | Behaviour | Visual |
|---|---|---|
| **Hidden** | No notification content shown. Only a count badge on the notification bell icon in the lock-screen status row. | Badge: 18 × 18 circle, `accent` fill, white numeral in `caption` weight 600. |
| **Count only** | App icon + app name + timestamp only. Body text replaced with "Notification hidden". | Row height 48 px, radius `md`. App icon 24 × 24. Body text in `text_muted` italic. |
| **Full** | Complete notification rendered as on desktop, minus action buttons (actions require unlock). | Standard notification card, radius `lg`, material `surface.elevated` (solid). |

Default mode: **Count only**. Setting stored in `notifications.lock_preview`
(enum: `hidden` | `count` | `full`).

Notification cards on the lock screen stack vertically with 8 px gap, max 5
visible, scrollable. Each card enters with `fast` (140 ms) slide-up + opacity.
Reduced motion: instant placement.

---

## 5. Placeholder glyph replacements

All glyphs below are 16 × 16 viewBox, single-colour `currentColor`, symbolic
(flat, no gradients, no clip-art style). Written to `./svg/<name>.svg`.

### 5.1 Terminal split-horizontal (`split-horizontal`)

Horizontal line dividing a rectangle into top and bottom halves. Represents
splitting the terminal pane horizontally (new pane below).

- Stroke width: 1.5 px.
- Outer rect: 14 × 14 centred, rx 2.
- Divider: horizontal line at y=8, x1=2, x2=14.

### 5.2 Terminal split-vertical (`split-vertical`)

Vertical line dividing a rectangle into left and right halves. Represents
splitting the terminal pane vertically (new pane beside).

- Stroke width: 1.5 px.
- Outer rect: 14 × 14 centred, rx 2.
- Divider: vertical line at x=8, y1=2, y2=14.

### 5.3 Files view-mode switcher (`view-mode`)

Three horizontal lines of decreasing width stacked vertically, representing a
list/view toggle. This is the generic "switch view" glyph for the Files app
toolbar.

- Stroke width: 1.5 px, stroke-linecap round.
- Lines centred horizontally: y=4 width 12, y=8 width 9, y=12 width 6.

### 5.4 Top-bar focused-app indicator (`focused-app-bar`)

A narrow horizontal bar rendered beneath the active app's icon in the top bar.
This replaces the ambiguous 4 px running dot for the *focused* state (the dot
remains for *running-but-not-focused*).

- **Width:** 16 px.
- **Height:** 2 px.
- **Radius:** 1 px (fully rounded ends).
- **Colour:** `accent`.
- **Position:** Centred horizontally under the 22 × 22 icon artwork, 2 px
  below the icon's bottom edge (i.e. 4 px above the bottom of the 28 × 28 hit
  target).
- **Motion:** `geometry.quick` spring (response 0.25, damping 0.88) for
  horizontal slide when focus moves between apps. Opacity cross-fade
  `light.fade` (120 ms) for appearance/disappearance.
- **vs running dot:** The 4 px `accent` dot (§1.1 look-and-feel) indicates
  *running*. The 16 × 2 bar indicates *focused*. When an app is both running
  and focused, only the bar is shown (it subsumes the dot). When running but
  not focused, only the dot is shown. Transition between them uses
  `micro.symbol` (150 ms) morph.

### 5.5 Stop square (`stop-square`)

Filled square used in the recording indicator's stop button.

- Filled rect: 10 × 10 centred at (8,8), rx 1.
- No stroke.

### 5.6 Pointer toggle (`pointer-toggle`)

Cursor arrow with a visibility slash overlay for the hidden state.

- Arrow: simplified pointer path, stroke 1.5 px.
- Slash (hidden state only): diagonal line from (3,13) to (13,3), stroke 1.5 px.
- The SVG contains only the arrow; the slash is applied programmatically via
  the badge described in §3.3.

---

## 6. Builder checklist

| Backlog | Item | Spec section | Acceptance |
|---|---|---|---|
| BL1832 | Privacy indicators in top bar | §1 | Four glyphs render in correct order with identity colours; tooltip shows app name; reduced-motion suppresses all motion; group collapses when inactive |
| BL1843 | OSD for keyboard layout, caps/num, volume/brightness | §2 | HUD pill at correct position; dwell 1200 ms; stacks above notifications; reduced-motion removes scale |
| BL1859 | Screen recording indicator with elapsed time and stop | §3.1 | Chip replaces screen-share glyph; stop button functional; tabular-nums time; enter/exit motion correct |
| BL1820 | Screenshot flash token | §3.2 | `screenshot.flash` colour/opacity/duration match spec; suppressed under reduced motion |
| BL1821 | Pointer-visibility toggle glyph | §3.3 | Glyph swaps opacity + badge; tooltip correct; state persists per-session |
| BL1822 | Lock-screen IME/caps mark | §4.1 | Pill appears below password field; correct content for IME and caps; reduced-motion instant |
| BL1823 | Lock-screen notification preview modes | §4.2 | Three modes render distinctly; default is count-only; max 5 visible; no action buttons |
| BL1824 | Terminal split-horizontal glyph | §5.1 | SVG matches spec; renders at 16 × 16 currentColor |
| BL1831 | Terminal split-vertical glyph | §5.2 | SVG matches spec; renders at 16 × 16 currentColor |
| BL1720 | Files view-mode switcher glyph | §5.3 | SVG matches spec; renders at 16 × 16 currentColor |
| BL1713 | Top-bar focused-app indicator (bar vs dot) | §5.4 | 16 × 2 bar under focused icon; 4 px dot for running-only; spring slide on focus change; mutual exclusion |
| BL1800 | Stop-square glyph for recording | §5.5 | SVG matches spec; used in §3.1 chip |
| BL1591 | Pointer-toggle glyph for capture toolbar | §5.6 | SVG matches spec; used in §3.3 toggle |