# Sankasi OS — Installer Visual Spec Extension (BL3510, BL3511, BL3512)

Owner-approved visual contract for three installer rows not covered by `installer-and-notifications.md`. All values are exact logical pixels at scale 1; the compositor scales uniformly. Colours are token references from `sankasi-themes.json` (Obsidian Black dark theme is the render baseline). Never use literal hex in UI code.

All three screens share the installer window frame defined in `installer-and-notifications.md`: 800 × 600 px content area, `surface` background, 32 px horizontal padding (`space.8`), 24 px vertical padding (`space.6`). Title uses `title2` (20 px / 26 px, weight 600, `text_primary`). Footer is a 64 px tall bar pinned to the bottom with Back/Next buttons right-aligned, 12 px gap (`space.3`).

Motion uses only durations from `look-and-feel.md` §9: `instant` (80 ms), `fast` (140 ms), `base` (220 ms), `slow` (360 ms). No spring animations on any installer surface (`look-and-feel.md` §9: "No spring animations on shell surfaces"). Easing is `standard` cubic-bezier(0.2, 0.8, 0.2, 1) unless noted as `crisp` for press release.

Focus ring on all interactive elements uses the 2-colour ring per `focus-ring-and-rulings.md` §2.2: 1 px outer `focus_ring_opaque_outer` + 1 px inner `focus_ring_opaque_inner`, radius = element radius − 1 px (min 2 px), keyboard-only trigger, instant appearance.

---

## 1. BL3510 — Language Selection with Live Preview

### 1.1 Screen layout

Two-column layout inside the 800 × 600 content area (736 × 552 px usable after 32/24 px padding).

| Region | Width | Content |
|---|---|---|
| Language list (left) | 320 px | Search field + scrollable language rows |
| Preview pane (right) | Remaining (384 px) | Live preview of step text in hovered/selected language |

Separator: 1 px `divider` vertical line between columns, full height of usable area.

### 1.2 Search field

| Property | Value | Source |
|---|---|---|
| Position | Top of language list column, full 320 px width | Convention |
| Height | 36 px | `installer-and-notifications.md` §2.1 input height |
| Background | `surface` | `look-and-feel.md` §7 field convention |
| Border | 1 px `border` stroke | `look-and-feel.md` §7 field convention |
| Radius | `pill` (999 px) | `look-and-feel.md` §7 search field radius |
| Padding | 12 px horizontal (`space.3`), vertically centred | `look-and-feel.md` §6 |
| Placeholder | "Search languages…" in `text_muted`, `body` 13/18 | `look-and-feel.md` §5 |
| Leading icon | 18 × 18 px search glyph, `text_muted`, 8 px left inset | `look-and-feel.md` §2.2 search field convention |
| Focus ring | 2-colour ring per `focus-ring-and-rulings.md` §2.2 | Keyboard nav only |
| Auto-focus | Yes, on screen entry | `rows.txt` BL3510 implies immediate interaction |

### 1.3 Language list rows

Each row is 48 px tall (`row_compact` would be 26 px but two lines require more; 48 px accommodates native name + English subtitle without crowding). Rows stack with 0 px gap; dividers separate them.

| Element | Size / Style | Source |
|---|---|---|
| Row height | 48 px | Two-line content requirement |
| Row width | Full 320 px minus 16 px horizontal padding (8 px each side) | `look-and-feel.md` §6 |
| Native name | `headline` 13/20 w600, `text_primary`, left-aligned, baseline at y=18 from row top | `look-and-feel.md` §5 headline role |
| English name | `caption` 12/16, `text_secondary`, below native name, 2 px gap, baseline at y=36 | `look-and-feel.md` §5 caption role; `rows.txt` BL3510 ("native-language name with English name") |
| Selected marker | 2 px `accent` left-edge bar, full row height, flush left | `look-and-feel.md` §4 persistent selection pattern |
| Selected fill | Opaque `selected` surface behind entire row | `look-and-feel.md` §4 persistent selection |
| Hover fill | `hover` token behind row, radius `md` (10 px) | `look-and-feel.md` §4 hover state |
| Focus ring | 2-colour ring per `focus-ring-and-rulings.md` §2.2, inset, radius `md` − 1 px = 9 px | Keyboard nav only |
| Row divider | 1 px `divider`, full width minus 16 px padding, below each row except last | `look-and-feel.md` §6 |

List scrolls vertically if > 10 rows visible (480 px available height ÷ 48 px = 10 rows). Scrollbar follows `look-and-feel.md` §7 scrollbar thumb conventions (radius `sm`, 6 px wide).

### 1.4 Live preview pane

The preview pane shows how the current installer step text renders in the hovered or selected language. It updates within `base` (220 ms) per `look-and-feel.md` §9 when selection changes, and within `fast` (140 ms) on hover.

| Property | Value | Source |
|---|---|---|
| Background | `surface.inset` — **not** a valid token; use `surface` with 1 px inset `border` to simulate inset appearance | `rows.txt` BL3510 references `surface.inset`; corrected to valid token set |
| Radius | `lg` (14 px) | `look-and-feel.md` §7 card radius |
| Padding | 20 px all sides (`space.5`) | `look-and-feel.md` §6 |
| Height | 48 px minimum for preview text area; expands to fit content up to 200 px | `rows.txt` BL3510 ("preview area 48 px tall") |
| Preview label | "Preview" — `overline` 11/14 w600, uppercase, +8% tracking, `text_muted`, top of pane | `look-and-feel.md` §5 overline role |
| Preview text | Sample greeting in selected language: `title3` 18/24 w650, `text_primary`, 12 px below label (`space.3`) | `rows.txt` BL3510 ("sample greeting") |
| RTL handling | When Arabic, Urdu, or Hebrew is selected/hovered, preview pane mirrors: text right-aligned, padding preserved | `look-and-feel.md` §11 RTL layout mirrored |
| Transition | Cross-fade opacity over `base` (220 ms) standard ease on selection change; `fast` (140 ms) on hover | `look-and-feel.md` §9 base/fast durations |
| Empty state | When no language matches search, preview pane shows "No languages found" in `body` 13/18, `text_muted`, centred | Convention |

**Correction on `surface.inset`:** The prompt states "`surface.elevated`, `surface.interactive` and `surface.overlay` are NOT tokens." By extension, `surface.inset` referenced in `rows.txt` BL3510 is also not a valid token. The preview pane uses `surface` background with a 1 px `border` stroke at `border` token colour to create a visually recessed appearance consistent with the flat design system. Depth comes from the border definition, not from an invalid surface token.

### 1.5 Motion summary

| Trigger | Duration | Easing | Source |
|---|---|---|---|
| Language selection change → UI relabel | 220 ms (`base`) | Standard | `look-and-feel.md` §9; `rows.txt` BL3510 |
| Language hover → preview update | 140 ms (`fast`) | Standard | `look-and-feel.md` §9 |
| Preview text cross-fade | Matches above | Standard | `look-and-feel.md` §9 |
| Search field focus ring | Instant | — | `focus-ring-and-rulings.md` §2.2 |
| Row hover fill | 140 ms (`fast`) | Standard | `look-and-feel.md` §4 |
| Row press feedback | 80 ms (`instant`) | Crisp | `look-and-feel.md` §4 |

---

## 2. BL3511 — Keyboard Layout Preview

### 2.1 Screen layout

Single centred column, 600 px max-width, vertically centred in the 800 × 600 content area. Elements stack top-to-bottom with specified gaps.

### 2.2 Layout variant selector

Above the keyboard diagram, a dropdown or segmented control selects the keyboard layout variant.

| Property | Value | Source |
|---|---|---|
| Label | "Keyboard Layout" — `headline` 13/20 w600, `text_primary`, left-aligned | `rows.txt` BL3511 ("selected layout name in headline 13 px w600 above diagram") |
| Variant list | Dropdown below label, full 600 px width, 36 px height | Consistent with input field height |
| Dropdown style | `surface` background, 1 px `border`, radius `md` (10 px), trailing chevron-down 18 px | `look-and-feel.md` §7 field convention |
| Variant names | Listed as native name + English name in parentheses, e.g., "Deutsch (QWERTZ)" | Consistent with BL3510 language naming |
| Focus ring | 2-colour ring per `focus-ring-and-rulings.md` §2.2 | Keyboard nav only |

### 2.3 Visual keyboard diagram

| Property | Value | Source |
|---|---|---|
| Dimensions | 300 × 100 px | `rows.txt` BL3511 verbatim |
| Position | Centred horizontally, 12 px below variant selector (`space.3`) | Spacing convention |
| Background | `surface` with 1 px `border`, radius `lg` (14 px) | Card treatment per `look-and-feel.md` §7 |
| Key size | 18 × 18 px nominal for alphanumeric keys | Derived from 300 px width ÷ ~15 keys per row with gaps |
| Key gap | 2 px horizontal and vertical | Tight packing for legibility at small scale |
| Key radius | `xs` (4 px) | `look-and-feel.md` §7 smallest radius for small controls |
| Legend type | Single character, `mono` 12/18, `text_primary`, centred in key | `look-and-feel.md` §5 mono role for key labels |
| Resting key | `surface` fill, 1 px `border` stroke | Flat, no gloss per owner rules |
| Pressed/highlighted key | `accent` fill, `accent_fg` legend, no border | `look-and-feel.md` §4 primary action pattern |
| Highlight transition | `instant` (80 ms) snap | `look-and-feel.md` §9; `rows.txt` BL3511 ("key highlight at instant (80 ms)") |
| Physical keypress mapping | Diagram highlights the key corresponding to the physical scancode, not the character produced | `rows.txt` BL3511 ("pressed-key highlight on physical keypress") |
| Missing layout fallback | If no SVG bundle exists for the selected layout, replace diagram with `body` 13/18 `text_secondary` text: "Visual preview not available for this layout." centred in the 300 × 100 area | `rows.txt` BL3511 design decision |

Key rows follow standard QWERTY/QWERTZ/AZERTY/etc. stagger. Modifier keys (Shift, Ctrl, Alt, Space) are wider: Shift 36 px, Space 108 px, others 28 px. All dimensions maintain the 2 px gap.

### 2.4 Test typing area

Below the keyboard diagram, a text input field lets the user verify the selected layout produces correct characters.

| Property | Value | Source |
|---|---|---|
| Label | "Test your keyboard" — `caption` 12/16, `text_secondary`, left-aligned, 16 px below diagram (`space.4`) | Convention |
| Field height | 36 px | `installer-and-notifications.md` §2.1 input height |
| Field width | Full 600 px | Aligned to column |
| Background | `surface` | `look-and-feel.md` §7 field convention |
| Border | 1 px `border` stroke | `look-and-feel.md` §7 field convention |
| Radius | `md` (10 px) | `look-and-feel.md` §7 field radius |
| Padding | 12 px horizontal (`space.3`) | `look-and-feel.md` §6 |
| Placeholder | "Type here to test…" in `text_muted`, `body` 13/18 | Convention |
| Focus ring | 2-colour ring per `focus-ring-and-rulings.md` §2.2 | Keyboard nav only |
| Input behaviour | Accepts typed characters using the selected layout mapping; updates within 1 frame of key event | `rows.txt` BL3511 |

### 2.5 Motion summary

| Trigger | Duration | Easing | Source |
|---|---|---|---|
| Key highlight on press | 80 ms (`instant`) | Crisp | `look-and-feel.md` §9; `rows.txt` BL3511 |
| Key un-highlight on release | 80 ms (`instant`) | Crisp | `look-and-feel.md` §9 |
| Layout variant change → diagram update | 80 ms (`instant`) | Snap | `look-and-feel.md` §9 state-snap |
| Dropdown open/close | 140 ms (`fast`) | Standard | `look-and-feel.md` §9 popover timing |
| Test field focus ring | Instant | — | `focus-ring-and-rulings.md` §2.2 |

---

## 3. BL3512 — Passphrase Strength Meter & Show/Hide Toggle

### 3.1 Relationship to existing password strength meter

This screen reuses the three-segment meter defined in `installer-and-notifications.md` §2.3 for user creation. The passphrase step applies the same heuristic and visual treatment. This section specifies only the additions and differences: the show/hide toggle, the confirm-field mismatch state, and the caption.

### 3.2 Form layout

Centred column, 400 px max-width, vertically centred. Fields stack with 16 px gap (`space.4`).

| Field | Label | Input height | Notes |
|---|---|---|---|
| Passphrase | `body` 13/18 `text_secondary` above, 4 px gap | 36 px | Masked input; strength meter below |
| Confirm Passphrase | Same label style | 36 px | Match validation; mismatch state below |

Input field style: `surface` background, 1 px `border` stroke, radius `md` (10 px), 12 px horizontal padding (`space.3`). Focus: 2-colour ring per `focus-ring-and-rulings.md` §2.2.

### 3.3 Three-segment strength meter

Identical to `installer-and-notifications.md` §2.3. Repeated here for completeness.

| Property | Value | Source |
|---|---|---|
| Total width | Matches passphrase field width (400 px max) | Aligned to form column |
| Segment height | 4 px | Thin indicator |
| Segment gap | 4 px (`space.1`) | `look-and-feel.md` §6 |
| Segment radius | `pill` (999 px) | `look-and-feel.md` §7 |
| Segment widths | Equal thirds: each = (field_width − 2 × 4) / 3 | Three equal segments |

#### Segment colours by strength level

| Level | Segments lit | Lit colour | Unlit colour | Label | Source |
|---|---|---|---|---|---|
| Weak | 1 of 3 | `danger` | `border` at 40% alpha | "Weak" in `danger` | `installer-and-notifications.md` §2.3 |
| Fair | 2 of 3 | `warning` | `border` at 40% alpha | "Fair" in `warning` | `installer-and-notifications.md` §2.3 |
| Strong | 3 of 3 | `success` | n/a | "Strong" in `success` | `installer-and-notifications.md` §2.3 |

Label position: 8 px right of meter (`space.2`), vertically centred, `caption` 12/16. Transition: `instant` (80 ms) snap, no interpolation (`look-and-feel.md` §9).

Minimum length enforcement: 8 characters. Below 8 chars, the meter stays empty (no segments lit) and the inline caption (§3.6) shows the minimum-length error.

### 3.4 Show/hide passphrase toggle

An eye-icon button inside the passphrase field reveals or masks the text.

| Property | Value | Source |
|---|---|---|
| Icon set | `./icons/eye.svg` (visible state) and `./icons/eye-off.svg` (hidden state) | Prompt specification |
| Icon size | 24 × 24 px line set | Prompt specification |
| Stroke | 1.5 px, round caps, round joins, `currentColor` | Prompt specification |
| Button position | Right-aligned inside passphrase field, 8 px from right edge, vertically centred | Convention for inline field actions |
| Hit target | 28 × 28 px minimum per `look-and-feel.md` §6 pointer target | Ensures clickable area meets minimum |
| Colour | `text_secondary` at rest; `text_primary` on hover | Consistent with secondary action hierarchy |
| Toggle behaviour | Click toggles passphrase visibility; icon swaps between `eye.svg` and `eye-off.svg` | `rows.txt` BL3512 |
| Transition | `instant` (80 ms) icon swap + text reveal/mask | `look-and-feel.md` §9; `rows.txt` BL3512 ("Show passphrase toggle reveals text with instant (80 ms)") |
| Focus ring | 2-colour ring per `focus-ring-and-rulings.md` §2.2, radius = 28/2 − 1 = 13 px (or `md` − 1 = 9 px if using field-radius convention) | Keyboard nav only |
| State persistence | Toggle state is independent for passphrase and confirm fields | Convention |

### 3.5 Confirm-field mismatch state

When the confirm-passphrase field value does not match the passphrase field value, an inline error appears.

| Property | Value | Source |
|---|---|---|
| Trigger | Real-time on confirm-field input change (within 1 frame) | Consistent with `installer-and-notifications.md` §2.2 inline error pattern |
| Position | Directly below confirm-passphrase field, 4 px gap (`space.1`) | `look-and-feel.md` §6 |
| Text role | `caption` 12/16 | `look-and-feel.md` §5 |
| Colour | `danger` token | Consistent with `installer-and-notifications.md` §2.2 error colour |
| Icon | 12 × 12 px circle-exclamation, `danger`, inline left of text, 4 px gap | Status-never-colour-alone rule (`look-and-feel.md` §11) |
| Animation | Fade in over `instant` (80 ms) | `look-and-feel.md` §9 |
| Dismissal | Clears within 1 frame of matching input | Consistent with §2.2 dismissal |
| Example text | "Passphrases do not match" | Derived from `rows.txt` BL3512 mismatch requirement |

The confirm field's border also changes to `danger` at full opacity when mismatch is active, replacing the default `border` stroke. This provides a second non-colour signal (border weight change is perceptible even without colour vision, combined with the icon+text caption).

### 3.6 Caption

Below the strength meter (and above the confirm field), a caption provides context about passphrase requirements.

| Property | Value | Source |
|---|---|---|
| Position | 8 px below meter (`space.2`), left-aligned to form column | Spacing convention |
| Text role | `caption` 12/16 | `look-and-feel.md` §5 |
| Colour | `text_secondary` | Secondary information |
| Default text | "Use at least 8 characters. Longer passphrases are stronger." | `rows.txt` BL3512 minimum 8 chars |
| Error override | When passphrase < 8 chars, caption text changes to "Minimum 8 characters required" in `danger` colour, with the 12 × 12 circle-exclamation icon inline left | Consistent with §3.5 mismatch pattern |
| Transition | Text swap with `instant` (80 ms) fade | `look-and-feel.md` §9 |

### 3.7 Motion summary

| Trigger | Duration | Easing | Source |
|---|---|---|---|
| Strength level change | 80 ms (`instant`) | Snap | `look-and-feel.md` §9; `installer-and-notifications.md` §2.3 |
| Show/hide toggle | 80 ms (`instant`) | Snap | `look-and-feel.md` §9; `rows.txt` BL3512 |
| Mismatch error appear/disappear | 80 ms (`instant`) | Fade | `look-and-feel.md` §9 |
| Caption error override | 80 ms (`instant`) | Fade | `look-and-feel.md` §9 |
| Field focus ring | Instant | — | `focus-ring-and-rulings.md` §2.2 |
| Toggle button hover | 140 ms (`fast`) | Standard | `look-and-feel.md` §4 |

---

## Appendix A — Token cross-reference

| Token | Used in | Defined in |
|---|---|---|
| `danger` | BL3512 Weak meter, mismatch caption, min-length caption | `sankasi-themes.json` |
| `warning` | BL3512 Fair meter | `sankasi-themes.json` |
| `success` | BL3512 Strong meter | `sankasi-themes.json` |
| `accent` | BL3510 selected marker, BL3511 pressed key | `sankasi-themes.json` |
| `accent_fg` | BL3511 pressed key legend | `sankasi-themes.json` |
| `text_primary` | All primary labels, key legends | `sankasi-themes.json` |
| `text_secondary` | Subtitles, captions, toggle icon rest | `sankasi-themes.json` |
| `text_muted` | Placeholders, overlines, inactive elements | `sankasi-themes.json` |
| `text_action` | Not used directly in these screens; available for ghost buttons | `depth-text-glass-rev1.md` §3.1 |
| `border` | Field strokes, meter unlit, dividers, key borders | `sankasi-themes.json` |
| `divider` | Row separators, column separator | `sankasi-themes.json` |
| `surface` | All pane/field/card backgrounds | `sankasi-themes.json` |
| `hover` | Row hover, button hover | `sankasi-themes.json` |
| `selected` | Persistent selection fill | `sankasi-themes.json` |
| `focus_ring_opaque_outer` | All keyboard-focused elements (outer) | `focus-ring-and-rulings.md` §2.1 |
| `focus_ring_opaque_inner` | All keyboard-focused elements (inner) | `focus-ring-and-rulings.md` §2.1 |

**Invalid tokens explicitly excluded:** `surface.elevated`, `surface.interactive`, `surface.overlay`, `surface.inset` are NOT valid tokens. Any reference to these in backlog rows is corrected to `surface` with appropriate border/shadow treatment.

## Appendix B — Builder verification matrix

| BL | Criterion | Spec section | Pass condition |
|---|---|---|---|
| BL3510 | Native name + English name per row | §1.3 | Two-line row with headline + caption |
| BL3510 | Preview updates within 220±30 ms on selection | §1.4 | Base duration cross-fade |
| BL3510 | Japanese selection shows Japanese greeting | §1.4 | Preview text renders correctly |
| BL3510 | Arabic selection applies RTL layout | §1.4 | Preview pane mirrors |
| BL3510 | Search field filters list | §1.2 | Pill-radius search with leading icon |
| BL3511 | Diagram 300 × 100 px | §2.3 | Exact dimensions |
| BL3511 | Key highlight at instant (80 ms) | §2.3 | Instant snap on press |
| BL3511 | Dvorak Q-key highlights apostrophe position | §2.3 | Physical scancode mapping |
| BL3511 | Test field accepts mapped input | §2.4 | Correct character within 1 frame |
| BL3511 | Fallback text when SVG missing | §2.3 | Body text replaces diagram |
| BL3512 | Three-segment meter matches §2.3 colours | §3.3 | danger/warning/success tokens |
| BL3512 | 6-char passphrase shows Weak + error | §3.3, §3.6 | 1 segment lit, danger caption |
| BL3512 | 12-char mixed shows Strong | §3.3 | 3 segments lit, success label |
| BL3512 | Show toggle reveals text within 80 ms | §3.4 | Instant transition |
| BL3512 | Eye icons use 1.5 px stroke, round caps, currentColor | §3.4 | SVG spec compliance |
| BL3512 | Confirm mismatch shows danger caption | §3.5 | Icon + text, danger border |
| BL3512 | Min 8 chars enforced with inline danger caption | §3.6 | Caption overrides below meter |