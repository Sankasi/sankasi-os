# Portal UI Decisions — BL2501 & BL2502

Owner: design (visual design). Source docs: `depth-text-glass-rev1.md`, `look-and-feel.md`,
`focus-ring-and-rulings.md`, `hud-tokens.txt`. Code refs: `pick.rs`, `capture_ui.rs`.
All values are exact; quoted sections are normative.

---

## BL2501 — Files picker read-only control

### Ruling

Add a **checkbox** labelled **"Read only"** to the picker footer bar. When checked,
the portal returns the fd as `O_RDONLY` and the footer shows a **"Read only" badge**
next to the accept button. Default is **unchecked** (read + write) unless the
requesting app asked for read-only via the portal's `open_mode` hint, in which case
the checkbox starts checked and disabled (the user cannot grant more than requested).

### Form and placement

- **Control:** Checkbox (not toggle, not popup). Reason: this is a *permission grant*,
  not a mode switch; checkboxes are the established affordance for "include this
  constraint" in file dialogs across platforms, and they occupy less horizontal space
  than a toggle in an already crowded footer (`pick.rs::bar_layout` allocates filter,
  name field, cancel, accept — adding a toggle would push the name field below its
  120 px minimum on narrow windows).
- **Position:** Left of the Cancel button, right-aligned against it with 12 px gap.
  Keyboard order: Filter → Name → **Read only** → Cancel → Accept. This puts the
  permission decision adjacent to the commit actions so the user sees it immediately
  before confirming, without breaking the existing left-to-right flow.
- **Size:** 16 × 16 px checkbox glyph inside a 32 × 32 px hit target (matches
  `BTN_H = 32` in `pick.rs`). Label: 13 px `body`, `text_primary`. Gap between
  checkbox and label: 8 px.
- **Badge when active:** A pill-shaped badge reading "Read only" appears **between the
  checkbox and Cancel**, using the same glass treatment as the size badge in the
  capture overlay (`capture_ui.rs::glass_panel`). Badge height: 24 px. Padding:
  8 px horizontal. Text: 12 px `caption`, `text_muted`. Radius: `sm` = 6 px
  (`look-and-feel.md` §4 radius roles). The badge is visible only when the checkbox
  is checked; it disappears instantly on uncheck (no animation — permission state is
  binary and must not lag behind the control).

### Default behaviour

| App request | Checkbox default | Checkbox enabled | Badge shown |
|---|---|---|---|
| No `open_mode` or `read-write` | Unchecked | Yes | Only when user checks |
| `read-only` | Checked | **No** (disabled, 40 % opacity per `look-and-feel.md` §4 Disabled) | Always |
| `save` / `save-files` | Hidden | n/a | Never (write is implicit) |

The checkbox is **hidden entirely** in save modes: granting read-only on a save
dialog is nonsensical and would confuse the user. The row's test ("returned fd flags
match granted permission") is satisfied by checking the checkbox state at accept time
and passing `O_RDONLY` vs `O_RDWR` accordingly.

### Accessibility

- **Role:** `checkbox` with `aria-label="Grant read-only access"`.
- **Label text:** Visible label "Read only"; accessible name is the same string.
- **Badge:** `role="status"`, `aria-live="polite"` — announced when it appears.
- **Keyboard:** Space toggles; Tab reaches it in the order above. Focus ring uses
  the 2-colour inset ring from `focus-ring-and-rulings.md` §2.2: outer
  `focus_ring_outer` (#FFFFFF dark), inner `focus_ring_inner` (#0A1828 dark),
  radius = element radius − 1 px = 5 px (checkbox has 6 px visual radius).
- **Disabled state:** 40 % opacity, no focus ring, `aria-disabled="true"`.

### Glass and edge citation (correcting the row)

The row cites `depth-text-glass-rev1.md §3` for the popover edge. **§3 is the
action-text role**, not glass edges. The correct citations are:

- **Popover perimeter edge:** `depth-text-glass-rev1.md` §4.1, table row "Edge
  definition": α = **0.10 dark / 0.14 light**. The note reads "Matches popover edge;
  provides crisp boundary without relying on shadow darkness."
- **Inner catch-light:** `look-and-feel.md` §2 Popover menus: "edge alpha 0.12 dark /
  0.16 light and inner catch-light 0.035 dark / 0.05 light."
- **Footer bar surface:** Uses `panel` token (already used by `draw_bar` in
  `pick.rs`); the badge itself uses `glass_panel` with `material.popover` treatment
  since it floats above the bar: blur 18 px, tint α 0.68 dark / 0.74 light,
  saturation 0.95, noise α 0.014 dark / 0.012 light luminance-only
  (`depth-text-glass-rev1.md` §2.1 and §1.1).

### Token usage

| Element | Token | Source |
|---|---|---|
| Checkbox label | `text_primary` | `look-and-feel.md` §0 |
| Badge text | `text_muted` | `look-and-feel.md` §0 |
| Badge background | `material.popover` glass | `depth-text-glass-rev1.md` §2.1 |
| Badge border | `border` at 40 % | `look-and-feel.md` §1 bottom edge pattern |
| Focus ring | `focus_ring_outer` + `focus_ring_inner` | `focus-ring-and-rulings.md` §2.1 |
| Disabled opacity | 40 % | `look-and-feel.md` §4 Disabled |

---

## BL2502 — Screenshot capture HUD material and loupe

### Material ruling: use the tokens, not the row

The row specifies blur 16 px and tint α 0.88/0.90. **These are the top-bar chrome
values** (`look-and-feel.md` §1: "blur 16 px, tint alpha 0.88 dark / 0.90 light"),
not HUD values. The HUD material is defined separately:

| Parameter | Row value | Correct value | Source |
|---|---|---|---|
| Blur | 16 px | **24 px** | `hud-tokens.txt` line 963; `depth-text-glass-rev1.md` §2.1 table row "`material.hud` (OSD)" |
| Saturation | (unstated) | **0.8** | `hud-tokens.txt` line 964; `depth-text-glass-rev1.md` §2.1 |
| Tint α dark | 0.88 | **0.78** | `hud-tokens.txt` line 966; `depth-text-glass-rev1.md` §2.1 |
| Tint α light | 0.90 | **0.82** | `hud-tokens.txt` line 967; `depth-text-glass-rev1.md` §2.1 |
| Noise α dark | 0.010 | **0.010** | `depth-text-glass-rev1.md` §1.1 (matches) |
| Noise α light | 0.008 | **0.008** | `depth-text-glass-rev1.md` §1.1 (matches) |
| Noise channel | luminance-only | luminance-only | `depth-text-glass-rev1.md` §1.2 |

**Rationale:** `depth-text-glass-rev1.md` §2.1 explicitly states "HUD legibility
requires heavier tint" — the higher tint alpha (vs popover/notification at 0.68/0.74)
compensates for the HUD's smaller size and transient nature. The 24 px blur preserves
backdrop structure enough to orient the user ("I'm selecting over *this* window")
while keeping text on the HUD readable at 4.5:1. The row's 16/0.88 values would make
the HUD nearly opaque and indistinguishable from a solid panel, defeating the glass
contract.

The row does correctly cite §1.1 for noise parameters; those match the tokens and are
unchanged.

### Loupe ruling: keep the existing 119 px / 7× pixel loupe

The row asks for a 128 × 128 px, 2× lens with crosshair. **The existing implementation
in `capture_ui.rs` is superior and should be retained.** Specification:

| Parameter | Row request | Existing (keep) | Rationale |
|---|---|---|---|
| Size | 128 × 128 px | **119 × 119 px** (17 source px × 7 zoom) | 17 is odd → exact centre pixel; 119 = 17 × 7 gives integer cell boundaries with no subpixel artefacts. 128 / 2 = 64 has no clean odd-source factor. |
| Zoom | 2× | **7×** | At 2× on a HiDPI display, individual pixels are not distinguishable; the loupe fails its purpose (pixel-precise selection). 7× makes each source pixel a clearly visible cell. |
| Crosshair | Yes | **No; centre-pixel box instead** | Crosshairs obscure the pixel being sampled. The existing code draws a 1 px black + 1 px white double ring around the centre cell (`capture_ui.rs` lines 636–639), which marks the sample point without covering it. |
| Pixel grid | (unstated) | **Yes, faint grid at 82 % luminance** | `capture_ui.rs` line 631: edges between source pixels dimmed to 0.82×. Essential at 7× to show pixel boundaries. |
| Border | (unstated) | **2 px white ring at 92 % opacity, radius 12 px** | `capture_ui.rs` lines 634, 610. Provides crisp boundary against any backdrop. |
| Offset from pointer | Centred on cursor | **+26 px x, +26 px y** (below-right) | Centring puts the loupe under the hand/pointer, obscuring the area being examined. The diagonal offset keeps the sampled pixel visible. |
| Edge flipping | (unstated) | **Yes: flips left when right edge hits, flips up + extra 30 px when bottom hits** | `capture_ui.rs` lines 601–607. Prevents clipping at screen edges. |
| Colour/position badge | (unstated) | **Yes: glass pill below loupe showing `x, y   #RRGGBB`** | `capture_ui.rs` lines 641–646. Gives precise feedback without requiring the user to read the magnified pixels. |

**Why not the row's 128/2×/crosshair:** A 2× lens at native resolution shows pixels
at twice their size — on a 2× display that's 1:1 physical pixels, which is what the
user already sees without a loupe. The loupe would add no information. The 7× pixel
loupe is a *pixel inspector*, which is what region-capture users need (aligning to
icon edges, text baselines, widget boundaries). The crosshair is a targeting reticle
appropriate for a game or CAD tool, not a desktop screenshot picker where the pointer
itself is the target indicator.

### Glass treatment for the loupe

The loupe itself is **not** a glass surface — it displays raw source pixels with a
grid overlay. The glass treatment applies only to the two floating labels:

- **Size badge** (below selection): `material.hud` glass, radius 8 px × scale.
- **Colour/position badge** (below loupe): `material.hud` glass, radius 8 px × scale.
- **Toolbar pill** (top, with Cancel): `material.hud` glass, radius 14 px × scale.

All three use the HUD material values ruled above (blur 24, tint 0.78/0.82, noise
0.010/0.008 luminance-only).

### Token usage

| Element | Token | Source |
|---|---|---|
| Selection ring (region) | white [255,255,255] | `capture_ui.rs` line 575 |
| Selection ring (window) | `accent` | `capture_ui.rs` line 575 |
| Corner handles | white fill, `accent` ring | `capture_ui.rs` lines 580–585 |
| Loupe border | white at 92 % | `capture_ui.rs` line 634 |
| Centre pixel box | 1 px black inner + 1 px white outer | `capture_ui.rs` lines 636–639 |
| Badge text | `on_surface` | `capture_ui.rs` line 537 |
| Glass panels | `material.hud` | `depth-text-glass-rev1.md` §2.1 |

---

## Builder checklist additions

| Backlog | Item | Spec section | Acceptance criterion |
|---|---|---|---|
| portals/file-chooser | Read-only checkbox in picker footer | BL2501 §Form | Checkbox renders left of Cancel; toggles O_RDONLY; badge appears/disappears instantly |
| portals/file-chooser | Read-only badge glass treatment | BL2501 §Glass | Uses `material.popover`; edge α 0.10 dark per rev1 §4.1 |
| portals/file-chooser | Checkbox accessibility | BL2501 §Accessibility | Role=checkbox; aria-label; focus ring 2-colour; disabled 40 % |
| portals/screenshot-cast | HUD material values | BL2502 §Material | Blur 24, tint 0.78/0.82, sat 0.8, noise 0.010/0.008 luminance-only |
| portals/screenshot-cast | Loupe specification | BL2502 §Loupe | 119 px, 7×, 17-source, centre box, grid, +26/+26 offset, edge flip |
| portals/screenshot-cast | Row correction logged | BL2502 §Material | Row's blur 16 / tint 0.88/0.90 noted as chrome values misapplied to HUD |