//! BL9710 (pc5audit/maps-unavailable, P0): a fresh launch on a working connection has a map — the default
//! OpenStreetMap selection installs its real tile server instead of the stand-in — and an unavailable source
//! keeps its working recovery action (the honest card's "Choose map source", plus Retry once a source failed).

use crate::custom_tiles;
use crate::model::*;
use crate::provider::{self, ProviderConfig, TileProviderKind};
use crate::ui::*;
use sankasi_appui::Fonts;
use sankasi_toolkit::render::Renderer;
use sankasi_ui::theme::Theme;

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
        // the shipped window (app.rs) is honest about its tiles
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
    fn has(&self, id: &str) -> bool {
        self.ui.hits.rect_of(id).is_some()
    }
}

/// A fresh launch: the persisted config is missing and `load_config` hands back its default (OpenStreetMap),
/// which now installs a REAL source — the window has a map to fetch instead of the honest "no map" card.
#[test]
fn bl9710_a_fresh_launch_with_the_default_selection_fetches_a_real_map() {
    let cfg = provider::load_config(&std::path::Path::new("/nonexistent/sankasi-maps-provider.json"));
    assert_eq!(cfg.kind, TileProviderKind::Osm, "the default selection is OpenStreetMap");
    assert!(provider::tile_source(&cfg).is_some(), "OpenStreetMap installs its real tile server");
    let mut h = H::new();
    h.ui.load_provider(cfg);
    h.draw();
    assert!(h.ui.tiles.configured(), "the shipped window is no longer on the stand-in");
    assert!(!h.has("map:source"), "the honest no-map card does not come up on a fresh launch");
    assert_eq!(h.ui.attribution, "\u{a9} OpenStreetMap contributors");
}

/// The default source asks OpenStreetMap's public tile server for its tiles.
#[test]
fn bl9710_the_default_source_address_is_the_public_tile_server() {
    assert_eq!(custom_tiles::expand(provider::OSM_TEMPLATE, TileId { z: 3, x: 4, y: 5 }, false), "https://tile.openstreetmap.org/3/4/5.png");
}

/// Mapbox without its stored key cannot give tiles: the window stays honest and the card's "Choose map
/// source" is the recovery (no dead-end fetch against a server that would refuse it).
#[test]
fn bl9710_mapbox_without_a_key_keeps_the_honest_card_as_the_recovery() {
    let _lock = provider::ENV_LOCK.lock().unwrap();
    let state = tempfile::tempdir().unwrap();
    std::env::set_var("SANKASI_MAPS_API_KEY", state.path().join("no-such-key"));
    let cfg = ProviderConfig { kind: TileProviderKind::Mapbox, ..Default::default() };
    assert!(provider::tile_source(&cfg).is_none(), "Mapbox without a key gives no source");
    let mut h = H::new();
    h.ui.load_provider(cfg);
    h.draw();
    assert!(!h.ui.tiles.configured());
    assert!(h.has("map:source"), "the card offers the source choice");
    assert!(!h.has("map:retry"), "and no Retry: there is nothing to retry yet");
    std::env::remove_var("SANKASI_MAPS_API_KEY");
}

/// An unavailable source (its server refuses the connection) produces the working recovery: the card says
/// the source could not be reached and offers Retry alongside the source choice.
#[test]
fn bl9710_an_unavailable_source_offers_retry_and_the_source_choice() {
    let mut h = H::new();
    h.ui.load_provider(ProviderConfig { kind: TileProviderKind::Custom, custom_url: "http://127.0.0.1:9/{z}/{x}/{y}.png".into(), ..Default::default() });
    h.draw();
    assert!(h.ui.tiles.configured(), "the template is a real source once installed");
    assert!(h.ui.tiles.failed(), "the unreachable server failed the fetch");
    assert!(h.has("map:retry") && h.has("map:source"), "both recovery actions are there");
}