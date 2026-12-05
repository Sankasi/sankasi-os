//! BL3501: the Custom tile source, through the window: the map source sheet, the template field and its validation, the error caption, the
//! reload and the tiles that come from a server (a local one here), measured against docs/design/maps-greeter-lockcard.md Part 1.
use crate::custom_tiles;
use crate::model::*;
use crate::provider::{ProviderConfig, TileProviderKind};
use crate::ui::*;
use sankasi_appui::*;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::window::Modifiers;
use sankasi_ui::theme::Theme;
use std::io::{Read, Write};
use std::sync::{Arc, Mutex};

fn png_bytes(c: [u8; 3]) -> Vec<u8> {
    let mut out = vec![];
    {
        let mut e = png::Encoder::new(&mut out, 4, 4);
        e.set_color(png::ColorType::Rgb);
        e.set_depth(png::BitDepth::Eight);
        let mut w = e.write_header().unwrap();
        let data: Vec<u8> = (0..16).flat_map(|_| c).collect();
        w.write_image_data(&data).unwrap();
    }
    out
}

/// A tile server on localhost: every request is answered with a PNG of one colour; the paths asked for are kept.
fn server(c: [u8; 3]) -> (String, Arc<Mutex<Vec<String>>>) {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let paths = Arc::new(Mutex::new(Vec::new()));
    let p2 = paths.clone();
    let body = png_bytes(c);
    std::thread::spawn(move || {
        for s in l.incoming().flatten() {
            let (mut s, p, body) = (s, p2.clone(), body.clone());
            std::thread::spawn(move || {
                let mut buf = [0u8; 2048];
                let n = s.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                if let Some(path) = req.lines().next().and_then(|l| l.split(' ').nth(1)) {
                    p.lock().unwrap().push(path.to_string());
                }
                let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                let _ = s.write_all(&body);
            });
        }
    });
    (format!("http://127.0.0.1:{port}"), paths)
}

struct H {
    ui: MapsUi,
    fonts: Fonts,
    theme: Theme,
    r: Renderer,
}

impl H {
    fn new() -> H {
        let tiles = TileProvider::new(Box::new(FixtureSource::default()), Box::new(MemoryCache::default()), Box::new(FixtureNetwork::default()));
        let mut ui = MapsUi::new(tiles, Box::new(FixtureSearch::default()), Box::new(FixtureRouter), Box::new(FixtureOpener::default()));
        ui.tiles.fetch_budget = 10_000;
        let mut h = H { ui, fonts: Fonts::new(), theme: Theme::dark(), r: Renderer::new_scaled(1200, 800, 1) };
        h.draw();
        h
    }
    fn draw(&mut self) {
        let (w, hh) = self.r.size();
        self.ui.draw(&mut self.r, &self.theme, &mut self.fonts, (w, hh));
    }
    fn at(&mut self, ms: f64) {
        self.ui.tick(ms);
        self.draw();
    }
    fn click(&mut self, id: &str) {
        let r = self.ui.hits.rect_of(id).unwrap_or_else(|| panic!("no hit {id}"));
        self.ui.press(r.0 + r.2 / 2, r.1 + r.3 / 2);
        self.ui.release(r.0 + r.2 / 2, r.1 + r.3 / 2);
        self.draw();
    }
    fn px(&self, x: i32, y: i32) -> Rgb {
        pixel(&self.r, x, y)
    }
    fn tok(&self, n: &str) -> Rgb {
        tok(&self.theme, n)
    }
    fn type_url(&mut self, s: &str) {
        self.ui.text_input(s);
        self.draw();
    }
    fn key(&mut self, code: u32) {
        self.ui.key(code, &Modifiers::default());
        self.draw();
    }
    /// frames until the tiles that wait on the network are in
    fn settle(&mut self, from_ms: f64) -> f64 {
        let mut t = from_ms;
        for _ in 0..40 {
            t += 20.0;
            self.at(t);
            if !self.ui.loading {
                break;
            }
        }
        t
    }
}

fn near(a: Rgb, b: Rgb, tol: i32) -> bool {
    (0..3).all(|i| (a[i] as i32 - b[i] as i32).abs() <= tol)
}

const ENTER: u32 = sankasi_toolkit::focus::KEY_ENTER;
const BACKSPACE: u32 = 14;

#[test]
fn the_map_source_sheet_lists_the_providers_with_custom_last_and_custom_shows_its_field_with_the_placeholder_and_the_helper() {
    let mut h = H::new();
    h.click("search:provider");
    h.at(400.0);
    assert_eq!(h.ui.sheet, Sheet::Provider);
    let (osm, custom) = (h.ui.hits.rect_of("provider:osm").unwrap(), h.ui.hits.rect_of("provider:custom").unwrap());
    assert!(custom.1 > osm.1, "Custom is the last item");
    assert!(h.ui.hits.rect_of("provider:url").is_none(), "no field for OpenStreetMap");
    // the selected row: the selected fill and a 3 px accent marker at its left edge
    assert!(near(h.px(osm.0 + 1, osm.1 + 18), h.tok("accent"), 12), "3 px accent marker");
    h.click("provider:custom");
    h.at(800.0);
    let f = h.ui.hits.rect_of("provider:url").expect("the template field");
    assert_eq!((f.3, f.2.min(520)), (36, f.2), "36 px high");
    assert!(near(h.px(custom.0 + 1, custom.1 + 18), h.tok("accent"), 12), "Custom is the selected row now");
    // the placeholder is in the field and the helper under it, in text_muted: ink of that colour is on both
    let muted = h.tok("text_muted");
    let ink = |h: &H, r: (i32, i32, i32, i32)| (r.1..r.1 + r.3).flat_map(|y| (r.0..r.0 + r.2).map(move |x| (x, y))).filter(|&(x, y)| near(h.px(x, y), muted, 40)).count();
    assert!(ink(&h, (f.0 + 8, f.1 + 4, 200, 28)) > 15, "the placeholder is drawn");
    assert!(ink(&h, (f.0, f.1 + 36 + 2, 400, 18)) > 60, "the helper is drawn 4 px under the field");
    // until a valid template is saved the source is still OpenStreetMap's
    assert_eq!(h.ui.provider.kind, TileProviderKind::Osm);
}

#[test]
fn a_template_without_z_is_refused_with_a_danger_border_and_caption_the_old_tiles_stay_and_the_first_key_clears_it() {
    let mut h = H::new();
    h.click("search:provider");
    h.click("provider:custom");
    h.at(800.0);
    h.click("provider:url");
    let before = (h.px(600, 300), h.px(300, 250), h.px(900, 350));
    h.type_url("https://tiles.example.com/{x}/{y}.png");
    h.key(ENTER);
    h.at(1000.0);
    let f = h.ui.hits.rect_of("provider:url").unwrap();
    let danger = h.tok("danger");
    assert!(near(h.px(f.0 + f.2 / 2, f.1), danger, 12) || near(h.px(f.0 + f.2 / 2, f.1 + 1), danger, 12), "the border is danger");
    let caption = (f.1 + 36 + 4 + 16 + 4, 18);
    let n = (f.0..f.0 + 320).flat_map(|x| (caption.0..caption.0 + caption.1).map(move |y| (x, y))).filter(|&(x, y)| near(h.px(x, y), danger, 40)).count();
    assert!(n > 40, "the error caption is drawn in danger: {n}");
    assert_eq!(h.ui.provider.kind, TileProviderKind::Osm, "nothing was saved");
    assert_eq!((h.px(600, 300), h.px(300, 250), h.px(900, 350)), before, "the old tiles are as they were");
    // the first keystroke: the border goes back and the caption goes out over 140 ms
    h.key(BACKSPACE);
    h.at(1010.0);
    let mid = (f.0..f.0 + 320).flat_map(|x| (caption.0..caption.0 + caption.1).map(move |y| (x, y))).filter(|&(x, y)| near(h.px(x, y), danger, 40)).count();
    h.at(1200.0);
    let gone = (f.0..f.0 + 320).flat_map(|x| (caption.0..caption.0 + caption.1).map(move |y| (x, y))).filter(|&(x, y)| near(h.px(x, y), danger, 40)).count();
    assert!(mid < n && gone == 0, "the caption fades out: {n} then {mid} then {gone}");
    assert!(!near(h.px(f.0 + f.2 / 2, f.1), danger, 12), "the border is no longer danger");
}

#[test]
fn a_valid_template_is_saved_and_the_map_loads_its_tiles_from_that_server_fading_in_over_360_ms() {
    let (base, paths) = server([200, 30, 30]);
    let mut h = H::new();
    h.click("search:provider");
    h.click("provider:custom");
    h.click("provider:url");
    let before = h.px(600, 300);
    assert!(!near(before, [200, 30, 30], 30));
    h.type_url(&format!("{base}/{{s}}/{{z}}/{{x}}/{{y}}{{r}}.png"));
    h.at(2000.0);
    h.key(ENTER);
    assert_eq!(h.ui.provider.kind, TileProviderKind::Custom);
    assert_eq!(h.ui.provider.custom_url, format!("{base}/{{s}}/{{z}}/{{x}}/{{y}}{{r}}.png"));
    assert!(h.ui.editing_url, "the field keeps the focus");
    // just after the save the map is mostly the surface colour: it comes in over slow
    h.at(2000.0);
    let start = h.px(600, 300);
    let t = h.settle(2000.0);
    h.at(t + 400.0);
    let done = h.px(600, 300);
    assert!(near(done, [200, 30, 30], 12), "the tile of the server is on the map: {done:?} (at the start {start:?})");
    assert!(!near(start, [200, 30, 30], 12), "the new tiles had not come in yet at the start: {start:?}");
    let asked = paths.lock().unwrap().clone();
    assert!(!asked.is_empty() && asked.iter().all(|p| p.matches('/').count() == 4 && p.ends_with(".png") && ["/a/", "/b/", "/c/"].iter().any(|s| p.starts_with(s))), "tiles asked for by the template: {asked:?}");
}

#[test]
fn a_template_is_at_most_512_characters_and_a_source_with_an_attribution_shows_it() {
    let mut h = H::new();
    h.click("search:provider");
    h.click("provider:custom");
    h.click("provider:url");
    h.type_url(&"a".repeat(600));
    assert_eq!(h.ui.url_text.chars().count(), 512);
    // a custom source that has an attribution: read-only in the sheet and in the map's corner; none: no field
    let mut h = H::new();
    h.ui.load_provider(ProviderConfig { kind: TileProviderKind::Custom, custom_url: "http://127.0.0.1:9/{z}/{x}/{y}.png".into(), custom_attribution: "\u{a9} Example Maps".into() });
    assert_eq!(h.ui.attribution, "\u{a9} Example Maps");
    h.click("search:provider");
    h.at(800.0);
    let f = h.ui.hits.rect_of("provider:url").unwrap();
    let sec = h.tok("text_secondary");
    let n = (f.0..f.0 + 200).flat_map(|x| (f.1 + 36 + 4 + 16 + 12 + 22..f.1 + 36 + 4 + 16 + 12 + 40).map(move |y| (x, y))).filter(|&(x, y)| near(h.px(x, y), sec, 50)).count();
    assert!(n > 20, "the attribution line is in the sheet: {n}");
    let mut p = H::new();
    p.click("search:provider");
    p.click("provider:custom");
    p.at(800.0);
    assert_eq!(p.ui.attribution, "\u{a9} OpenStreetMap contributors");
}

#[test]
fn choosing_openstreetmap_again_returns_to_its_tiles_and_the_choice_is_what_the_window_starts_with() {
    let (base, _) = server([10, 200, 10]);
    let mut h = H::new();
    h.ui.apply_provider(ProviderConfig { kind: TileProviderKind::Custom, custom_url: format!("{base}/{{z}}/{{x}}/{{y}}.png"), ..Default::default() });
    assert_eq!(h.ui.provider.kind, TileProviderKind::Custom);
    h.click("search:provider");
    h.click("provider:osm");
    assert_eq!(h.ui.provider.kind, TileProviderKind::Osm);
    assert_eq!(h.ui.attribution, "\u{a9} OpenStreetMap contributors");
    let t = h.settle(0.0);
    h.at(t + 400.0);
    assert!(!near(h.px(600, 300), [10, 200, 10], 20), "OpenStreetMap's own tiles are drawn again");
    let mut g = H::new();
    g.ui.load_provider(h.ui.provider.clone());
    assert_eq!(g.ui.selected_kind, TileProviderKind::Osm);
    // the template that was kept comes back as Custom's field text
    assert!(custom_tiles::validate(&g.ui.url_text).is_ok());
}
