//! BL545: real AppStream attributes and the app detail renderer with offline metadata.
use crate::store_core::appstream::parse_appstream_xml;
fn app() -> crate::store_core::appstream::AppInfo {
    parse_appstream_xml(include_str!("../tests/fixtures/bl545-releases.xml"))
        .unwrap()
        .remove(0)
}
#[test]
fn bl545_parses_release_attributes_markup_and_catalog_timestamps() {
    let app = app();
    assert_eq!(app.releases.len(), 7);
    assert_eq!(app.releases[0].version, "7.2");
    assert_eq!(app.releases[0].date, "2026-11-27");
    assert_eq!(app.releases[0].release_type, "stable");
    assert!(app.releases[0].description.contains("clearer"));
    assert!(app.releases[0]
        .description
        .contains("Improve search & export."));
    assert!(!app.releases[0].description.contains('<'));
    assert_eq!(
        app.releases[2].date, "2025-01-01",
        "catalog timestamps take precedence over date"
    );
    assert!(app.releases[3].description.is_empty());
}

use crate::{
    state::{ClickAction, StoreState, Tab},
    version_history::Action,
};
use sankasi_toolkit::{
    render::Renderer,
    text::{draw_text_top, FontCache},
};
use sankasi_ui::theme::Theme;
fn state() -> StoreState {
    let mut s = StoreState::new_for_test();
    let app = app();
    s.odrs_cache.seed_offline(&app.id, "offline fixture");
    s.catalog = crate::store_core::catalog::Catalog::new(vec![app.clone()]);
    s.active_tab = Tab::AppPage;
    s.selected_app = Some(app);
    s
}
/// BL9010 (BL5283, newer): the app page's v3 detail layout has the What's New card, not the expandable version list; the version-history
/// component itself (BL545) is unchanged and is drawn here the way a page hosting it does.
fn draw_history(r: &mut Renderer, theme: &Theme, s: &StoreState, bottom: i32) {
    r.clear(theme.token("bg").unwrap_or(theme.bg));
    let releases = s.selected_app.as_ref().map(|a| a.releases.items.clone()).unwrap_or_default();
    crate::version_history::draw(r, theme, &mut FontCache::new(13.0), 272, 100, 700, bottom, &s.version_history, &releases);
}
fn hist_click(s: &mut StoreState, x: i32, y: i32, _w: u32) -> ClickAction {
    if s.version_history.click(x, y) { ClickAction::Redraw } else { ClickAction::None }
}
fn frame(s: &StoreState, theme: &Theme, scale: f32) -> Renderer {
    let mut r = Renderer::new_scaled_f(1000, 950, scale);
    draw_history(&mut r, theme, s, 940);
    r
}
fn click(s: &mut StoreState, action: Action) {
    let rect = s
        .version_history
        .hits
        .borrow()
        .iter()
        .find(|h| h.action == action)
        .expect("a real visible control must exist")
        .rect;
    assert_eq!(
        hist_click(s, rect.0 + rect.2 / 2, rect.1 + rect.3 / 2, 1000),
        ClickAction::Redraw
    );
}
fn rendered_text_visible(
    r: &Renderer,
    s: &StoreState,
    value: &str,
    inset: i32,
    colour: [u8; 3],
) -> bool {
    let (x, y, _, h) = s.version_history.viewport.get();
    let mut probe = Renderer::new_scaled_f(400, 36, r.scale_f());
    probe.clear([0; 3]);
    draw_text_top(&mut probe, &mut FontCache::new(13.0), 0, 0, value, colour);
    let ink = sankasi_toolkit::render::rgb_to_u32(colour);
    let (pw, _) = probe.size_px();
    let points: Vec<_> = probe
        .pixels()
        .iter()
        .enumerate()
        .filter_map(|(i, &p)| (p == ink).then_some((i as u32 % pw, i as u32 / pw)))
        .collect();
    assert!(
        points.len() > 10,
        "probe must contain real glyph ink: {value}"
    );
    let (rw, rh) = r.size_px();
    // BL5597/BL5604 (newer): the app page's content column moved with the 220 px v3 sidebar, so the text's inset inside the viewport is not
    // the old fixed value; the probe slides over the first 80 logical px (the same glyph-exact match)
    let _ = inset;
    (0..80).any(|d| {
        let px = r.px(x + d) as u32;
        (r.px(y).max(0) as u32..r.px(y + h).max(0) as u32).any(|py| {
            points.iter().all(|&(dx, dy)| {
                px + dx < rw
                    && py + dy < rh
                    && py + dy < r.px(y + h) as u32
                    && r.pixels()[((py + dy) * rw + px + dx) as usize] == ink
            })
        })
    })
}
fn notes_visible(r: &Renderer, s: &StoreState, theme: &Theme, value: &str) -> bool {
    rendered_text_visible(r, s, value, 24, crate::design::tones(theme).1)
}

#[test]
fn bl545_real_page_clicks_expand_independently_and_keyboard_collapses_notes() {
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1.0, 1.25, 2.0] {
            let mut s = state();
            let first = frame(&s, &theme, scale);
            assert!(rendered_text_visible(
                &first,
                &s,
                "v7.2 - 2026-11-27",
                20,
                theme.fg
            ));
            assert!(notes_visible(&first, &s, &theme, "Fix crashes."));
            assert!(!notes_visible(
                &first,
                &s,
                &theme,
                "Older independent notes."
            ));
            click(&mut s, Action::Toggle(1));
            let expanded = frame(&s, &theme, scale);
            assert!(notes_visible(&expanded, &s, &theme, "Fix crashes."));
            assert!(notes_visible(
                &expanded,
                &s,
                &theme,
                "Older independent notes."
            ));
            let mut focus = crate::focusnav::StoreFocus::new();
            focus.sync(&s, 1000);
            assert!(focus.fm.focus_key("history-version-1"));
            let crate::focusnav::Outcome::Click(x, y) =
                focus.key(sankasi_toolkit::focus::KEY_SPACE, &Default::default())
            else {
                panic!("Space must activate the real history control")
            };
            assert_eq!(hist_click(&mut s, x, y, 1000), ClickAction::Redraw);
            let collapsed = frame(&s, &theme, scale);
            assert!(!notes_visible(
                &collapsed,
                &s,
                &theme,
                "Older independent notes."
            ));
            assert!(s.version_history.expanded.contains(&0));
            s.open_app_page("bl545-history");
            assert_eq!(s.version_history.expanded, [0].into_iter().collect());
            assert_eq!(s.version_history.scroll.get(), 0);
        }
    }
}
#[test]
fn bl545_every_version_and_untruncated_long_notes_are_reachable_with_real_scroll_controls() {
    let mut s = state();
    let theme = Theme::dark();
    s.selected_app.as_mut().unwrap().releases.items[0].description = (0..50)
        .map(|i| format!("Detailed change number {i} keeps the complete release note.\n"))
        .collect::<String>()
        + "TAIL SENTINEL";
    let mut seen_tail = false;
    for turn in 0..50 {
        let image = frame(&s, &theme, 1.0);
        seen_tail |= notes_visible(&image, &s, &theme, "TAIL SENTINEL");
        if !s
            .version_history
            .hits
            .borrow()
            .iter()
            .any(|h| h.action == Action::Scroll(160))
        {
            break;
        }
        if turn == 0 {
            let mut focus = crate::focusnav::StoreFocus::new();
            focus.sync(&s, 1000);
            assert!(focus.fm.focus_key("history-down"));
            let crate::focusnav::Outcome::Click(x, y) =
                focus.key(sankasi_toolkit::focus::KEY_ENTER, &Default::default())
            else {
                panic!("Enter must activate history scrolling")
            };
            assert_eq!(hist_click(&mut s, x, y, 1000), ClickAction::Redraw);
        } else {
            click(&mut s, Action::Scroll(160));
        }
    }
    assert!(
        seen_tail,
        "a note beyond the former three-line cap must actually be painted"
    );
    assert!(
        s.version_history
            .hits
            .borrow()
            .iter()
            .any(|h| h.action == Action::Toggle(6)),
        "the seventh release cannot be hidden behind an inert older-versions label"
    );
    click(&mut s, Action::Toggle(6));
    let _ = frame(&s, &theme, 1.0);
    click(&mut s, Action::Scroll(160));
    let image = frame(&s, &theme, 1.0);
    assert!(notes_visible(
        &image,
        &s,
        &theme,
        "Oldest reachable release."
    ));
    assert_eq!(
        s.version_history.scroll.get(),
        s.version_history.max_scroll.get()
    );
    let (x, y, w, h) = s.version_history.viewport.get();
    for hit in s
        .version_history
        .hits
        .borrow()
        .iter()
        .filter(|h| matches!(h.action, Action::Toggle(_)))
    {
        assert!(
            hit.rect.0 >= x
                && hit.rect.1 >= y
                && hit.rect.0 + hit.rect.2 <= x + w
                && hit.rect.1 + hit.rect.3 <= y + h
        );
    }
    // After collapsing a long entry, the saved scroll position must be clamped.
    s.version_history.expanded.clear();
    let _ = frame(&s, &theme, 1.0);
    assert!(s.version_history.scroll.get() <= s.version_history.max_scroll.get());
    let dir = std::env::temp_dir().join("dev-bl545");
    std::fs::create_dir_all(&dir).unwrap();
    let rgba: Vec<_> = image
        .pixels()
        .iter()
        .flat_map(|p| {
            [
                ((p >> 16) & 255) as u8,
                ((p >> 8) & 255) as u8,
                (p & 255) as u8,
                255,
            ]
        })
        .collect();
    tiny_skia::Pixmap::from_vec(rgba, tiny_skia::IntSize::from_wh(1000, 950).unwrap())
        .unwrap()
        .save_png(dir.join("oldest-release.png"))
        .unwrap();
}
#[test]
fn bl545_empty_notes_and_empty_history_are_honest_and_have_no_stale_controls() {
    let mut s = state();
    s.version_history.expanded.clear();
    s.version_history.expanded.insert(3);
    let theme = Theme::light();
    let image = frame(&s, &theme, 1.0);
    assert!(notes_visible(
        &image,
        &s,
        &theme,
        "No release notes provided."
    ));
    s.selected_app.as_mut().unwrap().releases.items.clear();
    let _ = frame(&s, &theme, 1.0);
    assert!(s.version_history.hits.borrow().is_empty());
    assert_eq!(s.version_history.max_scroll.get(), 0);
    assert!(!s.version_history.scroll_by(160));
}
#[test]
fn bl545_dep11_catalog_keeps_all_release_notes_dates_and_markup() {
    let yaml = include_str!("../tests/fixtures/bl545-releases.yml");
    let apps = crate::store_core::dep11::parse_dep11(std::io::Cursor::new(yaml), "fixture");
    let releases = &apps[0].releases.items;
    assert_eq!(releases.len(), 2);
    assert_eq!(releases[0].version, "2.0");
    assert_eq!(releases[0].date, "2025-01-01");
    assert!(releases[0].description.contains("Fixed a bug."));
    assert!(!releases[0].description.contains('<'));
    assert!(!releases[0].description.contains("ignoré"));
    assert_eq!(releases[1].date, "2024-01-01");
    assert!(releases[1].description.contains("Old notes."));
}
#[test]
fn bl545_default_release_description_wins_over_localized_siblings() {
    let apps=parse_appstream_xml("<components><component><pkgname>local-notes</pkgname><releases><release version='1'><description xml:lang='fr'><p>Français.</p></description><description><p>Default notes.</p></description></release></releases></component></components>").unwrap();
    assert_eq!(apps[0].releases[0].description, "Default notes.");
}

#[test]
fn bl545_short_window_scroll_steps_overlap_and_notes_stay_above_the_footer() {
    let mut s = state();
    let theme = Theme::light();
    s.selected_app.as_mut().unwrap().releases.items[0].description = (0..18)
        .map(|i| format!("Compact change {i}.\n"))
        .collect::<String>();
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..50 {
        let mut image = Renderer::new(1000, 600);
        draw_history(&mut image, &theme, &s, 572);
        let (_, y, _, h) = s.version_history.viewport.get();
        assert!(
            y + h <= 572,
            "history must not paint under the Store footer"
        );
        for i in 0..18 {
            if notes_visible(&image, &s, &theme, &format!("Compact change {i}.")) {
                seen.insert(i);
            }
        }
        let next = s
            .version_history
            .hits
            .borrow()
            .iter()
            .find_map(|hit| match hit.action {
                Action::Scroll(dy) if dy > 0 => Some(dy),
                _ => None,
            });
        let Some(dy) = next else { break };
        assert!(dy < h, "short windows need overlapping scroll pages");
        click(&mut s, Action::Scroll(dy));
    }
    assert_eq!(
        seen.len(),
        18,
        "every note line must actually be readable in the short viewport"
    );
}
