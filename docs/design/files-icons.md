# Sankasi OS — Files App Icons & Sidebar Spec

**Date:** 2026-12-11
**Owner feedback (10 Dec 9:50 PM):** "I do not like the file browser folder and file icons. Why do you need big icons in the side panel?"
**References reviewed:** `10-files.png`, `10-files-sidebar.png`, `30-two-windows.png`, `card-glass.md`, `owner-reference/liquid-glass.md`, `files-browser-ux.txt`
**Status:** Approved for implementation. Replaces all prior Files icon and sidebar guidance.

---

## 1. Review — What Is Wrong Today

### 1.1 Sidebar icons
- **Size:** Current sidebar uses 32–40 px colourful tile icons. At 28 px row height these dominate the row, leaving almost no room for the label and making the sidebar feel like an app launcher rather than a navigation aid. The owner's question ("Why do you need big icons in the side panel?") is correct — they are oversized for the information density of a file browser sidebar.
- **Style:** Multicolour filled tiles with gradients and inner shadows. This conflicts with the liquid-glass shell aesthetic (`owner-reference/liquid-glass.md` §rule change: "Icons stay flat") and with the frosted-card window material (`card-glass.md`). Colourful opaque tiles on a frosted glass sidebar card create a visual clash — the glass transmits wallpaper colour behind the card, but the icon itself is an opaque paint swatch that ignores it.
- **Weight:** Stroke weights vary between icons (some 1.5 px, some 2.5 px at 24 px base). No consistent optical weight.
- **Alignment:** Icons are centre-aligned in a square bounding box that does not match the text baseline. Labels sit beside the icon's vertical centre rather than aligned to the icon's optical centre, producing a ragged left edge.
- **Colour:** Each location type uses a different saturated hue (blue home, green documents, orange downloads, purple pictures). This rainbow approach makes the sidebar noisy and prevents the selected-state capsule from reading clearly against the multicolour background.

### 1.2 File and folder icons in list/grid views
- **Folder icons:** Filled trapezoid shape with a gradient tab and a 1 px dark outline. The outline violates `look-and-feel.md` §11 (no outlines on glass-era surfaces). The gradient implies a light source that conflicts with the uniform rim-light model of liquid glass.
- **File-type icons:** Inconsistent metaphor set — some use document-with-badge (PDF, XLSX), others use miniature app logos (FIG, MD), others use generic page silhouettes. Badge colours clash with the folder tint palette. At 16 px list size the badges become illegible blobs.
- **Large (64 px) grid icons:** Rendered as scaled-up 24 px icons with no additional detail, producing soft edges and visible pixel interpolation. No dedicated 64 px geometry exists.
- **Dark theme:** Icons use the same fills as light theme with only a brightness adjustment, resulting in washed-out pastels on dark glass. No dedicated dark-theme colour set.

### 1.3 Summary of required changes
| Problem | Fix |
|---|---|
| Sidebar icons too large | Reduce to 16 px monochrome/tinted symbols |
| Sidebar icons colourful/opaque | Flat, single-colour, theme-aware |
| Inconsistent stroke weight | Uniform 1.5 px stroke at 24 px base across all icons |
| Folder outline + gradient | Flat fill, no outline, tint per special folder |
| File-type badge illegible at small sizes | Simplified silhouette + optional accent dot; badge only at ≥ 32 px |
| No dedicated 64 px geometry | Separate 64×64 path set with interior detail |
| Dark theme washout | Dedicated dark-theme fill values |
| Outline on glass surface | Removed entirely; depth via flat colour contrast only |

---

## 2. Icon System

### 2.1 Design principles
1. **Flat.** No gradients, no inner shadows, no specular highlights. Complies with `owner-reference/liquid-glass.md` rule change ("Icons stay flat").
2. **Consistent optical weight.** All icons use 1.5 px strokes at 24 px base (scales proportionally). Filled shapes use equivalent visual mass.
3. **Two canonical sizes.** 24×24 (`viewBox="0 0 24 24"`) for list view, toolbar and sidebar reference. 64×64 (`viewBox="0 0 64 64"`) for grid view and Quick Look. Both are hand-tuned, not scaled.
4. **Theme-aware colours.** Light and dark variants specified per icon category. Colours are solid fills, not opacity-adjusted versions of one base.
5. **Special-folder tint.** Folder icons carry a semantic tint (home = blue, documents = teal, etc.). Generic folders use the neutral tint. File-type icons use a neutral base with an optional accent dot for type differentiation at small sizes.
6. **No outlines.** Depth is conveyed through flat colour contrast against the frosted card or clear glass background. Complies with `look-and-feel.md` §11.

### 2.2 Colour palette

#### Light theme (Sankasi Silver)
| Role | Hex | Usage |
|---|---|---|
| `icon-neutral` | #5A5E6B | Generic folder, generic file, text, code, executable |
| `icon-home` | #2B7DE5 | Home folder |
| `icon-desktop` | #6C8EBF | Desktop folder |
| `icon-documents` | #1A9E8F | Documents folder |
| `icon-downloads` | #D4782F | Downloads folder |
| `icon-music` | #C74B8A | Music folder |
| `icon-pictures` | #8B5CF6 | Pictures folder |
| `icon-videos` | #DC4A4A | Videos folder |
| `icon-trash` | #8B8FA0 | Trash |
| `icon-network` | #3B82C4 | Network locations |
| `icon-disk` | #6B7280 | Disk / volume |
| `icon-accent-pdf` | #DC4A4A | PDF accent dot |
| `icon-accent-archive` | #D4782F | Archive accent dot |
| `icon-accent-code` | #1A9E8F | Code accent dot |
| `icon-accent-image` | #8B5CF6 | Image accent dot |
| `icon-accent-audio` | #C74B8A | Audio accent dot |
| `icon-accent-video` | #DC4A4A | Video accent dot |
| `sidebar-symbol` | #5A5E6B | Sidebar monochrome symbols (rest) |
| `sidebar-symbol-selected` | #FFFFFF | Sidebar symbols inside selection capsule |

#### Dark theme (Obsidian Black)
| Role | Hex | Usage |
|---|---|---|
| `icon-neutral` | #B0B5C3 | Generic folder, generic file, text, code, executable |
| `icon-home` | #5BA3F5 | Home folder |
| `icon-desktop` | #8FAED0 | Desktop folder |
| `icon-documents` | #3CC4B4 | Documents folder |
| `icon-downloads` | #E8944D | Downloads folder |
| `icon-music` | #E06BA5 | Music folder |
| `icon-pictures` | #A78BFA | Pictures folder |
| `icon-videos` | #F06868 | Videos folder |
| `icon-trash` | #9CA0AE | Trash |
| `icon-network` | #5B9FD8 | Network locations |
| `icon-disk` | #9CA3AF | Disk / volume |
| `icon-accent-pdf` | #F06868 | PDF accent dot |
| `icon-accent-archive` | #E8944D | Archive accent dot |
| `icon-accent-code` | #3CC4B4 | Code accent dot |
| `icon-accent-image` | #A78BFA | Image accent dot |
| `icon-accent-audio` | #E06BA5 | Audio accent dot |
| `icon-accent-video` | #F06868 | Video accent dot |
| `sidebar-symbol` | #B0B5C3 | Sidebar monochrome symbols (rest) |
| `sidebar-symbol-selected` | #FFFFFF | Sidebar symbols inside selection capsule |

### 2.3 SVG path data — 24×24

All paths assume `viewBox="0 0 24 24"`. Fill rules use `fill-rule="evenodd"` where noted. Stroke-based icons specify `stroke-width="1.5"` `stroke-linecap="round"` `stroke-linejoin="round"` and `fill="none"`.

#### folder (generic)
```
M3 7C3 5.89543 3.89543 5 5 5H9L11 7H19C20.1046 7 21 7.89543 21 9V19C21 20.1046 20.1046 21 19 21H5C3.89543 21 3 20.1046 3 19V7Z
```
Fill: `icon-neutral`. No stroke.

#### home
```
M3 7C3 5.89543 3.89543 5 5 5H9L11 7H19C20.1046 7 21 7.89543 21 9V19C21 20.1046 20.1046 21 19 21H5C3.89543 21 3 20.1046 3 19V7Z
```
Fill: `icon-home`. Same geometry as generic folder; differentiated by tint only. A small house glyph is NOT added — the tint alone carries the semantic distinction at 16 px sidebar size, avoiding clutter.

#### desktop
```
M3 7C3 5.89543 3.89543 5 5 5H9L11 7H19C20.1046 7 21 7.89543 21 9V19C21 20.1046 20.1046 21 19 21H5C3.89543 21 3 20.1046 3 19V7Z
```
Fill: `icon-desktop`. Tint-only differentiation.

#### documents
```
M3 7C3 5.89543 3.89543 5 5 5H9L11 7H19C20.1046 7 21 7.89543 21 9V19C21 20.1046 20.1046 21 19 21H5C3.89543 21 3 20.1046 3 19V7Z
```
Fill: `icon-documents`. Tint-only differentiation.

#### downloads
```
M3 7C3 5.89543 3.89543 5 5 5H9L11 7H19C20.1046 7 21 7.89543 21 9V19C21 20.1046 20.1046 21 19 21H5C3.89543 21 3 20.1046 3 19V7Z
```
Fill: `icon-downloads`. Tint-only differentiation.

#### music
```
M3 7C3 5.89543 3.89543 5 5 5H9L11 7H19C20.1046 7 21 7.89543 21 9V19C21 20.1046 20.1046 21 19 21H5C3.89543 21 3 20.1046 3 19V7Z
```
Fill: `icon-music`. Tint-only differentiation.

#### pictures
```
M3 7C3 5.89543 3.89543 5 5 5H9L11 7H19C20.1046 7 21 7.89543 21 9V19C21 20.1046 20.1046 21 19 21H5C3.89543 21 3 20.1046 3 19V7Z
```
Fill: `icon-pictures`. Tint-only differentiation.

#### videos
```
M3 7C3 5.89543 3.89543 5 5 5H9L11 7H19C20.1046 7 21 7.89543 21 9V19C21 20.1046 20.1046 21 19 21H5C3.89543 21 3 20.1046 3 19V7Z
```
Fill: `icon-videos`. Tint-only differentiation.

#### trash
```
M6 7H18L17 20C16.8954 20.5523 16.4103 21 15.8478 21H8.15217C7.58972 21 7.10457 20.5523 7 20L6 7ZM4 7H20M9 7V4C9 3.44772 9.44772 3 10 3H14C14.5523 3 15 3.44772 15 4V7M10 11V17M14 11V17
```
Stroke: `icon-trash`. `fill="none"` `stroke-width="1.5"` `stroke-linecap="round"` `stroke-linejoin="round"`. Open-top bin with lid line and two vertical interior lines. Distinct from folder family.

#### generic-file
```
M6 2C4.89543 2 4 2.89543 4 4V20C4 21.1046 4.89543 22 6 22H18C19.1046 22 20 21.1046 20 20V8L14 2H6ZM14 2V8H20
```
Fill: `icon-neutral`. Folded-corner document silhouette. Base for all file-type icons below.

#### text
```
M6 2C4.89543 2 4 2.89543 4 4V20C4 21.1046 4.89543 22 6 22H18C19.1046 22 20 21.1046 20 20V8L14 2H6ZM14 2V8H20M8 13H16M8 17H13
```
Fill: `icon-neutral`. Document silhouette with two horizontal text lines.

#### image
```
M6 2C4.89543 2 4 2.89543 4 4V20C4 21.1046 4.89543 22 6 22H18C19.1046 22 20 21.1046 20 20V8L14 2H6ZM14 2V8H20M8 17L10.5 14L12.5 16L14.5 13.5L17 17H8Z
```
Fill: `icon-neutral`. Document with mountain/landscape polyline in lower third. Accent dot (`icon-accent-image`, r=1.5, cx=17, cy=5) added at ≥ 32 px render size only.

#### audio
```
M6 2C4.89543 2 4 2.89543 4 4V20C4 21.1046 4.89543 22 6 22H18C19.1046 22 20 21.1046 20 20V8L14 2H6ZM14 2V8H20M10 14C10 14 10 12 12 12C14 12 14 14 14 14V17C14 17 14 19 12 19C10 19 10 17 10 17V14Z
```
Fill: `icon-neutral`. Document with music note silhouette in lower half. Accent dot (`icon-accent-audio`) at ≥ 32 px.

#### video
```
M6 2C4.89543 2 4 2.89543 4 4V20C4 21.1046 4.89543 22 6 22H18C19.1046 22 20 21.1046 20 20V8L14 2H6ZM14 2V8H20M9 13L16 16.5L9 20V13Z
```
Fill: `icon-neutral`. Document with play triangle in lower half. Accent dot (`icon-accent-video`) at ≥ 32 px.

#### pdf
```
M6 2C4.89543 2 4 2.89543 4 4V20C4 21.1046 4.89543 22 6 22H18C19.1046 22 20 21.1046 20 20V8L14 2H6ZM14 2V8H20M8 14H11C12.1046 14 13 14.8954 13 16C13 17.1046 12.1046 18 11 18H8V14Z
```
Fill: `icon-neutral`. Document with "P"-shaped badge in lower-left quadrant. Accent dot (`icon-accent-pdf`) at ≥ 32 px.

#### archive
```
M6 2C4.89543 2 4 2.89543 4 4V20C4 21.1046 4.89543 22 6 22H18C19.1046 22 20 21.1046 20 20V8L14 2H6ZM14 2V8H20M11 11H13V13H11V11ZM11 14H13V16H11V14ZM11 17H13V19H11V17Z
```
Fill: `icon-neutral`. Document with three stacked zipper squares down the centre. Accent dot (`icon-accent-archive`) at ≥ 32 px.

#### code
```
M6 2C4.89543 2 4 2.89543 4 4V20C4 21.1046 4.89543 22 6 22H18C19.1046 22 20 21.1046 20 20V8L14 2H6ZM14 2V8H20M9 14L7 16.5L9 19M15 14L17 16.5L15 19M13 13L11 20
```
Fill: `icon-neutral`. Document with angle-bracket and slash code symbol. Accent dot (`icon-accent-code`) at ≥ 32 px.

#### executable
```
M6 2C4.89543 2 4 2.89543 4 4V20C4 21.1046 4.89543 22 6 22H18C19.1046 22 20 21.1046 20 20V8L14 2H6ZM14 2V8H20M9 14H15M9 17H15M12 11V20
```
Fill: `icon-neutral`. Document with terminal/command-line bars. No accent dot — executable is neutral-grey to avoid implying safety or danger.

#### disk
```
M4 6C4 4.89543 4.89543 4 6 4H18C19.1046 4 20 4.89543 20 6V18C20 19.1046 19.1046 20 18 20H6C4.89543 20 4 19.1046 4 18V6ZM8 4V8H16V4M7 14H17
```
Fill: `icon-disk`. Rounded rectangle with top slot line and bottom label band. Distinct from folder and document families.

#### network
```
M12 2C6.47715 2 2 6.47715 2 12C2 17.5228 6.47715 22 12 22C17.5228 22 22 17.5228 22 12C22 6.47715 17.5228 2 12 2ZM2 12H22M12 2C14.5013 4.73835 15.9228 8.29203 16 12C15.9228 15.708 14.5013 19.2616 12 22C9.49872 19.2616 8.07725 15.708 8 12C8.07725 8.29203 9.49872 4.73835 12 2Z
```
Fill: `icon-network`. Globe with meridian and equator lines. Used for network locations in sidebar and network-mounted files in list/grid.

### 2.4 SVG path data — 64×64

All paths assume `viewBox="0 0 64 64"`. These are NOT scaled 24 px paths; they include interior detail appropriate for grid view.

#### folder (generic, 64)
```
M8 18C8 14.6863 10.6863 12 14 12H24L29 17H50C53.3137 17 56 19.6863 56 23V50C56 53.3137 53.3137 56 50 56H14C10.6863 56 8 53.3137 8 50V18Z
```
Fill: `icon-neutral`. Proportionally wider tab than 24 px version. Interior: subtle horizontal crease line at y=34 (`M12 34H52`, stroke `icon-neutral` × 0.3 alpha, 1 px) to suggest folder depth without gradient.

#### home (64)
Same geometry as generic folder 64. Fill: `icon-home`.

#### desktop (64)
Same geometry as generic folder 64. Fill: `icon-desktop`.

#### documents (64)
Same geometry as generic folder 64. Fill: `icon-documents`.

#### downloads (64)
Same geometry as generic folder 64. Fill: `icon-downloads`.

#### music (64)
Same geometry as generic folder 64. Fill: `icon-music`.

#### pictures (64)
Same geometry as generic folder 64. Fill: `icon-pictures`.

#### videos (64)
Same geometry as generic folder 64. Fill: `icon-videos`.

#### trash (64)
```
M16 18H48L45.5 52C45.2239 54.7614 42.8969 57 40.1217 57H23.8783C21.1031 57 18.7761 54.7614 18.5 52L16 18ZM10 18H54M24 18V10C24 8.89543 24.8954 8 26 8H38C39.1046 8 40 8.89543 40 10V18M26 28V47M38 28V47M32 28V47
```
Stroke: `icon-trash`. `fill="none"` `stroke-width="2.5"` `stroke-linecap="round"` `stroke-linejoin="round"`. Three vertical interior ribs (vs two at 24 px) for legibility at grid size. Lid handle proportionally taller.

#### generic-file (64)
```
M16 4C12.6863 4 10 6.68629 10 10V54C10 57.3137 12.6863 60 16 60H48C51.3137 60 54 57.3137 54 54V20L38 4H16ZM38 4V20H54
```
Fill: `icon-neutral`. Fold corner is proportionally larger. Interior: three faint horizontal ruled lines at y=32, 40, 48 (`M18 32H46 M18 40H46 M18 48H38`, stroke `icon-neutral` × 0.2 alpha, 1 px) suggesting text content.

#### text (64)
```
M16 4C12.6863 4 10 6.68629 10 10V54C10 57.3137 12.6863 60 16 60H48C51.3137 60 54 57.3137 54 54V20L38 4H16ZM38 4V20H54M20 34H44M20 42H38M20 50H32
```
Fill: `icon-neutral`. Three explicit text lines of decreasing width.

#### image (64)
```
M16 4C12.6863 4 10 6.68629 10 10V54C10 57.3137 12.6863 60 16 60H48C51.3137 60 54 57.3137 54 54V20L38 4H16ZM38 4V20H54M20 48L27 38L33 44L39 35L48 48H20Z
```
Fill: `icon-neutral`. Mountain landscape with two peaks. Sun circle (r=3, cx=44, cy=28) in upper-right of document body. Accent dot (`icon-accent-image`, r=3, cx=48, cy=10) always rendered at 64 px.

#### audio (64)
```
M16 4C12.6863 4 10 6.68629 10 10V54C10 57.3137 12.6863 60 16 60H48C51.3137 60 54 57.3137 54 54V20L38 4H16ZM38 4V20H54M26 36C26 36 26 30 32 30C38 30 38 36 38 36V46C38 46 38 52 32 52C26 52 26 46 26 46V36ZM32 26V30
```
Fill: `icon-neutral`. Music note with stem and flag, centred in document body. Accent dot (`icon-accent-audio`, r=3, cx=48, cy=10).

#### video (64)
```
M16 4C12.6863 4 10 6.68629 10 10V54C10 57.3137 12.6863 60 16 60H48C51.3137 60 54 57.3137 54 54V20L38 4H16ZM38 4V20H54M24 34L42 43L24 52V34Z
```
Fill: `icon-neutral`. Play triangle centred in document body. Accent dot (`icon-accent-video`, r=3, cx=48, cy=10).

#### pdf (64)
```
M16 4C12.6863 4 10 6.68629 10 10V54C10 57.3137 12.6863 60 16 60H48C51.3137 60 54 57.3137 54 54V20L38 4H16ZM38 4V20H54M20 36H28C30.2091 36 32 37.7909 32 40C32 42.2091 30.2091 44 28 44H24V48H20V36Z
```
Fill: `icon-neutral`. Bold "P" letterform in lower-left quadrant. Accent dot (`icon-accent-pdf`, r=3, cx=48, cy=10).

#### archive (64)
```
M16 4C12.6863 4 10 6.68629 10 10V54C10 57.3137 12.6863 60 16 60H48C51.3137 60 54 57.3137 54 54V20L38 4H16ZM38 4V20H54M29 26H35V32H29V26ZM29 34H35V40H29V34ZM29 42H35V48H29V42ZM29 50H35V56H29V50Z
```
Fill: `icon-neutral`. Four stacked zipper squares (vs three at 24 px) running vertically. Accent dot (`icon-accent-archive`, r=3, cx=48, cy=10).

#### code (64)
```
M16 4C12.6863 4 10 6.68629 10 10V54C10 57.3137 12.6863 60 16 60H48C51.3137 60 54 57.3137 54 54V20L38 4H16ZM38 4V20H54M22 36L16 43L22 50M42 36L48 43L42 50M35 32L29 54
```
Fill: `icon-neutral`. Angle brackets and forward-slash code symbol, proportionally larger. Accent dot (`icon-accent-code`, r=3, cx=48, cy=10).

#### executable (64)
```
M16 4C12.6863 4 10 6.68629 10 10V54C10 57.3137 12.6863 60 16 60H48C51.3137 60 54 57.3137 54 54V20L38 4H16ZM38 4V20H54M22 34H42M22 42H42M22 50H36M32 28V56
```
Fill: `icon-neutral`. Terminal window with command prompt bar and cursor line. No accent dot.

#### disk (64)
```
M10 14C10 10.6863 12.6863 8 16 8H48C51.3137 8 54 10.6863 54 14V50C54 53.3137 51.3137 56 48 56H16C12.6863 56 10 53.3137 10 50V14ZM20 8V18H44V8M18 38H46
```
Fill: `icon-disk`. Rounded rectangle with drive slot and label band. Interior: small LED indicator circle (r=2, cx=48, cy=48) in `icon-disk` × 0.5 alpha.

#### network (64)
```
M32 4C16.536 4 4 16.536 4 32C4 47.464 16.536 60 32 60C47.464 60 60 47.464 60 32C60 16.536 47.464 4 32 4ZM4 32H60M32 4C38.6275 11.3023 42.4612 20.8114 42.6667 32C42.4612 43.1886 38.6275 52.6977 32 60C25.3725 52.6977 21.5388 43.1886 21.3333 32C21.5388 20.8114 25.3725 11.3023 32 4ZM14 14L50 50M50 14L14 50
```
Fill: `icon-network`. Globe with equator, meridian, and two diagonal cross-hatch lines for visual richness at 64 px. At 24 px the cross-hatch is omitted to maintain legibility.

---

## 3. Sidebar

### 3.1 Layout model
The sidebar is a frosted card per `card-glass.md` §3.2 (Files row: "Sidebar (locations, bookmarks)" is a card). All dimensions below are at scale factor 1×.

### 3.2 Row geometry
| Element | Value | Notes |
|---|---|---|
| Row height | 28 px | Fixed. Matches macOS Finder sidebar density. |
| Icon size | 16 × 16 px | Monochrome or subtly tinted symbol. Rendered from 24 px SVG paths scaled to 16 px (integer-aligned). |
| Icon-to-label gap | 8 px | From icon right edge to label left edge. |
| Label font | System UI, 13 px, regular weight | `text_primary` token. Single line, ellipsis overflow. |
| Label baseline alignment | Aligned to icon optical centre | Icon is vertically centred in the 28 px row; label baseline sits at row vertical centre + 4.5 px (optical centre for 13 px system UI). |
| Left padding (row content start) | 12 px | From sidebar card inner left edge to icon left edge. |
| Right padding | 12 px | From label/trailing element right edge to sidebar card inner right edge. |
| Top padding (first row to card top) | 8 px | Below section header or card top edge. |
| Bottom padding (last row to card bottom) | 8 px | Above card bottom edge. |

### 3.3 Section headers
| Element | Value | Notes |
|---|---|---|
| Font | System UI, 11 px, semibold (600) | `text_secondary_on_glass` token (§4.3 of card-glass.md). |
| Uppercase | Yes | "FAVOURITES", "LOCATIONS", "TAGS". |
| Letter spacing | +0.5 px | Optical compensation for small caps. |
| Height | 20 px | Includes vertical breathing room. |
| Top margin (above header) | 16 px | From previous section's last row bottom to header top. 8 px if first section in sidebar. |
| Bottom margin (below header) | 4 px | From header bottom to first row top. |
| Left padding | 12 px | Aligns with row content left edge. |
| Collapse chevron | 10 × 10 px, right-aligned in header row | `text_secondary_on_glass`. Rotates 90° on collapse. Hit target extends to full header row width. |

### 3.4 Selection capsule
| Property | Value | Notes |
|---|---|---|
| Shape | Capsule (border-radius = row-height / 2 = 14 px) | Full-pill shape per liquid-glass geometry language. |
| Height | 28 px | Matches row height exactly. |
| Left/right inset | 6 px | Capsule starts 6 px from card inner left edge, ends 6 px from card inner right edge. |
| Fill (dark) | `selected` token at 0.22 α | Slightly higher than card-glass §4.4 list-row value (0.18) because sidebar rows are shorter and need stronger figure-ground separation. |
| Fill (light) | `selected` token at 0.16 α | Same rationale. |
| Icon colour when selected | `sidebar-symbol-selected` (#FFFFFF) | Ensures legibility against filled capsule. |
| Label colour when selected | `text_primary` (unchanged) | Already meets contrast on selection fill per card-glass §4.1. |
| Transition | 140 ms, standard ease | Matches card-glass §5.1 focus-enter timing. |

### 3.5 Hover state
| Property | Value | Notes |
|---|---|---|
| Background | `text_primary` at 0.06 α | Subtle pre-selection cue. Capsule shape, same insets as selection. |
| Icon/label colour | Unchanged | No colour shift on hover. |
| Transition | 120 ms, ease-out | Matches card-glass §5.1 hover timing. |

### 3.6 Collapse behaviour
- Each section header is collapsible. Clicking the header or its chevron toggles visibility of that section's rows.
- Collapsed state: section header remains visible; rows animate out with a 140 ms height transition (standard ease). Chevron rotates from downward (▼) to rightward (▶).
- Expanded/collapsed state persists per-session (not stored to disk). Default: all sections expanded.
- When a section is collapsed, the top margin of the next section's header reduces from 16 px to 8 px to avoid excessive whitespace.

### 3.7 Sidebar width
- Minimum: 180 px. Maximum: 280 px. Default: 220 px.
- Width is user-adjustable via drag on the sidebar-content gutter boundary. The 8 px clear gutter between sidebar card and content card (`card-glass.md` §2.1) serves as the resize handle zone.
- At widths below 200 px, labels truncate with ellipsis. At widths above 240 px, labels have extra trailing space but do not increase font size.

### 3.8 ASCII mockup
```
┌──────────────────────┐ ← sidebar card (frosted, 12px radius)
│                      │
│  FAVOURITES          │ ← 11px semibold, uppercase, secondary
│  ▾                   │ ← collapse chevron
│                      │
│  [🏠] Home           │ ← 28px row, 16px icon, 13px label
│  [⏱] Recent          │
│  [★] Starred         │ ← selected: capsule fill, white icon
│                      │
│  LOCATIONS           │ ← 16px top margin from prev section
│  ▾                   │
│                      │
│  [📁] Documents      │
│  [⬇] Downloads       │
│  [🖼] Pictures        │
│  [🎵] Music           │
│  [💿] Sankasi Disk    │
│  [🌐] Network         │
│                      │
│  TAGS                │
│  ▾                   │
│                      │
│  [●] Work            │ ← tag dot, 8px diameter
│  [●] Personal        │
│                      │
└──────────────────────┘
↑ 12px left pad  ↑ 12px right pad
```

---

## 4. List and Grid Views

### 4.1 List view
| Property | Value | Notes |
|---|---|---|
| Icon size | 16 × 16 px | Same as sidebar. Consistent scanning rhythm across sidebar and list. |
| Row height | 28 px | Matches sidebar row height for visual continuity when scanning horizontally between sidebar and list. |
| Icon-to-label gap | 8 px | Same as sidebar. |
| Label font | System UI, 13 px, regular | `text_primary`. Single line, ellipsis overflow. |
| Secondary info (size, date) | System UI, 11 px, regular | `text_secondary_on_glass`. Right-aligned in its column. |
| Column gutters | 12 px | Between name, size, date, type columns. |
| Left padding (list content area) | 12 px | From file-grid card inner left edge to first icon. |
| Selection | Full-row fill, `selected` token at 0.18 α dark / 0.14 α light | Per card-glass §4.4. Text remains `text_primary`. Icon remains its semantic colour (does NOT turn white — white icons are sidebar-only). |
| Hover | Full-row `text_primary` at 0.05 α | Subtler than sidebar hover because list rows contain more content. |
| Focus ring | 2 px inset, `focus_ring` token | Per card-glass §4.4. |

### 4.2 Grid view
| Property | Value | Notes |
|---|---|---|
| Icon size | 64 × 64 px | Uses dedicated 64 px SVG paths from §2.4. |
| Cell width | 96 px | 64 px icon + 16 px horizontal padding each side. |
| Cell height | 96 px | 64 px icon + 4 px top breathing room + 28 px label zone. |
| Label font | System UI, 11 px, regular | `text_primary`. Max 2 lines, word-wrap, ellipsis on overflow. Line height 14 px. |
| Label zone height | 28 px | Accommodates 2 lines at 11/14. Single-line labels vertically centre within this zone. |
| Cell-to-cell gap | 8 px | Horizontal and vertical. Matches card-glass §2.1 card-to-card gutter. |
| Grid padding (inside file-grid card) | 12 px all sides | Matches card-glass §2.1 card-to-window-edge margins. |
| Selection | Cell fill, `selected` token at 0.22 α dark / 0.16 α light, border-radius 8 px | Slightly stronger than list selection because grid cells are isolated visual units. Label remains `text_primary`. Icon retains semantic colour. |
| Hover | Cell fill, `text_primary` at 0.06 α, border-radius 8 px | Matches sidebar hover intensity. |
| Focus ring | 2 px inset, `focus_ring` token, border-radius 8 px | Per card-glass §4.4. |
| Label wrapping | Word-break at word boundaries. Hyphenation disabled. If filename exceeds 2 lines, second line truncates with ellipsis. | Prevents grid layout instability from long filenames. |

### 4.3 Thumbnail override
For image, video, and PDF files in grid view, the 64 × 64 icon is replaced by a thumbnail when available. The thumbnail occupies the same 64 × 64 zone with border-radius 4 px. If thumbnail generation fails or is pending, the file-type icon is shown as fallback. Thumbnails are generated at 128 × 128 px (2× for retina) and downscaled.

### 4.4 View switching
- Toolbar toggle switches between list and grid instantly (no animation). Scroll position and selection are preserved per-view.
- The file-grid card (`card-glass.md` §3.2) contains whichever view is active. Switching does not recreate the card; only the internal layout changes.

---

## Appendix A — Builder Checklist

| Area | Item | Spec section | Acceptance |
|---|---|---|---|
| icons/24 | All 20 icons render at 24×24 with correct viewBox | §2.3 | Path data matches spec; no clipping |
| icons/64 | All 20 icons render at 64×64 with correct viewBox | §2.4 | Interior detail visible; not scaled 24 px |
| icons/colour | Light and dark theme fills match §2.2 tables | §2.2 | Hex values verified in both themes |
| icons/style | No outlines, no gradients, no inner shadows | §2.1 | Flat fill only; complies with look-and-feel §11 |
| icons/weight | Uniform 1.5 px stroke at 24 px base for stroke icons | §2.1 | Measured at 1× and 2× |
| sidebar | Row height 28 px, icon 16 px, label 13 px | §3.2 | Pixel-exact at 1× |
| sidebar | Section headers 11 px semibold uppercase | §3.3 | Correct token, letter-spacing |
| sidebar | Selection capsule 14 px radius, correct α per theme | §3.4 | Visual match to mockup |
| sidebar | Collapse animation 140 ms standard ease | §3.6 | No velocity discontinuity |
| sidebar | Width adjustable 180–280 px, default 220 px | §3.7 | Resize handle in 8 px gutter zone |
| list | Icon 16 px, row 28 px, selection full-row | §4.1 | Matches sidebar rhythm |
| grid | Icon 64 px, cell 96×96, label max 2 lines | §4.2 | Uses §2.4 paths, not scaled |
| grid | Thumbnail fallback to icon on failure | §4.3 | No broken-image placeholder |
| theme | `sidebar-symbol-selected` token added | §2.2 | Present in both themes |
| accessibility | All icons meet 3:1 contrast against card surface | §2.2 | Verified at worst-case backdrop |
| reduced-transparency | Icons render identically; sidebar/list/grid backgrounds become opaque per card-glass §5.2 | §5.2 | No behavioural change to icons |

## Appendix B — Relationship to Existing Specs

| Existing spec | How this spec relates |
|---|---|
| `card-glass.md` §3.2 | Sidebar, file-grid, and preview pane are frosted cards; this spec defines their internal icon and row geometry |
| `card-glass.md` §4.4 | Selection and focus states on cards; this spec refines sidebar selection α and adds white-icon-selected variant |
| `owner-reference/liquid-glass.md` | Icons stay flat (compliant); sidebar capsule uses pill geometry from liquid-glass language |
| `files-browser-ux.txt` screen 01 | Sidebar destinations match this spec's section structure; icon style updated from colourful tiles to flat symbols |
| `look-and-feel.md` §11 | No outlines on icons; depth via flat colour contrast only |
| `depth-text-glass.md` §4.1 | Text contrast on frosted cards applies to sidebar labels and list/grid labels unchanged |