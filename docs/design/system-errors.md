# Sankasi OS — System Error Surfaces Visual Spec

Owner-approved visual contract for BL2552, BL2568, BL2570, BL2571. All values are
**logical px at 1×**; the compositor scales uniformly. Colours are theme token names
from `sankasi-themes.json` (Obsidian Black dark). Code must match these values exactly.
Every value cites its source section.

---

## 1. BL2568 — Disk-full top-bar banner

### 1.1 Container

| Property | Value | Source |
|---|---|---|
| Height | 32 px | rows.txt BL2568 |
| Width | Full viewport width of each output | look-and-feel §1 (top bar is full-width) |
| Background | `danger` token, solid fill | rows.txt BL2568 ("danger background") |
| Material override | None — this surface is opaque, not glass. No blur, no tint, no noise. The danger fill replaces the chrome material entirely. | depth-text-glass §4.4 (reduce-transparency makes materials solid); here the surface is *always* solid because it is a critical-status banner |
| Z-order | Above the top bar's chrome layer but below popovers. On multi-monitor setups the banner renders on **every** connected output independently. | shell-micro-visuals §2.5 stacking table (notifications at base+1; this banner occupies the same layer as notifications since it is a persistent status surface) |
| Position | Flush below the top bar's 28 px chrome. The banner does not replace or push down the top bar; it sits in a dedicated layer beneath it. | look-and-feel §1 (bar height 28 px) |
| Bottom edge | 1 px hairline using `border` token at 40 % opacity, matching the top bar's own bottom-edge treatment | look-and-feel §1 |

### 1.2 Layout (left → right)

| Element | Size / spacing | Typography / colour | Notes |
|---|---|---|---|
| Warning icon | 16 × 16 px, 12 px left padding from screen edge | `text_primary` (white on danger), `currentColor` | Triangle-exclamation glyph, flat symbolic style per shell-micro-visuals §5 |
| Headline text | Auto-width, 8 px gap from icon | `headline` role (13 px / 20 px line-height, weight 600), `text_primary` | Copy: "Disk full — {free} free on /. Some apps may not work." Per rows.txt BL2568. Uses headline role for readability per rows.txt. Tabular-nums for the `{free}` value per look-and-feel §5 (`figure` role for amounts, but inline within headline so uses headline weight with `font-variant-numeric: tabular-nums`) |
| Spacer | Flex-grow | — | Pushes button to right cluster |
| "Open Storage Settings" button | Height 24 px, horizontal padding 12 px, radius `sm` = 6 px | Fill: `surface.elevated` (opaque white-on-danger affordance). Label: `headline` 13/20 weight 600, `accent` token | Button sits 8 px from right screen edge. Hover: `hover` token fill. Pressed: `selected` token fill. Keyboard focus: 2-colour ring per focus-ring §2.2 (outer `focus_ring_outer`, inner `focus_ring_inner`, radius element − 1 px = 5 px) |

Vertical centring: all elements vertically centred within the 32 px height. Icon and text share a baseline-aligned row; the button is vertically centred independently.

### 1.3 Motion

| Transition | Duration | Easing | Property | Source |
|---|---|---|---|---|
| Appear | 140 ms (`fast`) | standard cubic-bezier(0.2, 0.8, 0.2, 1) | translateY −8 → 0 + opacity 0 → 1 | look-and-feel §9 (fast = 140 ms, standard ease); matches popover open pattern |
| Dismiss | 80 ms (`instant`) | standard | opacity 1 → 0 only | look-and-feel §9 (instant = 80 ms); matches OSD exit pattern (shell-micro-visuals §2.1) to avoid visual noise on auto-clear |
| Reduced motion | 0 ms | — | Instant placement/removal | look-and-feel §9 |

Trigger: banner appears when free space drops below 1 MiB; dismisses automatically when free space exceeds 1 GB. No manual dismiss affordance.

### 1.4 Multi-monitor and full-screen behaviour

- **Multi-monitor:** The banner renders independently on every connected output. Each instance spans the full width of its own output. The condition is global (root partition free space), so all outputs show or hide simultaneously.
- **Full-screen apps:** The banner renders above full-screen application content. It does not cause the app to resize or reflow. The app's content area remains unchanged; the banner overlays the top 32 px of the app's rendered frame. This matches the top bar's own behaviour over full-screen content (look-and-feel §1).

---

## 2. BL2570 — Missing-app dialog

### 2.1 Container

| Property | Value | Source |
|---|---|---|
| Size | 400 × 200 px | rows.txt BL2570 |
| Radius | `xl` = 20 px, squircle smoothing 0.6 | look-and-feel §7 (dialog radius role) |
| Material | `material.popover`: blur 18 px, saturation 0.95, tint α 0.68 dark, luminance-only noise α 0.014 | depth-text-glass-rev1 §2.1 (popover parameters) |
| Elevation | e4: contact y=1 blur=3 α=0.18, ambient y=18 blur=48 α=0.30 (Settings-dark override applies to all dialogs) | depth-text-glass-rev1 §4.1 |
| Border | 1 px `border` stroke | look-and-feel §2 |
| Edge definition | Perimeter ring α 0.12 dark (inner catch-light 0.035) | look-and-feel §2 |
| Position | Centred on the primary output (the output with keyboard focus) | look-and-feel §2 (popover clamping); dialog centres rather than anchoring |
| Focus stealing | Dialog does **not** steal focus from other windows if launched in background. It renders at e4 elevation but the previously-focused window retains keyboard focus. The dialog receives focus only if the user clicks it or if the launch was foreground-initiated. | rows.txt BL2570 |

### 2.2 Internal layout (vertical stack, centred)

All content is horizontally centred within the 400 px width. Vertical spacing measured from top inner edge (after 20 px radius inset):

| Element | Vertical position | Size | Typography / colour | Spacing to next |
|---|---|---|---|---|
| App-icon placeholder | y = 24 px | 48 × 48 px | Flat vector art: rounded rectangle (radius `md` = 10 px) with a diagonal slash through it, rendered in `text_muted`. See §2.3 for SVG path. | 12 px (`space.3`) |
| Title "App Not Found" | y = 84 px | Auto-width | `title3` (18 px / 24 px, weight 650), `text_primary` | 8 px (`space.2`) |
| Body "'AppName' is not installed or has been removed." | y = 116 px | Max-width 340 px, wraps | `body` (13 px / 18 px, weight 400), `text_secondary`. AppName in single quotes. | 16 px (`space.4`) |
| Button row | y = 156 px (bottom-aligned: buttons sit 24 px above bottom inner edge) | Two buttons, 8 px gap between | See §2.4 | — |

Total vertical usage: 24 (top pad) + 48 (icon) + 12 + 24 (title line) + 8 + 18 (body line, single-line at typical app names) + 16 + 32 (button height including internal padding) + 24 (bottom pad) ≈ 206 px. The 200 px container accommodates this with body text wrapping to two lines at longer app names; the button row stays fixed at 24 px from bottom.

Horizontal padding: 20 px (`space.5`) left and right, giving a 360 px content column.

### 2.3 App-icon placeholder art

A simple flat vector in `text_muted`:

- Outer shape: 48 × 48 rounded rectangle, radius `md` = 10 px, 1.5 px stroke, no fill.
- Inner glyph: simplified app-window outline (12 × 10 rect centred at 24,24, rx 2, 1.5 px stroke).
- Diagonal slash: line from (12,36) to (36,12), 1.5 px stroke, round caps.
- Colour: `text_muted` for all strokes.

This reads as "generic missing application" without resembling any specific app. Flat, symbolic, no gradients — consistent with shell-micro-visuals §5 glyph style.

### 2.4 Button treatments

| Button | Role | Fill | Border | Label | Hover | Pressed | Focus ring |
|---|---|---|---|---|---|---|---|
| "Find in Software" | Accent (primary) | `accent` token | None | `headline` 13/20 weight 600, `accent_fg` (white) | `accent_hover` fill | `accent_press` fill | 2-colour ring per focus-ring §2.2, outer `focus_ring_outer`, inner `focus_ring_inner`, radius 5 px (element `sm`=6 minus 1) |
| "Dismiss" | Ghost | Transparent | 1 px `border` token | `headline` 13/20 weight 600, `text_action` (#5A9FD4 dark) | `hover` token fill behind label | `selected` token fill | Same 2-colour ring |

Button size: height 32 px (look-and-feel §6 `row` = 28 px is minimum; 32 px provides comfortable touch target and matches `space.8`/2). Horizontal padding 16 px (`space.4`). Radius `sm` = 6 px. Min-width 100 px; buttons grow to fit label.

Both buttons use `text_action` or `accent_fg` for labels — never raw `accent` for small text, per depth-text-glass-rev1 §3.3.

### 2.5 Entry motion

| Property | Value | Source |
|---|---|---|
| Duration | 360 ms (`slow`) | look-and-feel §9 (dialog enter = slow) |
| Easing | standard cubic-bezier(0.2, 0.8, 0.2, 1) | look-and-feel §9 |
| Transform | Scale 0.96 → 1.0 + opacity 0 → 1 | look-and-feel §9 (window/dialog open pattern) |
| Anchor | Centre of dialog | Consistent with switcher card entry (focus-ring §3.3) |
| Reduced motion | Instant placement at final state, no scale | look-and-feel §9 |

Exit motion (on Dismiss click or successful Find navigation): reverse at `instant` (80 ms), opacity only.

---

## 3. BL2571 — Failed-update notification item

### 3.1 Container

This is a **persistent notification-centre item**, not a transient toast. It lives inside the notification centre panel (e3 overlay per look-and-feel §1.3).

| Property | Value | Source |
|---|---|---|
| Width | Matches notification panel content width (panel width per look-and-feel §2.4 status menus) | look-and-feel §2 |
| Height | Auto-fit to content; minimum 72 px | Derived from content below |
| Radius | `lg` = 14 px | look-and-feel §7 (notification radius role) |
| Material | `material.notification`: blur 18 px, saturation 0.95, tint α 0.68 dark, luminance-only noise α 0.014 | depth-text-glass-rev1 §2.1 |
| Elevation | e2 (within the notification panel's own e3 layer) | look-and-feel §8 |
| Dismissibility | **Cannot be dismissed manually.** No close button, no swipe-to-dismiss. Clears only on successful update or manual reset via Settings > Updates. | rows.txt BL2571 |

### 3.2 Danger accent stripe

| Property | Value | Source |
|---|---|---|
| Position | Left edge of the notification card, full height | Standard accent-stripe pattern for semantic status |
| Width | 4 px | Consistent with active-app dot diameter (look-and-feel §1.1) and recording chip stop-button margin (shell-micro-visuals §3.1) |
| Colour | `danger` token | rows.txt BL2571 ("danger accent stripe") |
| Radius | Top-left and bottom-left corners follow the card's `lg` = 14 px radius; right edge is square against the card content | Concentric corner rule per look-and-feel §7 |

### 3.3 Internal layout (left → right, after stripe)

Content area begins 12 px (`space.3`) right of the stripe's right edge. Vertical padding 12 px top and bottom.

| Element | Position | Typography / colour | Notes |
|---|---|---|---|
| Title "Update Failed" | Top line | `headline` 13/20 weight 600, `text_primary` | |
| Body "Version X could not be installed. Error: ENOSPC (no space left on device). Try again or check storage." | Below title, 4 px gap | `body` 13/18 weight 400, `text_secondary`. Error code in `mono` 12/18. Wraps to multiple lines. | Copy per copy.txt BL2571 |
| Attempt count (when > 1) | Inline at end of body text | `caption` 12/16 weight 400, `text_muted` | Format: "(attempt N)" appended after the error sentence. Example: "...check storage. (attempt 3)". Only shown when attempt count > 1. |
| "Retry Update" button | Below body, 12 px gap, left-aligned | See §3.4 | |

### 3.4 "Retry Update" button states

| State | Fill | Border | Label | Cursor | Notes |
|---|---|---|---|---|---|
| Idle (ready) | `accent` token | None | `headline` 13/20 weight 600, `accent_fg` | pointer | Default state |
| Hover | `accent_hover` | None | Same | pointer | look-and-feel §4 |
| Pressed | `accent_press` | None | Same | pointer | look-and-feel §4 |
| In-progress (retrying) | `border` token (muted track) | None | `headline` 13/20 weight 600, `text_muted` + 12 × 12 spinner glyph (left of label, 6 px gap) | wait | Spinner rotates continuously at 1 rev/s. Label changes to "Retrying…". Button is disabled during retry (no hover, no press). |
| Disabled (after max retries or manual lockout) | Transparent | 1 px `border` | `headline` 13/20 weight 600, `text_muted` at 40 % opacity | default | look-and-feel §4 disabled state |

Button dimensions: height 28 px (`row` token), horizontal padding 12 px (`space.3`), radius `sm` = 6 px.

Keyboard focus on the idle button uses the 2-colour ring per focus-ring §2.2. The in-progress and disabled states do not receive focus.

### 3.5 Attempt count display

When the update has been retried one or more times (total attempts > 1), the body text appends an attempt indicator:

- Format: `(attempt N)` where N is the current attempt number.
- Typography: `caption` 12/16, `text_muted`.
- Position: inline at the end of the last body line, separated by a single space.
- Rationale: avoids adding a separate UI element; the count is diagnostic metadata, not a primary action. Keeping it inline preserves the notification's compact footprint and non-dismissible nature.

---

## 4. Settings > Storage pane (BL2552)

### 4.1 Pane layout

The Storage pane follows the standard Settings pane structure:

| Property | Value | Source |
|---|---|---|
| Content padding | 20 px (`space.5`) all sides | look-and-feel §6 |
| Section gap | 24 px (`space.6`) between major sections | look-and-feel §6 |
| Typography hierarchy | Page title: `title2` 20/26 weight 600, `text_primary`. Section labels: `overline` 11/14 weight 600, uppercase, +8 % tracking, `text_muted`. | look-and-feel §5 |

### 4.2 Usage breakdown section

#### Headline row

Above the stacked bar, a headline row displays total used and free space:

| Element | Typography | Colour | Notes |
|---|---|---|---|
| "{used} used" | `figure` 32/36 weight 500, tabular-nums | `text_primary` | look-and-feel §5 (figure role for tabular lining amounts) |
| "of {total}" | `body` 13/18 weight 400 | `text_secondary` | Baseline-aligned with the figure |
| "{free} free" | `figure` 32/36 weight 500, tabular-nums | `text_secondary` | Right-aligned within the pane content width |

Vertical spacing: 8 px (`space.2`) below the section overline, 12 px (`space.3`) above the stacked bar.

#### Stacked bar

| Property | Value | Source |
|---|---|---|
| Height | 24 px | rows.txt BL2552 |
| Radius | `sm` = 6 px | rows.txt BL2552 |
| Segment colours | Categorical palette (from `sankasi-themes.json` categorical tokens) | rows.txt BL2552 |
| Segment order (left → right) | Apps, Documents, Media, Cache, Other | rows.txt BL2552 |
| Segment proportions | Proportional to actual disk usage; minimum visible segment width 4 px (to remain perceptible at small shares) | Derived from rows.txt test criterion (within 2%) |
| Hover on segment | `hover` token overlay at 20 % opacity; cursor becomes pointer | look-and-feel §4 |
| Click on segment | Navigates to detailed file list sorted by size descending | rows.txt BL2552 |
| Keyboard focus on segment | 2-colour ring inset, outer `focus_ring_outer`, inner `focus_ring_inner`, radius 5 px | focus-ring §2.2 |

#### Legend

Below the bar, 12 px (`space.3`) gap:

| Element | Size | Typography | Colour |
|---|---|---|---|
| Category swatch | 12 × 12 px, radius `xs` = 4 px | — | Matching categorical token |
| Category label | Auto-width | `caption` 12/16 weight 400 | `text_secondary` |
| Category size | Auto-width | `caption` 12/16 weight 400, tabular-nums | `text_muted` |

Legend items arranged in a horizontal flow, wrapping at pane width. Gap between items: 16 px (`space.4`). Swatch-to-label gap: 6 px (`space.1` + 2).

### 4.3 Cleanup suggestions section

Appears 24 px (`space.6`) below the legend.

#### Section header

`overline` 11/14 weight 600, uppercase, +8 % tracking, `text_muted`: "CLEANUP SUGGESTIONS"

#### Suggestion rows

Each suggestion is a clickable row:

| Property | Value | Source |
|---|---|---|
| Row height | 36 px | look-and-feel §2.3 (list row height) |
| Radius | `md` = 10 px | look-and-feel §7 |
| Padding | 12 px left, 12 px right | look-and-feel §6 `card_pad` |
| Leading icon | 18 × 18 px, `text_secondary` | look-and-feel §2.3 |
| Label | `body` 13/18 weight 400, `text_primary` | |
| Trailing size | `caption` 12/16 tabular-nums, `text_muted` | Potential savings amount |
| Hover | `hover` token fill | look-and-feel §4 |
| Click | Navigates to detail view or triggers cleanup action | |

Suggestions shown (in priority order):

1. **Temporary files** — cache, thumbnails, logs. Icon: trash-can-outline.
2. **Large files** — files > 100 MB sorted by size. Icon: document-search.
3. **Unused applications** — installed apps not launched in 90 days. Icon: app-box-outline.
4. **Duplicate files** — content-identical files across directories. Icon: copy-stack.
5. **Old downloads** — Downloads folder items older than 30 days. Icon: download-archive.

Maximum visible suggestions: 5. If more exist, a "Show all" link row appears at the bottom using `text_action` colour.

### 4.4 Highlighted state (--highlight cleanup)

When Settings is opened with `--highlight cleanup`, the cleanup suggestions section receives a visual highlight to draw attention:

| Property | Value | Source |
|---|---|---|
| Highlight border | 2 px `accent` token, inset, radius `lg` = 14 px | Consistent with focus-ring geometry; accent border signals programmatic attention |
| Highlight background | `accent` at 8 % opacity overlay on the section's content area | Subtle tint that doesn't interfere with text contrast |
| Animation | 360 ms (`slow`) standard ease, opacity 0 → 1 on the highlight overlay | Matches dialog-enter timing for attention-drawing surfaces |
| Duration | Highlight persists for 4 seconds, then fades out over 220 ms (`base`) | Long enough to notice; short enough to not become permanent chrome |
| Scroll behaviour | If the cleanup section is below the fold, the pane scrolls to bring it into view before the highlight animation begins | Ensures the highlight is actually visible |
| Reduced motion | Instant appearance, no fade-out; highlight persists until the user navigates away | look-and-feel §9 |

The highlight border uses the same concentric-radius rule as focus rings: outer edge follows the section's `lg` boundary, inner edge is 2 px inset.

---

## 5. Token cross-reference

| Token | Dark value | Used in | Source |
|---|---|---|---|
| `danger` | Theme-defined | Banner bg, stripe, recording chip | look-and-feel §1.3, rows.txt |
| `accent` | #3569BD | Primary buttons, highlight border | depth-text-glass-rev1 §3.2 |
| `accent_fg` | White | Primary button labels | depth-text-glass-rev1 §3.2 |
| `text_action` | #5A9FD4 | Ghost button labels, settings actions | depth-text-glass-rev1 §3.1 |
| `text_primary` | #F1F3F4 | Headlines, body on dark | look-and-feel §5 |
| `text_secondary` | Theme-defined | Body text, legend labels | look-and-feel §5 |
| `text_muted` | Theme-defined | Captions, disabled text, placeholder art | look-and-feel §5 |
| `surface.elevated` | Opaque elevated surface | Banner button fill | depth-text-glass §4 |
| `border` | Theme-defined | Ghost button border, bar hairline | look-and-feel §2 |
| `hover` | Theme-defined | Hover fills | look-and-feel §4 |
| `selected` | Theme-defined | Pressed fills | look-and-feel §4 |
| `focus_ring_outer` | #FFFFFF | Keyboard focus outer stroke | focus-ring §2.1 |
| `focus_ring_inner` | #0A1828 | Keyboard focus inner stroke | focus-ring §2.1 |
| `material.popover` | Blur 18, sat 0.95, tint 0.68, noise 0.014 | Dialog, notification card | depth-text-glass-rev1 §2.1 |
| `headline` | 13/20 weight 600 | Banner text, button labels | look-and-feel §5 |
| `body` | 13/18 weight 400 | Dialog body, suggestion labels | look-and-feel §5 |
| `caption` | 12/16 weight 400 | Legend, attempt count, trailing sizes | look-and-feel §5 |
| `figure` | 32/36 weight 500 | Storage used/free amounts | look-and-feel §5 |
| `overline` | 11/14 weight 600 | Section headers | look-and-feel §5 |
| `title3` | 18/24 weight 650 | Dialog title | look-and-feel §5 |
| `title2` | 20/26 weight 600 | Pane page title | look-and-feel §5 |

---

## 6. Builder checklist

| Backlog | Item | Spec section | Acceptance |
|---|---|---|---|
| BL2568 | Banner 32 px, danger bg, headline role, button | §1 | Renders at correct height; white text on danger; button uses surface.elevated fill; headline typography |
| BL2568 | Appear/dismiss motion | §1.3 | 140 ms slide-in, 80 ms fade-out; reduced-motion instant |
| BL2568 | Multi-monitor + full-screen | §1.4 | Independent per-output; overlays full-screen apps without resize |
| BL2570 | Dialog 400×200, popover material, xl radius | §2.1 | Correct dimensions, glass parameters, elevation |
| BL2570 | Placeholder icon art | §2.3 | Flat vector, text_muted, rounded-rect + slash |
| BL2570 | Spacing and typography | §2.2 | Exact vertical positions; title3/body/headline roles |
| BL2570 | Accent vs ghost buttons | §2.4 | Accent fill + accent_fg label; ghost border + text_action label |
| BL2570 | Entry motion | §2.5 | 360 ms scale 0.96→1.0; reduced-motion instant |
| BL2570 | No focus steal from background | §2.1 | Previously-focused window retains focus |
| BL2571 | Persistent notification, non-dismissable | §3.1 | No close button; no swipe; clears only on success/reset |
| BL2571 | Danger accent stripe | §3.2 | 4 px left edge, danger token, lg-cornered left side |
| BL2571 | Retry button states | §3.4 | Idle/hover/pressed/in-progress/disabled all render distinctly |
| BL2571 | Attempt count display | §3.5 | "(attempt N)" inline caption when N > 1 |
| BL2552 | Stacked bar 24 px, sm radius, categorical colours | §4.2 | Proportional segments within 2%; click navigates |
| BL2552 | Figure-role headline with tabular-nums | §4.2 | 32/36 weight 500 for used/free amounts |
| BL2552 | Cleanup suggestions list | §4.3 | Five suggestion types; 36 px rows; hover/focus states |
| BL2552 | --highlight cleanup state | §4.4 | 2 px accent border + 8 % accent overlay; 4 s persist; scroll-to-view |