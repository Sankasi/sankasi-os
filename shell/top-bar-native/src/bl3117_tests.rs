//! BL3117, BL3118, BL3119: the launcher's Settings, Calculator and Unit Conversion providers, over the real Settings index and a fixture
//! of currency rates (no network).
use crate::quick::*;
use crate::search_all::*;
use sankasi_app_discovery::DiscoveredApp;

fn real_index() -> Vec<Pane> {
    parse_index(include_str!("../../../apps/settings/settings-index.json")).expect("the committed index parses")
}

fn rows(q: &str) -> Vec<Row> {
    build_rows(&Vec::<DiscoveredApp>::new(), q, &real_index(), &[], &[], 0)
}

// ---- BL3117 Settings ----

#[test]
fn night_finds_display_night_light_and_opens_that_section_by_its_link() {
    let r = rows("night");
    let hit = r.iter().find(|x| x.kind == RowKind::Pane && x.title == "Display \u{2192} Night Light").expect("Display -> Night Light");
    assert_eq!(hit.cmd, "sankasi-settings 'sankasi-settings://display/night-light'");
    assert_eq!(hit.sub, "Displays", "the category is the subtitle");
    assert!(!hit.icon.is_empty() && sankasi_ui::fx::icon_exists(&hit.icon), "the pane's own mark: {}", hit.icon);
    assert!(!hit.matches.is_empty(), "the match is marked in the title");
}

#[test]
fn a_pane_opens_by_its_link_and_every_symbol_is_a_known_glyph() {
    let r = rows("bluetooth");
    let hit = r.iter().find(|x| x.kind == RowKind::Pane && x.title == "Bluetooth").unwrap();
    assert_eq!(hit.cmd, "sankasi-settings 'sankasi-settings://bluetooth'");
    for p in real_index() {
        assert!(p.link.starts_with("sankasi-settings://"), "{} has no link", p.label);
        assert!(sankasi_ui::fx::icon_exists(&p.symbol), "{}: glyph {:?}", p.label, p.symbol);
        assert!(!p.category.is_empty(), "{} has no category", p.label);
    }
}

#[test]
fn keywords_from_the_vocabulary_files_find_their_section() {
    // "blue light" is a Night Light term in vocab/display.toml, not in any title
    let r = rows("blue light");
    assert!(r.iter().any(|x| x.title == "Display \u{2192} Night Light"), "{:?}", r.iter().map(|x| &x.title).collect::<Vec<_>>());
}

// ---- BL3118 Calculator ----

#[test]
fn the_calculator_shows_expression_equals_value_and_a_click_copies_the_value() {
    let r = rows("12 * 3 + sqrt(16)");
    assert_eq!(r[0].kind, RowKind::Answer);
    assert_eq!(r[0].title, "12 * 3 + sqrt(16) = 40");
    assert_eq!(r[0].sub, "Calculator");
    assert!(r[0].cmd.contains("printf %s '40' | wl-copy"), "{}", r[0].cmd);
    assert_eq!(r[0].id, "answer", "a calculation is instant: no fade");
}

#[test]
fn the_calculator_does_trigonometry_and_unit_aware_sums() {
    let d = |q: &str| answer_with(q, 0, None).map(|a| a.display).unwrap_or_default();
    assert_eq!(d("sin(0) + cos(0)"), "sin(0) + cos(0) = 1");
    assert_eq!(d("atan(1)*4"), "atan(1)*4 = 3.141592654");
    assert_eq!(d("5 km + 300 m"), "5 km + 300 m = 5.3 km");
    assert_eq!(d("2 h - 15 min"), "2 h - 15 min = 1.75 h");
    assert_eq!(answer_with("5 km + 300 m", 0, None).unwrap().copy, "5.3 km");
    assert_eq!(d("5 km + 3 kg"), "", "different dimensions");
    assert_eq!(d("5 + 3 km"), "");
}

#[test]
fn numbers_are_split_from_operators_for_the_two_type_roles() {
    let s = spans("12 * 3 + sqrt(16) = 40");
    let nums: Vec<&str> = s.iter().filter(|(_, n)| *n).map(|(t, _)| t.as_str()).collect();
    assert_eq!(nums, ["12", "3", "16", "40"]);
    assert!(s.iter().filter(|(_, n)| !*n).any(|(t, _)| t.contains('*')));
    assert_eq!(s.iter().map(|(t, _)| t.as_str()).collect::<String>(), "12 * 3 + sqrt(16) = 40", "nothing lost");
    assert_eq!(spans("1,000.5 km").iter().filter(|(_, n)| *n).count(), 1);
}

// ---- BL3119 Unit conversion ----

fn fixture_rates(fetched: i64) -> Rates {
    let xml = "<gesmes:Envelope><Cube><Cube time='2026-11-27'><Cube currency='USD' rate='1.2500'/><Cube currency='GBP' rate='0.8000'/><Cube currency='JPY' rate='160.00'/></Cube></Cube></gesmes:Envelope>";
    Rates::parse_ecb(xml, fetched).expect("parses")
}

#[test]
fn conversions_show_both_units_to_four_significant_digits() {
    let d = |q: &str| answer_with(q, 0, None).map(|a| a.display).unwrap_or_default();
    assert_eq!(d("1 mi to km"), "1 mi = 1.609 km");
    assert_eq!(d("25 C to F"), "25 \u{b0}C = 77 \u{b0}F");
    assert_eq!(d("5 kg to lb"), "5 kg = 11.02 lb");
    assert_eq!(d("100 km in mi"), "100 km = 62.14 mi");
    assert_eq!(sig_digits(12345.6, 4), "12350");
    assert_eq!(sig_digits(0.000123456, 4), "0.0001235");
    assert_eq!(sig_digits(-2.5, 4), "-2.5");
    let r = rows("1 mi to km");
    assert_eq!(r[0].id, "answer:convert", "a conversion fades in");
    assert_eq!(r[0].title, "1 mi = 1.609 km");
}

#[test]
fn currency_converts_with_offline_rates() {
    let r = fixture_rates(1_000);
    let a = answer_with("100 USD EUR", 2_000, Some(&r)).expect("pair syntax");
    assert_eq!(a.display, "100 USD = 80 EUR");
    assert_eq!(a.copy, "80 EUR");
    assert_eq!(answer_with("100 usd to gbp", 2_000, Some(&r)).unwrap().display, "100 USD = 64 GBP");
    assert_eq!(answer_with("1 eur in jpy", 2_000, Some(&r)).unwrap().display, "1 EUR = 160 JPY");
    assert_eq!(answer_with("100 USD EUR", 2_000, None), None, "no rates, no answer");
    assert_eq!(answer_with("100 USD XYZ", 2_000, Some(&r)), None);
    assert!(a.note.starts_with("Currency, rates from 27 Nov"), "{}", a.note);
    assert!(a.fades);
}

#[test]
fn rates_are_less_than_a_week_old_or_the_row_says_so() {
    let day = 86_400;
    let fresh = fixture_rates(10 * day);
    assert!(fresh.is_fresh(10 * day + 6 * day));
    assert!(!fresh.is_fresh(10 * day + 7 * day));
    let note = |now: i64| answer_with("1 USD EUR", now, Some(&fresh)).unwrap().note;
    assert!(!note(12 * day).contains("out of date"));
    assert!(note(30 * day).contains("out of date"));
}

#[test]
fn rates_refresh_weekly_from_the_feed_and_survive_a_failed_fetch() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sankasi/currency-rates.json");
    let xml = "<Cube time='2026-11-27'><Cube currency='USD' rate='1.2500'/></Cube>".to_string();
    let calls = std::cell::Cell::new(0);
    let fetch_ok = || {
        calls.set(calls.get() + 1);
        Some(xml.clone())
    };
    let day = 86_400;
    // none yet: fetched and saved
    let r = refresh_rates(100 * day, &path, &fetch_ok).unwrap();
    assert_eq!((r.date.as_str(), calls.get()), ("2026-11-27", 1));
    assert!(path.exists());
    // within a week: the file is used, nothing fetched
    refresh_rates(105 * day, &path, &fetch_ok).unwrap();
    assert_eq!(calls.get(), 1);
    // a week on: fetched again; a failing fetch keeps the old rates
    refresh_rates(108 * day, &path, &fetch_ok).unwrap();
    assert_eq!(calls.get(), 2);
    let kept = refresh_rates(120 * day, &path, &|| None).expect("old rates kept");
    assert_eq!(kept.fetched_secs, 108 * day);
    // a garbled feed is not saved over good rates
    assert!(Rates::parse_ecb("<html>", 0).is_none());
}

#[test]
fn the_ecb_feed_parses_and_round_trips() {
    let r = fixture_rates(5);
    assert_eq!(r.per_eur.len(), 3);
    assert_eq!(Rates::from_json(&r.to_json()), Some(r.clone()));
    assert!((r.convert(100.0, "USD", "GBP").unwrap() - 64.0).abs() < 1e-9);
    assert!(r.has("eur") && !r.has("zzz"));
}

// ---- the rows as drawn ----

fn draw_rows(q: &str) -> tiny_skia::Pixmap {
    use crate::draw::{draw_launcher, material_value, LauncherCtx, SelectionSpec};
    use sankasi_ui::theme::Theme;
    let theme = Theme::dark();
    let mut text = crate::text::TextRenderer::new(13.0);
    let mut icons = crate::app_icons::IconCache::default();
    let apps: Vec<DiscoveredApp> = vec![];
    let mut pm = tiny_skia::Pixmap::new(584, 480).unwrap();
    pm.fill(tiny_skia::Color::from_rgba8(theme.panel[0], theme.panel[1], theme.panel[2], 255));
    let mut ctx = LauncherCtx {
        text: &mut text, icons: &mut icons, apps: &apps, query: q, tab: 0, recents: &[], scroll: 0.0, scrolling: false, scroll_to: None, hover: None, press: None,
        selected_raw: 0, running: vec![], reduce_motion: true, fg: theme.fg, mut_: theme.mut_, accent: theme.accent, hover_c: theme.hover,
        sel: SelectionSpec::from_theme(&theme), menu_edge_alpha: material_value("popover", "edge_alpha", theme.dark, 0.12), menu: None, menu_hover: None,
        menu_pinned: false, info: None, panel: theme.panel, line: theme.token("border").unwrap_or(theme.line), rows: rows(q), drag: None, combine: None,
        folders: vec![], folder: None, shelf: None, shelf_hover: None, shelf_press: None, shelf_focus: None, launching: None, error: None,
        danger: [200, 60, 60], updates_badge: None,
            hover_start: None,
    };
    draw_launcher(&mut ctx, &mut pm, 584.0, 480.0, 1.0);
    pm
}

fn ink(pm: &tiny_skia::Pixmap, y0: u32, y1: u32) -> usize {
    let bg = pm.pixel(8, y0 + 2).unwrap();
    (y0..y1).flat_map(|y| (16..560).map(move |x| (x, y))).filter(|&(x, y)| pm.pixel(x, y).unwrap() != bg).count()
}

#[test]
fn the_answer_row_draws_numbers_and_operators() {
    let pm = draw_rows("12 * 3 + sqrt(16)");
    let y = crate::launcher_grid::GRID_Y as u32;
    assert!(ink(&pm, y + 4, y + 26) > 150, "the expression = value line has ink");
    assert!(ink(&pm, y + 28, y + 46) > 50, "the provider line has ink");
}

#[test]
fn a_settings_result_draws_its_mark_title_and_category() {
    let pm = draw_rows("night");
    let y = crate::launcher_grid::GRID_Y as u32;
    assert!(ink(&pm, y, y + 120) > 400);
}
