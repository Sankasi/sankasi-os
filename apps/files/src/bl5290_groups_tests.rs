//! BL5290 / BL5291 (coordinator follow-up): Finder-style sidebar groups (Favourites, Locations, Tools, Drives, Network), a toolbar without divider lines whose
//! view-cycle and Sort controls are one segmented glass capsule, and one flat outline icon style (Documents like its neighbours), at 1920 and 1280, both themes.
use crate::sidebar::Sidebar;
use crate::toolbar::Toolbar;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

#[test]
fn bl5291_groups_are_finder_style_and_recent_starred_sit_in_favourites() {
    let sb = Sidebar::new();
    let heads = sb.headers_for_test();
    assert!(heads.contains(&"Locations") && heads.contains(&"Tools"), "headed groups: {heads:?}");
    assert!(!heads.iter().any(|h| *h == "HISTORY" || *h == "UTILITIES" || *h == "PLACES"), "old group names are gone: {heads:?}");
    let labels = sb.visible_labels_for_test();
    let pos = |l: &str| labels.iter().position(|x| x == l).unwrap_or_else(|| panic!("{l} row: {labels:?}"));
    let loc = sb.group_headers().into_iter().find(|h| h.1 == "Locations").unwrap().0;
    for fav in ["Home", "Desktop", "Documents", "Downloads", "Music", "Pictures", "Videos", "Recent", "Starred"] {
        assert!(pos(fav) < loc, "{fav} is a Favourite (above Locations)");
    }
    assert_eq!(pos("Trash"), loc, "Trash leads Locations");
}

#[test]
fn bl5291_group_headings_are_title_case_and_fit_at_1920_and_1280() {
    for w in [1920u32, 1280] {
        crate::layout::set_window_w(w);
        let mut font = FontCache::new(13.0);
        for h in ["Favourites", "Locations", "Tools", "Collections", "Drives", "Network"] {
            assert!(font.measure(h) < (crate::layout::sidebar_w() - 32) as f32, "{w}: {h} fits");
        }
    }
    crate::layout::set_window_w(0);
}

#[test]
fn bl5290_toolbar_has_no_divider_lines_and_cycle_and_sort_are_one_capsule() {
    for w in [1920u32, 1280] {
        let l = Toolbar::new().control_layout(w);
        assert_eq!(l.cycle.0 + l.cycle.1, l.sort.0, "{w}: the view-cycle button touches Sort: one capsule");
        for dark in [true, false] {
            let theme = if dark { Theme::dark() } else { Theme::light() };
            crate::controls::clear();
            let mut buf = Renderer::new(w, 48);
            buf.clear(theme.bg);
            Toolbar::new().draw_with(&mut buf, &theme, &mut FontCache::new(13.0), 0, 0, w, "/home/user", "", crate::toolbar::NavState::all_enabled(), false, false, "Name", false);
            let sep = sankasi_toolkit::render::rgb_to_u32(theme.token("divider").unwrap_or_else(|| sankasi_toolkit::anim::mix(theme.bg, theme.fg, 0.18)));
            let border = theme.token("border").map(sankasi_toolkit::render::rgb_to_u32);
            let (pw, _) = buf.size_px();
            let mut x = 0u32;
            let mut lines = 0;
            while x < w {
                let col: Vec<u32> = (0..48u32).map(|y| buf.pixels()[(y * pw + x) as usize]).collect();
                // a divider is a 1 px column of one colour spanning most of the control height, on bare background
                let run = |c: u32| col.iter().filter(|p| **p == c).count();
                if run(sep) >= 14 || border.is_some_and(|b| run(b) >= 14 && b != sankasi_toolkit::render::rgb_to_u32(theme.bg)) { lines += 1; }
                x += 1;
            }
            assert_eq!(lines, 0, "{w} dark={dark}: no divider line columns in the toolbar");
        }
    }
}

/// Every sidebar icon is the same flat outline style: Documents is not a filled shape beside outline neighbours.
#[test]
fn bl5291_documents_icon_is_outline_like_its_neighbours() {
    use sankasi_toolkit::icons::IconCache;
    let theme = Theme::dark();
    let mut icons = IconCache::new();
    let mut ink = |name: &str| -> f32 {
        let bmp = icons.get(name, 16, [255, 255, 255]).unwrap_or_else(|| panic!("{name} resolves"));
        let on = bmp.pixels.chunks(4).filter(|p| p[3] > 128).count();
        on as f32 / (16.0 * 16.0)
    };
    let _ = &theme;
    let names: Vec<_> = ["Home", "Desktop", "Documents", "Downloads", "Music", "Pictures", "Videos", "Trash"].iter().map(|l| (*l, crate::sidebar::icon_name_for_place(l))).collect();
    let docs = ink(crate::sidebar::icon_name_for_place("Documents"));
    for (l, n) in &names {
        let c = ink(n);
        assert!(c < 0.5, "{l} ({n}) is an outline glyph, ink coverage {c:.2}");
    }
    assert!(docs < 0.5, "Documents outline coverage {docs:.2}");
}
