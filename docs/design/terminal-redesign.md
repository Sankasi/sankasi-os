# Sankasi Terminal — Premium Chrome & Tab Redesign Spec

**Owner directive (2 Dec 06:14):** "I don't like the terminal and tab design."
This spec replaces the current flat header/footer with a unified, premium tab bar integrated into the title row, matching the best of modern terminals while adhering to Sankasi's no-gloss/no-glare rules.

## 1. Window Layout: Unified Title Bar

Tabs live **IN** the title bar (unified), eliminating the separate header strip Reviewer called flat.

| Element | Height | Notes |
|---|---|---|
| Unified tab/title row | **36 px** | Contains traffic lights, tabs, new-tab button, drag area |
| Traffic-light cluster | 20 × 20 hit targets | §3.1 placement (BL9984 macOS set): 20 px hit inset, 8 px gap (20 px between centres) |
| Drag area | Remaining row width | Right of last tab + new-tab button; double-click maximizes (`titlerow.rs`) |
| Terminal surface | Window height − 36 px | No footer strip; status info moves to tab hover tooltip or command palette |

The bottom edge of the unified row uses a 1 px `divider` at 30 % opacity (dark) / 20 % (light) to separate chrome from content. No other borders. The window background token follows dark-elevation addendum 3: `window_bg.focused` (+0.074 lift) active, `window_bg.unfocused` (+0.028) inactive.

## 2. Tab Design

### Shape and sizing

- **Shape:** Rounded-top rectangle with 8 px top-left/top-right radius, square bottom corners. Tabs sit flush against the row bottom edge, forming a visual "shelf" above the terminal.
- **Min width:** 120 px. **Max width:** 240 px. **Preferred:** 180 px.
- **Height:** 28 px (centred in the 36 px row, 4 px top margin).
- **Padding:** 10 px left, 28 px right (reserves close-button space), 0 bottom.
- **Gap between tabs:** 1 px (hairline divider at 15 % opacity).

### Title source priority (BL4058/BL3744/BL3759)

1. User-set rename (persists across sessions)
2. OSC 1/2 window title set by shell
3. Running process name (e.g. `bash`, `vim`, `htop`)
4. CWD basename (fallback)

Truncate with ellipsis; never shrink font. Tooltip on hover shows full title + full CWD path after 400 ms delay.

### Icon

14 × 14 px glyph, 6 px left of title. Uses the colourful-icons system glyph for the running process (or folder icon for idle shells). Optically centred vertically.

### Close button

16 × 16 px hit target, 6 px right inset. × glyph 8 px, `text_muted`. **Hidden at rest**; appears on tab hover or when the tab is active. Hover: `danger` fill at 12 % alpha behind ×. Pressed: `danger` fill at 20 %. Middle-click always closes without revealing the button.

### States

| State | Background | Text | Marker |
|---|---|---|---|
| Active | `selected` token at 100 % | `text_primary` | 2 px `accent` underline, full tab width, bottom-aligned |
| Inactive | Transparent | `text_secondary` | None |
| Hover (inactive) | `hover` token | `text_primary` | None |
| Pressed | `selected` at 60 % | `text_primary` | None |
| Drag source | 80 % opacity, e3 shadow | `text_primary` | Ghost outline at drop target |
| Bell/activity | Unchanged | Unchanged | 6 px `warn` dot, top-right corner of tab, pulses once then stays |

Active/inactive transition: 140 ms standard ease cross-fade (§9 motion). No scale, no slide.

### Overflow

When tabs exceed available width: tabs shrink equally to min-width 120 px. Beyond that, horizontal scroll activates (no scrollbar visible; scroll via wheel/touchpad/trackpad). A chevron-down menu button (28 × 28) appears at the far right showing all tabs in a popover list; active tab marked with accent dot.

### New-tab button

28 × 28 px circle, `hover` fill on hover, `+` glyph 14 px `text_secondary`. Positioned immediately right of the last tab. Ctrl+Shift+T triggers the same action.

### Drag to reorder

Drag threshold 4 px (matches `titlerow.rs` MOVE_SLOP_PX). Drop zones are between tabs; a 2 px accent vertical line previews the insertion point. Dragging a tab off the bar tears it into a new window (compositor creates a new toplevel on release).

## 3. Terminal Surface

### Padding and typography

- **Content padding:** 12 px horizontal, 8 px vertical (top, below the divider).
- **Font:** JetBrains Mono (or Fira Code fallback), **13 px**, line-height **20 px**. Ligatures enabled by default.
- **Cursor:** Block cursor, `accent` colour, blinks at 530 ms on / 530 ms off. Steady when typing. Caret and underline styles available in preferences.
- **Selection:** `accent` at 30 % alpha (dark) / 25 % alpha (light). Selected text remains readable (contrast ≥ 4.5:1 over selection fill).

### Scrollbar

Overlay-only, 6 px wide, `sm` radius (6 px), appears on hover or active scroll, auto-hides after 800 ms idle. Thumb: `text_muted` at 40 % alpha; hover: 60 %. Track: transparent. Right-edge aligned, 2 px inset from window edge.

### Default colour schemes

All values are exact hex. FG/BG contrast ≥ 7:1 verified.

#### Dark (Obsidian Black)

| Slot | Hex | Token / note |
|---|---|---|
| BG (0) | `#0E1117` | `window_bg.focused` base |
| FG (15) | `#F1F3F6` | `text_primary` |
| Cursor | `#5B9BF5` | `accent` |
| Selection | `#5B9BF54D` | accent @ 30 % |
| 1 Red | `#FF7479` | `danger` |
| 2 Green | `#6BCB9A` | `ok` |
| 3 Yellow | `#E8C468` | `warn` |
| 4 Blue | `#5B9BF5` | `accent` |
| 5 Magenta | `#C78BF0` | derived |
| 6 Cyan | `#5CC9D4` | derived |
| 7 White | `#A0A8B8` | `text_muted` |
| 8 Br Black | `#3A3F4B` | `line` |
| 9–14 Bright | Lightened 30 % toward white | Standard brighten() |

FG/BG contrast: **#F1F3F6 on #0E1117 = 14.8:1** ✓

#### Light (Sankasi Silver)

| Slot | Hex | Token / note |
|---|---|---|
| BG (0) | `#FAFBFD` | `window_bg.focused` base |
| FG (15) | `#1A1E26` | `text_primary` |
| Cursor | `#2868C7` | `accent` |
| Selection | `#2868C740` | accent @ 25 % |
| 1 Red | `#D42B2B` | `danger` (darkened for light) |
| 2 Green | `#1A8A52` | `ok` (BL2913 compliant) |
| 3 Yellow | `#9A7200` | `warn` (BL2913 compliant) |
| 4 Blue | `#2868C7` | `accent` |
| 5 Magenta | `#9B3DB8` | derived |
| 6 Cyan | `#0E7A8A` | derived (BL2913 compliant) |
| 7 White | `#6B7280` | `text_muted` |
| 8 Br Black | `#C8CCD4` | `line` |
| 9–14 Bright | Darkened per BL2913 luminance ceiling < 0.65 |

FG/BG contrast: **#1A1E26 on #FAFBFD = 15.2:1** ✓

## 4. Removed / Redesigned Elements

| Element | Action | Replacement |
|---|---|---|
| Header strip | **Removed** | Unified tab bar absorbs identity |
| Footer/status bar | **Removed** | CWD + process shown in tab tooltip; bell in tab indicator |
| Split-pane controls | **Redesigned** | Thin 1 px `divider` between panes; resize handle is a 12 × 12 px zone on the divider, cursor changes to resize; no visible grip icon |
| Search bar | **Redesigned** | Overlay panel anchored top-right inside terminal surface, 320 × 36 px, `material.popover` glass, slides down with `fast` motion (140 ms). Ctrl+Shift+F toggles. |
| Context menu | **Redesigned** | Follows §2 popover spec: `md` radius, e2 elevation, 140 ms entry. Items: Copy, Paste, Select All, Find, Split H/V, New Tab, Close Tab, Preferences. |
| Paste confirmation | **Unchanged** | §13 safety sheet stays; rendered as centred `xl` dialog with `slow` entry (360 ms). |

## 5. Keyboard Shortcuts (Windows-aligned)

| Action | Binding | Source |
|---|---|---|
| New tab | Ctrl+Shift+T | Design rule |
| Close tab | Ctrl+Shift+W | Design rule |
| Next tab | Ctrl+Tab | Design rule |
| Previous tab | Ctrl+Shift+Tab | Design rule |
| Copy | Ctrl+Shift+C | Design rule |
| Paste | Ctrl+Shift+V | Design rule |
| Find | Ctrl+Shift+F | Design rule |
| Reopen closed tab | Ctrl+Shift+Z | Existing palette entry |

Ctrl+C/Ctrl+V retain their standard terminal interrupt/paste behaviour when text is not selected; Ctrl+Shift+C/V always copy/paste regardless of selection state.

## 6. Acceptance Checks (900×508 @ scale 2 → 1800×1016 physical)

| # | Check | Pass criteria |
|---|---|---|
| AC1 | Unified row height | Exactly 36 px logical (72 px physical) |
| AC2 | Active tab underline | 2 px `accent`, full tab width, bottom-aligned |
| AC3 | Close button hidden at rest | Zero close-glyph pixels on inactive non-hovered tab |
| AC4 | Close button visible on hover | Glyph appears within 140 ms of pointer enter |
| AC5 | Tab title truncation | Ellipsis present when title > max-width − icon − padding |
| AC6 | Dark FG/BG contrast | ≥ 7:1 measured linear luminance |
| AC7 | Light FG/BG contrast | ≥ 7:1 measured linear luminance |
| AC8 | No gloss/glare | Perimeter max−min Y ≤ ±0.005 of local surface Y (flat ban) |
| AC9 | Window bg focused lift | +0.074 linear vs unfocused +0.028 |
| AC10 | Divider presence | 1 px line at row bottom, correct opacity per theme |
| AC11 | Scrollbar auto-hide | Invisible after 800 ms idle, reappears on scroll |
| AC12 | Motion timing | Tab switch cross-fade = 140 ms standard ease |
| AC13 | Overflow menu | Chevron appears when tabs > available width at min-width |
| AC14 | Drag reorder preview | 2 px accent vertical line at drop zone |

## WORK Items

WORK: Replace the separate header strip renderer in `apps/terminal/src/titlerow.rs` with a unified 36 px tab-bar painter that draws traffic lights (left, §3.1 positions), scrollable tab row, and new-tab button in a single pass; remove the old header band allocation from `layouts.rs`.

WORK: Implement tab state machine (active/inactive/hover/pressed/drag/bell) in `apps/terminal/src/tabs.rs` with 140 ms cross-fade animation tokens from `motion.rs`; wire close-button hover-reveal and middle-click-close.

WORK: Add tab title resolution pipeline (rename > OSC title > process > cwd basename) to `apps/terminal/src/tabs.rs`; truncate with ellipsis at computed max-width; implement 400 ms hover tooltip with full title + CWD.

WORK: Implement horizontal tab scrolling and overflow chevron-menu popover in `apps/terminal/src/tabs.rs`; shrink tabs equally to 120 px min before activating scroll; popover lists all tabs with accent dot on active.

WORK: Implement drag-to-reorder with 4 px slop threshold and 2 px accent drop-preview line in `apps/terminal/src/tabs.rs`; implement tear-off-to-new-window on drag release outside the bar via compositor toplevel creation.

WORK: Remove the footer/status bar renderer entirely from `layouts.rs` and `blocks.rs`; relocate CWD/process display to the tab tooltip and bell indicator to the tab's top-right 6 px warn dot.

WORK: Redesign split-pane dividers as 1 px `divider` lines with a 12 × 12 px invisible resize handle zone; update cursor to resize on hover; remove visible grip icons from `blocks.rs`.

WORK: Redesign search bar as a 320 × 36 px overlay panel anchored top-right inside the terminal surface using `material.popover` glass; animate slide-down with 140 ms fast motion; toggle on Ctrl+Shift+F.

WORK: Update the context menu to §2 popover spec (md radius, e2 elevation, 140 ms entry) with items: Copy, Paste, Select All, Find, Split H/V, New Tab, Close Tab, Preferences.

WORK: Apply the dark and light ANSI palettes from §3 to `apps/terminal/src/colors.rs::palette_from_theme()`; verify BL2913 light-theme luminance ceilings and ≥ 7:1 FG/BG contrast in both themes.

WORK: Implement overlay scrollbar (6 px wide, sm radius, auto-hide after 800 ms) in the terminal surface renderer; remove any persistent scrollbar track from the layout.

WORK: Bind Windows-style shortcuts (Ctrl+Shift+T/W/C/V/F, Ctrl+Tab, Ctrl+Shift+Tab) in `apps/terminal/src/keymap.rs`; ensure Ctrl+C/V retain interrupt/paste behaviour when no selection exists.

WORK: Add all 14 acceptance checks to the visual-test suite as render assertions at 900×508 scale 2; gate CI on pass.

WORK: Generate and commit reference mockups (mock-dark.png, mock-light.png) at 1800×1016 physical pixels showing the unified tab bar with 3 tabs, active state, hover state, overflow chevron, and search overlay.