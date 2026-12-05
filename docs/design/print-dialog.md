# Sankasi OS — Print Dialog Spec (BL2471, BL2474)

Owner-approved visual specification for the system Print dialog. All values are
exact and derived from `look-and-feel.md`, `depth-text-glass-rev1.md` and
`focus-ring-and-rulings.md`. No new materials or tokens are introduced.

---

## 1. Container

| Property | Value | Source |
|---|---|---|
| Width | 560 px logical | Fixed; accommodates printer list + settings column + preview thumbnail |
| Min height | 480 px logical | Normal state with ≥ 1 printer |
| Max height | 640 px logical | Printer list scrolls beyond ~6 entries |
| Radius | `xl` = 20 px | `look-and-feel.md` §7 dialog role |
| Elevation | e4 | Active dialog; `look-and-feel.md` §8 |
| Material | `material.popover` glass | Blur 18 px, saturation 0.95, tint α 0.68 dark / 0.74 light; noise α 0.014 dark / 0.012 light luminance-only | 
| Perimeter | 1 px `border` at 12 % opacity dark / 16 % light + inner catch-light 3.5 % dark / 5 % light | `depth-text-glass-rev1.md` §3 edge definition |
| Padding | 20 px all sides (`space.5`) | Content inset from dialog edge |
| Entry animation | Scale 0.96 → 1.0 over 360 ms (`motion.slow`) standard ease | `look-and-feel.md` §9 dialog enter |

The dialog is centred on screen. It does not tile, maximize or snap. Esc closes
without printing.

---

## 2. Header

Height 44 px. Bottom edge: 1 px `divider` at full width, 20 px horizontal inset.

| Element | Type | Size | Token | Notes |
|---|---|---|---|---|
| Title | `title3` | 18 px / 24 px line, weight 650 | `text_primary` | Text: "Print" |
| Close button | Icon button | 28 × 28 hit target, 18 × 18 × glyph | `text_secondary` → `text_primary` on hover | Top-right, 4 px from header right edge. Glyph: × (same as traffic-light close). Keyboard-accessible; same focus ring as other controls. |

Accessibility: dialog role with `aria-label="Print"`. Title is the accessible name.

---

## 3. Printer List

Located directly below the header divider. Height: min 88 px (2 rows), max 220 px
(5 visible rows), scrollable. Each row is a selectable radio-style item.

### 3.1 Row geometry

| Property | Value |
|---|---|
| Row height | 44 px (`row` + vertical padding) |
| Horizontal padding | 12 px left, 12 px right |
| Vertical gap between rows | 0 px (rows abut; selection fill spans full row) |
| Selection indicator | 2 px `accent` left bar, full row height, flush to left padding edge |
| Selected row background | `selected` token fill, radius `md` (10 px) inset 2 px from row edges |
| Hover background | `hover` token fill, same radius |
| Focus ring | 2-colour ring per `focus-ring-and-rulings.md` §2: 1 px `focus_ring_outer` + 1 px `focus_ring_inner`, radius = element radius − 1 px |

### 3.2 Row content (left to right)

| Slot | Size | Content | Token |
|---|---|---|---|
| Status icon | 16 × 16, vertically centred | See §3.3 | Status-specific colour |
| Printer name | `body` 13 px / 18 px, weight 400 | Truncates with ellipsis | `text_primary` |
| Location | `caption` 12 px / 16 px, weight 400 | Right-aligned, truncates | `text_muted` |

Gap between status icon and name: 8 px (`space.2`). Gap between name and location: auto (flex spacer).

### 3.3 Status icon set

All icons are 16 × 16 vector glyphs. Use existing system glyphs where available;
fallback descriptions are provided for any that need to be drawn.

| Status | Glyph name | Description | Colour token |
|---|---|---|---|
| Idle | `printer-idle` | Printer outline with blank page slot | `text_secondary` |
| Printing | `printer-active` | Printer outline with page emerging + single motion line | `accent` |
| Stopped | `printer-stopped` | Printer outline with octagonal stop badge (⊘) at bottom-right | `warning` (#E8B44A) |
| Offline | `printer-offline` | Printer outline with diagonal slash through body | `text_muted` |

Colour alone never conveys status: the label in the accessibility tree includes
the status word ("idle", "printing", "stopped", "offline"), and each glyph has a
distinct shape.

### 3.4 Disabled printers

Stopped and offline printers remain visible but are **not selectable**. They
render at 40 % opacity with no hover/focus ring and `pointer-events: none`. The
accessibility tree marks them `aria-disabled="true"` with a description of the
reason.

### 3.5 Accessibility

- Container: `role="radiogroup"` with `aria-label="Printer"`.
- Each row: `role="radio"`, `aria-checked` reflecting selection, `aria-disabled`
  for stopped/offline. Accessible name: `"<name>, <location>, <status>"`.
- Arrow keys move selection within the group; Space/Enter confirm (already
  selected on click).

---

## 4. Settings Controls

Below the printer list, separated by 12 px (`section_gap`). Four controls in a
2-column grid (label left, control right), each row 36 px tall.

### 4.1 Grid layout

| Column | Width | Content |
|---|---|---|
| Label | 100 px, right-aligned | `body` 13 px `text_secondary`, vertically centred |
| Control | Flex remaining | Left-aligned, vertically centred |
| Row gap | 8 px vertical between control rows |
| Column gap | 12 px between label and control |

### 4.2 Copies stepper

| Property | Value |
|---|---|
| Control type | Compact stepper: minus button, numeric field, plus button |
| Field width | 48 px |
| Button size | 28 × 28 hit target, 16 × 16 glyph |
| Field text | `body` 13 px `text_primary`, tabular-nums, centred |
| Range | 1–999 |
| Disabled state | Entire stepper at 40 % opacity when no usable printer selected |
| Accessibility | `role="spinbutton"`, `aria-label="Copies"`, `aria-valuemin="1"`, `aria-valuemax="999"`, `aria-valuenow` |

### 4.3 Paper size popup

| Property | Value |
|---|---|
| Control type | Dropdown trigger button |
| Width | 160 px |
| Height | 28 px (`row`) |
| Label inside | Selected value `body` 13 px `text_primary` + trailing chevron-down 12 px `text_muted` |
| Popup | Standard popover menu (`material.popover`, e2), same row spec as §2.3 app menu |
| Options | A4, Letter, Legal, Executive, Envelope DL (populated from printer capabilities) |
| Disabled state | 40 % opacity, no interaction when no usable printer |
| Accessibility | `role="combobox"`, `aria-label="Paper size"`, `aria-expanded`, `aria-haspopup="listbox"` |

### 4.4 Orientation segmented control

| Property | Value |
|---|---|
| Control type | Two-segment pill toggle |
| Total width | 160 px |
| Segment height | 28 px |
| Segment radius | `pill` outer, inner segment corners concentric |
| Selected segment | `selected` fill, `text_primary` label |
| Unselected segment | Transparent, `text_secondary` label |
| Labels | "Portrait" / "Landscape" with 14 × 14 orientation icon preceding text |
| Disabled state | 40 % opacity when no usable printer |
| Accessibility | `role="radiogroup"` with two `role="radio"` children; `aria-label="Orientation"` |

### 4.5 Page range

| Property | Value |
|---|---|
| Control type | Segmented control: "All" / "Range" |
| Width | 160 px (same as orientation) |
| Conditional field | When "Range" selected, an inline text field appears to the right (120 px wide) accepting e.g. "1–5, 8" |
| Field style | Same as copies field but left-aligned, `mono` 12 px for digit clarity |
| Disabled state | 40 % opacity when no usable printer |
| Accessibility | Segments: `role="radiogroup"` `aria-label="Page range"`. Text field: `aria-label="Page range values"`, `aria-describedby` pointing to format hint |

### 4.6 Keyboard order within settings

Tab order: Copies field → Paper size trigger → Orientation segments (left→right) → Page range segments → Page range text field (when visible).

---

## 5. Preview Thumbnail

Optional area to the right of the settings column on dialogs ≥ 560 px wide.

| Property | Value |
|---|---|
| Size | 120 × 160 px (3:4 portrait aspect) |
| Position | Right side of settings row area, vertically centred against the four control rows |
| Background | `surface` token at 60 % opacity, radius `md` (10 px) |
| Border | 1 px `border` at 8 % opacity |
| Content | Simplified page silhouette: white rect at 80 % opacity representing paper, grey lines for text blocks |
| Updates | Reflects current orientation and paper size selection instantly |
| Hidden | Collapsed (0 px width) when dialog width < 560 px or when no usable printer |
| Accessibility | `role="img"`, `aria-label="Print preview: <paper size> <orientation>"` (BL2996 adds the page: `..., page 1 of 10`) |
| Paging (BL2996) | Two 28 x 28 arrow buttons (previous, next page) side by side 4 px under the thumbnail, centred on it; a "Page X of Y" caption centred under them. The thumbnail, its arrows and the caption stay clear of the margins row, the page range field and the footer. |

---

## 6. Footer

Height 52 px. Top edge: 1 px `divider` at full width, 20 px horizontal inset.
Buttons right-aligned with 8 px gap.

### 6.1 Cancel button (secondary)

| Property | Value |
|---|---|
| Style | Ghost/outlined |
| Height | 32 px |
| Min width | 80 px |
| Padding | 0 16 px |
| Border | 1 px `border` token |
| Label | `headline` 13 px weight 600, `text_action` token |
| Hover | `hover` fill behind label, border unchanged |
| Pressed | `selected` fill |
| Focus | 2-colour ring per §2 of focus-ring spec |
| Always enabled | Yes |
| Accessibility | `aria-label="Cancel"` |

### 6.2 Print button (primary)

| Property | Value |
|---|---|
| Style | Filled |
| Height | 32 px |
| Min width | 80 px |
| Padding | 0 20 px |
| Background | `accent` token |
| Label | `headline` 13 px weight 600, `accent_fg` (white) |
| Hover | `accent_hover` background |
| Pressed | `accent_press` background |
| Focus | 2-colour ring; outer against accent fill, inner against label |
| Disabled | 40 % opacity on entire button, no hover/focus, `pointer-events: none`, `aria-disabled="true"` |
| Enabled condition | At least one printer with status idle or printing is selected |
| Accessibility | `aria-label="Print"` |

### 6.3 Keyboard behaviour

- Tab moves focus between Cancel and Print.
- Enter activates the focused button.
- Esc activates Cancel regardless of focus.
- When Print is disabled and focused via keyboard, focus skips to Cancel.

---

## 7. Empty State ("No Printers Added")

Displayed in place of the printer list (§3) and settings (§4) when the system
reports zero configured printers.

### 7.1 Layout

Centred vertically and horizontally within the dialog content area (below header,
above footer).

| Element | Spec |
|---|---|
| Icon | `printer-add` glyph, 48 × 48, `text_muted` |
| Spacing | 16 px below icon |
| Heading | `title3` 18 px weight 650, `text_primary`: "No printers added" |
| Spacing | 8 px below heading |
| Body | `body` 13 px, `text_secondary`: "Add a printer to start printing." |
| Spacing | 20 px below body |
| Action button | Primary filled button, label "Add Printer", same spec as §6.2 Print button (always enabled) |

### 7.2 Behaviour

Clicking "Add Printer" opens the system printer-setup flow (Settings → Printers →
Add). The Print dialog remains open beneath; it refreshes the printer list when
setup completes and a new printer is available.

### 7.3 Footer in empty state

Cancel button remains. Print button is present but **disabled** (no usable
printer). The Add Printer action is the primary call-to-action in the content
area, not the footer.

### 7.4 Accessibility

- Live region announces "No printers added" when the state appears.
- Add Printer button receives initial focus when the empty state is entered.

---

## 8. Unavailable State (CUPS Timeout)

Displayed when the print service does not respond within 2 seconds. Replaces the
printer list and settings, same positioning as the empty state.

### 8.1 Layout

| Element | Spec |
|---|---|
| Icon | `service-unavailable` glyph (cloud with diagonal slash), 48 × 48, `warning` colour |
| Spacing | 16 px below icon |
| Heading | `title3` 18 px weight 650, `text_primary`: "Print service unavailable" |
| Spacing | 8 px below heading |
| Body | `body` 13 px, `text_secondary`: "Could not reach the print service. Check that CUPS is running and try again." |
| Spacing | 20 px below body |
| Retry button | Secondary ghost button, label "Retry", same spec as §6.1 Cancel button |

### 8.2 Behaviour

- Retry re-attempts the CUPS connection with a fresh 2 s timeout.
- While retrying, the Retry button shows a 16 × 16 spinner replacing its label.
- On success, transitions to normal or empty state.
- On failure, returns to unavailable state with spinner removed.
- Auto-retry is **not** performed; the user must explicitly retry.

### 8.3 Footer in unavailable state

Cancel button remains enabled. Print button is present but **disabled**.

### 8.4 Accessibility

- Live region announces "Print service unavailable" on entry.
- Retry button receives initial focus.
- Spinner has `aria-live="polite"` announcing "Connecting…" while active.

---

## 9. Global Keyboard Order

Full tab sequence for the normal state (top → bottom, left → right):

1. Close button (header)
2. First selectable printer row
3. Subsequent printer rows (arrow keys within radiogroup; Tab exits group)
4. Copies stepper minus button
5. Copies numeric field
6. Copies stepper plus button
7. Paper size dropdown trigger
8. Orientation "Portrait" segment
9. Orientation "Landscape" segment
10. Page range "All" segment
11. Page range "Range" segment
12. Page range text field (only when "Range" selected)
13. Cancel button
14. Print button

**Amendment (BL2996, BL2997; ruled 30 Nov):** two groups were added after this sequence was written and take their place in reading order (top to bottom, left to right) inside it: the four margin presets (Normal, Narrow, Wide, Custom) follow the Page range segments, and the preview's Previous and Next page arrows follow the margins; Cancel and Print stay last. The normal state's sequence is therefore: Close, printer rows, Copies minus, Copies field, Copies plus, Paper, Portrait, Landscape, All, Range, (Range field when Range is chosen), Normal, Narrow, Wide, Custom, Previous page, Next page, Cancel, Print.

In empty state: Close → Add Printer → Cancel → Print (disabled, skipped).
In unavailable state: Close → Retry → Cancel → Print (disabled, skipped).

---

## 10. Dark Theme Colour Summary

All tokens resolve to Obsidian Black values. Key mappings for quick reference:

| Role | Token | Dark hex |
|---|---|---|
| Dialog glass tint | `material.popover` tint α | 0.68 |
| Dialog glass blur | `material.popover` blur | 18 px |
| Dialog noise | `material.popover` noise α | 0.014 luminance-only |
| Primary text | `text_primary` | #F1F3F4 |
| Secondary text | `text_secondary` | #B0B5BC |
| Muted text | `text_muted` | #6B7280 |
| Action text | `text_action` | #5A9FD4 |
| Accent fill | `accent` | #3569BD |
| Accent foreground | `accent_fg` | #FFFFFF |
| Warning | `warning` | #E8B44A |
| Border | `border` | rgba(255,255,255,0.12) |
| Divider | `divider` | rgba(255,255,255,0.08) |
| Selected fill | `selected` | rgba(255,255,255,0.08) |
| Hover fill | `hover` | rgba(255,255,255,0.06) |
| Focus ring outer | `focus_ring_outer` | #FFFFFF |
| Focus ring inner | `focus_ring_inner` | #0A1828 |

---

## 11. Acceptance Criteria

| ID | Criterion | Verification |
|---|---|---|
| AC-01 | Dialog renders at 560 × 480 px minimum with xl radius and e4 shadow | Visual inspection at scale 2 |
| AC-02 | Glass material matches `material.popover` parameters exactly | Compositor parameter audit |
| AC-03 | Printer rows are 44 px with correct status icons and colours | Pixel measurement |
| AC-04 | Stopped/offline printers render at 40 % opacity and are non-interactive | Interaction test |
| AC-05 | Print button disabled when no usable printer; enabled when idle/printer selected | State matrix test |
| AC-06 | Empty state shows correct copy, icon and Add Printer action | Visual + string audit |
| AC-07 | Unavailable state triggers after 2 s CUPS timeout; Retry re-attempts | Integration test |
| AC-08 | Full keyboard navigation follows §9 order; focus ring is 2-colour | Keyboard-only walkthrough |
| AC-09 | All interactive elements have correct ARIA roles and labels | Screen reader audit |
| AC-10 | No gloss, glare or specular highlights on any surface | Visual review against owner rules |
| AC-11 | Body text ≥ 4.5:1 contrast on glass surface in dark theme | Automated contrast check |
| AC-12 | Reduce-transparency mode renders dialog solid with opaque-pane focus ring | Preference toggle test |