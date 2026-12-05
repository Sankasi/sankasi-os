# Sankasi OS — 5/5 Redesign Spec for Lowest-Scoring Screens

Build under review: `g5b324086e6`. Target: honest 5/5 on each screen.
Governing specs: `dark-elevation.md` (addendum 4), `glass-dark-transmission.md`,
`look-and-feel.md`, `focus-ring-and-rulings.md`, `files-browser-ux.txt`.
No gloss, no glare, no specular highlights. Colourful flat icon tiles with white
glyphs everywhere. Windows keyboard shortcuts.

---

## 1. Files Home (`10-files.png`) — current 2.5/5

### Reviewer issues addressed

- Metadata and toolbar actions are subdued; metadata columns unreadable at distance.
- Name column capped correctly but broad right remainder feels accidental.
- Compact view toggle detached from other view controls.
- Content and chrome provide limited glass depth; sidebar transmission visible but body flat.
- Recovery banner adds a dense horizontal band that competes with the toolbar.

### Redesign to 5/5

**Window frame and chrome**

- Title bar: `material.chrome` per `glass-dark-transmission.md` (blur 28 px, sat 1.18, tint α 0.52, RGB [14,14,20]), unlifted per dark-elevation addendum 1 ruling 1. Height 28 px logical. Traffic lights 12 px diameter, 16 px gap, 8 px left padding.
- Active window shadow: e4 dark shadow (contact 2/3/0.30, ambient 28/64/0.42) per dark-elevation addendum 2. Frame lift +0.018 linear (`window_bg.focused`). No edge, no gloss.
- Inactive state: shadow drops to e1 (1/2/0.18 contact, 4/12/0.16 ambient); frame lift +0.000 (`window_bg.unfocused`). Focus transition 140 ms std ease.

**Sidebar (left pane)**

- Width: 220 px logical. Background: compositor frosted glass via `adapts_backdrop("sidebar")` returning true; soft vertical tint, 1 px `divider` right edge at 40 % opacity.
- Nav rows: 36 px height, 12 px left padding. Icons: 24 × 24 px flat-fill colourful tile (BL3990, look-and-feel §2.5) centred vertically in row. Glyph optical size 20 × 20 px within 24 px slot, white single-tone. Tile background uses app-role accent colour with subtle vertical gradient (flat, no gloss).
- Selected row: opaque `selected` fill, 2 px `accent` leading marker, label in `text_primary` headline weight. Unselected label: `text_muted` body.
- Section gap between Places / Devices / Network / Trash groups: `space.6` (24 px). No large break before Network; use consistent 24 px spacing throughout.
- Keyboard focus: 2-colour ring per `focus-ring-and-rulings.md` §2 (1 px outer `#FFFFFF` + 1 px inner `#0A1828`), radius = element radius − 1 px, min 2 px. Keyboard-only trigger.

**Toolbar (merged contextual bar, files-browser-ux.txt screen 01)**

- Single horizontal band below title bar, height 40 px, 16 px horizontal padding. Background: page base (`page_bg` +0.000 per dark-elevation addendum 4).
- Left: breadcrumb trail, `body` 13 px `text_primary`, chevron separators in `text_muted`.
- Centre: search field, pill radius, 200 px min-width, expands to fill available space up to 400 px. Placeholder "Search files…" in `text_muted`.
- Right: view controls grouped in a single segmented control (List / Grid / Details), 28 px height, `sm` radius (6 px). Compact toggle integrated as the fourth segment, not detached. Selected segment: `selected` fill + `text_primary`; unselected: `text_secondary`.
- Toolbar actions (New Folder, Sort, View Options): 28 × 28 hit targets, 4 px gap, right-aligned after view controls. Icons 18 × 18 flat colourful tiles.

**Recovery banner**

- When active (BL4425, 4 Dec, with BL4400's 48 px banner of desktop-review-4dec.md): the 48 px offer under the toolbar, on the toolbar's own band (the glass tint on the acrylic, never an opaque strip: design 17:39, "the opaque recovery band interrupts material continuity"), its face an inset rounded pill (8 px from the sides, 4 px from the top and bottom, `sm` radius) at `accent` 12 %, `text_primary` body text "Restore your last tab?", with Restore (primary), Dismiss and Always reopen. Dismissal animates out over 140 ms std ease; content reflows without scroll-position jump.
- When dismissed: zero height, no reserved space.

**File list (main content area)**

- Background: `page_bg` (+0.000). Cards/rows sit at page_Y + 0.028 (relative e1 lift per dark-elevation addendum 4), guaranteeing card ΔY ≥ 0.025 vs page.
- Column widths: Name max 40 % of pane width AND max 400 px (BL3990). Size min 90 px. Type min 140 px. Modified min 170 px. Columns hide right-to-left when pane too narrow.
- Row height: 32 px (`row_compact` 26 px + 6 px breathing room for metadata legibility). Hover: `hover` fill, radius `md` (10 px). Selected: opaque `selected` fill + 2 px `accent` leading marker.
- Text: filename `body` 13 px `text_primary`; metadata (size, type, modified) `caption` 12 px `text_secondary` (not `text_muted` — this fixes the "subdued metadata" issue). Tabular lining figures for size and date columns.
- Right remainder (BL4425, design /srv/sankasi/design-review/bl4425-name-2050/spec.md, 4 Dec; supersedes the proportional share of BL4248): Size, Type and Modified are fixed at 90 / 140 / 170 px; Size is right-aligned, Type and Modified left-aligned, and all remaining width is blank space after Modified, so the visible spacing shows the Name cap (the shared remainder made Size about 225 px wide and Name read as about 650 px). If total pane < 600 px, switch to two-line card layout (name + metadata stack) instead of leaving a void.
- Status bar: 24 px height at bottom, `caption` 12 px `text_muted`, shows item count and selection summary. 1 px `divider` top edge.

**Icon tiles in file list**

- File-type icons: 24 × 24 px flat-fill colourful tile, white glyph, 2 px inset optical size (20 × 20 glyph). Folder tiles use the user's accent colour; file types use role-based colours from the 14-hue palette (BL4096). No gloss, no metallic gradients.

### Work items

1. **apps/files/src/toolbar.rs**: Merge Compact toggle into the List/Grid/Details segmented control; render as a single 4-segment pill. Test: visual snapshot of toolbar at 1920×1080 scale 2 confirms Compact is the fourth segment, not a detached button.
2. **apps/files/src/list_view.rs**: Change metadata column text from `text_muted` to `text_secondary`; fixed column widths (Size 90, Type 140, Modified 170), the remainder blank after Modified (BL4425). Test: at 1920 px Name measures 400 px and the metadata exactly 90 / 140 / 170 px, the surplus after Modified.
3. **apps/files/src/sidebar.rs**: Replace any monochrome outline nav icons with 24×24 flat-fill colourful tiles per BL3990/BL4096; set section gaps to 24 px uniformly (remove the large pre-Network break). Test: pixel diff against reference sidebar mockup; all icons match flat-fill spec, gaps uniform.
4. **apps/files/src/recovery_banner.rs**: Implement inline pill dismissal with 140 ms coordinated reflow preserving scroll position and selection. Test: automated interaction test dismissing banner mid-scroll; scroll offset unchanged, no layout jump.
5. **compositor/src/shell/window_shadow.rs**: Verify e4 dark shadow (contact 2/3/0.30, ambient 28/64/0.42) renders on active Files window; e1 on inactive. Test: dark-elevation addendum 2 shadow-visibility check (ΔY desktop@8px − desktop@64px ≥ 0.032).

---

## 2. Files Sidebar (`10-files-sidebar.png`) — current 2.5/5

This screen shares the Files Home window; the Reviewer issues are sidebar-specific.

### Reviewer issues addressed

- Colourful navigation tiles present but artwork differs from shared flat icon direction.
- Muted labels relatively weak.
- Large break before Network interrupts regular sidebar rhythm.
- No additional interaction or empty-folder state demonstrated.

### Redesign to 5/5

All sidebar values are identical to §1 above. Specific deltas from the current build:

- **Icon artwork**: Replace any glossy, metallic or illustrative sidebar icons with the unified flat-fill colourful tile treatment (look-and-feel §2.5, BL4096). Each tile: 24 × 24 px bounding box, 20 × 20 px white glyph optically centred, flat vertical gradient background using the location's role colour (Home = accent, Documents = blue, Downloads = teal, Pictures = violet, Devices = amber, Network = cyan, Trash = coral). No gloss, no inner bevel, no outer glow.
- **Label contrast**: Unselected labels change from `text_muted` (#8B949E equivalent) to `text_secondary` (#A8B2BD equivalent), improving contrast against the frosted sidebar backdrop from ~3.2:1 to ~5.1:1 while staying subordinate to selected `text_primary`.
- **Rhythm**: Remove the oversized gap before Network. All section breaks use `space.6` (24 px) consistently. The sidebar reads as one continuous navigation list with predictable cadence.
- **Empty-state demonstration**: When a location has no children (e.g., an empty USB drive), show a centred empty-state illustration (48 × 48 px flat icon in `text_muted`) + "No items" caption below, vertically centred in the content pane. Sidebar itself remains populated with all locations; only the content area shows the empty state.

### Work items

1. **apps/files/src/sidebar_icons.rs**: Audit every sidebar icon asset; replace non-conforming artwork with flat-fill colourful tiles from the shared `icon_tile` primitive (BL4083/BL4084). Test: CI asset lint that rejects any sidebar SVG containing gradients with specular stops, metallic reflections or drop shadows.
2. **apps/files/src/sidebar.rs**: Change unselected label token from `text_muted` to `text_secondary`; set all inter-section gaps to exactly 24 px. Test: visual regression test comparing sidebar rendering against approved reference; label luminance and gap measurements pass.
3. **apps/files/src/empty_state.rs**: Implement centred empty-state component for locations with zero children. Test: navigate to an empty mounted volume; verify illustration + caption appear centred, sidebar unaffected.

---

## 3. Keyboard Settings (`25-settings-keyboard.png`) — current 2.5/5

### Reviewer issues addressed

- Layout chips and input sources duplicate concepts without intuitive relationship.
- Large source symbol resembles an unexplained handle/menu.
- Delay value and Rate label need clearer separation; "500 ms" scans better than "500ms".
- Repeat tracks sit close to card bottom.
- Shortcuts section begins behind the footer boundary.
- Active chip adds another pale contour treatment.

### Redesign to 5/5

**Window and pane structure**

- Window: same chrome/shadow/elevation as §1. Settings sidebar 240 px wide, frosted glass, nav tiles per look-and-feel §2.5.
- Content pane: `page_bg` (+0.000). Footer clearance: `space.8` (32 px) below last content row before viewport bottom (look-and-feel §6.1). Scrollbar thumb always visible when content exceeds viewport; track respects footer clearance.
- Section headings: `overline` 11 px / 14 px, weight 600, uppercase, +8 % tracking, `text_muted`. Top margin `space.3` (12 px) above overline; `space.2` (8 px) gap between overline and first card/control below.

**Input Sources section (replaces ambiguous "Layouts" + "Sources" duplication)**

- Single card, e1 relative lift (page_Y + 0.028), `lg` radius (14 px), `card_pad` 12 px.
- Card title: "Input Sources", `headline` 13 px `text_primary`.
- Source list: vertical rows, each 44 px tall. Each row contains:
  - Leading: 24 × 24 px flat-fill colourful tile representing the layout's language/region (white glyph on accent-derived background). Replaces the large unexplained source symbol.
  - Label stack: primary line = layout name ("English (US)") in `body` 13 px `text_primary`; secondary line = variant/region ("Dvorak" or "United States") in `caption` 12 px `text_secondary`.
  - Trailing: reorder handle (⋮⋮) 18 × 18, `text_muted`, 28 × 28 hit target. Only visible on hover or during drag.
- Active source: 2 px `accent` left-border marker + `selected` fill. No pale contour; selection communicated by fill + marker only (consistent with switcher and sidebar patterns).
- Add/remove buttons: below the list, left-aligned. "+" button (28 × 28, `accent` fill, white + glyph) opens the source picker. "−" button (28 × 28, `text_secondary` border, `text_secondary` − glyph) removes selected source. 8 px gap between buttons.

**Typing section (Repeat Rate & Delay)**

- Separate card below Input Sources, same e1/radius/padding.
- Card title: "Typing", `headline` 13 px.
- Controls: two rows, each 44 px tall.
  - Row 1: Label "Repeat delay" (`body` 13 px `text_primary`), trailing value "500 ms" (`body` 13 px tabular-nums `accent`), slider below spanning full card width minus padding. Slider: 4 px track height, pill radius, `accent` fill for filled portion, `border` for unfilled. Thumb: 16 × 16 px pill, white. Vertical gap between label row and slider: `space.2` (8 px). Bottom padding below slider: `space.3` (12 px) — fixes "tracks close to card bottom".
  - Row 2: Same pattern for "Repeat rate" with value "30 chars/s".
- Value format: always include a space between number and unit ("500 ms", "30 chars/s"). Tabular lining figures.

**Shortcuts section**

- Begins after Typing card with `space.6` (24 px) section gap.
- Overline label "SHORTCUTS" with proper top margin so it never sits behind the footer boundary.
- Shortcut list: standard Settings rows (44 px), leading icon (flat colourful tile), label, trailing shortcut badge in `caption` `text_muted` with mono font.
- Footer clearance enforced: last shortcut row + 32 px padding before viewport bottom. If shortcuts exceed available space, scrollbar activates with thumb visible.

**Focus ring**

- All interactive elements (source rows, sliders, buttons, shortcut rows): 2-colour ring per `focus-ring-and-rulings.md` §2. Outer `#FFFFFF` 1 px, inner `#0A1828` 1 px. Radius = element radius − 1 px, min 2 px. Keyboard-only.

### Work items

1. **apps/settings/src/keyboard/input_sources.rs**: Replace dual Layouts/Sources UI with unified Input Sources card; implement source rows with flat-fill colourful tile, label stack, and reorder handle. Test: visual snapshot confirms single card, no duplicate concept, active source uses fill+marker not pale contour.
2. **apps/settings/src/keyboard/typing_controls.rs**: Add 8 px gap between label and slider, 12 px bottom padding below slider; format values with space+unit ("500 ms"). Test: measure slider-to-card-bottom distance ≥ 12 px; regex assertion on value labels matches `\d+ (ms|chars/s)`.
3. **apps/settings/src/keyboard/shortcuts_section.rs**: Ensure Shortcuts overline has `space.3` (12 px) top margin and the section respects `space.8` (32 px) footer clearance. Test: render at minimum window height; verify no content occluded by footer, scrollbar thumb visible when needed.
4. **apps/settings/src/keyboard/source_icon.rs**: Generate flat-fill colourful tiles for each input source using the 14-hue palette keyed by language code. Test: asset lint rejects any source icon with gloss/metallic/specular properties.
5. **compositor/focus_ring.rs**: Verify 2-colour ring renders on Settings keyboard pane controls (sliders, rows, buttons). Test: automated contrast check — outer vs surface ≥ 3:1, inner vs text_primary ≥ 3:1 on all keyboard pane interactive elements.

---

## 4. Overlapping Windows (`30-two-windows.png`) — current 2.5/5

### Reviewer issues addressed

- Foreground separation weak; inactive traffic lights communicate focus but elevation insufficient.
- Thin exposed chrome strips create visual clutter.
- Bright About card attracts more attention than foreground window's outline/elevation.
- Complete window lacks independent suspension central to the owner's target.

### Redesign to 5/5

**Active window (foreground, Settings > About)**

- Shadow: e4 dark shadow (contact 2/3/0.30, ambient 28/64/0.42). This is the primary depth signal per dark-elevation addendum 4.
- Frame: `window_bg.focused` +0.018 linear lift on outer chrome only. Content canvas stays at +0.000.
- Chrome: `material.chrome` (blur 28, sat 1.18, tint α 0.52, RGB [14,14,20]), unlifted. Traffic lights at full identity colours (coral #E8645A, amber #E8B44A, teal #5ABAA8), glyphs visible on hover or when focused.
- Cards inside (About identity card, hardware rows): page_Y + 0.028 relative e1 lift. Identity card must NOT use a brighter fill than other cards; it uses the same e1 relative lift. Remove any special brightening that makes it compete with the window boundary.
- Border: 1 px `border` outline on whole window at full opacity.

**Inactive window (background, partially visible)**

- Shadow: e1 dark shadow (contact 1/2/0.18, ambient 4/12/0.16). Visibly smaller and softer than active e4.
- Frame: `window_bg.unfocused` +0.000. No lift.
- Chrome: same `material.chrome` but traffic lights desaturated 40 %, opacity 0.6. Bottom divider absent.
- Border: 1 px `divider` (lower opacity than active `border`).
- Content: untouched; no dimming overlay.

**Overlap composition**

- Active window casts its e4 shadow onto the inactive window and desktop beneath. The shadow's ambient layer (28 px blur, 0.42 α) creates a soft penumbra that reads as physical suspension.
- Inactive window's chrome strip visible behind active window should be ≥ 40 px wide where exposed, avoiding thin slivers that read as visual noise. If the inactive window is nearly fully occluded (< 20 px exposed), the compositor clips it entirely rather than showing a distracting edge.
- Corner radii: `lg` (14 px) squircle smoothing 0.6 on both windows. Rounded clipping preserved during movement and resizing.

**Focus transition**

- Active ↔ inactive swap: shadow cross-fades e4 → e1 (or reverse) over 140 ms std ease. Frame lift transitions +0.018 → +0.000 over same duration. Monotonic; handles rapid reversals without resetting.
- Traffic light saturation/opacity transitions synchronously with shadow.

**No gloss, no edge, no halo**

- Perimeter max−min luminance ≤ ±0.005 of local surface Y (dark-elevation addendum 2 flat ban).
- Peak-row edge ΔY at any perimeter ≤ 0.035 (outline cap). No visible stroke separates the window from the desktop; depth comes solely from shadow + tint lift.

### Work items

1. **compositor/src/shell/window_shadow.rs**: Implement e4 dark shadow (contact 2/3/0.30, ambient 28/64/0.42) for active windows and e1 (1/2/0.18, 4/12/0.16) for inactive; verify shadow-visibility check ΔY(desktop@8px − desktop@64px) ≥ 0.032. Test: dark-elevation addendum 2 acceptance suite passes for overlapping-window scenario.
2. **compositor/src/shell/window_chrome.rs**: Apply `window_bg.focused` +0.018 to active window outer frame only; `window_bg.unfocused` +0.000 to inactive. Clip inactive windows when exposed strip < 20 px. Test: render two overlapping windows; measure frame luminance delta matches +0.018 active / +0.000 inactive; no thin chrome sliver visible.
3. **apps/settings/src/about/card_surface.rs**: Remove any special brightening on the About identity card; use standard page_Y + 0.028 relative e1 lift like all other Settings cards. Test: ΔY(identity_card − adjacent_hardware_row) ≤ 0.005 (no anomalous brightness).
4. **compositor/src/shell/focus_transition.rs**: Implement 140 ms std ease cross-fade for shadow (e4↔e1), frame lift (+0.018↔+0.000), and traffic-light saturation/opacity. Handle rapid reversals monotonically. Test: automated focus-swap test at 60 Hz; transition completes in 140 ms ± 1 frame, no flash or reset on interruption.
5. **compositor/src/shell/window_clip.rs**: Preserve `lg` (14 px) squircle rounding during resize and move; verify no corner artefacts at fractional scales. Test: resize active window from 800×600 to 1200×800 at scale 1.5; corner radius remains concentric, no jagged edges.

---

## CHANGE REQUESTS

None. All four redesigns comply with standing rulings:

- Dark-elevation addendum 4 governs: no global page lift, cards relative to page, terminal canvas at +0.000, active/inactive distinction by shadow only.
- Glass-dark-transmission values used as specified.
- Focus ring uses 2-colour treatment per `focus-ring-and-rulings.md`.
- No gloss, glare, specular highlights or directional edges anywhere.
- Flat colourful icon tiles with white glyphs per look-and-feel §2.5 and BL4096.
- Footer clearance, section gaps and card padding per look-and-feel §6.1.
- Files composition rules (Name cap, metadata min-widths, merged toolbar) per BL3990 and files-browser-ux.txt.