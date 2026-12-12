//! BL5290 / BL5291 (loop #13, Files 2/5): the footer shares the list metadata's foreground system (light on the dark theme), the selected sidebar row is
//! a real capsule rather than a 16 px strip, and no sidebar label, toolbar control or list-header cell overlaps another at 1920 and 1280, in both themes.
use crate::model::FileModel;
use crate::sidebar::Sidebar;
use crate::toolbar::Toolbar;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::{contrast, Theme};

fn lum(c: [u8; 3]) -> f32 {
    0.2126 * c[0] as f32 + 0.7152 * c[1] as f32 + 0.0722 * c[2] as f32
}

#[test]
fn bl5290_footer_ink_is_the_metadata_ink_light_in_dark_and_readable_in_both() {
    let dark = Theme::dark();
    let ink = crate::status_ink(&dark);
    assert!(lum(ink) > 150.0, "dark footer ink is light, not black: {ink:?}");
    assert_eq!(ink, crate::view::secondary_text(&dark), "one foreground system for metadata and footer");
    assert!(contrast(ink, crate::view::card_tint_worst_case(&dark)) >= 4.5, "dark footer ink holds 4.5:1 on the dark glass");
    let light = Theme::light();
    assert!(contrast(crate::status_ink(&light), [247, 248, 249]) >= 4.5, "light footer ink holds 4.5:1");
}

#[test]
fn bl5290_the_rendered_footer_is_light_ink_in_dark_and_dark_ink_in_light() {
    for (w, h) in [(1920u32, 1080u32), (1280, 800)] {
        for dark in [true, false] {
            let theme = if dark { Theme::dark() } else { Theme::light() };
            let mut model = FileModel::new();
            model.load_home();
            let mut buf = Renderer::new(w, h);
            buf.clear(theme.bg);
            crate::draw_frame(&mut buf, &theme, &mut FontCache::new(13.0), &mut sankasi_toolkit::icons::IconCache::new(), &model, &Sidebar::new(), &Toolbar::new(), &crate::view::ContentView::new());
            let px = |x: u32, y: u32| sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(y * w + x) as usize]);
            let (mut hi, mut lo) = (0.0f32, 255.0f32);
            for y in (h - 28)..h {
                for x in 12..260 {
                    let l = lum(px(x, y));
                    hi = hi.max(l);
                    lo = lo.min(l);
                }
            }
            if dark {
                assert!(hi > 150.0, "{w}x{h}: the dark footer text is light (brightest {hi:.0})");
            } else {
                assert!(lo < 130.0, "{w}x{h}: the light footer text is dark (darkest {lo:.0})");
            }
        }
    }
}

/// The selected row is a capsule that fills the row shape (24 px in a 28 px row), not the 16 px strip it was.
#[test]
fn bl5291_the_selected_sidebar_row_is_a_full_height_capsule() {
    for theme in [Theme::dark(), Theme::light()] {
        let mut buf = Renderer::new(240, 60);
        buf.clear(theme.bg);
        let before = buf.pixels()[(30 * 240 + 120) as usize];
        crate::sidebar::draw_selected_row(&mut buf, 0, 10, 232, 28, &theme);
        let rows = (0..60u32).filter(|y| buf.pixels()[(y * 240 + 120) as usize] != before).count();
        assert!(rows >= 22, "dark={}: the capsule is at least 22 px tall, got {rows}", theme.dark);
    }
}

/// No two sidebar text boxes overlap each other or the icon column, and every label and heading fits whole (nothing is cut to "Des" or "Doc"),
/// at 1920 and 1280.
#[test]
fn bl5290_sidebar_labels_fit_whole_in_the_one_sidebar_at_1920_and_1280() {
    for w in [1920u32, 1280] {
        crate::layout::set_window_w(w);
        assert!(!crate::layout::collapsed(), "{w}: the sidebar is the full one, not the icon rail");
        let sw = crate::layout::sidebar_w() as i32;
        let mut font = FontCache::new(13.0);
        let mut sb = Sidebar::new();
        sb.tools_expanded = true;
        // icon at x+12 (16 px), 8 px gap, label, 12 px right pad
        let room = (sw - (12 + 16 + 8) - 12) as f32;
        for label in sb.visible_labels_for_test() {
            assert!(font.measure(&label) <= room, "{w}: the label {label:?} ({:.0} px) fits its {room} px cell whole", font.measure(&label));
        }
        for header in sb.headers_for_test() {
            assert!(font.measure(header) <= (sw - 32) as f32, "{w}: the heading {header:?} fits");
        }
    }
    crate::layout::set_window_w(0);
}

/// The toolbar and list-header hit boxes of the rendered frame do not overlap each other, in both themes, at 1920 and 1280.
#[test]
fn bl5290_rendered_toolbar_and_list_header_boxes_do_not_overlap() {
    for (w, h) in [(1920u32, 1080u32), (1280, 800)] {
        for dark in [true, false] {
            let theme = if dark { Theme::dark() } else { Theme::light() };
            let mut model = FileModel::new();
            model.load_home();
            let mut buf = Renderer::new(w, h);
            buf.clear(theme.bg);
            crate::draw_frame(&mut buf, &theme, &mut FontCache::new(13.0), &mut sankasi_toolkit::icons::IconCache::new(), &model, &Sidebar::new(), &Toolbar::new(), &crate::view::ContentView::new());
            let hits = crate::controls::all();
            let tb: Vec<_> = hits.iter().filter(|c| c.y < 60 && !matches!(c.act, crate::controls::Act::Sort(_) | crate::controls::Act::Crumb(_))).collect();
            for (i, a) in tb.iter().enumerate() {
                for b in tb.iter().skip(i + 1) {
                    let apart = a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y;
                    assert!(apart, "{w}x{h} dark={dark}: toolbar boxes {:?} and {:?} overlap", (a.x, a.y, a.w, a.h), (b.x, b.y, b.w, b.h));
                }
            }
            let hdr: Vec<_> = hits.iter().filter(|c| matches!(c.act, crate::controls::Act::Sort(_))).collect();
            for (i, a) in hdr.iter().enumerate() {
                for b in hdr.iter().skip(i + 1) {
                    assert!(a.x + a.w <= b.x || b.x + b.w <= a.x, "{w}x{h} dark={dark}: list header cells {:?} and {:?} overlap", (a.x, a.w), (b.x, b.w));
                }
            }
        }
    }
}
