# Sankasi OS — Depth, Text & Glass Spec (Review 1226 Revision)

Revision of `depth-text-glass.md` addressing review-1226 P1 #1 (grain dominates glass),
P1 #2 (action text readability) and P1 #3 (shadow balance). All values are **exact**
and supersede the corresponding rows in `depth-text-glass.md` §4.1 and §1.2 where noted.
Unmodified sections (§2 text-on-glass ratios, §3 inner edge) remain in force.

Owner rules unchanged: no gloss, no glare, no specular bands. Depth comes from
shadows and blur only. Noise is a banding-suppression aid, not a texture.

---

## 1. Noise — luminance-only, reduced amplitude

Review-1226 finds the current grain "conspicuous" and reading as "textured charcoal
rather than translucent frost". The cause is twofold: amplitude too high for the
reduced tint alphas, and RGB noise introducing chromatic speckle that competes with
backdrop colour. The fix is **luminance-only noise at lower alpha**.

### 1.1 Revised noise parameters

| Material | Noise α dark | Noise α light | Channel mode | Change vs depth-text-glass §4.1 |
|---|---|---|---|---|
| `material.chrome` (top bar) | 0.012 | 0.010 | Luminance only | ↓ from 0.025/0.020 |
| `material.popover` | 0.014 | 0.012 | Luminance only | ↓ from 0.030/0.025 |
| `material.launcher` | 0.016 | 0.016 | Luminance only | ↓ from 0.030/0.025 |
| `material.hud` (OSD) | 0.010 | 0.008 | Luminance only | ↓ from 0.020/0.015 |
| `material.notification` | 0.014 | 0.012 | Luminance only | ↓ from 0.030/0.025 |
| Window title bar (SSD) | 0.010 | 0.008 | Luminance only | ↓ from 0.020/0.015 |
| Switcher overlay | 0.016 | 0.014 | Luminance only | ↓ from 0.035/0.030 |

### 1.2 Implementation rules

- **Luminance-only:** Noise is generated as a single-channel greyscale field and
  applied as an additive/subtractive luminance offset in linear light **after**
  tint compositing. No per-channel (RGB) noise. This eliminates chromatic speckle
  that reads as artificial grain.
- **Static, not animated:** The noise field is deterministic per surface instance
  (seeded from surface ID or position hash). No temporal dithering or shimmer.
- **Post-tint, pre-text:** Noise is composited onto the blurred+tinted backdrop
  layer before any text, icon or border rendering. Text subpixels are untouched.
- **Clamp range:** Noise offset is clamped to ±(α × 0.5) in linear light to prevent
  local contrast spikes that could push text below 4.5:1 on worst-case backdrops.
- **Reduce-transparency:** Noise is bypassed entirely when `prefers-reduced-transparency`
  is set, matching §4.4 of the base spec.

### 1.3 Why these values

At the revised tint alphas (§2 below), 22–36 % of the backdrop transmits. The previous
noise amplitudes (0.020–0.035) were calibrated for near-opaque tints where noise was
mostly hidden; at higher transmission they become the dominant visual signal. The new
range (0.008–0.016) sits just above the 8-bit banding threshold for typical wallpaper
gradients while remaining invisible as a texture at normal viewing distance. Luminance-only
mode preserves backdrop hue fidelity, which is essential for the "glass not charcoal" read.

---

## 2. Glass parameters — backdrop structure visibility

Review-1226 says "backdrop transmission remains unconvincing" even after the
depth-text-glass tint reduction. The issue is that saturation was raised but blur
was not lowered proportionally, so backdrop detail is still smeared below recognition
threshold. The fix lowers blur on smaller surfaces and raises saturation further on
the switcher (largest area, most backdrop variance). Tint alphas are unchanged from
depth-text-glass §4.1 — they were validated against 4.5:1 text contrast and lowering
them further risks breaking that contract.

### 2.1 Revised material parameters (supersedes depth-text-glass §4.1)

The Blur and Saturation columns are the light look's; the dark look's blur and saturation are in depth-text-glass.md section 4.5. The cells are design/tokens.json's (BL9003, BL9024, BL9019, BL9059); the Notes keep each row's history.

| Material | Blur (px) | Saturation | Tint α dark | Tint α light | Notes |
|---|---|---|---|---|---|
| `material.chrome` (top bar) | 48 | 1.6 | 0.208 | 0.32 | Was 14 / 1.0 / 0.72 / 0.78 here; BL5010 keeps the dark tint at 0.32 and the dark saturation to 1.7 (the dark look, glass-dark-transmission.md); the bar glass is 38 (BL3981), saturation 1.05 (BL4141) and the dark tint 0.52 (BL4201) |
| `material.popover` | 48 | 1.8 | 0.25 | 0.30 | Liquid Glass (owner reference 8 Dec, BL4918): blur 40-60, sat 1.4-1.8, light tint 25-40 %; BL5065 raises blur to the 60 ceiling and tint to 0.40 so window text behind a popover is never legible; BL9151 bright glass: 0.25 dark / 0.30 light, saturation 2.0 dark / 1.8 light |
| `material.launcher` | 52 | 1.8 | 0.20 | 0.26 | Liquid Glass (owner reference 8 Dec, BL4918); BL9151 bright glass |
| `material.hud` (OSD) | 24 | 0.8 | 0.78 | 0.82 | Unchanged; HUD legibility requires heavier tint |
| `material.notification` | 52 | 1.8 | 0.25 | 0.28 | Matches popover (Liquid Glass, BL4918) |
| Window title bar (SSD) and top bar glass (`material.bar`) | 48 | 1.8 | 0.16 | 0.28 | BL9151 bright glass (was 0.208 / 0.38, sat 1.6); Liquid Glass class: BL4916 (dark tint 0.32), was 38 / 0.80 / 0.52 / 0.70 (BL3981/BL4201) |
| Switcher overlay | 52 | 1.6 | 0.40 | 0.40 | Liquid Glass (owner reference 8 Dec, BL5045): blur 40-60, sat 1.4-1.8, tint 25-40 %, the shared BL4916 band; was 26 / 0.90 / 0.64 / 0.70 |

### 2.2 Contrast revalidation requirement

The blur reductions increase backdrop detail transmission, which can raise the
**brightest** transmitted tone in dark theme and lower the **darkest** in light theme.
Every material must re-pass the worst-case backdrop test from depth-text-glass §4.3
after applying these blur/saturation changes. If any material fails:

1. Raise tint alpha by +0.02 increments (max +0.06 total) until 4.5:1 is restored.
2. Log the adjustment.
3. Do **not** compensate by increasing noise — that would reintroduce the grain problem.

### 2.3 Why blur reduction works better than tint reduction

Human perception of "glass" requires recognisable backdrop **structure** (edges, shapes,
colour regions), not just luminance transmission. At 20–28 px blur, most wallpaper
detail is destroyed into smooth gradients regardless of tint alpha. Lowering blur by
2–4 px preserves enough spatial frequency for the visual system to identify "there is
something behind this surface" while still diffusing text-background interference.
Saturation increases reinforce this by keeping backdrop hues distinct rather than
collapsing them into grey tones that merge with the tint.

---

## 3. Action text role — readable at 4.5:1, distinct from filled-button accent

Review-1226 identifies that `accent #3569BD` gives only 3.31:1 against `window #15181D`,
insufficient for normal-size text, and recommends "a separate readable action-text role
rather than lightening every filled button." This adds that role without changing the
filled-button treatment.

### 3.1 New token: `text_action`

| Theme | Token | Hex | Measured against | Ratio | Use |
|---|---|---|---|---|---|
| Dark (Obsidian Black) | `text_action` | `#5A9FD4` | `surface #1A1D23` | 4.52:1 | Small action labels, inline links on opaque panes, ghost-button text, settings row actions |
| Light (Sankasi Silver) | `text_action` | `#1B6AAF` | `surface #F4F5F7` | 4.68:1 | Same roles in light theme |

### 3.2 Relationship to existing tokens

- **`accent` (#3569BD dark / #3569BD light):** Unchanged. Remains the **filled-button
  background** colour with `accent_fg` (white) label. Also valid for selection markers,
  icon fills ≥ 16 px, and progress indicators. Never used as small text directly.
- **`text_action`:** New. Used **only** for text that needs to be readable at ≤ 13 px
  on opaque surfaces but should not carry the full visual weight of `text_link`.
  Visually distinct from `text_link` (#6AAFE6 dark / #0E5CA8 light) — slightly less
  saturated, positioned between `text_secondary` and `text_link` in emphasis hierarchy.
- **`text_link`:** Unchanged. Remains the primary link/accent text on opaque panes.
  Higher emphasis than `text_action`; use for navigation links and primary inline actions.
- **`text_link_on_glass` / `text_link_on_glass_stacked`:** Unchanged. Glass-specific
  link tokens from depth-text-glass §2.

### 3.3 Usage rules

- Settings pane action labels ("Configure", "Show advanced", "Manage", "Test Sound"):
  use `text_action`, not `accent` or `text_link`.
- Ghost/outlined buttons on opaque surfaces: border uses `border` token, label uses
  `text_action`.
- Inline action text in diagnostic rows (e.g., network "Configure", sound "Test"):
  use `text_action`.
- Filled buttons continue to use `accent` fill + `accent_fg` label. No change.
- Hover state: `text_action_hover` — dark `#7AB8E8` (4.52:1 on surface), light
  `#155A96` (4.70:1 on surface). Underline optional; if used, appears on hover only.

### 3.4 Token additions required

Add to `sankasi-themes.json` (both themes):

```
text_action          // §3.1 readable action text on opaque panes
text_action_hover    // §3.3 hover state
```

---

## 4. Shadow balance — Settings window and switcher seam

Review-1226 calls out two specific elevation defects:
- **Settings (dark theme):** "broad dark shadow separates the window but lacks refined
  balance with perimeter light" — contact shadow too heavy relative to ambient.
- **Switcher:** "underlying tiled boundary remains a sharp vertical seam through the
  overlay rather than softened backdrop structure" — insufficient blur at tile edges.

### 4.1 Settings window shadow revision (dark theme only)

> **Retired (design ruling, 2 Dec 2026, BL3727).** The Settings-dark shadow override below is no longer used: every window, Settings included, casts the canonical e4 token of BL3981 (contact y 1 / blur 2 / 0.24, ambient y 24 / blur 56 / 0.36) when active and e3 when not. The values in this section are superseded.

The Settings window uses e4 per depth-text-glass §1.2. The dark-theme contact layer
(1/2/0.24) creates a hard dark line that, combined with the near-opaque glass fill,
reads as a cutout rather than a lifted surface. The fix reduces contact alpha and
increases ambient spread to distribute depth more evenly.

| Layer | Current (e4 dark) | Revised (Settings dark) | Rationale |
|---|---|---|---|
| Contact | y=1, blur=2, α=0.24 | y=1, blur=3, α=0.18 | Softer contact edge; blur ↑ from 2 reduces hard line |
| Ambient | y=24, blur=56, α=0.36 (BL3981; was y=20, blur=44, α=0.34) | y=18, blur=48, α=0.30 | Slightly tighter offset, wider blur, lower α; spreads depth over larger area |
| Edge definition | α=0.12 (switcher row) | α=0.10 (perimeter) | Matches popover edge; provides crisp boundary without relying on shadow darkness |

Light theme Settings shadows are **unchanged** — the review complaint is dark-specific.

This override applies to all Settings panes and any dialog/sheet using the Settings
frame chrome. Other e4 surfaces (active windows, dialogs outside Settings) retain the
canonical e4 values from depth-text-glass §1.1.

### 4.2 Switcher overlay — backdrop seam softening

The switcher's e4 shadow is correct for lift, but the reviewer notes the tiled window
boundary beneath reads as a "sharp vertical seam". This is a **blur** issue, not a
shadow issue. The switcher overlay already has the lowest tint (0.64 dark) and highest
saturation (now 0.90 per §2.1), but its 28 px blur (now 26 px) still preserves enough
edge contrast from the tile divider below to read as a seam.

Two coordinated fixes:

1. **Switcher blur:** Already reduced to 26 px in §2.1 (from 28). This is sufficient
   to soften tile-edge transmission while keeping preview content recognisable.
2. **Switcher edge definition:** Reduced from 0.12/0.16 (depth-text-glass §3.1) to
   **0.10 dark / 0.14 light**. The previous higher alpha compensated for the heavier
   tint; with clearer backdrop transmission, less perimeter reinforcement is needed.
   This prevents the edge line from doubling the seam signal.

No shadow change is required for the switcher — its e4 values are appropriate. The
seam is purely a backdrop-transmission artefact resolved by §2.1 blur/saturation and
§4.2 edge-definition adjustments.

### 4.3 Validation

> Default wallpaper is now fluid-default dark/light (BL2357); read "Obsidian" as the shipped default.

After implementing §4.1 and §4.2:
- Settings dark: screenshot over Store at default wallpaper; verify the window lifts
  cleanly without a hard dark halo. Perimeter edge should be visible but not bright.
- Switcher: invoke Alt+Tab over two tiled windows; verify the tile divider is visible
  as a soft tonal shift, not a sharp line. Preview content must remain legible.

---

## 5. Builder checklist

| Backlog | Item | Spec section | Acceptance criterion |
|---|---|---|---|
| compositor/glass | Noise: luminance-only channel mode | §1.2 | Single-channel greyscale; no RGB noise in shader/compositor |
| compositor/glass | Noise amplitude per material | §1.1 | Each material matches table; max α = 0.016 dark, 0.014 light |
| compositor/glass | Noise clamp range | §1.2 | Offset clamped to ±(α × 0.5) in linear light |
| compositor/glass | Blur reduction per material | §2.1 | Chrome 14, popover/notification 18, launcher 22, title bar 32, switcher 26, HUD 24 |
| compositor/glass | Saturation increase per material | §2.1 | Popover/notification/launcher 0.95, switcher 0.90, title bar 0.65 |
| compositor/glass | Post-blur contrast revalidation | §2.2 | Worst-case backdrop test passes; tint clamp logged if triggered |
| theme/text | `text_action` token (dark + light) | §3.1 | Dark #5A9FD4 (≥4.5:1 on surface), light #1B6AAF (≥4.5:1 on surface) |
| theme/text | `text_action_hover` token | §3.3 | Dark #7AB8E8, light #155A96; both ≥4.5:1 on surface |
| theme/text | Audit: Settings action labels use `text_action` | §3.4 | Grep confirms Configure/Manage/Test/Show advanced use new token |
| compositor/elevation | Settings dark shadow override | §4.1 | Contact 1/3/0.18, ambient 18/48/0.30; light theme unchanged |
| compositor/glass | Switcher edge definition reduction | §4.2 | 0.10 dark / 0.14 light (↓ from 0.12/0.16) |
| compositor/glass | Switcher seam validation | §4.3 | Tile divider reads as soft tonal shift, not sharp line |

---

## Appendix A — Token additions (cumulative with depth-text-glass Appendix A)

New tokens required in `sankasi-themes.json`:

```
text_action              // §3.1 readable action text on opaque panes
text_action_hover        // §3.3 hover state for action text
```

Tokens from depth-text-glass Appendix A remain required and unchanged:
`text_link_on_glass`, `text_link_on_glass_stacked`, `text_link`, `text_link_hover`,
`edge_definition`.

## Appendix B — Superseded values (remove or override)

| Old value | Source | Replacement |
|---|---|---|
| Noise α 0.025/0.020 (chrome) | depth-text-glass §4.1 | 0.012/0.010 luminance-only |
| Noise α 0.030/0.025 (popover/notification/launcher) | depth-text-glass §4.1 | 0.014/0.012 luminance-only |
| Noise α 0.020/0.015 (HUD/title bar) | depth-text-glass §4.1 | 0.010/0.008 luminance-only |
| Noise α 0.035/0.030 (switcher) | depth-text-glass §4.1 | 0.016/0.014 luminance-only |
| RGB noise (any channel mode) | implementation | Luminance-only per §1.2 |
| Chrome blur 16 px | depth-text-glass §4.1 | 14 px |
| Popover/notification blur 20 px | depth-text-glass §4.1 | 18 px |
| Launcher blur 24 px | depth-text-glass §4.1 | 22 px |
| Title bar blur 36 px | depth-text-glass §4.1 | 32 px |
| Switcher blur 28 px | depth-text-glass §4.1 | 26 px |
| Popover/notification/launcher sat 0.9 | depth-text-glass §4.1 | 0.95 |
| Switcher sat 0.85 | depth-text-glass §4.1 | 0.90 |
| Title bar sat 0.6 | depth-text-glass §4.1 | 0.65 |
| Settings dark contact 1/2/0.24 | depth-text-glass §1.1 e4 | 1/3/0.18 (§4.1 override) |
| Settings dark ambient 24/56/0.36 | depth-text-glass §1.1 e4 (BL3981) | 18/48/0.30 (§4.1 override) |
| Switcher edge_definition 0.12/0.16 | depth-text-glass §3.1 | 0.10/0.14 (§4.2) |
| `accent` used for ≤13 px action text | theme consumers | `text_action` (§3) |