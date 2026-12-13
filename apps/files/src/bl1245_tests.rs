//! BL1245: real folder frames and clicks through the window's dispatcher.
use super::*;

fn folder() -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir(root.path().join("Documents")).unwrap();
    std::fs::write(
        root.path().join("Documents/Quarterly-report.txt"),
        b"report\n",
    )
    .unwrap();
    std::fs::write(root.path().join("Documents/Notes.txt"), b"notes\n").unwrap();
    crate::tenv::set_var("HOME", root.path());
    root
}

fn paint(
    model: &FileModel,
    toolbar: &Toolbar,
    content: &ContentView,
    width: u32,
    scale: f32,
    theme: &Theme,
) -> Renderer {
    let mut frame = Renderer::new_scaled_f(width, 480, scale);
    let mut icons = sankasi_toolkit::icons::IconCache::new();
    icons.set_scale(frame.scale());
    let mut sidebar = Sidebar::new();
    sidebar.sync_to_path(model.current_path_str());
    draw_frame(
        &mut frame,
        theme,
        &mut FontCache::new(13.0),
        &mut icons,
        model,
        &sidebar,
        toolbar,
        content,
    );
    frame
}

fn selected_top(frame: &Renderer, theme: &Theme) -> f32 {
    let (stride, height) = frame.size_px();
    let left = frame.px(layout::sidebar_w() as i32 + 24) as u32;
    let right = frame.px(frame.size().0 as i32 - 24) as u32;
    let selected = sankasi_toolkit::render::rgb_to_u32(
        sankasi_toolkit::controls::selected_row_solid_bg(theme),
    );
    let row = (0..height)
        .find(|&y| {
            (left..right)
                .filter(|&x| frame.pixels()[(y * stride + x) as usize] == selected)
                .count()
                > ((right - left) / 3) as usize
        })
        .expect("painted file selection");
    row as f32 / frame.scale_f()
}

#[test]
fn bl1245_rendered_header_has_two_levels_and_a_clickable_first_file_row() {
    let root = folder();
    let path = root.path().join("Documents");
    let mut model = FileModel::new();
    model.navigate_to(path.to_str().unwrap());
    model.select_index(0);
    layout::set_unified(true);
    layout::reset_sidebar_w();
    for width in [640, 960, 1440] {
        for theme in [Theme::dark(), Theme::light()] {
            for scale in [1.0, 1.25, 2.0] {
                let toolbar = Toolbar::new();
                let mut content = ContentView::new();
                let frame = paint(&model, &toolbar, &content, width, scale, &theme);
                let hits = controls::all();
                let search = hits
                    .iter()
                    .find(|h| h.act == controls::Act::Search)
                    .unwrap();
                assert!(
                    search.y >= 0 && search.y + search.h <= 36,
                    "BL1245: navigation shares the window-controls header, got {}..{}",
                    search.y,
                    search.y + search.h
                );
                let first = selected_top(&frame, &theme);
                assert!((69.0..73.0).contains(&first),
                    "BL1245: first painted file must follow the 36px action header and 32px headings, got {first}");
                let headers: Vec<_> = hits
                    .iter()
                    .filter(|h| matches!(h.act, controls::Act::Sort(_)))
                    .collect();
                // BL1362: trailing columns hide gracefully as the pane narrows; Name always stays, and the rest drop from the right.
                let keys: Vec<_> = headers.iter().map(|h| h.act.clone()).collect();
                assert!(keys.contains(&controls::Act::Sort(model::SortKey::Name)), "Name heading always present");
                assert!((2..=4).contains(&headers.len()), "visible column headings at {width}: {}", headers.len());
                let expected_at: Vec<_> = [model::SortKey::Name, model::SortKey::Size, model::SortKey::Type, model::SortKey::Date]
                    .into_iter().take(headers.len()).map(controls::Act::Sort).collect();
                assert_eq!(keys.len(), expected_at.len());
                for act in &expected_at {
                    assert!(keys.contains(act), "columns hide from the right, so {act:?} must be present at {width}");
                }
                for h in &headers {
                    assert!(
                        h.y >= 36 && h.y + h.h <= 76, // BL9045 (re-derived): BL5290's 16 px section gap puts the heading level at y 44..72 (the first file row follows at 69..73)
                        "one compact column-heading level (heading y {} h {}, width {width})", h.y, h.h
                    );
                    assert_eq!(
                        controls::at(h.x + h.w / 2, h.y + h.h / 2),
                        Some(h.act.clone())
                    );
                }
                let actions: Vec<_> = hits
                    .iter()
                    .filter(|h| {
                        matches!(
                            h.act,
                            controls::Act::Back
                                | controls::Act::Forward
                                | controls::Act::Up
                                | controls::Act::Search
                                | controls::Act::PathEdit
                                | controls::Act::SortCycle
                                | controls::Act::NewFolder
                                | controls::Act::ViewToggle
                                | controls::Act::ViewColumns
                                // BL4425 (design 4 Dec 17:39: "text view selectors compete with additional view icons"): the List/Grid switch and the Details (columns) button show only where the 4-segment pill does not: where it shows, the pill's segments and the view-mode button are the view controls
                                | controls::Act::SetView(_)
                                | controls::Act::ToggleCompact
                                | controls::Act::ViewCycle
                        )
                    })
                    .collect();
                assert!(actions.len() >= 7);
                for h in actions {
                    assert!(h.x >= layout::buttons_inset() as i32 && h.x + h.w <= width as i32);
                    assert!(h.y >= 0 && h.y + h.h <= 36 && h.h >= 28);
                    let actual = controls::at(h.x + h.w / 2, h.y + h.h / 2).unwrap();
                    assert!(
                        actual == h.act
                            || matches!(
                                (&h.act, &actual),
                                (controls::Act::PathEdit, controls::Act::Crumb(_))
                            )
                    );
                }
                // The shared header retains an empty drag interval after the
                // compositor's buttons; the file row uses its painted origin.
                assert!(controls::at(layout::buttons_inset() as i32 + 4, 14).is_none());
                let row_y = first.ceil() as i32 + 10;
                assert_eq!(
                    content.drag_entry_at(
                        layout::sidebar_w() as i32 + 100,
                        row_y,
                        (0, 0, 0),
                        model.entries().len()
                    ),
                    Some(0)
                );
                for row in 0..2 {
                    for offset in 0..view::LIST_ROW_H {
                        let y = content_top(&model)
                            + view::LIST_HEADER_H
                            + row * view::LIST_ROW_H
                            + offset;
                        assert_eq!(
                            content.drag_entry_at(
                                layout::sidebar_w() as i32 + 100,
                                y,
                                (0, 0, 0),
                                model.entries().len()
                            ),
                            Some(row as usize),
                            "every pixel of the file row follows its painted viewport"
                        );
                    }
                }
                let mut sidebar = Sidebar::new();
                let mut toolbar = toolbar;
                assert!(dispatch_click(
                    &mut model,
                    &mut sidebar,
                    &mut toolbar,
                    &mut content,
                    layout::sidebar_w() as i32 + 100,
                    row_y,
                    (width, 480),
                    false
                ));
                assert_eq!(model.selected_index(), Some(0));
                if width == 960 && scale == 1.0 {
                    if let Ok(directory) = std::env::var("BL1245_EVIDENCE_DIR") {
                        let directory = std::path::Path::new(&directory);
                        std::fs::create_dir_all(directory).unwrap();
                        let rgb: Vec<u8> = frame
                            .pixels()
                            .iter()
                            .flat_map(|&p| sankasi_toolkit::render::u32_to_rgb(p))
                            .collect();
                        image::save_buffer(
                            directory.join(if theme.dark {
                                "files-dark.png"
                            } else {
                                "files-light.png"
                            }),
                            &rgb,
                            960,
                            480,
                            image::ColorType::Rgb8,
                        )
                        .unwrap();
                        save_composed(&frame, &theme, directory);
                    }
                }
            }
        }
    }
    layout::set_unified(false);
    layout::set_window_w(0);
}

fn save_composed(frame: &Renderer, theme: &Theme, directory: &std::path::Path) {
    use sankasi_compositor::{
        ssd,
        state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, WindowId},
        windows,
    };
    let (width, height) = frame.size();
    let mut desktop = CompositorState::new(OutputConfig {
        physical_size: (width + 64, height + 64),
        ..Default::default()
    });
    desktop.windows_dark = theme.dark;
    desktop.active_theme.id = if theme.dark {
        "obsidian-black"
    } else {
        "sankasi-silver"
    }
    .into();
    desktop.display_modes.reduced_motion = true;
    let id = WindowId(1245);
    windows::add_window(
        &mut desktop,
        id,
        "Files".into(),
        Rect {
            x: 32,
            y: 32,
            width,
            height,
        },
        "bl1245.evidence".into(),
    );
    desktop.motion.active.clear();
    let window = desktop.windows.get_mut(&id).unwrap();
    window.chrome = false;
    window.unified_title = Some(72);
    window.focused = true;
    window.focus_t = None;
    window.client_pixels = Some(ClientBufferPixels {
        width,
        height,
        scale: 1,
        pixels: frame
            .pixels()
            .iter()
            .flat_map(|&p| {
                let [r, g, b] = sankasi_toolkit::render::u32_to_rgb(p);
                [r, g, b, 255]
            })
            .collect(),
    });
    let mut pixels = [13, 17, 27, 255].repeat(((width + 64) * (height + 64)) as usize);
    let previous = ssd::buttons_left();
    ssd::set_buttons_left(true);
    windows::motion::draw_windows(&mut pixels, width + 64, height + 64, &desktop, 1, true);
    ssd::set_buttons_left(previous);
    image::save_buffer(
        directory.join(if theme.dark {
            "files-dark-composed.png"
        } else {
            "files-light-composed.png"
        }),
        &pixels,
        width + 64,
        height + 64,
        image::ColorType::Rgba8,
    )
    .unwrap();
}

#[test]
fn bl1245_button_sides_and_sidebar_alpha_keep_the_shared_header_safe() {
    use sankasi_toolkit::titlebar::{Buttons, Side};
    let root = folder();
    let mut model = FileModel::new();
    model.navigate_to(root.path().join("Documents").to_str().unwrap());
    layout::set_unified(true);
    for side in [Side::Left, Side::Right] {
        layout::set_titlebar_buttons(Buttons {
            side,
            ..Default::default()
        });
        for theme in [Theme::dark(), Theme::light()] {
            for scale in [1.0, 1.25, 2.0] {
                let content = ContentView::new();
                let mut frame = paint(&model, &Toolbar::new(), &content, 640, scale, &theme);
                let reserved = if side == Side::Left { 0..72 } else { 568..640 };
                for x in reserved {
                    for y in 0..28 {
                        assert!(
                            controls::at(x, y).is_none(),
                            "nothing intercepts the compositor's buttons"
                        );
                    }
                }
                let focus = focusnav::FilesFocus::new();
                let tree = a11y_tree::tree(&model, &content, &focus, (640, 480), &crate::sidebar::Sidebar::new());
                let forward = tree
                    .nodes
                    .iter()
                    .find(|node| node.key == "Forward")
                    .unwrap();
                assert!(
                    !forward.enabled && forward.bounds.y < 36.0 && forward.bounds.h == 28.0,
                    "disabled navigation semantics follow the visible header"
                );
                let (stride, _) = frame.size_px();
                let end = frame.px(36) as usize * stride as usize;
                let header: Vec<_> = frame.pixels()[..end]
                    .iter()
                    .map(|p| p & 0x00ff_ffff)
                    .collect();
                vibrant::matte_sidebar(
                    &mut frame,
                    &theme,
                    &mut FontCache::new(13.0),
                    &mut sankasi_toolkit::icons::IconCache::new(),
                    &Sidebar::new(),
                );
                for (before, after) in header.iter().zip(&frame.pixels()[..end]) {
                    assert_eq!(
                        *before,
                        after & 0x00ff_ffff,
                        "sidebar frosting must not alter header pixels"
                    );
                    assert_eq!(after >> 24, 255, "the shared header stays opaque");
                }
                let below = frame.px(38) as usize * stride as usize + frame.px(2) as usize;
                assert_eq!(
                    frame.pixels()[below] >> 24,
                    0,
                    "sidebar frost starts below the header"
                );
            }
        }
    }
    layout::set_titlebar_buttons(Buttons::default());
    layout::set_unified(false);
    layout::set_window_w(0);
}

#[test]
fn bl1245_shared_header_actions_still_search_sort_and_navigate() {
    let root = folder();
    let path = root.path().join("Documents");
    let mut model = FileModel::new();
    model.navigate_to(root.path().to_str().unwrap());
    model.navigate_to(path.to_str().unwrap());
    let mut toolbar = Toolbar::new();
    let mut content = ContentView::new();
    let mut sidebar = Sidebar::new();
    layout::set_unified(true);
    for action in [
        controls::Act::Search,
        controls::Act::Sort(model::SortKey::Size),
        controls::Act::Up,
        controls::Act::Back,
    ] {
        let _frame = paint(&model, &toolbar, &content, 960, 1.0, &Theme::dark());
        let (x, y) = controls::centre_of(&action).expect("painted action");
        assert!(dispatch_click(
            &mut model,
            &mut sidebar,
            &mut toolbar,
            &mut content,
            x,
            y,
            (960, 480),
            false
        ));
        match action {
            controls::Act::Search => assert!(toolbar.search_active && model.chips_open),
            controls::Act::Sort(_) => assert_eq!(model.sort_key(), model::SortKey::Size),
            controls::Act::Up => {
                assert_eq!(model.current_path_str(), root.path().to_str().unwrap())
            }
            controls::Act::Back => assert_eq!(model.current_path_str(), path.to_str().unwrap()),
            _ => unreachable!(),
        }
    }
    layout::set_unified(false);
    layout::set_window_w(0);
}
