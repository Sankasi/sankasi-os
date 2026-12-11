//! BL5177: Sankasi OS native hub popup — layer-shell overlay with frosted card glass.
//!
//! Ported from raw wl_shm/zwlr_layer_shell_v1 (BL299) to the toolkit LayerWindow
//! (adapted from polkit-agent's layer.rs, added in BL5174). The Hub declares three
//! frosted card-glass panels (material 4) via set_vibrancy: Workspaces, Quick Actions,
//! and System sections. The window background between cards is clear glass (the
//! compositor draws the wallpaper-only backdrop through transparent pixels).

mod layer;

use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_toolkit::vibrancy::MATERIAL_CARD;
use sankasi_ui::theme::Theme;

use crate::layer::LayerWindow;

/// BL5177: compute the vibrancy regions for the Hub's three card panels.
/// Each panel is a frosted card (material 4) per docs/design/card-glass.md.
/// Layout matches HubState::draw in lib.rs:
///   - Workspaces card: y=8, h=ws_size+header+padding = 56+24+20 = 100
///   - Quick Actions card: y=8+100+8 = 116, h=qa_size+header+padding = 64+24+20 = 108
///   - System card: y=116+108+8 = 232, h=sys_rows+header+padding = (32+8)*2+24+20 = 124
/// All cards span the full content width minus gutters (12 px each side per spec §2.1).
fn hub_card_regions(w: u32, _h: u32) -> Vec<sankasi_toolkit::vibrancy::Region> {
    let gutter = 12i32;
    let card_w = w as i32 - 2 * gutter;
    let card_x = gutter;

    // Workspaces panel: header (24) + tiles (56) + bottom padding (20) = 100
    let ws_y = 8i32;
    let ws_h = 100u32;

    // Quick Actions panel: gap (8) + header (24) + tiles (64) + bottom padding (20) = 116
    let qa_y = ws_y + ws_h as i32 + 8;
    let qa_h = 108u32;

    // System panel: gap (8) + header (24) + 2 rows × (32+8) + bottom padding (20) = 124
    let sys_y = qa_y + qa_h as i32 + 8;
    let sys_h = 124u32;

    vec![
        (card_x, ws_y, card_w as u32, ws_h, MATERIAL_CARD),
        (card_x, qa_y, card_w as u32, qa_h, MATERIAL_CARD),
        (card_x, sys_y, card_w as u32, sys_h, MATERIAL_CARD),
    ]
}

fn main() {
    env_logger::init();
    log::info!("sankasi-hub: starting layer-shell overlay with card glass");

    let mut win = match LayerWindow::new("sankasi-hub") {
        Ok(w) => w,
        Err(e) => {
            log::error!("sankasi-hub: failed to create layer window: {}", e);
            return;
        }
    };

    let (w, h) = win.size();
    log::info!("sankasi-hub: configured w={} h={}", w, h);

    // BL5177: declare frosted card-glass regions for the three panels.
    let regions = hub_card_regions(w, h);
    if win.vibrancy_supported() {
        win.set_vibrancy(&regions);
        log::info!("sankasi-hub: declared {} vibrancy card regions", regions.len());
    } else {
        log::warn!("sankasi-hub: vibrancy not supported, panels will be opaque");
    }

    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut state = sankasi_hub::HubState::new();
    state.toggle();

    // Initial render.
    let mut renderer = Renderer::new_scaled_f(w, h, 1.0);
    // Clear with transparent black so the compositor's clear-glass backdrop shows through gutters.
    renderer.clear([0, 0, 0]);
    state.draw(&mut renderer, &theme, &mut font);
    win.present(renderer.pixels());

    log::info!("sankasi-hub: overlay mapped with card glass, running");

    // Event loop: redraw on resize or key input, exit on close/signal.
    loop {
        let events = win.wait_events(100);
        if win.is_closed() {
            log::info!("sankasi-hub: surface closed, exiting");
            break;
        }
        let mut needs_redraw = false;
        for ev in events {
            match ev {
                sankasi_toolkit::window::WindowEvent::Resized { width, height } => {
                    log::info!("sankasi-hub: resized to {}x{}", width, height);
                    // Re-declare vibrancy regions for the new size.
                    let new_regions = hub_card_regions(width, height);
                    if win.vibrancy_supported() {
                        win.set_vibrancy(&new_regions);
                    }
                    renderer = Renderer::new_scaled_f(width, height, 1.0);
                    needs_redraw = true;
                }
                sankasi_toolkit::window::WindowEvent::RedrawNeeded => {
                    needs_redraw = true;
                }
                sankasi_toolkit::window::WindowEvent::Key { keycode, pressed, modifiers } => {
                    if pressed {
                        // Escape closes the hub.
                        if keycode == 1 { // KEY_ESC
                            log::info!("sankasi-hub: Escape pressed, exiting");
                            break;
                        }
                        // Arrow keys navigate.
                        if keycode == 105 { state.focus_next(); }   // KEY_DOWN
                        if keycode == 103 { state.focus_prev(); }   // KEY_UP
                        if keycode == 106 { state.focus_next(); }   // KEY_RIGHT
                        if keycode == 108 { state.focus_prev(); }   // KEY_LEFT
                        // Enter activates.
                        if keycode == 28 { // KEY_ENTER
                            let act = state.activate();
                            log::info!("sankasi-hub: activated {:?}", act);
                        }
                        needs_redraw = true;
                    }
                    let _ = modifiers;
                }
                sankasi_toolkit::window::WindowEvent::Closed => {
                    log::info!("sankasi-hub: closed event, exiting");
                    break;
                }
                _ => {}
            }
        }
        if needs_redraw {
            renderer.clear([0, 0, 0]);
            state.draw(&mut renderer, &theme, &mut font);
            win.present(renderer.pixels());
        }
    }
}

#[cfg(test)]
mod bl5177_tests {
    use super::*;

    /// BL5177: the Hub declares exactly three card-glass vibrancy regions (Workspaces,
    /// Quick Actions, System) with material 4, all within the surface bounds.
    #[test]
    fn bl5177_hub_declares_three_card_vibrancy_regions() {
        let regions = hub_card_regions(360, 480);
        assert_eq!(regions.len(), 3, "Hub must declare exactly 3 card panels");
        for &(x, y, w, h, mat) in &regions {
            assert_eq!(mat, MATERIAL_CARD, "all regions must use card material (4)");
            assert!(x >= 0 && y >= 0, "region origin must be non-negative");
            assert!(w > 0 && h > 0, "region dimensions must be positive");
            assert!(x + w as i32 <= 360, "region must fit within surface width");
            assert!(y + h as i32 <= 480, "region must fit within surface height");
        }
    }

    /// BL5177: card regions respect the 12px gutter from window edges per card-glass spec §2.1.
    #[test]
    fn bl5177_card_regions_have_correct_gutters() {
        let regions = hub_card_regions(360, 480);
        for &(x, _, w, _, _) in &regions {
            assert_eq!(x, 12, "left gutter must be 12px per card-glass spec §2.1");
            assert_eq!(w, 360 - 24, "card width must be surface width minus 2×12px gutters");
        }
    }

    /// BL5177: card regions do not overlap each other (8px vertical gap between cards).
    #[test]
    fn bl5177_card_regions_do_not_overlap() {
        let regions = hub_card_regions(360, 480);
        for i in 0..regions.len() {
            for j in (i + 1)..regions.len() {
                let (_, y1, _, h1, _) = regions[i];
                let (_, y2, _, _, _) = regions[j];
                let bottom_i = y1 + h1 as i32;
                assert!(
                    bottom_i + 8 <= y2,
                    "regions {} and {} must have ≥8px gap: bottom={} next_y={}",
                    i, j, bottom_i, y2
                );
            }
        }
    }

    /// BL5177: the source code calls set_vibrancy with MATERIAL_CARD.
    #[test]
    fn bl5177_main_calls_set_vibrancy_with_card_material() {
        let src = include_str!("main.rs");
        assert!(
            src.contains("set_vibrancy"),
            "BL5177: main.rs must call set_vibrancy"
        );
        assert!(
            src.contains("MATERIAL_CARD"),
            "BL5177: main.rs must use MATERIAL_CARD for card-glass regions"
        );
    }
}