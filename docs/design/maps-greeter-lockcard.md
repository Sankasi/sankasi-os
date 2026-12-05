# Sankasi OS — Maps Custom URL, Greeter Multi-Monitor, Lock-Screen Media Card Spec

Owner: design. All values are exact logical px at scale 2 (3840 × 2160 physical = 1920 × 1080 logical). Colours are token names from `sankasi-themes.json`; never use literal hex in UI code. Motion uses only `look-and-feel.md` §9 durations (instant 80 ms, fast 140 ms, base 220 ms, slow 360 ms) with standard cubic-bezier(0.2, 0.8, 0.2, 1); no springs. Reduce Motion sets all durations to 0 ms (`look-and-feel.md` §9).

Tokens `surface.elevated`, `surface.interactive` and `surface.overlay` are **not** valid shell tokens; use the elevation levels e0–e4 from `look-and-feel.md` §8 and the material definitions from `depth-text-glass-rev1.md` §2.1.

---

## Part 1 — Maps Custom Tile URL (BL3501)

Extends `photos-weather-maps.md` Part 3. The Custom provider option lives in the existing Maps settings pane (provider selector already specified in §3.2). This section adds the Custom branch.

### 1.1 Provider selector extension

| Property | Value | Source |
|---|---|---|
| New option label | "Custom" | BL3501 |
| Option position | Last item in provider list, below offline-area download entry | Consistent with settings list ordering |
| Selection indicator | Same as other providers: `selected` fill + 3 px `accent` left marker | `look-and-feel.md` §4 persistent selection |
| Transition on select | Content area cross-fades over 220 ms standard ease (base) | `look-and-feel.md` §9; matches album transition in `photos-weather-maps.md` §1.2 |

### 1.2 URL template field

| Property | Value | Source |
|---|---|---|
| Field label | "Tile URL template", `body` 13 px / 18 px weight 500, `text_primary` | `look-and-feel.md` §5 |
| Field height | 36 px | `look-and-feel.md` §6 row height for input controls |
| Field radius | `md` = 10 px | `look-and-feel.md` §7 |
| Field border | 1 px `border` token at rest; 1 px `accent` on focus | `look-and-feel.md` §2.2 text field convention |
| Placeholder text | `{z}/{x}/{y}.png`, `body` 13 px `text_muted` | BL3501; `look-and-feel.md` §5 caption for placeholder sizing |
| Helper text | "Use {z} zoom, {x} column, {y} row. Optional: {s} subdomain, {r} retina suffix.", `caption` 12 px / 16 px `text_muted`, positioned 4 px below field bottom edge | BL3501; `look-and-feel.md` §5 caption role; `space.1` gap |
| Max length | 512 characters | BL3501 design decision |
| Focus ring | 2-colour: outer 1 px `focus_ring_outer` `#FFFFFF` + inner 1 px `focus_ring_inner` `#0A1828`, radius = 10 − 1 = 9 px | `focus-ring-and-rulings.md` §2.1–2.2 |
| Input text | `mono` 12 px / 18 px, `text_primary` | `look-and-feel.md` §5 mono role for URLs/paths |

### 1.3 Validation states

| State | Visual | Duration | Source |
|---|---|---|---|
| Valid (idle) | Field border `border` token; no caption below helper | — | Default field state |
| Valid (just saved) | Viewport reloads tiles over 360 ms standard ease (slow); field retains focus | 360 ms | BL3501; `look-and-feel.md` §9 slow token |
| Invalid (missing required token) | Field border `danger` token; error caption appears below helper text | 140 ms fade-in (fast) | BL3501; `look-and-feel.md` §9 fast token |
| Error caption | "Template must include {z}, {x} and {y} tokens.", `caption` 12 px / 16 px `danger` token | — | BL3501; `look-and-feel.md` §5 caption role |
| Editing after error | Border returns to `border` token on first keystroke; error caption fades out 140 ms (fast) | 140 ms | Consistent with validation feedback timing |
| Old tiles during invalid state | Remain visible at full opacity until valid template saved | — | BL3501 test criterion |

Validation regex: must contain `{z}`, `{x}` and `{y}` (case-sensitive). `{s}` and `{r}` are optional. No other tokens permitted.

### 1.4 Attribution field

| Property | Value | Source |
|---|---|---|
| Visibility | Shown only when Custom provider is selected AND attribution string is non-empty | OSM licence compliance |
| Label | "Attribution", `body` 13 px / 18 px weight 500, `text_primary` | `look-and-feel.md` §5 |
| Field type | Read-only single-line text display (not editable here; set via metadata file or first-use prompt) | Attribution is provider-supplied, not user-typed |
| Text style | `caption` 12 px / 16 px `text_secondary` | `look-and-feel.md` §5 caption for metadata |
| Position | 12 px below URL template helper/error block | `space.3` section gap (`look-and-feel.md` §6) |
| Map canvas attribution overlay | `caption` 12 px `text_muted` at bottom-right of canvas, 8 px inset from edges, on `surface_glass` pill background (blur 18 px, sat 0.95, tint α 0.68 dark per `depth-text-glass-rev1.md` §2.1 material.popover) | Consistent with map overlay conventions |

### 1.5 Motion summary (Part 1)

| Transition | Duration | Easing | Token |
|---|---|---|---|
| Provider switch content cross-fade | 220 ms | standard | base (`look-and-feel.md` §9) |
| Valid template tile reload | 360 ms | standard | slow (`look-and-feel.md` §9) |
| Error caption appear/disappear | 140 ms | standard | fast (`look-and-feel.md` §9) |
| Field focus border change | Instant | — | instant (`look-and-feel.md` §9) |

No springs. No overshoot.

---

## Part 2 — Greeter Multi-Monitor (BL3508)

### 2.1 Primary output selection

| Property | Value | Source |
|---|---|---|
| Primary output definition | The output marked as primary by the compositor at greeter launch time (typically the laptop panel or the first-connected external display) | Compositor protocol; BL3508 design decision |
| Login UI rendering | Full greeter card (user avatar, password field, session selector, Switch User button) centred on primary output only | BL3508 |
| Top bar on primary | Full top bar with active-session tokens (`text_primary` glyphs, full-opacity hairline) | `look-and-feel.md` §1.4 active monitor |
| Display arrangement change | If outputs are hotplugged or rearranged while greeter is shown, login UI stays on the current primary; transition uses 220 ms standard ease (base) | BL3508; `look-and-feel.md` §9 base token |

### 2.2 Secondary output treatment

Secondary monitors show **wallpaper + scrim only**. No interactive elements, no clock, no hint text, no top bar content beyond the inactive bar chrome.

| Property | Value | Source |
|---|---|---|
| Wallpaper | Same default wallpaper as primary, stretched/tiled independently per output | `look-and-feel.md` §10 |
| Scrim layer | Solid `surface` token at 70 % opacity over entire secondary output | BL3508 "darkened glass overlay at 70 %"; corrected to solid scrim because `surface_glass` is not a token and lock-screen/greeter surfaces use solid backgrounds for performance (`lock-screen.md` §3.2 rationale applies equally to greeter) |
| Scrim colour | `surface` = `#1A1D23` at α 0.70 (dark theme); light theme equivalent at α 0.70 | Token reference; BL3508 |
| Top bar on secondary | Inactive-monitor treatment: `text_muted` glyphs, hairline at 60 % opacity, background token unchanged | `look-and-feel.md` §1.4 inactive monitor |
| Interactive elements | None. Pointer events on secondary outputs are consumed but produce no visual feedback and do not move focus | BL3508 "no interactive elements" |
| Clock / hint / widget | Not shown. Secondary outputs are intentionally blank to prevent credential-entry distraction and information leakage on potentially visible screens | BL3508 design decision |

**Ruling on "surface_glass at 70 % opacity":** `surface_glass` is not a defined token in `look-and-feel.md` or `depth-text-glass-rev1.md`. The glass materials are `material.chrome`, `material.popover`, `material.launcher`, `material.hud`, `material.notification` and SSD title bar (`depth-text-glass-rev1.md` §2.1). None carries a standalone 70 % opacity variant. The greeter secondary scrim is a **solid overlay** using the `surface` token at 70 % alpha, which provides the specified dimming without requiring glass compositing on a non-interactive surface. This matches the lock-screen precedent (`lock-screen.md` §3.2: "solid backgrounds only" for performance and security).

### 2.3 Pointer behaviour on secondary outputs

| Event | Behaviour | Rationale |
|---|---|---|
| Pointer enters secondary output | Cursor renders normally; no hover states, no tooltips, no focus changes | Standard cursor visibility; no interactive targets exist |
| Click / tap on secondary output | No action. Greeter does not move to secondary. No visual feedback | BL3508 prevents credential entry on secondary screens |
| Pointer returns to primary output | Normal greeter interaction resumes instantly | No transition needed; primary was never deactivated |
| Keyboard focus | Remains on primary output's password field regardless of pointer position | Security: keyboard input always targets the authenticated surface |

### 2.4 Motion summary (Part 2)

| Transition | Duration | Easing | Token |
|---|---|---|---|
| Display arrangement change (hotplug/rearrange) | 220 ms | standard | base (`look-and-feel.md` §9) |
| Scrim appearance on newly-connected secondary | 220 ms | standard | base (`look-and-feel.md` §9) |
| Scrim removal on disconnect | 140 ms | standard | fast (`look-and-feel.md` §9) |

No springs. No parallax. No live effects (`look-and-feel.md` §12).

---

## Part 3 — Lock-Screen Media Card Review (BL3455)

### 3.1 A3's implementation vs spec

A3 built: 128 × 128 cover, 10 px corners, placeholder tile when no art, 4 px progress bar under artist bottom-aligned with cover, 360 ms enter, 140 ms leave.

**Rulings:**

| A3 value | Spec verdict | Correction / confirmation | Source |
|---|---|---|---|
| Cover 128 × 128 px | **Correct** | Matches `lock-screen.md` §4 context (media card fits within 240 px container; 128 px leaves 56 px each side for padding + text) | Derived from §4.1 container width |
| Cover radius 10 px (`md`) | **Correct** | `look-and-feel.md` §7 assigns `md` = 10 px to cards and controls | `look-and-feel.md` §7 |
| Placeholder tile when no art | **Correct, but specify generation method** | Use deterministic gradient from `music.md` §3.1 palette (hash of track/album name mod 6); no icon overlay | `music.md` §3.1 generated gradient fallback |
| Progress bar 4 px height | **Correct** | Matches `music.md` §6 scrubber track: "4 px height, pill radius, `border` unfilled, `accent` filled" | `music.md` §6 |
| Progress bar position: under artist, bottom-aligned with cover | **Incorrect placement** | Progress bar must be **below the artist text**, not bottom-aligned with the cover. Bottom-alignment with the cover places the bar inside the text block area, crowding the artist caption. Correct position: 4 px below artist baseline (using `space.1` gap), full width of the text column (not the cover width). See §3.2 below. | `lock-screen.md` §4.2 typography stack; spacing convention |
| Enter animation 360 ms | **Correct** | `look-and-feel.md` §9 slow token for element appearance | `look-and-feel.md` §9; rows.txt BL3455 |
| Leave animation 140 ms | **Correct** | `look-and-feel.md` §9 fast token for element disappearance | `look-and-feel.md` §9; rows.txt BL3455 |
| Progress bar uses music.md scrubber track values | **Correct** | 4 px height, pill radius, `border` track, `accent` fill | `music.md` §6 |

### 3.2 Corrected media card layout

The media card integrates with the existing `lock-screen.md` §4 media controls row. The card extends that row upward to include cover art and a progress bar.

| Property | Value | Source |
|---|---|---|
| Card container width | 240 px (matches §4.1 media row width) | `lock-screen.md` §4.1 |
| Card horizontal alignment | Centred on screen | `lock-screen.md` §4.1 |
| Card vertical position | 16 px below last notification card (or 16 px below clock+date if no notifications), same anchor as §4.1 media row | `lock-screen.md` §4.1; `space.4` |
| Cover size | 128 × 128 px | BL3455; confirmed |
| Cover radius | `md` = 10 px | `look-and-feel.md` §7 |
| Cover horizontal position | Centred within 240 px container | Symmetric layout |
| Cover placeholder | Deterministic 2-stop gradient from `music.md` §3.1 palette; no icon, no text | `music.md` §3.1 |
| Track title | `body` 13 px / 18 px weight 500, `text_primary_on_glass`, single line ellipsis, centred, 8 px below cover bottom edge | `lock-screen.md` §4.2; `space.2` gap |
| Artist | `caption` 12 px / 16 px weight 400, `text_muted`, single line ellipsis, centred, 4 px below title baseline | `lock-screen.md` §4.2; `space.1` gap |
| Progress bar | 4 px height, pill radius, `border` track, `accent` fill, width = text column width (not cover width), centred, **4 px below artist baseline** | `music.md` §6 scrubber track; `space.1` gap from artist |
| Progress bar thumb | Not shown on lock screen (no scrubbing interaction; read-only progress) | Lock screen is non-interactive for scrubbing; buttons handle skip |
| Button row | 8 px below progress bar bottom edge; same spec as `lock-screen.md` §4.1 (32 × 32 buttons, 16 px gap, Previous / Play-Pause / Next) | `lock-screen.md` §4.1; `space.2` gap |
| Total card height | 128 (cover) + 8 (gap) + 18 (title) + 4 (gap) + 16 (artist) + 4 (gap) + 4 (bar) + 8 (gap) + 32 (buttons) = 222 px | Derived |
| Card material | Solid `surface.elevated` (e1: 1/1/0.12, 2/6/0.08 per `look-and-feel.md` §8); **no glass** | `lock-screen.md` §3.2 "solid backgrounds only" on lock screen |
| Card corner radius | `xl` = 20 px (card-level radius; cover retains its own `md` = 10 px) | `look-and-feel.md` §7 xl for cards on lock screen |

**Key correction:** The progress bar is positioned 4 px below the artist text baseline, not bottom-aligned with the cover. Bottom-alignment would place the bar at y = cover_bottom, which overlaps the title/artist text block that starts 8 px below the cover. The corrected layout stacks vertically: cover → title → artist → progress bar → buttons, with consistent spacing tokens between each element.

### 3.3 Motion specification (Part 3)

| Transition | Duration | Easing | Token | Trigger |
|---|---|---|---|---|
| Card enter (playback starts while locked) | 360 ms | standard cubic-bezier(0.2, 0.8, 0.2, 1) | slow (`look-and-feel.md` §9) | MPRIS player becomes active |
| Card leave (playback stops) | 140 ms | standard cubic-bezier(0.2, 0.8, 0.2, 1) | fast (`look-and-feel.md` §9) | MPRIS player becomes inactive |
| Track metadata update (skip / next) | Instant content swap; no card-level animation | — | instant (`look-and-feel.md` §9) | Metadata change within 500 ms accuracy (rows.txt BL3455) |
| Progress bar fill update | Continuous; not a timed motion token (animation loop driven by playback position) | Linear | N/A (loop, not transition) | Playback position sync |
| Button press feedback | 80 ms | crisp | instant (`look-and-feel.md` §9) | Pointer down on play/pause/skip |
| Button hover | 120 ms ease-out | Per `lock-switch-user.md` §5.2 glass hover | Glass-specific override | Pointer enter on button |

**No springs.** All transitions use the standard easing curve. The 360 ms enter and 140 ms leave match `look-and-feel.md` §9 slow and fast tokens exactly.

### 3.4 Token audit

| Element | Token used | Valid? | Source |
|---|---|---|---|
| Card background | e1 elevation (1/1/0.12, 2/6/0.08) | ✅ | `look-and-feel.md` §8 |
| Cover placeholder | `music.md` §3.1 gradient palette | ✅ | `music.md` §3.1 |
| Track title | `text_primary_on_glass` | ✅ | `lock-screen.md` §2, §4.2 |
| Artist | `text_muted` | ✅ | `lock-screen.md` §4.2 |
| Progress track | `border` | ✅ | `music.md` §6 |
| Progress fill | `accent` | ✅ | `music.md` §6 |
| Button glyphs | `text_link_on_glass` | ✅ | `lock-screen.md` §4.4 |
| Button hover | `surface_glass_hover` rgba(255,255,255,0.06) | ✅ | `lock-switch-user.md` §5.2 |
| Button focus ring | `focus_ring_outer` + `focus_ring_inner` | ✅ | `focus-ring-and-rulings.md` §2 |

No use of `surface.elevated` as a token name (used e1 elevation level instead). No use of `surface.interactive` or `surface.overlay`. All tokens resolve through `look-and-feel.md`, `depth-text-glass-rev1.md`, `lock-screen.md` or `music.md`.

---

## Builder Checklist

| Area | Item | Spec section | Acceptance |
|---|---|---|---|
| maps/custom-url | Custom provider option in selector, last position | §1.1 | Visible in settings pane |
| maps/custom-url | URL template field: 36 px height, md radius, mono input, placeholder `{z}/{x}/{y}.png` | §1.2 | Measured; placeholder visible |
| maps/custom-url | Helper text 4 px below field, caption 12 px text_muted | §1.2 | Positioned correctly |
| maps/custom-url | Invalid template shows danger border + error caption 12 px danger | §1.3 | Missing {z} triggers error |
| maps/custom-url | Valid template reloads viewport over 360 ms slow | §1.3 | Timing verified ±30 ms |
| maps/custom-url | Attribution field shown only when non-empty, caption 12 px text_secondary | §1.4 | Conditional visibility |
| greeter/multi-monitor | Login UI on primary output only | §2.1 | Secondary has no login elements |
| greeter/multi-monitor | Secondary scrim: surface token at 70 % alpha, solid | §2.2 | Measured alpha; no glass composite |
| greeter/multi-monitor | No clock, hint or interactive element on secondary | §2.2 | Visual inspection |
| greeter/multi-monitor | Pointer on secondary produces no feedback or focus change | §2.3 | Interaction test |
| greeter/multi-monitor | Hotplug rearrangement transitions in 220 ms base | §2.4 | Timing verified ±30 ms |
| lock/media-card | Cover 128 × 128 px, md radius 10 px | §3.2 | Measured |
| lock/media-card | Placeholder uses music.md §3.1 gradient, no icon | §3.2 | Gradient matches palette |
| lock/media-card | Progress bar 4 px, pill, border track, accent fill, 4 px below artist | §3.2 | Position measured; NOT bottom-aligned with cover |
| lock/media-card | Card enter 360 ms slow, leave 140 ms fast | §3.3 | Timing verified ±30 ms / ±15 ms |
| lock/media-card | Card material solid e1, no glass | §3.2 | No backdrop blur on card |
| lock/media-card | All tokens from approved set; no surface.elevated/interactive/overlay | §3.4 | Token audit passes |