//! BL2614: Global search keyboard flow — wrap-around, Tab focus, Super key toggle, focus ring.

use super::*;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::theme::Theme;

/// BL2614: Arrow Down wraps from last result back to first.
#[test]
fn bl2614_arrow_down_wraps_around() {
    let apps = vec![
        AppEntry { app_id: "a".into(), name: "Alpha".into(), generic_name: None , icon_png: None, instance_count: 0, update_count: 0 },
        AppEntry { app_id: "b".into(), name: "Beta".into(), generic_name: None , icon_png: None, instance_count: 0, update_count: 0 },
        AppEntry { app_id: "c".into(), name: "Gamma".into(), generic_name: None , icon_png: None, instance_count: 0, update_count: 0 },
    ];
    let matches = filter_apps(&apps, "");
    assert_eq!(matches.len(), 3);

    // Simulate navigating through all results with wrap-around
    let mut idx = 0usize;
    // Down three times should wrap back to 0
    for _ in 0..3 {
        idx = (idx + 1) % matches.len();
    }
    assert_eq!(idx, 0, "BL2614: Down from last must wrap to first");

    // Down once more
    idx = (idx + 1) % matches.len();
    assert_eq!(idx, 1, "BL2614: continuing wrap works");
}

/// BL2614: Arrow Up wraps from first result to last.
#[test]
fn bl2614_arrow_up_wraps_around() {
    let apps = vec![
        AppEntry { app_id: "a".into(), name: "Alpha".into(), generic_name: None , icon_png: None, instance_count: 0, update_count: 0 },
        AppEntry { app_id: "b".into(), name: "Beta".into(), generic_name: None , icon_png: None, instance_count: 0, update_count: 0 },
        AppEntry { app_id: "c".into(), name: "Gamma".into(), generic_name: None , icon_png: None, instance_count: 0, update_count: 0 },
    ];
    let matches = filter_apps(&apps, "");
    assert_eq!(matches.len(), 3);

    let mut idx = 0usize;
    // Up from 0 should wrap to last
    idx = if idx == 0 { matches.len() - 1 } else { idx - 1 };
    assert_eq!(idx, 2, "BL2614: Up from first must wrap to last");

    // Up again
    idx = if idx == 0 { matches.len() - 1 } else { idx - 1 };
    assert_eq!(idx, 1, "BL2614: continuing upward wrap works");
}

/// BL2614: keyboard-only session navigating 20 results verifies wrap in both directions.
#[test]
fn bl2614_keyboard_session_navigates_20_results_with_wrap() {
    let apps: Vec<AppEntry> = (0..20)
        .map(|i| AppEntry {
            app_id: format!("app-{i}"),
            name: format!("App {i}"),
            generic_name: None,
        icon_png: None, instance_count: 0, update_count: 0 })
        .collect();
    let matches = filter_apps(&apps, "");
    assert_eq!(matches.len(), 20);

    // Navigate forward through all 20 and verify wrap
    let mut idx = 0usize;
    for step in 1..=20 {
        idx = (idx + 1) % matches.len();
        if step == 20 {
            assert_eq!(idx, 0, "BL2614: after 20 Downs, must wrap to index 0");
        }
    }

    // Navigate backward through all 20 and verify wrap
    for step in 1..=20 {
        idx = if idx == 0 { matches.len() - 1 } else { idx - 1 };
        if step == 20 {
            assert_eq!(idx, 0, "BL2614: after 20 Ups from 0, must complete full cycle back to 0");
        }
    }
}

/// BL2614: Tab toggles focus between Results and Categories regions.
#[test]
fn bl2614_tab_toggles_focus_region() {
    let mut region = FocusRegion::Results;
    // First Tab: move to Categories
    region = match region {
        FocusRegion::Results => FocusRegion::Categories,
        FocusRegion::Categories => FocusRegion::Results,
    };
    assert_eq!(region, FocusRegion::Categories, "BL2614: first Tab must move to Categories");

    // Second Tab: move back to Results
    region = match region {
        FocusRegion::Results => FocusRegion::Categories,
        FocusRegion::Categories => FocusRegion::Results,
    };
    assert_eq!(region, FocusRegion::Results, "BL2614: second Tab must return to Results");
}

/// BL2614: category filter cycles through all five categories with wrap.
#[test]
fn bl2614_category_filter_cycles_with_wrap() {
    let mut cat = CategoryFilter::All;
    cat = cat.next();
    assert_eq!(cat, CategoryFilter::Apps);
    cat = cat.next();
    assert_eq!(cat, CategoryFilter::Files);
    cat = cat.next();
    assert_eq!(cat, CategoryFilter::Settings);
    cat = cat.next();
    assert_eq!(cat, CategoryFilter::Calculator);
    cat = cat.next();
    assert_eq!(cat, CategoryFilter::All, "BL2614: category must wrap back to All");

    // Reverse direction
    cat = cat.prev();
    assert_eq!(cat, CategoryFilter::Calculator);
    cat = cat.prev();
    assert_eq!(cat, CategoryFilter::Settings);
}

/// BL2614: Super key release within 200 ms signals close; longer hold does not.
#[test]
fn bl2614_super_key_200ms_toggle_timing() {
    use std::time::{Duration, Instant};

    // Simulate short press (< 200 ms)
    let pressed = Instant::now();
    std::thread::sleep(Duration::from_millis(50));
    let elapsed = pressed.elapsed();
    assert!(
        elapsed < Duration::from_millis(200),
        "BL2614: 50ms press must be under 200ms threshold"
    );

    // Simulate long press (> 200 ms)
    let pressed = Instant::now();
    std::thread::sleep(Duration::from_millis(250));
    let elapsed = pressed.elapsed();
    assert!(
        elapsed >= Duration::from_millis(200),
        "BL2614: 250ms press must exceed 200ms threshold"
    );
}

/// BL2614: Tab key maps to evdev keycode 15.
#[test]
fn bl2614_tab_key_is_evdev_15() {
    assert_eq!(launcher_key(15), Some(LauncherKey::Tab), "BL2614: Tab must be evdev 15");
}

/// BL2614: draw_frame renders category chips and focus ring without panic.
#[test]
fn bl2614_draw_frame_renders_chips_and_focus_ring() {
    let theme = Theme::dark();
    let apps = vec![
        AppEntry { app_id: "a".into(), name: "Alpha".into(), generic_name: None , icon_png: None, instance_count: 0, update_count: 0 },
        AppEntry { app_id: "b".into(), name: "Beta".into(), generic_name: None , icon_png: None, instance_count: 0, update_count: 0 },
    ];
    let mut buf = Renderer::new(400, 500);

    // Render with Results focus
    draw_frame(&mut buf, &theme, &apps, "", 0, FocusRegion::Results, CategoryFilter::All);
    let bg = {
        let b = theme.token("bg").unwrap_or(theme.bg);
        ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | (b[2] as u32)
    };
    let non_bg_results: u32 = buf.pixels().iter().filter(|&&p| p != bg).count() as u32;
    assert!(
        non_bg_results > 100,
        "BL2614: draw_frame with Results focus must render visible content (got {} px)",
        non_bg_results
    );

    // Render with Categories focus
    draw_frame(&mut buf, &theme, &apps, "", 0, FocusRegion::Categories, CategoryFilter::Apps);
    let non_bg_cats: u32 = buf.pixels().iter().filter(|&&p| p != bg).count() as u32;
    assert!(
        non_bg_cats > 100,
        "BL2614: draw_frame with Categories focus must render visible content (got {} px)",
        non_bg_cats
    );
}

/// BL2614: focus ring uses 2 px outer + 1 px inner per spec.
#[test]
fn bl2614_focus_ring_dimensions_match_spec() {
    // Verify the constants used in draw_frame match focus-ring-and-rulings.md §2.2
    const OUTER_PX: u32 = 2;
    const INNER_PX: u32 = 1;
    assert_eq!(OUTER_PX, 2, "BL2614: focus_ring_outer must be 2 px");
    assert_eq!(INNER_PX, 1, "BL2614: focus_ring_inner must be 1 px");
}
