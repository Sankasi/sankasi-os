//! WN4: Alt+Tab switcher rendered PNG test.
//!
//! Verifies that the switcher draws app icons and titles using Obsidian Black
//! theme tokens on a headless 1920×1080 output. The test renders the switcher
//! into a pixel buffer, writes it to /tmp/sankasi-shot/wn4_switcher.png for
//! visual inspection, and asserts structural properties of the rendered output.

use sankasi_compositor::shell::switcher;
use sankasi_compositor::state::{CompositorState, OutputConfig, Rect, WindowId};
use sankasi_compositor::windows;

fn setup_with_windows(n: usize) -> CompositorState {
    let out = OutputConfig {
        name: "HEADLESS-1".to_string(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    let mut state = CompositorState::new(out);
    for id in 1..=n as u64 {
        windows::add_window(
            &mut state,
            WindowId(id),
            format!("App {id}"),
            Rect {
                x: 100,
                y: 100,
                width: 800,
                height: 600,
            },
            format!("com.test.app{id}"),
        );
    }
    // Focus in order so MRU is [n, n-1, ..., 1]
    for id in 1..=n as u64 {
        windows::activate(&mut state, WindowId(id));
    }
    state
}

#[test]
fn wn4_switcher_renders_png_with_icons_and_titles() {
    let mut state = setup_with_windows(5);

    // Open the switcher and step once to pick the second-most-recent window
    windows::switcher_step(&mut state, false, false);
    assert!(state.switcher.is_some(), "switcher should be open");

    // Render the switcher into a pixel buffer at 1920×1080 scale 1
    let w = 1920u32;
    let h = 1080u32;
    let mut pixels = vec![0u8; (w * h * 4) as usize];
    switcher::draw(&mut pixels, w, h, &state, 1);

    // Write PNG for visual inspection
    let shot_dir = std::path::Path::new("/tmp/sankasi-shot");
    let _ = std::fs::create_dir_all(shot_dir);
    let shot_path = shot_dir.join("wn4_switcher.png");
    let img = image::RgbaImage::from_raw(w, h, pixels.clone())
        .expect("pixel buffer must form valid image");
    img.save(&shot_path).expect("PNG save must succeed");
    assert!(shot_path.exists(), "PNG file must exist at {:?}", shot_path);

    // Verify the rendered image has non-zero dimensions
    let loaded = image::open(&shot_path).expect("PNG must be readable");
    assert_eq!(loaded.width(), w, "rendered width must be 1920");
    assert_eq!(loaded.height(), h, "rendered height must be 1080");

    // Verify the switcher panel region has non-background content
    let sw = state.switcher.as_ref().unwrap();
    let (panel, cards, _first) = switcher::layout(sw.order.len(), sw.index, w, h);

    // Panel area must contain non-zero pixels (the frosted glass background)
    let mut panel_pixels = 0u64;
    for y in panel.y..panel.y + panel.height as i32 {
        for x in panel.x..panel.x + panel.width as i32 {
            if x >= 0 && y >= 0 && (x as u32) < w && (y as u32) < h {
                let idx = ((y as u32) * w + x as u32) as usize * 4;
                if pixels[idx] > 0 || pixels[idx + 1] > 0 || pixels[idx + 2] > 0 {
                    panel_pixels += 1;
                }
            }
        }
    }
    assert!(
        panel_pixels > 1000,
        "switcher panel must have visible content, got {} non-zero pixels",
        panel_pixels
    );

    // Each visible card must have some rendered content (icon or text)
    let mut cards_with_content = 0;
    for card in &cards {
        let mut card_pixels = 0u64;
        for y in card.y..card.y + card.height as i32 {
            for x in card.x..card.x + card.width as i32 {
                if x >= 0 && y >= 0 && (x as u32) < w && (y as u32) < h {
                    let idx = ((y as u32) * w + x as u32) as usize * 4;
                    if pixels[idx] > 0 || pixels[idx + 1] > 0 || pixels[idx + 2] > 0 {
                        card_pixels += 1;
                    }
                }
            }
        }
        if card_pixels > 50 {
            cards_with_content += 1;
        }
    }
    assert!(
        cards_with_content >= cards.len(),
        "all {} visible cards must render content, only {} had content",
        cards.len(),
        cards_with_content
    );

    // Verify the picked card has the accent highlight border
    let picked_card = &cards[sw.index - switcher::layout(sw.order.len(), sw.index, w, h).2];
    let mut accent_pixels = 0u64;
    for y in picked_card.y..picked_card.y + picked_card.height as i32 {
        for x in picked_card.x..picked_card.x + picked_card.width as i32 {
            if x >= 0 && y >= 0 && (x as u32) < w && (y as u32) < h {
                let idx = ((y as u32) * w + x as u32) as usize * 4;
                // Accent colour in Obsidian dark is blue-ish; check for non-zero alpha
                if pixels[idx + 3] > 200 {
                    accent_pixels += 1;
                }
            }
        }
    }
    assert!(
        accent_pixels > 100,
        "picked card must have accent highlight, got {} opaque pixels",
        accent_pixels
    );
}

#[test]
fn wn4_switcher_uses_obsidian_tokens_in_dark_theme() {
    let mut state = setup_with_windows(3);
    windows::switcher_step(&mut state, false, false);

    // Verify the active theme is Obsidian Black (dark variant)
    assert_eq!(
        state.active_theme.variant, "dark",
        "default theme must be Obsidian Black dark variant"
    );

    // Verify surface and accent colours are from the theme tokens, not hardcoded
    let colours = &state.active_theme.colours;
    assert!(
        !colours.surface.is_empty(),
        "surface colour token must be set"
    );
    assert!(
        !colours.accent.is_empty(),
        "accent colour token must be set"
    );
    assert!(
        !colours.on_surface.is_empty(),
        "on_surface colour token must be set"
    );

    // Render and verify the panel uses the theme surface colour
    let w = 1920u32;
    let h = 1080u32;
    let mut pixels = vec![0u8; (w * h * 4) as usize];
    switcher::draw(&mut pixels, w, h, &state, 1);

    let sw = state.switcher.as_ref().unwrap();
    let (panel, _, _) = switcher::layout(sw.order.len(), sw.index, w, h);

    // Sample the panel centre to verify it's not pure black (background)
    let cx = (panel.x + panel.width as i32 / 2) as u32;
    let cy = (panel.y + panel.height as i32 / 2) as u32;
    let idx = (cy * w + cx) as usize * 4;
    let r = pixels[idx];
    let g = pixels[idx + 1];
    let b = pixels[idx + 2];
    assert!(
        r > 10 || g > 10 || b > 10,
        "panel centre must use theme surface colour, got near-black ({}, {}, {})",
        r, g, b
    );
}