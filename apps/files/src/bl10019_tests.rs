//! BL10019 (owner/files-hamburger-near-close): no three-bar menu button beside the traffic lights; the sidebar button looks like one and says what it does.

use crate::controls::{self, Act};
use crate::toolbar::Toolbar;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

#[test]
fn the_sidebar_button_is_a_window_with_a_left_column_not_three_bars() {
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1.0f32, 2.0] {
            let mut b = Renderer::new_scaled_f(1200, 100, scale);
            b.clear(theme.panel);
            let bg = b.pixels()[0];
            controls::clear();
            Toolbar::new().draw(&mut b, &theme, &mut FontCache::new(13.0), 0, 0, 1200, "/tmp", "");
            let toggles: Vec<_> = controls::all().into_iter().filter(|h| h.act == Act::ToggleSidebar).collect();
            assert_eq!(toggles.len(), 1, "one sidebar button");
            let h = &toggles[0];
            let (w, _) = b.size_px();
            let px = |v: i32| (v as f32 * scale) as i32;
            let (x0, x1, y0, y1) = (px(h.x), px(h.x + h.w), px(h.y), px(h.y + h.h));
            // the longest unbroken vertical run of ink in each pixel column of the button
            let run = |x: i32| {
                let (mut best, mut n) = (0, 0);
                for y in y0..y1 {
                    n = if b.pixels()[(y as u32 * w + x as u32) as usize] != bg { n + 1 } else { 0 };
                    best = best.max(n);
                }
                best
            };
            let tall: Vec<i32> = (x0..x1).filter(|&x| run(x) >= px(9)).collect();
            let strokes = tall.iter().enumerate().filter(|(i, &x)| *i == 0 || tall[i - 1] != x - 1).count();
            // three 2 px bars have no vertical stroke at all; the sidebar glyph has its left edge, its divider and its right edge
            assert_eq!(strokes, 3, "dark {} scale {scale}: vertical strokes at {tall:?}", theme.dark);
            let mid = (x0 + x1) / 2;
            assert!(tall.iter().any(|&x| x > x0 + px(4) && x < mid), "the divider rules off the LEFT column: {tall:?}, middle {mid}");
        }
    }
}

/// The button does what its label says, in a wide window and in a tiled half (it was clamped to the drag minimum and never hid anything).
#[test]
fn it_hides_and_shows_the_sidebar_and_its_tooltip_and_accessible_name_say_which() {
    use crate::layout::{collapsed, reset_sidebar_w, set_window_w, sidebar_w, COLLAPSED_W};
    let mut w = crate::batch2_harness::Win::new(std::path::Path::new("/tmp"));
    let says = || {
        let t = Toolbar::new();
        let l = t.control_layout(1100);
        let tip = t.tooltip_at(1100, l.sidebar_toggle.0 + 4, 12, crate::layout::toolbar_h(), true).unwrap();
        assert_eq!(tip, crate::focusnav::describe(&Act::ToggleSidebar).1);
        tip
    };
    for (win, open_first) in [(1400, true), (960, false)] {
        reset_sidebar_w();
        set_window_w(win);
        for open in [open_first, !open_first, open_first] {
            assert_eq!(collapsed(), !open, "{win} px");
            assert_eq!(sidebar_w() > COLLAPSED_W, open, "{win} px: the sidebar is {} px", sidebar_w());
            assert_eq!(says(), if open { "Hide Sidebar" } else { "Show Sidebar" }, "{win} px");
            crate::controls::perform(&Act::ToggleSidebar, &mut w.model, &mut w.toolbar, &mut w.content);
        }
    }
    reset_sidebar_w();
    set_window_w(0);
}
