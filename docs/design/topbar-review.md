# Top bar native scaffold — design review (round 1)

**Reviewed commit:** `4ba206f` (shell/top-bar-native scaffold)
**Rendered artefact:** `shell/top-bar-native/tests/headless_topbar_dark.png` (3840 × 64, scale 2)
**Spec reference:** `docs/design/look-and-feel.md` §1, mockup `design/mockups/desktop-dark-hub-open.svg`

Each item lists the element, what was measured in the headless render vs the spec value, and the exact file + line to fix. Items marked **[STYLE]** are pure styling constants that I will fix directly; items marked **[LOGIC]** require changes by sk-bar.

---

## Critical (visible in current render)

1. **Bar height: 32 px logical, spec = 28 px.** Measured: `BAR_HEIGHT = 32` in `state.rs:25`. Render is 64 px tall at scale 2 instead of 56 px. **[STYLE]** → change `BAR_HEIGHT` to `28` in `shell/top-bar-native/src/state.rs:25`.

2. **Background token wrong: uses `sidebar` (#101318), spec = `title_bar` (#191D23).** Measured in `draw.rs:27`: `state.theme.x.get("sidebar")`. The rendered bar is noticeably darker than the mockup's title bar. **[STYLE]** → change fallback chain in `shell/top-bar-native/src/draw.rs:27` from `"sidebar"` to `"title_bar"`, falling back to `state.theme.panel`.

3. **Bottom hairline opacity 0.5, spec = 0.4.** Measured in `draw.rs:33`: alpha `0.5`. **[STYLE]** → change alpha to `0.4` in `shell/top-bar-native/src/draw.rs:33`.

4. **Icon size 16 px logical, spec = 18 px for top-bar glyphs.** Measured in `draw.rs:182`: `let icon_size = 16.0_f32`. Spec §1.1 requires 18 × 18 glyph inside 28 × 28 hit target. **[STYLE]** → change `icon_size` to `18.0` in `shell/top-bar-native/src/draw.rs:182`.

5. **Button hit-target width = icon_size + pad×2 = 32 px, spec = 28 × 28.** Measured in `bar.rs:56`: `btn_w = icon_size + pad * 2.0` with `pad = 4.0` and `icon_size = 24.0` → 32 px. After fixing icon_size to 18, this becomes 26 px; pad should be 5.0 to yield exactly 28 px. **[STYLE]** → change `pad` to `5.0` and recalculate `btn_w` in `shell/top-bar-native/src/bar.rs:53-56`.

6. **Left-cluster inter-button gap = 4 px, spec = 4 px right margin between elements but 8 px after app-menu before app icons.** Measured in `bar.rs:65`: `gap * 2.0` = 8 px after app menu ✓, but all other gaps are 4 px which matches spec §1.1. No change needed here once btn_w is corrected.

7. **Right-cluster layout computed from right edge using estimated text width (`len * 7.5`), causing overlap risk.** Measured in `bar.rs:84`: `dt_w = dt_text.len() as f32 * 7.5 + pad * 2.0`. At scale 2 with tabular-nums Inter 13 px medium, "Mon 24 Nov 14:32" is ~170 px logical, not `16 * 7.5 + 8 = 128`. This causes the date to collide with adjacent icons. **[LOGIC]** → replace character-width estimation with actual shaped-text measurement via `TextRenderer::measure_line()` (needs new method). File: `shell/top-bar-native/src/bar.rs:84` and `shell/top-bar-native/src/text.rs`.

8. **Date/time colour = `text_muted` (#929CA8), spec = `text_primary` (#F4F6F9).** Measured in `draw.rs:100`: passes `state.theme.mut_`. Spec §1.3 says date/time uses `text_primary`. **[STYLE]** → change colour argument to `state.theme.fg` in `shell/top-bar-native/src/draw.rs:100`.

9. **Centre title format uses plain dash `-`, spec = en dash ` — ` with spaces.** Measured in `state.rs:162-167`: `centre_title()` returns raw `focused_app_name` without appending " — Sankasi OS". The headless test hardcodes the correct string, but production code does not format it. **[LOGIC]** → update `centre_title()` in `shell/top-bar-native/src/state.rs:162-167` to return `format!("{} — Sankasi OS", self.focused_app_name)` when focused, or `"Sankasi OS"` in `text_muted` when unfocused.

10. **App-icon active indicator dot radius = 2 px, spec = 2 px ✓ but vertical position `ph - 3.0` places it too high.** Measured in `draw.rs:64`: `cy = ph - 3.0`. With 28 px bar height the dot centre should be at `ph - 4.0` to sit 2 px above the bottom edge with 2 px radius. **[STYLE]** → change `cy` to `ph - 4.0` in `shell/top-bar-native/src/draw.rs:64`.

11. **Notification badge dot radius = 3 px, spec = 3 px ✓ but position `(ex + ew - 4.0, 4.0)` is offset from top-right corner.** Spec §1.3 places the 6 px (3 px r) dot at the top-right of the icon bounding box. Current placement is correct for a 32 px button but will shift when btn_w changes to 28. **[STYLE]** → verify after btn_w fix; likely needs `ex + ew - 3.0, 3.0` in `shell/top-bar-native/src/draw.rs:75`.

12. **No hover fill on non-active buttons.** Measured in `draw.rs:177-179`: only draws background when `active == true`. Spec §4 requires `hover` token fill on pointer enter for all interactive elements. **[LOGIC]** → add hover-state tracking per element and pass `hovered: bool` to `draw_icon_button`. Files: `shell/top-bar-native/src/state.rs`, `shell/top-bar-native/src/draw.rs:165-203`.

13. **No keyboard focus ring.** Spec §1.4 / §4 requires 2 px `focus_ring` inset ring on keyboard-focused buttons. Not implemented. **[LOGIC]** → track focused element index, draw inset ring in `draw_icon_button`. Files: `shell/top-bar-native/src/state.rs`, `shell/top-bar-native/src/draw.rs`.

14. **Running-app accent dot always drawn when `running == true`, spec = only when the app is the active/focused window.** Measured in `draw.rs:60-66`: checks `*running` not `*active`. **[LOGIC]** → change condition to `*active` in `shell/top-bar-native/src/draw.rs:60`.

## Typography

15. **Body text metrics: `Metrics::new(13.0, 13.0 * 1.4) = 13/18.2`, spec = 13/18.** Measured in `text.rs:19`. Line-height 18.2 vs spec 18. Minor but measurable at scale 2. **[STYLE]** → change to `Metrics::new(13.0, 18.0)` in `shell/top-bar-native/src/text.rs:19`.

16. **Centre title weight not set; cosmic-text defaults to Regular (400), spec = Semibold (600).** Measured in `text.rs:33`: `Attrs::new().family(...)` with no weight. **[STYLE]** → add `.weight(cosmic_text::Weight::SEMIBOLD)` in `shell/top-bar-native/src/text.rs:33` and create a separate attrs builder for headline-weight text.

17. **Date/time font attributes use default SansSerif family, not Inter explicitly.** Cosmic-text may fall back to system sans-serif. **[STYLE]** → add `.family(cosmic_text::Family::Name("Inter"))` to date/time attrs in `draw.rs` or pass attrs through `TextRenderer`.

18. **Tabular lining figures not enabled for clock text.** Spec §1.3 / §5 requires `font-variant-numeric: tabular-nums`. Cosmic-text supports this via `Attrs::features`. **[STYLE]** → enable `tnum` feature on date/time attrs in `shell/top-bar-native/src/text.rs` or `draw.rs`.

## Missing elements / structural

19. **Nine-dots icon name `"grid"` may not exist in sankasi-ui icon set.** The headless render shows a fallback square. Should use the dedicated nine-dots SVG from `design/icons/topbar/nine-dots.svg`. **[LOGIC]** → either register the icon in sankasi-ui or embed the SVG path data directly. File: `shell/top-bar-native/src/draw.rs:52`.

20. **App-menu icon name `"menu"` renders as fallback square.** Same issue. Should use `design/icons/topbar/app-menu.svg`. **[LOGIC]** → register or embed. File: `shell/top-bar-native/src/draw.rs:55`.

21. **Show-desktop icon name `"monitor"` renders as fallback square.** Should use `design/icons/topbar/show-desktop.svg`. **[LOGIC]** → register or embed. File: `shell/top-bar-native/src/draw.rs:103`.

22. **Wi-Fi, volume, power, user, bell icons all render as fallback squares.** None of the icon names (`wifi`, `volume-2`, `battery`, `user`, `bell`) resolve in `fx::icon_exists()`. **[LOGIC]** → bulk-register all `design/icons/topbar/*.svg` icons in sankasi-ui, or switch to direct SVG rasterisation. File: `shell/top-bar-native/src/draw.rs` passim.

23. **Aurora Glass chrome material not applied.** Spec §1 requires blur 16, tint alpha 0.88 dark on the top bar background. Current implementation uses solid fill. **[LOGIC]** → implement glass compositing or accept solid approximation with correct token. If solid is accepted, ensure token is `title_bar` (item 2 above). File: `shell/top-bar-native/src/draw.rs:27-28`.

24. **No popover/menu rendering infrastructure.** Hub, app-menu, launcher, and status menus are defined in the spec but have no drawing code. Out of scope for this scaffold review but noted for next iteration.

## Priority ordering for sk-bar

Apply **[STYLE]** items first (1–5, 8, 10–11, 15–18); these are safe constant changes. Then address **[LOGIC]** items in order: 7 (text measurement), 9 (title format), 14 (active dot), 12–13 (hover/focus), 19–22 (icons), 23 (glass). Item 24 is deferred.