# Sankasi OS — Design Misc 5 Spec

Owner-approved visual addenda covering five items. All tokens are from
`look-and-feel.md` and `depth-text-glass-rev1.md`; no literal hex in UI code.
`surface.elevated`, `surface.interactive`, `surface.overlay` and `surface.inset`
are **not** tokens and must not be used. Motion uses only `look-and-feel.md §9`
durations (`instant` 80 ms, `fast` 140 ms, `base` 220 ms, `slow` 360 ms).

---

## 1. Battery saver indicator and quick setting (BL2848)

Reference: `rows.txt` line 1; motion per `look-and-feel.md §9`.

### 1.1 Top-bar indicator

- **Glyph:** `icons/leaf.svg`, 24 × 24 line icon, stroke 1.5 px, round caps,
  round joins, `currentColor`. Rendered at 18 × 18 px inside a 28 × 28 hit
  target (`look-and-feel.md §1.3`).
- **Colour:** `success` token (semantic green for energy-positive state).
- **Position:** Right cluster, immediately left of the Power/battery indicator.
  Order from right edge: Show Desktop · Date & time · User avatar ·
  **Battery saver** · Power/battery · Volume · Wi-Fi · Notifications
  (`look-and-feel.md §1.3`). The leaf appears only while battery saver is
  active; absent otherwise (no reserved space).
- **Label / tooltip:** Hover or keyboard focus shows the popover-style tooltip
  "Battery saver on" after 400 ms (`look-and-feel.md §3.2` tooltip convention).
  No persistent label in the bar itself.
- **Popover:** Clicking the leaf opens the Power popover
  (`look-and-feel.md §1.3`); the Battery saver toggle row (§1.2 below) is the
  first entry.

### 1.2 Quick-settings toggle row

Appears as the top row of the Power popover (`look-and-feel.md §2.4` toggle
row pattern):

| Property | Value |
|---|---|
| Row height | 36 px |
| Leading icon | Leaf glyph 18 px, `success` when on, `text_muted` when off |
| Label | "Battery saver", `body` 13 px `text_primary` |
| Trailing switch | 36 × 20 px pill track, 16 px thumb (`look-and-feel.md §2.4`) |
| On-state | Track `accent`, thumb white |
| Off-state | Track `switch_off`, thumb white (`look-and-feel.md §2.4`, BL1813) |

Toggling on or off takes effect within one frame; no restart required
(`rows.txt` line 1).

### 1.3 Toasts

Both toasts use the standard notification toast treatment
(`material.notification` frost per `depth-text-glass-rev1.md §2.1`: blur 18 px,
saturation 0.95, tint α 0.68 dark / 0.74 light, noise α 0.014 luminance-only).

| Trigger | Toast text | Duration | Easing |
|---|---|---|---|
| Manual enable OR auto-enable at 20 % | "Battery saver on" | `fast` (140 ms) enter, `instant` (80 ms) exit | standard |
| Manual disable OR charge above 30 % | "Battery saver turned off" | `fast` (140 ms) enter, `instant` (80 ms) exit | standard |

Toast stacks with other notifications; never suppresses an active alert.

---

## 2. Biometrics settings tile — glyph scale fix

Reference: `settings-icons.md` Size & Alignment Rules table.

### 2.1 Defect

The shipped `icons/settings-biometrics-tile.svg` measures the glyph bounding
box at **0.706 × tile**, exceeding the spec's **0.61 ± 0.055** (range
0.555–0.665). At the 40 × 40 px viewBox this means the glyph box must be
**24.4 px** (0.61 × 40), centred at (20, 20).

### 2.2 Corrected asset

Redrawn as `icons/settings-biometrics-tile.svg` with:

- ViewBox `0 0 40 40`, unchanged.
- Tile gradient preserved: top `#3569BD` → bottom `#2B5799` (the existing
  blue; semantic rationale: identity/security, consistent with the shipped
  tile).
- Corner radius 8.8 px (`radius_ratio = 0.22`, `settings-icons.md`).
- Glyph: white `#FFFFFF`, stroke-width 2.5 px, round caps/joins, bounding box
  exactly 24.4 × 24.4 px centred at (20, 20). Scale factor applied uniformly
  to the original path group so proportions are preserved.
- No highlight rect, no inner white border, no gloss (owner revision 27 Nov,
  `settings-icons.md`).

### 2.3 Validation

Measure the rendered glyph bbox at 2× (40 × 40 physical): width and height
must each be 24.4 ± 0.3 px. White-on-tile contrast ≥ 4.5:1 against both
gradient stops (unchanged from the shipped tile).

---

## 3. Focus-ring ruling — secondary buttons, print dialog, Files

Reference: `focus-ring-and-rulings.md §2`.

The spec introduces a mandatory **2-colour (inner/outer) ring** for all
keyboard focus rendering on standard-theme surfaces. The old single
`focus_ring` token is retained only for high-contrast themes (§2.4) and must
not be used for standard-theme rendering (§2.1, builder checklist audit row).

| Surface | Must use 2-colour ring? | Reason |
|---|---|---|
| Secondary buttons (opaque pane) | **Yes** | Opaque-pane values apply: outer `focus_ring_outer` vs surface ≥ 16.88:1 dark / 19.25:1 light; inner `focus_ring_opaque_inner` vs `text_action` label ≥ 4.5:1. Single-colour ring fails WCAG 1.4.11 against adjacent text. |
| Print dialog (dialog frame, e4) | **Yes** | Dialog uses opaque `surface` with SSD title bar. Same opaque-pane ring values as secondary buttons. Dialog controls inherit the global rule; no exception exists for dialogs. |
| Files window (opaque pane) | **Yes** | Files is an opaque-pane application window. Toolbar buttons, sidebar rows and list entries all draw on `surface`; the 2-colour ring is required for every keyboard-focusable element. |

High-contrast mode (`hc_dark`, `hc_light`) retains the single solid
`focus_ring` per §2.4; the 2-colour requirement applies only to the standard
Obsidian Black and Sankasi Silver themes.

---

## 4. Logs Viewer toolbar — narrow-width layout

Reference: `logs-viewer.md §2`; minimum window width 720 px.

### 4.1 Width budget

At full width the toolbar elements sum to ~1004 px (search 220 + priority
~380 + time 96 + app 140 + follow 28 + export 72 + 5 × 8 gaps + 2 × 12 pad).
The minimum window is 720 px, leaving ~696 px usable after padding. Controls
collapse into an overflow menu (trailing `⋯` button, 28 × 28, radius `md`,
secondary style) in the order below as width decreases.

### 4.2 Collapse breakpoints

| Available toolbar width | Visible controls (left → right) | Overflow menu contents |
|---|---|---|
| ≥ 960 px | Search · Priority · Time · App · Follow · Export | none |
| 860–959 px | Search · Priority · Time · Follow · Export | App selector |
| 780–859 px | Search · Priority · Follow · Export | App selector · Time range |
| 720–779 px (minimum) | Search · Export | App selector · Time range · Priority filter · Follow toggle |

Search and Export are **never** collapsed: search is the primary interaction
(`/` shortcut, `logs-viewer.md §7`), and export is the terminal action pinned
to the right edge. The overflow menu opens as a popover anchored below the
`⋯` button, left-aligned, using `material.popover` frost
(`depth-text-glass-rev1.md §2.1`). Each collapsed control appears as a
standard popover row (`look-and-feel.md §2.3` row spec) preserving its full
interactive form (segmented control, dropdown, toggle).

### 4.3 Priority filter in overflow

When collapsed, the priority segmented control renders as a vertical list of
checkbox-style rows (one per level, Emerg through Debug) rather than a
horizontal segment strip, since the popover width cannot accommodate seven
segments. Selecting a row toggles that level; "Show all" is a leading row that
clears all selections.

---

## 5. Title-bar frost — stale text replacement

Reference: `look-and-feel.md §3` (current text) and
`depth-text-glass-rev1.md §2.1` (authoritative values).

### 5.1 Current (stale) sentence in `look-and-feel.md §3`

> Decoration frost uses the top bar's backdrop treatment: at least the shared 36 px blur, saturation 0.6, lift and luminance adaptation from `material.bar`.

### 5.2 Exact replacement sentence

> Decoration frost uses `material.chrome` per `depth-text-glass-rev1.md §2.1`: blur 32 px, saturation 0.65, tint α 0.72 dark / 0.78 light, noise α 0.010 luminance-only; lift and luminance adaptation are not applied.

This matches the authoritative table in `depth-text-glass-rev1.md §2.1`
(Window title bar (SSD) row) and supersedes the earlier values. The
`material.bar` reference is removed because `depth-text-glass-rev1.md` is the
current glass authority and does not define a `material.bar` treatment.