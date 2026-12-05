# Sankasi OS — Visual Spec Addendum (BL2572, BL2573, BL1712/BL2415)

Owner-approved visual contract addendum. All values are exact logical pixels at scale 1; the compositor multiplies by output scale. Colours are token references from `sankasi-themes.json`; never use literal hex in UI code. Dark theme (Obsidian Black) is the reference; light theme tokens are named parenthetically where they differ.

---

## 1. BL2572 — GPU Fallback Warning (Top Bar)

### 1.1 Placement

The warning is a **persistent bar item** inside the top bar's right cluster, not a popover or overlay. It sits immediately **left of the notification bell**, replacing the recording chip slot when active (`focus-ring-and-rulings.md` §3.1 establishes the recording chip as the leftmost transient status item; the GPU warning takes the same slot because it is also a transient status indicator, but unlike the recording chip it is *persistent* until the condition clears). When both the recording chip and GPU warning are active, the GPU warning takes priority and the recording chip is suppressed (GPU fallback is a higher-severity system state).

- **Hit target:** 28 × 28 px, matching all right-cluster items (`look-and-feel.md` §1.3).
- **Gap:** 4 px to adjacent status items (`look-and-feel.md` §1.3).
- **No popover on click.** The troubleshooting link is inline in the bar text (see §1.4); clicking elsewhere on the bar item does nothing.

### 1.2 Icon

A flat vector glyph: **triangle-outline with exclamation mark** (⚠ U+26A0 rendered as a path, not a font glyph). Geometry:

- Equilateral triangle outline, 16 × 14 px, stroke 1.5 px, round joins.
- Exclamation mark centred: vertical bar 2 × 6 px, dot 2 × 2 px, gap 1 px.
- Fill: none (outline only). Stroke colour: `danger` token.
- No shadow, no glow, no gradient. Flat vector per owner rule (no gloss/glare).

This maps to the existing system glyph name `icon.warning.triangle` if the icon inventory uses that convention; otherwise render from the path spec above.

### 1.3 Text and Colour Tokens

| Element | Token | Role | Source |
|---|---|---|---|
| Warning text | `text_primary` | `body` 13 px / 18 px line-height, weight 400 | `look-and-feel.md` §5 |
| Em dash | literal U+2014 with spaces | inline separator | `look-and-feel.md` §1.2 |
| Troubleshooting link | `text_link_on_glass` | `body` 13 px, underline on hover only | `depth-text-glass-rev1.md` §3.2 |
| Icon stroke | `danger` | fixed identity colour | `look-and-feel.md` §2.4 (destructive actions) |
| Bar background | `title_bar` + `material.chrome` | blur 14 px, tint α 0.72 dark / 0.78 light, sat 1.0, noise α 0.012 luminance-only | `look-and-feel.md` §1, `depth-text-glass-rev1.md` §2.1 |

**String:** `Graphics acceleration unavailable — performance reduced · Troubleshoot`

The em dash separates the condition from the consequence. The middle dot (· U+00B7) separates the statement from the link. Total string must fit within 480 px max width (`look-and-feel.md` §1.2 centre-title constraint reused here for bar-item text budget); truncates with ellipsis after "reduced…" if space is insufficient, preserving the icon.

### 1.4 Link Style

- **Token:** `text_link_on_glass` (`depth-text-glass-rev1.md` §3.2). This is glass-specific link text, distinct from `text_action` (opaque panes) and `accent` (filled buttons).
- **Hover:** `text_link_hover` token; 1 px underline appears on hover only (`depth-text-glass-rev1.md` §3.3 pattern).
- **Focus:** 2-colour ring per `focus-ring-and-rulings.md` §2.2 — outer `focus_ring_outer`, inner `focus_ring_inner`, radius = element radius − 1 px (min 2 px). Keyboard-only; never on pointer.
- **Activation:** Opens troubleshooting docs in the default browser. No confirmation dialog.

### 1.5 Dismiss Behaviour

**Not user-dismissible.** The warning persists as long as the compositor is in software-rendering mode. It clears automatically when:
1. GPU acceleration is restored (driver reload, hardware change), OR
2. The session ends.

There is no close button, no swipe-to-dismiss, no timeout. This matches the row description ("persistent top-bar warning") and the severity of degraded rendering.

### 1.6 Accessibility

| Property | Value |
|---|---|
| Role | `status` (ARIA live region, polite) |
| Accessible name | "Graphics acceleration unavailable, performance reduced" |
| Link accessible name | "Troubleshoot graphics acceleration" |
| Focus order | Enters tab sequence with other right-cluster items; position is stable (left of bell) |
| Screen reader announcement | Announced once on appearance; not re-announced on focus |
| Reduced motion | No animation on appearance; bar item paints instantly |
| High contrast | Uses HC `danger` and HC `focus_ring` tokens; 2-colour ring bypassed per `focus-ring-and-rulings.md` §2.4 |

### 1.7 Glass Degradation

When this warning is active, the compositor has already switched to CPU path (`rows.txt` line 3). All glass effects degrade gracefully per the row: blur → solid tint, animations disabled. The warning bar item itself still uses `material.chrome` parameters (§1.3 table) because the top bar remains composited even in software mode; only backdrop blur quality degrades.

---

## 2. BL2573 — Display Arrangement Toast (Hotplug)

### 2.1 Reconciliation with Settings Banner

Two distinct confirmation UIs exist for display changes. They serve different triggers and are **mutually exclusive**:

| UI | Trigger | Location | Duration | Spec source |
|---|---|---|---|---|
| **Arrangement toast** (this spec) | External display hot-plug (new output detected via EDID) | Centred overlay, e2 elevation | 15 s auto-revert | BL2573, below |
| **Settings banner** | User-initiated scale/resolution change in Settings > Display | Top of Settings pane, inline | 15 s auto-revert | `scaling-and-splash.md` §1, line 54 |

**Rule:** If a hot-plug occurs while Settings > Display is open, the **arrangement toast** appears (it addresses the new physical layout). The Settings banner appears only for user-initiated changes within the Display pane. They never co-occur for the same event.

### 2.2 Container

| Property | Value | Source |
|---|---|---|
| Size | 400 × 200 px logical | `rows.txt` line 4 |
| Radius | `lg` (14 px) | `look-and-feel.md` §7 |
| Elevation | e2 (`surface.popover`) | `look-and-feel.md` §8 |
| Material | `material.popover`: blur 18 px, sat 0.95, tint α 0.68 dark / 0.74 light, noise α 0.014 luminance-only | `depth-text-glass-rev1.md` §2.1 |
| Border | 1 px `border` token at 40% opacity | `look-and-feel.md` §1 (bottom-edge pattern reused) |
| Perimeter ring | `material.popover` edge α 0.12 dark / 0.16 light, catch-light 0.035 dark / 0.05 light | `look-and-feel.md` §2 |
| Position | Centred horizontally, 80 px from top of screen (below top bar + clearance) | Derived from `look-and-feel.md` §2 popover gutter (8 px) + top bar height (28 px) + visual clearance |
| Entry animation | translateY −4 → 0, opacity 0 → 1, 140 ms standard ease | `look-and-feel.md` §2 |
| Exit animation | Reverse at 80 ms instant | `look-and-feel.md` §2 |

### 2.3 Layout Drawing (Display Diagram)

The top 120 px of the toast is a schematic diagram showing two displays. Bottom 80 px contains buttons and countdown.

**Diagram area (400 × 120 px, padded 16 px):**

| Element | Size | Position | Style | Label |
|---|---|---|---|---|
| Primary display | 120 × 72 px rect | Left, vertically centred in diagram area | 1.5 px `text_secondary` stroke, fill `surface` at 20% opacity, radius `xs` (4 px) | "1" centred, `headline` 13 px `text_primary` |
| Secondary display | 100 × 60 px rect | Right of primary, 12 px gap, bottom-aligned to primary | Same stroke/fill/radius as primary | "2" centred, `headline` 13 px `text_primary` |
| Connection line | 1 px dashed `border` | Horizontal, connecting right edge of "1" to left edge of "2", vertically centred on shared bottom edge | Dashed 4-2 pattern | None |
| Scale badge | `caption` 12 px `text_muted` | Below each display rect, centred, 4 px gap | Shows native resolution e.g. "1920×1080" | Derived from EDID |

Display sizes are proportional to native resolution aspect ratios, capped to fit the 368 × 88 px usable diagram area (400 − 2×16 padding, 120 − 2×16 vertical padding). The primary is always larger or equal. Both rects use the same visual treatment; the "1"/"2" labels distinguish role, not size hierarchy.

### 2.4 Buttons

Bottom 80 px area, padded 16 px horizontal, 12 px vertical from bottom edge. Two buttons, right-aligned, 8 px gap between them (`space.2`).

| Button | Type | Size | Token | Label | Accessible name |
|---|---|---|---|---|---|
| Keep Changes | Primary (filled) | Height 36 px, min-width 100 px, padding 0 16 px | `accent` fill, `accent_fg` label, radius `md` (10 px) | "Keep Changes" | "Keep display arrangement" |
| Revert | Secondary (ghost) | Height 36 px, min-width 80 px, padding 0 16 px | `border` stroke 1 px, `text_action` label, radius `md` (10 px) | "Revert" | "Revert to single display" |

Button states per `look-and-feel.md` §4:
- **Primary hover:** `accent_hover` fill.
- **Primary pressed:** `accent_press` fill.
- **Secondary hover:** `hover` fill behind ghost.
- **Secondary pressed:** `selected` fill.
- **Focus:** 2-colour ring (`focus-ring-and-rulings.md` §2.2), outer `focus_ring_outer`, inner `focus_ring_inner`.

### 2.5 Countdown Display

A **tabular-nums caption** showing remaining seconds, positioned left-aligned in the button row, vertically centred with buttons.

| Property | Value | Source |
|---|---|---|
| Text | "Reverting in {N}s…" where N counts down from 15 | `rows.txt` line 4 |
| Role | `caption` 12 px / 16 px line-height | `look-and-feel.md` §5 |
| Colour | `text_muted` | `look-and-feel.md` §5 (metadata/hints) |
| Numerals | Tabular lining figures (`font-variant-numeric: tabular-nums`) | `look-and-feel.md` §0 |
| Update interval | 1 s tick | Derived from 15 s total |
| Timer reset | Any pointer interaction with Keep or Revert button resets to 15 s | Matches `scaling-and-splash.md` §1 line 54 pattern |

When N reaches 0, the toast exits (reverse animation, 80 ms) and the display reverts to single-output atomically.

### 2.6 Keyboard Order and Accessibility

| Tab order | Element | Key action |
|---|---|---|
| 1 | Keep Changes button | Enter/Space confirms arrangement; resets timer on focus |
| 2 | Revert button | Enter/Space reverts immediately |

- **Escape key:** Reverts immediately (same as Revert button). Closes toast.
- **Role:** `alertdialog` (ARIA). Modal focus trap while visible.
- **Accessible description:** "New display detected. Confirm arrangement or revert in 15 seconds."
- **Live region:** Countdown updates announced at 5 s and 1 s thresholds only (not every second, to avoid verbosity).
- **Reduced motion:** No entry/exit animation; toast appears/disappears instantly.
- **High contrast:** Uses HC button tokens; 2-colour ring bypassed per `focus-ring-and-rulings.md` §2.4.

---

## 3. BL1712 / BL2415 — Files Sidebar Collapsed Storage Indicator

### 3.1 Conflict Resolution

- **BL1712** (`rows.txt` line 1): At window width < 1000 px, the 232 px sidebar auto-collapses to a **56 px icon-only strip**. Nothing may paint outside 56 px.
- **BL2415** (`rows.txt` line 2): When sidebar width < 180 px, replace the miniature progress bar with a text-only summary "37 GB used · 120 GB free" using `caption` role, stacked vertically at `space.2` (8 px) gap.

**Conflict:** BL2415's text summary ("37 GB used · 120 GB free" at `caption` 12 px) requires ~140–160 px horizontal space, which exceeds the 56 px collapsed strip. The text summary is valid for the **intermediate** collapsed state (56 < width < 180 px) but **must not render** at the fully-collapsed 56 px icon strip.

### 3.2 Three-State Storage Indicator

| Sidebar width | Storage indicator | Spec source |
|---|---|---|
| ≥ 180 px (expanded) | Full progress bar + "37 GB used · 120 GB free" caption below | BL2415 original |
| 56 < width < 180 px (intermediate collapse) | Text-only summary "37 GB used · 120 GB free", `caption` 12 px `text_secondary`, stacked vertically at `space.2` (8 px) gap, no bar | BL2415 as amended |
| ≤ 56 px (icon-only strip) | **Ring indicator only**, no text, no bar | This spec, below |

### 3.3 Collapsed Strip Storage Ring (≤ 56 px)

The storage indicator renders as a **circular progress ring** centred in the 56 px strip, positioned at the bottom of the nav icon column (where the storage line normally sits in expanded mode).

| Property | Value | Source |
|---|---|---|
| Ring outer diameter | 28 px | Fits within 56 px strip with 14 px padding each side (`space.3` = 12 px minimum clearance + 2 px visual buffer) |
| Ring stroke width | 3 px | Legible at small size; matches switch thumb proportions (`look-and-feel.md` §Controls: 18 px knob in 22 px track ≈ 3 px visual weight) |
| Track colour | `border` token | Neutral background arc |
| Fill colour | `accent` token | Progress arc, clockwise from 12 o'clock |
| Background | Transparent (no fill behind ring) | Preserves icon-strip cleanliness |
| Centre content | Empty (no percentage, no icon) | Text would be illegible at this size |
| Tooltip | Appears on hover/focus after 400 ms delay (`focus-ring-and-rulings.md` §3.2 launcher tooltip pattern): "{used} GB used · {free} GB free" in `caption` 12 px `text_primary` on `material.popover` background, radius `sm` (6 px), elevation e2 | Matches launcher tooltip convention |
| Accessible name | "Storage: {used} GB used, {free} GB free" | Always available to screen readers regardless of visual state |
| Focus ring | 2-colour ring around the 28 px ring container: outer `focus_ring_outer`, inner `focus_ring_inner`, radius = 14 − 1 = 13 px | `focus-ring-and-rulings.md` §2.2 |

### 3.4 Why a Ring, Not a Bar

A horizontal progress bar at 56 px width minus padding leaves ~28 px of usable track — too short to convey meaningful proportion and visually inconsistent with the vertical icon column. A ring:
- Occupies the same vertical footprint as a nav icon (28 px hit target zone).
- Conveys proportion through arc length without requiring text.
- Is rotationally symmetric, avoiding directional conflict with the vertical icon flow.
- Matches the circular geometry already present in the top bar (user avatar, battery, active-app dot).

### 3.5 Transition Between States

When the sidebar crosses the 56 px or 180 px threshold during resize:
- Storage indicator cross-fades between representations over `motion.duration.fast` (140 ms, standard ease) per `look-and-feel.md` §9.
- No layout shift: the ring occupies the same vertical slot as the bar/text summary.
- Tooltip is dismissed on state change.

---

## 4. Builder Checklist

| Backlog | Item | Spec section | Acceptance criterion |
|---|---|---|---|
| BL2572 | GPU warning bar item in right cluster, left of bell | §1.1 | 28 × 28 hit target, 4 px gap, no popover |
| BL2572 | Triangle-warning icon, 16 × 14 px, 1.5 px stroke, `danger` | §1.2 | Flat vector, no glow |
| BL2572 | Text uses `text_primary` body, link uses `text_link_on_glass` | §1.3 | Token audit passes |
| BL2572 | Link hover shows underline + `text_link_hover` | §1.4 | Visual verification |
| BL2572 | Not dismissible; clears only on GPU restore or session end | §1.5 | No close affordance |
| BL2572 | ARIA `status` role, accessible names per §1.6 | §1.6 | Screen reader test passes |
| BL2573 | Toast 400 × 200 px, `lg` radius, e2, `material.popover` | §2.2 | Exact dimensions and material |
| BL2573 | Display diagram: two rects, proportional, "1"/"2" labels, resolution captions | §2.3 | Visual match to spec |
| BL2573 | Keep (primary filled) + Revert (secondary ghost) buttons, right-aligned | §2.4 | Token and sizing match |
| BL2573 | Countdown `caption` tabular-nums, left-aligned, resets on interaction | §2.5 | Timer behaviour verified |
| BL2573 | Mutually exclusive with Settings banner; toast wins on hotplug | §2.1 | Integration test |
| BL2573 | Keyboard: Keep → Revert tab order, Escape reverts, focus trap | §2.6 | Keyboard navigation test |
| BL1712/BL2415 | ≤ 56 px sidebar: ring only, 28 px diameter, 3 px stroke | §3.3 | Nothing paints outside 56 px |
| BL1712/BL2415 | Ring tooltip on hover/focus after 400 ms | §3.3 | Tooltip shows text summary |
| BL1712/BL2415 | 56–180 px: text-only summary, no bar | §3.2 | Intermediate state verified |
| BL1712/BL2415 | Cross-fade transition at thresholds, 140 ms | §3.5 | No layout shift |

---

## Appendix A — Token References (No New Tokens Required)

All tokens used in this spec already exist in `sankasi-themes.json` or are defined in the cited spec sections. No new tokens are introduced. Specifically:

- `danger`, `text_primary`, `text_secondary`, `text_muted`, `text_link_on_glass`, `text_link_hover`, `text_action`, `accent`, `accent_fg`, `accent_hover`, `accent_press`, `border`, `hover`, `selected`, `surface`, `title_bar`, `focus_ring_outer`, `focus_ring_inner` — all pre-existing.
- `material.chrome`, `material.popover` — pre-existing glass materials with revised parameters in `depth-text-glass-rev1.md` §2.1.
- Typography roles (`body`, `headline`, `caption`) and spacing tokens (`space.2`, `space.3`) — pre-existing in `look-and-feel.md` §5, §6.