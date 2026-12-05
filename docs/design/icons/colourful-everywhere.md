# Colourful Icons Everywhere — design spec (2 Dec 2026)

Design request: "best user experience and colorful icons everywhere". This spec
extends look-and-feel §2.5 (flat tile + white glyph) to every surface that still
uses monochrome outlines. First-party APP icons keep the premium Fluid treatment
(no tile); system/category icons use the approved flat colour tile. No gloss,
glare, specular highlight band, inner white border or outer glow — ever. Depth
comes from the soft vertical gradient and overlapping planes only. Consistent
with dark-elevation addendum 3 (no perimeter edge on glass; tint lift only).

## 1. Shared palette — 14 named hues

Gradient is vertical, top → bottom. sRGB hex. White glyph must reach ≥ 3:1
contrast against BOTH stops (WCAG large-text). Disabled = same tile at 40 %
opacity, no hover. Light theme uses the same hue family with lifted bottom stop
so the tile reads on Sankasi Silver without washing out.

| Name       | Dark top / bottom   | Light top / bottom  | Category mapping                              |
|------------|---------------------|---------------------|-----------------------------------------------|
| sky        | #4DA6FF / #2B7AC9   | #6BB8FF / #3A8AD6   | network, wi-fi, browser, cloud                |
| indigo     | #7B8CFF / #5263D9   | #96A4FF / #6474E0   | mail, calendar, messages                      |
| violet     | #B07CFF / #8452D9   | #C49AFF / #9566E0   | creative, store, media apps                   |
| magenta    | #FF7CC8 / #D94FA0   | #FF9AD6 / #E064AF   | social, photos, camera                        |
| coral      | #FF8A7A / #D95E4E   | #FFA496 / #E07264   | notifications, alerts, error status           |
| amber      | #FFBE5C / #D99232   | #FFCF80 / #E0A448   | warning status, power, battery, clock         |
| lime       | #A8D94E / #7CB32B   | #BCDF6E / #8EC43E   | success status, health, fitness               |
| teal       | #4ED9B8 / #2BB392   | #6EE0C8 / #3EC4A4   | sound, microphone, accessibility              |
| cyan       | #4ECFD9 / #2BA4B3   | #6ED8E0 / #3EB6C4   | terminal, developer tools, logs               |
| blue       | #5C9EFF / #3272D9   | #7CB2FF / #4886E0   | files generic, documents, archives            |
| emerald    | #4ED98A / #2BB362   | #6EE0A4 / #3EC478   | folders (Documents, Home), spreadsheet        |
| rose       | #FF8AA0 / #D95E74   | #FFA4B6 / #E07288   | pictures, images, videos                      |
| tangerine  | #FFAA6E / #D98244   | #FFBE8C / #E0965A   | music, audio, podcasts                        |
| slate      | #8A96A8 / #5E6A7C   | #A0ACBE / #727E90   | trash, disabled, generic system, chevron/gear |

Status overrides: success=lime, warning=amber, error=coral. These win over the
app's normal hue when rendering notification headers and status popover glyphs.

## 2. Surface inventory

Treatments: **TILE** = rounded colour tile + white glyph (§2.5). **GLYPH** =
coloured glyph alone, no tile (dense surfaces where tiles add noise). **MONO**
= stays monochrome `text_primary`/`text_muted` (text-like controls). All sizes
logical px at scale 1; compositor scales uniformly. Radius role per §7.

| Surface                              | Crate / screen          | Treatment | Tile | Glyph | Radius | Hue rule                 |
|--------------------------------------|-------------------------|-----------|------|-------|--------|--------------------------|
| Launcher grid tiles                  | shell/launcher §2.2     | TILE      | 32   | 28    | 8 (sm) | app accent or lettermark |
| Store grid cards & featured hero     | apps/store §11          | TILE      | 32   | 28    | 8      | app accent               |
| Files sidebar nav rows               | apps/files §composition | TILE      | 24   | 14    | 6      | folder-type hue (§4)     |
| Top-bar right-cluster triggers       | shell/bar §1.3          | GLYPH     | —    | 18    | —      | category hue             |
| Status popovers (Wi-Fi/Vol/Pwr/User) | shell/status §2.4       | TILE      | 24   | 14    | 6      | category hue             |
| Notification centre group headers    | shell/notifications     | TILE      | 24   | 14    | 6      | source-app hue           |
| Context menus (app & desktop)        | toolkit/menu            | GLYPH     | —    | 16    | —      | action category          |
| Window menu (☰ popover)              | shell/app-menu §2.3     | GLYPH     | —    | 18    | —      | action category          |
| Settings sidebar rows                | apps/settings           | TILE      | 20   | 12    | 6      | pane category hue        |
| Settings pane row leading icons      | apps/settings           | TILE      | 24   | 14    | 6      | device/port type hue     |
| Overview workspace strip labels      | compositor/overview     | MONO      | —    | —     | —      | text label only          |
| Switcher card app icon               | compositor/switcher     | TILE      | 24   | 14    | 6      | source-app hue           |
| Terminal toolbar buttons             | apps/terminal           | GLYPH     | —    | 14    | —      | process glyph per tab; close × is MONO |
| Files toolbar actions                | apps/files              | MONO      | —    | 16    | —      | text-like sort/view/grid |
| Empty-state illustrations            | toolkit/empty           | TILE      | 48   | 32    | 12     | content-type hue         |
| Traffic-light window controls        | compositor/ssd §3.1     | MONO      | —    | 8     | —      | identity tokens fixed    |
| Chevrons, close ×, caret, ellipsis   | toolkit/chrome          | MONO      | —    | var   | —      | punctuation, not objects |

Disabled variant for TILE/GLYPH: 40 % opacity of the normal render, no hover
fill, no focus ring, pointer-events none (look-and-feel §4).

## 3. Size and contrast contract

- TILE slot = N × N; glyph optical size = N − 4 (centred, 2 px inset/side).
- Stroke weight for GLYPH-only icons: 1.5 px at 16–18 px, 2 px at 24+, round cap/join.
- White glyph luminance ≥ 3:1 vs BOTH gradient stops (sampled linear-light Y).
- Gradient direction: strictly vertical, top stop lighter than bottom stop by
  10–18 % relative luminance. No diagonal, no radial, no highlight band.
- Corner radius follows the tile's radius role; glyph path is optically centred
  (visual centroid, not bounding-box centre) so asymmetric glyphs don't drift.
- Hover on TILE: `hover` fill behind the tile, radius matches; tile itself does
  NOT brighten (brightening would be a gloss cue). Pressed: `selected` fill.
- Focus ring: 2 px `focus_ring` inset, radius = tile radius − 2 (min 2 px).

## 4. Files — coloured folders and file-type icons

Folders use TILE treatment at 24 px in sidebar, 32 px in grid view. File-type
icons use GLYPH treatment at 16 px (list) / 24 px (grid) with the same hue as
their parent folder family so extensions read as belonging to the category.

| Folder / type     | Hue       | Glyph              | Notes                               |
|-------------------|-----------|--------------------|-------------------------------------|
| Home              | emerald   | house              |                                     |
| Desktop           | sky       | monitor            |                                     |
| Documents         | emerald   | page-lines         | .odt .docx .pdf .txt .md            |
| Pictures          | rose      | image-mountain     | .png .jpg .webp .svg .heic          |
| Music             | tangerine | note-double        | .flac .mp3 .ogg .m4a                |
| Videos            | rose      | play-film          | .mp4 .mkv .webm .mov                |
| Downloads         | sky       | arrow-down-tray    | transient; reverts to generic after |
| Trash             | slate     | bin                | desaturated intentionally           |
| Generic folder    | blue      | folder-closed      | untagged directories                |
| Archives          | blue      | box-zip            | .zip .tar .gz .7z                   |
| Spreadsheets      | emerald   | table-grid         | .ods .xlsx .csv                     |
| Presentations     | violet    | podium             | .odp .pptx                          |
| Code / scripts    | cyan      | braces             | .rs .py .sh .js .toml .json         |
| Executables       | slate     | chip               | .elf .bin .AppImage                 |
| Fonts             | violet    | serif-A            | .ttf .otf .woff                     |

## 5. Acceptance checks (render-test assertions)

All checks run on the production render at 3840 × 2160 scale 2. Sample in
linear light. Tolerance ±4 sRGB units per channel unless stated.

1. **Palette match**: for every TILE surface, sample the top 2 px band and
   bottom 2 px band of the tile interior (avoiding corners). Each must land
   within ±4 of the named hue's stop for the active theme.
2. **White glyph**: sample the glyph's brightest 4 px cluster. Luminance Y ≥
   0.85 (sRGB white ≈ 1.0; allows anti-alias blend). Chroma ≤ 0.02.
3. **Gloss ban**: sample eight points around the tile perimeter and four
   interior points along the vertical midline. max(Y) − min(Y) ≤ 0.010 of the
   top stop's Y. Any pixel brighter than top_stop_Y + 0.01 FAILS (highlight
   band detector). Horizontal gradient component ≤ 0.005 ΔY across width.
4. **Contrast floor**: white glyph Y / bottom_stop_Y ≥ 3.0 in linear light.
5. **Gradient direction**: top_stop_Y > bottom_stop_Y by 10–18 % relative.
   Reject if equal (flat) or inverted.
6. **Disabled state**: tile alpha = 0.40 ± 0.02; no hover fill present; focus
   ring absent.
7. **GLYPH-only stroke**: measure thickest stem; must equal spec weight ±0.25 px.
8. **Category coherence**: automated map lookup confirms each surface's hue
   matches §1 mapping for its declared category. Drift = FAIL.
9. **Dark-elevation consistency**: TILE on glass surfaces carries no perimeter
   edge (outline-cap check from dark-elevation addendum 3: peak-row ΔY ≤ 0.035).
10. **Light-theme parity**: repeat 1–9 on Sankasi Silver with light stops; same
    pass criteria.

## 6. Parallel WORK lines

Each line is scoped to one crate/surface so builders can work concurrently.

WORK: Add the 14-hue palette to `sankasi-themes.json` under `icon_palette` with
dark/light stop pairs; expose token accessor `theme.icon_hue(name)`.

WORK: Implement shared `icon_tile(painter, hue, slot, radius)` primitive in the
toolkit that draws the vertical gradient + centred white glyph with the gloss
ban enforced at paint time; all TILE surfaces call this.

WORK: Migrate Files sidebar nav rows (`apps/files/src/sidebar.rs`) from mono
glyphs to TILE at 24 px using folder-type hue mapping from §4; verify check 1.

WORK: Migrate top-bar right-cluster triggers (`compositor/src/shell/bar.rs`)
from mono to GLYPH-only at 18 px using category hue; keep hit target 28 × 28.

WORK: Migrate status popover headings (`compositor/src/shell/status_*.rs`) to
TILE at 24 px; wire category hue lookup; re-run e2_l elevation tests.

WORK: Migrate notification centre group headers (`compositor/src/shell/notify.rs`)
to TILE at 24 px keyed by source-app hue; status override wins when present.

WORK: Migrate context menus and window menu (`toolkit/src/menu.rs`,
`compositor/src/shell/app_menu.rs`) to GLYPH-only at 16/18 px with action
category hue; preserve keyboard shortcut alignment.

WORK: Migrate Settings pane row leading icons (`apps/settings/src/pane_*.rs`)
to TILE at 24 px; sidebar already compliant — confirm via check 8.

WORK: Migrate switcher card app icon (`compositor/src/shell/switcher.rs`) to
TILE at 24 px using source-app hue; keep e3 shadow beneath card.

WORK: Migrate empty-state illustrations (`toolkit/src/empty.rs`) to TILE at
48 px with content-type hue; verify gloss ban at larger size.

WORK: Confirm Terminal toolbar and Files toolbar stay MONO per §2 table; add
regression test asserting no TILE/Glyph colour appears in those rects.

WORK: Implement file-type GLYPH renderer (`apps/files/src/icon.rs`) using §4
extension→hue map at 16/24 px; fallback to generic-folder blue for unknown.

WORK: Add render-test suite implementing §5 checks 1–10; gate CI on all passing
for both Obsidian Black and Sankasi Silver before merge.

WORK: Document this spec in `docs/design/icons/colourful-everywhere.md` and
link from look-and-feel §2.5 so future reviewers do not re-file.