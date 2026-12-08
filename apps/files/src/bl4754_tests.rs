//! BL4754 (loop 7, the test machine files responsiveness): a snapped (half-screen) Files
//! window keeps an identifiable location control, every collapsed-sidebar
//! destination has a discoverable tooltip, and the toolbar's controls do not
//! collide — all through the shipped draw and layout paths.

use crate::controls;
use crate::layout;
use crate::sidebar::Sidebar;
use crate::toolbar::Toolbar;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

/// BL4754: at a half-screen tile (960 px window, icon-strip sidebar) the
/// location control keeps breadcrumb room and its segments stay clickable.
#[test]
fn bl4754_snapped_files_keeps_an_identifiable_location_control() {
    layout::set_window_w(960);
    assert!(layout::collapsed(), "a 960 px window collapses the sidebar to the icon strip");
    let width = 960 - layout::sidebar_w();
    for theme in [Theme::dark(), Theme::light()] {
        controls::clear();
        let mut font = FontCache::new(13.0);
        let mut frame = Renderer::new_scaled_f(width, layout::toolbar_h() as u32, 1.0);
        frame.clear(theme.bg);
        Toolbar::new().draw(&mut frame, &theme, &mut font, 0, 0, width, "/home/user/Documents", "");
        let path = controls::all()
            .into_iter()
            .find(|h| h.act == controls::Act::PathEdit)
            .expect("the location control is registered at half-screen width");
        assert!(path.w >= 48, "BL4754: the location pill keeps breadcrumb room at {} px toolbar (w={})", width, path.w);
        // its segments navigate: the breadcrumb targets are painted on the pill
        let crumbs = controls::all().iter().filter(|h| matches!(h.act, controls::Act::Crumb(_))).count();
        assert!(crumbs >= 2, "BL4754: breadcrumb segments stay clickable at half-screen width (got {crumbs})");
    }
    layout::set_window_w(0);
}

/// BL4754: in the collapsed icon-strip mode every sidebar destination has a
/// discoverable tooltip naming it (and its storage summary where relevant).
#[test]
fn bl4754_collapsed_sidebar_destinations_have_discoverable_tooltips() {
    layout::set_window_w(960);
    assert!(layout::collapsed());
    let sb = Sidebar::new();
    let places = sb.places_for_test();
    assert!(!places.is_empty(), "the sidebar has destinations");
    for (label, path) in &places {
        let act = controls::Act::Place(path.to_string_lossy().into_owned(), label.clone());
        let tip = sb.tip_text(&act);
        assert!(
            tip.as_deref().is_some_and(|t| t.contains(label.as_str())),
            "BL4754: place '{}' has a discoverable tooltip, got {:?}",
            label,
            tip
        );
    }
    layout::set_window_w(0);
}

/// BL4754: the toolbar's controls do not collide at half-screen width (and
/// still hold their token gaps at the wider sizes).
#[test]
fn bl4754_toolbar_controls_do_not_collide_at_half_screen() {
    for window in [960u32, 1280, 1920] {
        layout::set_window_w(window);
        let w = window - layout::sidebar_w();
        let l = crate::toolbar::layout(w);
        let ranges = [
            ("back", l.back), ("forward", l.forward), ("up", l.up),
            ("location", l.path), ("search", l.search), ("sort", l.sort),
            ("new_folder", l.new_folder), ("columns", l.columns),
            ("view", l.view), ("cycle", l.cycle), ("modes", l.modes),
        ];
        for i in 0..ranges.len() {
            for j in (i + 1)..ranges.len() {
                let (an, a) = ranges[i];
                let (bn, b) = ranges[j];
                if a.1 == 0 || b.1 == 0 {
                    continue; // control hidden at this width
                }
                assert!(
                    a.0 + a.1 <= b.0 || b.0 + b.1 <= a.0,
                    "BL4754: {an} and {bn} collide at window {window} (toolbar {w}): {a:?} vs {b:?}"
                );
            }
        }
    }
    layout::set_window_w(0);
}
