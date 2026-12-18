//! BL9020 (defect/files-loop64-top3): the top three loop 64 Files defects, measured on the production painters in both themes at 1920 and 1280: one frosted
//! list card that holds the header and the rows (no second inset frame, no first row straddling its edge), a footer whose ink holds 4.5:1 over a bright
//! wallpaper, and a capsule view-mode control instead of a dark slab.
use crate::model::FileModel;
use crate::sidebar::Sidebar;
use crate::toolbar::Toolbar;
use sankasi_toolkit::render::{u32_to_rgb, Renderer};
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::{contrast, Theme};

/// The painted list card is the compositor's frosted content card region (the same rect), and the first row lies inside it.
#[test]
fn bl9020_the_list_card_is_the_compositor_card_and_holds_the_first_row() {
    for (w, h) in [(1920u32, 1080u32), (1280, 800)] {
        crate::layout::set_window_w(w);
        let sw = crate::layout::sidebar_w() as i32;
        let top = crate::layout::sidebar_top();
        // main.rs declares: x = sidebar_w - 12 + 8, y = sidebar_top + 8, w = rw - x - 12, h = rh - y - 28 - 12 (no strips, no preview)
        let (rx, ry) = (sw - 12 + 8, top + 8);
        let (rw, rh) = (w as i32 - rx - 12, h as i32 - ry - 28 - 12);
        let x_off = sw + 12;
        let width = (w as i32 - sw - 24) as u32;
        let height = (h as i32 - top - 28) as u32;
        let (cx, cy, cw, ch) = crate::view::list_card_for_view(x_off, top, width, height); // BL9045: the view's own card geometry
        assert_eq!((cx, cw), (rx, rw), "{w}: the painted card and the declared region share their left edge and width");
        assert!((cy - ry).abs() <= 4 && (cy + ch - (ry + rh)).abs() <= 4, "{w}: and their top and bottom within 4 px: painted {cy}+{ch}, declared {ry}+{rh}");
        let first_row_top = top + crate::view::LIST_HEADER_H;
        assert!(first_row_top >= cy + 8, "{w}: the first row ({first_row_top}) starts well inside the card (top {cy}), not straddling its edge");
    }
    crate::layout::set_window_w(0);
}

/// The frame shows one card: just above the card's top edge the pixel is the clear backdrop, just inside it is the tint, and 24 px in from the old inset
/// frame's left edge there is no second edge.
#[test]
fn bl9020_the_frame_paints_one_card_not_a_nested_frame() {
    for theme in [Theme::dark(), Theme::light()] {
        let (w, h) = (1920u32, 1080u32);
        crate::layout::set_window_w(w);
        let mut model = FileModel::new();
        model.load_home();
        let mut buf = Renderer::new(w, h);
        buf.clear(theme.bg);
        crate::draw_frame(&mut buf, &theme, &mut FontCache::new(13.0), &mut sankasi_toolkit::icons::IconCache::new(), &model, &Sidebar::new(), &Toolbar::new(), &crate::view::ContentView::new());
        let px = |x: i32, y: i32| u32_to_rgb(buf.pixels()[y as usize * w as usize + x as usize]);
        let sw = crate::layout::sidebar_w() as i32;
        let (cx, cy, _, _) = crate::view::list_card_rect(sw + 12, crate::layout::top_h(), (w as i32 - sw - 24) as u32, 800);
        let diff = |a: [u8; 3], b: [u8; 3]| (0..3).map(|k| (a[k] as i32 - b[k] as i32).abs()).sum::<i32>();
        // BL10000 (files/body-not-solid-light-unreadable, P0; with BL5290 loop #92's owner rule of 15 Dec) the body is ONE
        // plane: there is no frosted content card left to step into, so the pixels above, on and below the old card's top
        // edge are all the owner's solid body. BL9020's own point — one card, not a nested frame — still stands, and is now
        // measured across the whole span rather than at a tint step that no longer exists.
        let above = px(cx + 200, cy - 6);
        let edge = px(cx + 200, cy - 2);
        let inside = px(cx + 200, cy + 3);
        assert!(diff(above, edge) <= 4, "dark={}: above the card is the clear backdrop", theme.dark);
        assert!(diff(edge, inside) <= 4, "dark={}: the body is one plane across the old card's top edge ({edge:?} vs {inside:?})", theme.dark);
        // the old inset frame's left edge was 24 px right of the card's: there is no tint step there now
        let (a, b) = (px(cx + 12, cy + 300), px(cx + 30, cy + 300));
        assert!((0..3).all(|k| (a[k] as i32 - b[k] as i32).abs() <= 6), "dark={}: no second frame edge inside the card ({a:?} vs {b:?})", theme.dark);
    }
    crate::layout::set_window_w(0);
}

/// The footer's ink holds 4.5:1 over the brightest and the darkest wallpaper through the footer's backing.
#[test]
fn bl9020_the_footer_ink_holds_4_5_to_1_over_bright_and_dark_wallpaper() {
    for theme in [Theme::dark(), Theme::light()] {
        let ink = crate::status_ink(&theme);
        let wash = if theme.dark { sankasi_toolkit::window_focus::BACKING_DARK } else { sankasi_toolkit::window_focus::BACKING_LIGHT };
        for wall in [[255.0f32, 255.0, 255.0], [0.0, 0.0, 0.0], [235.0, 90.0, 40.0]] {
            let a = crate::FOOTER_BACKING;
            let seen = [0, 1, 2].map(|k| (wall[k] * (1.0 - a) + wash[k] as f32 * a).round() as u8);
            let c = contrast(ink, seen);
            assert!(c >= 4.5, "dark={}: footer ink {ink:?} over wallpaper {wall:?} through the backing ({seen:?}) is {c:.2}:1", theme.dark);
        }
    }
}

/// The view-mode control is a capsule: its corner is rounded away at a radius of half its height (a 6 px corner would paint pixel (2, 2)).
#[test]
fn bl9020_the_view_mode_control_is_a_capsule() {
    for theme in [Theme::dark(), Theme::light()] {
        let w = 1920u32;
        let toolbar = Toolbar::new();
        let l = toolbar.control_layout(w);
        let d = crate::toolbar::dims();
        let _ = d;
        let mut buf = Renderer::new(w, 60);
        buf.clear(theme.bg);
        toolbar.draw_with(&mut buf, &theme, &mut FontCache::new(13.0), 0, 0, w, "/tmp", "", crate::toolbar::NavState::all_enabled(), false, false, "Name", false);
        let hit = crate::controls::all().into_iter().find(|h| matches!(h.act, crate::controls::Act::SetView(_))).expect("the view-mode control is registered");
        let (px, top) = (l.modes.0, (hit.y + hit.h / 2) - 14); // the pill is 28 px tall, centred on its hit rect
        let at = |x: i32, y: i32| u32_to_rgb(buf.pixels()[y as usize * w as usize + x as usize]);
        let clear = at(px - 6, top + 2);
        let corner = at(px + 2, top + 2);
        assert!((0..3).all(|k| (corner[k] as i32 - clear[k] as i32).abs() <= 6), "dark={}: the capsule's corner (2, 2) is rounded away ({corner:?} vs clear {clear:?})", theme.dark);
        let mid = at(px + l.modes.1 / 2, top + 14);
        assert!((0..3).any(|k| (mid[k] as i32 - clear[k] as i32).abs() > 2), "dark={}: the capsule body is painted", theme.dark);
    }
}
