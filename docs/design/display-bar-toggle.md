# Settings › Display — Top Bar Visibility (BL2469)

Owner-approved specification for the per-monitor top-bar visibility control in
Sankasi OS Settings. This document is the visual and behavioural contract;
implementations must match these values exactly. All colours are token
references from `sankasi-themes.json` (Obsidian Black dark, Sankasi Silver
light). Never use literal hex in UI code.

---

## 1. Placement

The control lives inside the **selected monitor's per-display settings panel**,
directly below the existing Night Light row and above any future display-level
rows. It is part of the same vertical stack that already contains Scale,
Resolution, Refresh Rate and Night Light. No new section header is introduced;
the row sits as a peer to Night Light with a 12 px `section_gap` separator
above it when Night Light is present, or flush to the preceding row otherwise.

When no monitor is selected (e.g. on first entry before the user clicks a
thumbnail), the entire per-display panel including this row is disabled at
40 % opacity with no activation target, matching the existing behaviour of
Scale / Resolution / Refresh / Night Light.

## 2. Row anatomy

| Element | Spec | Token / value |
|---|---|---|
| Row height | 28 px logical (`row`) | `space.row` |
| Leading icon | 18 × 18 "top bar" glyph (horizontal line with three dots beneath), centred vertically in a 28 × 28 hit target | `text_secondary` at rest, `text_primary` when row is focused |
| Label | "Show top bar", `body` 13 px / 18 px, weight 400 | `text_primary` |
| Helper text | "Hide to give apps more vertical space on this display.", `caption` 12 px / 16 px, weight 400, placed directly below the label within the same row cell | `text_muted` |
| Toggle switch | 40 × 22 px pill track, 18 px white circular knob inset 2 px | On: `accent` track. Off: `muted` track (`theme.token("switch_off")`). Knob always white. |
| Trailing padding | 16 px right gutter inside the panel | `space.4` |

The label and helper text share a single left-aligned column; the toggle sits
at the trailing edge. The row is one focusable unit: keyboard focus paints the
2-colour ring (§5) around the **entire row boundary** (radius `md` = 10 px),
not around the switch alone, so the ring encloses label + helper + toggle as
one target. Pointer interaction does not show the ring.

## 3. Default state

**On (visible) for every connected output.** A fresh install, a newly plugged
monitor, and a hot-plugged replacement all default to showing the top bar.
Persisted per-output by connector identity (EDID-derived), not by position or
index, so rearranging monitors or changing primary does not reset the user's
choice.

## 4. Single-monitor behaviour

When only one output is connected, the row is **hidden entirely** (not
disabled). Rationale:

- Hiding the top bar on the sole output removes access to the app menu,
  status menus, clock, session controls and Show Desktop with no secondary
  screen to fall back to. Keyboard shortcuts (Super+D, Super+A, etc.) remain
  but are not discoverable without the bar.
- A disabled-but-visible toggle would invite confusion ("why can't I change
  this?") with no safe recovery path.
- The moment a second output appears, the row materialises in the selected
  monitor's panel with its persisted value. Removing the last secondary output
  hides the row again and, if the remaining output had been set to hidden,
  **restores the bar immediately** without prompting. This is the only case
  where a persisted off-state is overridden; it is logged as a policy action.

## 5. Multi-monitor safety rule

**At least one connected output must show the top bar at all times.** When the
user toggles off the bar on the currently selected monitor:

1. If another connected output already has the bar visible, the toggle
   completes normally.
2. If the selected monitor is the *last* visible-bar output, the toggle is
   **refused**: the switch animates briefly toward off (80 ms `instant`) then
   springs back to on, and a transient `caption`-weight toast appears below
   the row for 2 s reading "Top bar must stay visible on at least one
   display." The toast uses `text_muted` and carries no icon; it does not
   steal focus.

This rule applies regardless of how many outputs are connected and is enforced
at the shell level, not just in Settings: external tools, scripts and
display-manager events cannot produce an all-hidden state. A hot-unplug that
would leave zero visible bars triggers the same immediate restore described in
§4.

Explicit allowance: hiding the bar on *every* output is **not permitted**.
There is no advanced override, no dconf escape hatch and no command-line flag
to bypass this constraint. The lightweight desktop's top bar is the only
permanent shell chrome (`look-and-feel.md` §0); removing it everywhere would
violate the shell contract.

## 6. Keyboard and accessibility

| Property | Value |
|---|---|
| Focusable element | Entire row (label + helper + toggle as one composite) |
| Tab order | After Night Light, before any future per-display rows |
| Activation keys | Space or Enter toggles; arrow keys do *not* cycle this row (it is a binary toggle, not a segmented control) |
| Focus ring | 2-colour ring per `focus-ring-and-rulings.md` §2: 1 px `focus_ring_outer` + 1 px `focus_ring_inner`, radius = row radius − 1 px (9 px for `md` row), inset flush. Appears only on keyboard navigation; never on pointer. |
| Screen-reader role | `switch` with `aria-checked` reflecting on/off |
| Accessible name | "Show top bar on [display name]" — e.g. "Show top bar on Dell U2723QE". The display name matches the thumbnail label in the arrangement view. |
| Accessible description | "Hide to give apps more vertical space on this display. Top bar must stay visible on at least one display." |
| Reduced motion | Toggle transition becomes instant (0 ms); toast still appears for 2 s |
| High contrast | Uses HC theme's single solid `focus_ring`; toggle track and knob retain HC-specific tokens |
| Reduce transparency | Toggle and row render on opaque pane surface; 2-colour ring uses `focus_ring_opaque_outer` / `focus_ring_opaque_inner` |

## 7. Persistence and sync

- Stored per-connector in the user's display configuration profile alongside
  scale, resolution, refresh and Night Light state.
- Changing the value in Settings takes effect within one compositor frame
  (≤ 16 ms at 60 Hz). No logout or re-login required.
- The setting is independent of workspace layout; switching workspaces does
  not alter per-output bar visibility.
- Mirroring/cloning: when two outputs are mirrored, they share one logical
  bar-visibility state. The row shows the mirrored pair as a single entry
  labelled with both display names joined by " / ".

## 8. What this control does NOT do

- Does not move the top bar to another edge (position remains top-only).
- Does not auto-hide on hover or focus loss (no intellihide; lightweight
  desktop excludes heavy motion per `look-and-feel.md` §0).
- Does not affect window title bars, popovers, or the notification overlay.
- Does not appear in the top bar's own status menus or right-click context
  menu; it is exclusively a Settings › Display control.

---

## 9. Implementation notes (BL2469)

- Stored in `desktop.json` as `bar_outputs`: `{ "<connector>": true|false }`, written next to `output_scales`, `output_refresh` and
  `output_vrr` and keyed the same way (by connector name); an output not listed shows its bar. Edits take effect at the compositor's
  next frame (it polls `desktop.json` once a second for live switches, and applies `bar_outputs` in the same pass).
- The compositor enforces section 5: `CompositorState::bar_enabled_on` keeps the bar on the primary when the setting would hide it
  everywhere, and a lone output always shows it. Settings refuses the last switch-off itself, with the toast.
- Not yet built: mirrored pairs as one entry (section 7), identity by EDID rather than connector, the accessible description
  (the accessibility tree has no description field yet).
