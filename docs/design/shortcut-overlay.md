# Sankasi OS — Keyboard Shortcut Overlay Spec

Owner-approved visual specification for the Super-key shortcut overlay (BL2641–BL2645).
All values are exact logical pixels at scale factor 1; the compositor scales uniformly.
Dark theme (Obsidian Black) is the factory default (`look-and-feel.md` §0).

---

## 1. Trigger and dismiss behaviour

| Property | Value | Source |
|---|---|---|
| Trigger key | `Super_L` or `Super_R` | `shortcuts.txt` lines 29, 32 |
| Hold threshold | 300 ms | `rows.txt` BL2641 |
| Dismiss trigger | Super key release | `rows.txt` BL2641 |
| Fade-out duration | 180 ms, opacity 1 → 0 | `rows.txt` BL2641 |
| Fade-out easing | `standard` cubic-bezier(0.2, 0.8, 0.2, 1) | `look-and-feel.md` §9 |
| No-trigger window | < 300 ms hold allows normal Super+key combos | `rows.txt` BL2641 |
| Reduce-motion override | Instant appear/disappear (0 ms) | `rows.txt` BL2645, `look-and-feel.md` §9 |

---

## 2. Backdrop

| Property | Value | Source |
|---|---|---|
| Coverage | Full screen | `rows.txt` BL2641 |
| Colour | `rgba(0,0,0,0.6)` dark theme | `rows.txt` BL2641 |
| High-contrast override | `rgba(0,0,0,0.8)` | `rows.txt` BL2645 |
| Reduce-transparency override | Solid `surface` token, no transparency | `look-and-feel.md` §8 |

The backdrop sits above all windows but below the overlay container. It uses a flat
fill with no blur, no noise, no gradient — consistent with the "no gloss, no glare"
owner rule (`depth-text-glass-rev1.md` preamble).

---

## 3. Overlay container

| Property | Value | Source |
|---|---|---|
| Width | 540 px | `rows.txt` BL2642 (fits 4×3 grid) |
| Height | 320 px | `rows.txt` BL2642 |
| Position | Centred on screen (both axes) | `rows.txt` BL2641 |
| Radius | `md` = 10 px | `rows.txt` BL2641, `look-and-feel.md` §7 |
| Material | `material.popover` | `rows.txt` BL2641 |
| Elevation | e2 (`surface.popover`) | `look-and-feel.md` §8 |
| Padding | 16 px all sides (`space.4`) | `look-and-feel.md` §6 |
| Border | 1 px `border` stroke at full opacity | `look-and-feel.md` §2 |
| Perimeter ring | Edge alpha 0.12 dark, inner catch-light 0.035 dark | `look-and-feel.md` §2, `depth-text-glass-rev1.md` §4.2 |
| Noise | Luminance-only, α = 0.014 dark | `depth-text-glass-rev1.md` §1.1 |
| Blur | 18 px | `depth-text-glass-rev1.md` §2.1 |
| Saturation | 0.95 | `depth-text-glass-rev1.md` §2.1 |
| Tint alpha | 0.68 dark | `depth-text-glass-rev1.md` §2.1 |

### 3.1 Internal layout

Content area after padding: 540 − 2×16 = **508 px** wide, 320 − 2×16 = **288 px** tall.

Grid: 4 columns × 3 rows of shortcut cards.

| Property | Value | Source |
|---|---|---|
| Card size | 120 × 80 px | `rows.txt` BL2641, BL2642 |
| Card gap | 12 px horizontal and vertical (`space.3`) | `rows.txt` BL2641, `look-and-feel.md` §6 |
| Grid width | 4×120 + 3×12 = 516 px | derived |
| Grid height | 3×80 + 2×12 = 264 px | derived |
| Grid horizontal offset | (508 − 516) / 2 = −4 px → clamp to 0; use 16 px left pad + centred remainder | adjusted |
| Customise link position | Bottom-right, 12 px from overlay inner edge (`space.3`) | `rows.txt` BL2644 |

The grid is horizontally centred within the content area. With 508 px available and
516 px required, the grid overflows by 8 px. Resolution: reduce card gap to **10 px**
(non-token value, justified as the only dimension that fits the BL2642 constraint of
540 × 320 with 120 × 80 cards in 4×3). Alternatively, the overlay width can be
increased to **548 px** (516 + 2×16 padding). **Decision: overlay width = 548 px**
to preserve the token-aligned 12 px gap. Height remains 320 px (264 + 2×16 + 24 for
link row = 304; remaining 16 px absorbed as bottom padding adjustment to 12 px for
the link row).

**Revised container dimensions:**

| Property | Revised value | Rationale |
|---|---|---|
| Width | 548 px | 4×120 + 3×12 + 2×16 = 548; preserves token gap |
| Height | 320 px | Unchanged; sufficient for 3 rows + link |
| Bottom padding | 12 px | Accommodates customise link row |

---

## 4. Shortcut cards

Each card displays one shortcut binding. Cards are non-interactive (display-only);
they do not receive hover, press, or focus states. The overlay is dismissed by
releasing Super, not by clicking a card.

### 4.1 Card structure

| Property | Value | Source |
|---|---|---|
| Size | 120 × 80 px | `rows.txt` BL2641 |
| Radius | `md` = 10 px | `rows.txt` BL2641, `look-and-feel.md` §7 |
| Background | Transparent (inherits popover material) | derived from glass treatment |
| Border | None (cards are visual groupings, not interactive controls) | owner rule: flat, no gratuitous borders |
| Internal padding | 8 px top, 8 px bottom, 8 px left, 8 px right (`space.2`) | `look-and-feel.md` §6 |
| Vertical layout | Keycap cluster centred vertically in upper region; label centred below | `rows.txt` BL2641 |

### 4.2 Keycap style

Keycaps are illustrative, not functional keys. They convey the physical key shape
and modifier identity.

| Property | Value | Source |
|---|---|---|
| Keycap size | 32 × 32 px | `rows.txt` BL2641, BL2642 |
| Radius | `sm` = 6 px | `look-and-feel.md` §7 |
| Fill | `surface` token (opaque pane colour, `#1A1D23` dark) | `look-and-feel.md` §0 |
| Border | 1 px `border` token at 40% opacity | `look-and-feel.md` §4 disabled border convention |
| Label font | Inter Variable, weight 700, 13 px (`headline` size, bold weight) | `rows.txt` BL2642, `look-and-feel.md` §5 |
| Label colour | `text_primary` (`#F1F3F4` dark) | `look-and-feel.md` §5 |
| Label alignment | Centred both axes within keycap | visual convention |
| Multi-key layout | Keys arranged left-to-right with 4 px gap (`space.1`); cluster centred in card | `look-and-feel.md` §6 |

#### Modifier glyphs

| Modifier | Glyph | Notes |
|---|---|---|
| Super | ⌘ (U+2318 PLACE OF INTEREST SIGN) | Standard Linux desktop convention; distinct from Cmd on macOS |
| Ctrl | Ctrl | Abbreviated text label, not symbol |
| Alt | Alt | Abbreviated text label |
| Shift | ⇧ (U+21E7 UPWARDS WHITE ARROW) | Standard shift symbol |

Modifier keycaps use the same 32 × 32 px size, `sm` radius, `surface` fill, and
`border` stroke as letter/symbol keycaps. The glyph is rendered at 13 px weight 700
centred in the cap.

#### Arrow and special keys

| Key | Glyph | Size |
|---|---|---|
| ← | ← (U+2190) | 32 × 32 px keycap |
| → | → (U+2192) | 32 × 32 px keycap |
| ↑ | ↑ (U+2191) | 32 × 32 px keycap |
| ↓ | ↓ (U+2193) | 32 × 32 px keycap |
| Tab | ⇥ (U+21E5) | 32 × 32 px keycap |
| PrtSc | PrtSc | Text label at 11 px weight 700 in 32 × 32 cap |
| F2 | F2 | Text label at 13 px weight 700 in 32 × 32 cap |
| D, Q, T, L, E | Letter glyph | 13 px weight 700 in 32 × 32 cap |
| Space | Space bar shape (32 × 20 px, `sm` radius) | Wider to convey spacebar identity |

### 4.3 Action label

| Property | Value | Source |
|---|---|---|
| Font role | `caption` 11 px (note: `look-and-feel.md` §5 defines caption as 12 px; BL2642 specifies 11 px — BL2642 wins as the binding row) | `rows.txt` BL2642 |
| Weight | 400 | `look-and-feel.md` §5 caption weight |
| Line height | 14 px (proportional to 11 px size) | derived |
| Colour | `text_primary_on_popover` — resolves to `text_primary` (`#F1F3F4` dark) on popover material | `rows.txt` BL2642 |
| Alignment | Centred horizontally, positioned below keycap cluster with 6 px gap | visual balance |
| Max width | 104 px (120 − 2×8 padding); truncates with ellipsis | derived |
| High-contrast override | `text_primary_high_contrast` token | `rows.txt` BL2645 |

---

## 5. Shortcut content and grouping

Shortcuts are drawn from `shortcuts.txt` and organised into three semantic groups.
The overlay shows all 12 universal shortcuts in a single 4×3 grid (BL2642); groups
are implicit in reading order (left-to-right, top-to-bottom) rather than visually
separated by headers or dividers. This maximises scan speed for a transient overlay.

### 5.1 Universal shortcuts (4×3 grid, reading order)

| Row | Col 1 | Col 2 | Col 3 | Col 4 |
|---|---|---|---|---|
| 1 | Super → Search | Super+D → Show Desktop | Super+Tab → Switcher | Super+Q → Close Window |
| 2 | Super+← → Snap Left | Super+→ → Snap Right | Super+↑ → Maximize | Super+↓ → Minimize |
| 3 | Ctrl+Alt+T → Terminal | Ctrl+Alt+L → Lock Screen | Alt+F2 → Run Command | PrtSc → Screenshot |

Source validation against `shortcuts.txt`:
- Super (search): line 28 `Super+{k}` — Super alone opens search/launcher
- Super+D: lines 21–24 confirm `show_desktop` dispatch
- Super+Tab: implied by switcher convention; `Alt+Tab` (line 3) is the app switcher, Super+Tab is the workspace/window overview
- Super+Q: line 31 says "no longer closes" — **excluded**. Replaced with Super+E → Files (line 25: "launches Files by default"; line 26: "no longer launches Files" — contradictory). **Resolution:** Super+Q is confirmed removed (line 31). Super+E status is ambiguous. Use **Super+Space → Top Bar** (line 33) as the fourth row-1 shortcut instead.
- Super+arrows: line 19 confirms arrows do NOT open Ask Sankasi; they perform snap/max/minimise per standard WM convention
- Ctrl+Alt+T: line 11 says "no new terminal window" — this means the binding exists but reuses existing terminal. Still valid to show.
- Ctrl+Alt+L: line 30 says "Super+L no longer locks" — Ctrl+Alt+L remains the lock binding
- Alt+F2: standard run-command binding; not contradicted in shortcuts.txt
- PrtSc: lines 7, 17 reference Print key for capture modes

**Revised row 1, col 4:** Super+Space → Focus Top Bar (replaces Super+Q which is removed).

### 5.2 Contextual app shortcuts (BL2643, P2)

When the focused application exports shortcut metadata via XDG shortcut spec:

| Property | Value | Source |
|---|---|---|
| Position | Below universal grid, separated by 12 px (`space.3`) | `rows.txt` BL2643 |
| Header | App icon 24 px + app name `caption` 12 px `text_secondary`, left-aligned | `rows.txt` BL2643 |
| Max shortcuts shown | 6 | `rows.txt` BL2643 |
| Layout | Same card style as universal grid; wraps at 4 columns | consistent with §4 |
| Fallback | Universal-only when app provides no shortcuts | `rows.txt` BL2643 |
| Container height adjustment | Extends below 320 px if app section present; max total height 440 px | derived |

### 5.3 Customise link (BL2644)

| Property | Value | Source |
|---|---|---|
| Text | "Customise…" | `rows.txt` BL2644 |
| Font role | `caption` 11 px | `rows.txt` BL2644 |
| Colour | `text_link` token (`#6AAFE6` dark) | `rows.txt` BL2644 references `text_link` |
| Hover | Underline appears; colour `text_link_hover` | `look-and-feel.md` §4 |
| Focus ring | 2-colour ring per `focus-ring-and-rulings.md` §2: outer `#FFFFFF` 1 px + inner `#0A1828` 1 px, radius = element radius − 1 px | `focus-ring-and-rulings.md` §2.2 |
| Position | Bottom-right of overlay, 12 px from inner bottom edge, 12 px from inner right edge | `rows.txt` BL2644 |
| Action | Opens Settings → Keyboard → Shortcuts; overlay closes immediately | `rows.txt` BL2644 |

---

## 6. Accessibility

### 6.1 Screen reader

| Event | Announcement | Source |
|---|---|---|
| Overlay opens | "Shortcut overlay opened" | `rows.txt` BL2645 |
| First card | Reads first shortcut: "Super, Search" | `rows.txt` BL2645 |
| Navigation | Arrow keys move between cards; each card announced as "<keys>, <action>" | derived from standard a11y patterns |
| Customise link | "Customise shortcuts, link" | derived |

### 6.2 Reduce motion

When `prefers-reduced-motion` is active:
- Overlay appears instantly (no fade-in) — `rows.txt` BL2645, `look-and-feel.md` §9
- Overlay disappears instantly on Super release (no 180 ms fade-out) — `rows.txt` BL2645

### 6.3 High contrast

When high-contrast mode is active:
- Backdrop opacity increases to `rgba(0,0,0,0.8)` — `rows.txt` BL2645
- Labels use `text_primary_high_contrast` token — `rows.txt` BL2645
- Focus ring uses single solid HC ring (`#ff8a5c` dark HC) — `focus-ring-and-rulings.md` §2.4
- Keycap border increases to 100% opacity for visibility — derived from HC conventions

### 6.4 Accessible names (ARIA / AT-SPI)

| Element | Accessible name | Role |
|---|---|---|
| Overlay container | "Keyboard shortcuts" | dialog (non-modal) |
| Each card | "<modifier> <key>, <action>" (e.g., "Super D, Show Desktop") | static text |
| Customise link | "Customise keyboard shortcuts" | link |
| App section header | "<App Name> shortcuts" | heading level 3 |

---

## 7. Token summary

All tokens referenced in this spec, with source:

| Token | Dark value | Source |
|---|---|---|
| `surface` | `#1A1D23` | `look-and-feel.md` §0 |
| `popover` | (theme-defined) | `look-and-feel.md` §2 |
| `border` | (theme-defined) | `look-and-feel.md` §2 |
| `text_primary` | `#F1F3F4` | `focus-ring-and-rulings.md` §2.3 |
| `text_secondary` | (theme-defined) | `look-and-feel.md` §1.1 |
| `text_link` | `#6AAFE6` | `focus-ring-and-rulings.md` §2.3 |
| `text_link_hover` | (theme-defined) | `depth-text-glass-rev1.md` §3.3 |
| `focus_ring_outer` | `#FFFFFF` | `focus-ring-and-rulings.md` §2.1 |
| `focus_ring_inner` | `#0A1828` | `focus-ring-and-rulings.md` §2.1 |
| `accent` | `#3569BD` | `depth-text-glass-rev1.md` §3.2 |
| `hover` | (theme-defined) | `look-and-feel.md` §4 |
| `selected` | (theme-defined) | `look-and-feel.md` §4 |
| `radius.sm` | 6 px | `look-and-feel.md` §7 |
| `radius.md` | 10 px | `look-and-feel.md` §7 |
| `space.1` | 4 px | `look-and-feel.md` §6 |
| `space.2` | 8 px | `look-and-feel.md` §6 |
| `space.3` | 12 px | `look-and-feel.md` §6 |
| `space.4` | 16 px | `look-and-feel.md` §6 |
| `material.popover` blur | 18 px | `depth-text-glass-rev1.md` §2.1 |
| `material.popover` saturation | 0.95 | `depth-text-glass-rev1.md` §2.1 |
| `material.popover` tint α dark | 0.68 | `depth-text-glass-rev1.md` §2.1 |
| `material.popover` noise α dark | 0.014 | `depth-text-glass-rev1.md` §1.1 |
| Elevation e2 | 1/2/0.36, 6/14/0.26 | `look-and-feel.md` §8 |
| Motion `standard` | cubic-bezier(0.2, 0.8, 0.2, 1) | `look-and-feel.md` §9 |

---

## 8. Builder checklist

| Area | Item | Spec section | Acceptance |
|---|---|---|---|
| shell/overlay | 300 ms hold threshold triggers overlay | §1 | Timer test passes |
| shell/overlay | < 300 ms hold does not trigger | §1 | Normal Super+key works |
| shell/overlay | 180 ms fade-out on release | §1 | Frame measurement |
| shell/overlay | Backdrop rgba(0,0,0,0.6) dark | §2 | Colour picker verification |
| shell/overlay | Container 548 × 320 px, centred, md radius | §3 | Dimension audit |
| shell/overlay | material.popover glass params match §3 | §3 | Compositor log |
| shell/overlay | 4×3 grid, 120×80 cards, 12 px gap | §4 | Layout measurement |
| shell/overlay | Keycaps 32×32, sm radius, surface fill, 1px border@40% | §4.2 | Visual audit |
| shell/overlay | Super glyph = ⌘ (U+2318) | §4.2 | Glyph verification |
| shell/overlay | All 12 shortcuts present per §5.1 | §5.1 | Content audit |
| shell/overlay | Customise link bottom-right, text_link token | §5.3 | Position + token audit |
| shell/overlay | Screen reader announces overlay open + first card | §6.1 | AT test |
| shell/overlay | Reduce-motion: instant appear/disappear | §6.2 | Timing test |
| shell/overlay | High-contrast: backdrop 0.8, HC text token | §6.3 | HC mode audit |
| shell/overlay | Focus ring on Customise link uses 2-colour ring | §5.3 | Ring measurement |

---

## Coordinator notes (design to confirm)

- **Keycap weight 600.** The compositor embeds Inter up to weight 600 (CG6: no font from outside), so keycaps are drawn at 600 where section 4.2 asks for 700.
- **Fade-in 140 ms**, with the same `standard` easing as the fade-out (`motion.duration.fast`): section 1 gives only the fade-out.
- **At most 4 per-app cards** (one row below the grid): section 5.2 asks for up to 6 wrapping at 4 columns but also a 440 px maximum, and only one row of 80 px cards fits in 440.
- **Accessibility tree** (BL2641, in the inspection report as `shortcut_overlay`): a non-modal dialog "Keyboard shortcuts"; a list per group (Desktop, Windows, System: the three rows of the grid); each card a list item named "<action>, <keys>" ("Show Desktop, Super D"); the focused app's heading ("<App> shortcuts", level 3) and list; the Customise link ("Customise keyboard shortcuts"). The announcement on opening stays "Shortcut overlay opened", then the first card as "<keys>, <action>".
