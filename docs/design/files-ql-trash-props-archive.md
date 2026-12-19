# Sankasi OS Files — Visual Spec for BL2631–BL2635

Owner-approved visual contract for five Files backlog rows. All values are exact
logical pixels at scale factor 1 (compositor multiplies by output scale). All
colours are token references from `sankasi-themes.json`; never use literal hex in
UI code. Dark theme (Obsidian Black) is the factory default.

---

## 0. Shared tokens and rules

| Token / rule | Value | Source |
|---|---|---|
| Body text | 13 px / 18 px line-height, weight 400 | look-and-feel §5 |
| Headline | 13 px / 20 px, weight 600 | look-and-feel §5 |
| Caption | 12 px / 16 px, weight 400 | look-and-feel §5 |
| Mono | 12 px / 18 px, weight 400 | look-and-feel §5 |
| Overline | 11 px / 14 px, weight 600, +8 % tracking | look-and-feel §5 |
| Radius xs | 4 px | look-and-feel §7 |
| Radius sm | 6 px | look-and-feel §7 |
| Radius md | 10 px | look-and-feel §7 |
| Radius lg | 14 px | look-and-feel §7 |
| Radius xl | 20 px | look-and-feel §7 |
| Radius pill | 999 px | look-and-feel §7 |
| Space.1 | 4 px | look-and-feel §6 |
| Space.2 | 8 px | look-and-feel §6 |
| Space.3 | 12 px | look-and-feel §6 |
| Space.4 | 16 px | look-and-feel §6 |
| Space.5 | 20 px | look-and-feel §6 |
| Space.6 | 24 px | look-and-feel §6 |
| Row height | 28 px | look-and-feel §6 |
| Row compact | 26 px | look-and-feel §6 |
| Elevation e2 | 1/2/0.36, 6/14/0.26 | look-and-feel §8 |
| Elevation e4 | 1/2/0.22, 4/8/0.16, 16/32/0.30, 40/80/0.32 | look-and-feel §8 |
| Focus ring | 2-colour: 1 px outer (`focus_ring_outer`) + 1 px inner (`focus_ring_inner`), inset, radius = element radius − 1 px (min 2 px) | focus-ring-and-rulings §2.2 |
| Hover fill | `hover` token, 140 ms standard ease | look-and-feel §4 |
| Pressed fill | `selected` token, instant (80 ms) crisp | look-and-feel §4 |
| Disabled | 40 % opacity, no hover/focus | look-and-feel §4 |
| Motion fast | 140 ms standard ease | look-and-feel §9 |
| Motion slow | 360 ms standard ease | look-and-feel §9 |
| Glass popover | blur 18 px, sat 0.95, tint α 0.68 dark / 0.74 light, noise α 0.014 dark / 0.012 light luminance-only | depth-text-glass-rev1 §2.1, §1.1 |
| Text contrast | ≥ 4.5:1 body on surface | look-and-feel §5 |
| Pointer target min | 28 × 28 px | look-and-feel §6 |

### Syntax token colours (dark / light)

These extend the existing text tokens for code preview. All must pass ≥ 4.5:1
against their respective pane backgrounds. Values below are token names; hex
fallbacks are provided for mockup rendering only.

| Token | Dark hex | Light hex | Role |
|---|---|---|---|
| `syntax_keyword` | `#C792EA` | `#7B3FA0` | Language keywords, control flow |
| `syntax_string` | `#C3E88D` | `#2E7D32` | String literals |
| `syntax_comment` | `#676E95` | `#78848E` | Comments (italic optional) |
| `syntax_number` | `#F78C6C` | `#C62828` | Numeric literals |
| `syntax_function` | `#82AAFF` | `#1565C0` | Function/method calls |
| `syntax_type` | `#FFCB6B` | `#B8860B` | Type names, classes |
| `syntax_json_key` | `#89DDFF` | `#00838F` | JSON object keys |
| `syntax_gutter` | `#2A2D35` | `#E8EAED` | Gutter background |
| `syntax_line_number` | `#4A4E5A` | `#9AA0A6` | Line numbers |

---

## 1. BL2631 — Quick Look overlay

### 1.1 Container

- **Size:** 80 % of viewport width and height, centred. At 1920 × 1080 logical:
  1536 × 864 px. Minimum 640 × 480 px.
- **Radius:** `xl` (20 px). Squircle smoothing 0.6. (look-and-feel §7)
- **Elevation:** e4. (look-and-feel §8)
- **Background:** `material.popover` glass — blur 18 px, sat 0.95, tint α 0.68
  dark / 0.74 light, luminance-only noise α 0.014 / 0.012. (depth-text-glass-rev1 §2.1, §1.1)
- **Backdrop dim:** Full-screen scrim behind the overlay using `surface` at 60 %
  opacity dark / 50 % light. No additional blur on the scrim.
- **Coordinator note:** client-side blur unavailable; compositor blur-behind is a follow-up. Until then the overlay is drawn as a 94 % `surface` fill.
- **Entry animation:** Scale 0.96 → 1.0 + opacity 0 → 1 over 360 ms standard
  ease. (look-and-feel §9)
- **Keyboard trigger:** Space opens when a file is focused in any Files view.
  Esc closes. Alt+I moves focus to the inspector/preview pane (replaces the
  previous inline preview behaviour).

### 1.2 Header bar

- **Height:** 44 px. Bottom edge: 1 px `divider` at 40 % opacity.
- **Left:** File name in `headline` (13 px / 20 px, weight 600), `text_primary`.
  Truncates with ellipsis at available width minus close button. Left padding
  `space.4` (16 px).
- **Right:** Close button — 28 × 28 px hit target, 18 × 18 px × icon,
  `text_secondary`, hover `hover` fill radius `sm` (6 px). Right padding
  `space.4` (16 px). (look-and-feel §4, §6, §7)

### 1.3 Content area

Content fills the remaining height below the header, with `space.4` (16 px)
padding on all sides.

#### Image / PDF frame

- Rendered content is centred and fit within the content area, maintaining
  aspect ratio. Max rendered size: content area minus 32 px padding.
- Frame: 1 px `border` stroke, radius `md` (10 px). No shadow on the frame
  itself (elevation comes from the overlay container).
- PDF pages render with a subtle drop shadow e1 (1/1/0.12, 2/6/0.08) to lift
  the page off the glass. (look-and-feel §8)

#### Spinner placeholder

- Shown while content loads or generates.
- Spinner: 32 × 32 px, 3 px stroke, `accent` colour, rotating at 1 rev/s.
- Label below spinner: "Loading…" in `caption` (12 px), `text_muted`, 8 px gap.
- Centred in content area.

#### Video play-button overlay

- Semi-transparent circle: 64 × 64 px, `surface` at 70 % opacity, radius pill.
- Play triangle: 24 × 24 px, white, offset 2 px right for optical centre.
- Hover: circle becomes `accent` at 80 % opacity, triangle stays white.
- Centred over video thumbnail.

#### Binary / unsupported state

- Icon: 48 × 48 px generic document icon, `text_muted`.
- Primary label: "Preview not available" in `headline`, `text_primary`.
- Secondary label: File type and size in `caption`, `text_muted`, e.g.
  "Binary · 14.2 MB".
- Action button: "Open with…" ghost button, `text_action` label, `border`
  stroke, radius `md`, height 28 px, padding 0 12 px. (depth-text-glass-rev1 §3)
- Stack centred vertically and horizontally, 8 px gap between elements.

### 1.4 Code preview syntax colours

- Font: `mono` (12 px / 18 px). Tabular lining figures for line numbers.
- Gutter: `syntax_gutter` background, 48 px wide, right-aligned line numbers
  in `syntax_line_number`, 8 px right padding.
- Token colours per §0 table above.
- Current line highlight: `hover` token at 30 % opacity, full width.
- No background tint on the code pane itself; it inherits the overlay glass.

---

## 2. BL2632 — Trash view

### 2.1 Column layout

Trash uses the standard list/details view with three fixed columns:

| Column | Width | Alignment | Content |
|---|---|---|---|
| Deleted | 140 px | Left | Relative time ("2 hours ago") or absolute date for > 7 days. `body` 13 px, `text_primary`. |
| Original location | Flex (min 200 px) | Left | Truncated path with ellipsis at start ("/…/Projects/Atlas"). `body` 13 px, `text_secondary`. Tooltip on hover shows full original path after 400 ms delay. |
| Size | 80 px | Right | Human-readable size, tabular-nums. `body` 13 px, `text_primary`. |

Column headers: `overline` (11 px, weight 600, +8 % tracking), `text_muted`,
uppercase. Height 28 px. Sortable by click. (look-and-feel §5, §6)

### 2.2 Row styling

- Row height: `row` (28 px). (look-and-feel §6)
- Hover: `hover` fill, radius 0 (full-width row inside list).
- Selection: `selected` fill, left accent marker 3 px wide.
- Restore action: available via context menu and toolbar; not inline in the row.

### 2.3 Auto-empty selector

Located in the Files Preferences sheet (§2.4). Presented as a labelled dropdown:

- Label: "Automatically empty Trash" in `body`, `text_primary`.
- Dropdown: 200 px wide, height 28 px, radius `md` (10 px), `border` stroke.
- Options: Never · After 7 days · After 30 days · On logout.
- Default: Never.
- Caption below: "Files older than the selected period are permanently deleted."
  in `caption`, `text_muted`.

### 2.4 Files Preferences sheet

> Coordinator note (A6, 29 Nov): the sheet's four sections do not fit 480 x 400 with one control per row, so Views, Thumbnails and Privacy put two controls on one 28 px row (radios + Hidden files switch; slider + Remote files switch; Clear search history + Indexing scope link). Accepted by the coordinator; design to confirm. The Large thumbnail size draws the grid tile, thumbnail and icon at 1.5x (the spec gives no tile sizes); design to confirm. The Indexing link opens Settings > Privacy & Security (Settings has no Search pane). The auto-empty default is Never; Settings' Trash row defaults to Never too.

Opened from the app menu (☰ → Preferences). This is the first Files preferences
surface; it establishes the pattern for future settings.

- **Container:** Sheet style, 480 × 400 px, radius `xl` (20 px), elevation e4,
  `surface` background (opaque, not glass — preferences are read-heavy and
  benefit from solid contrast). (look-and-feel §7, §8)
- **Title:** "Files Preferences" in `title3` (18 px / 24 px, weight 650),
  `text_primary`, left-aligned, 20 px top padding, 20 px left padding.
- **Sections:** Separated by `space.6` (24 px) vertical gap. Each section has an
  `overline` header.
- **Section 1 — Trash:** Contains the auto-empty selector (§2.3).
- **Section 2 — Views:** Default view mode (List / Grid / Details) radio group.
  Show hidden files toggle (40 × 22 px switch per look-and-feel §Controls).
- **Section 3 — Thumbnails:** Thumbnail size slider (Small / Medium / Large),
  200 px wide. Generate thumbnails for remote files toggle.
- **Section 4 — Privacy:** Clear search history button (ghost, `text_action`).
  Indexing scope link to Search settings.
- **Footer:** Close button, right-aligned, `headline` label, 28 px height,
  radius `md`. 16 px bottom padding, 20 px right padding.

All controls use standard focus rings (§0) and spacing tokens. The sheet is
modal over the Files window but does not block other apps.

---

## 3. BL2633 — Properties dialog

> Coordinator note (A6, 29 Nov): the General tab keeps the lines the dialog already had (data classification and its Change action, warnings, volume) after Accessed, in that priority, only where the 480 px height leaves room above the permission grid; the rest stay in the screen-reader tree. The Name field has Left, Right, Home, End, Shift selection, Ctrl+A, Backspace and Delete. The Location tooltip uses the Trash's 400 ms popover. Design to confirm.

### 3.1 Container

- **Size:** 400 × 480 px fixed. (Backlog requirement.)
- **Radius:** `xl` (20 px). Squircle smoothing 0.6. (look-and-feel §7)
- **Elevation:** e4. (look-and-feel §8)
- **Background:** `surface` (opaque). Dialogs with dense text and form controls
  use opaque backgrounds for reliable contrast.
- **Padding:** `space.5` (20 px) all sides.

### 3.2 Tab bar

- Two tabs: General · Open With.
- Tab height: 32 px. Active tab: `selected` fill, `text_primary` label, 2 px
  `accent` bottom border. Inactive tab: transparent fill, `text_secondary`
  label. (look-and-feel §4)
- Tab label: `headline` (13 px / 20 px, weight 600).
- Tab bar bottom edge: 1 px `divider`.

### 3.3 General tab

Vertical stack of property rows, 8 px gap between rows. Labels are `caption`
(12 px), `text_muted`, 100 px wide, right-aligned. Values are `body` (13 px),
`text_primary`, left-aligned, flex-fill.

| Row | Label | Value format |
|---|---|---|
| Name | Editable text field, 28 px height, radius `md`, `border` stroke. Focus: 2-colour ring. Filename without extension is selected by default on open. |
| Kind | Read-only. E.g. "PDF Document", "Folder", "Symbolic Link". `text_secondary`. |
| Size | Exact bytes (tabular-nums) + human-readable in parentheses. E.g. "2,516,582 bytes (2.4 MB)". Folders show "—" with a calculate button (spinner replaces value during calculation). |
| Location | Read-only path, truncated with leading ellipsis. Tooltip shows full path. `mono` 12 px. |
| Link target | Shown only for symlinks (BL10064; was "Symlink target"). `body` 13 pt, `primary`, selectable text with 12 px padding around the value column; "Open Original" when the target exists, a labelled "⚠ Unavailable" when it does not. |
| Created | ISO 8601: `2026-11-29T14:32:00+05:30`. `mono` 12 px. |
| Modified | ISO 8601. Same style. |
| Accessed | ISO 8601. Same style. |

**Permissions checkbox grid** (below the property rows, separated by `space.4`):

- Section label: `overline` "Permissions".
- 3 × 3 grid: Owner / Group / Others (columns) × Read / Write / Execute (rows).
- Checkbox: 16 × 16 px, radius `xs` (4 px), `border` stroke unchecked,
  `accent` fill checked with white checkmark. (look-and-feel §7)
- Grid labels: `caption`, `text_secondary`.
- Disabled checkboxes (e.g. non-owner editing owner bits): 40 % opacity.

**Directory size spinner:** When a folder is selected, the Size row shows a
circular indeterminate spinner (16 × 16 px, 2 px stroke, `accent`) until the
recursive size calculation completes. The spinner replaces the "—" text.

### 3.4 Open With tab

- List of recommended applications, each row 36 px height: 24 × 24 px app icon,
  app name `body`, trailing "Default" badge (`caption`, `accent` text) if
  currently default.
- Selected row: `selected` fill.
- "Set Default" button: primary filled button, `accent` fill, `accent_fg`
  label, 28 px height, radius `md`, right-aligned below the list. Disabled
  when the selected app is already the default. (look-and-feel §4)
- "Choose another app…" link: `text_action`, below the button.

---

## 4. BL2634 / BL2635 — Compress and Extract

### 4.1 Compression status bar

Appears at the bottom of the Files window during compression operations.

- **Height:** 32 px. Background: `surface` at e1 elevation.
- **Layout (left to right):**
  - Filename: `body` 13 px, `text_primary`, truncated with trailing ellipsis,
    max 200 px.
  - Percentage: `body` 13 px, tabular-nums, `text_primary`, 8 px right margin.
  - Elapsed time: `caption` 12 px, `text_muted`, e.g. "0:12".
  - Spacer (flex).
  - Cancel button: 28 × 28 px hit target, × icon, `text_secondary`, hover
    `hover` fill.
- **Progress bar:** 4 px tall, full width at the very top of the status bar,
  radius `xs` (4 px). Fill: `accent`. Track: `border`. (look-and-feel §7)

### 4.2 Format selector in context menu

In the right-click context menu under "Compress":

- Submenu title: "Compress as…" with trailing chevron.
- Options: .zip · .tar.gz · .tar.xz · .7z · .tar.zst.
- Each option: 32 px row height, 12 px left padding, format name `body`,
  trailing size estimate `caption` `text_muted` if pre-calculated.
- Radio indicator: filled circle 8 px, `accent`, left of label for the
  currently selected format. Default: .zip.
- Separator before "Compress here" action row.

### 4.3 Completion toast

- **Container:** Toast notification, elevation e3, radius `lg` (14 px),
  `material.notification` glass (blur 18 px, sat 0.95, tint α 0.68 / 0.74,
  noise α 0.014 / 0.012). (depth-text-glass-rev1 §2.1, §1.1)
- **Size:** Auto-width, max 360 px, min 240 px. Padding `space.3` (12 px).
- **Content:** Checkmark icon 18 px `success` colour, label "Archive created"
  `headline`, filename `caption` `text_secondary`.
- **Action button:** "Open Folder" ghost button, `text_action` label, right-
  aligned, 28 px height. (depth-text-glass-rev1 §3)
- **Duration:** 4 seconds, then auto-dismiss. Dismiss on click.
- **Position:** Bottom-right of screen, 16 px from edges.

### 4.4 Extract file list

Shown inside the extract confirmation dialog before extraction begins.

- **Container:** Embedded list within the dialog, max-height 240 px, scrollable.
- **Row height:** `row_compact` (26 px). (look-and-feel §6)
- **Disclosure triangle:** 12 × 12 px, `text_muted`, rotates 90° on expand.
  4 px left padding, 8 px gap to filename.
- **Filename:** `body` 13 px, `text_primary`. Nested items indented 16 px per
  level.
- **Size:** Right-aligned, `caption` 12 px, `text_muted`, tabular-nums.
- **Checkbox:** 16 × 16 px, radius `xs`, allows selective extraction. Default:
  all checked.

### 4.5 Password dialog

For encrypted archives.

- **Container:** Alert-style dialog, 360 × 200 px, radius `xl` (20 px),
  elevation e4, `surface` background.
- **Title:** "Enter Password" in `title3` (18 px / 24 px, weight 650).
- **Password field:** 28 px height, radius `md`, `border` stroke. Monospace
  dots when hidden. Focus: 2-colour ring.
- **Visibility toggle:** 18 × 18 px eye icon inside the field, right-aligned,
  8 px from right edge. Hit target 28 × 28 px. `text_muted`, hover
  `text_primary`. Toggles between masked and plaintext.
- **Label:** "Password" in `caption` above the field, `text_secondary`.
- **Buttons:** Cancel (ghost) and Extract (primary filled), right-aligned,
  28 px height, 8 px gap. Extract disabled until field is non-empty.

### 4.6 Conflict dialog

When extracting would overwrite existing files.

- **Container:** Alert dialog, 400 × 280 px, radius `xl` (20 px), elevation e4.
- **Title:** "File Already Exists" in `title3`.
- **Body:** "The file \"report.pdf\" already exists in this location." in
  `body`. Existing and new file sizes and dates shown in `caption` below,
  two-column layout.
- **Actions (bottom, right-aligned, 8 px gap):**
  - Skip: ghost button, `text_action` label.
  - Replace: ghost button, `danger` label (destructive).
  - Keep Both: primary filled button, `accent` fill, `accent_fg` label.
- **Checkbox:** "Apply to all conflicts" below the buttons, left-aligned,
  16 × 16 px checkbox, `caption` label.

---

## 5. Builder checklist

| Backlog | Item | Spec section | Acceptance criterion |
|---|---|---|---|
| BL2631 | Quick Look overlay 80 % viewport, xl radius, e4, popover glass | §1.1 | Matches dimensions and material exactly |
| BL2631 | Header 44 px, headline filename, 28 × 28 close button | §1.2 | Correct sizing and token usage |
| BL2631 | Spinner 32 px, accent, caption label | §1.3 | Visible during load states |
| BL2631 | Video play button 64 px circle, hover accent | §1.3 | Interactive state correct |
| BL2631 | Unsupported state with Open with ghost button | §1.3 | Uses text_action token |
| BL2631 | Syntax colours for 9 token types, dark and light | §1.4 | All ≥ 4.5:1 on pane background |
| BL2631 | Space opens overlay, Alt+I focuses inspector | §1.1 | Keyboard binding functional |
| BL2632 | Three columns: Deleted 140 px, Original flex, Size 80 px | §2.1 | Widths and alignment correct |
| BL2632 | Original path tooltip after 400 ms | §2.1 | Full path visible on hover |
| BL2632 | Auto-empty selector with 4 options | §2.3 | Dropdown functional, default Never |
| BL2632 | Files Preferences sheet 480 × 400, 4 sections | §2.4 | Opens from app menu, modal |
| BL2633 | Properties dialog 400 × 480, xl radius, e4 | §3.1 | Fixed size matches backlog |
| BL2633 | General tab with all property rows | §3.3 | ISO 8601 times, editable name |
| BL2633 | Permissions 3 × 3 checkbox grid | §3.3 | Correct checkbox sizing and states |
| BL2633 | Directory size spinner | §3.3 | Shows during calculation |
| BL2633 | Open With tab with Set Default button | §3.4 | Button disabled when already default |
| BL2634 | Status bar 32 px, 4 px accent progress bar, xs radius | §4.1 | Bar at top of status bar |
| BL2634 | Format selector submenu with radio indicators | §4.2 | Default .zip, 5 formats |
| BL2634 | Completion toast with Open Folder action | §4.3 | Notification glass, 4 s duration |
| BL2635 | Extract file list with disclosure triangles | §4.4 | Compact rows, indent per level |
| BL2635 | Password dialog with 18 px visibility toggle | §4.5 | Toggle hit target 28 × 28 |
| BL2635 | Conflict dialog with Skip / Replace / Keep Both | §4.6 | Replace uses danger colour |