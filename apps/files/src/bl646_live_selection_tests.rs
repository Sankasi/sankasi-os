//! Drive the real click dispatcher and compare full Files frames, not a test pill.
use super::*;

#[test]
fn bl646_real_clicks_move_a_rounded_shared_selection_at_native_scales() {
    let directory = tempfile::tempdir().unwrap();
    for name in ["a.txt", "b.txt"] {
        std::fs::write(directory.path().join(name), name).unwrap();
    }
    for theme in [Theme::dark(), Theme::light()] {
        for width in [640, 960] {
            for scale in [1.0f32, 1.25, 2.0] {
                for unified in [false, true] {
                    layout::reset_sidebar_w();
                    layout::set_unified(unified);
                    let mut model = FileModel::new();
                    model.navigate_to(directory.path().to_str().unwrap());
                    let mut content = ContentView::new();
                    let mut sidebar = Sidebar::new();
                    let mut toolbar = Toolbar::new();
                    let mut font = FontCache::new(13.0);
                    let mut icons = sankasi_toolkit::icons::IconCache::new();
                    icons.set_scale(scale.ceil() as u32);
                    let mut draw = |model: &FileModel,
                                    content: &ContentView,
                                    sidebar: &Sidebar,
                                    toolbar: &Toolbar| {
                        let mut frame = Renderer::new_scaled_f(width, 480, scale);
                        draw_frame(
                            &mut frame, &theme, &mut font, &mut icons, model, sidebar, toolbar,
                            content,
                        );
                        frame
                    };
                    let _initial = draw(&model, &content, &sidebar, &toolbar);
                    let headers = controls::all();
                    let name = headers
                        .iter()
                        .find(|h| h.act == controls::Act::Sort(model::SortKey::Name))
                        .unwrap();
                    // BL1362: narrow windows hide trailing columns, so the rightmost visible heading closes the row.
                    let last = headers
                        .iter()
                        .filter(|h| matches!(h.act, controls::Act::Sort(_)))
                        .max_by_key(|h| h.x + h.w)
                        .unwrap();
                    let (x, y, right) = (name.x - 36, content_top(&model) + view::LIST_HEADER_H + 2, last.x + last.w + 12);
                    let mut frames = Vec::new();
                    for row in 0..2 {
                        assert!(dispatch_click(
                            &mut model,
                            &mut sidebar,
                            &mut toolbar,
                            &mut content,
                            (x + right) / 2,
                            y + row * view::LIST_ROW_H + 18,
                            (width, 480),
                            false
                        ));
                        assert_eq!(model.selected_index(), Some(row as usize));
                        assert!(!content.keyboard_nav);
                        let _start = draw(&model, &content, &sidebar, &toolbar);
                        std::thread::sleep(std::time::Duration::from_millis(170));
                        frames.push(draw(&model, &content, &sidebar, &toolbar));
                    }
                    let pixel = |frame: &Renderer, lx: i32, ly: i32| {
                        let (pw, _) = frame.size_px();
                        frame.pixels()[(((ly as f32 * scale).round() as u32) * pw
                            + (lx as f32 * scale).round() as u32)
                            as usize]
                    };
                    for row in 0..2usize {
                        let (selected, plain) = (&frames[row], &frames[1 - row]);
                        let ry = y + row as i32 * view::LIST_ROW_H;
                        let a = sankasi_toolkit::render::u32_to_rgb(pixel(
                            selected,
                            (x + right) / 2,
                            ry + 4,
                        ));
                        // BL5028: the shipped face is the BL4883 resolved opaque selected
                        // role, controls::selected_row_solid_bg(theme), not the raw token.
                        assert_eq!(
                            a,
                            sankasi_toolkit::controls::selected_row_solid_bg(&theme),
                            "the actual list interior must be the exact opaque selected role"
                        );
                        let b = sankasi_toolkit::render::u32_to_rgb(pixel(
                            plain,
                            (x + right) / 2,
                            ry + 4,
                        ));
                        let blue_bias = (a[2] as i32 - b[2] as i32) - (a[0] as i32 - b[0] as i32);
                        assert!(blue_bias >= 2, "native selection must move to row {row} at {width}/{scale}: {a:?} vs {b:?}");
                        for (cx, cy) in [
                            (x + 1, ry + 1),
                            (right - 2, ry + 1),
                            (x + 1, ry + view::LIST_ROW_H - 6),
                            (right - 2, ry + view::LIST_ROW_H - 6),
                        ] {
                            assert_eq!(
                                pixel(selected, cx, cy),
                                pixel(plain, cx, cy),
                                "round corner must preserve the real canvas"
                            );
                        }
                        // Independent shared component over the real unselected canvas:
                        // the complete top strip must use the same token/rounding at
                        // the native physical scale. At 32px pitch the icon starts
                        // four pixels into the row, so sample above it.
                        let mut reference = Renderer::new_scaled_f(width, 480, scale);
                        reference.pixels_mut().copy_from_slice(plain.pixels());
                        // BL4290: the view insets its selection pill 8 px on each side
                        // (BL4287's trailing inset), so the shared reference must use the
                        // same geometry or the right corner arc diverges.
                        // BL5290 (loop #77): the shipped capsule composites the accent veil over the reading
                        // surface (view::selection_capsule_body) under the shared selected surface - the reference
                        // must composite the same order or the top strip diverges.
                        let accent = theme.token("accent").unwrap_or([53, 105, 189]);
                        reference.fill_rounded_rect(
                            x,
                            ry,
                            (right - x - 8).max(0) as u32,
                            (view::LIST_ROW_H - 4).max(0) as u32,
                            sankasi_toolkit::controls::spec::radius("selection") as u32,
                            view::selection_capsule_body(&theme, accent),
                        );
                        sankasi_toolkit::controls::draw_selected_row_surface(
                            &mut reference,
                            &theme,
                            x,
                            ry,
                            right - x - 8,
                            view::LIST_ROW_H - 4,
                            sankasi_toolkit::controls::spec::radius("selection"),
                        );
                        // The 24 px file icon now sits 1 px into the compact 26 px row (BL1356), so the strip skips its columns.
                        // BL1922: the icon starts at LIST_ICON_X (16), clear of the marker; it was at card_pad (12) and covered the marker
                        let icon = (x - 8 + view::LIST_ICON_X)..(x - 8 + view::LIST_ICON_X + 24);
                        for cx in (x..right).filter(|cx| !icon.contains(cx)) {
                            assert!(crate::px_near(pixel(selected,cx,ry+1), pixel(&reference,cx,ry+1), 4), "Files selection diverges from shared selection at {cx} (x={x}, right={right}, ry={ry}, row={row}, width={width}, unified={unified}), scale {scale}");
                        }
                        // The indicator bar sits at the spec inset, vertically centred in the 22 px selection surface.
                        let (bar_x, bar_y) = (x + (sankasi_toolkit::controls::spec::selection_bar_inset()
                            + sankasi_toolkit::controls::spec::selection_bar_width() / 2.0) as i32, ry + (view::LIST_ROW_H - 4) / 2);
                        assert_eq!(pixel(selected, bar_x, bar_y), pixel(&reference, bar_x, bar_y),
                            "the accent marker must still match the shared component");
                        assert_eq!(sankasi_toolkit::render::u32_to_rgb(pixel(selected, bar_x, bar_y)),
                            sankasi_toolkit::controls::selection_indicator_color(&theme));
                    }
                    if width == 960 && unified {
                        let root = std::env::temp_dir().join("dev-bl646-frames");
                        std::fs::create_dir_all(&root).unwrap();
                        let mode = if sankasi_ui::theme::luminance(theme.bg) < 0.4 {
                            "dark"
                        } else {
                            "light"
                        };
                        let stem = format!("{mode}-{scale}");
                        for (row, frame) in frames.iter().enumerate() {
                            let (w, h) = frame.size_px();
                            let mut encoder = png::Encoder::new(
                                std::fs::File::create(root.join(format!("{stem}-{row}.png")))
                                    .unwrap(),
                                w,
                                h,
                            );
                            encoder.set_color(png::ColorType::Rgb);
                            encoder.set_depth(png::BitDepth::Eight);
                            let mut writer = encoder.write_header().unwrap();
                            let bytes: Vec<_> = frame
                                .pixels()
                                .iter()
                                .flat_map(|p| sankasi_toolkit::render::u32_to_rgb(*p))
                                .collect();
                            writer.write_image_data(&bytes).unwrap();
                        }
                        let nodes: Vec<_> = headers
                            .iter()
                            .map(|h| {
                                let (_, name) = focusnav::describe(&h.act);
                                serde_json::json!({"name":name,"x":h.x,"y":h.y,"w":h.w,"h":h.h})
                            })
                            .collect();
                        let (pw, ph) = frames[0].size_px();
                        let metadata = serde_json::json!({"window":{"bounds":{"x":0,"y":0},"a11y":{"tree":{"children":nodes}}},"output":{"physical_w":pw,"physical_h":ph,"scale":scale,"position_x":0,"position_y":0}});
                        std::fs::write(
                            root.join(format!("{stem}.json")),
                            serde_json::to_vec(&metadata).unwrap(),
                        )
                        .unwrap();
                    }
                }
            }
        }
    }
    layout::set_unified(false);
    layout::set_window_w(0);
    layout::reset_sidebar_w();
}
