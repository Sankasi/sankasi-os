//! BL5290 / BL5291 (screen defects 10-files and 10-files-sidebar, failing every loop): the Files window must have ONE Finder-style sidebar, a
//! toolbar whose controls read as what they are, and no two things drawn over each other, at 1920 and 1280 wide and in the icon rail.
//! Found by rendering the production frame: the three navigation buttons drew an X (both diagonals of a 7 px box) beside the traffic lights, the
//! collapsed Tools disclosure still drew Automation and Duplicates under its "Tools" row. (The icon rail's labels were reworked by BL5313 at the same time.)
use crate::sidebar::Sidebar;
use crate::toolbar::{chevron_pixels, Chevron, NavState, Toolbar};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

fn ranges(l: &crate::toolbar::Layout) -> Vec<(&'static str, (i32, i32))> {
    vec![
        ("sidebar_toggle", l.sidebar_toggle),
        ("back", l.back),
        ("forward", l.forward),
        ("up", l.up),
        ("path", l.path),
        ("search", l.search),
        ("modes", l.modes),
        ("cycle", l.cycle),
        ("sort", l.sort),
        ("new_folder", l.new_folder),
        ("columns", l.columns),
        ("view", l.view),
        ("overflow", l.overflow),
    ]
}

/// The navigation chevrons are two arms meeting at a tip, never the X of both diagonals.
#[test]
fn bl5290_the_nav_buttons_draw_chevrons_not_an_x() {
    for kind in [Chevron::Left, Chevron::Right, Chevron::Up] {
        let px = chevron_pixels(kind);
        let has = |x: i32, y: i32| px.iter().any(|&(a, b)| a == x && b == y);
        // an X has pixels at all four corners of its box; a chevron at only the two ends of its arms
        let corners = [(0, 0), (0, 6), (6, 0), (6, 6)].iter().filter(|&&(x, y)| has(x, y)).count();
        assert!(corners <= 2, "{kind:?}: a chevron touches at most two corners of its box, an X four ({corners})");
        match kind {
            Chevron::Left => assert!(has(0, 3) && has(3, 0) && has(3, 6) && !has(0, 0) && !has(0, 6), "left: tip on the left"),
            Chevron::Right => assert!(has(3, 3) && has(0, 0) && has(0, 6) && !has(3, 0), "right: tip on the right"),
            Chevron::Up => assert!(px.iter().any(|&(x, y)| y == 1 && (x == 3)), "up: apex on top"),
        }
    }
    // and the toolbar paints them: the first pixel of each chevron is ink at every width, and the box's X corners that a chevron lacks are bare
    for w in [1920u32, 1280, 1000] {
        for theme in [Theme::dark(), Theme::light()] {
            let mut buf = Renderer::new(w, 60);
            buf.clear(theme.bg);
            let mut font = FontCache::new(13.0);
            let toolbar = Toolbar::new();
            toolbar.draw_with(&mut buf, &theme, &mut font, 0, 0, w, "/tmp", "", NavState { back: true, forward: true, up: true }, false, false, "Name", false);
            let l = toolbar.control_layout(w);
            let d = crate::toolbar::dims();
            let (cy, at) = (d.arrow + 4, |x: i32, y: i32| buf.pixels()[(y as u32 * w + x as u32) as usize]);
            let cx = |r: (i32, i32)| r.0 + (r.1 - 10) / 2;
            let (bx, by) = (cx(l.back), cy);
            assert_ne!(at(bx + 3, by), at(bx + 3, by + 14), "{w}: the back chevron is painted (its top arm differs from clear glass below it)");
            // the X's top-left corner pixel of the back button is clear glass (a chevron has no ink there)
            assert_eq!(at(bx, by), at(bx, by - 2), "{w}: no X corner on the back button");
        }
    }
}

/// No two toolbar controls overlap, at 1920 and 1280 and in a narrow pane, and none leaves the window.
#[test]
fn bl5290_the_toolbar_controls_do_not_overlap_at_1920_and_1280() {
    for w in [1920u32, 1280, 1000, 760] {
        let l = Toolbar::new().control_layout(w);
        let shown: Vec<_> = ranges(&l).into_iter().filter(|(_, r)| r.1 > 0).collect();
        for (i, (an, a)) in shown.iter().enumerate() {
            assert!(a.0 >= 0 && a.0 + a.1 <= w as i32, "{w}: {an} {a:?} is inside the window");
            for (bn, b) in shown.iter().skip(i + 1) {
                assert!(a.0 + a.1 <= b.0 || b.0 + b.1 <= a.0, "{w}: toolbar controls {an} {a:?} and {bn} {b:?} overlap");
            }
        }
    }
}

fn sidebar_frame(w: u32, h: u32, dark: bool, tools_expanded: bool) -> (Renderer, Sidebar) {
    crate::layout::set_window_w(w);
    let theme = if dark { Theme::dark() } else { Theme::light() };
    let mut font = FontCache::new(13.0);
    let mut icons = sankasi_toolkit::icons::IconCache::new();
    let mut sb = Sidebar::new();
    sb.tools_expanded = tools_expanded;
    let mut buf = Renderer::new(w.max(crate::layout::sidebar_w() + 8), h);
    buf.clear(theme.bg);
    let top = crate::layout::sidebar_top();
    sb.draw(&mut buf, &theme, &mut font, &mut icons, top, crate::layout::sidebar_w(), None);
    (buf, sb)
}

/// The collapsed Tools disclosure hides Automation and Duplicates; expanded, the UTILITIES group shows them under their own header, so they are never
/// loose rows under a "Tools" row.
#[test]
fn bl5290_collapsed_tools_hides_its_rows_and_expanded_groups_them() {
    for w in [1920u32, 1280] {
        let (_, collapsed) = sidebar_frame(w, 1000, true, false);
        let (_, expanded) = sidebar_frame(w, 1000, true, true);
        let shown = |s: &Sidebar| s.visible_labels_for_test();
        let c = shown(&collapsed);
        let e = shown(&expanded);
        assert!(!c.iter().any(|l| l == "Automation" || l == "Duplicates"), "{w}: collapsed Tools shows no Automation or Duplicates row: {c:?}");
        assert!(c.iter().any(|l| l == "Tools"), "{w}: the Tools disclosure row is shown: {c:?}");
        assert!(e.iter().any(|l| l == "Automation") && e.iter().any(|l| l == "Duplicates"), "{w}: expanded shows them: {e:?}");
        assert!(collapsed.headers_for_test().iter().any(|h| *h == "Locations") && expanded.headers_for_test().iter().any(|h| *h == "Tools"), "{w}: groups are headed");
        // the card is as tall as its visible rows: the NETWORK header is not pushed down by hidden rows
        assert!(collapsed.card_h_for_test() < expanded.card_h_for_test(), "{w}: the collapsed card is shorter than the expanded one");
    }
}

/// The production frame paints the sidebar once: the sidebar's columns of `draw_frame` equal the sidebar drawn alone on the same backing, at 1920 and 1280
/// wide, dark and light (no second sidebar, no rail or label set under or over it).
#[test]
fn bl5290_the_frame_paints_one_sidebar_at_1920_and_1280() {
    use crate::model::FileModel;
    for (w, h) in [(1920u32, 1080u32), (1280, 800)] {
        for dark in [true, false] {
            let theme = if dark { Theme::dark() } else { Theme::light() };
            let mut font = FontCache::new(13.0);
            let mut icons = sankasi_toolkit::icons::IconCache::new();
            let mut model = FileModel::new();
            model.load_home();
            let sidebar = Sidebar::new();
            let toolbar = Toolbar::new();
            let content = crate::view::ContentView::new();
            let mut full = Renderer::new(w, h);
            crate::draw_frame(&mut full, &theme, &mut font, &mut icons, &model, &sidebar, &toolbar, &content);
            // the sidebar alone, on the backing draw_frame gives it
            crate::layout::set_window_w(w);
            let (sw, top) = (crate::layout::sidebar_w(), crate::layout::sidebar_top());
            let bg = sankasi_toolkit::window_focus::root(theme.token("window").unwrap_or(theme.panel), &theme);
            let mut alone = Renderer::new(w, h);
            alone.clear(bg);
            // BL5290 (loop #38, re-derived by loop #92): match draw_frame's sidebar background exactly — blend_rounded with
            // the sidebar material tint over the whole rail rect (layout::sidebar_frost_rect) when glass is inactive, not the
            // old inset rounded card that produced different pixels.
            let glass = sankasi_toolkit::window_focus::glass_key().is_some();
            if !glass && !theme.hc {
                let sidebar_tint: [u8; 3] = if theme.dark { [45, 48, 58] } else { [215, 218, 225] };
                let sidebar_alpha: f32 = if theme.dark { 0.40 } else { 0.403 };
                let (rx, ry, rw, rh) = crate::layout::sidebar_frost_rect(h);
                sankasi_toolkit::glass::blend_rounded(
                    &mut alone, rx, ry, rw, rh, 0, sidebar_tint, sidebar_alpha,
                );
            }
            sidebar.draw(&mut alone, &theme, &mut font, &mut icons, top, sw, None);
            let bad: Vec<(usize, usize)> = (top as usize..(h - 28) as usize)
                .flat_map(|y| (0..sw as usize).map(move |x| (x, y)))
                .filter(|&(x, y)| full.pixels()[y * w as usize + x] != alone.pixels()[y * w as usize + x])
                .collect();
            assert!(bad.is_empty(), "{w}x{h} dark={dark}: {} sidebar px differ from the sidebar alone (first at {:?}): a second painter draws there", bad.len(), bad.first());
        }
    }
}
