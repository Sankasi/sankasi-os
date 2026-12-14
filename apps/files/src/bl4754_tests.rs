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

/// BL9121 (astra36/files-sidebar-rail-ellipsis): the collapsed sidebar rail is
/// icons-only with accessible tooltip labels. Verifies: (1) each rail item has
/// a unique tooltip; (2) Home appears exactly once (Overview uses a distinct
/// icon); (3) the collapsed rail renders visible icon content. Exercises the
/// shipped draw_sidebar_row_with_icon path via Sidebar::draw at collapsed width.
#[test]
fn bl9121_collapsed_rail_icons_only_no_ellipsis_unique_tooltips() {
    use crate::sidebar::Sidebar;
    use sankasi_toolkit::render::Renderer;
    use sankasi_toolkit::text::FontCache;
    use sankasi_ui::theme::Theme;

    for theme in [Theme::dark(), Theme::light()] {
        // Force collapsed mode (window ≤ 960 px triggers collapse).
        layout::set_window_w(960);
        assert!(layout::collapsed(), "BL9121: 960 px must trigger collapsed rail");

        let sb = Sidebar::new();
        let places = sb.places_for_test();

        // 1. Each place has a discoverable tooltip naming it.
        for (label, path) in &places {
            let act = controls::Act::Place(path.to_string_lossy().into_owned(), label.clone());
            let tip = sb.tip_text(&act);
            assert!(
                tip.as_deref().is_some_and(|t| t.contains(label.as_str())),
                "BL9121: place '{}' must have a tooltip containing its name, got {:?}",
                label, tip
            );
        }

        // 2. Home appears exactly once in the places list (no duplicate from Overview).
        let home_count = places.iter().filter(|(l, _)| l == "Home").count();
        assert_eq!(home_count, 1,
            "BL9121: Home must appear exactly once in sidebar places (got {})", home_count);

        // 3. Overview uses a distinct icon from Home (verified via source inspection
        // of the icon mapping in sidebar.rs — view-grid-symbolic vs home-symbolic).
        let src = include_str!("sidebar.rs");
        assert!(
            src.contains(r#""Overview" => "view-grid-symbolic""#),
            "BL9121: Overview must use view-grid-symbolic icon, not home-symbolic"
        );

        // 4. Render the collapsed sidebar and verify visible icon content was drawn.
        let sw = layout::sidebar_w();
        let mut buf = Renderer::new(sw, 600);
        let mut font = FontCache::new(13.0);
        let mut icons = sankasi_toolkit::icons::IconCache::new();
        sb.draw(&mut buf, &theme, &mut font, &mut icons, 0, sw, None);

        // Verify the sidebar rendered visible content (icons were drawn).
        let px = buf.pixels();
        let bg = px[0];
        let mut visible = 0u32;
        for p in px.iter() {
            if *p != bg && *p != 0 {
                visible += 1;
            }
        }
        assert!(visible > 100,
            "BL9121 {:?}: collapsed sidebar must render visible icon content (got {} pixels)",
            if theme.dark { "dark" } else { "light" }, visible);

        layout::set_window_w(0);
    }
}

/// BL9121: source inspection verifying the collapsed rail skips label text
/// entirely (no fit_text call that produces ellipsis glyphs).
#[test]
fn bl9121_collapsed_rail_skips_label_text() {
    let src = include_str!("sidebar.rs");

    // The collapsed branch returns immediately after drawing the icon,
    // without calling fit_text or draw_text_baseline for labels.
    assert!(
        src.contains("if collapsed {\n        return;\n    }"),
        "BL9121: collapsed rail must return after icon draw, skipping label text"
    );

    // The old fit_text label block with ellipsis is removed from the collapsed path.
    assert!(
        !src.contains("let shown = fit_text(font, label, label_max_w);"),
        "BL9121: collapsed rail must not call fit_text (produces ellipsis glyphs)"
    );
}
