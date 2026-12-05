//! BL1349: measurements of the actual shared rasterizer, not geometry constants.
use sankasi_toolkit::{
    focus::{draw_focus_ring_rect, FocusManager, KEY_TAB},
    render::{u32_to_rgb, Renderer},
    window::Modifiers,
};
use sankasi_ui::{node::Rect, theme::Theme};

// Recover coverage from the rendered colour. Using a single high-contrast channel
// bounds quantisation error to 1/255; no production geometry helpers are used.
fn coverage(p: u32) -> f32 {
    u32_to_rgb(p)[0] as f32 / 255.0
}

#[test]
fn bl1349_measure_inset_width_and_corner_radius_from_pixels() {
    for scale in [1.0, 1.25, 1.5, 2.0] {
        for element_radius in [0.0_f32, 2.0, 3.0, 4.0, 6.0, 10.0, 14.0, 999.0] {
            let mut b = Renderer::new_scaled_f(160, 80, scale);
            b.clear([0; 3]);
            draw_focus_ring_rect(&mut b, 20.0, 16.0, 100.0, 36.0, element_radius, [255; 3]);
            let (w, h) = b.size_px();
            let at = |x: u32, y: u32| coverage(b.pixels()[(y * w + x) as usize]);
            let rows: Vec<_> = (0..(34.0 * scale) as u32)
                .map(|y| at((70.0 * scale) as u32, y))
                .collect();
            let first = rows.iter().position(|&a| a > 0.0).expect("visible ring");
            let inset = (first as f32 + 1.0 - rows[first]) / scale - 16.0;
            let width = rows.iter().sum::<f32>() / scale;
            assert!(
                (inset - 2.0).abs() < 0.02,
                "scale={scale} radius={element_radius}: measured inset={inset}"
            );
            assert!(
                (width - 2.0).abs() < 0.02,
                "scale={scale} radius={element_radius}: measured width={width}"
            );

            // Fit the outer corner's circle to antialiased boundary pixels.
            // For a circle centred (r,r), (qx-r)^2+(qy-r)^2=(r+d)^2.
            // d is obtained from measured coverage, not the painter's SDF.
            let mut estimates = Vec::new();
            for y in (18.0 * scale) as u32..(34.0 * scale) as u32 {
                for x in (22.0 * scale) as u32..(40.0 * scale) as u32 {
                    let a = at(x, y);
                    if a <= 0.02 {
                        continue;
                    }
                    if a < 0.98 && at(x - 1, y) < a && at(x, y - 1) < a {
                        let qx = x as f32 + 0.5 - 22.0 * scale;
                        let qy = y as f32 + 0.5 - 18.0 * scale;
                        if qx > 0.0 && qy > 0.0 && (qx / qy) > 0.2 && (qx / qy) < 5.0 {
                            let d = 0.5 - a;
                            let sum = qx + qy + d;
                            let disc = sum * sum - (qx * qx + qy * qy - d * d);
                            if disc >= 0.0 {
                                let r = sum + disc.sqrt();
                                if r >= qx.max(qy) {
                                    estimates.push(r / scale);
                                }
                            }
                        }
                    }
                }
            }
            assert!(
                !estimates.is_empty(),
                "no measurable corner: scale={scale}, radius={element_radius}"
            );
            estimates.sort_by(f32::total_cmp);
            let measured = estimates[estimates.len() / 2];
            let expected = (element_radius.min(18.0) - 2.0).max(2.0);
            assert!((measured-expected).abs() < 0.15, "scale={scale} element={element_radius}: measured radius={measured}, expected={expected}");
            for y in 0..h {
                for x in 0..w {
                    if x as f32 + 0.5 < 22.0 * scale - 0.5
                        || x as f32 + 0.5 > 118.0 * scale + 0.5
                        || y as f32 + 0.5 < 18.0 * scale - 0.5
                        || y as f32 + 0.5 > 50.0 * scale + 0.5
                    {
                        assert_eq!(at(x, y), 0.0, "focus escaped its inset bounds");
                    }
                }
            }
        }
    }
}

#[test]
fn bl1349_blur_clears_keyboard_visibility() {
    let mut f = FocusManager::new();
    f.register(Rect {
        x: 20.0,
        y: 16.0,
        w: 100.0,
        h: 36.0,
    });
    f.handle_key(
        KEY_TAB,
        &Modifiers {
            ctrl: false,
            shift: false,
            alt: false,
            logo: false,
        },
    );
    let theme = Theme::dark();
    let mut b = Renderer::new(160, 80);
    b.clear(theme.panel);
    f.draw_focus_ring(&mut b, &theme);
    assert!(b.pixels().iter().any(|&p| u32_to_rgb(p) != theme.panel));
    f.blur();
    assert!(!f.focus_visible);
    b.clear(theme.panel);
    f.draw_focus_ring(&mut b, &theme);
    assert!(b.pixels().iter().all(|&p| u32_to_rgb(p) == theme.panel));
}

#[test]
fn bl1349_keyboard_pointer_and_relayout_render_in_both_themes() {
    use sankasi_toolkit::{
        controls,
        focus::{FocusItem, Role, KEY_DOWN, KEY_UP},
    };
    for mut theme in [Theme::dark(), Theme::light()] {
        // A distinguishable, accessible focus token is used verbatim. The toolkit's
        // pre-existing contrast fallback for inaccessible custom tokens is retained.
        let token = if theme.panel[0] < 128 {
            [200, 225, 255]
        } else {
            [10, 20, 35]
        };
        theme.x.insert("focus_ring".into(), token);
        assert_eq!(controls::focus_ring_outer(&theme), token);
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let items: Vec<_> = (0..2)
                .map(|i| FocusItem {
                    key: format!("button-{i}"),
                    name: format!("Button {i}"),
                    role: Role::Button,
                    rect: Rect {
                        x: 20.0 + i as f32 * 130.0,
                        y: 16.0,
                        w: 100.0,
                        h: 36.0,
                    },
                    enabled: true,
                })
                .collect();
            let mut f = FocusManager::new();
            f.sync(&items);
            f.set_default_ring_role("control");
            let render = |f: &FocusManager| {
                let mut b = Renderer::new_scaled_f(280, 80, scale);
                b.clear(theme.panel);
                for i in &items {
                    controls::draw_button_body(&mut b, &theme, i.rect.x as i32, 16, 100, 36);
                }
                f.draw_focus_ring(&mut b, &theme);
                b
            };
            let plain = render(&f);
            let mods = Modifiers {
                ctrl: false,
                shift: false,
                alt: false,
                logo: false,
            };
            f.handle_key(KEY_TAB, &mods);
            let keyboard = render(&f);
            assert_ne!(keyboard.pixels(), plain.pixels());
            let (w, _) = keyboard.size_px();
            let sample = ((19.0 * scale) as u32 * w + (70.0 * scale) as u32) as usize;
            assert_eq!(
                u32_to_rgb(keyboard.pixels()[sample]),
                token,
                "rendered focus uses the role colour"
            );
            assert!(f.pointer());
            assert_eq!(f.focused_key(), Some("button-0"));
            assert_eq!(
                render(&f).pixels(),
                plain.pixels(),
                "pointer hides the actual ring"
            );
            assert!(!f.pointer());
            if scale == 2.0 {
                if let Ok(dir) = std::env::var("BL1349_RENDER_DIR") {
                    std::fs::create_dir_all(&dir).unwrap();
                    let (w, h) = keyboard.size_px();
                    let mut image = tiny_skia::Pixmap::new(w, h * 3).unwrap();
                    for (row, frame) in [&plain, &keyboard, &render(&f)].iter().enumerate() {
                        for (i, &pixel) in frame.pixels().iter().enumerate() {
                            let rgb = u32_to_rgb(pixel);
                            let offset = (row * (w * h) as usize + i) * 4;
                            image.data_mut()[offset..offset + 4]
                                .copy_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
                        }
                    }
                    let name = if theme.panel[0] < 128 {
                        "dark"
                    } else {
                        "light"
                    };
                    image.save_png(format!("{dir}/{name}.png")).unwrap();
                }
            }
            f.sync(&items);
            assert_eq!(
                render(&f).pixels(),
                plain.pixels(),
                "layout cannot revive keyboard emphasis"
            );
            f.handle_key(KEY_DOWN, &mods);
            assert_eq!(f.focused_key(), Some("button-1"));
            assert_ne!(render(&f).pixels(), plain.pixels());
            f.handle_key(KEY_UP, &mods);
            assert_eq!(
                render(&f).pixels(),
                keyboard.pixels(),
                "navigation keeps the same ring geometry"
            );
            f.blur();
            assert_eq!(render(&f).pixels(), plain.pixels());
        }
    }
}

#[test]
fn bl1349_focused_controls_use_their_real_bounds() {
    use sankasi_toolkit::{controls, text::FontCache};
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1.0, 1.25, 1.5, 2.0] {
            for kind in 0..6 {
                let render = |focused| {
                    let mut b = Renderer::new_scaled_f(260, 100, scale);
                    b.clear(theme.panel);
                    let mut font = FontCache::new(13.0);
                    match kind {
                        0 => controls::draw_checkbox(&mut b, &theme, 30, 30, true, focused),
                        1 => controls::draw_switch(&mut b, &theme, 30, 30, 0.5, focused),
                        2 => {
                            controls::draw_slider(&mut b, &theme, 30, 40, 160, 0.5, focused);
                        }
                        3 => controls::draw_dropdown(
                            &mut b, &theme, &mut font, 30, 30, 200, "Value", true, focused,
                        ),
                        4 => controls::draw_segmented(
                            &mut b,
                            &theme,
                            &mut font,
                            30,
                            30,
                            200,
                            &["One", "Two"],
                            0.0,
                            focused,
                        ),
                        _ => {
                            controls::aa_round_rect(
                                &mut b,
                                30.0,
                                30.0,
                                100.0,
                                36.0,
                                14.0,
                                [100, 120, 140],
                            );
                            if focused {
                                controls::draw_tile_focus_ring(&mut b, &theme, 30, 30, 100, 36);
                            }
                        }
                    }
                    b
                };
                let normal = render(false);
                let focused = render(true);
                let (x, y, w, h) = match kind {
                    // BL3085 made the checkbox 20 px (it was 16): the bounds are the control's own size
                    0 => (30.0, 30.0, controls::CHECKBOX as f32, controls::CHECKBOX as f32),
                    1 => (30.0, 30.0, 40.0, 22.0),
                    // the slider's thumb is centred on the track's centre line (BL1526)
                    2 => {
                        let (track, thumb) = (controls::spec::slider_track(), controls::spec::slider_thumb());
                        (30.0 + 160.0 * 0.5 - thumb / 2.0, 40.0 + track / 2.0 - thumb / 2.0, thumb, thumb)
                    }
                    // BL4446: the dropdown and the segmented control are CONTROL_H tall (the outline is measured from their real edge)
                    3 | 4 => (30.0, 30.0, 200.0, controls::CONTROL_H as f32),
                    _ => (30.0, 30.0, 100.0, 36.0),
                };
                let (bw, _) = normal.size_px();
                let mut changed = 0;
                for (i, (&a, &b)) in normal.pixels().iter().zip(focused.pixels()).enumerate() {
                    if a == b {
                        continue;
                    }
                    changed += 1;
                    let px = (i as u32 % bw) as f32 + 0.5;
                    let py = (i as u32 / bw) as f32 + 0.5;
                    // BL4446 (design): the outline sits outside the control's real bounds, within the 2 px gap + 2 + 2 px strokes, and
                    // never on the control itself (away from its rounded corners, whose bounding-box corners the outline may cross)
                    let e = sankasi_toolkit::focus::FOCUS_OUTLINE_EXTENT;
                    assert!(px >= (x-e)*scale-0.5 && px <= (x+w+e)*scale+0.5
                        && py >= (y-e)*scale-0.5 && py <= (y+h+e)*scale+0.5,
                        "kind={kind} scale={scale}: focus pixel outside the outline's bounds ({px},{py})");
                    let r = w.min(h) / 2.0;
                    let corner = (px < (x+r)*scale || px > (x+w-r)*scale) && (py < (y+r)*scale || py > (y+h-r)*scale);
                    let inside = px > x*scale && px < (x+w)*scale && py > y*scale && py < (y+h)*scale;
                    assert!(corner || !inside, "kind={kind} scale={scale}: focus pixel on the control itself ({px},{py})");
                }
                assert!(changed > 10, "control must render visible keyboard focus");
            }
        }
    }
}
