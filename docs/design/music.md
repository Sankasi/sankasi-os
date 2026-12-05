# Sankasi Music — Visual Spec (Dark Theme)

Owner-approved visual contract for the Music app window. All values are token
references from `look-and-feel.md`, `depth-text-glass-rev1.md` and
`focus-ring-and-rulings.md`. Never use literal hex in UI code; the hex values
below are quoted from the token definitions for reference only.

---

## 0. Scope and constraints

- **Window size:** 1100 × 720 px logical (BL2874 grid + sidebar + now-playing bar fit).
- **Theme:** Obsidian Black (dark) factory default (`look-and-feel.md` §0).
- **Typography:** Inter Variable, body 13 px / 18 px line-height (`look-and-feel.md` §5).
- **Spacing base unit:** 4 px (`look-and-feel.md` §6).
- **No gloss, no glare, no specular bands.** Depth from shadows and blur only
  (`depth-text-glass-rev1.md` preamble).
- **Focus ring:** 2-colour (outer + inner), keyboard-only, instant appearance
  (`focus-ring-and-rulings.md` §2).

---

## 1. Window frame

| Property | Value | Source |
|---|---|---|
| Width × height | 1100 × 720 px logical | Task brief |
| Corner radius | `lg` = 14 px | `look-and-feel.md` §7 |
| Elevation (active) | e4: contact 1/2/0.22, ambient 4/8/0.16 + 16/32/0.30 + 40/80/0.32 | `look-and-feel.md` §8 |
| Border (active) | 1 px `border` token outline | `look-and-feel.md` §3.3 |
| Title bar height | 28 px | `look-and-feel.md` §3 |
| Title bar background | `title_bar` token, glass: blur 32 px, sat 0.65, tint α 0.72 dark | `depth-text-glass-rev1.md` §2.1 |
| Title bar noise | Luminance-only α 0.010 | `depth-text-glass-rev1.md` §1.1 |
| Traffic lights | 12 px diameter, 16 px gap (28 px c-to-c), 8 px left padding | `look-and-feel.md` §3.1 |
| Traffic-light colours | Close `#E8645A`, Minimize `#E8B44A`, Maximize `#5ABAA8` | `look-and-feel.md` §3.1 |
| Title area | No app name (WN1); drag region | `look-and-feel.md` §3.2, §12 |

---

## 2. Sidebar

| Property | Value | Source |
|---|---|---|
| Width | 200 px | Derived: 5 items × row height + padding fits content |
| Background | `surface` token (opaque pane), elevation e0 | `look-and-feel.md` §8 |
| Padding | `space.5` = 20 px top/bottom, `space.3` = 12 px left/right | `look-and-feel.md` §6 |
| Item height | `row` = 28 px | `look-and-feel.md` §6 |
| Item gap | `space.1` = 4 px | `look-and-feel.md` §6 |
| Item radius | `md` = 10 px | `look-and-feel.md` §7 |
| Item icon | 18 px, `text_secondary` at rest, `text_primary` on hover/selected | `look-and-feel.md` §5 |
| Item label | `headline` 13 px / 20 px, weight 600 | `look-and-feel.md` §5 |
| Selected item | Opaque `selected` surface, 3 px `accent` left marker | `look-and-feel.md` §4 |
| Hover item | `hover` token fill behind, radius `md` | `look-and-feel.md` §4 |
| Focus ring | 2 px inset, outer `#FFFFFF` + inner `#0A1828`, radius = element − 1 px (min 2 px) | `focus-ring-and-rulings.md` §2.1–2.2 |
| Items (top to bottom) | Albums, Artists, Songs, Playlists, Queue | Task brief |
| Divider below Queue | 1 px `divider` at 40 % opacity, 8 px vertical margin | `look-and-feel.md` §2.3 |

---

## 3. Albums grid

| Property | Value | Source |
|---|---|---|
| Cover size | 180 × 180 px | BL2874 |
| Grid gap | 12 px | BL2874 |
| Content padding | `space.6` = 24 px all sides | `look-and-feel.md` §6 |
| Tile width | 180 px (cover) | BL2874 |
| Title | `body` 13 px / 18 px, 2-line clamp, `text_primary` | BL2874, `look-and-feel.md` §5 |
| Artist caption | `caption` 12 px / 16 px, `text_secondary` | BL2874, `look-and-feel.md` §5 |
| Text block top margin | `space.2` = 8 px below cover | `look-and-feel.md` §6 |
| Title-to-artist gap | `space.1` = 4 px | `look-and-feel.md` §6 |
| Tile hover | `hover` fill behind cover+text group, radius `lg` = 14 px | `look-and-feel.md` §4, §7 |
| Tile focus | 2-colour ring inset, outer `#FFFFFF` + inner `#0A1828` | `focus-ring-and-rulings.md` §2 |
| Generated gradient fallback | Deterministic from album-name hash; two-stop linear gradient at 135°; no text or icon overlay | BL2874, theme-generation.md §5 |
| Sort control | Top-right of content area; `caption` dropdown trigger, `text_muted` at rest | BL2874 |

### 3.1 Generated gradient palette (dark theme)

Six deterministic pairs drawn from accent-adjacent hues. Hash the album name
(mod 6) to select. All stops are opaque; no gloss overlay.

| Index | Stop 1 | Stop 2 |
|---|---|---|
| 0 | `#3569BD` (accent) | `#1A3A5C` |
| 1 | `#5ABAA8` (teal identity) | `#1A3D38` |
| 2 | `#E8B44A` (amber identity) | `#4A3A1A` |
| 3 | `#E8645A` (coral identity) | `#4A1A1A` |
| 4 | `#6AAFE6` (text_link) | `#1A2A4A` |
| 5 | `#5A9FD4` (text_action) | `#1A2838` |

---

## 4. Album detail view

Replaces the grid when an album is selected. Same content padding as §3.

| Element | Value | Source |
|---|---|---|
| Cover | 240 × 240 px, radius `lg` = 14 px | Scaled up from grid; `look-and-feel.md` §7 |
| Title | `title2` 20 px / 26 px, weight 600, `text_primary` | `look-and-feel.md` §5 |
| Artist | `body` 13 px / 18 px, `text_secondary` | `look-and-feel.md` §5 |
| Year / track count | `caption` 12 px / 16 px, `text_muted` | `look-and-feel.md` §5 |
| Metadata block left margin | `space.6` = 24 px right of cover | `look-and-feel.md` §6 |
| Tracklist top margin | `space.6` = 24 px below metadata | `look-and-feel.md` §6 |
| Track row height | `row` = 28 px | `look-and-feel.md` §6 |
| Track number | `mono` 12 px / 18 px, `text_muted`, 32 px column | `look-and-feel.md` §5 |
| Track title | `body` 13 px / 18 px, `text_primary` | `look-and-feel.md` §5 |
| Track duration | `mono` 12 px / 18 px, `text_muted`, right-aligned | `look-and-feel.md` §5 |
| Playing indicator | `accent` dot 6 px replacing track number for active track | `look-and-feel.md` §1.1 active-dot convention |
| Track hover | `hover` fill, full row width, radius `sm` = 6 px | `look-and-feel.md` §4, §7 |
| Back button | Top-left of content area; 28 × 28 hit target, chevron-left 18 px | `look-and-feel.md` §4 pointer target |

---

## 5. Songs list

Full-width list replacing the grid when Songs is selected.

| Property | Value | Source |
|---|---|---|
| Row height | `row` = 28 px | `look-and-feel.md` §6 |
| Columns | # (32 px), Title (flex), Artist (200 px), Album (200 px), Duration (64 px) | Standard music-list proportions |
| Header row | `overline` 11 px / 14 px, weight 600, uppercase, +8 % tracking, `text_muted` | `look-and-feel.md` §5 |
| Header bottom border | 1 px `divider` | `look-and-feel.md` §2.3 |
| Cell text | `body` 13 px / 18 px, `text_primary`; secondary columns `text_secondary` | `look-and-feel.md` §5 |
| Row hover | `hover` fill, full width | `look-and-feel.md` §4 |
| Row selected | `selected` surface, 3 px `accent` left marker | `look-and-feel.md` §4 |
| Alternating rows | None (flat design; hover provides sufficient differentiation) | Design rule: no gloss |

---

## 6. Now-playing bar

Fixed at the bottom of the window, above the content area.

| Property | Value | Source |
|---|---|---|
| Height | 72 px | Accommodates 48 px cover + controls |
| Background | `surface` token, elevation e0 | `look-and-feel.md` §8 |
| Top border | 1 px `divider` at 40 % opacity | `look-and-feel.md` §1.4 inactive-bar convention |
| Horizontal padding | `space.5` = 20 px | `look-and-feel.md` §6 |
| Cover thumbnail | 48 × 48 px, radius `sm` = 6 px | BL2875 queue-row cover size reused |
| Title | `headline` 13 px / 20 px, weight 600, `text_primary` | `look-and-feel.md` §5 |
| Artist | `caption` 12 px / 16 px, `text_secondary` | `look-and-feel.md` §5 |
| Text block left margin | `space.3` = 12 px right of cover | `look-and-feel.md` §6 |
| Scrubber track | 4 px height, pill radius, `border` unfilled, `accent` filled | `look-and-feel.md` §2.4 slider convention |
| Scrubber thumb | 12 × 12 px circle, `accent` fill, appears on hover/scrub | `look-and-feel.md` §2.4 |
| Time labels | `mono` 12 px / 18 px, `text_muted`, flanking scrubber | `look-and-feel.md` §5 |
| Control buttons | 28 × 28 hit targets, 18 px icons, `text_primary` at rest | `look-and-feel.md` §4 pointer target |
| Play/pause | 36 × 36 circular button, `accent` fill, `accent_fg` icon | Primary action (`look-and-feel.md` §4) |
| Button gap | `space.2` = 8 px | `look-and-feel.md` §6 |
| Active toggle (shuffle/repeat) | `accent` icon colour; inactive `text_muted` | `look-and-feel.md` §4 |
| Volume slider | 100 px wide, same track/thumb spec as scrubber | Half of popover 200 px (`look-and-feel.md` §2.4) |
| Volume icon | 18 px speaker, `text_secondary` | `look-and-feel.md` §1.3 |

---

## 7. Queue panel

Slides up from above the now-playing bar.

| Property | Value | Source |
|---|---|---|
| Height | 360 px (or content-fit, max 50 % of window) | Fits ~8 rows + header |
| Animation | 300 ms ease-out slide-up | BL2875, `bl1236-motion.md` §3 |
| Background | `popover` token, glass: blur 18 px, sat 0.95, tint α 0.68 dark | `depth-text-glass-rev1.md` §2.1 |
| Noise | Luminance-only α 0.014 | `depth-text-glass-rev1.md` §1.1 |
| Radius (top corners) | `xl` = 20 px | `look-and-feel.md` §7 (sheet/dialog scale) |
| Top border | 1 px `border` stroke at edge alpha 0.12 | `depth-text-glass-rev1.md` §3 popover perimeter |
| Header | `headline` "Up Next", 12 px bottom padding, 1 px `divider` | `look-and-feel.md` §5 |
| Row height | `row` = 28 px | `look-and-feel.md` §6 |
| Row cover | 48 × 48 px — **exception:** reduced to 24 × 24 px to fit 28 px row with 2 px vertical padding; OR row height raised to 56 px. **Decision: 56 px row height for queue rows** to accommodate 48 px cover per BL2875. | BL2875 |
| Drag handle | 18 × 18 px grip icon, `text_muted`, left of cover | Task brief |
| Title / artist | `body` / `caption`, same as now-playing bar | Consistency |
| Duration | `mono` 12 px, `text_muted`, right-aligned | `look-and-feel.md` §5 |
| Swipe-remove | Right-swipe gesture reveals `danger` background; release completes removal | BL2875 |
| Shuffle / repeat toggles | Header right side, same icon spec as now-playing bar | BL2875 |

**Revised queue row height:** 56 px (to hold 48 × 48 cover per BL2875 without
clipping). This overrides the standard `row` = 28 px for queue rows only.

---

## 8. First-run library scan state

Displayed in the content area when no library exists and a scan is in progress.

| Element | Value | Source |
|---|---|---|
| Container | Centred vertically and horizontally in content area | — |
| Progress bar | 320 px wide, 4 px height, pill radius, `accent` fill on `border` track | `look-and-feel.md` §2.4 slider/progress convention |
| Percentage label | `figure` 32 px / 36 px, weight 500, tabular-nums, `text_primary`, centred above bar | `look-and-feel.md` §5 |
| ETA label | `caption` 12 px / 16 px, `text_muted`, centred below bar | `look-and-feel.md` §5 |
| Status text | `body` "Scanning library…", `text_secondary`, above percentage | BL2873 |
| Bar-to-label gap | `space.2` = 8 px | `look-and-feel.md` §6 |

---

## 9. Empty library state

Displayed when scan completes with zero tracks.

| Element | Value | Source |
|---|---|---|
| Icon | 64 × 64 px music-note outline, `text_muted` | `look-and-feel.md` §5 icon sizing |
| Heading | `title3` 18 px / 24 px, weight 650, `text_primary` | `look-and-feel.md` §5 |
| Body | `body` 13 px / 18 px, `text_secondary`, max-width 400 px, centred | `look-and-feel.md` §5 |
| Action button | Filled `accent` button, `headline` label "Add Music Folder", 28 px height, radius `md` | `look-and-feel.md` §4 primary action |
| Vertical spacing | 16 px between icon/heading/body/button (`space.4`) | `look-and-feel.md` §6 |

---

## 10. Media-key toast (OSD)

Transient overlay shown for 2 s on media-key press.

| Property | Value | Source |
|---|---|---|
| Duration | 2 s | BL2876 |
| Position | Screen-centred, 120 px from bottom | Shell OSD convention |
| Background | `material.hud` glass: blur 24 px, sat 0.8, tint α 0.78 dark | `depth-text-glass-rev1.md` §2.1 |
| Noise | Luminance-only α 0.010 | `depth-text-glass-rev1.md` §1.1 |
| Radius | `lg` = 14 px | `look-and-feel.md` §7 |
| Padding | `space.3` = 12 px | `look-and-feel.md` §6 |
| Cover | 64 × 64 px, radius `sm` = 6 px | BL2876 |
| Title | `headline` 13 px / 20 px, weight 600, `text_primary` | `look-and-feel.md` §5 |
| Artist | `caption` 12 px / 16 px, `text_secondary` | `look-and-feel.md` §5 |
| Layout | Horizontal: cover left, text stack right, 12 px gap | Consistent with now-playing bar |
| Entry animation | Opacity 0 → 1 over `fast` 140 ms standard ease | `look-and-feel.md` §9 |
| Exit animation | Opacity 1 → 0 over `instant` 80 ms | `look-and-feel.md` §9 |

---

## 11. Colour token quick reference (Obsidian Black dark)

All values from `sankasi-themes.json` via the 3 spec documents.

| Token | Hex | Use |
|---|---|---|
| `surface` | `#1A1D23` | Opaque pane background |
| `title_bar` | (glass composite) | Window decoration |
| `popover` | (glass composite) | Queue panel |
| `accent` | `#3569BD` | Filled buttons, selection markers, progress |
| `accent_fg` | `#FFFFFF` | Label on accent |
| `text_primary` | `#F1F3F4` | Body text, headlines |
| `text_secondary` | (derived) | Captions, metadata |
| `text_muted` | (derived) | Hints, disabled, timestamps |
| `text_action` | `#5A9FD4` | Ghost-button labels, inline actions |
| `border` | (derived) | Outlines, dividers |
| `divider` | (derived at 40 %) | Section separators |
| `hover` | (derived) | Hover fill |
| `selected` | (derived) | Persistent selection surface |
| `focus_ring_outer` | `#FFFFFF` | Focus ring outer stroke |
| `focus_ring_inner` | `#0A1828` | Focus ring inner stroke |
| `danger` | (derived) | Destructive actions, swipe-remove |

---

## 12. Motion summary

| Transition | Duration | Easing | Source |
|---|---|---|---|
| Hover fill | 140 ms | standard | `look-and-feel.md` §9 |
| Press feedback | 80 ms | crisp | `look-and-feel.md` §9 |
| Queue slide-up | 300 ms | ease-out | BL2875 |
| Toast fade-in | 140 ms | standard | `look-and-feel.md` §9 |
| Toast fade-out | 80 ms | — | `look-and-feel.md` §9 |
| Focus ring | Instant | — | `focus-ring-and-rulings.md` §2.2 |
| Active/inactive cross-fade | 140 ms | standard | `look-and-feel.md` §3.3 |

Respect `prefers-reduced-motion`: all durations become 0 ms
(`look-and-feel.md` §9).

---

## 13. Accessibility

- Body text ≥ 4.5:1 contrast on its surface (`look-and-feel.md` §5).
- Focus ring ≥ 3:1 outer vs surface, inner vs text (`focus-ring-and-rulings.md` §2.3).
- Status never conveyed by colour alone (`look-and-feel.md` §5).
- All interactive elements reachable by keyboard; focus order matches visual order (`look-and-feel.md` §11).
- Pointer target minimum 28 × 28 px (`look-and-feel.md` §6).