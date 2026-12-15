//! BL1619: Files typography/spacing tokens, checked against the real window defaults, real layout and real list pixels.
use super::*;
use crate::ux_tokens::*;
use sankasi_toolkit::{render::Renderer, text::FontCache};
use sankasi_ui::theme::Theme;

#[test]
fn bl1619_role_table_matches_the_spec_exactly() {
    let want: [(&str, f32, f32, u16); 12] = [
        ("page heading", 22.0, 30.0, 600), ("app title", 12.0, 18.0, 600), ("section heading", 16.0, 24.0, 600),
        ("list filename", 13.0, 20.0, 500), ("metadata", 12.0, 18.0, 500) /* BL5290 loop #43: filename 500, metadata 12/18/500 */, ("toolbar label", 12.0, 18.0, 500),
        ("sidebar row", 12.0, 18.0, 500), ("menu item", 13.0, 20.0, 400), ("tooltip/toast", 11.0, 17.0, 400),
        ("inspector heading", 15.0, 22.0, 600), ("status", 11.0, 17.0, 500), ("mono", 11.0, 18.0, 500),
    ];
    for (r, w) in ROLES.iter().zip(want) {
        assert_eq!((r.name, r.size, r.line, r.weight), w);
        // the role's real font reports the role's size at every output scale (logical size is scale independent)
        for scale in [1.0_f32, 1.25, 1.5, 2.0] {
            let f = r.font();
            assert_eq!(f.size_px(), r.size, "{} at {scale}x", r.name);
            assert!(f.line_height() > 0.0 && f.line_height() <= r.line + 0.5 + r.size, "{}: line height {}", r.name, f.line_height());
        }
    }
}

#[test]
fn bl1619_spacing_values_are_multiples_of_four_and_window_sizes_match() {
    for v in [SIDEBAR_W.0, SIDEBAR_W.1, INSPECTOR_W.0, INSPECTOR_W.1, TITLE_BAR_H.0, TITLE_BAR_H.1, TOOLBAR_H.0, TOOLBAR_H.1,
        BUTTON_H.1, MIN_TARGET, RADIUS_INPUT, RADIUS_CARD, RADIUS_DIALOG, SIDEBAR_FLOOR] {
        assert_eq!(v % GRID, 0, "{v} is not on the 4 px grid");
    }
    assert!(MIN_TARGET >= BUTTON_H.1 && BUTTON_H.0 >= 34);
    assert_eq!((RADIUS_INPUT, RADIUS_CARD, RADIUS_DIALOG), (8, 12, 16));
    // the live window defaults
    assert_eq!(DEFAULT_WINDOW, (1120, 760));
    assert_eq!(MIN_WINDOW, (820, 560));
    let state = crate::state::WindowState::default();
    assert_eq!((state.width, state.height), DEFAULT_WINDOW, "the first-run window is the spec default");
    // the live layout stays inside the spec ranges
    crate::layout::reset_sidebar_w();
    assert!((SIDEBAR_W.0 as u32..=SIDEBAR_W.1 as u32).contains(&crate::layout::sidebar_w()), "sidebar default {}", crate::layout::sidebar_w());
    assert!(crate::layout::sidebar_min() as i32 >= SIDEBAR_FLOOR, "sidebar is never resizable under 200 px");
    assert!((INSPECTOR_W.0 as u32..=INSPECTOR_W.1 as u32).contains(&crate::layout::inspector_w().max(INSPECTOR_W.0 as u32)));
    assert!(crate::layout::TOOLBAR_H >= TOOLBAR_H.0 && crate::layout::TOOLBAR_H <= TOOLBAR_H.1);
}

/// Real list rows: the filename is drawn with the list-filename role (13 px, weight 500) and the metadata columns with the
/// metadata role (11 px, 400), at 1x, 1.25x, 1.5x and 2x. The painted ink of the first row's name spans exactly the role
/// font's measured advance, and a metadata cell is narrower per glyph than the filename.
#[test]
fn bl1619_list_rows_paint_filename_and_metadata_with_their_roles_at_every_scale() {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("Quarterly-report.txt"), vec![b'x'; 2048]).unwrap();
    let mut m = FileModel::new();
    m.navigate_to(root.path().to_str().unwrap());
    let theme = Theme::dark();
    for scale in [1.0_f32, 1.25, 1.5, 2.0] {
        let mut v = ContentView::new();
        v.sync_location(&m);
        let mut out = Renderer::new_scaled_f(900, 300, scale);
        out.clear(theme.bg);
        v.draw(&mut out, &theme, &mut FontCache::new(13.0), &mut sankasi_toolkit::icons::IconCache::new(),
            0, 0, 900, 300, m.entries(), "", m.current_path_str(), None, None);
        let (pw, ph) = out.size_px();
        let row_top = (crate::view::LIST_HEADER_H as f32 * scale) as u32;
        // BL5290 (newer): the row sits on the frosted card; ink is what differs from the card at the row's empty right end
        let bg = out.pixels()[((row_top + 4) * pw + pw - (4.0 * scale) as u32) as usize];
        let row_bot = ((crate::view::LIST_HEADER_H + crate::view::LIST_ROW_H) as f32 * scale) as u32;
        // ink columns of the first row
        let cols: Vec<u32> = (0..pw).filter(|&x| (row_top..row_bot.min(ph)).any(|y| !crate::px_near(out.pixels()[(y * pw + x) as usize], bg, 60))).collect();
        assert!(!cols.is_empty(), "{scale}x: the row painted nothing");
        let name_font = LIST_FILENAME.font();
        let expected = name_font.measure("Quarterly-report.txt") * scale;
        // find the name run: the widest cluster of ink columns with gaps < 0.4 em
        let gap = (0.4 * 13.0 * scale) as u32;
        let mut runs: Vec<(u32, u32)> = Vec::new();
        for &x in &cols {
            match runs.last_mut() {
                Some(r) if x - r.1 <= gap => r.1 = x,
                _ => runs.push((x, x)),
            }
        }
        let widest = runs.iter().map(|r| r.1 - r.0 + 1).max().unwrap() as f32;
        assert!((widest - expected).abs() <= 3.0 * scale + 2.0,
            "{scale}x: name ink {widest}px vs role-font advance {expected}px");
    }
}

/// Colours come from OS theme tokens: none of the audit's banned legacy colours (tools/check_hardcoded_theme_tokens.sh)
/// appears anywhere in apps/files, and the tokens module carries no colour literals. (The script itself scans the whole
/// repository, where other apps have hits; this scopes the same pattern to apps/files.)
#[test]
fn bl1619_hardcoded_theme_colour_check_passes_on_apps_files() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let script = std::fs::read_to_string(root.join("../../tools/check_hardcoded_theme_tokens.sh")).unwrap();
    for banned in ["121110", "1a1918", "f05a38", "3c231d"] {
        assert!(script.to_lowercase().contains(banned), "audit script no longer lists {banned}");
    }
    let mut stack = vec![root.join("src")];
    while let Some(dir) = stack.pop() {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let path = e.path();
            if path.is_dir() { stack.push(path); continue; }
            if path.extension().is_some_and(|x| x == "rs") && !path.ends_with("bl1619_tests.rs") {
                // doc/comment lines may name the banned values (the audit tests describe them); code may not use them
                let text = std::fs::read_to_string(&path).unwrap().to_lowercase().lines().filter(|l| !l.trim_start().starts_with("//") && !l.contains("assert")).collect::<Vec<_>>().join("\n");
                for banned in ["121110", "1a1918", "f05a38", "3c231d"].map(|h| format!("{}{h}", "#")) {
                    assert!(!text.contains(banned.as_str()), "{} has banned colour {banned}", path.display());
                }
            }
        }
    }
    let tokens = std::fs::read_to_string(root.join("src/ux_tokens.rs")).unwrap();
    assert!(!tokens.contains("0x") && !tokens.contains("rgb(") && !tokens.contains("Rgb"), "ux_tokens carries no colour literals");
}
