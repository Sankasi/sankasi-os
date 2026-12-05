# Sankasi OS — Keyboard Window Menu Spec (Alt+Space)

Owner-approved visual specification for the keyboard-driven window menu.
All values are exact. Materials and tokens are drawn exclusively from
`depth-text-glass-rev1.md` and `focus-ring-and-rulings.md`; no new
materials are introduced.

---

## 1. Surface & Material

| Property | Value | Source |
|---|---|---|
| Material token | `material.popover` | depth-text-glass-rev1 §2.1 |
| Blur | 18 px | depth-text-glass-rev1 §2.1 |
| Saturation | 0.95 | depth-text-glass-rev1 §2.1 |
| Tint α (dark) | 0.68 | depth-text-glass-rev1 §2.1 |
| Noise α (dark) | 0.014 luminance-only | depth-text-glass-rev1 §1.1 |
| Edge definition | 1 px inset stroke, α = 0.10 (dark) | depth-text-glass-rev1 §3 / §4.2 |
| Shadow | Elevation e3: contact y=1 blur=2 α=0.20; ambient y=12 blur=28 α=0.28 | depth-text-glass §1.1 (popover default) |
| Corner radius | 10 px (`md`) | look-and-feel §3 radius roles |
| Menu width | 220 px | Fixed; accommodates longest label + shortcut hint |
| Vertical padding | 6 px top and bottom (inside radius) | Consistent with launcher/switcher popover padding |
| Anchor | Left edge of focused window's title bar, 4 px below title-bar bottom edge | Aligns to window chrome left inset |
| Min distance to screen edge | 8 px | Reposition if anchor would clip |

---

## 2. Row Geometry

| Property | Value | Notes |
|---|---|---|
| Row height | 32 px | Touch-friendly minimum; matches launcher row cadence |
| Row horizontal padding | 12 px left, 12 px right | Interior to menu edge |
| Row vertical spacing | 0 px | Rows are contiguous; separators provide grouping |
| Label text role | `body` | 13 px / 18 px line-height, `text_primary` |
| Shortcut hint text role | `caption` | 12 px / 16 px line-height, `text_secondary`, right-aligned |
| Label-to-hint gap | Auto (flex); minimum 16 px | Hint never crowds label |
| Icon slot | None | This menu is text-only per Fluid keyboard-first convention |
| Submenu arrow | 8 × 8 px chevron-right, `text_secondary`, right-aligned at 12 px from right edge | Vertically centred in row |
| Toggle check | 12 × 12 px checkmark glyph, `accent` fill, left-aligned at 12 px from left edge (replaces icon slot when active) | Absent when unchecked; row text shifts right 20 px only when checked state exists for that item |
| Disabled label | `text_disabled` (#7A7F88 dark / #9DA2AB light), opacity 1.0 (not alpha-faded) | Token-based, not a transparency trick |
| Disabled shortcut hint | Same `text_disabled` token | Consistent with label |

---

## 3. Selection & Focus

The menu is keyboard-navigated only. Pointer interaction is supported but
does not show a hover highlight — selection follows keyboard focus
exclusively, matching the Fluid keyboard-first paradigm.

| State | Treatment | Source |
|---|---|---|
| Selected row (keyboard focus) | 2-colour focus ring inset into the row rectangle: outer 1 px `focus_ring_outer` (#FFFFFF dark), inner 1 px `focus_ring_inner` (#0A1828 dark). Ring radius = row radius − 1 px = 4 px. No background fill change. | focus-ring-and-rulings §2.1–§2.2 |
| Selected row with submenu open | Same ring as above; submenu appears to the right | Consistent |
| Unselected row | No ring, no fill | — |
| Disabled row | Not selectable; ring skips over it during arrow-key navigation | WCAG 2.2 SC 2.1.1 |

**Why no selection fill:** The 2-colour ring already exceeds 3:1 contrast
against both the glass surface and adjacent text (§2.3 of focus-ring spec).
Adding a tinted fill would introduce a second emphasis signal that competes
with the ring and violates the "no gloss, no glare" owner rule. The ring
alone provides unambiguous selection at all backdrop luminances.

---

## 4. Separator

| Property | Value |
|---|---|
| Height | 1 px |
| Colour | `border_subtle` (#2E3239 dark / #DDE0E5 light) |
| Margin | 8 px left, 8 px right (inset from menu edges) |
| Vertical spacing | 4 px above and below separator (total 9 px gap between row groups) |
| Placement | Between Resize and Move to workspace; between Always on top and Close |

---

## 5. Menu Items (top to bottom)

| # | Label | Shortcut hint | Behaviour | Notes |
|---|---|---|---|---|
| 1 | Minimise | — | Minimises focused window | Always enabled |
| 2 | Maximise / Restore | — | Toggles maximised state | Label swaps dynamically; disabled if window is non-resizable AND already maximised |
| 3 | Move | — | Enters Move mode (§7) | Always enabled |
| 4 | Resize | — | Enters Resize mode (§7) | Disabled if window has fixed size constraints |
| — | *separator* | | | |
| 5 | Move to workspace | ▸ | Opens submenu to the right | Submenu lists all workspaces; current workspace marked with `accent` dot (6 px) left of label |
| 6 | Always on top | ✓ / (blank) | Toggles sticky-above | Check glyph present when active; absent when inactive |
| — | *separator* | | | |
| 7 | Close | — | Closes focused window | Always enabled; uses `text_destructive` (#D94F4F dark / #C43B3B light) for label |

### 5.1 Submenu: Move to workspace

| Property | Value |
|---|---|
| Width | 180 px |
| Offset | 4 px to the right of parent menu right edge; top-aligned to parent row |
| Material | Same `material.popover` as parent |
| Row format | Workspace name (`body`, `text_primary`); active workspace gets 6 px `accent` dot left of label |
| Selection | Same 2-colour focus ring as parent |
| Dismiss | Escape closes submenu and returns focus to parent row; Enter selects workspace |

---

## 6. Text Roles Summary

| Role | Size / LH | Token (dark) | Token (light) | Usage |
|---|---|---|---|---|
| `body` | 13 px / 18 px | `text_primary` #F1F3F4 | `text_primary` #1A1D23 | Menu labels, submenu labels |
| `caption` | 12 px / 16 px | `text_secondary` #A8ADB5 | `text_secondary` #5F6672 | Shortcut hints |
| — | 13 px / 18 px | `text_disabled` #7A7F88 | `text_disabled` #9DA2AB | Disabled labels and hints |
| — | 13 px / 18 px | `text_destructive` #D94F4F | `text_destructive` #C43B3B | Close label |
| — | — | `accent` #3569BD | `accent` #3569BD | Toggle check, active-workspace dot |

---

## 7. Move / Resize Mode Indicator

When the user activates Move or Resize (Enter on the menu item), the menu
dismisses and the window enters an interactive keyboard mode. Arrow keys
adjust position or size; Enter confirms; Escape cancels. This mode requires
a persistent visible indicator so the user knows the window is in a
transient state.

### 7.1 Window outline

| Property | Value |
|---|---|
| Stroke | 2 px solid `accent` (#3569BD) |
| Radius | Matches window corner radius (typically 12 px for app windows) |
| Position | Inset 0 px (painted on the outer edge of the window frame) |
| Opacity | 1.0 (solid, not pulsing) |
| Duration | Present for entire mode duration; removed on confirm or cancel |
| Shadow | None (the outline itself is the indicator; no additional elevation) |

### 7.2 Hint pill

A small floating label near the window provides mode name and key hints.

| Property | Value |
|---|---|
| Material | `material.hud` (OSD treatment) |
| Blur | 24 px |
| Tint α (dark) | 0.78 |
| Noise α (dark) | 0.010 luminance-only |
| Corner radius | 8 px (`sm`) |
| Padding | 8 px horizontal, 6 px vertical |
| Text | Move mode: **"Move · ↑↓←→ · Enter ↵ Esc ✕"**; Resize mode: **"Resize · ↑↓←→ · Enter ↵ Esc ✕"** |
| Text role | `caption` 12 px / 16 px, `text_primary` |
| Position | Centred horizontally on the window; 16 px above the window's bottom edge (inside the accent outline) |
| Z-order | Above the window but below other windows and shell overlays |
| Entry animation | Fade-in 120 ms standard ease |
| Exit animation | Fade-out 100 ms standard ease |

### 7.3 Why HUD material for the pill

The hint pill must be legible against arbitrary window content and wallpaper.
`material.hud` has the highest tint alpha (0.78 dark) and is designed for
transient operational feedback (volume OSD, brightness). Using popover
material would risk insufficient contrast against bright window content.
The pill is temporary and dismisses with the mode, so the heavier tint is
appropriate.

---

## 8. Animation

| Transition | Duration | Easing | Notes |
|---|---|---|---|
| Menu open | 140 ms | Standard ease (cubic-bezier 0.2, 0, 0, 1) | Scale Y 0.96 → 1.0 from top-left origin; opacity 0 → 1 |
| Menu close | 100 ms | Standard ease | Reverse of open |
| Submenu open | 120 ms | Standard ease | Scale X 0.96 → 1.0 from left edge; opacity 0 → 1 |
| Selection ring | Instant | — | Per focus-ring-and-rulings §2.2 |
| Mode outline | Instant | — | Appears with mode entry |
| Hint pill fade-in | 120 ms | Standard ease | — |
| Hint pill fade-out | 100 ms | Standard ease | — |

---

## 9. Accessibility

- **Keyboard-only operation:** All items reachable via ↑↓ arrows; Enter activates; Escape dismisses. Tab does not enter this menu (it is a transient popup, not a dialog).
- **Screen reader:** Menu announced as "Window actions, menu, 8 items" (the count follows the item list). Each item announces label, state (disabled/toggle/on), and shortcut if present. Submenu announced as "Move to workspace, submenu". Mode entry announced as "Move mode active, use arrow keys to reposition, Enter to confirm, Escape to cancel".
- **Reduced motion:** All animations disabled; menu and pill appear instantly.
- **Reduced transparency:** Glass resolves to opaque `surface` token; focus ring uses `focus_ring_opaque_outer` / `focus_ring_opaque_inner`.
- **High contrast:** Single solid `focus_ring` token replaces 2-colour ring; all text tokens map to HC equivalents.

---

## 10. Builder Checklist

| Area | Item | Spec § | Acceptance |
|---|---|---|---|
| compositor/popover | Menu uses `material.popover` exactly | §1 | Blur 18, sat 0.95, tint 0.68, noise 0.014 lum-only |
| shell/winmenu | Menu width 220 px, row height 32 px, radius 10 px | §1–§2 | Pixel-exact |
| shell/winmenu | Anchor 4 px below title bar left edge | §1 | Repositions if < 8 px from screen edge |
| shell/winmenu | 2-colour focus ring on selected row | §3 | Outer #FFF + inner #0A1828; no fill |
| shell/winmenu | Separator 1 px `border_subtle`, 8 px inset, 4 px margin | §4 | Two separators present |
| shell/winmenu | Close uses `text_destructive` | §5 | Not `text_primary` |
| shell/winmenu | Submenu offset 4 px right, top-aligned | §5.1 | Active workspace has `accent` dot |
| shell/winmenu | Always on top shows `accent` check when active | §5 | 12 × 12 glyph |
| shell/winmenu | Disabled items use `text_disabled`, not alpha fade | §2 | Token-based |
| compositor/mode | Accent outline 2 px on window in Move/Resize mode | §7.1 | Solid, no pulse |
| compositor/mode | HUD hint pill with correct text and position | §7.2 | `material.hud`, caption text, centred 16 px above bottom |
| shell/winmenu | Animations match §8 durations | §8 | Reduced-motion bypasses all |
| a11y | Screen reader announcements per §9 | §9 | Verified with Orca/VoiceOver |
| a11y | High-contrast single ring fallback | §9 | HC themes tested |

## Coordinator notes

### Move to Display (BL2747, 29 Nov)

The multi-monitor row BL2747 adds an eighth item, **Move to Display** (submenu arrow, listing the connected outputs), between Move to workspace and Always on top, in the same group as Move to workspace (no new separator). Section 5's table is the 7-item base list; this note is the amendment. The menu is therefore 6 + 8 x 32 + 2 x 9 + 6 = 286 px tall, and the announcement reads "8 items". Tests measure the geometry from the item list (`Item::ALL.len()` x `ROW_H` plus padding and separators) and look rows up by item, so the next added item does not break them. The row is disabled (skipped by the arrow keys) while only one output is connected.
