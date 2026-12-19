//! BL9991 (settings/sidebar-icons-blank, P0): PC5 loop 154 caught the Sankasi Assistant row and the AirDrop & Handoff,
//! Autofill & Passwords and Backups panes' rows as plain squares. Every sidebar row is rendered here through the shipped
//! draw path and checked: the mark is a coloured tile with a glyph of its own — never a single flat colour.
use super::*;
use sankasi_toolkit::render::Renderer;

/// The sidebar geometry draw_sidebar_layer uses: tile at x = 20, rows of 36 px from sidebar_top().
fn row_tile_rect(i: usize, scale: f32) -> (i32, i32, i32, i32) {
    let k = scale;
    let row_y = crate::layout::sidebar_top() as f32 + i as f32 * crate::layout::SB_ROW_H as f32;
    let x = (20.0 * k) as i32;
    let y = (row_y + (crate::layout::SB_ROW_H as f32 - crate::tile_icons::TILE_PX as f32) / 2.0) * k;
    let side = (crate::tile_icons::TILE_PX as f32 * k) as u32;
    (x, y as i32, side as i32, side as i32)
}

/// The distinct colours in a rectangle of the frame, each with how many pixels it covers.
fn colours_in(buf: &Renderer, x: i32, y: i32, w: i32, h: i32) -> Vec<([u8; 3], usize)> {
    let (bw, _) = buf.size_px();
    let mut counts: std::collections::HashMap<[u8; 3], usize> = std::collections::HashMap::new();
    for yy in y.max(0) as u32..(y + h).max(0) as u32 {
        for xx in x.max(0) as u32..(x + w).max(0) as u32 {
            let p = buf.pixels()[(yy * bw + xx) as usize];
            *counts.entry(sankasi_toolkit::render::u32_to_rgb(p)).or_default() += 1;
        }
    }
    let mut v: Vec<_> = counts.into_iter().collect();
    v.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    v
}

/// The tile a row draws: the declaration's symbol when it has a tile file, else the row's icon name.
fn row_tile(panel: &Panel) -> String {
    let symbol = crate::host::header::of(*panel).symbol;
    if crate::tile_icons::path_of(&symbol).is_some() { symbol } else { panel.icon_name().to_string() }
}

/// The two gradient stops of the tile the loader finds for `name` (the installed one first), as RGB.
fn stops_of(name: &str) -> ([u8; 3], [u8; 3]) {
    let path = crate::tile_icons::path_of(name).unwrap_or_else(|| panic!("no tile asset settings-{name}.svg"));
    let svg = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let stops: Vec<[u8; 3]> = svg.split("stop-color=\"#").skip(1).filter_map(|rest| {
        let hex = rest.get(0..6)?;
        let v = u32::from_str_radix(hex, 16).ok()?;
        Some([(v >> 16) as u8, (v >> 8) as u8, (v & 255) as u8])
    }).collect();
    assert_eq!(stops.len(), 2, "{} is a two-stop gradient", path.display());
    (stops[0], stops[1])
}

/// The mark of every sidebar row: a tile of its own colour (not the row's flat muted foreground) carrying a glyph
/// (a second colour family, the white glyph and its antialiased edges) — at both scales, in dark and light.
#[test]
fn bl9991_every_sidebar_row_draws_a_colour_tile_with_a_glyph_not_a_flat_square() {
    layout::set_unified(false);
    for theme in [Theme::dark(), Theme::light()] {
        let mut font = FontCache::new(13.0);
        let mut icons = IconCache::new();
        let state = SettingsState::new();
        for scale in [1.0f32, 2.0] {
            let mut frame = Renderer::new_scaled_f(1040, 1400, scale);
            frame.clear(theme.bg);
            draw_sidebar_layer(&mut frame, &theme, &mut font, &mut icons, &state, None, std::time::Instant::now(), false);
            for (i, panel) in PANELS.iter().enumerate() {
                let (x, y, w, h) = row_tile_rect(i, scale);
                let ctx = format!("{} scale={} row={} ({})", if theme.dark { "dark" } else { "light" }, scale, i, panel.label());
                // the row's own flat foreground is what the placeholder square is filled with
                let flat_fg = theme.mut_;
                let colours = colours_in(&frame, x, y, w, h);
                let total: usize = colours.iter().map(|(_, n)| *n).sum();
                assert!(total > 0, "{ctx}: nothing drawn in the tile area");
                let dominant = colours[0];
                let dom = (0..3).map(|c| (dominant.0[c] as i32 - flat_fg[c] as i32).abs()).sum::<i32>();
                assert!(dom > 12,
                    "{ctx}: the tile is the row's flat foreground colour {:?} ({} of {total} px) — the placeholder square", dominant.0, dominant.1);
                // a tile is never a single flat colour: it carries a gradient (many shades) plus a glyph
                let shades = colours.iter().filter(|(_, n)| *n > 0).count();
                let glyph_px = colours.iter().filter(|(c, _)| c.iter().all(|v| *v >= 150)).map(|(_, n)| *n).sum::<usize>();
                assert!(shades >= 8 && glyph_px >= 3,
                    "{ctx}: the tile is nearly flat ({shades} shades, {glyph_px} glyph px over {total})");
                // and the tile file the row names exists, so the shipped loader never falls back
                assert!(crate::tile_icons::path_of(&row_tile(panel)).is_some(),
                    "{ctx}: no tile asset settings-{}.svg for the row", row_tile(panel));
            }
        }
    }
}

/// BL9991: the three rows PC5 loop 154 named as plain squares draw tiles of their own hues, the panes.toml symbols
/// name the same tiles, and every row's tile file exists.
#[test]
fn bl9991_assistant_autofill_backups_rows_have_their_own_tiles() {
    let rows = [
        (Panel::SankasiAssistant, "assistant"),
        // the declaration's symbol is the tile the sidebar draws; icon_name() stays the toolkit glyph name
        (Panel::AutofillPasswords, "autofill"),
        (Panel::Backups, "backup"),
    ];
    for (panel, tile) in rows {
        let h = crate::host::header::of(panel);
        assert_eq!(h.symbol, tile, "{}: the declaration's symbol is the tile the sidebar draws", panel.label());
    }
    // each of the three is a different tile from every other row's tile (the tile the loader finds, installed first)
    let own: Vec<String> = rows.iter().map(|(_, t)| stops_of(t).0.iter().map(|v| format!("{v:02X}")).collect::<String>()).collect();
    let tile_of = row_tile;
    for panel in PANELS.iter() {
        if rows.iter().any(|(p, _)| std::mem::discriminant(p) == std::mem::discriminant(panel)) {
            continue;
        }
        let other = stops_of(&tile_of(panel)).0.iter().map(|v| format!("{v:02X}")).collect::<String>();
        for (t, o) in rows.iter().zip(&own) {
            assert!(other != *o, "the {} row's tile ({other}) is the same colour as {}'s", panel.label(), t.1);
        }
    }
}

/// BL9991: every row's tile carries its glyph in white pixels — the capture-level test the row's ask names ("its icon is
/// not a single flat colour"). A tile whose glyph does not draw (a missing file falls back to the placeholder square) has
/// no white pixels at all. Checked on the shipped sidebar layer at 1040x1400 scale 1, dark and light, so every row of
/// the 39-row list is inside the frame.
#[test]
fn bl9991_every_sidebar_row_tile_carries_its_glyph() {
    layout::set_unified(false);
    let mut font = FontCache::new(13.0);
    let mut icons = IconCache::new();
    for theme in [Theme::dark(), Theme::light()] {
        let mut buf = Renderer::new_scaled_f(1040, 1400, 1.0);
        let mut state = SettingsState::new();
        draw_sidebar_layer(&mut buf, &theme, &mut font, &mut icons, &state, None, std::time::Instant::now(), false);
        for (i, panel) in PANELS.iter().enumerate() {
            let (x, y, w, h) = row_tile_rect(i, 1.0);
            let (bw, bh) = buf.size_px();
            if y < 0 || y + h > bh as i32 {
                panic!("{}: row {i} tile [{}, {}) is outside the {bh} px frame — the test frame is too short", panel.label(), y, y + h);
            }
            let mut white = 0usize;
            for yy in (y as u32)..((y + h) as u32) {
                for xx in (x as u32)..((x + w) as u32) {
                    let c = sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(yy * bw + xx) as usize]);
                    if c.iter().all(|v| *v >= 200) { white += 1; }
                }
            }
            assert!(white >= 16, "{} ({}): the tile has no white glyph ({} white px)", panel.label(), row_tile(panel), white);
        }
    }
}

/// BL9991: "AirDrop" is Apple's name; our own name is used for the pane's row.
#[test]
fn bl9991_the_continuity_row_is_not_named_airdrop() {
    for panel in PANELS.iter() {
        let label = panel.label().to_lowercase();
        assert!(!label.contains("airdrop"), "the sidebar row \"{}\" still carries Apple's name", panel.label());
    }
}



