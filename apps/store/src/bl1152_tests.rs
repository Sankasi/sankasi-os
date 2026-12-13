//! Inspect the actual view rasters, including the exact decimal glyphs.
use crate::state::{InstalledEntry, StoreState, Tab, TxOp, WorkerEvent};
use sankasi_toolkit::{
    render::{u32_to_rgb, Renderer},
    text::{draw_text_baseline, FontCache},
};
use sankasi_ui::theme::Theme;
fn entry(i: usize) -> InstalledEntry {
    InstalledEntry {
        name: format!("Fixture {i}"),
        package_name: format!("fixture-{i}"),
        version: "1".into(),
        size_mb: 0,
        size_kb: 0,
        category: String::new(),
        exec: String::new(),
    }
}
fn state(n: usize) -> StoreState {
    let mut s = StoreState::new_for_test();
    s.catalog = crate::store_core::Catalog::new(Vec::new());
    s.installed = (0..n).map(entry).collect();
    // Package/dependency and Flatpak membership caches are not the visible app list.
    s.installed_packages.insert("a-library".into());
    s.installed_flatpaks.insert("unlisted.id".into());
    s
}
fn render(s: &StoreState, theme: &Theme, scale: f32) -> Renderer {
    let mut b = Renderer::new_scaled_f(1000, 420, scale);
    b.clear(theme.bg);
    let mut f = FontCache::new(13.0);
    match s.active_tab {
        Tab::Browse => crate::ui_browse::draw(std::time::Instant::now(), &mut b, theme, &mut f, 0, 0, 1000, 420, s),
        Tab::Installed => crate::ui_installed::draw(&mut b, theme, &mut f, 0, 0, 1000, 420, s),
        Tab::Updates => crate::ui_updates::draw(&mut b, theme, &mut f, 0, 0, 1000, 420, s),
        Tab::Categories => crate::ui_categories::draw(&mut b, theme, &mut f, 0, 0, 1000, 420, s),
        Tab::AppPage => crate::ui_app_page::draw(&mut b, theme, &mut f, 0, 0, 1000, 420, s),
    }
    b
}
fn assert_number(b: &Renderer, theme: &Theme, tab: Tab, n: usize) {
    let stride = b.size_px().0 as usize;
    let at = |x: i32, y: i32| b.pixels()[(y as usize) * stride + x as usize];
    // BL5597 (newer): the count is on the v3 sidebar's Installed row, its pill 24 px right of the legacy position
    let row_y = crate::browse_model::v3_nav_rows()[4].1 .1 + (36 - 20) / 2;
    if n == 0 {
        for y in b.px(row_y)..b.px(row_y + 20) {
            for x in b.px(156)..b.px(204) {
                assert_eq!(
                    at(x, y),
                    at(b.px(144), y),
                    "zero apps must not leave a stale badge"
                );
            }
        }
        return;
    }
    let mut font = FontCache::new(13.0);
    let text = n.to_string();
    let tw = font.measure(&text);
    let width = (tw.ceil() as i32 + 12).max(24);
    let left = 200 - width;
    let background = at(b.px(left + width / 2), b.px(row_y + 18));
    let ink = if tab == Tab::Installed {
        theme.fg
    } else {
        crate::design::tones(theme).1
    };
    // Independent canonical decimal text, not another call to the badge helper.
    let mut expected = Renderer::new_scaled_f(1000, 420, b.scale_f());
    expected.clear(u32_to_rgb(background));
    let baseline =
        row_y + ((20 - font.line_height().ceil() as i32) / 2).max(0) + font.ascent().round() as i32;
    draw_text_baseline(
        &mut expected,
        &mut font,
        left + ((width as f32 - tw) / 2.0).round() as i32,
        baseline,
        &text,
        ink,
    );
    let mut glyph_pixels = 0;
    for y in b.px(row_y + 3)..b.px(row_y + 17) {
        for x in b.px(left + 4)..b.px(left + width - 4) {
            let index = y as usize * stride + x as usize;
            assert_eq!(
                b.pixels()[index],
                expected.pixels()[index],
                "{tab:?}: expected badge {n} at {x},{y}"
            );
            glyph_pixels += usize::from(expected.pixels()[index] != background);
        }
    }
    assert!(glyph_pixels > 8, "number must contain visible digit ink");
}
#[test]
fn bl1152_all_views_paint_the_exact_installed_count_in_both_themes() {
    for dark in [true, false] {
        let theme = if dark { Theme::dark() } else { Theme::light() };
        for scale in [1.0, 2.0] {
            for n in [0, 1, 3, 12, 105] {
                let mut s = state(n);
                for tab in [
                    Tab::Browse,
                    Tab::Installed,
                    Tab::Updates,
                    Tab::Categories,
                    Tab::AppPage,
                ] {
                    s.active_tab = tab;
                    let b = render(&s, &theme, scale);
                    assert_number(&b, &theme, tab, n);
                }
            }
        }
    }
}
#[test]
fn bl1152_successful_removals_update_the_badge_and_failure_preserves_it() {
    let theme = Theme::dark();
    let mut s = state(3);
    s.active_tab = Tab::Browse;
    s.apply_worker_event(WorkerEvent::Done {
        op: TxOp::Remove,
        pkg: "fixture-0".into(),
        result: Err("rejected".into()),
    });
    assert_number(&render(&s, &theme, 1.0), &theme, s.active_tab, 3);
    for (pkg, n) in [("fixture-0", 2), ("fixture-1", 1), ("fixture-2", 0)] {
        s.apply_worker_event(WorkerEvent::Done {
            op: TxOp::Remove,
            pkg: pkg.into(),
            result: Ok(()),
        });
        assert_eq!(s.installed.len(), n);
        assert_number(&render(&s, &theme, 1.0), &theme, s.active_tab, n);
    }
}

#[test]
fn bl1152_accessible_count_changes_without_changing_the_focus_key() {
    for (n, name) in [
        (0, "Installed"),
        (1, "Installed, 1 app"),
        (12, "Installed, 12 apps"),
    ] {
        let s = state(n);
        let items = crate::focusnav::items(&s, 1000);
        let installed = items
            .iter()
            .find(|item| item.key == "tab-installed")
            .unwrap();
        assert_eq!(installed.name, name);
    }
}
