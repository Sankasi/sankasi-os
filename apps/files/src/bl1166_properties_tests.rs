//! BL1166: a real selected file, the actual Properties modal and its pixels.
use crate::{
    a11y_tree, dialogs::ActiveDialog, focusnav::FilesFocus, model::FileModel, sidebar::Sidebar,
    toolbar::Toolbar, view::ContentView,
};
use sankasi_toolkit::{focus::Role, icons::IconCache, render::Renderer, text::FontCache};
use sankasi_ui::theme::Theme;
use std::{
    fs,
    os::unix::fs::{MetadataExt, PermissionsExt},
    process::Command,
    time::{Duration, UNIX_EPOCH},
};

#[test]
fn bl1166_real_file_properties_fields_are_visible_readable_and_match_live_metadata() {
    // Share the existing timezone-test lock: this test checks exact glyphs
    // across painting and semantic publication without changing process TZ.
    let _timezone = crate::view::format_modified_tests::TZ_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("report.txt");
    fs::write(&path, b"cached listing").unwrap();
    let mut model = FileModel::new();
    model.navigate_to(root.path().to_str().unwrap());
    model.select_index(0);
    // Change the file after listing it: Properties must refresh disk metadata.
    fs::write(&path, vec![b'x'; 8192]).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
    let modified = UNIX_EPOCH + Duration::from_secs(1_600_000_123);
    fs::File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_times(fs::FileTimes::new().set_modified(modified))
        .unwrap();
    model.open_properties();
    let Some(ActiveDialog::Properties(props)) = &model.active_dialog else {
        panic!("the selected file must open its real Properties dialog")
    };
    assert_eq!(props.size, fs::metadata(&path).unwrap().len());
    assert_eq!(props.modified, Some(modified));
    assert_eq!(fs::metadata(&path).unwrap().mode() & 0o777, 0o640);
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1.0, 1.25, 2.0] {
            let mut frame = Renderer::new_scaled_f(1120, 760, scale);
            let mut font = FontCache::new(13.0);
            let mut icons = IconCache::new();
            let content = ContentView::new();
            let mut focus = FilesFocus::new();
            crate::draw_frame(
                &mut frame,
                &theme,
                &mut font,
                &mut icons,
                &model,
                &Sidebar::new(),
                &Toolbar::new(),
                &content,
            );
            focus.sync();
            let tree = a11y_tree::tree(&model, &content, &focus, frame.size(), &crate::sidebar::Sidebar::new());
            for (key, expected) in [
                ("kind", "Text File"),
                ("size", "8,192 bytes (8 KB)"),
            ] {
                let field = tree
                    .nodes
                    .iter()
                    .find(|n| n.key == format!("property-{key}"))
                    .unwrap_or_else(|| panic!("Properties must expose its visible {key} field"));
                assert_eq!(field.role, Role::Label);
                assert_eq!(field.text.as_ref().unwrap().text, expected);
                assert!(
                    field.name.contains(expected),
                    "a screen reader must announce the value"
                );
                // BL2633: Kind is text_secondary, Size is text_primary (the body face)
                let colour = if key == "kind" { theme.token("text_secondary").unwrap_or(theme.token("mut").unwrap_or(theme.mut_)) } else { theme.token("text_primary").unwrap_or(theme.fg) };
                assert_value_pixels(&frame, &theme, &mut font, field, expected, colour);
            }
            // BL2633: the permission grid is announced as the mode string (its boxes are painted, not its letters)
            let perm = tree.nodes.iter().find(|n| n.key == "property-permissions").expect("the permission grid is announced");
            assert_eq!(perm.text.as_ref().unwrap().text, "rw-r----- (640)");
            let field = tree
                .nodes
                .iter()
                .find(|n| n.key == "property-modified")
                .expect("visible Modified field");
            let value = &field.text.as_ref().unwrap().text;
            // Parse the explicit numeric timezone, independently of the UI's
            // formatter or concurrent timezone tests in the process.
            let epoch = Command::new("date")
                .args(["--date", value, "+%s"])
                .output()
                .unwrap();
            assert!(
                epoch.status.success(),
                "precise modified date must include date, time and timezone: {value}"
            );
            assert_eq!(
                String::from_utf8(epoch.stdout).unwrap().trim(),
                "1600000123"
            );
            // BL2633: the dates are ISO 8601 in the mono role
            let mut mono = FontCache::for_role(sankasi_toolkit::typography::Role::Mono);
            assert_value_pixels(&frame, &theme, &mut mono, field, value, theme.token("text_primary").unwrap_or(theme.fg));
            assert_eq!(tree.window_title, "Properties - report.txt");
            if scale == 1.25 {
                let directory = std::env::temp_dir().join("dev-bl1166");
                fs::create_dir_all(&directory).unwrap();
                let mode = if theme.dark { "dark" } else { "light" };
                let rgb: Vec<_> = frame
                    .pixels()
                    .iter()
                    .flat_map(|&p| sankasi_toolkit::render::u32_to_rgb(p))
                    .collect();
                image::save_buffer(
                    directory.join(format!("{mode}.png")),
                    &rgb,
                    frame.size_px().0,
                    frame.size_px().1,
                    image::ColorType::Rgb8,
                )
                .unwrap();
            }
        }
    }
}
fn assert_value_pixels(
    frame: &Renderer,
    _theme: &Theme,
    font: &mut FontCache,
    field: &sankasi_a11y::Node,
    text: &str,
    colour: [u8; 3],
) {
    let mut expected = Renderer::new_scaled_f(frame.size().0, frame.size().1, frame.scale_f());
    let r = field.bounds;
    assert!(
        font.measure(text) + 8.0 < r.w,
        "fixture text must fit without ellipsis"
    );
    let background = frame.pixels()[(frame.px(r.y as i32) as u32 * frame.size_px().0
        + frame.px((r.x + r.w - 1.0) as i32) as u32) as usize];
    let background_rgb = sankasi_toolkit::render::u32_to_rgb(background);
    assert!(
        sankasi_ui::theme::contrast(colour, background_rgb) >= 4.5,
        "property values must be readable in both shipped themes"
    );
    expected.clear(background_rgb);
    assert!(
        r.x >= 0.0
            && r.y >= 0.0
            && r.x + r.w < frame.size().0 as f32
            && r.y + r.h < frame.size().1 as f32
    );
    sankasi_toolkit::text::draw_text_baseline(
        &mut expected,
        font,
        r.x as i32,
        r.y as i32 + font.ascent().round() as i32,
        text,
        colour,
    );
    let (pw, _) = frame.size_px();
    let mut ink = 0;
    for y in frame.px(r.y as i32)..frame.px((r.y + r.h) as i32) {
        for x in frame.px(r.x as i32)..frame.px((r.x + r.w) as i32) {
            let i = (y as u32 * pw + x as u32) as usize;
            assert_eq!(
                frame.pixels()[i],
                expected.pixels()[i],
                "actual Properties value glyphs differ for {text:?} at {x},{y}"
            );
            ink += usize::from(expected.pixels()[i] != background);
        }
    }
    assert!(ink > 20, "the expected field must actually paint text");
}

#[test]
fn bl1166_special_permissions_remain_accurate_after_the_permissions_tab_edits_them() {
    use crate::{
        controls::{self, Act},
        dialogs::{PermBit, PermScope, PropertiesTab},
    };
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("special.bin");
    fs::write(&path, b"fixture").unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o2750)).unwrap();
    assert_eq!(fs::metadata(&path).unwrap().mode() & 0o7777, 0o2750);
    let mut model = FileModel::new();
    model.navigate_to(root.path().to_str().unwrap());
    model.select_index(0);
    model.open_properties();
    let mut toolbar = Toolbar::new();
    let mut content = ContentView::new();
    let Some(ActiveDialog::Properties(props)) = &model.active_dialog else {
        panic!("real Properties dialog")
    };
    assert_eq!((&*props.permissions, &*props.octal), ("rwxr-s---", "2750"));
    controls::perform(
        &Act::PropPerm(PermScope::Other, PermBit::Read),
        &mut model,
        &mut toolbar,
        &mut content,
    );
    assert_eq!(
        fs::metadata(&path).unwrap().mode() & 0o7777,
        0o2754,
        "the actual checkbox action must apply chmod"
    );
    controls::perform(
        &Act::PropTab(PropertiesTab::General),
        &mut model,
        &mut toolbar,
        &mut content,
    );
    let theme = Theme::dark();
    let mut frame = Renderer::new(1120, 760);
    let mut font = FontCache::new(13.0);
    crate::draw_frame(
        &mut frame,
        &theme,
        &mut font,
        &mut IconCache::new(),
        &model,
        &Sidebar::new(),
        &toolbar,
        &content,
    );
    let mut focus = FilesFocus::new();
    focus.sync();
    let tree = a11y_tree::tree(&model, &content, &focus, frame.size(), &crate::sidebar::Sidebar::new());
    let field = tree
        .nodes
        .iter()
        .find(|n| n.key == "property-permissions")
        .unwrap();
    assert_eq!(field.text.as_ref().unwrap().text, "rwxr-sr-- (2754)");
    controls::perform(&Act::PropClose, &mut model, &mut toolbar, &mut content);
    assert!(model.active_dialog.is_none());
    crate::draw_frame(
        &mut frame,
        &theme,
        &mut font,
        &mut IconCache::new(),
        &model,
        &Sidebar::new(),
        &toolbar,
        &content,
    );
    focus.sync();
    let closed = a11y_tree::tree(&model, &content, &focus, frame.size(), &crate::sidebar::Sidebar::new());
    assert!(
        closed.nodes.iter().all(|n| !n.key.starts_with("property-")),
        "closed modal must not leave stale property fields"
    );
    assert_eq!(closed.window_title, "Files");
}

/// BL2633: a link shows its target, the timestamps are ISO 8601, the size is exact and human, Ctrl+I opens the dialog, and the folder size
/// the dialog computes matches `du -sb` within 1 %.
mod bl2633 {
    use crate::dialogs::{iso8601, Properties};
    use crate::model::Entry;
    use std::fs;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    fn entry_of(p: &std::path::Path) -> Entry {
        let m = fs::symlink_metadata(p).unwrap();
        Entry { name: p.file_name().unwrap().to_string_lossy().into_owned(), path: p.to_path_buf(), is_dir: m.is_dir(), size: m.len(), modified: SystemTime::now(), mime: String::new() }
    }

    #[test]
    fn a_symbolic_link_shows_its_target_and_a_plain_file_has_none() {
        let d = tempfile::tempdir().unwrap();
        fs::write(d.path().join("real.txt"), "hello").unwrap();
        std::os::unix::fs::symlink("real.txt", d.path().join("link")).unwrap();
        let p = Properties::from_entry(&entry_of(&d.path().join("link")));
        assert_eq!(p.link_target, Some(std::path::PathBuf::from("real.txt")), "the target as the link stores it");
        assert_eq!(Properties::from_entry(&entry_of(&d.path().join("real.txt"))).link_target, None);
    }

    #[test]
    fn timestamps_are_iso_8601_and_the_size_is_exact_and_human() {
        assert_eq!(iso8601(None), "");
        let t = UNIX_EPOCH + Duration::from_secs(1_800_000_000);
        let s = iso8601(Some(t));
        assert!(regex_like_iso(&s), "{s}");
        let d = tempfile::tempdir().unwrap();
        fs::write(d.path().join("f.bin"), vec![0u8; 1_234_567]).unwrap();
        let p = Properties::from_entry(&entry_of(&d.path().join("f.bin")));
        let (c, m, a) = p.timestamps_iso();
        assert!(regex_like_iso(&m) && regex_like_iso(&a) && (c.is_empty() || regex_like_iso(&c)), "{c} {m} {a}");
        assert!(p.size_label().starts_with("1,234,567 bytes ("), "{}", p.size_label());
    }

    fn regex_like_iso(s: &str) -> bool {
        // YYYY-MM-DDThh:mm:ss+hh:mm
        let b = s.as_bytes();
        s.len() == 25 && b[4] == b'-' && b[7] == b'-' && b[10] == b'T' && b[13] == b':' && b[16] == b':' && (b[19] == b'+' || b[19] == b'-') && b[22] == b':'
    }

    #[test]
    fn editing_the_name_renames_the_item_and_never_overwrites() {
        let d = tempfile::tempdir().unwrap();
        fs::write(d.path().join("old.txt"), "x").unwrap();
        fs::write(d.path().join("taken.txt"), "y").unwrap();
        let mut p = Properties::from_entry(&entry_of(&d.path().join("old.txt")));
        assert!(p.rename_to("a/b").is_err() && p.rename_to("  ").is_err() && p.rename_to("..").is_err());
        assert!(p.rename_to("taken.txt").unwrap_err().contains("already exists"));
        assert_eq!(fs::read_to_string(d.path().join("taken.txt")).unwrap(), "y", "the other file is untouched");
        let to = p.rename_to("new.txt").unwrap();
        assert_eq!(to, d.path().join("new.txt"));
        assert!(!d.path().join("old.txt").exists() && d.path().join("new.txt").exists());
        assert_eq!((p.name.as_str(), p.path.as_path()), ("new.txt", to.as_path()), "the dialog shows the new name");
    }

    #[test]
    fn ctrl_i_is_the_properties_chord() {
        use crate::shortcuts::Command;
        let c = Command::Properties.default_chord();
        assert!(c.ctrl && !c.alt && !c.shift && c == crate::shortcuts::Chord::parse("Ctrl+I").unwrap());
        assert!(Command::ALL.contains(&Command::Properties));
    }

    #[test]
    fn the_folder_size_matches_du_within_one_percent() {
        let d = tempfile::tempdir().unwrap();
        for i in 0..30 {
            let sub = d.path().join(format!("s{}", i % 5));
            fs::create_dir_all(&sub).unwrap();
            fs::write(sub.join(format!("f{i}.bin")), vec![1u8; 100_000 + i * 1337]).unwrap();
        }
        let out = std::process::Command::new("du").args(["-sb", "--apparent-size"]).arg(d.path()).output().unwrap();
        let du: u64 = String::from_utf8_lossy(&out.stdout).split_whitespace().next().unwrap().parse().unwrap();
        let ours = crate::archive_job::tree_bytes(d.path());
        let diff = du.abs_diff(ours) as f64 / du as f64;
        assert!(diff < 0.01, "du -sb says {du}, the walk says {ours} ({:.2} % apart)", diff * 100.0);
    }
}
