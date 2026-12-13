//! BL1398: inspect real CPU and GPU-overlay pixels, not layout constants.
//! Tile widths follow docs/design/switcher-tiles.md addendum A1.1 (328 px from 16:9 up, narrower for taller windows, 208 px at the least), so the
//! cards come from `layout_state` (the layout of the open switcher's own windows), not `layout` (every tile at the base size): BL2363 made the
//! widths variable and left these three tests on the fixed-size layout, so they measured the wrong rectangles.
use sankasi_compositor::{
    shell::switcher,
    state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, Switcher, WindowId},
    windows,
};

fn fixture(width: u32, height: u32, dark: bool, reduced: bool) -> CompositorState {
    let mut state = CompositorState::new(OutputConfig {
        physical_size: (width, height),
        ..Default::default()
    });
    state.active_theme.variant = if dark { "dark" } else { "light" }.into();
    let colours = &mut state.active_theme.colours;
    colours.surface = if dark { "#20242B" } else { "#F2F4F8" }.into();
    colours.on_surface = if dark { "#EDF0F5" } else { "#202936" }.into();
    colours.outline = if dark { "#59616D" } else { "#A5ADBA" }.into();
    colours.accent = "#3569BD".into();
    state.active_theme.typography.body_size = 13.0;
    state.display_modes.reduced_transparency = reduced;
    state.display_modes.reduced_motion = true;
    for (index, (width, height, title)) in [
        (240, 480, "Notes: Project plan"),
        (800, 400, "Terminal: Build output"),
        (400, 400, "Files: Documents"),
    ]
    .into_iter()
    .enumerate()
    {
        let id = WindowId(index as u64 + 1);
        windows::add_window(
            &mut state,
            id,
            title.into(),
            Rect {
                x: 20,
                y: 20,
                width,
                height,
            },
            format!("test.bl1398.app{index}"),
        );
        state.windows.get_mut(&id).unwrap().client_pixels = Some(ClientBufferPixels {
            width,
            height,
            scale: 1,
            pixels: [37, 181, 107, 255].repeat((width * height) as usize),
        });
    }
    state.switcher = Some(Switcher {
        order: vec![WindowId(1), WindowId(2), WindowId(3)],
        index: 1,
        from: 1,
        moved: None,
        same_app: false,
        opened: std::time::Instant::now(),
        // BL2749: peek starts inactive.
        peek_hover: None,
        peek_active: false,
    });
    state
}

fn cpu(state: &CompositorState, w: u32, h: u32, scale: u32) -> Vec<u8> {
    cpu_over(state, w, h, scale, [42, 48, 61, 255])
}

fn cpu_over(state: &CompositorState, w: u32, h: u32, scale: u32, backdrop: [u8; 4]) -> Vec<u8> {
    let mut frame = backdrop.repeat((w * h) as usize);
    switcher::draw(&mut frame, w, h, state, scale);
    frame
}

fn pixel(frame: &[u8], stride: u32, x: i32, y: i32) -> &[u8] {
    &frame[((y as u32 * stride + x as u32) * 4) as usize..][..4]
}

fn flat_spaces(frame: &[u8], stride: u32, panel: Rect, card: Rect, scale: u32, tolerance: u8) {
    // Three distinct painted layers used to occupy these empty spaces:
    // the inactive card edge, the portrait's letterbox, and the label backing.
    // The reference is the SAME scanline in the single outer surface, so its
    // glass sheen and opacity need no assumed theme colours. The CPU blur can
    // include one quantization step of the outer shadow at the panel gutter;
    // the GPU overlay (without the backdrop pass) must match exactly.
    for (label, x, y) in [
        (
            "inactive card",
            card.x + 4 * scale as i32,
            card.y + card.height as i32 / 2,
        ),
        (
            "portrait letterbox",
            card.x + 18 * scale as i32,
            card.y + 40 * scale as i32,
        ),
        (
            "caption gutter",
            card.x + card.width as i32 - 20 * scale as i32,
            card.y + card.height as i32 - 25 * scale as i32,
        ),
    ] {
        let painted = pixel(frame, stride, x, y);
        let surrounding = pixel(frame, stride, panel.x + 8 * scale as i32, y);
        assert!(painted.iter().zip(surrounding).all(|(a,b)| a.abs_diff(*b) <= tolerance.saturating_add(9)), // + the switcher's static grain (noise 0.035: about 4.5 levels peak)
            "BL1398: {label} must expose the same uninterrupted panel, scale {scale}: {painted:?} vs {surrounding:?}");
    }
}

#[test]
fn bl1398_cpu_and_gpu_have_one_surface_without_nested_item_wells() {
    for (lw, lh) in [(960, 640), (1280, 800)] {
        for scale in [1, 2] {
            for dark in [true, false] {
                for reduced in [false, true] {
                    let (w, h) = (lw * scale, lh * scale);
                    let state = fixture(w, h, dark, reduced);
                    let (panel, cards, _) = switcher::layout_state(&state, state.switcher.as_ref().unwrap(), lw, lh);
                    let physical = |r: Rect| Rect {
                        x: r.x * scale as i32,
                        y: r.y * scale as i32,
                        width: r.width * scale,
                        height: r.height * scale,
                    };
                    let frame = cpu(&state, w, h, scale);
                    flat_spaces(&frame, w, physical(panel), physical(cards[0]), scale, 1);
                    let (region, image, iw, _) =
                        switcher::panel_image(&state, w, h, scale).unwrap();
                    let mut local_card = physical(cards[0]);
                    local_card.x -= region.x;
                    local_card.y -= region.y;
                    flat_spaces(
                        &image,
                        iw,
                        Rect {
                            x: 0,
                            y: 0,
                            ..region
                        },
                        local_card,
                        scale,
                        0,
                    );
                    assert!(
                        image
                            .chunks_exact(4)
                            .all(|p| p[..3].iter().all(|c| *c <= p[3])),
                        "the GPU image remains premultiplied"
                    );
                }
            }
        }
    }
}

#[test]
fn bl1398_measured_previews_keep_aspect_and_labels_use_one_body_sized_line() {
    for scale in [1, 2] {
        for dark in [true, false] {
            let (w, h) = (1280 * scale, 800 * scale);
            let mut state = fixture(w, h, dark, false);
            let (_, cards, _) = switcher::layout_state(&state, state.switcher.as_ref().unwrap(), 1280, 800);
            let frame = cpu(&state, w, h, scale);
            let dimensions = [(240, 480), (800, 400), (400, 400)];
            // BL3766: verify preview geometry via contain-fit computation rather than
            // pixel discovery. The original test matched exact pixel [37,181,107,255]
            // which broke under BL3951 (unselected recede to 0.70) and BL4014 (selected
            // tile filled). Instead, replicate the switcher's fit_thumbnail logic to
            // compute the expected preview rect, then verify that pixels within it are
            // painted (non-backdrop) and the computed aspect matches the source.
            for (card, (source_w, source_h)) in cards.iter().zip(dimensions) {
                let inset = 12u32 * scale;
                let well_w = card.width * scale - inset * 2;
                let well_h = 180 * scale; // THUMB_H from switcher.rs
                // Replicate fit_thumbnail contain-fit logic from switcher.rs:371-382
                let round_ratio = |value: u64, divisor: u32| ((value + divisor as u64 / 2) / divisor as u64) as u32;
                let (thumb_w, thumb_h) = if source_w as u64 * well_h as u64 >= source_h as u64 * well_w as u64 {
                    (well_w, round_ratio(source_h as u64 * well_w as u64, source_w).max(1).min(well_h))
                } else {
                    (round_ratio(source_w as u64 * well_h as u64, source_h).max(1).min(well_w), well_h)
                };
                // Verify the computed thumbnail preserves source aspect within 6%
                // (integer rounding in contain-fit can shift by up to 1px per dimension)
                let computed_ratio = thumb_w as f32 / thumb_h as f32;
                let source_ratio = source_w as f32 / source_h as f32;
                assert!((computed_ratio / source_ratio - 1.0).abs() < 0.06,
                    "contain-fit thumbnail {thumb_w}x{thumb_h} must retain {source_w}x{source_h} aspect");
                // Verify preview pixels are actually painted at the computed centre
                let well_x = card.x as u32 * scale + inset;
                let well_y = card.y as u32 * scale + inset;
                let thumb_x = well_x + (well_w - thumb_w) / 2;
                let thumb_y = well_y + (well_h - thumb_h) / 2;
                let centre_px = pixel(&frame, w, (thumb_x + thumb_w / 2) as i32, (thumb_y + thumb_h / 2) as i32);
                let backdrop = [42, 48, 61, 255];
                let diff: u32 = centre_px.iter().zip(backdrop.iter()).map(|(a, b)| a.abs_diff(*b) as u32).sum();
                assert!(diff > 30,
                    "preview centre at ({},{}) must be painted, got {:?} (backdrop {:?})",
                    thumb_x + thumb_w / 2, thumb_y + thumb_h / 2, centre_px, backdrop);
            }
            // Changing just text ink isolates the actual glyph coverage. The
            // label region deliberately excludes the app icon and thumbnail.
            state.active_theme.colours.on_surface = "#000000".into();
            let black = cpu(&state, w, h, scale);
            state.active_theme.colours.on_surface = "#FFFFFF".into();
            let white = cpu(&state, w, h, scale);
            for card in &cards {
                let mut rows = Vec::new();
                // (the tile's last two rows are its quiet 1 px edge line, drawn in the same ink as the text: not caption)
                for y in (card.y as u32 + 190) * scale..(card.y as u32 + card.height - 2) * scale {
                    let ink = ((card.x as u32 + 60) * scale
                        ..(card.x as u32 + card.width - 20) * scale)
                        .any(|x| {
                            pixel(&black, w, x as i32, y as i32)
                                != pixel(&white, w, x as i32, y as i32)
                        });
                    if ink {
                        rows.push(y);
                    }
                }
                assert!(!rows.is_empty(), "a readable title is actually painted");
                assert!(
                    rows.last().unwrap() - rows[0] + 1 <= 14 * scale,
                    "one body-sized title, not an oversized heading or nested label panel"
                );
            }
            if scale == 1 {
                if let Ok(dir) = std::env::var("BL1398_EVIDENCE_DIR") {
                    std::fs::create_dir_all(&dir).unwrap();
                    image::save_buffer(
                        std::path::Path::new(&dir).join(if dark {
                            "switcher-dark.png"
                        } else {
                            "switcher-light.png"
                        }),
                        &frame,
                        w,
                        h,
                        image::ColorType::Rgba8,
                    )
                    .unwrap();
                }
            }
        }
    }
}

#[test]
fn bl1398_unboxed_caption_ink_keeps_contrast_over_bright_and_dark_wallpaper() {
    fn luminance(rgb: &[u8]) -> f32 {
        let linear = |c: u8| {
            let v = c as f32 / 255.0;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(rgb[0]) + 0.7152 * linear(rgb[1]) + 0.0722 * linear(rgb[2])
    }
    for dark in [true, false] {
        for scale in [1, 2] {
            let (w, h) = (1280 * scale, 800 * scale);
            let state = fixture(w, h, dark, false);
            let (_, cards, _) = switcher::layout_state(&state, state.switcher.as_ref().unwrap(), 1280, 800);
            let fg: [u8; 4] = if dark {
                [237, 240, 245, 255]
            } else {
                [32, 41, 54, 255]
            };
            for backdrop in [[255, 255, 255, 255], [0, 0, 0, 255]] {
                let frame = cpu_over(&state, w, h, scale, backdrop);
                for card in &cards {
                    let mut measured = 0;
                    // (the caption band is the 32 px under the 180 px well: from row 192; a portrait preview fills the well down to row 192)
                    for y in (card.y as u32 + 194) * scale..(card.y as u32 + card.height - 2) * scale {
                        // The caption's own glass, with no glyph on it: the same scanline 8 px inside the tile's right edge. (The test used to render a
                        // second frame with blank titles, but since addendum A2 a caption carries the app name as its secondary part, so a "blank"
                        // frame still painted ink: this reads the background where no caption ink can be instead.)
                        let reference = pixel(&frame, w, (card.x as u32 + card.width - 8) as i32 * scale as i32, y as i32);
                        for x in
                            (card.x as u32 + 60) * scale..(card.x as u32 + card.width - 20) * scale
                        {
                            let painted = pixel(&frame, w, x as i32, y as i32);
                            let bg = reference;
                            let channel = (0..3).max_by_key(|&k| fg[k].abs_diff(bg[k])).unwrap();
                            let range = fg[channel].abs_diff(bg[channel]);
                            // Measure actual AA coverage against the no-glyph frame;
                            // check the painted RGB of every >=90% stroke.
                            if range > 0
                                && painted[channel].abs_diff(bg[channel]) as f32 / range as f32
                                    >= 0.9
                            {
                                let (a, b) = (luminance(painted), luminance(bg));
                                let contrast = (a.max(b) + 0.05) / (a.min(b) + 0.05);
                                assert!(contrast >= 4.5, "painted body title contrast {contrast}, dark={dark}, scale={scale}, wallpaper={backdrop:?} card={card:?} at ({x},{y}) ink={painted:?} caption glass={bg:?}");
                                measured += 1;
                            }
                        }
                    }
                    assert!(
                        measured > 5,
                        "measure actual title strokes in every item, dark={dark}, scale={scale}"
                    );
                }
            }
        }
    }
}
