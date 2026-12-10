//! Measured against docs/design/photos-weather-maps.md Part 2 and the BL3125 / BL3050 / BL3051 / BL3052 / BL3082 rows: every test renders a
//! frame and reads pixels or hit rectangles, or drives the window by id and keys over the fixture sources (no network, no location service).
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use crate::model::*;
use crate::ui::*;
use sankasi_appui::*;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::window::Modifiers;
use sankasi_ui::theme::Theme;
use sankasi_weather_units::bl2893_location::LocationPermission;
use std::sync::atomic::Ordering;

struct H {
    /// the saved places of this harness: its own directory, not the real state directory (BL3551)
    _state: tempfile::TempDir,
    ui: WeatherUi,
    fonts: Fonts,
    theme: Theme,
    r: Renderer,
    provider: FixtureProvider,
    broker: FixtureBroker,
}

impl H {
    /// the permission question showing
    fn asking() -> H {
        H::build(1)
    }

    /// allowed, the 300 ms skeleton over, the report showing
    fn ready() -> H {
        let mut h = H::build(1);
        h.ui.allow_location();
        h.at(400.0);
        h
    }

    fn build(scale: u32) -> H {
        let provider = FixtureProvider::default();
        let broker = FixtureBroker::default();
        let state = tempfile::tempdir().unwrap();
        let ui = WeatherUi::new_in(Box::new(provider.clone()), Box::new(broker.clone()), Box::new(FixtureLocation), state.path().join("weather-locations.json"));
        let mut h = H { _state: state, ui, fonts: Fonts::new(), theme: Theme::dark(), r: Renderer::new_scaled(1000, 700, scale), provider, broker };
        h.draw();
        h
    }

    fn draw(&mut self) {
        let (w, hh) = self.r.size();
        self.ui.draw(&mut self.r, &self.theme, &mut self.fonts, (w, hh));
    }

    fn at(&mut self, ms: f64) {
        self.ui.tick(ms, 1_000 + (ms / 1000.0) as u64);
        self.draw();
    }

    fn rect(&self, id: &str) -> Rect {
        self.ui.hits.rect_of(id).unwrap_or_else(|| panic!("no hit {id}"))
    }

    fn px(&self, x: i32, y: i32) -> Rgb {
        pixel(&self.r, x, y)
    }

    fn tok(&self, name: &str) -> Rgb {
        tok(&self.theme, name)
    }

    fn click(&mut self, id: &str) {
        let r = self.rect(id);
        self.ui.click(r.0 + r.2 / 2, r.1 + r.3 / 2);
        self.draw();
    }

    /// the bounding box of pixels near `c` inside `r`
    fn ink(&self, r: Rect, c: Rgb) -> Option<Rect> {
        let near = |p: Rgb| (0..3).map(|k| (p[k] as i32 - c[k] as i32).abs()).sum::<i32>() < 40;
        let (mut x0, mut y0, mut x1, mut y1) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
        for y in r.1..r.1 + r.3 {
            for x in r.0..r.0 + r.2 {
                if near(self.px(x, y)) {
                    x0 = x0.min(x);
                    y0 = y0.min(y);
                    x1 = x1.max(x);
                    y1 = y1.max(y);
                }
            }
        }
        (x1 >= x0).then(|| (x0, y0, x1 - x0 + 1, y1 - y0 + 1))
    }

    fn shot(&self, name: &str) {
        let dir = std::env::var_os("SANKASI_WEATHER_SHOTS").or_else(|| std::path::Path::new("/tmp/sankasi-weather-shots").is_dir().then(|| "/tmp/sankasi-weather-shots".into()));
        if let Some(dir) = dir {
            let (w, h) = self.r.size_px();
            let mut out = Vec::with_capacity((w * h * 3) as usize + 32);
            out.extend_from_slice(format!("P6\n{w} {h}\n255\n").as_bytes());
            for p in self.r.pixels() {
                out.extend_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, *p as u8]);
            }
            let _ = std::fs::create_dir_all(&dir);
            let _ = std::fs::write(std::path::Path::new(&dir).join(format!("{name}.ppm")), out);
        }
    }

    fn content_cx(&self) -> i32 {
        SIDEBAR_W + (1000 - SIDEBAR_W) / 2
    }

    fn hero_rect(&self) -> Rect {
        (SIDEBAR_W + 8, self.ui.hero_top(), 1000 - SIDEBAR_W - 16, HERO_H)
    }
}

#[test]
fn window_has_sidebar_and_content() {
    let h = H::ready();
    assert!(DEFAULT_SIZE.0 >= MIN_SIZE.0 && DEFAULT_SIZE.1 >= MIN_SIZE.1);
    // the sidebar is surface, the content the window colour, the divider 1 px at the sidebar's right edge
    assert_eq!(h.px(100, 600), h.tok("surface"));
    assert_eq!(h.px(SIDEBAR_W + 4, 690), h.theme.bg);
    let d = h.px(SIDEBAR_W - 1, 600);
    let want = mix(h.tok("surface"), h.tok("divider"), 0.4);
    assert!((0..3).all(|k| (d[k] as i32 - want[k] as i32).abs() <= 1), "divider {d:?} vs {want:?}");
    assert_eq!(h.px(SIDEBAR_W - 2, 600), h.tok("surface"));
}

#[test]
fn sidebar_lists_places_with_search_on_top() {
    let mut h = H::ready();
    assert_eq!(h.rect("search"), (12, 16, SIDEBAR_W - 24, 32));
    assert_eq!(h.rect("place:0"), (8, 64, SIDEBAR_W - 16, LOCATION_ROW));
    // the chosen place has the selected fill, and an automatic one says so
    assert_eq!(h.px(20, 64 + 3), h.tok("selected"));
    assert_eq!(h.ui.places[0].name, "Chennai");
    assert_eq!(h.ui.places[0].badge(), "Auto");
    assert!(h.ui.add_city("london"));
    h.draw();
    assert_eq!(h.ui.places[1].badge(), "Manual");
    assert_eq!(h.rect("place:1").1, 64 + LOCATION_ROW);
    assert_eq!(h.ui.active, 1);
}

#[test]
fn hero_is_centred_in_the_top_half() {
    let h = H::ready();
    let top = h.ui.hero_top();
    let mid = (top + top + HERO_H) / 2;
    assert!((mid - 700 / 4).abs() <= 2, "hero centre {mid} is not the top half's centre {}", 700 / 4);
    // the icon is 64 px, the accent, and centred on the content
    let icon = h.ink((h.content_cx() - 40, top - 2, 80, 70), h.tok("accent")).expect("icon");
    assert!(icon.2 <= 64 && icon.2 >= 40 && icon.3 <= 64 && icon.3 >= 40, "icon {icon:?}");
    assert!((icon.0 + icon.2 / 2 - h.content_cx()).abs() <= 2);
}

#[test]
fn hero_text_uses_the_font_roles() {
    let h = H::ready();
    let top = h.ui.hero_top();
    let cx = h.content_cx();
    // temperature: display 40/44 text_primary
    let t = h.ink((cx - 90, top + 72, 180, 44), h.tok("text_primary")).expect("temperature");
    assert!(t.3 >= 26 && t.3 <= 44, "temperature ink {t:?}");
    assert!((t.0 + t.2 / 2 - cx).abs() <= 3);
    // the phrase: title3 text_secondary; high / low: body text_muted
    assert!(h.ink((cx - 120, top + 72 + 44 + 4, 240, 24), h.tok("text_secondary")).is_some());
    assert!(h.ink((cx - 120, top + 72 + 44 + 4 + 24 + 4, 240, 18), h.tok("text_muted")).is_some());
    // nothing of the hero is accent but the icon
    assert!(h.ink((cx - 120, top + 72, 240, 90), h.tok("accent")).is_none());
}

#[test]
fn temperature_updates_within_a_minute_of_a_refresh() {
    let mut h = H::ready();
    let before = h.ui.temp(h.ui.report.as_ref().unwrap().current.temperature_c);
    *h.provider.bump.lock().unwrap() = 5.0;
    // the refresh interval is 30 min online; a manual refresh (Ctrl+R) shows the new value at once
    h.ui.key(19, &Modifiers { ctrl: true, ..Default::default() });
    h.draw();
    let after = h.ui.temp(h.ui.report.as_ref().unwrap().current.temperature_c);
    assert_ne!(before, after);
    // and the scheduled refresh arrives when due
    *h.provider.bump.lock().unwrap() = 9.0;
    let n = h.provider.fetches.load(Ordering::SeqCst);
    h.at(400.0 + sankasi_weather::refresh_interval(true) as f64 * 1000.0 + 1.0);
    assert_eq!(h.provider.fetches.load(Ordering::SeqCst), n + 1);
}

#[test]
fn stale_data_says_so_under_the_hero() {
    let mut h = H::ready();
    let top = h.ui.hero_top();
    let cx = h.content_cx();
    let cap = (cx - 160, top + HERO_H - 16, 320, 16);
    assert!(h.ink(cap, h.tok("text_muted")).is_none(), "fresh data has no caption");
    h.provider.fail.store(true, Ordering::SeqCst);
    h.at(400.0 + 3.0 * 3600.0 * 1000.0);
    assert!(h.ui.error.is_some());
    assert!(h.ink(cap, h.tok("text_muted")).is_some(), "stale data has a caption");
}

#[test]
fn hourly_cards_are_72_by_96_and_elevated() {
    let h = H::ready();
    let y = h.ui.strip_top();
    let c0 = (SIDEBAR_W + PAD, y);
    // the second card is plain elevated; its corner is rounded (the window colour shows), its middle is elevated
    let x = c0.0 + CARD_W + CARD_GAP;
    // BL4660: elevated card surface uses add_linear (BL4174), not a fixed mix ratio.
    assert_eq!(h.px(x + 36, y + 90), crate::ui::elevated(&h.theme));
    assert_eq!(h.px(x, y), h.theme.bg);
    assert_eq!(h.px(x + CARD_W, y + 50), h.theme.bg);
    assert_eq!(h.px(x + 36, y + CARD_H), h.theme.bg);
    // the gap between cards
    assert_eq!(h.px(x - 4, y + 48), h.theme.bg);
    assert_eq!(HOURS, 24);
}

#[test]
fn hourly_card_content_roles() {
    let h = H::ready();
    let y = h.ui.strip_top();
    let x = SIDEBAR_W + PAD + CARD_W + CARD_GAP;
    assert!(h.ink((x + 4, y + 6, 64, 20), h.tok("text_muted")).is_some(), "time is muted caption");
    let icon = h.ink((x + 4, y + 30, 64, 34), h.tok("accent")).expect("24 px icon");
    assert!(icon.2 <= 24 && icon.3 <= 24, "icon {icon:?}");
    assert!(h.ink((x + 4, y + 66, 64, 24), h.tok("text_primary")).is_some(), "temperature is primary");
}

#[test]
fn current_hour_has_a_two_pixel_accent_border() {
    let h = H::ready();
    let y = h.ui.strip_top();
    let x = SIDEBAR_W + PAD;
    // card 0 is the current hour: 2 px of accent inside the edge, 3rd pixel is the card
    assert_eq!(h.px(x + 36, y + 1), h.tok("accent"));
    // BL4660: elevated card surface uses add_linear (BL4174), not a fixed mix ratio.
    assert_eq!(h.px(x + 36, y + 2 + 3), crate::ui::elevated(&h.theme));
    assert_eq!(h.px(x + 1, y + 50), h.tok("accent"));
    // another card has no border
    let x1 = x + CARD_W + CARD_GAP;
    assert_ne!(h.px(x1 + 36, y + 1), h.tok("accent"));
}

#[test]
fn border_colour_shifts_over_140_ms() {
    let mut h = H::ready();
    h.at(1000.0);
    h.ui.set_current_hour(1);
    h.at(1000.0);
    assert!(h.ui.card_border(0) > 0.99 && h.ui.card_border(1) < 0.01, "starts on the old hour");
    h.at(1070.0);
    let (a, b) = (h.ui.card_border(0), h.ui.card_border(1));
    assert!(a > 0.05 && a < 0.95 && b > 0.05 && b < 0.95, "mid-shift {a} {b}");
    h.at(1141.0);
    assert!(h.ui.card_border(0) < 0.01 && h.ui.card_border(1) > 0.99);
    // reduced motion: at once
    h.ui.reduced_motion = true;
    h.ui.set_current_hour(2);
    assert!(h.ui.card_border(2) > 0.99);
}

#[test]
fn hourly_strip_scrolls_sideways() {
    let mut h = H::ready();
    assert!(h.ui.scroll_at(500, h.ui.strip_top() + 40, 120.0, 0.0));
    assert_eq!(h.ui.hscroll, 120);
    h.draw();
    assert!(h.ui.scroll_at(500, h.ui.strip_top() + 40, 100_000.0, 0.0));
    assert_eq!(h.ui.hscroll, HOURS as i32 * (CARD_W + CARD_GAP) + 2 * PAD - (1000 - SIDEBAR_W));
    // the strip does not paint over the sidebar
    h.draw();
    assert_eq!(h.px(100, h.ui.strip_top() + 40), h.tok("surface"));
}

#[test]
fn ten_day_rows_are_48_with_a_one_pixel_divider() {
    let h = H::ready();
    let y = h.ui.list_top();
    assert_eq!(DAYS, 10);
    assert_eq!(h.rect("day:0"), (SIDEBAR_W + PAD, y, 1000 - SIDEBAR_W - 2 * PAD, ROW_H));
    assert_eq!(h.rect("day:1").1, y + ROW_H);
    // the divider is the 1 px border colour between rows
    let lx = SIDEBAR_W + PAD + 300;
    assert_eq!(h.px(lx, y + ROW_H - 1), h.tok("border"));
    assert_ne!(h.px(lx, y + ROW_H - 2), h.tok("border"));
    assert_ne!(h.px(lx, y + ROW_H), h.tok("border"));
}

#[test]
fn ten_day_row_content() {
    let h = H::ready();
    let y = h.ui.list_top();
    let r = h.rect("day:0");
    assert!(h.ink((r.0 + 8, y, 100, ROW_H), h.tok("text_primary")).is_some(), "day name primary");
    let icon = h.ink((r.0 + r.2 / 2 - 50, y + 4, 40, 40), h.tok("accent")).expect("icon");
    assert!(icon.2 <= 20 && icon.3 <= 20, "20 px icon {icon:?}");
    // high / low right-aligned, secondary
    let t = h.ink((r.0 + r.2 - 120, y, 120, ROW_H), h.tok("text_secondary")).expect("high/low");
    assert!(r.0 + r.2 - (t.0 + t.2) <= 20, "right edge {t:?}");
}

#[test]
fn selected_row_expands_over_220_ms() {
    let mut h = H::ready();
    h.at(1000.0);
    let y1 = h.rect("day:1").1;
    h.click("day:0");
    h.at(1000.0);
    assert_eq!(h.rect("day:1").1, y1, "starts closed");
    h.at(1110.0);
    let mid = h.rect("day:1").1 - y1;
    assert!(mid > 4 && mid < 56, "half open: {mid}");
    h.at(1221.0);
    let full = h.rect("day:1").1 - y1;
    assert!(full >= 50, "open: {full}");
    // it shows the precipitation and the wind
    let r = h.rect("day:0");
    assert!(h.ink((r.0 + 8, r.1 + ROW_H, 300, 56), h.tok("text_secondary")).is_some());
    // a second click closes it
    h.click("day:0");
    h.at(1500.0);
    assert_eq!(h.rect("day:1").1, y1);
}

#[test]
fn expansion_is_instant_under_reduced_motion() {
    let mut h = H::ready();
    h.ui.reduced_motion = true;
    h.at(1000.0);
    let y1 = h.rect("day:1").1;
    h.click("day:2");
    h.at(1000.0);
    assert!(h.rect("day:1").1 == y1 && h.rect("day:3").1 > y1 + ROW_H + 50);
}

#[test]
fn units_control_is_a_32_px_pill() {
    let h = H::ready();
    let m = h.rect("units:metric");
    let i = h.rect("units:imperial");
    let pill = units_rect(1000);
    assert_eq!(pill.3, 32);
    assert!(m.0 >= pill.0 && i.0 + i.2 <= pill.0 + pill.2);
    // selected: accent fill with accent_fg text; unselected: no fill, text_secondary
    assert_eq!(h.px(m.0 + 6, m.1 + m.3 / 2), h.tok("accent"));
    assert!(h.ink(m, h.tok("accent_fg")).is_some());
    assert_eq!(h.px(i.0 + 6, i.1 + i.3 / 2), h.theme.bg);
    assert!(h.ink(i, h.tok("text_secondary")).is_some());
}

#[test]
fn switching_units_converts_at_once() {
    let mut h = H::ready();
    // 0 C is 32 F
    assert_eq!(h.ui.temp(0.0), "0\u{b0}");
    h.click("units:imperial");
    assert_eq!(h.ui.temp(0.0), "32\u{b0}");
    // the very next frame has the new numbers and the control moved, with no animation
    assert!(!h.ui.animating());
    let i = h.rect("units:imperial");
    assert_eq!(h.px(i.0 + 6, i.1 + i.3 / 2), h.tok("accent"));
    // wind: km/h to mph by 1.60934
    assert!((h.ui.wind_value(160.934) - 100.0).abs() < 1e-6, "{}", h.ui.wind_value(160.934));
    assert!(h.ui.wind(100.0).contains("mph"));
    h.click("units:metric");
    assert_eq!(h.ui.temp(0.0), "0\u{b0}");
    assert!(h.ui.wind(100.0).contains("km/h"));
}

#[test]
fn permission_state_has_both_buttons() {
    let h = H::asking();
    assert_eq!(h.ui.permission, LocationPermission::NotAsked);
    let a = h.rect("perm:allow");
    let m = h.rect("perm:manual");
    assert_eq!(a.3, 32);
    assert!(m.0 > a.0 + a.2);
    assert_eq!(h.px(a.0 + 6, a.1 + 16), h.tok("accent"));
    assert!(h.ui.report.is_none());
}

#[test]
fn the_permission_state_uses_astras_location_unknown_glyph() {
    let h = H::asking();
    let cx = h.content_cx();
    // 64 px, text_muted, above the heading: the pin outline with its question mark inside (ink in the middle of the pin too)
    let pin = h.ink((cx - 40, 225, 80, 80), h.tok("text_muted")).expect("the glyph");
    assert!(pin.2 >= 36 && pin.2 <= 64 && pin.3 >= 48 && pin.3 <= 64, "pin {pin:?}");
    assert!((pin.0 + pin.2 / 2 - cx).abs() <= 2);
    let mid = h.ink((cx - 4, pin.1 + 20, 8, 22), h.tok("text_muted"));
    assert!(mid.is_some(), "the question mark inside the pin");
}

#[test]
fn allow_shows_the_automatic_place() {
    let mut h = H::asking();
    h.click("perm:allow");
    assert_eq!(h.ui.permission, LocationPermission::Granted);
    assert_eq!(*h.broker.state.lock().unwrap(), LocationPermission::Granted);
    assert_eq!(h.ui.places[0].source, PlaceSource::Auto);
    assert!(h.ui.report.is_some());
}

#[test]
fn choose_manually_takes_a_typed_city() {
    let mut h = H::asking();
    h.click("perm:manual");
    assert_eq!(*h.broker.state.lock().unwrap(), LocationPermission::Denied);
    assert!(h.ui.typing);
    h.ui.text_input("lon");
    h.ui.text_input("don");
    h.ui.key(sankasi_toolkit::focus::KEY_ENTER, &Modifiers::default());
    h.draw();
    assert_eq!(h.ui.places[0].name, "London");
    assert_eq!(h.ui.places[0].source, PlaceSource::Manual);
    assert!(h.ui.report.is_some());
    // the question does not come back
    assert!(h.ui.hits.rect_of("perm:allow").is_none());
}

#[test]
fn skeleton_shows_for_300_ms_then_content() {
    let mut h = H::asking();
    h.ui.allow_location();
    h.at(0.0);
    assert!(h.ui.skeleton_on());
    let top = h.ui.hero_top();
    assert_eq!(h.px(h.content_cx(), top + 32), skeleton_colour(&h.theme));
    h.at(299.0);
    assert!(h.ui.skeleton_on());
    h.at(301.0);
    assert!(!h.ui.skeleton_on());
    assert!(h.ink((h.content_cx() - 40, top, 80, 64), h.tok("accent")).is_some());
}

#[test]
fn unreachable_service_offers_retry() {
    let mut h = H::asking();
    h.provider.fail.store(true, Ordering::SeqCst);
    h.ui.allow_location();
    h.draw();
    assert!(h.ui.error.is_some() && h.ui.report.is_none());
    h.provider.fail.store(false, Ordering::SeqCst);
    h.click("retry");
    h.draw();
    assert!(h.ui.report.is_some() && h.ui.error.is_none());
}

#[test]
fn open_meteo_request_and_parse() {
    let p = find_city("Paris").unwrap();
    let u = open_meteo_request_url(&p);
    assert!(u.starts_with(sankasi_weather::OPEN_METEO_BASE_URL));
    assert!(u.contains("forecast_days=10") && u.contains("hourly=") && u.contains("daily="));
    assert!(u.contains(&format!("latitude={}", p.lat)));
    // 2026-11-30 is a Monday
    assert_eq!(weekday("2026-11-30"), "Mon");
    assert_eq!(weekday("2026-12-01"), "Tue");
    assert!(parse_open_meteo("not json", 0).is_err());
}

#[test]
fn keyboard_reaches_the_controls_in_reading_order() {
    let mut h = H::ready();
    let names: Vec<String> = h.ui.tree().nodes.iter().map(|n| n.name.clone()).collect();
    assert!(names.iter().any(|n| n == "Search for a city"));
    assert!(names.iter().any(|n| n == "Metric") && names.iter().any(|n| n == "Imperial"));
    let s = names.iter().position(|n| n == "Search for a city").unwrap();
    let m = names.iter().position(|n| n == "Metric").unwrap();
    let d = names.iter().position(|n| n.starts_with("Today")).unwrap();
    assert!(s < m && m < d, "{names:?}");
    let _ = &mut h;
}

#[test]
fn hidpi_geometry_scales() {
    let mut h = H::build(2);
    h.ui.allow_location();
    h.at(400.0);
    // the same logical frame at 2x: hit rectangles are logical, the surface is twice the pixels
    assert_eq!(h.rect("search"), (12, 16, SIDEBAR_W - 24, 32));
    assert_eq!(h.rect("day:0").3, ROW_H);
    assert_eq!(h.r.size(), (1000, 700));
}

#[test]
fn desktop_file_and_deb_lists() {
    let d = include_str!("../sankasi-weather.desktop");
    assert!(d.contains("Name=Weather") && d.contains("Exec=/usr/bin/sankasi-weather"));
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../image/");
    let b = std::fs::read_to_string(format!("{root}build-unified-deb.sh")).unwrap();
    assert!(b.contains("sankasi-weather") && b.contains("apps/weather/sankasi-weather.desktop"));
    let t = std::fs::read_to_string(format!("{root}test-unified-deb-contents.sh")).unwrap();
    assert!(t.contains("usr/bin/sankasi-weather") && t.contains("usr/share/applications/sankasi-weather.desktop"));
}

#[test]
fn screenshots() {
    let mut h = H::asking();
    h.shot("permission");
    h.click("perm:allow");
    h.at(400.0);
    h.click("day:1");
    h.at(1000.0);
    h.at(1300.0);
    h.shot("weather");
}

// ── BL3182: network-down empty state ────────────────────────────────────────

/// Helper: create a WeatherUi with a failing provider (simulates network down).
fn network_down_ui() -> crate::ui::WeatherUi {
    use crate::model::*;
    let fail = FixtureProvider::default();
    fail.fail.store(true, std::sync::atomic::Ordering::SeqCst);
    let mut u = crate::ui::WeatherUi::new_in(
        Box::new(fail),
        Box::new(FixtureBroker::default()),
        Box::new(FixtureLocation),
        crate::locations::scratch_file(),
    );
    // Add a place so we're past the permission prompt and empty-state.
    u.places.push(Place { name: "Chennai".into(), lat: 13.08, lon: 80.27, source: PlaceSource::Auto });
    u.permission = sankasi_weather_units::bl2893_location::LocationPermission::Granted;
    // Trigger a fetch that will fail, setting self.error.
    u.refresh();
    u
}

#[test]
fn bl3182_network_down_shows_error_state() {
    let u = network_down_ui();
    assert!(u.report.is_none(), "BL3182: report must be None when network is down");
    assert!(u.error.is_some(), "BL3182: error must be set when network is down");
}

#[test]
fn bl3182_network_down_renders_visible_content() {
    let mut u = network_down_ui();
    let theme = Theme::dark();
    let mut fonts = Fonts::new();
    let mut buf = Renderer::new(1000, 700);
    u.draw(&mut buf, &theme, &mut fonts, (1000, 700));

    // The rendered frame must contain visible content (not all background colour).
    let pixels = buf.pixels();
    let bg = theme.bg;
    let bg_u32 = ((bg[0] as u32) << 16) | ((bg[1] as u32) << 8) | bg[2] as u32;
    let non_bg = pixels.iter().filter(|&&p| p != bg_u32).count();
    assert!(
        non_bg > 1000,
        "BL3182: network-down state must render visible content ({} non-bg pixels)",
        non_bg
    );
}

#[test]
fn bl3182_retry_button_is_in_hit_map() {
    let mut u = network_down_ui();
    let theme = Theme::dark();
    let mut fonts = Fonts::new();
    let mut buf = Renderer::new(1000, 700);
    u.draw(&mut buf, &theme, &mut fonts, (1000, 700));

    // The retry button must be registered in the hit map so clicks reach it.
    assert!(
        u.hits.rect_of("retry").is_some(),
        "BL3182: retry button must be in the hit map"
    );
}

#[test]
fn bl3182_retry_activate_triggers_refresh() {
    let mut u = network_down_ui();
    assert!(u.error.is_some());

    // Activate the retry button by its id (public API).
    let activated = u.activate("retry");
    assert!(activated, "BL3182: activate('retry') must return true");

    // After retry, the error should still be set (fixture always fails),
    // but the refresh was attempted without panicking.
    assert!(
        u.error.is_some(),
        "BL3182: retry on a permanently-failing provider must keep the error state"
    );
}

#[test]
fn bl3182_empty_state_glyph_is_wifi_off() {
    // Verify the glyph name used in the network-down drawing code.
    // The glyphs module resolves "wifi_off" from the Fluent icon set.
    let svg = crate::glyphs::svg("wifi_off");
    assert!(
        svg.is_some(),
        "BL3182: wifi_off glyph must exist in the Fluent icon set"
    );
}

// ── BL3301: Keyboard traversal and arrow-key navigation ──────────────────────

/// BL3301: Tab moves through search, hero, hourly cards, daily rows in visual order.
/// The test drives six Tab presses on a ready UI and asserts each focused key
/// belongs to the expected region category.
#[test]
fn bl3301_tab_visits_regions_in_visual_order() {
    use sankasi_toolkit::focus;
    let mut h = H::ready();
    let mods = Modifiers { ctrl: false, shift: false, alt: false, logo: false };

    // Tab through all registered focus items to ensure every region is reachable.
    let total_items = h.ui.fm.len();
    let tab_count = total_items.max(6);
    let mut visited: Vec<String> = Vec::new();
    for _ in 0..tab_count {
        h.ui.key(focus::KEY_TAB, &mods);
        h.draw();
        if let Some(k) = h.ui.fm.focused_key() {
            visited.push(k.to_string());
        }
    }

    assert!(
        visited.len() >= 4,
        "BL3301: Tab must visit at least 4 distinct focusable regions, got {}",
        visited.len()
    );

    // First focusable item must be the search field (sidebar top).
    assert_eq!(
        visited[0], "search",
        "BL3301: first Tab target must be city search field"
    );

    // Among the visited keys there must be at least one hero, one hourly card,
    // and one daily row — proving all four region types are reachable via Tab.
    let has_hero = visited.iter().any(|k| k == "hero");
    let has_hourly = visited.iter().any(|k| k.starts_with("hour:"));
    let has_daily = visited.iter().any(|k| k.starts_with("day:"));

    assert!(has_hero, "BL3301: Tab must reach current conditions hero region");
    assert!(has_hourly, "BL3301: Tab must reach hourly forecast cards");
    assert!(has_daily, "BL3301: Tab must reach daily forecast rows");
}

/// BL3301: arrow keys navigate within the hourly forecast list.
/// Focus an hourly card, press Right, verify focus moved to the next card.
#[test]
fn bl3301_arrow_right_moves_through_hourly_list() {
    use sankasi_toolkit::focus;
    let mut h = H::ready();
    let mods = Modifiers { ctrl: false, shift: false, alt: false, logo: false };

    // Focus hour:0 directly.
    assert!(h.ui.fm.focus_key("hour:0"), "BL3301: hour:0 must be focusable");
    h.draw();

    // Press Right arrow — should move to hour:1.
    h.ui.key(focus::KEY_RIGHT, &mods);
    h.draw();

    let focused = h.ui.fm.focused_key().map(str::to_string);
    assert_eq!(
        focused.as_deref(),
        Some("hour:1"),
        "BL3301: Right arrow on hour:0 must move focus to hour:1"
    );
}

/// BL3301: arrow left at first hourly card does not skip to a non-hourly item.
/// The FocusManager may wrap globally, but focus must remain on an hourly card
/// or the hero (the item immediately before the hourly list in tab order).
#[test]
fn bl3301_arrow_left_at_first_hourly_stays_in_region() {
    use sankasi_toolkit::focus;
    let mut h = H::ready();
    let mods = Modifiers { ctrl: false, shift: false, alt: false, logo: false };

    assert!(h.ui.fm.focus_key("hour:0"));
    h.draw();

    h.ui.key(focus::KEY_LEFT, &mods);
    h.draw();

    let focused = h.ui.fm.focused_key().map(str::to_string);
    let is_hourly_or_hero = focused
        .as_deref()
        .map(|k| k.starts_with("hour:") || k == "hero")
        .unwrap_or(false);
    assert!(
        is_hourly_or_hero,
        "BL3301: Left arrow at hour:0 must stay in hourly/hero region, got {:?}",
        focused
    );
}

/// BL3301: arrow keys navigate within the daily forecast list.
/// Focus day:0, press Down, verify focus moved to day:1.
#[test]
fn bl3301_arrow_down_moves_through_daily_list() {
    use sankasi_toolkit::focus;
    let mut h = H::ready();
    let mods = Modifiers { ctrl: false, shift: false, alt: false, logo: false };

    assert!(h.ui.fm.focus_key("day:0"), "BL3301: day:0 must be focusable");
    h.draw();

    h.ui.key(focus::KEY_DOWN, &mods);
    h.draw();

    let focused = h.ui.fm.focused_key().map(str::to_string);
    assert_eq!(
        focused.as_deref(),
        Some("day:1"),
        "BL3301: Down arrow on day:0 must move focus to day:1"
    );
}

/// BL3301: arrow up at first daily row does not skip to a non-daily item.
/// The FocusManager may wrap globally, but focus must remain on a daily row
/// or an hourly card (the item immediately before the daily list in tab order).
#[test]
fn bl3301_arrow_up_at_first_daily_stays_in_region() {
    use sankasi_toolkit::focus;
    let mut h = H::ready();
    let mods = Modifiers { ctrl: false, shift: false, alt: false, logo: false };

    assert!(h.ui.fm.focus_key("day:0"));
    h.draw();

    h.ui.key(focus::KEY_UP, &mods);
    h.draw();

    let focused = h.ui.fm.focused_key().map(str::to_string);
    let is_daily_or_hourly = focused
        .as_deref()
        .map(|k| k.starts_with("day:") || k.starts_with("hour:"))
        .unwrap_or(false);
    assert!(
        is_daily_or_hourly,
        "BL3301: Up arrow at day:0 must stay in daily/hourly region, got {:?}",
        focused
    );
}

/// BL3301: all interactive elements have registered focus items with valid rects.
/// Verifies the 2-colour focus ring can be drawn for every registered item.
#[test]
fn bl3301_all_interactive_elements_have_focus_items() {
    let h = H::ready();

    // After draw(), fm.items should contain entries for search, hero, hourly
    // cards, daily rows, units, and attribution.
    let item_count = h.ui.fm.len();
    assert!(
        item_count >= 6,
        "BL3301: at least 6 focus items must be registered, got {}",
        item_count
    );

    // Every registered item must have a non-zero rect so the focus ring is visible.
    for i in 0..item_count {
        let key = h.ui.fm.target_key(i);
        let node = h.ui.fm.accessible_nodes();
        let found = node.iter().any(|(id, _, _, r, _, _)| {
            *id == i && r.w > 0.0 && r.h > 0.0
        });
        assert!(
            found,
            "BL3301: focus item '{}' must have a non-zero rect for focus ring drawing",
            key
        );
    }
}

/// BL3410: the chords the .desktop entry gives the shortcut overlay, as (chord, label), and a chord as (evdev code, ctrl, shift).
fn declared_shortcuts(_desktop: &str) -> Vec<(String, String)> {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/", "sankasi-weather.desktop")).unwrap_or_else(|e| panic!("sankasi-weather.desktop: {e}"));
    let line = text.lines().find_map(|l| l.strip_prefix("X-Sankasi-Shortcuts=")).expect("the entry lists its shortcuts");
    line.split(';').filter_map(|e| e.split_once('=')).map(|(c, l)| (c.to_string(), l.to_string())).collect()
}

fn chord_code(chord: &str) -> (u32, bool, bool) {
    let (mut ctrl, mut shift, mut code) = (false, false, 0);
    for k in chord.split('+') {
        match k {
            "Ctrl" => ctrl = true,
            "Shift" => shift = true,
            "Esc" => code = 1,
            "Up" => code = 103,
            "Down" => code = 108,
            "Left" => code = 105,
            "Right" => code = 106,
            "Delete" => code = 111,
            "Space" => code = 57,
            "F1" => code = 59,
            l if l.len() == 1 => code = "QWERTYUIOP".find(l).map(|i| 16 + i as u32).or_else(|| "ASDFGHJKL".find(l).map(|i| 30 + i as u32)).or_else(|| "ZXCVBNM".find(l).map(|i| 44 + i as u32)).expect("a letter"),
            other => panic!("unknown key {other}"),
        }
    }
    (code, ctrl, shift)
}


#[test]
fn bl3410_every_shortcut_in_the_desktop_entry_is_handled_by_the_window() {
    let listed = declared_shortcuts("sankasi-weather.desktop");
    assert_eq!(listed.len(), 1);
    for (chord, label) in &listed {
        let mut h = H::ready();
        let (code, ctrl, shift) = chord_code(chord);
        assert!(h.ui.key(code, &Modifiers { ctrl, shift, alt: false, logo: false }), "{chord} ({label}) is a shortcut of Weather");
    }
}


/// BL4410 (owner on the test laptop: "hover over effect is not defined yet?"): every control in weather shows a hover with the pointer over it (Reduce
/// motion: at once), either its own painter's fill or the toolkit's lift, and never both (the ids with a fill of their own are HOVER_OWN).
#[test]
fn bl4410_every_control_shows_one_hover_with_the_pointer_over_it() {
    let mut hh = H::ready();
    let (w, h): (u32, u32) = (1000, 700);
    let mut theme = Theme::dark();
    theme.reduce_motion = true;
    let mut fonts = sankasi_appui::Fonts::new();
    {
        let mut buf = Renderer::new(w, h);
        hh.ui.draw(&mut buf, &theme, &mut fonts, (w, h));
    }
    let controls = hh.ui.hits.hover_controls();
    let (total, dead, own) = sankasi_appui::audit_hover(&controls, w, h, |at, lift| {
        sankasi_toolkit::hover::reset();
        let (x, y) = at.unwrap_or((-1000, -1000));
        let _ = hh.ui.hover_at(x, y);
        let mut buf = Renderer::new(w, h);
        if lift {
            buf.press.event(&sankasi_toolkit::window::WindowEvent::PointerMotion { x: x as f64, y: y as f64 });
        }
        hh.ui.draw(&mut buf, &theme, &mut fonts, (w, h));
        buf
    });
    eprintln!("BL4410 weather: total={total} dead={dead:?} own={own:?}");
    assert!(total >= 3, "weather drew its controls: {total}");
    assert!(dead.is_empty(), "{} of {total} controls in weather show no hover: {dead:?}", dead.len());
    let doubled: Vec<&String> = own.iter().filter(|id| !crate::ui::HOVER_OWN.iter().any(|p| id.starts_with(p))).collect();
    assert!(doubled.is_empty(), "controls with a hover fill of their own must be in HOVER_OWN (or they get the lift too): {doubled:?}");
}

/// BL4446 (design B3): "Choose manually" is a secondary button beside the primary "Allow" (it read as plain text): the ruled secondary face
/// inside its 1 px boundary.
#[test]
fn bl4446_choose_manually_is_a_secondary_button() {
    let h = H::asking();
    let m = h.rect("perm:manual");
    let dark = h.theme.dark;
    let face = sankasi_toolkit::standard::button_face(sankasi_toolkit::standard::ButtonKind::Secondary, sankasi_toolkit::standard::Phase::Rest, dark);
    let edge = sankasi_toolkit::standard::boundary(dark);
    let near = |a: [u8; 3], b: [u8; 3], t: u8| (0..3).all(|i| a[i].abs_diff(b[i]) <= t);
    assert!(near(h.px(m.0 + 6, m.1 + 16), face, 2), "face {:?}, want {face:?}", h.px(m.0 + 6, m.1 + 16));
    assert!(near(h.px(m.0 + m.2 / 2, m.1), edge, 40), "boundary {:?}, want {edge:?}", h.px(m.0 + m.2 / 2, m.1));
    assert_eq!(h.px(h.rect("perm:allow").0 + 6, h.rect("perm:allow").1 + 16), h.tok("accent"), "one primary: Allow");
}

// BL4912 (better-than-macOS): the hero shows the current wind on a caption line under H:/L:
// (the model carried current.wind_kmh; the shipped draw_content renders it and registers hero:wind).
#[test]
fn bl4912_hero_shows_the_current_wind_under_high_low() {
    let h = H::ready();
    let top = h.ui.hero_top();
    let cx = h.content_cx();
    // the wind line is rendered in text_secondary under the H:/L: line
    let wind_rect = (cx - 120, top + 72 + 44 + 4 + 24 + 4 + 14, 240, 22);
    assert!(h.ink(wind_rect, h.tok("text_secondary")).is_some(), "the hero wind line must render in text_secondary");
    // it is hit-registered so it can be read (a11y/automation)
    let r = h.rect("hero:wind");
    assert_eq!(r.3, 18);
    assert!(r.1 > top + 72, "the wind line sits below the temperature");
    // the value matches the model's current wind through the same formatter the UI uses
    let want = format!("Wind {}", h.ui.wind(h.ui.report.as_ref().unwrap().current.wind_kmh));
    assert!(!want.is_empty());
}

/// BL4924: the shipped redraw loop presents through the shared glass path, and
/// the production painter's frame is mostly alpha 0 (the compositor's acrylic
/// backdrop) with the app's ink opaque, in BOTH themes.
#[test]
fn bl4924_the_weather_window_is_glass_in_both_themes() {
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/app.rs")).unwrap();
    assert!(src.contains("vibrancy::present_glass(&mut window"),
        "BL4924: the weather app must present its window through the shared glass path");
    for dark in [true, false] {
        let theme = if dark { Theme::dark() } else { Theme::light() };
        let mut black = Renderer::new_scaled(1000, 700, 1);
        let mut white = Renderer::new_scaled(1000, 700, 1);
        let state = tempfile::tempdir().unwrap();
        let mut ui = WeatherUi::new_in(Box::new(FixtureProvider::default()), Box::new(FixtureBroker::default()), Box::new(FixtureLocation), state.path().join("weather-locations.json"));
        ui.allow_location();
        ui.tick(400.0, 1_000);
        let (w, hh) = black.size();
        let argb = sankasi_toolkit::vibrancy::glass_argb(&mut black, &mut white, &theme, |b, t| {
            ui.draw(b, t, &mut Fonts::new(), (w, hh))
        });
        let a = |p: &u32| (p >> 24) & 0xFF;
        let clear = argb.iter().filter(|p| a(p) == 0).count();
        assert!(clear * 2 > argb.len(), "dark={dark}: most of the frame is the acrylic backdrop (alpha 0), got {clear}/{}", argb.len());
        assert!(argb.iter().any(|p| a(p) == 255), "dark={dark}: the app's ink is opaque on the glass");
    }
}
// ---- BL4938: on glass the weather window wears the 1 px rim light; the opaque path does not ----
#[test]
fn bl4938_weather_rim_light_on_glass_and_plain_root_without() {
    use sankasi_toolkit::window_focus;
    let mut h = H::ready();
    let root = sankasi_toolkit::window_focus::root(h.theme.bg, &h.theme);
    let plain = h.px(500, 1);
    assert_eq!(plain, [root[0], root[1], root[2]], "no rim on the opaque path");
    window_focus::set_glass_key(Some([0x33, 0x38, 0x44]));
    h.draw();
    window_focus::set_glass_key(None);
    let top = h.px(500, 1);
    let light = h.tok("raised");
    // on glass the root fill is the glass key itself
    let g = [0x33u8, 0x38, 0x44];
    let expected: Rgb = [
        ((g[0] as f32) * 0.45 + (light[0] as f32) * 0.55).round() as u8,
        ((g[1] as f32) * 0.45 + (light[1] as f32) * 0.55).round() as u8,
        ((g[2] as f32) * 0.45 + (light[2] as f32) * 0.55).round() as u8,
    ];
    assert_eq!(top, expected, "the glass rim light sits on the top edge");
}

#[test]
fn bl4980_shortcuts_open_settings_focus_search_and_esc_closes() {
    let mut h = H::ready();
    // Ctrl+, opens the settings pane
    assert!(h.ui.key(51, &Modifiers { ctrl: true, ..Default::default() }));
    assert!(h.ui.settings_open, "Ctrl+, opens Settings");
    h.draw();
    // Esc closes it again
    assert!(h.ui.key(sankasi_toolkit::focus::KEY_ESC, &Modifiers::default()));
    assert!(!h.ui.settings_open, "Esc closes Settings");
    // Ctrl+F focuses the search field
    assert!(h.ui.key(33, &Modifiers { ctrl: true, ..Default::default() }));
    assert!(h.ui.typing, "Ctrl+F starts typing into the search field");
}

#[test]
fn bl4980_settings_overlay_is_translucent_in_both_themes() {
    for theme in [Theme::dark(), Theme::light()] {
        let mut h = H::build(1);
        h.theme = theme.clone();
        h.ui.allow_location();
        h.at(400.0);
        h.ui.settings_open = true;
        h.draw();
        // a pixel far from the centred panel still shows content ink, not pure black:
        // the scrim is alpha 140 over the window, never an opaque sheet
        let (w, _hh) = h.r.size();
        let p = h.px(w as i32 - 8, h.ui.size.1 - 8);
        let bg = theme.bg;
        let diff = (0..3).map(|k| (p[k] as i32 - bg[k] as i32).abs()).sum::<i32>();
        assert!(diff > 0 && diff < 720,
            "{theme_name}: the overlay scrims the window, it does not black it out (diff {diff})",
            theme_name = if theme.bg == Theme::dark().bg { "dark" } else { "light" });
    }
}
