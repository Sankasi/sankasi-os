# Sankasi OS — Settings Visual Spec Addendum (BL3338, BL3339, BL3340)

Owner-approved visual addendum extending `system-errors.md` §4 (BL2552 Storage pane)
and introducing two new Settings panes. All values are **logical px at 1×**; the
compositor scales uniformly. Colours are theme token names from `sankasi-themes.json`
(Obsidian Black dark / Sankasi Silver light). Code must match these values exactly.
Every value cites its source section. `surface.elevated` is **not** a token and must
not be used.

---

## Part 1 — BL3338 Storage Cleanup (extends system-errors.md §4)

### 1.1 "Clean Cache" button

Placed at the trailing end of the usage-breakdown headline row defined in
`system-errors.md` §4.2, right-aligned against the "{free} free" figure.

| Property | Value | Source |
|---|---|---|
| Height | 28 px (`row`) | look-and-feel §6 |
| Horizontal padding | 12 px (`space.3`) each side | look-and-feel §6 |
| Radius | `sm` = 6 px | look-and-feel §7 |
| Fill | `accent` token | depth-text-glass-rev1 §3.2 (filled button) |
| Label | "Clean Cache", `headline` 13/20 weight 600, `accent_fg` | depth-text-glass-rev1 §3.2 |
| Hover | `accent_hover` fill | look-and-feel §4 |
| Pressed | `accent_press` fill | look-and-feel §4 |
| Keyboard focus | 2-colour ring: outer `focus_ring_outer`, inner `focus_ring_inner`, radius 5 px (element `sm` − 1) | focus-ring §2.2 |
| Disabled (while cleaning) | 40 % opacity, no hover/focus, cursor default | look-and-feel §4 |
| Gap from "{free} free" figure | 16 px (`space.4`) | look-and-feel §6 |

### 1.2 Clean-cache confirmation dialog

Appears centred on the primary output when the user activates "Clean Cache".

#### Container

| Property | Value | Source |
|---|---|---|
| Width | 400 px | Consistent with missing-app dialog (system-errors §2.1) |
| Auto-height | Content-fit; minimum 180 px | Derived below |
| Radius | `xl` = 20 px, squircle smoothing 0.6 | look-and-feel §7 |
| Material | `material.popover`: blur 18 px, saturation 0.95, tint α 0.68 dark / 0.74 light, luminance-only noise α 0.014 / 0.012 | depth-text-glass-rev1 §2.1 |
| Elevation | e4 Settings-dark override: contact y=1 blur=3 α=0.18, ambient y=18 blur=48 α=0.30 | depth-text-glass-rev1 §4.1 |
| Border | 1 px `border` stroke | look-and-feel §2 |
| Edge definition | Perimeter ring α 0.12 dark / 0.16 light, inner catch-light 0.035 / 0.05 | look-and-feel §2 |
| Entry motion | 360 ms (`slow`) standard ease, scale 0.96 → 1.0 + opacity 0 → 1 | look-and-feel §9 |
| Exit motion | 80 ms (`instant`) opacity only | look-and-feel §9 |
| Reduced motion | Instant placement, no scale | look-and-feel §9 |

#### Internal layout (vertical stack, 20 px horizontal padding per space.5)

| Element | Vertical position | Typography / colour | Spacing to next |
|---|---|---|---|
| Title "Clean Cache" | y = 24 px | `title3` 18/24 weight 650, `text_primary` | 8 px (`space.2`) |
| Body "This will clear application caches in ~/.cache and XDG_CACHE_HOME." | y = 56 px | `body` 13/18 weight 400, `text_secondary`. Max-width 360 px, wraps. | 8 px (`space.2`) |
| Amount line "{amount} will be freed." | y = 82 px (or after body wrap) | `headline` 13/20 weight 600, `text_primary`. `{amount}` uses tabular-nums. | 16 px (`space.4`) |
| Button row (Cancel / Clean) | Bottom-aligned, 24 px above bottom inner edge | See §1.2.1 | — |

Total vertical: 24 + 24 (title) + 8 + 18 (body single-line) + 8 + 20 (amount) + 16 + 32 (buttons) + 24 = 174 px minimum; rounds to 180 px with body wrap allowance.

#### 1.2.1 Dialog buttons

| Button | Role | Fill | Border | Label | Focus ring |
|---|---|---|---|---|---|
| "Clean" | Accent (primary) | `accent` | None | `headline` 13/20 weight 600, `accent_fg` | 2-colour ring per focus-ring §2.2, radius 5 px |
| "Cancel" | Ghost | Transparent | 1 px `border` | `headline` 13/20 weight 600, `text_action` (#5A9FD4 dark / #1B6AAF light) | Same 2-colour ring |

Button size: height 32 px, horizontal padding 16 px (`space.4`), radius `sm` = 6 px, min-width 100 px. Gap between buttons: 8 px (`space.2`). Buttons are right-aligned within the content column; Cancel leads, Clean trails.

Initial keyboard focus lands on "Cancel" to prevent accidental cache clearing. Tab moves to "Clean"; Enter activates the focused button; Esc activates Cancel.

### 1.3 Large-files list

Appears 24 px (`space.6`) below the cleanup-suggestions section defined in
`system-errors.md` §4.3. Replaces or extends suggestion row #2 ("Large files")
with an inline top-10 table when the user clicks that suggestion or when the pane
is opened with `--highlight large-files`.

#### Section header

`overline` 11/14 weight 600, uppercase, +8 % tracking, `text_muted`: "LARGE FILES"

#### List container

| Property | Value | Source |
|---|---|---|
| Row height | 36 px | look-and-feel §2.3 |
| Row radius | `md` = 10 px | look-and-feel §7 |
| Row padding | 12 px left, 12 px right | look-and-feel §6 `card_pad` |
| Column layout | Name (flex-grow), Path (flex-shrink, max 200 px, ellipsis), Size (fixed 72 px, right-aligned), Age (fixed 72 px, right-aligned), Actions (fixed 120 px, right-aligned) | Derived from rows.txt BL3338 fields |
| Header row | `caption` 12/16 weight 400, `text_muted`, uppercase. Not interactive. No hover. | look-and-feel §5 |
| Data rows | See §1.3.1 | |
| Max visible rows | 10 (top 10 files > 100 MB by size descending) | rows.txt BL3338 |
| Scroll | If > 10 qualify, list scrolls vertically within a 360 px max-height viewport (10 × 36) | Derived |
| Empty state | When no files > 100 MB exist: single centred row, `body` 13/18 `text_muted`: "No large files found." | Defensive |

#### 1.3.1 Data-row elements

| Column | Typography | Colour | Notes |
|---|---|---|---|
| Name | `body` 13/18 weight 400 | `text_primary` | Truncates with ellipsis at available width |
| Path | `mono` 12/18 weight 400 | `text_muted` | Truncates with leading ellipsis at 200 px max |
| Size | `caption` 12/16 weight 400, tabular-nums | `text_secondary` | Right-aligned; format: "1.4 GB", "342 MB" |
| Age | `caption` 12/16 weight 400 | `text_muted` | Right-aligned; relative: "2 d ago", "3 mo ago" |
| Actions | Two ghost mini-buttons: "Reveal" and "Delete" | See §1.3.2 | 8 px gap between buttons; right-aligned cell |

Row hover: `hover` token fill behind entire row, radius `md`. Row keyboard focus: 2-colour ring inset, outer `focus_ring_outer`, inner `focus_ring_inner`, radius 9 px (element `md` − 1).

#### 1.3.2 Action buttons (per row)

| Button | Height | Padding | Radius | Label | Fill | Border | Hover | Focus |
|---|---|---|---|---|---|---|---|---|
| Reveal | 24 px | 8 px horizontal | `xs` = 4 px | `caption` 12/16 weight 400, `text_action` | Transparent | 1 px `border` | `hover` fill | 2-colour ring, radius 3 px |
| Delete | 24 px | 8 px horizontal | `xs` = 4 px | `caption` 12/16 weight 400, `danger` | Transparent | 1 px `danger` at 40 % | `danger` at 12 % fill | 2-colour ring, radius 3 px |

Both use `text_action` or `danger` for labels — never raw `accent` for small text, per depth-text-glass-rev1 §3.3. Delete uses `danger` because it is destructive (consistent with system-errors §2.4 destructive-action convention).

#### 1.3.3 Delete-file confirmation dialog

Identical container treatment to §1.2 (same material, elevation, radius, motion). Content differs:

| Element | Content |
|---|---|
| Title | "Delete File" |
| Body | "Delete '{filename}' ({size})? This cannot be undone." |
| Amount line | Omitted (not applicable) |
| Buttons | "Cancel" (ghost, initial focus) / "Delete" (accent fill replaced by `danger` fill, `accent_fg` label) |

The "Delete" button in this dialog uses `danger` fill instead of `accent` to signal irreversible destruction, consistent with traffic-light close-button identity (look-and-feel §3.1) and the destructive-action pattern. All other properties (size, spacing, focus ring, motion) match §1.2 exactly.

### 1.4 Motion summary (BL3338)

| Surface | Token | Duration | Easing | Property |
|---|---|---|---|---|
| Clean-cache dialog enter | `slow` | 360 ms | standard | scale 0.96→1.0 + opacity |
| Clean-cache dialog exit | `instant` | 80 ms | standard | opacity |
| Delete-file dialog enter | `slow` | 360 ms | standard | scale 0.96→1.0 + opacity |
| Delete-file dialog exit | `instant` | 80 ms | standard | opacity |
| Button press feedback | `instant` | 80 ms | crisp | fill swap |
| Row hover fill | `fast` | 140 ms | standard | opacity of hover overlay |
| Progress bar update (during clean) | `instant` | 80 ms | crisp | width change | 
| Reduced motion | — | 0 ms | — | All above become instant |

No springs. All durations from look-and-feel §9.

---

## Part 2 — BL3339 About Pane

### 2.1 Pane layout

Standard Settings pane structure per `system-errors.md` §4.1: content padding 20 px
(`space.5`) all sides, section gap 24 px (`space.6`). Page title: `title2` 20/26
weight 600, `text_primary`: "About".

### 2.2 Identity section

Top section, immediately below the page title.

**BL4423 (design, /srv/sankasi/design-review/bl4423-sizes-1834/spec.md, 4 Dec):** the identity card is sized to its content: 18 px top + the title line + 8 + two metadata lines
(Base version, Build; the release is the version beside "Sankasi OS", the duplicate Release row is gone) + 8 + one action row (Check for
Updates, System Report…, Copy All) + a status line and its 4 px only while a check runs or has a result + 24 px bottom. The attribution
("Sankasi OS") is out of the card, at the end of the pane. Acceptance (render test at 900 x 508, scale 2): the whole first
hardware card is above y 464 at the initial scroll (bl4423_about_shows_its_first_hardware_card_above_the_footer_at_900_by_508).

#### Version line

| Element | Typography | Colour | Behaviour |
|---|---|---|---|
| "Sankasi OS" | `title1` 22/28 weight 600 | `text_primary` | Static |
| Version string (e.g. "2.4.1") | `title1` 22/28 weight 600 | `text_action` (#5A9FD4 dark / #1B6AAF light) | Clickable; cursor pointer. On click, copies full build details to clipboard and shows a transient toast "Build details copied." Toast uses OSD material (`material.hud`), 140 ms fast entry, 2 s persist, 80 ms exit. |
| Build date (e.g. "Built 2026-11-28") | `caption` 12/16 weight 400 | `text_muted` | Static. Positioned on the same baseline as the version, 8 px (`space.2`) gap. |

Version line sits 8 px (`space.2`) below the page title. The clickable version uses `text_action` per depth-text-glass-rev1 §3.3 (readable action text on opaque panes, distinct from filled-button accent). Keyboard focus on the version: 2-colour ring inset around the version text bounding box, outer `focus_ring_outer`, inner `focus_ring_inner`, radius 3 px (`xs` − 1, clamped to min 2 px).

Source: `/etc/os-release` PRETTY_NAME and BUILD_ID per rows.txt BL3339 design decision.

#### Update-available badge

Appears inline, 12 px (`space.3`) right of the build date, only when a newer version is detected.

| Property | Value | Source |
|---|---|---|
| Shape | Pill, height 20 px, horizontal padding 8 px | look-and-feel §7 (`pill` radius) |
| Fill | `accent` at 16 % opacity | Subtle tint; maintains flat appearance |
| Border | 1 px `accent` at 40 % opacity | Definition without gloss |
| Label | "Update available", `caption` 12/16 weight 600, `text_action` | depth-text-glass-rev1 §3.1 |
| Cursor | pointer | Interactive |
| Click action | Opens Settings > Updates pane | rows.txt BL3339 |
| Appearance motion | `fast` 140 ms standard ease, opacity 0 → 1 + translateX −4 → 0 | look-and-feel §9; matches popover open |
| Keyboard focus | 2-colour ring, outer `focus_ring_outer`, inner `focus_ring_inner`, radius `pill` − 1 = 998 px (effectively pill) | focus-ring §2.2 |

When no update is available, the badge is absent (no reserved space).

### 2.3 Hardware summary section

Appears 24 px (`space.6`) below the identity section. Present always; rows show
detected hardware. If a value is unavailable, the row shows "—" in `text_muted`.

#### Section header

`overline` 11/14 weight 600, uppercase, +8 % tracking, `text_muted`: "HARDWARE"

#### Summary rows

Each row follows the standard Settings row pattern:

| Property | Value | Source |
|---|---|---|
| Row height | 36 px | look-and-feel §2.3 |
| Row radius | `md` = 10 px | look-and-feel §7 |
| Padding | 12 px left, 12 px right | look-and-feel §6 `card_pad` |
| Leading icon | 18 × 18 px, `text_secondary` | look-and-feel §2.3 |
| Label | `body` 13/18 weight 400, `text_primary` | Device / CPU / Memory / Graphics / Disk |
| Value | `body` 13/18 weight 400, `text_secondary`, right-aligned | Detected value |
| Hover | `hover` token fill | look-and-feel §4 |
| Keyboard focus | 2-colour ring inset, radius 9 px | focus-ring §2.2 |

Rows in order:

| Row | Icon (flat symbolic) | Label | Value example |
|---|---|---|---|
| 1 | device-laptop | Device | "Framework Laptop 13" |
| 2 | cpu | Processor | "AMD Ryzen 7 7840U" |
| 3 | memory | Memory | "32 GB DDR5" |
| 4 | gpu | Graphics | "AMD Radeon 780M" |
| 5 | disk | Storage | "1 TB NVMe SSD" |

Row gap: 4 px (`space.1`) between rows. No dividers; the `hover` fill provides sufficient separation on interaction.

### 2.4 Motion summary (BL3339)

| Surface | Token | Duration | Easing | Property |
|---|---|---|---|---|
| Update badge appear | `fast` | 140 ms | standard | opacity + translateX |
| Toast enter | `fast` | 140 ms | standard | opacity + translateY |
| Toast exit | `instant` | 80 ms | standard | opacity |
| Row hover fill | `fast` | 140 ms | standard | opacity |
| Reduced motion | — | 0 ms | — | All above become instant |

No springs.

---

## Part 3 — BL3340 Update Channel Selector

### 3.1 Pane placement

The update-channel selector lives inside Settings > Updates pane. It appears as a
standalone section 24 px (`space.6`) below any update-status content.

#### Section header

`overline` 11/14 weight 600, uppercase, +8 % tracking, `text_muted`: "UPDATE CHANNEL"

### 3.2 Radio group

Three mutually exclusive options arranged vertically. Each option is a single
interactive row.

#### Radio-row layout

| Property | Value | Source |
|---|---|---|
| Row height | 44 px | Touch-target minimum (look-and-feel §6); accommodates title + description |
| Row radius | `md` = 10 px | look-and-feel §7 |
| Padding | 12 px left, 12 px right | look-and-feel §6 `card_pad` |
| Row gap | 4 px (`space.1`) | Consistent with hardware-summary rows |
| Hover | `hover` token fill behind entire row | look-and-feel §4 |
| Keyboard focus | 2-colour ring inset, outer `focus_ring_outer`, inner `focus_ring_inner`, radius 9 px | focus-ring §2.2 |
| Selection indicator | 18 × 18 px radio circle, leading position, 12 px right margin to text block | Standard radio pattern |

#### Radio indicator states

| State | Outer circle | Inner dot | Source |
|---|---|---|---|
| Unselected | 2 px `border` stroke, no fill | Absent | look-and-feel §4 |
| Selected (current channel) | 2 px `accent` stroke, no fill | 10 px `accent` filled circle, centred | depth-text-glass-rev1 §3.2 (accent for selection markers) |
| Focused (keyboard) | 2-colour ring replaces outer stroke: outer `focus_ring_outer`, inner `focus_ring_inner` | Inner dot unchanged if selected | focus-ring §2.2 |
| Disabled | 40 % opacity on entire row | Same geometry | look-and-feel §4 |

The selected radio uses `aria-checked="true"` per rows.txt BL3340.

#### Text block (right of radio indicator)

| Element | Typography | Colour | Notes |
|---|---|---|---|
| Channel name | `headline` 13/20 weight 600 | `text_primary` | "Stable" / "Beta" / "Dev" |
| Description | `caption` 12/16 weight 400 | `text_secondary` | One-line explanation; truncates with ellipsis if needed |

Vertical arrangement within the 44 px row: channel name and description are stacked with 2 px gap, vertically centred.

#### Channel descriptions

| Channel | Description |
|---|---|
| Stable | "Tested releases. Recommended for most users." |
| Beta | "Pre-release candidates. May contain unresolved issues." |
| Dev | "Nightly builds. For development and testing only." |

### 3.3 Current-channel indication

The currently active channel's radio row receives:

- `aria-checked="true"` (rows.txt BL3340)
- The selected radio indicator (§3.2)
- A trailing "Current" chip: pill shape, height 18 px, horizontal padding 6 px, fill `accent` at 12 % opacity, label `caption` 12/16 weight 600 `text_action`. Positioned at the trailing edge of the row, 8 px from right padding.

The "Current" chip is non-interactive (no hover, no focus). It provides a secondary visual anchor beyond the radio indicator alone.

### 3.4 Leaving-Stable confirmation dialog

Triggered when the user selects Beta or Dev while Stable is the current channel.
Does **not** trigger when switching between Beta and Dev, or when returning to Stable.

#### Container

Identical to §1.2 (same dimensions, material, elevation, radius, motion). Content:

| Element | Content |
|---|---|
| Title | "Switch to {channel}?" |
| Body | "You are leaving the Stable channel. {channel} builds may be less reliable. You can switch back at any time." |
| Amount line | Omitted |
| Buttons | "Stay on Stable" (ghost, initial focus) / "Switch to {channel}" (accent fill, `accent_fg` label) |

{channel} is replaced with the target channel name ("Beta" or "Dev"). The confirm button uses `accent` fill (not `danger`) because channel switching is reversible and not destructive.

### 3.5 Immediate update check

Per rows.txt BL3340, selecting a channel triggers an immediate check for updates
within 1 second. During the check, a 12 × 12 px spinner glyph appears inline at the
trailing edge of the section header (8 px right of the overline text), rotating at
1 rev/s. Spinner colour: `text_muted`. Disappears when the check completes.

### 3.6 Motion summary (BL3340)

| Surface | Token | Duration | Easing | Property |
|---|---|---|---|---|
| Radio selection change | `instant` | 80 ms | crisp | Inner dot appear/disappear |
| Row hover fill | `fast` | 140 ms | standard | opacity |
| Leaving-Stable dialog enter | `slow` | 360 ms | standard | scale 0.96→1.0 + opacity |
| Leaving-Stable dialog exit | `instant` | 80 ms | standard | opacity |
| Spinner rotation | Continuous | 1 rev/s | linear | transform rotate |
| Reduced motion | — | 0 ms | — | All transitions instant; spinner static or absent |

No springs.

---

## 4. Token cross-reference (addendum)

| Token | Dark value | Light value | Used in | Source |
|---|---|---|---|---|
| `accent` | #3569BD | #3569BD | Filled buttons, radio selected, badge border | depth-text-glass-rev1 §3.2 |
| `accent_fg` | White | White | Filled-button labels | depth-text-glass-rev1 §3.2 |
| `accent_hover` | Theme-defined | Theme-defined | Button hover | look-and-feel §4 |
| `accent_press` | Theme-defined | Theme-defined | Button pressed | look-and-feel §4 |
| `text_action` | #5A9FD4 | #1B6AAF | Ghost labels, clickable version, badge label | depth-text-glass-rev1 §3.1 |
| `text_primary` | #F1F3F4 | #1A1D23 | Headlines, body | look-and-feel §5 |
| `text_secondary` | Theme-defined | Theme-defined | Descriptions, values | look-and-feel §5 |
| `text_muted` | Theme-defined | Theme-defined | Captions, build date, paths | look-and-feel §5 |
| `danger` | Theme-defined | Theme-defined | Delete button, delete-dialog confirm | look-and-feel §3.1 |
| `border` | Theme-defined | Theme-defined | Ghost borders, radio unselected | look-and-feel §2 |
| `hover` | Theme-defined | Theme-defined | Row/button hover fills | look-and-feel §4 |
| `selected` | Theme-defined | Theme-defined | Pressed fills | look-and-feel §4 |
| `focus_ring_outer` | #FFFFFF | #000000 | Keyboard focus outer | focus-ring §2.1 |
| `focus_ring_inner` | #0A1828 | #F0F4FA | Keyboard focus inner | focus-ring §2.1 |
| `material.popover` | Blur 18, sat 0.95, tint 0.68, noise 0.014 | Blur 18, sat 0.95, tint 0.74, noise 0.012 | All dialogs | depth-text-glass-rev1 §2.1 |
| `headline` | 13/20 w600 | 13/20 w600 | Button labels, channel names | look-and-feel §5 |
| `body` | 13/18 w400 | 13/18 w400 | Dialog body, row labels | look-and-feel §5 |
| `caption` | 12/16 w400 | 12/16 w400 | Metadata, descriptions, chips | look-and-feel §5 |
| `title1` | 22/28 w600 | 22/28 w600 | OS identity line | look-and-feel §5 |
| `title2` | 20/26 w600 | 20/26 w600 | Pane page title | look-and-feel §5 |
| `title3` | 18/24 w650 | 18/24 w650 | Dialog titles | look-and-feel §5 |
| `overline` | 11/14 w600 | 11/14 w600 | Section headers | look-and-feel §5 |
| `mono` | 12/18 w400 | 12/18 w400 | File paths | look-and-feel §5 |

`surface.elevated` is **not** listed and must not be used anywhere in this addendum.

---

## 5. Builder checklist

| Backlog | Item | Spec section | Acceptance |
|---|---|---|---|
| BL3338 | Clean Cache button: accent fill, headline label, correct spacing | §1.1 | Renders at row height; accent fill; 16 px gap from free-space figure |
| BL3338 | Clean-cache confirmation dialog: material, elevation, content, buttons | §1.2 | 400 px wide; popover glass; amount shown; Cancel initial focus; 2-colour focus rings |
| BL3338 | Large-files list: 5-column layout, top 10, > 100 MB filter | §1.3 | Correct columns; mono path; tabular-nums size; max 10 rows |
| BL3338 | Large-file action buttons: Reveal ghost, Delete danger-tinted | §1.3.2 | Correct colours; 24 px height; xs radius |
| BL3338 | Delete-file confirmation: danger confirm button | §1.3.3 | Danger fill on Delete; Cancel initial focus |
| BL3338 | All motion uses §9 tokens only, no springs | §1.4 | Verified durations |
| BL3339 | Version line: title1, clickable version in text_action | §2.2 | Copies to clipboard; toast appears |
| BL3339 | Update badge: pill, accent tint, fast appear | §2.2 | 140 ms entry; opens Updates pane on click |
| BL3339 | Hardware summary: 5 rows, icons, right-aligned values | §2.3 | All five rows present; graceful fallback for missing data |
| BL3339 | All motion uses §9 tokens only, no springs | §2.4 | Verified durations |
| BL3340 | Radio group: 44 px rows, stacked title+description | §3.2 | Three options; correct typography |
| BL3340 | Radio indicator: accent selected, border unselected | §3.2 | aria-checked set; 10 px inner dot |
| BL3340 | Current-channel chip | §3.3 | Pill, accent tint, text_action label, non-interactive |
| BL3340 | Leaving-Stable confirmation: accent confirm, ghost cancel | §3.4 | Only triggers Stable→Beta/Dev; Cancel initial focus |
| BL3340 | Immediate update check with spinner | §3.5 | Spinner appears in section header; disappears on completion |
| BL3340 | All motion uses §9 tokens only, no springs | §3.6 | Verified durations |
| All | No use of surface.elevated | §4 | Grep confirms zero occurrences |
| All | Focus rings use 2-colour outer+inner per focus-ring §2.2 | Throughout | Every interactive element verified |
| All | Reduced-motion: all durations 0 ms | §§1.4, 2.4, 3.6 | Verified |