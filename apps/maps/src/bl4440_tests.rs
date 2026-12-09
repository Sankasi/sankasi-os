//! BL4440 (design apps review 5 Dec, design-review/apps-20261205-0503/review.md, Maps 1/5): no unlabeled schematic map. The shipped window
//! (`honest`) shows a "no map" state with a retry and the map source while its tiles come from a stand-in source with no real places, and the
//! real tiles otherwise; a location label says where the map is; the zoom buttons stay clear of the attribution and the scale bar.
use crate::model::*;
use crate::ui::*;
use sankasi_appui::*;
use sankasi_toolkit::render::Renderer;
use sankasi_ui::theme::Theme;

const W: u32 = 1200;
const H: u32 = 800;

/// A tile source with real places: the fixture's tiles, not marked as a stand-in.
struct Real(FixtureSource);
impl TileSource for Real {
    fn fetch(&mut self, id: TileId) -> Result<Tile, String> {
        self.0.fetch(id)
    }
}

fn ui(source: Box<dyn TileSource>, honest: bool) -> MapsUi {
    let tiles = TileProvider::new(source, Box::new(MemoryCache::default()), Box::new(FixtureNetwork::default()));
    let mut ui = MapsUi::new(tiles, Box::new(FixtureSearch::default()), Box::new(FixtureRouter), Box::new(FixtureOpener::default()));
    ui.tiles.fetch_budget = 10_000;
    ui.honest = honest;
    ui.reduced_motion = true;
    ui.tick(1000.0);
    ui
}

fn frame(ui: &mut MapsUi, fonts: &mut Fonts) -> Renderer {
    let theme = Theme::dark();
    let mut buf = Renderer::new(W, H);
    ui.draw(&mut buf, &theme, fonts, (W, H));
    // a second frame: tiles fetched in the first are drawn
    ui.draw(&mut buf, &theme, fonts, (W, H));
    buf
}

fn overlaps(a: (i32, i32, i32, i32), b: (i32, i32, i32, i32)) -> bool {
    a.0 < b.0 + b.2 && b.0 < a.0 + a.2 && a.1 < b.1 + b.3 && b.1 < a.1 + a.3
}

fn count(buf: &Renderer, c: [u8; 3]) -> usize {
    buf.pixels().iter().filter(|p| sankasi_toolkit::render::u32_to_rgb(**p) == c).count()
}

/// The stand-in source in the shipped window: no invented map, a card that says why, and both ways out work.
#[test]
fn bl4440_a_stand_in_source_shows_an_honest_no_map_state_with_retry_and_map_source() {
    let mut fonts = Fonts::new();
    let mut u = ui(Box::new(FixtureSource::default()), true);
    let buf = frame(&mut u, &mut fonts);
    assert!(u.no_map, "a stand-in source is not shown as a map");
    let theme = Theme::dark();
    // no schematic: the fixture's roads (the border colour, 2 px strokes across every tile) are not drawn; the map is the plain surface
    let surface = tok(&theme, "surface");
    let (card, retry, source) = MapsUi::no_map_rects(W as i32, H as i32);
    let corner = sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(200 * W + 300) as usize]);
    assert_eq!(corner, surface, "outside the card the window is the plain surface, no invented map");
    let mut with_map = ui(Box::new(Real(FixtureSource::default())), true);
    let map = frame(&mut with_map, &mut fonts);
    let road = tok(&theme, "border");
    assert!(count(&map, road) > count(&buf, road) + 1000, "the fixture's roads are drawn only as a real map");
    // the card and its two buttons are there, focusable, and inside the window
    assert!(card.0 >= MARGIN && card.0 + card.2 <= W as i32 - MARGIN);
    let tree: Vec<String> = u.tree().nodes.iter().map(|n| n.name.clone()).collect();
    assert!(tree.iter().any(|n| n == "Try again") && tree.iter().any(|n| n == "Choose map source"), "the ways out are in the accessibility tree: {tree:?}");
    let accent = tok(&theme, "accent");
    let mid = sankasi_toolkit::render::u32_to_rgb(buf.pixels()[((retry.1 + retry.3 / 2) as u32 * W + (retry.0 + 8) as u32) as usize]);
    assert_eq!(mid, accent, "Try again is a primary button");
    // the map source opens its sheet; try again says what happened
    assert!(u.activate("map:source") || u.sheet == Sheet::Provider);
    assert_eq!(u.sheet, Sheet::Provider);
    u.sheet = Sheet::None;
    u.activate("map:retry");
    assert_eq!(u.toast.as_ref().map(|t| t.0.as_str()), Some("Still no map service"));
    let _ = source;
}

/// A real source in the shipped window shows its map: no "no map" card.
#[test]
fn bl4440_a_real_source_shows_the_map() {
    let mut fonts = Fonts::new();
    let mut u = ui(Box::new(Real(FixtureSource::default())), true);
    frame(&mut u, &mut fonts);
    assert!(!u.no_map);
    assert!(!u.tree().nodes.iter().any(|n| n.name == "Choose map source"), "no no-map card over a real map");
}

/// Where the map is: the pin's place when there is one, else the coordinates at the centre; bottom left, clear of the zoom buttons.
#[test]
fn bl4440_the_location_label_names_the_map_context() {
    let mut fonts = Fonts::new();
    let mut u = ui(Box::new(Real(FixtureSource::default())), true);
    u.cam.center = LatLon { lat: 51.5074, lon: -0.1278 };
    assert_eq!(u.location_label(), "51.5074\u{00b0} N, 0.1278\u{00b0} W");
    u.drop_pin(LatLon { lat: 51.501, lon: -0.119 }, "Blue Door Cafe");
    assert_eq!(u.location_label(), "Blue Door Cafe");
    frame(&mut u, &mut fonts);
    let r = u.location_rect(&fonts, H as i32);
    assert_eq!((r.0, r.1 + r.3), (MARGIN, H as i32 - MARGIN), "bottom left, on the margin");
    let (plus, minus) = zoom_rects(W as i32, H as i32, 0);
    assert!(!overlaps(r, plus) && !overlaps(r, minus));
}

/// The zoom buttons never cover the attribution or the scale bar (design: "the attribution overlay obscures the lower zoom control"), at the
/// default and the minimum window size.
#[test]
fn bl4440_zoom_buttons_stay_clear_of_the_attribution_and_the_scale_bar() {
    let fonts = Fonts::new();
    let attribution = "\u{00a9} OpenStreetMap contributors";
    for (w, h) in [(W as i32, H as i32), (MIN_SIZE.0 as i32, MIN_SIZE.1 as i32)] {
        let (plus, minus) = zoom_rects(w, h, 0);
        // draw_attribution: 20 px high, 8 px padding, on the bottom margin, its right edge at corner_right
        let ow = text_w(&fonts.caption, attribution) + 16;
        let attr = (corner_right(w) - ow, h - MARGIN - 20, ow, 20);
        // draw_scale_bar: its label from by - 2 and its bar to by + 22, by = h - MARGIN - 56; at most 200 px wide, right edge at corner_right
        let by = h - MARGIN - 36 - 20;
        let scale = (corner_right(w) - 200, by - 2, 200, 24);
        for (name, z) in [("zoom in", plus), ("zoom out", minus)] {
            assert!(!overlaps(z, attr), "{w}x{h}: {name} {z:?} covers the attribution {attr:?}");
            assert!(!overlaps(z, scale), "{w}x{h}: {name} {z:?} covers the scale bar {scale:?}");
            assert!(z.1 >= 0);
        }
        assert!(minus.1 - (plus.1 + plus.3) >= 4, "the two zoom buttons are apart");
    }
}

/// BL4924: the shipped redraw loop presents through the shared glass path, and
/// the production painter's frame is mostly alpha 0 (the compositor's acrylic
/// backdrop) with the app's ink opaque, in BOTH themes.
#[test]
fn bl4924_the_maps_window_is_glass_in_both_themes() {
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/app.rs")).unwrap();
    assert!(src.contains("vibrancy::present_glass(&mut window"),
        "BL4924: the maps app must present its window through the shared glass path");
    for dark in [true, false] {
        let theme = if dark { Theme::dark() } else { Theme::light() };
        let mut black = Renderer::new(W, H);
        let mut white = Renderer::new(W, H);
        let mut fonts = Fonts::new();
        let mut u = ui(Box::new(FixtureSource::default()), true);
        let argb = sankasi_toolkit::vibrancy::glass_argb(&mut black, &mut white, &theme, |b, t| {
            u.draw(b, t, &mut fonts, (W, H));
            u.draw(b, t, &mut fonts, (W, H));
        });
        let a = |p: &u32| (p >> 24) & 0xFF;
        let clear = argb.iter().filter(|p| a(p) == 0).count();
        assert!(clear * 2 > argb.len(), "dark={dark}: most of the frame is the acrylic backdrop (alpha 0), got {clear}/{}", argb.len());
        assert!(argb.iter().any(|p| a(p) == 255), "dark={dark}: the app's ink is opaque on the glass");
    }
}
