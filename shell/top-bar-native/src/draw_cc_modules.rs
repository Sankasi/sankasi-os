//! BL9936 (owner/control-centre-layout-broken): the Control Centre's module grid, one painter for the live popup and the tests:
//! the connectivity module (Wi-Fi, Bluetooth, Airplane Mode), Focus, the square tiles (Night Light, Dark Mode), Displays and the
//! output device. Everything is drawn from the rects of `CcLayout`, so what is painted and what is pressed cannot differ.
use super::*;
use crate::control_center::{self as cc, Row2, Tile, TileState};

/// What the grid shows beyond the data: the moving parts and the pointer and keyboard state.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Look {
    /// The Airplane tile's fill, 0 to 1 (BL3122).
    pub airplane: f32,
    /// The held-back badge's opacity (BL3120).
    pub badge: f32,
    pub expanded: Option<Tile>,
    /// The focused item while the keyboard is in use.
    pub selected: Option<usize>,
    /// The pressed tile: its index, ms since the press, ms since the release.
    pub press: Option<(usize, f64, Option<f64>)>,
    pub reduced: bool,
}

/// The one module surface of the panel: a light veil with a hairline rim, so a module reads as raised glass on the dense panel body.
pub(super) fn module_card(pm: &mut Pixmap, r: &Row2, dark: bool, scale: f32) {
    // BL5604: a quiet fill and hairline are enough; the previous bright rim
    // plus child outlines made every module read as nested containers.
    let (fill, rim) = if dark { (0.09, 0.08) } else { (0.50, 0.28) };
    fill_rounded_rect(pm, r.x, r.y, r.w, r.h, cc::RADIUS, [255, 255, 255], fill, scale);
    ring_rounded_rect(pm, r.x, r.y, r.w, r.h, cc::RADIUS, 1.0, [255, 255, 255], rim, scale);
}

fn icon(t: Tile, data: &cc::CcData) -> &'static str {
    match t {
        // BL5120: Ethernet uses a wired-network glyph, not the Wi-Fi arcs
        Tile::Wifi if data.wired && !data.wifi_adapter => crate::glyphs::NETWORK_WIRED_ICON,
        Tile::Wifi => "wifi",
        Tile::Bluetooth => "bluetooth",
        // BL5604 (loop #130: "Do Not Disturb and Dark Mode share moon imagery without
        // sufficiently distinct state treatment"): DND wears the muted bell - the same glyph
        // the notification switcher has always used - and Dark Mode keeps the moon, so the two
        // differ in imagery and not only in label.
        Tile::Dnd => "bell-off",
        Tile::DarkMode => "moon",
        Tile::NightLight => "sun",
        Tile::Airplane => "airplane",
        Tile::Display => "monitor",
    }
}

/// BL5604 (loop #130): a row line that does not fit is shortened at a whole word when the
/// words leave most of the width - the loop #66 rule - and at the character ellipsis over the
/// full width otherwise, so a long device name is never cut far earlier than the module allows.
fn fit_line(text: &mut crate::text::TextRenderer, line: &str, w: f32) -> String {
    let words = fit_to_word_tr(text, line, w);
    if !words.ends_with('\u{2026}') {
        return words;
    }
    fit_to_width_tr(text, line, w)
}

/// The disc, the name and the line under it of a wide row. A name too long for one line takes two, and then has no line under it.
#[allow(clippy::too_many_arguments)]
fn wide_row(pm: &mut Pixmap, text: &mut crate::text::TextRenderer, theme: &sankasi_ui::theme::Theme, r: &Row2, icon: &str,
    title: &str, line: &str, level: f32, enabled: bool, chevron: Option<bool>, scale: f32) {
    let muted = glass_muted_ink(theme);
    let fg = if enabled { theme.fg } else { muted };
    let (cx, cy) = (r.x + 10.0 + cc::ROW_DISC_D / 2.0, r.y + r.h / 2.0);
    fill_circle(pm, cx, cy, cc::ROW_DISC_D / 2.0, theme.fg, 0.14, scale);
    if level > 0.0 {
        // BL5604 (loop #66): an active disc bleeds its accent onto the glass around it (soft halo).
        fill_circle(pm, cx, cy, cc::ROW_DISC_D / 2.0 + 4.0, theme.accent, 0.22 * level, scale);
        fill_circle(pm, cx, cy, cc::ROW_DISC_D / 2.0, theme.accent, level, scale);
    }
    glyphs::draw_glyph_sized(pm, icon, cx, cy, 16.0, if level > 0.5 { [255, 255, 255] } else { fg }, 1.0, scale);
    let x = r.x + cc::ROW_TEXT_X;
    let w = r.w - cc::ROW_TEXT_X - if chevron.is_some() { 22.0 } else { 6.0 };
    let weight = cosmic_text::Weight::SEMIBOLD;
    let saved = text.metrics;
    text.metrics = cosmic_text::Metrics::new(12.5, 16.0);
    let width = |text: &mut crate::text::TextRenderer, s: &str| text.shape_line_weight(s, weight).layout_runs().map(|l| l.line_w).fold(0.0_f32, f32::max);
    if width(text, title) > w && title.contains(' ') {
        let cut = title.rfind(' ').unwrap_or(0);
        draw_text_centred_weight_tr(text, pm, x, cy - 16.0, w, 16.0, &title[..cut], fg, scale, weight);
        draw_text_centred_weight_tr(text, pm, x, cy, w, 16.0, &title[cut + 1..], fg, scale, weight);
    } else {
        let title = fit_to_width_tr(text, title, w);
        let y = if line.is_empty() { cy - 8.0 } else { cy - 15.0 };
        draw_text_centred_weight_tr(text, pm, x, y, w, 16.0, &title, fg, scale, weight);
        text.metrics = cosmic_text::Metrics::new(11.0, 14.0);
        // BL5604 (loop #130: "Output text truncates too early"): a line too long ends at a whole
        // word (loop #66) when the words leave most of the width, and at the character ellipsis
        // over the full width otherwise.
        let line = fit_line(text, line, w);
        draw_text_centred_tr(text, pm, x, cy + 1.0, w, 14.0, &line, muted, scale);
    }
    text.metrics = saved;
    if let Some(open) = chevron {
        glyphs::draw_glyph_sized(pm, if open { "chevron-down" } else { "chevron-right" }, r.x + r.w - 13.0, cy, 12.0, muted, 1.0, scale);
    }
}

pub(super) fn draw_modules(pm: &mut Pixmap, text: &mut crate::text::TextRenderer, theme: &sankasi_ui::theme::Theme,
    data: &cc::CcData, lay: &cc::CcLayout, look: &Look, scale: f32) {
    module_card(pm, &lay.connectivity, theme.dark, scale);
    // BL5604 (defect/04-bar-controlcenter): the grid is laid out by the painter itself — what is painted and what is pressed
    // follow the same rects (CcLayout.tiles). In the compact layout (a lone square tile) every tile of the set stands as a
    // wide module whose disc is centred, so no disc stands at the panel's edge.
    for (i, t) in cc::TILES.iter().enumerate() {
        let st = data.tile_state(*t);
        let press = look.press.filter(|p| p.0 == i).map_or(1.0, |(_, down, up)| crate::motion::press_scale(down, up, look.reduced));
        let r = cc::scale_rect(&lay.tiles[i], press);
        let level = match (t, st) {
            (Tile::Airplane, _) => look.airplane,
            (_, TileState::On) => 1.0,
            _ => 0.0,
        };
        let in_group = matches!(t, Tile::Wifi | Tile::Bluetooth | Tile::Airplane);
        if !in_group {
            module_card(pm, &r, theme.dark, scale);
        }
        let open = look.expanded == Some(*t);
        // BL5604: a tile the machine cannot show is not painted in the compact grid either
        if lay.grid == cc::GridMode::Compact && !data.tile_set().contains(t) {
            continue;
        }
        if matches!(t, Tile::NightLight | Tile::DarkMode) {
            draw_cc_circle_tile(pm, text, theme, &r, icon(*t, data), t.title(), level, theme.fg, scale);
            if cc::has_detail(*t) {
                let c = cc::chevron_rect(&r);
                glyphs::draw_glyph_sized(pm, if open { "chevron-down" } else { "chevron-right" }, c.x + c.w / 2.0, c.y + c.h / 2.0 + 1.0, 10.0, glass_muted_ink(theme), 1.0, scale);
            }
        } else {
            wide_row(pm, text, theme, &r, icon(*t, data), &data.tile_title(*t), &data.tile_line(*t), level,
                st != TileState::Unavailable, cc::has_detail(*t).then_some(open), scale);
        }
        if *t == Tile::Dnd && look.badge > 0.01 {
            let label = crate::cc_visuals::badge_label(data.dnd_held.max(1));
            let danger = theme.token("danger").unwrap_or([0xE5, 0x48, 0x4D]);
            let inverse = theme.token("caption_inverse").unwrap_or([255, 255, 255]);
            // its right end stays over the disc, clear of the name
            crate::count_badge::paint(pm, text, r.x + 10.0 + cc::ROW_DISC_D + 4.0, r.y + r.h / 2.0 - cc::ROW_DISC_D / 2.0 + 4.0, &label,
                danger, crate::cc_visuals::mix(danger, inverse, look.badge), look.badge, scale);
        }
        if look.selected == Some(i) {
            // inside the rect, so a ring never reaches a neighbour or the panel's edge.
            // BL5604 (loop #66): a 1 px ring at 0.6 — the keyboard focus no longer dominates the tile it marks
            // (the Ethernet outline did); the tile's glass and text are untouched.
            let k = if in_group { Row2 { x: r.x + 4.0, y: r.y + 1.0, w: r.w - 8.0, h: r.h - 2.0 } } else { r };
            let radius = if in_group { 10.0 } else { cc::RADIUS };
            ring_rounded_rect(pm, k.x, k.y, k.w, k.h, radius, 1.0, theme.fg, 0.60, scale);
        }
    }
}

/// The output device's module, beside Displays; a press opens the Sound popover, where the devices are chosen.
pub(super) fn draw_output(pm: &mut Pixmap, text: &mut crate::text::TextRenderer, theme: &sankasi_ui::theme::Theme,
    data: &cc::CcData, r: &Row2, focused: bool, scale: f32) {
    module_card(pm, r, theme.dark, scale);
    // BL5604 (loop #66): the audio stack's profile suffixes are dropped, so "Built-in Audio" fits the module's line.
    let line = cc::device_line(&data.output_name);
    let line = if data.has_output { line.as_str() } else { "No device" };
    wide_row(pm, text, theme, r, "speaker", "Output", line, 0.0, data.has_output, Some(false), scale);
    if focused {
        // BL5604 (loop #66: "the Ethernet focus outline dominates"): the keyboard focus is a 1 px ring at 0.6
        // instead of a heavy 2 px opaque outline; the card's glass and its text are left untouched.
        ring_rounded_rect(pm, r.x, r.y, r.w, r.h, cc::RADIUS, 1.0, theme.fg, 0.60, scale);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sankasi_ui::theme::Theme;

    /// Room left round the panel, so ink that leaves it is seen and not cut off by the picture's edge.
    const M: f32 = 60.0;

    fn shifted(lay: &cc::CcLayout) -> cc::CcLayout {
        let mut l = lay.clone();
        let mv = |r: &mut Row2| { r.x += M; r.y += M; };
        l.tiles.iter_mut().for_each(mv);
        for r in [&mut l.connectivity, &mut l.output, &mut l.brightness, &mut l.volume, &mut l.session] { mv(r); }
        for r in [l.battery.as_mut(), l.detail.as_mut(), l.media.as_mut()].into_iter().flatten() { mv(r); }
        l
    }

    /// The modules and the sections as the live popup draws them, on an empty picture `M` px larger than the panel all round.
    fn render(theme: &Theme, data: &cc::CcData, lay: &cc::CcLayout, look: &Look, scale: f32) -> Pixmap {
        let mut pm = Pixmap::new(((cc::WIDTH + 2.0 * M) * scale).ceil() as u32, ((lay.height + 2.0 * M) * scale).ceil() as u32).unwrap();
        let mut text = crate::text::TextRenderer::new(13.0);
        let l = shifted(lay);
        draw_modules(&mut pm, &mut text, theme, data, &l, look, scale);
        cc_sections::draw_quick_sections(&mut pm, &mut text, theme, data, &l, look.selected, scale);
        pm
    }

    fn datas() -> Vec<cc::CcData> {
        let laptop = cc::CcData {
            wifi_adapter: true, wifi_on: true, wifi_network: "A very long network name of 32 b".into(), bt_available: true, bt_on: true,
            dnd: true, dnd_held: 120, night: true, dark_mode: true, brightness: Some(100), volume: 100, has_output: true,
            battery: Some(100), output_name: "Ryzen HD Audio Controller Analog Stereo".into(), ..Default::default()
        };
        // a desktop as the test machine: a cable, no Bluetooth, no backlight, no battery
        let desktop = cc::CcData { wired: true, output_name: "No output device".into(), ..Default::default() };
        // the same machine with night light running from its config: its tile is back
        let desktop_night = cc::CcData { cc_night_active: true, night: true, ..desktop.clone() };
        assert_eq!(desktop_night.tile_set(), vec![Tile::Dnd, Tile::NightLight, Tile::DarkMode, Tile::Display]);
        vec![laptop.clone(), desktop, cc::CcData { airplane: true, battery: None, volume: 0, ..laptop }]
    }

    /// BL5604: the tile set — a machine without a backlight (a desktop) has no Night Light tile; with a single square tile
    /// left the grid is compact, every tile of the set stands as one wide module, and no cell of the full grid is left empty.
    #[test]
    fn bl5604_a_lone_square_tile_lays_the_grid_out_compactly() {
        use cc::{Tile, TILES};
        let laptop = cc::CcData { brightness: Some(80), ..Default::default() };
        // the test machine as in loop 59's capture: no backlight, so only Dark Mode is switchable
        let desktop = cc::CcData { brightness: None, ..Default::default() };
        // a machine with a backlight keeps Night Light, so the grid is the full one
        assert_eq!(laptop.tile_set(), vec![Tile::Dnd, Tile::NightLight, Tile::DarkMode, Tile::Display]);
        assert_eq!(desktop.tile_set(), vec![Tile::Dnd, Tile::DarkMode, Tile::Display]);
        for data in datas() {
            let set = data.tile_set();
            let lay = cc::layout_hw_tiles(false, 0, data.battery.is_some(), &set);
            // the grid is compact when a single square tile is left (Focus, that tile and Displays)
            let compact = lay.grid == cc::GridMode::Compact;
            assert_eq!(compact, set.len() < 4, "{data:?}: set {set:?}");
            if !compact {
                assert_eq!(data.tile_set(), vec![Tile::Dnd, Tile::NightLight, Tile::DarkMode, Tile::Display], "{data:?} keeps the full grid");
                continue;
            }
            assert_eq!(lay.tiles.len(), TILES.len(), "the tile indices stay");
            assert!(set.contains(&Tile::Dnd) && set.contains(&Tile::Display) && set.len() == 3, "the compact set is Focus, the lone square tile and Displays: {set:?}");
            // one full-width CELL-tall module per row under the connectivity module, the same GAP between them, and the
            // output module on its own row under them; the disc stands in the module's left, clear of the panel's edge
            let theme = Theme::dark();
            let pm = render(&theme, &data, &lay, &Look::default(), 2.0);
            let mut prev_bottom = lay.connectivity.y + lay.connectivity.h;
            for t in set.iter() {
                let i = TILES.iter().position(|u| u == t).unwrap();
                let r = lay.tiles[i];
                assert_eq!((r.x, r.w, r.h), (cc::PAD, cc::WIDTH - 2.0 * cc::PAD, cc::CELL), "{t:?} is a full-width cell row: {r:?}");
                assert!((r.y - prev_bottom - cc::GAP).abs() < 1e-3, "{t:?} leaves a gap of {} over a {} gutter", r.y - prev_bottom, cc::GAP);
                let cy = M + r.y + r.h / 2.0;
                // the module's disc: its centre carries more ink than the module's own glass further right, and the
                // module's left edge stays clear (nothing stands at the panel's edge)
                let at = |x: f32| { let p = pm.pixel((x * 2.0) as u32, (cy * 2.0) as u32).unwrap(); (p.red(), p.green(), p.blue(), p.alpha()) };
                let disc = at(M + r.x + 10.0 + cc::ROW_DISC_D / 2.0);
                let glass = at(M + r.x + r.w - 30.0);
                assert!(disc.3 > glass.3.saturating_add(4) || disc.0 > glass.0 + 6, "{t:?}: nothing is drawn at its disc: {disc:?} over {glass:?}");
                assert_eq!(pm.pixel(((M + r.x - 2.0) * 2.0) as u32, (cy * 2.0) as u32).unwrap().alpha(), 0, "{t:?}: ink at the module's left edge");
                prev_bottom = r.y + r.h;
            }
            let out = lay.output;
            assert_eq!((out.x, out.w, out.h), (cc::PAD, cc::WIDTH - 2.0 * cc::PAD, cc::CELL));
            assert!((out.y - prev_bottom - cc::GAP).abs() < 1e-3);
            assert!(lay.detail.is_none(), "with no tile expanded the compact grid has no detail box");
            assert!((lay.brightness.y - (out.y + cc::CELL) - cc::GAP).abs() < 1e-3, "brightness follows the output module at a gutter");
        }
    }

    /// BL9936: no ink of any module falls outside the panel, nor in its padding, for every state, theme and scale; on the code
    /// before it the discs of Night Light, Airplane Mode and Display were centred on their tile's LEFT edge, 10 px out of the panel.
    #[test]
    fn bl9936_no_tile_ink_falls_outside_the_panel() {
        for theme in [Theme::dark(), Theme::light()] {
            for data in datas() {
                for scale in [1.0_f32, 1.25, 2.0] {
                    let lay = cc::layout_hw(false, 0, data.battery.is_some());
                    let focused = (0..cc::FOCUS_PREV).map(Some).filter(|_| scale == 1.0);
                    for selected in focused.chain([None]) {
                        let look = Look { airplane: if data.airplane { 1.0 } else { 0.0 }, badge: 1.0, selected, ..Default::default() };
                        let pm = render(&theme, &data, &lay, &look, scale);
                        // the padded frame; a slider's focus ring stands 2 px outside its card
                        let (x0, y0) = ((M + cc::PAD - 3.0) * scale, (M + cc::PAD - 3.0) * scale);
                        let (x1, y1) = ((M + cc::WIDTH - cc::PAD + 3.0) * scale, (M + lay.height - cc::PAD + 3.0) * scale);
                        for y in 0..pm.height() {
                            for x in 0..pm.width() {
                                let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
                                if fx < x0 || fx > x1 || fy < y0 || fy > y1 {
                                    assert_eq!(pm.pixel(x, y).unwrap().alpha(), 0, "ink at {:.1},{:.1} (panel px) outside the modules' frame, scale {scale} focus {selected:?}",
                                        fx / scale - M, fy / scale - M);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    /// BL9936: each square tile's disc is in the middle of its own cell, and a lit tile's white does not reach the gutters.
    #[test]
    fn bl9936_the_square_tiles_discs_are_centred_in_their_cells() {
        let theme = Theme::dark();
        let data = cc::CcData { night: true, dark_mode: true, ..Default::default() };
        let lay = cc::layout_hw(false, 0, false);
        let pm = render(&theme, &data, &lay, &Look::default(), 2.0);
        let white = |x: f32, y: f32| { let p = pm.pixel((x * 2.0) as u32, (y * 2.0) as u32).unwrap(); p.red() > 250 && p.alpha() == 255 };
        for i in [3usize, 5] {
            let r = lay.tiles[i];
            let y = M + r.y + cc::CIRCLE_DISC_TOP + cc::CIRCLE_D / 2.0;
            let mut cols: Vec<f32> = Vec::new();
            let mut x = M + r.x;
            while x < M + r.x + r.w { if white(x, y) { cols.push(x); } x += 0.5; }
            let mid = (cols[0] + cols[cols.len() - 1]) / 2.0;
            assert!((mid - (M + r.x + r.w / 2.0)).abs() <= 1.0, "tile {i}: the disc's middle is at {} of a {} wide cell", mid - M - r.x, r.w);
            assert!(cols[cols.len() - 1] - cols[0] >= cc::CIRCLE_D - 3.0, "tile {i}: the whole disc is drawn");
        }
    }

    /// BL9936: each module keeps its ink to itself: nothing is painted in any gutter (the captions of the square tiles were wider
    /// than their cells).
    #[test]
    fn bl9936_the_gutters_between_the_modules_are_empty() {
        for theme in [Theme::dark(), Theme::light()] {
            for data in datas() {
                for scale in [1.0_f32, 2.0] {
                    let lay = cc::layout_hw(false, 0, data.battery.is_some());
                    let look = Look { airplane: if data.airplane { 1.0 } else { 0.0 }, badge: 1.0, ..Default::default() };
                    let pm = render(&theme, &data, &lay, &look, scale);
                    let mut mods = vec![lay.connectivity, lay.tiles[2], lay.tiles[3], lay.tiles[5], lay.tiles[6], lay.output, lay.brightness, lay.volume];
                    mods.extend(lay.battery);
                    for y in 0..pm.height() {
                        for x in 0..pm.width() {
                            let (px, py) = ((x as f32 + 0.5) / scale - M, (y as f32 + 0.5) / scale - M);
                            if !mods.iter().any(|m| px > m.x - 0.6 && px < m.x + m.w + 0.6 && py > m.y - 0.6 && py < m.y + m.h + 0.6) {
                                assert_eq!(pm.pixel(x, y).unwrap().alpha(), 0, "ink in a gutter at {px:.1},{py:.1}, scale {scale}");
                            }
                        }
                    }
                }
            }
        }
    }

    /// BL9936: the modules stand on four equal columns with the same gutter everywhere.
    #[test]
    fn bl9936_the_modules_stand_on_a_four_column_grid_with_equal_gutters() {
        assert_eq!(cc::CELL * 4.0 + cc::GAP * 3.0 + cc::PAD * 2.0, cc::WIDTH);
        for battery in [true, false] {
            let l = cc::layout_hw(true, 0, battery);
            let mut mods = vec![l.connectivity, l.tiles[2], l.tiles[3], l.tiles[5], l.tiles[6], l.output, l.brightness, l.volume];
            mods.extend(l.battery);
            mods.extend(l.media);
            mods.push(l.session);
            let pitch = cc::CELL + cc::GAP;
            for (i, a) in mods.iter().enumerate() {
                let col = (a.x - cc::PAD) / pitch;
                assert!((col - col.round()).abs() < 1e-3, "module {i} starts on a column ({col})");
                let span = (a.w + cc::GAP) / pitch;
                assert!((span - span.round()).abs() < 1e-3 && col + span <= 4.001, "module {i} spans whole columns ({span})");
                // the nearest module below and to the right is one gutter away
                let below = mods.iter().filter(|b| b.y >= a.y + a.h && b.x < a.x + a.w && a.x < b.x + b.w).map(|b| b.y - a.y - a.h).fold(f32::MAX, f32::min);
                assert!(below == f32::MAX || (below - cc::GAP).abs() < 1e-3, "module {i}: {below} px to the module under it");
                let right = mods.iter().filter(|b| b.x >= a.x + a.w && b.y < a.y + a.h && a.y < b.y + b.h).map(|b| b.x - a.x - a.w).fold(f32::MAX, f32::min);
                assert!(right == f32::MAX || (right - cc::GAP).abs() < 1e-3, "module {i}: {right} px to the module beside it");
            }
            for i in [0usize, 1, 4] {
                let (t, g) = (l.tiles[i], l.connectivity);
                assert!(t.x >= g.x && t.x + t.w <= g.x + g.w && t.y >= g.y && t.y + t.h <= g.y + g.h, "row {i} is inside the connectivity module");
            }
        }
    }

    /// BL9936: a machine without a battery has no Battery module, and the popup is exactly that much shorter.
    #[test]
    fn bl9936_no_battery_no_battery_module() {
        let (with, without) = (cc::layout_hw(false, 0, true), cc::layout_hw(false, 0, false));
        assert!(with.battery.is_some() && without.battery.is_none());
        assert_eq!(with.height - without.height, cc::BATTERY_H + cc::V_GAP);
        assert_eq!(without.session.y, without.volume.y + without.volume.h + cc::V_GAP, "nothing stands where it was");
        let size = |battery| crate::popover_data::popup_size(crate::popup::PopupKind::ControlCentre, false, &crate::popover_data::PopupContent { battery, ..Default::default() }).1 as f32;
        assert_eq!((size(true), size(false)), (with.height, without.height), "the surface is as tall as the layout");
    }

    /// BL9936: every press lands on what is drawn there: a tile's middle toggles, its chevron opens the list.
    #[test]
    fn bl9936_a_chevron_never_covers_its_tiles_middle() {
        let l = cc::layout(false);
        for (i, r) in l.tiles.iter().enumerate() {
            let c = cc::chevron_rect(r);
            assert!(!c.contains(r.x + r.w / 2.0, r.y + r.h / 2.0), "tile {i}");
            assert!(c.x >= r.x && c.x + c.w <= r.x + r.w && c.y >= r.y && c.y + c.h <= r.y + r.h, "tile {i}: the chevron is inside its tile");
        }
    }

    /// BL5604 (loop #130: "Do Not Disturb and Dark Mode share moon imagery without sufficiently
    /// distinct state treatment"): the two tiles now differ in imagery - DND wears the muted bell the
    /// notification switcher has always used, Dark Mode keeps the moon - and the bell is a real glyph
    /// that paints, not a name the glyph set silently drops.
    #[test]
    fn bl5604_loop130_dnd_wears_the_muted_bell_and_dark_mode_keeps_the_moon() {
        let data = cc::CcData::default();
        assert_eq!(icon(Tile::Dnd, &data), "bell-off");
        assert_eq!(icon(Tile::DarkMode, &data), "moon");
        assert_ne!(icon(Tile::Dnd, &data), icon(Tile::DarkMode, &data), "the two tiles keep distinct imagery");
        // draw_glyph_sized returns false for a name the icon set does not have: the DND disc would be blank
        let mut pm = Pixmap::new(64, 64).unwrap();
        assert!(crate::glyphs::draw_glyph_sized(&mut pm, "bell-off", 32.0, 32.0, 18.0, Theme::dark().fg, 1.0, 1.0),
            "bell-off is a glyph the set paints");
    }

    /// BL5604 (loop #130: "Output text truncates too early"): a line that fits is untouched; a line
    /// too long for the module ends in an ellipsis over (nearly) the full width instead of a much
    /// shorter whole-word prefix.
    #[test]
    fn bl5604_loop130_the_output_line_is_never_cut_far_earlier_than_the_module() {
        let mut text = crate::text::TextRenderer::new(13.0);
        text.metrics = cosmic_text::Metrics::new(11.0, 14.0);
        let w = 180.0;
        let short = "Built-in Audio";
        assert_eq!(fit_line(&mut text, short, w), short, "a line that fits is untouched");
        let long = "Ryzen HD Audio Controller Analog Stereo Surround Output";
        assert!(text.measure_width(long) > w, "the fixture is too long for the module");
        let fitted = fit_line(&mut text, long, w);
        assert!(fitted.ends_with('\u{2026}'), "a line too long ends in an ellipsis: {fitted}");
        let used = text.measure_width(&fitted);
        assert!(used >= 0.85 * w, "the fitted line uses {used:.0} of the module's {w:.0} px - truncated too early");
    }

    /// The panel as a picture, to look at: `BL9936_OUT=<dir> cargo test bl9936_preview -- --ignored`.
    #[test]
    #[ignore]
    fn bl9936_preview() {
        let Some(dir) = std::env::var_os("BL9936_OUT") else { return };
        for (name, theme) in [("dark", Theme::dark()), ("light", Theme::light())] {
            for (i, data) in datas().into_iter().enumerate() {
                let lay = cc::layout_hw(false, 0, data.battery.is_some());
                let s = 2.0;
                let mut pm = Pixmap::new((cc::WIDTH * s) as u32, (lay.height * s) as u32).unwrap();
                pm.fill(tiny_skia::Color::from_rgba8(40, 70, 150, 255));
                let mut body = Pixmap::new(pm.width(), pm.height()).unwrap();
                draw_popup_chrome_for(&mut body, &theme, cc::RADIUS, s, "control_centre");
                pm.draw_pixmap(0, 0, body.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);
                let mut text = crate::text::TextRenderer::new(13.0);
                let look = Look { airplane: if data.airplane { 1.0 } else { 0.0 }, badge: 1.0, ..Default::default() };
                draw_modules(&mut pm, &mut text, &theme, &data, &lay, &look, s);
                cc_sections::draw_quick_sections(&mut pm, &mut text, &theme, &data, &lay, None, s);
                pm.save_png(std::path::Path::new(&dir).join(format!("cc-{name}-{i}.png"))).unwrap();
            }
        }
    }
}
