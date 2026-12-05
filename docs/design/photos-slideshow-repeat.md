# Photos Slideshow — End Behaviour Control (BL34
Dark theme (Obsidian Black). All values are logical pixels at scale 2. Every value cites its source section. No gloss, no glare; depth from shadows and blur only (`depth-text-glass-rev1.md` preamble). Motion uses only `look-and-feel.md` §9 durations. `surface.elevated`, `surface.interactive`, `surface.overlay` and `surface.inset` are NOT tokens.

---

## 1. Placement Decision

The end-behaviour control lives **in the slideshow on-screen control bar**, as a toggle button immediately right of Play/Pause and left of Next. A menu placement was rejected because:

- The setting is a per-session playback choice users adjust mid-show; burying it in a menu adds friction during active viewing.
- The existing control bar already groups playback controls (Previous, Play/Pause, Next) with presentation toggles (Interval, Ken Burns); loop/stop is semantically a playback control.
- Photos has no preferences sheet (BL3451 open question), so there is no alternative persistent-settings surface.

Source: `photos-edit-slideshow.md` §2.5 on-screen controls layout.

---

## 2. Glyph Specification

Two icons on the 24 × 24 line set per `photos-edit-slideshow.md` §4.1:

| Property | Value | Source |
|---|---|---|
| Canvas | 24 × 24 px viewBox | `photos-edit-slideshow.md` §4.1 |
| Stroke width | 1.5 px | `photos-edit-slideshow.md` §4.1 |
| Stroke cap | Round | `photos-edit-slideshow.md` §4.1 |
| Stroke join | Round | `photos-edit-slideshow.md` §4.1 |
| Fill | `none` (stroke-only) | `photos-edit-slideshow.md` §4.1 |
| Colour | `currentColor` | `photos-edit-slideshow.md` §4.1 |
| Optical padding | ~2 px internal margin; glyphs occupy ~20 × 20 px live area | `photos-edit-slideshow.md` §4.1 |

### 2.1 repeat.svg (loop-on state)

Two curved arrows forming a continuous cycle: upper arrow sweeps right-to-left with an arrowhead at the left terminus, lower arrow sweeps left-to-right with an arrowhead at the right terminus. Both arcs share a common vertical centre and mirror symmetrically. Conveys "repeat / loop".

File: `icons/repeat.svg`

### 2.2 repeat-off.svg (loop-off / stop state)

Identical double-arrow glyph as `repeat.svg` with a single diagonal strike-through line from top-left (2, 2) to bottom-right (22, 22). The strike uses the same 1.5 px stroke, round caps, `currentColor`. Conveys "no repeat / stop at end".

File: `icons/repeat-off.svg`

---

## 3. Button Specification

| Property | Value | Source |
|---|---|---|
| Position | On-screen control bar, between Play/Pause and Next buttons | `photos-edit-slideshow.md` §2.5 controls order; this spec inserts Repeat after Play/Pause |
| Hit target | 32 × 32 px | `photos-edit-slideshow.md` §2.5 button size |
| Icon size | 18 × 18 px centred within hit target | Consistent with toolbar icon convention (`photos-edit-slideshow.md` §2.1) |
| Radius | `sm` = 6 px | `photos-edit-slideshow.md` §2.5 button radius |
| Resting state | Ghost: transparent fill, `text_primary` icon | `photos-edit-slideshow.md` §2.5 button style |
| Hover state | `hover` fill, `text_primary` icon, 140 ms standard ease | `look-and-feel.md` §4, §9 (fast) |
| Active (loop-on) state | `selected` fill, `accent` icon, instant 80 ms | `look-and-feel.md` §4 persistent selection, §9 (instant) |
| Inactive (loop-off) state | Ghost: transparent fill, `text_secondary` icon | Distinct from active; resting ghost convention |
| Focus ring | 2-colour: 1 px `focus_ring_outer` `#FFFFFF` + 1 px `focus_ring_inner` `#0A1828`, radius = element radius − 1 px = 5 px (min 2 px) | `photos-edit-slideshow.md` §1.1 focus ring convention |
| Disabled | N/A — toggle is always enabled | — |

### 3.1 State mapping

| Loop setting | Icon file | Icon colour | Button fill |
|---|---|---|---|
| Loop (default) | `repeat.svg` | `accent` | `selected` |
| Stop at end | `repeat-off.svg` | `text_secondary` | Transparent (ghost) |

The active (loop-on) state uses `selected` fill + `accent` icon to match the persistent-selection pattern from `look-and-feel.md` §4, making the toggle's on-state visually distinct from surrounding ghost buttons at a glance.

---

## 4. Tooltip

| Property | Value | Source |
|---|---|---|
| Text (loop-on) | "Loop slideshow" | Descriptive label |
| Text (loop-off) | "Stop after last photo" | Descriptive label |
| Style | Standard tooltip: `caption` 12 px / 16 px `text_primary` on `popover` background, `sm` radius = 6 px, elevation e2 | `look-and-feel.md` §7, §8 |
| Delay | 600 ms hover dwell before appearance | Standard tooltip convention |
| Dismiss | Pointer leave or key press; 80 ms instant fade-out | `look-and-feel.md` §9 (instant) |

---

## 5. Keyboard Shortcut

| Property | Value |
|---|---|
| Key | `L` (lowercase, no modifier) |
| Scope | Active only when slideshow on-screen controls are visible or slideshow has keyboard focus |
| Action | Toggles between loop and stop-at-end |
| Rationale | `L` for "Loop"; mnemonic, single-hand reachable, does not conflict with existing slideshow keys (Escape = exit, Space = play/pause, Left/Right = prev/next) |
| Feedback | Toggle state changes instantly (80 ms); tooltip briefly appears for 1.5 s confirming new state |

---

## 6. Persistence

The end-behaviour choice **persists across sessions** via the existing Photos sidecar/settings store (same mechanism as Ken Burns toggle and interval preference). Default for new installations and first launch: **loop**.

Rationale: users who prefer stop-at-end (e.g., presenting a finite set) should not have to re-toggle every session; the default loop matches BL3451's stated default.

---

## 7. Motion

All state transitions use only `look-and-feel.md` §9 durations:

| Transition | Duration | Easing | Source |
|---|---|---|---|
| Hover fill appear/disappear | 140 ms | Standard cubic-bezier(0.2, 0.8, 0.2, 1) | `look-and-feel.md` §9 (fast) |
| Toggle state change (fill + icon swap) | 80 ms | Crisp | `look-and-feel.md` §9 (instant) |
| Tooltip appear | 140 ms | Standard | `look-and-feel.md` §9 (fast) |
| Tooltip dismiss | 80 ms | Instant | `look-and-feel.md` §9 (instant) |
| Controls auto-hide (includes repeat button) | 220 ms | Standard | `photos-edit-slideshow.md` §2.5 |
| Controls re-show | 140 ms | Standard | `photos-edit-slideshow.md` §2.5 |
| Reduce Motion | All durations → 0 ms | — | `look-and-feel.md` §9 |

No spring animations. No scale transforms on the button itself.

---

## 8. Updated On-Screen Controls Order

Per `photos-edit-slideshow.md` §2.5, the revised left-to-right order is:

Previous (◀) · Play/Pause (▶/❚❚) · **Repeat (̸)** · Next (▶) · separator · Interval picker · separator · Ken Burns toggle · separator · Exit (✕)

The repeat button sits in the playback cluster (left group), separated from the settings cluster (interval, Ken Burns) by the existing divider. This keeps playback-related controls contiguous.

---

## Token Reference

| Token | Value | Used By |
|---|---|---|
| `text_primary` | `#F1F3F4` | Resting icon (loop-off tooltip text) |
| `text_secondary` | Theme token | Loop-off icon |
| `accent` | `#3569BD` | Loop-on icon |
| `selected` | Theme token | Loop-on button fill |
| `hover` | Theme token | Hover fill |
| `focus_ring_outer` | `#FFFFFF` | Keyboard focus outer ring |
| `focus_ring_inner` | `#0A1828` | Keyboard focus inner ring |
| Radius `sm` | 6 px | Button corners, tooltip |
| Elevation e2 | 1/2/0.36, 6/14/0.26 | Tooltip elevation |
| Material popover | Blur 18 px, sat 0.95, tint α 0.68 dark, noise α 0.014 lum | Tooltip background |