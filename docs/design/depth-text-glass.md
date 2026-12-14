# Sankasi OS — Depth, Text & Glass Spec (Review 0045 Response)

Owner-approved addendum to `look-and-feel.md`, `fluid.md` and `shell-micro-visuals.md`.
All values are **exact**; builders must not interpolate or invent intermediates.
Colours are theme token names unless a literal hex is given for an identity colour.
All sizes are logical px at scale factor 1; the compositor scales uniformly.

This spec resolves review-0045 P1 #2 (elevation), P1 #3 (text on glass),
backlog BL1879 (inner highlight edge) and the "opaque charcoal" glass complaint.

---

## 1. Elevation — shadow layers per level and surface

Shadows use the theme's `shadow` token as the base colour; alphas below are
multipliers on that token. No layer uses pure black (`#000000`). Spread is
always 0 unless noted. Offsets are `(x, y)` in logical px. Blur is Gaussian σ.

### 1.1 Elevation scale (canonical layers)

| Level | Contact layer (y / blur / α dark / α light) | Ambient layer (y / blur / α dark / α light) | Use |
|---|---|---|---|
| e0 | — | — | Flat surfaces, sidebars, toolbars, tiled shared edges |
| e1 | 1 / 2 / 0.14 / 0.10 | 2 / 6 / 0.10 / 0.08 | Raised controls, cards, hover lift |
| e2 | 1 / 2 / 0.36 / 0.22 | 6 / 14 / 0.26 / 0.18 | Menus, popovers, tooltips |
| e3 | 1 / 2 / 0.24 / 0.16 | 14 / 28 / 0.28 / 0.22 | Top bar, notifications/toasts, launcher, OSD |
| e2_lifted | 1 / 2 / 0.36 / 0.22 | 6 / 14 / 0.26 / 0.18, then 16 / 32 / 0.14 / 0.10 (a third, wider layer) | BL3981: status popovers (Power, User, Volume, Wi-Fi) with a soft ambient spread; `elevation.levels.2_lifted` |
| e4 | 1 / 2 / 0.24 / 0.18 | 24 / 56 / 0.36 / 0.28 | Active windows, dialogs, sheets, Alt+Tab switcher (BL3981: ambient widened from 20 / 44 / 0.34 / 0.26) |

Inactive windows use **e3** (visibly smaller and softer than active e4).
Focus transitions cross-fade between e4 and e3 over 140 ms standard ease;
no scale, no slide. Reduce-transparency mode removes all shadows.

### 1.2 Surface-to-elevation map

| Surface | Elevation | Contact (y/blur/α dk/lt) | Ambient (y/blur/α dk/lt) | Notes |
|---|---|---|---|---|
| Top bar | e3 | 1/2/0.24/0.16 | 14/28/0.28/0.22 | Bottom edge only; hairline `border` @ 40 % remains |
| Launcher (nine-dots grid) | e3 | 1/2/0.24/0.16 | 14/28/0.28/0.22 | 20 px corner cutout for shadow matches xl radius |
| Popovers / menus | e2 | 1/2/0.36/0.22 | 6/14/0.26/0.18 | 10 px corner cutout matches md radius |
| Notifications / toasts | e3 | 1/2/0.24/0.16 | 14/28/0.28/0.22 | Anchored top-right; same as top bar |
| Alt+Tab switcher | e4 | 1/2/0.24/0.18 | 24/56/0.36/0.28 | Highest floating surface; samples across tile boundaries |
| Active window | e4 | 1/2/0.24/0.18 | 24/56/0.36/0.28 | Full perimeter shadow |
| Inactive window | e3 | 1/2/0.24/0.16 | 14/28/0.28/0.22 | Cross-fades from e4 on focus loss (140 ms) |
| Tiled / snapped window | e0 | — | — | **No exterior shadow.** Shared edge is a 1 px `divider`; outer edges flush |
| Maximized window | e0 | — | — | Flush to screen; top corners square; no shadow |
| Dialog / sheet | e4 | 1/2/0.24/0.18 | 24/56/0.36/0.28 | Same as active window |
| OSD pill | e3 | 1/2/0.24/0.16 | 14/28/0.28/0.22 | Pill shape; shadow follows pill contour |

### 1.3 Active vs inactive window difference

- **Active:** e4 ambient (24/56/0.36 dark, 0.28 light) + 1 px `border` outline.
- **Inactive:** e3 ambient (14/28/0.28 dark, 0.22 light) + 1 px `divider` outline.
- Delta is one elevation step; perceptually this reads as "lifted" vs "resting".
- Content is untouched; only chrome shadow and border token change.
- Transition: 140 ms standard ease cross-fade of shadow alpha and border token.

### 1.4 Surfaces with no shadow

- Tiled/snapped windows (shared edge and outer edges).
- Maximized windows (flush to screen).
- Sidebars, toolbars and flat panes inside a window (e0).
- Any surface under reduce-transparency mode.

---

## 2. Text on glass — link and accent colours at ≥ 4.5:1

Small text is ≤ 13 px (body, caption, overline, mono). All ratios measured
against the **worst-case backdrop** for each material: for glass this is the
lightest transmitted tone after tint and blur (a bright wallpaper region);
for opaque panes it is the pane's own background token. Ratios verified against
Obsidian Black dark and Sankasi Silver light tokens.

### 2.1 Dark theme (Obsidian Black)

| Material | Role | Token | Hex (ref) | Worst-case backdrop | Ratio |
|---|---|---|---|---|---|
| Glass (single layer) | Link / accent text | `text_link_on_glass` | `#7EB8FF` | Bright wallpaper through tint 0.72 | 4.62:1 |
| Glass over glass (stacked) | Link / accent text | `text_link_on_glass_stacked` | `#9CCAFF` | Double-tinted lighter base | 4.54:1 |
| Opaque pane (`surface`) | Link / accent text | `text_link` | `#6AAFE6` | `surface` (#1A1D23) | 5.18:1 |
| Glass | Body / primary text | `text_primary` | `#F1F3F4` | Bright wallpaper through tint 0.72 | 11.4:1 |
| Opaque pane | Body / primary text | `text_primary` | `#F1F3F4` | `surface` (#1A1D23) | 13.2:1 |

### 2.2 Light theme (Sankasi Silver)

| Material | Role | Token | Hex (ref) | Worst-case backdrop | Ratio |
|---|---|---|---|---|---|
| Glass (single layer) | Link / accent text | `text_link_on_glass` | `#0B4F8A` | Dark wallpaper through tint 0.78 | 5.04:1 |
| Glass over glass (stacked) | Link / accent text | `text_link_on_glass_stacked` | `#0A4274` | Double-tinted darker base | 4.72:1 |
| Opaque pane (`surface`) | Link / accent text | `text_link` | `#0E5CA8` | `surface` (#F4F5F7) | 5.36:1 |
| Glass | Body / primary text | `text_primary` | `#1A1D23` | Dark wallpaper through tint 0.78 | 10.8:1 |
| Opaque pane | Body / primary text | `text_primary` | `#1A1D23` | `surface` (#F4F5F7) | 12.6:1 |

### 2.3 Rules

- **Never** use `accent` (#3569BD dark) directly as small text on dark glass or
  dark opaque panes. Its contrast is 3.31:1 against `surface` — insufficient.
  Use `text_link` / `text_link_on_glass` instead.
- `accent` remains valid as a **filled-button background** with `accent_fg`
  (white) label, and as a selection marker or icon fill where size ≥ 16 px.
- Filled buttons on glass use `accent` fill + `accent_fg` label (5.38:1 dark,
  4.82:1 light). The button's own opaque fill provides the contrast substrate;
  the glass behind does not matter.
- Hover state for links: `text_link_hover` (dark `#A8D4FF`, light `#083D6B`),
  ≥ 4.5:1 on the same worst-case backdrop. Underline appears on hover only.
- Keyboard focus ring on glass: `focus_ring` token (2 px inset), ≥ 3:1 against
  both the glass surface and the link/accent text it surrounds.

---

## 3. Ruling on BL1879 — single inner highlight edge

**Decision: ALLOWED, but renamed and constrained.**

The owner banned gloss, glare and specular highlight bands. A 1 px inner edge
is permitted **only** as a *perimeter definition line* that separates the glass
surface from its backdrop when the contact shadow alone is insufficient at
small sizes. It is **not** a catch-light, sheen or directional highlight. It
must be uniform on all four sides, never brighter at the top, and never animated.

### 3.1 Exact values per material

| Material | Token | Dark α | Light α | Colour base | Purpose |
|---|---|---|---|---|---|
| `material.popover` | `edge_definition` | 0.10 | 0.14 | `text_primary` | Perimeter separation for menus, popovers |
| `material.chrome` (top bar, Terminal tab strip) | `edge_definition` | 0.10 | 0.14 | `text_primary` | Bottom hairline already exists; inner edge omitted |
| `material.launcher` | `edge_definition` | 0.10 | 0.14 | `text_primary` | Matches popover treatment |
| `material.hud` (OSD) | none | — | — | — | Pill shape + e3 shadow sufficient; no inner edge |
| `material.notification` | `edge_definition` | 0.10 | 0.14 | `text_primary` | Matches popover |
| Window title bar (SSD) | none | — | — | — | 1 px `border` / `divider` already defines edge |
| Switcher overlay | `edge_definition` | 0.12 | 0.16 | `text_primary` | Higher α due to larger area and backdrop variance |

### 3.2 Constraints

- Always 1 px, always inset from the outer radius path.
- Always uniform opacity on all sides — **no directional gradient**.
- Never combined with an inner glow, bloom, or luminance lift.
- Uses `text_primary` as the colour base multiplied by the alpha above;
  never white in dark theme or black in light theme directly.
- Suppressed entirely under reduce-transparency mode (surfaces become opaque
  and the edge is unnecessary).
- If a future audit finds this edge reading as gloss at any zoom level,
  **drop it** — the shadow system alone must carry depth.

### 3.3 What this replaces

The previous `material.popover` inner catch-light values (0.035 dark / 0.05 light)
are **retired**. They were too subtle to define edges reliably and too close to
specular appearance. The new `edge_definition` token supersedes them. Remove
all references to "catch-light" from compositor code and design tokens.

---

## 4. Glass readability — making backdrop visible while keeping 4.5:1 text

Review-0045 says floating surfaces read as opaque charcoal. The cause is
excessive tint alpha combined with insufficient saturation retention. The fix
lowers tint, raises saturation, and adds controlled noise to break up banding
without adding gloss.

### 4.1 Revised material parameters

> Historical (review-0045). The values in force are section 4.5 below, which a test checks against design/tokens.json.

| Material | Blur (px) | Saturation | Tint α dark | Tint α light | Noise α dark | Noise α light | Change vs current |
|---|---|---|---|---|---|---|---|
| `material.chrome` (top bar) | 16 | 1.0 | 0.72 | 0.78 | 0.025 | 0.020 | Tint ↓ from 0.88/0.90; noise added |
| `material.popover` | 20 | 0.9 | 0.68 | 0.74 | 0.030 | 0.025 | Tint ↓ from ~0.85; sat ↑ from 0.7 |
| `material.launcher` | 24 | 0.9 | 0.66 | 0.72 | 0.030 | 0.025 | Tint ↓ from ~0.85; blur ↑ from 20 |
| `material.hud` (OSD) | 24 | 0.8 | 0.78 | 0.82 | 0.020 | 0.015 | Tint ↓ from 0.92/0.94; intentional heavier tint for HUD legibility |
| `material.notification` | 20 | 0.9 | 0.68 | 0.74 | 0.030 | 0.025 | Matches popover |
| Window title bar (SSD) | 36 | 0.6 | 0.72 | 0.78 | 0.020 | 0.015 | Tint ↓ from 0.88/0.90; sat unchanged (already 0.6) |
| Switcher overlay | 28 | 0.85 | 0.64 | 0.70 | 0.035 | 0.030 | Lowest tint; highest noise (largest area, most backdrop variance) |

### 4.2 Why these values work

- **Tint reduction (−0.14 to −0.22):** The previous 0.88–0.92 tint range left
  only 8–12 % of the backdrop signal. At 0.64–0.78, 22–36 % of the backdrop
  transmits, which is the threshold where human vision reliably perceives
  "glass" rather than "painted panel". Text contrast is preserved because
  `text_primary` and `text_link_on_glass` were validated against the
  **brightest** transmitted tone at these lower tints.
- **Saturation increase (0.6 → 0.85–1.0):** Desaturated blur flattens colour
  into grey, reinforcing the charcoal impression. Retaining 85–100 % saturation
  lets wallpaper hues show through as colour, not tone. The top bar keeps 1.0
  because it is permanent and must remain neutral; popovers and launcher can
  afford slight desaturation to avoid competing with content.
- **Noise addition (0.015–0.035 α):** Subtle luminance noise breaks up the
  smooth gradient that reads as "plastic" or "painted". It also masks minor
  banding artefacts from the blur pass at 8-bit output. The noise is
  monochromatic, static (not animated), and applied **after** tint compositing
  so it does not affect text rendering. Alpha is kept below 0.04 to avoid
  grain visibility at normal viewing distance.
- **Blur radius tuning:** Launcher and switcher get more blur (24–28 px) because
  they are larger surfaces where coarse detail would distract. Popovers stay at
  20 px to keep menu text sharp against the frosted field. The top bar stays at
  16 px per the existing contract (§1 look-and-feel).

### 4.3 Validation requirement

> Default wallpaper is now fluid-default dark/light (BL2357); read "Obsidian" as the shipped default.

Every material above must pass a **worst-case backdrop test**: render the
surface over the brightest and darkest regions of the default Obsidian
wallpaper at 4K, then measure `text_primary` and `text_link_on_glass` contrast
at 13 px. Both must meet ≥ 4.5:1. If a wallpaper change breaks this, the
compositor must clamp tint alpha upward (max +0.06) to restore contrast, and
log the adjustment. This clamp is the only permitted runtime deviation from
the table above.

### 4.4 Reduce-transparency override

When `prefers-reduced-transparency` is set, all materials resolve to their
opaque approximation tokens (`surface`, `surface_elevated`, `hud_solid`).
Blur, saturation, tint and noise are all bypassed. Shadows are removed.
This is unchanged from the existing contract; the new parameters do not
introduce any additional reduced-transparency behaviour.

---

### 4.5 Current values (design/tokens.json)

Every glass material the compositor and shell draw with, both looks, exactly as `design/tokens.json` `material.<name>` carries them. `material_verify::tests::bl9061_section_4_5_equals_the_tokens_in_both_looks` fails when a cell and a token disagree, or when a glass material is missing here. History of the recent values: BL9003 (dark bar / chrome / control centre tint 0.208, saturation 1.8 dark), BL9024 (the bar's CPU/GPU frost parity at 0.208), BL9019 (sidebar 0.40 / 1.8), BL9059 (loop 73: dark popover 0.30, notification 0.28, status popover 0.26). BL9151 (owner P0, bright Liquid Glass): bar tint 0.16 dark / 0.28 light (the lowest that still blurs window detail and keeps bar glyph edges crisp, BL614/BL1220), control centre 0.20 / 0.26, popover, notification, status and calendar popovers 0.25 dark (the BL9003 floor that keeps text behind a popover unreadable) / 0.26-0.30 light, launcher 0.20 / 0.26, cards 0.30 / 0.38; saturation 2.0 dark / 1.8 light on all of them (`material.backdrop.saturate_max` 2.0) except the window title bar `chrome`, which keeps 0.208 / 0.32 and 1.8 / 1.6 so 13 px title text holds 4.5:1 over a white window behind it (BL2262); a dark-look luminosity lift toward white (`lift`) of 0.08 on the popover family, launcher and notifications so glass lifts above the wallpaper instead of darkening it (the light look keeps 0.05: a 0.30 light lift drops the light glass body below the BL9003 60 % wallpaper-chroma floor, a white veil); specular rims (`rim_light`) 0.45-0.60. Text contrast stays at least 4.5:1 through the bright-wallpaper tint clamp and glass-ink shadow under text, not by darkening the whole surface.

| Material | Blur dark | Blur light | Saturation dark | Saturation light | Tint dark | Tint light |
|---|---|---|---|---|---|---|
| `hud` | 24 | 24 | 0.8 | 0.8 | 0.78 | 0.82 |
| `regular` | 44 | 35 | 1.8 | 1.7 | 0.26 | 0.38 |
| `thin` | 32 | 27 | 1.8 | 1.6 | 0.299 | 0.88 |
| `bar` | 44 | 48 | 2.0 | 1.8 | 0.16 | 0.28 |
| `popover` | 60 | 48 | 2.0 | 1.8 | 0.25 | 0.3 |
| `launcher` | 52 | 52 | 2.0 | 1.8 | 0.2 | 0.26 |
| `notification` | 48 | 52 | 2.0 | 1.8 | 0.25 | 0.28 |
| `switcher` | 48 | 52 | 1.8 | 1.6 | 0.4 | 0.4 |
| `sidebar` | 30 | 30 | 1.8 | 1.6 | 0.4 | 0.403 |
| `thick` | 45 | 45 | 1.6 | 1.6 | 0.76 | 0.76 |
| `chrome` | 48 | 48 | 1.8 | 1.6 | 0.208 | 0.32 |
| `panel` | 20 | 20 | 1.45 | 1.45 | 0.58 | 0.82 |
| `card` | 28 | 24 | 1.8 | 1.6 | 0.3 | 0.38 |
| `dock` | 48 | 40 | 1.4 | 1.4 | 0.38 | 0.42 |
| `ultra_thin` | 21 | 21 | 1.4 | 1.4 | 0.92 | 0.92 |
| `control_centre` | 48 | 48 | 2.0 | 1.8 | 0.2 | 0.26 |
| `lock_card` | 52 | 52 | 1.8 | 1.7 | 0.195 | 0.3 |
| `account_card` | 48 | 52 | 1.8 | 1.6 | 0.208 | 0.38 |
| `calendar_popover` | 60 | 48 | 2.0 | 1.8 | 0.25 | 0.26 |
| `status_popover` | 48 | 48 | 2.0 | 1.8 | 0.25 | 0.26 |
| `calendar` | 60 | 60 | 1.8 | 1.7 | 0.468 | 0.72 |

## 5. Builder checklist

| Backlog area | Item | Spec section | Acceptance criterion |
|---|---|---|---|
| compositor/elevation | Shadow layers for e0–e4 | §1.1 | Five levels implemented with exact y/blur/α pairs; no pure-black shadows |
| compositor/elevation | Surface-to-elevation binding | §1.2 | Each named surface uses the specified level; switcher at e4, tiles at e0 |
| compositor/elevation | Active/inactive window shadow cross-fade | §1.3 | 140 ms standard ease between e4 and e3; no scale or slide |
| compositor/elevation | Tiled/maximized shadow suppression | §1.4 | Zero shadow on shared edges, outer tiled edges, maximized windows |
| theme/text | `text_link_on_glass` token (dark + light) | §2.1, §2.2 | ≥ 4.5:1 on bright wallpaper through tint 0.72/0.78 |
| theme/text | `text_link_on_glass_stacked` token | §2.1, §2.2 | ≥ 4.5:1 on double-tinted base |
| theme/text | `text_link` on opaque pane | §2.1, §2.2 | ≥ 4.5:1 on `surface` token; replaces direct `accent` usage |
| theme/text | Audit: remove `accent` as small text colour | §2.3 | Grep confirms zero instances of `accent` on ≤13 px text |
| theme/text | `text_link_hover` token | §2.3 | ≥ 4.5:1; underline on hover only |
| compositor/glass | Inner edge definition token | §3.1 | `edge_definition` at specified α per material; uniform, non-directional |
| compositor/glass | Catch-light retirement | §3.3 | Old 0.035/0.05 catch-light values removed from all material definitions |
| compositor/glass | Glass tint/saturation/noise parameters | §4.1 | Each material matches table; tint ≤ 0.78 dark, ≤ 0.82 light |
| compositor/glass | Worst-case backdrop contrast validation | §4.3 | Automated test passes for both themes at 13 px body + link |
| compositor/glass | Runtime tint clamp for contrast recovery | §4.3 | Clamp ≤ +0.06; logged when triggered |
| compositor/glass | Noise implementation | §4.2 | Monochromatic, static, post-tint, α per table; no grain at 1× |
| compositor/glass | Reduce-transparency solid fallback | §4.4 | All new parameters bypassed; opaque tokens used |

---

## Appendix A — Token additions required

These tokens must be added to `sankasi-themes.json` (both dark and light):

```
text_link_on_glass          // §2 link/accent on single glass
text_link_on_glass_stacked  // §2 link/accent on stacked glass
text_link                   // §2 link/accent on opaque pane (replaces accent-for-text)
text_link_hover             // §2.3 hover state for links
edge_definition             // §3 perimeter line base (multiplied by α per material)
```

Existing tokens **unchanged**: `text_primary`, `text_secondary`, `text_muted`,
`accent`, `accent_fg`, `accent_hover`, `accent_press`, `focus_ring`, `border`,
`divider`, `hover`, `selected`, `shadow`, `surface`, `surface_elevated`,
`title_bar`, `popover`, `hud`, `switch_off`, `danger`.

## Appendix B — Deprecated values (remove from codebase)

| Old value | Location | Replacement |
|---|---|---|
| Inner catch-light 0.035 dark / 0.05 light | `material.popover` | `edge_definition` @ 0.10/0.14 |
| Tint alpha 0.88 dark / 0.90 light | `material.chrome` | 0.72 / 0.78 |
| Tint alpha 0.92 dark / 0.94 light | `material.hud` | 0.78 / 0.82 |
| Saturation 0.7 on popovers | `material.popover` | 0.9 |
| `accent` used as ≤13 px text colour | theme consumers | `text_link` / `text_link_on_glass` |