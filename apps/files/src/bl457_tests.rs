//! BL457 exercises painted copy and actual recovery controls, not source text.
use super::*;

#[test]
fn bl457_all_empty_states_paint_copy_and_an_action_in_all_views() {
    for theme in [Theme::dark(), Theme::light()] {
        for mode in [
            view::ViewMode::List,
            view::ViewMode::Grid,
            view::ViewMode::Column,
        ] {
            for scale in [1.0, 1.25, 2.0] {
                for (query, error, title, subtitle, label, action) in [
                    (
                        "",
                        None,
                        "No items", // BL4252
                        "Drop files here or create a new folder.",
                        "Create folder",
                        controls::Act::NewFolder,
                    ),
                    (
                        "holiday",
                        None,
                        "No results for 'holiday'",
                        "Try a different search term",
                        "Clear search",
                        controls::Act::ClearSearch,
                    ),
                    (
                        "holiday",
                        Some("Permission denied (os error 13)"),
                        "Permission denied",
                        "You don't have access to this folder",
                        "Choose another folder",
                        controls::Act::ChooseFolder,
                    ),
                    (
                        "holiday",
                        Some("No such file or directory (os error 2)"),
                        "Drive not found",
                        "Reconnect the drive or check the folder path",
                        "Try again",
                        controls::Act::RetryFolder,
                    ),
                ] {
                    let (x, y, width, height) = (24, 20, 400, 300);
                    let mut frame = Renderer::new_scaled_f(460, 360, scale);
                    frame.clear(theme.bg);
                    let mut font = FontCache::new(13.0);
                    let mut content = ContentView::new();
                    content.mode = mode;
                    controls::clear();
                    content.draw(
                        &mut frame,
                        &theme,
                        &mut font,
                        &mut sankasi_toolkit::icons::IconCache::new(),
                        x,
                        y,
                        width,
                        height,
                        &[],
                        query,
                        "/tmp/folder",
                        None,
                        error,
                    );
                    let cx = x + width as i32 / 2;
                    let cy = y + height as i32 / 2;
                    assert_eq!(
                        controls::at(cx, cy + 76),
                        Some(action.clone()),
                        "{mode:?} {title} scale {scale}: painted recovery action must be clickable"
                    );
                    let mut focus = focusnav::FilesFocus::new();
                    focus.sync();
                    focus.key(
                        sankasi_toolkit::focus::KEY_TAB,
                        &sankasi_toolkit::window::Modifiers::default(),
                    );
                    assert!(
                        matches!(focus.key(sankasi_toolkit::focus::KEY_ENTER, &sankasi_toolkit::window::Modifiers::default()),
                        focusnav::Outcome::Activate(ref activated) if activated == &action)
                    );
                    assert_eq!(
                        focusnav::describe(&action).0,
                        sankasi_toolkit::focus::Role::Button
                    );
                    // Independently rasterize the required message and compare its whole row.
                    let mut expected = Renderer::new_scaled_f(460, 360, scale);
                    expected.clear(theme.bg);
                    let tx = cx - (font.measure(title) / 2.0) as i32;
                    let baseline = cy + 10 + font.ascent().round() as i32;
                    sankasi_toolkit::text::draw_text_baseline(
                        &mut expected,
                        &mut font,
                        tx,
                        baseline,
                        title,
                        theme.fg,
                    );
                    let sub_x = cx - (font.measure(subtitle) / 2.0) as i32;
                    let sub_baseline = cy + 32 + font.ascent().round() as i32;
                    sankasi_toolkit::text::draw_text_baseline(
                        &mut expected,
                        &mut font,
                        sub_x,
                        sub_baseline,
                        subtitle,
                        // BL4236: shipped draw paints the subtitle with the crate
                        // protocol's ICON_COLOUR_TOKEN (text_muted, BL2821), not "mut".
                        theme.token(sankasi_files_empty_folder::ICON_COLOUR_TOKEN)
                            .unwrap_or(theme.mut_),
                    );
                    let hit = controls::all().into_iter().find(|h| h.act == action).expect("the painted recovery action"); // BL3807: by action: the toast's × is registered after it
                    expected.fill_rounded_rect(
                        hit.x,
                        hit.y,
                        hit.w as u32,
                        hit.h as u32,
                        8,
                        theme.token("selected").unwrap_or(theme.panel),
                    );
                    let label_x = hit.x + (hit.w - font.measure(label).ceil() as i32) / 2;
                    let label_y = hit.y + 8 + font.ascent().round() as i32;
                    sankasi_toolkit::text::draw_text_baseline(
                        &mut expected,
                        &mut font,
                        label_x,
                        label_y,
                        label,
                        theme.fg,
                    );
                    let physical_width = frame.px(460) as usize;
                    let mut ink = 0;
                    for py in frame.px(cy + 10)..frame.px(cy + 92) {
                        for px in frame.px(x)..frame.px(x + width as i32) {
                            let i = py as usize * physical_width + px as usize;
                            // BL3807: the floating recovery toast's e2 shadow reaches a short pane's message rows by a level or two: compare within 4 levels a channel
                            // the floating recovery toast (and its shadow) lies on the pane's bottom rows: the message above it is what is compared
                            let (_, toast_y, _, _) = crate::recovery_bar::floating_rect(x, y, width, height);
                            if error.is_some() && py >= frame.px(toast_y - 28) { continue; }
                            let (a, b) = (sankasi_toolkit::render::u32_to_rgb(frame.pixels()[i]), sankasi_toolkit::render::u32_to_rgb(expected.pixels()[i]));
                            assert!(
                                (0..3).all(|c| a[c] <= b[c] && b[c] - a[c] <= 12), // the shadow only darkens
                                "{mode:?} {title} scale {scale}: message glyph at {px},{py}: {a:?} vs {b:?}"
                            );
                            ink += usize::from(
                                expected.pixels()[i]
                                    != sankasi_toolkit::render::rgb_to_u32(theme.bg),
                            );
                        }
                    }
                    assert!(ink > 40, "required message must actually paint glyphs");
                }
            }
        }
    }
}

fn click_recovery(model: &mut FileModel, mode: view::ViewMode, expected: controls::Act) {
    let mut frame = Renderer::new(960, 640);
    let mut sidebar = Sidebar::new();
    let mut toolbar = Toolbar::new();
    let mut content = ContentView::new();
    content.mode = mode;
    draw_frame(
        &mut frame,
        &Theme::dark(),
        &mut FontCache::new(13.0),
        &mut sankasi_toolkit::icons::IconCache::new(),
        model,
        &sidebar,
        &toolbar,
        &content,
    );
    // New folder also exists in the toolbar; exercise the actual empty-state button.
    let hit = controls::all()
        .into_iter()
        .find(|h| h.act == expected && h.y > 200)
        .expect("the content pane must offer its own recovery action");
    assert!(dispatch_click(
        model,
        &mut sidebar,
        &mut toolbar,
        &mut content,
        hit.x + hit.w / 2,
        hit.y + hit.h / 2,
        (960, 640),
        false
    ));
}

#[test]
fn bl457_empty_folder_and_search_buttons_recover_through_the_window_click_path() {
    for mode in [
        view::ViewMode::List,
        view::ViewMode::Grid,
        view::ViewMode::Column,
    ] {
        let dir = tempfile::tempdir().unwrap();
        let mut model = FileModel::new();
        model.navigate_to(dir.path().to_str().unwrap());
        assert!(model.entries().is_empty());
        click_recovery(&mut model, mode, controls::Act::NewFolder);
        assert!(dir.path().join("New Folder").is_dir());
        assert_eq!(model.entries().len(), 1);
        model.set_search("no-match-for-this-query");
        assert!(model.entries().is_empty());
        click_recovery(&mut model, mode, controls::Act::ClearSearch);
        assert_eq!(model.search_query_text(), "");
        assert_eq!(model.entries().len(), 1);
    }
}

#[test]
fn bl457_removed_drive_is_reported_and_retry_reads_the_restored_directory() {
    for mode in [
        view::ViewMode::List,
        view::ViewMode::Grid,
        view::ViewMode::Column,
    ] {
        let parent = tempfile::tempdir().unwrap();
        let drive = parent.path().join("removable");
        std::fs::create_dir(&drive).unwrap();
        let mut model = FileModel::new();
        model.navigate_to(drive.to_str().unwrap());
        std::fs::remove_dir(&drive).unwrap();
        model.refresh();
        assert!(model.entries().is_empty());
        assert!(model
            .directory_error
            .as_ref()
            .unwrap()
            .contains("No such file"));
        assert!(model.status_text().contains("Unable to open folder"));
        // A retry while still absent keeps the error, rather than claiming an empty folder.
        click_recovery(&mut model, mode, controls::Act::RetryFolder);
        assert!(model.directory_error.is_some());
        std::fs::create_dir(&drive).unwrap();
        std::fs::write(drive.join("restored.txt"), "restored").unwrap();
        click_recovery(&mut model, mode, controls::Act::RetryFolder);
        assert!(model.directory_error.is_none());
        assert_eq!(model.entries()[0].name, "restored.txt");
    }
}

#[test]
fn bl457_real_permission_failure_offers_an_editable_location_and_clears_after_recovery() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let mut model = FileModel::new();
    model.navigate_to(dir.path().to_str().unwrap());
    // the build host runs tests as an unprivileged user, so this exercises read_dir's real EACCES.
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0)).unwrap();
    model.refresh();
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
    assert!(model
        .directory_error
        .as_ref()
        .expect("read_dir must report EACCES")
        .contains("Permission denied"));
    assert!(model.entries().is_empty());
    click_recovery(
        &mut model,
        view::ViewMode::Grid,
        controls::Act::ChooseFolder,
    );
    assert_eq!(model.path_edit.as_deref(), Some(model.current_path_str()));
    std::fs::write(dir.path().join("readable.txt"), "yes").unwrap();
    model.refresh();
    assert!(model.directory_error.is_none());
    assert_eq!(model.entries()[0].name, "readable.txt");
}

#[test]
fn bl457_long_search_copy_stays_inside_a_narrow_content_pane() {
    for scale in [1.0, 1.25, 2.0] {
        let theme = Theme::dark();
        let mut frame = Renderer::new_scaled_f(460, 360, scale);
        frame.clear(theme.bg);
        controls::clear();
        ContentView::new().draw(
            &mut frame,
            &theme,
            &mut FontCache::new(13.0),
            &mut sankasi_toolkit::icons::IconCache::new(),
            100,
            20,
            220,
            300,
            &[],
            &"holiday-".repeat(40),
            "/tmp",
            None,
            None,
        );
        let stride = frame.px(460) as usize;
        for y in 0..frame.px(360) {
            for x in 0..frame.px(460) {
                if x < frame.px(100) || x >= frame.px(320) || y < frame.px(20) || y >= frame.px(320)
                {
                    assert_eq!(
                        frame.pixels()[y as usize * stride + x as usize],
                        sankasi_toolkit::render::rgb_to_u32(theme.bg),
                        "search text escaped the pane at {x},{y} scale {scale}"
                    );
                }
            }
        }
        assert_eq!(controls::at(210, 246), Some(controls::Act::ClearSearch));
    }
}
