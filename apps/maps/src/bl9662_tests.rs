//! BL9662 (pc5audit/maps-source-recovery, P0): the no-map state's way out is source selection until a source is set up, and Retry only
//! after the source that IS set up fails; the selection kept on disk is a valid one.

use crate::model::*;
use crate::provider::{self, ProviderConfig, TileProviderKind};
use crate::ui::*;
use sankasi_appui::Fonts;
use sankasi_toolkit::render::Renderer;
use sankasi_ui::theme::Theme;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

/// A real tile source (not the stand-in): it refuses the first `fails` tiles it is asked for and gives them after. `asked` counts
/// every tile it was asked for.
struct FlakySource {
    fails: Arc<AtomicUsize>,
    asked: Arc<AtomicUsize>,
}

impl TileSource for FlakySource {
    fn is_placeholder(&self) -> bool {
        false
    }
    fn fetch(&mut self, _id: TileId) -> Result<Tile, String> {
        self.asked.fetch_add(1, Ordering::SeqCst);
        let refused = self
            .fails
            .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |n| if n > 0 { Some(n - 1) } else { None })
            .is_ok();
        if refused {
            return Err("the tile server could not be reached".into());
        }
        Ok(fixture_tile(TileId { z: 3, x: 1, y: 1 }))
    }
}

struct H {
    ui: MapsUi,
    fonts: Fonts,
    theme: Theme,
    r: Renderer,
}

impl H {
    fn new() -> H {
        H::with_source(Box::new(FixtureSource::default()))
    }

    fn with_source(source: Box<dyn TileSource>) -> H {
        let tiles = TileProvider::new(source, Box::new(MemoryCache::default()), Box::new(FixtureNetwork::default()));
        let mut ui = MapsUi::new(tiles, Box::new(FixtureSearch::default()), Box::new(FixtureRouter), Box::new(FixtureOpener::default()));
        ui.tiles.fetch_budget = 10_000;
        // the shipped window (app.rs) is honest about its tiles; these tests write nothing to disk unless they say so
        ui.honest = true;
        ui.persist = false;
        let mut h = H { ui, fonts: Fonts::new(), theme: Theme::dark(), r: Renderer::new_scaled(1200, 800, 1) };
        h.draw();
        h
    }

    fn draw(&mut self) {
        let (w, h) = self.r.size();
        self.ui.draw(&mut self.r, &self.theme, &mut self.fonts, (w, h));
    }

    fn click(&mut self, id: &str) {
        let r = self.ui.hits.rect_of(id).unwrap_or_else(|| panic!("no hit {id}"));
        self.ui.press(r.0 + r.2 / 2, r.1 + r.3 / 2);
        self.ui.release(r.0 + r.2 / 2, r.1 + r.3 / 2);
        self.draw();
    }

    fn has(&self, id: &str) -> bool {
        self.ui.hits.rect_of(id).is_some()
    }
}

/// No source is set up: the card offers "Choose map source" and no Retry (there is nothing to retry yet).
#[test]
fn bl9662_with_no_source_set_up_the_card_offers_the_source_and_no_retry() {
    let h = H::new();
    assert!(h.ui.no_map, "the stand-in source shows no invented map");
    assert!(h.has("map:source"), "source selection is the setup action");
    assert!(!h.has("map:retry"), "no Retry before a source is set up");
    assert!(!h.ui.tiles.configured(), "the stand-in is not a configured source");
}

/// A source that is set up and fails: the card says so and offers Retry, and Retry brings the map back when the source answers.
#[test]
fn bl9662_retry_appears_only_after_the_configured_source_fails_and_recovers_it() {
    // a window whose source answers: the map is drawn and no card comes up
    let ok = Arc::new(AtomicUsize::new(0));
    let h = H::with_source(Box::new(FlakySource { fails: ok, asked: Arc::new(AtomicUsize::new(0)) }));
    assert!(h.ui.tiles.configured());
    assert!(!h.ui.no_map, "the tiles are drawn");
    assert!(!h.has("map:source") && !h.has("map:retry"), "a working source shows no card at all");

    // a window whose source refuses every tile: the card comes up with the Retry
    let (fails, asked) = (Arc::new(AtomicUsize::new(1000)), Arc::new(AtomicUsize::new(0)));
    let mut h = H::with_source(Box::new(FlakySource { fails: fails.clone(), asked: asked.clone() }));
    h.draw();
    h.draw();
    assert!(asked.load(Ordering::SeqCst) > 0, "the source was asked");
    assert!(h.ui.tiles.failed(), "the failure is remembered: {:?}", h.ui.tiles.last_error);
    assert!(h.ui.no_map, "with nothing to show the card comes up");
    assert!(h.has("map:source") && h.has("map:retry"), "a configured source that failed is offered both ways out");

    // Retry asks the source again while it is still down: it asks again and the card stays
    let before = asked.load(Ordering::SeqCst);
    h.click("map:retry");
    assert!(asked.load(Ordering::SeqCst) > before, "Retry asked the source again");
    assert!(h.ui.no_map && h.has("map:retry"), "still down: the Retry stays");

    // the source answers: the map is back and the card is gone
    fails.store(0, Ordering::SeqCst);
    h.draw();
    assert!(!h.ui.tiles.failed(), "the source answered: no failure stands");
    assert!(!h.ui.no_map && !h.has("map:retry"), "the map is back, nothing left to retry");
}

/// The selection kept on disk is a valid one: a valid template is written, a refused one leaves the last good choice in place.
#[test]
fn bl9662_only_a_valid_selection_is_kept() {
    let _lock = provider::ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("provider.json");
    std::env::set_var("SANKASI_MAPS_CONFIG", &path);
    let good = ProviderConfig { kind: TileProviderKind::Custom, custom_url: "https://t.example/{z}/{x}/{y}.png".into(), ..Default::default() };
    let bad = ProviderConfig { kind: TileProviderKind::Custom, custom_url: "https://t.example/{x}/{y}.png".into(), ..Default::default() };
    assert!(good.is_valid() && !bad.is_valid(), "a template without the zoom token is not a selection worth keeping");
    assert!(ProviderConfig::default().is_valid(), "OpenStreetMap needs nothing");

    let mut h = H::new();
    // nothing outside the temp dir is touched: the tile cache a provider change clears goes there too
    std::env::set_var("SANKASI_MAPS_CACHE", dir.path().join("cache"));
    h.ui.persist = true;
    h.ui.apply_provider(good.clone());
    let kept = provider::load_config(&path);
    assert_eq!(kept.kind, TileProviderKind::Custom);
    assert_eq!(kept.custom_url, good.custom_url, "the valid choice is kept");

    h.ui.apply_provider(bad);
    let kept = provider::load_config(&path);
    assert_eq!(kept.custom_url, good.custom_url, "a refused choice does not overwrite the last good one");
    std::env::remove_var("SANKASI_MAPS_CONFIG");
    std::env::remove_var("SANKASI_MAPS_CACHE");
}