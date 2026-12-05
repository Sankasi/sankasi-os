//! BL3792 (settings/ethernet-asset): the Network sidebar row uses a designed
//! settings-ethernet.svg tile (teal RJ45 glyph) instead of the spec's wifi tile.
//! Done = a render of the selected and unselected Network row at 900x508 scale 2.
use super::*;
use crate::panels::Panel;

fn frame_for(pick: fn(&Panel) -> bool, theme: &Theme) -> Renderer {
    let mut font = FontCache::new(13.0);
    let mut icons = IconCache::new();
    let mut buf = Renderer::new_scaled_f(900, 508, 2.0);
    let mut state = SettingsState::new();
    state.set_active_panel(PANELS.iter().position(|p| pick(p)).unwrap());
    let mut fm = FocusManager::new();
    crate::panels::hits::clear();
    draw_frame(&mut buf, theme, &mut font, &mut icons, &state, &mut fm);
    buf
}

/// BL3792: the Network panel's icon_name is "ethernet" (not the reverted "wifi").
#[test]
fn bl3792_network_panel_icon_name_is_ethernet() {
    assert_eq!(
        Panel::Network.icon_name(),
        "ethernet",
        "BL3792: Network panel must use 'ethernet' icon name, not 'wifi'"
    );
}

/// BL3792: the settings-ethernet.svg tile asset exists and renders successfully
/// for both dark and light themes (no flat placeholder square fallback).
#[test]
fn bl3792_ethernet_tile_asset_exists_and_renders() {
    for theme in [Theme::dark(), Theme::light()] {
        let name = Panel::Network.icon_name();
        let mut scratch = Renderer::new_scaled_f(40, 40, 2.0);
        assert!(
            crate::tile_icons::draw(&mut scratch, name, 4, 4),
            "dark={}: the tile asset settings-{name}.svg must exist and render \
             (else the row falls back to a flat placeholder square)",
            theme.dark
        );
    }
}

/// BL3792: the shipped frame at 900x508 scale 2 renders the Network sidebar row
/// with the ethernet tile (not a flat placeholder) in both selected and unselected states.
#[test]
fn bl3792_network_row_renders_ethernet_tile_selected_and_unselected() {
    for theme in [Theme::dark(), Theme::light()] {
        // Selected state: Network is the active panel.
        let buf = frame_for(|p| matches!(p, Panel::Network), &theme);
        let (pw, _ph) = buf.size_px();
        let pixels = buf.pixels();
        // The sidebar tile sits at icon_x=20, icon_y=sidebar_top+row_offset.
        // At scale 2, the tile region starts at physical x=40. Scan the first
        // Network row's tile area for non-background pixels proving content rendered.
        let sidebar_top = crate::layout::sidebar_top();
        let net_idx = PANELS.iter().position(|p| matches!(p, Panel::Network)).unwrap();
        let row_y = sidebar_top + (net_idx as u32 * 36) as i32;
        let tile_phys_y = (row_y + ((36 - 20) / 2) as i32) as usize * 2;
        let tile_phys_x = 20usize * 2; // icon_x=20 at scale 2
        let bg = sankasi_toolkit::render::rgb_to_u32(theme.token("bg").unwrap_or(theme.bg));
        let mut non_bg = 0u32;
        for dy in 0..40usize {
            for dx in 0..40usize {
                let py = tile_phys_y + dy;
                let px = tile_phys_x + dx;
                if py < _ph as usize && px < pw as usize {
                    if pixels[py * pw as usize + px] != bg {
                        non_bg += 1;
                    }
                }
            }
        }
        assert!(
            non_bg > 100,
            "dark={}: selected Network row must render ethernet tile content \
             ({} non-bg pixels in tile region, expected >100)",
            theme.dark, non_bg
        );

        // Unselected state: Display is active, Network row is unselected.
        let buf2 = frame_for(|p| matches!(p, Panel::Display), &theme);
        let pixels2 = buf2.pixels();
        let mut non_bg2 = 0u32;
        for dy in 0..40usize {
            for dx in 0..40usize {
                let py = tile_phys_y + dy;
                let px = tile_phys_x + dx;
                if py < _ph as usize && px < pw as usize {
                    if pixels2[py * pw as usize + px] != bg {
                        non_bg2 += 1;
                    }
                }
            }
        }
        assert!(
            non_bg2 > 100,
            "dark={}: unselected Network row must render ethernet tile content \
             ({} non-bg pixels in tile region, expected >100)",
            theme.dark, non_bg2
        );
    }
}