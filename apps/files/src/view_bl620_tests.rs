use super::*;
use crate::{
    controls::{self, Act},
    model::FileModel,
    toolbar::Toolbar,
};

fn render(model: &FileModel, height: u32) -> Act {
    controls::clear();
    let mut buf = Renderer::new(420, height);
    ContentView::new().draw(
        &mut buf,
        &Theme::dark(),
        &mut FontCache::new(13.0),
        &mut IconCache::new(),
        0,
        0,
        420,
        height,
        model.entries(),
        model.search_query_text(),
        model.current_path_str(),
        None,
        model.directory_error.as_deref(),
    );
    // BL3807: the recovery toast of an error carries its own × (DismissToast); it is not the pane's recovery action
    let hits: Vec<_> = controls::all().into_iter().filter(|h| h.act != Act::DismissToast).collect();
    assert_eq!(hits.len(), 1, "empty state must offer recovery");
    let hit = &hits[0];
    controls::at(hit.x + hit.w / 2, hit.y + hit.h / 2).unwrap()
}

#[test]
fn bl620_healthy_network_folders_and_search_are_not_disconnected() {
    for path in [
        "sftp://server/folder",
        "smb://server/share",
        "/run/user/1000/gvfs/smb-share:server=x",
    ] {
        assert_eq!(
            EmptyState::for_content("", path, None).title,
            "No items"
        );
        assert_eq!(
            EmptyState::for_content("photo", path, None).action,
            Act::ClearSearch
        );
        assert_eq!(
            EmptyState::for_content("", path, Some("Permission denied")).action,
            Act::ChooseFolder
        );
    }
}

#[test]
fn bl620_real_folder_creation_and_search_recover_through_drawn_buttons() {
    let root = std::path::PathBuf::from(crate::tenv::var("HOME").unwrap()).join("bl620-empty");
    std::fs::create_dir_all(&root).unwrap();
    let mut model = FileModel::new();
    model.navigate_to(root.to_str().unwrap());
    let mut toolbar = Toolbar::new();
    let mut view = ContentView::new();
    let act = render(&model, 140);
    assert_eq!(act, Act::NewFolder);
    controls::perform(&act, &mut model, &mut toolbar, &mut view);
    assert!(root.join("New Folder").is_dir());
    model.set_search("no-matching-file");
    assert!(model.entries().is_empty());
    let act = render(&model, 140);
    assert_eq!(act, Act::ClearSearch);
    controls::perform(&act, &mut model, &mut toolbar, &mut view);
    assert_eq!(model.entries().len(), 1);
}

#[test]
fn bl620_native_network_read_failure_and_retry_use_real_filesystem() {
    for protocol in ["sshfs", "smb"] {
        let root = std::path::PathBuf::from(crate::tenv::var("HOME").unwrap())
            .join(".local/share/sankasi-files")
            .join(protocol)
            .join("bl620-server/folder");
        std::fs::create_dir_all(&root).unwrap();
        let mut model = FileModel::new();
        model.navigate_to(root.to_str().unwrap());
        assert_eq!(
            EmptyState::for_content("", model.current_path_str(), None).action,
            Act::NewFolder
        );
        std::fs::remove_dir(&root).unwrap();
        model.refresh();
        assert!(model.directory_error.is_some());
        let state = EmptyState::for_content(
            "",
            model.current_path_str(),
            model.directory_error.as_deref(),
        );
        assert_eq!(state.title, "Connection lost");
        assert!(state.is_network);
        let act = render(&model, 300);
        assert_eq!(act, Act::RetryFolder);
        std::fs::create_dir(&root).unwrap();
        std::fs::write(root.join("report.txt"), b"reconnected").unwrap();
        controls::perform(
            &act,
            &mut model,
            &mut Toolbar::new(),
            &mut ContentView::new(),
        );
        assert!(model.directory_error.is_none());
        assert_eq!(model.entries().len(), 1);
    }
}

#[test]
fn bl620_empty_panes_keep_paint_and_recovery_inside_bounds() {
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1.0_f32, 1.25, 2.0] {
            for width in [220, 640] {
                for height in [8, 20, 32, 60, 80, 104, 140, 176, 300] {
                    for mode in [ViewMode::List, ViewMode::Grid, ViewMode::Column] {
                        for (query, path, error, expected) in [
                            ("", "/tmp", None, Act::NewFolder),
                            ("missing", "/tmp", None, Act::ClearSearch),
                            (
                                "",
                                "sftp://server/folder",
                                Some("Host is down"),
                                Act::RetryFolder,
                            ),
                        ] {
                            let mut buf = Renderer::new_scaled_f(width + 26, height + 38, scale);
                            let bg = [9, 17, 23];
                            buf.clear(bg);
                            controls::clear();
                            let mut view = ContentView::new();
                            view.mode = mode;
                            view.draw(
                                &mut buf,
                                &theme,
                                &mut FontCache::new(13.0),
                                &mut IconCache::new(),
                                13,
                                19,
                                width,
                                height,
                                &[],
                                query,
                                path,
                                None,
                                error,
                            );
                            let hits: Vec<_> = controls::all().into_iter().filter(|h| h.act != Act::DismissToast).collect();
                            assert_eq!(
                                hits.len(),
                                usize::from(height >= 32),
                                "recovery in {width}x{height}"
                            );
                            if let Some(hit) = hits.first() {
                                assert_eq!(hit.act, expected);
                                assert!(
                                    hit.x >= 13
                                        && hit.y >= 19
                                        && hit.x + hit.w <= 13 + width as i32
                                        && hit.y + hit.h <= 19 + height as i32
                                );
                            }
                            let (bw, _) = buf.size_px();
                            for (index, pixel) in buf.pixels().iter().enumerate() {
                                if *pixel == sankasi_toolkit::render::rgb_to_u32(bg) {
                                    continue;
                                }
                                let x = (index % bw as usize) as i32;
                                let y = (index / bw as usize) as i32;
                                assert!(
                                    x >= buf.px(13)
                                        && x < buf.px(13 + width as i32)
                                        && y >= buf.px(19)
                                        && y < buf.px(19 + height as i32),
                                    "paint outside {width}x{height} at scale {scale}: {x},{y}"
                                );
                            }
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn bl620_dedicated_illustrations_copy_and_keyboard_recovery() {
    for (theme_name, theme) in [("dark", Theme::dark()), ("light", Theme::light())] {
        let mut masks = Vec::new();
        for (name, query, path, error, title, subtitle, action) in [
            (
                "folder",
                "",
                "/tmp",
                None,
                "No items",
                "Drop files here or create a new folder.",
                Act::NewFolder,
            ),
            (
                "search",
                "holiday",
                "/tmp",
                None,
                "No results for 'holiday'",
                "Try a different search term",
                Act::ClearSearch,
            ),
            (
                "network",
                "",
                "sftp://server/folder",
                Some("Host is down"),
                "Connection lost",
                "The network location is unreachable",
                Act::RetryFolder,
            ),
        ] {
            let state = EmptyState::for_content(query, path, error);
            assert_eq!(state.title, title);
            assert_eq!(state.subtitle, subtitle);
            let mut buf = Renderer::new(640, 300);
            buf.clear(theme.bg);
            controls::clear();
            ContentView::new().draw(
                &mut buf,
                &theme,
                &mut FontCache::new(13.0),
                &mut IconCache::new(),
                0,
                0,
                640,
                300,
                &[],
                query,
                path,
                None,
                error,
            );
            let top = EmptyLayout::new(0, 640, 300).icon_top.unwrap();
            let bg = sankasi_toolkit::render::rgb_to_u32(theme.bg);
            let mask: Vec<bool> = (top..top + 48)
                .flat_map(|y| (296..344).map(move |x| (x, y)))
                .map(|(x, y)| buf.pixels()[(y * 640 + x) as usize] != bg)
                .collect();
            assert!(
                mask.iter().filter(|p| **p).count() > 100,
                "missing {name} illustration"
            );
            assert!(
                masks.iter().all(|prior| prior != &mask),
                "illustrations must be distinct"
            );
            masks.push(mask);
            let mut focus = crate::focusnav::FilesFocus::new();
            focus.sync();
            assert!(matches!(
                focus.key(sankasi_toolkit::focus::KEY_TAB, &Default::default()),
                crate::focusnav::Outcome::Redraw
            ));
            assert!(
                matches!(focus.key(sankasi_toolkit::focus::KEY_ENTER, &Default::default()), crate::focusnav::Outcome::Activate(ref act) if *act == action)
            );
            if let Ok(dir) = std::env::var("SANKASI_BL620_REVIEW_DIR") {
                std::fs::create_dir_all(&dir).unwrap();
                let file = std::fs::File::create(
                    std::path::Path::new(&dir).join(format!("{name}-{theme_name}.png")),
                )
                .unwrap();
                let mut encoder = png::Encoder::new(file, 640, 300);
                encoder.set_color(png::ColorType::Rgb);
                encoder.set_depth(png::BitDepth::Eight);
                let mut writer = encoder.write_header().unwrap();
                let rgb: Vec<u8> = buf
                    .pixels()
                    .iter()
                    .flat_map(|p| [(*p >> 16) as u8, (*p >> 8) as u8, *p as u8])
                    .collect();
                writer.write_image_data(&rgb).unwrap();
            }
        }
    }
}
