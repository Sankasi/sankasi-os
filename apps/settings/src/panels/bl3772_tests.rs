//! BL3772: Settings pane-row leading icons drawn through the shared icon_tile
//! primitive (24 px slot, radius 6, category hue per colourful-everywhere.md §4).
//! Render tests at 900x508 scale 2, both themes, for every pane whose rows carry
//! a leading icon (Bluetooth device tiles, Sound port tiles): the tile's top and
//! bottom bands match theme.icon_hue stops, a white glyph sits inside the tile,
//! and the gradient has no hard step at mid-height (the old BL4090 two-half
//! aa_round_rect_a hack stepped the whole stop delta at the middle). The Network,
//! Display and Power pane rows carry no leading icons to migrate (checked 7 Dec).
use super::*;
use sankasi_toolkit::render::u32_to_rgb;
use sankasi_ui::theme::luminance_y;

const SCALE: u32 = 2;
const TILE: i32 = 24;

fn near(a: [u8; 3], b: [u8; 3], t: i32) -> bool {
    (0..3).all(|c| (a[c] as i32 - b[c] as i32).abs() <= t)
}

/// Find the top physical row of a 24 px tile in the strip tile_x..tile_x+24 (logical),
/// scanning from `from_row`, via the colour at the tile's 3/4 column (clear of the
/// centred glyph and the 6 px corners) matching one of `hue`'s gradient stops.
fn find_tile(buf: &Renderer, tile_x: i32, bg: [u8; 3], hue: &str, theme: &Theme, from_row: i32) -> i32 {
    let (top, bottom) = theme.icon_hue(hue).unwrap_or_else(|| panic!("hue {hue} exists"));
    let (bw, bh) = buf.size_px();
    let col = tile_x * SCALE as i32 + 36;
    let mut y = from_row.max(0);
    while y < bh as i32 {
        let c = u32_to_rgb(buf.pixels()[y as usize * bw as usize + col as usize]);
        if !near(c, bg, 10) && (near(c, top, 14) || near(c, bottom, 14)) {
            return y;
        }
        y += 1;
    }
    panic!("BL3772: no {hue} icon_tile found in the strip at logical x {tile_x}: the row icon did not draw");
}

/// The acceptance checks on one rendered tile: the top band is the hue's top stop,
/// the bottom band its bottom stop, the brightest pixel in the tile is a white
/// glyph, and there is no hard step at mid-height.
fn assert_icon_tile(buf: &Renderer, tile_x: i32, top_px: i32, hue: &str, theme: &Theme) {
    let (top, bottom) = theme.icon_hue(hue).unwrap();
    let (bw, _) = buf.size_px();
    let col = tile_x * SCALE as i32 + 36;
    let size = TILE * SCALE as i32;
    let px = |y: i32| -> [u8; 3] {
        u32_to_rgb(buf.pixels()[y as usize * bw as usize + col as usize])
    };
    let got_top = px(top_px + 1);
    let got_bottom = px(top_px + size - 2);
    assert!(near(got_top, top, 6), "{hue}: the top band is {got_top:?}, the stop is {top:?}");
    assert!(near(got_bottom, bottom, 6), "{hue}: the bottom band is {got_bottom:?}, the stop is {bottom:?}");
    // No hard step at mid-height: the rows just above and just below the middle
    // differ by at most 1/8 of the full gradient step (the old two-half tile
    // stepped the whole stop delta at once).
    let mid = top_px + size / 2;
    let above = px(mid - 2);
    let below = px(mid + 1);
    let step: i32 = (0..3).map(|c| (bottom[c] as i32 - top[c] as i32).abs()).sum();
    let jump: i32 = (0..3).map(|c| (below[c] as i32 - above[c] as i32).abs()).sum();
    assert!(jump <= step / 8 + 2, "{hue}: a hard step at mid-height: jump {jump} of step {step}");
    // The glyph is white: the brightest pixel in the tile is near-white.
    let mut best_y = 0.0f64;
    for yy in top_px..top_px + size {
        for xx in tile_x * SCALE as i32..tile_x * SCALE as i32 + size {
            let c = u32_to_rgb(buf.pixels()[yy as usize * bw as usize + xx as usize]);
            best_y = best_y.max(luminance_y(c) as f64);
        }
    }
    assert!(best_y >= 0.85, "{hue}: no white glyph in the tile (best luminance {best_y:.3})");
}

/// BL3772: the Bluetooth device rows' leading icons are 24 px icon_tile tiles
/// (teal for the headphone row), band stops, white glyph, no mid step, both themes.
#[test]
fn bl3772_bluetooth_device_row_tiles_are_icon_tiles_both_themes() {
    use crate::bluetooth::{install_fake, remove_fake, FakeBlueZ};
    install_fake(FakeBlueZ::new());
    for theme in [Theme::dark(), Theme::light()] {
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new_scaled(900, 508, SCALE);
        let bg = theme.token("bg").unwrap_or(theme.bg);
        buf.clear(bg);
        hits::clear();
        draw_bluetooth(&mut buf, &theme, &mut font, 272, 48, 640);
        // First device row (Sony WH-1000XM5, Headphones) carries a teal tile.
        let top_px = find_tile(&buf, 272 + 12, bg, "teal", &theme, 0);
        assert_icon_tile(&buf, 272 + 12, top_px, "teal", &theme);
    }
    remove_fake();
}

fn sound_state() -> crate::sound::SoundState {
    crate::sound::SoundState {
        volume_percent: 55,
        muted: false,
        default_output: Some("spk".into()),
        default_input: Some("mic".into()),
        outputs: vec![
            crate::sound::SoundDevice { id: "spk".into(), name: "Built-in Speakers".into(), is_default: true, direction: crate::sound::SoundDirection::Output, latency_ms: 0, sample_rate: 0, port_type: crate::sound::PortType::Speaker },
            crate::sound::SoundDevice { id: "hdmi".into(), name: "HDMI Audio".into(), is_default: false, direction: crate::sound::SoundDirection::Output, latency_ms: 0, sample_rate: 0, port_type: crate::sound::PortType::Hdmi },
        ],
        inputs: vec![crate::sound::SoundDevice { id: "mic".into(), name: "Built-in Microphone".into(), is_default: true, direction: crate::sound::SoundDirection::Input, latency_ms: 0, sample_rate: 0, port_type: crate::sound::PortType::Unknown }],
        input_level: 0,
        app_volumes: vec![],
    discovering: false,
    }
}

/// BL3772: the Sound device rows' leading port icons are 24 px icon_tile tiles
/// (teal for the speaker port, slate for the HDMI port), both themes.
#[test]
fn bl3772_sound_device_row_tiles_are_icon_tiles_both_themes() {
    let state = sound_state();
    for theme in [Theme::dark(), Theme::light()] {
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new_scaled(900, 508, SCALE);
        let bg = theme.token("bg").unwrap_or(theme.bg);
        buf.clear(bg);
        hits::clear();
        draw_sound_state(&mut buf, &theme, &mut font, 272, 60, 640, &state);
        // First output device (Speaker port) carries a teal tile at the icon column.
        let icon_x = 272 + SOUND_COL_PAD;
        let teal_top = find_tile(&buf, icon_x, bg, "teal", &theme, 0);
        assert_icon_tile(&buf, icon_x, teal_top, "teal", &theme);
        // Second output device (HDMI port) carries a slate tile below it.
        let slate_top = find_tile(&buf, icon_x, bg, "slate", &theme, teal_top + TILE * SCALE as i32);
        assert_icon_tile(&buf, icon_x, slate_top, "slate", &theme);
    }
}
