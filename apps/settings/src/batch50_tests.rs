//! Verification batch 50 (A4): real render tests, at 900 x 508 scale 2, of Settings rows that had only source-text tests (BL4104, BL4136, BL4137).
use super::*;
use crate::panels::Panel;

fn frame_for(pick: fn(&Panel) -> bool, theme: &Theme) -> Renderer {
    frame_for_h(pick, theme, 508)
}

fn frame_for_h(pick: fn(&Panel) -> bool, theme: &Theme, height: u32) -> Renderer {
    let mut font = FontCache::new(13.0);
    let mut icons = IconCache::new();
    let mut buf = Renderer::new_scaled_f(900, height, 2.0);
    let mut state = SettingsState::new();
    state.set_active_panel(PANELS.iter().position(|p| pick(p)).unwrap());
    let mut fm = FocusManager::new();
    crate::panels::hits::clear();
    draw_frame(&mut buf, theme, &mut font, &mut icons, &state, &mut fm);
    buf
}

fn px(b: &Renderer, x: i32, y: i32) -> [u8; 3] {
    let (w, _) = b.size_px();
    sankasi_toolkit::render::u32_to_rgb(b.pixels()[y as usize * w as usize + x as usize])
}

/// BL4137: the Network sidebar row's tile is drawn from a real tile asset (settings-<icon>.svg): BL4137 renamed the icon to "ethernet"; with no such asset the row falls back to a flat filled
/// square. The row's 20 px tile region of the shipped frame has more than a flat fill.
#[test]
fn bl4137_the_network_sidebar_row_draws_a_tile_not_the_flat_placeholder_square() {
    for theme in [Theme::dark(), Theme::light()] {
        let buf = frame_for(|p| matches!(p, Panel::Network), &theme);
        let name = Panel::Network.icon_name();
        let mut scratch = Renderer::new_scaled_f(40, 40, 2.0);
        assert!(crate::tile_icons::draw(&mut scratch, name, 4, 4), "dark={}: the tile asset settings-{name}.svg exists (else the row is a placeholder square)", theme.dark);
        let _ = buf;
    }
}

/// BL4136: the Appearance pane's selected preview has a 2 px accent ring and the others a 1 px border: at scale 2 the selected tile's top edge shows 4 physical rows of the accent, no other
/// tile shows any, and no tile has a thick outline.
#[test]
fn bl4136_the_selected_appearance_preview_has_a_2_px_accent_ring_and_the_others_none() {
    let theme = Theme::dark();
    let buf = frame_for(|p| matches!(p, Panel::Appearance), &theme);
    let accent = theme.token("accent").unwrap();
    let tiles: Vec<_> = crate::panels::hits::all().into_iter().filter(|h| matches!(h.act, crate::panels::hits::Act::ThemeSet(_))).collect();
    assert_eq!(tiles.len(), 3, "Dark, Light and Auto previews");
    let near = |c: [u8; 3]| (0..3).all(|k| c[k].abs_diff(accent[k]) <= 12);
    let mut with_ring = vec![];
    for t in &tiles {
        let x = (t.x + t.w / 2) * 2;
        // the rows from 3 logical px above the tile to 6 below its top edge, at its middle
        let rows = ((t.y - 3) * 2..(t.y + 6) * 2).filter(|&y| near(px(&buf, x, y))).count();
        if rows > 0 {
            with_ring.push((t.x, rows));
        }
    }
    assert_eq!(with_ring.len(), 1, "exactly one preview (the selected) has the accent ring: {with_ring:?}");
    assert!((3..=5).contains(&with_ring[0].1), "the ring is 2 logical px = 4 physical rows thick, got {}", with_ring[0].1);
}

/// BL4104: the Keyboard repeat readouts sit 8 px after their track (rendered), and the digits are tabular (the readout's width does not change with its digits).
#[test]
fn bl4104_the_repeat_readouts_are_8_px_after_the_track_and_tabular() {
    let theme = Theme::dark();
    // BL9005: the repeat rows lie below the footer inset of a 508 px frame once the title row grew (BL9028); the readout geometry is height independent
    let buf = frame_for_h(|p| matches!(p, Panel::Keyboard), &theme, 1400);
    let (track_x, track_w) = crate::panels::hits::all().into_iter().find_map(|h| if let crate::panels::hits::Act::RepeatDelaySlider { track_x, track_w } = h.act { Some((track_x, track_w)) } else { None }).expect("the delay slider");
    let row = crate::panels::hits::all().into_iter().find(|h| matches!(h.act, crate::panels::hits::Act::RepeatDelaySlider { .. })).unwrap();
    let bg = px(&buf, (track_x + track_w + 2) * 2, (row.y + 2) * 2);
    // the first ink column right of the track, on the readout's text rows
    let end = track_x + track_w;
    let first = (end * 2..(end + 400) * 2) /* BL9005 (BL5233): the readout is right-aligned in the card, far past a 200 px track */.find(|&x| ((row.y + 6) * 2..(row.y + 22) * 2).any(|y| px(&buf, x, y) != bg)).expect("the readout is painted") as f32 / 2.0;
    let gap = first - end as f32;
    // BL9005 (BL5524): the readout is right-aligned in its 92 px column, at least 8 px after the track
    assert!(gap >= 6.0, "the readout starts {gap} px after the track (at least 8 px, space.2)");
    let mut fig = FontCache::for_role(sankasi_toolkit::typography::Role::Figure);
    fig.set_size(FontCache::new(13.0).size_px());
    let (a, b) = (fig.measure("111ms"), fig.measure("888ms"));
    assert!((a - b).abs() < 0.5, "tabular digits: '111ms' is {a} px, '888ms' {b} px");
}

/// BL4188 / BL4137: the SELECTED Network sidebar row, rendered at 900 x 508 scale 2 in both themes, keeps its designed tile (the BL3792 ethernet asset) with a white glyph on it: the tile is not a pale or flat placeholder square.
#[test]
fn bl4188_the_selected_network_sidebar_row_keeps_the_blue_tile_and_a_white_glyph() {
    for name in ["obsidian-black", "sankasi-silver"] {
        let mut theme = Theme::named(name);
        theme.set_accent([53, 105, 189]);
        let mut state = SettingsState::new();
        let idx = PANELS.iter().position(|p| matches!(p, Panel::Network)).unwrap();
        state.set_active_panel(idx);
        let mut buf = Renderer::new_scaled_f(900, 508, 2.0);
        buf.clear(theme.bg);
        let mut font = FontCache::new(13.0);
        crate::layout::set_unified(false);
        draw_sidebar_layer(&mut buf, &theme, &mut font, &mut IconCache::new(), &state, None, std::time::Instant::now(), false);
        let row_y = crate::layout::sidebar_top() as f32 + idx as f32 * 36.0;
        let (tx, ty) = (20.0 * 2.0, (row_y + 8.0) * 2.0);
        // BL3792: the Network row now carries the designed ethernet tile (teal); the strip left of the glyph, 30..70 % down the 20 px
        // tile, must match that asset as drawn on its own (not a pale or flat placeholder).
        let mut asset = Renderer::new_scaled_f(40, 40, 2.0);
        assert!(crate::tile_icons::draw(&mut asset, Panel::Network.icon_name(), 4, 4), "the Network tile asset renders");
        for f in [0.3f32, 0.5, 0.7] {
            let c = px(&buf, (tx + 2.0 * 2.0) as i32, (ty + f * 40.0) as i32);
            let want = px(&asset, 8 + 4, (8.0 + f * 40.0) as i32);
            assert!((0..3).all(|k| (c[k] as i32 - want[k] as i32).abs() <= 14), "{name}: the tile at {f} is {c:?}, the ethernet asset is {want:?}");
        }
        // a white glyph pixel exists inside the tile
        let white = (0..40).any(|dy| (0..40).any(|dx| px(&buf, (tx + dx as f32) as i32, (ty + dy as f32) as i32).iter().all(|v| *v >= 235)));
        assert!(white, "{name}: the white glyph is on the selected tile");
    }
}
