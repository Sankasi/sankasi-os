//! Review 0302: the actual classic/unified Settings fields share rounded chrome.
use super::*;
use sankasi_toolkit::render::u32_to_rgb;
fn pixel(frame: &Renderer, x: i32, y: i32) -> [u8; 3] {
    u32_to_rgb(
        frame.pixels()[(frame.px(y) as u32 * frame.size_px().0 + frame.px(x) as u32) as usize],
    )
}
#[test]
fn bl1221_actual_search_outlines_keep_rounded_corners_in_both_title_layouts() {
    for name in ["obsidian-black", "sankasi-silver"] {
        let mut theme = Theme::named(name);
        theme.set_accent([53, 105, 189]);
        for scale in [1.0, 1.25, 2.0] {
            for transparent in [false, true] {
                for unified in [false, true] {
                    layout::set_unified(unified);
                    let state = SettingsState::new();
                    let mut frame = Renderer::new_scaled_f(1040, 800, scale);
                    frame.clear(theme.bg);
                    let mut font = FontCache::new(13.0);
                    let (x, y, w, h) = if unified {
                        draw_title_row_sidebar(&mut frame, &theme, &mut font, &state, transparent);
                        layout::search_field()
                    } else {
                        draw_sidebar_layer(
                            &mut frame,
                            &theme,
                            &mut font,
                            &mut IconCache::new(),
                            &state,
                            None,
                            std::time::Instant::now(),
                            transparent,
                        );
                        (8, 8, 224, 36)
                    };
                    for (cx, cy, near) in [
                        (x, y, x - 1),
                        (x + w - 1, y, x + w),
                        (x, y + h - 1, x - 1),
                        (x + w - 1, y + h - 1, x + w),
                    ] {
                        assert_eq!(pixel(&frame,cx,cy),pixel(&frame,near,cy),
                            "{name} scale={scale} transparent={transparent} unified={unified}: outlined search corner must reveal its backing");
                    }
                    // BL9005 (BL5295, later than BL1221): the outline is a quiet edge over the frosted field, not exactly the border token:
                    // it differs from the field's interior and is lighter than nothing (a visible one-pixel line)
                    let outline = pixel(&frame, x + w / 2, y);
                    assert_ne!(outline, pixel(&frame, x + w / 2, y + 4), "the curved field retains its one-pixel outline");
                    assert_ne!(
                        pixel(&frame, x + w / 2, y + h / 2),
                        theme.accent,
                        "a search field must not become a selection fill"
                    );
                }
            }
        }
    }
    layout::set_unified(false);
}

#[test]
fn bl1221_review_0344_selected_navigation_has_no_outline_until_keyboard_focus() {
    for name in ["obsidian-black", "sankasi-silver"] {
        let mut theme = Theme::named(name);
        theme.set_accent([53, 105, 189]);
        for scale in [1.0, 1.25, 2.0] {
            for unified in [false, true] {
                layout::set_unified(unified);
                let state = SettingsState::new();
                let mut frame = Renderer::new_scaled_f(1040, 800, scale);
                frame.clear(theme.bg);
                let mut font = FontCache::new(13.0);
                draw_sidebar_layer(&mut frame, &theme, &mut font, &mut IconCache::new(),
                    &state, None, std::time::Instant::now(), false);
                let y = layout::sidebar_top() + state.active_panel_index() as i32 * 36 + 2;
                let body = sankasi_toolkit::controls::selected_row_solid_bg(&theme);
                // Straight edges are fully covered at every scale, away from glyphs and the marker.
                for (x, ey) in [(120, y), (120, y + 31), (8, y + 16), (231, y + 16)] {
                    assert_eq!(pixel(&frame, x, ey), body,
                        "{name} scale={scale} unified={unified}: unfocused selection must not carry a pale outline");
                }
                assert_eq!(pixel(&frame, 8, y), pixel(&frame, 7, y), "rounded corner reveals the sidebar");
                let marker = pixel(&frame, 13, y + 16);
                assert!(sankasi_ui::theme::contrast(marker, body) >= 3.0);
                if scale == 2.0 && unified {
                    save_sidebar_review(&frame, name, "selected");
                }
                let before = frame.pixels().to_vec();
                let mut focus = FocusManager::new();
                focusnav::sync(&mut focus, &state, frame.size());
                focus.focus(state.active_panel_index() + 1); // target 0 is the search field
                focus.draw_focus_ring(&mut frame, &theme);
                assert_ne!(frame.pixels(), before, "keyboard focus remains visible");
                // BL5030 re-anchor: BL4446 moved the keyboard outline OUTSIDE the control
                // (2 px gap + two 2 px strokes), so the ring no longer insets into the row;
                // its left stroke lands just right of the row's 8 px edge (x = 9..10).
                let before_px = |x: i32, y: i32| u32_to_rgb(before[(frame.px(y) as u32 * frame.size_px().0 + frame.px(x) as u32) as usize]);
                let outline = (9..=10).any(|x| pixel(&frame, x, y + 16) != before_px(x, y + 16));
                assert!(outline, "only keyboard focus adds the outline, outside the row (BL4446)");
                assert_eq!(pixel(&frame, 13, y + 16), marker, "focus preserves the selection accent");
                if scale == 2.0 && unified {
                    save_sidebar_review(&frame, name, "focused");
                }
            }
        }
    }
}


fn save_sidebar_review(frame: &Renderer, name: &str, state: &str) {
    let (stride, height) = frame.size_px();
    let width = frame.px(240) as u32;
    let data: Vec<u8> = frame.pixels().chunks_exact(stride as usize)
        .flat_map(|row| row[..width as usize].iter()).flat_map(|&p| {
            let rgb = u32_to_rgb(p);
            [rgb[0], rgb[1], rgb[2], 255]
        }).collect();
    let directory = std::env::temp_dir().join("sankasi-bl1221-0344");
    std::fs::create_dir_all(&directory).unwrap();
    image::save_buffer(directory.join(format!("{name}-{state}.png")), &data,
        width, height, image::ColorType::Rgba8).unwrap();
}
