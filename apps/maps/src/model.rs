//! The Maps model, no drawing: the web-mercator camera and its zoom animation, vector tiles and where they come from, the tile cache and
//! what it serves offline, place search with its cached POI database, routing, the hand-off to a navigation app and the offline areas.
//! Every outside thing is a trait (`TileSource`, `TileCache`, `PlaceSearch`, `Router`, `Opener`, `Network`) with a fixture beside it, so a
//! test needs no network.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

pub const TILE_PX: f64 = 256.0;
/// Tile coordinates run 0..EXTENT within a tile.
pub const EXTENT: f32 = 4096.0;
/// docs/design/photos-weather-maps.md 3.2: zoom levels 3 to 18.
pub const MIN_ZOOM: f64 = 3.0;
pub const MAX_ZOOM: f64 = 18.0;
/// look-and-feel.md section 9 `base`: the camera's zoom transition, ms.
pub const ZOOM_MS: f64 = 220.0;
/// `slow`: the sheets' slide-up.
pub const SHEET_MS: f64 = 360.0;
/// BL3502: maximum offline region size in megabytes per design decision.
pub const MAX_REGION_MB: usize = 500;
/// BL3502: base animation duration for selector overlay per look-and-feel.md §9.
pub const SELECTOR_MS: f64 = 220.0;
/// `fast`: the checkmark's fade, hover.
pub const FAST_MS: f64 = 140.0;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct LatLon {
    pub lat: f64,
    pub lon: f64,
}

pub fn world_px(ll: LatLon, zoom: f64) -> (f64, f64) {
    let n = TILE_PX * 2f64.powf(zoom);
    let x = (ll.lon + 180.0) / 360.0 * n;
    let lat = ll.lat.clamp(-85.0511, 85.0511).to_radians();
    let y = (1.0 - (lat.tan() + 1.0 / lat.cos()).ln() / std::f64::consts::PI) / 2.0 * n;
    (x, y)
}

pub fn latlon_at(x: f64, y: f64, zoom: f64) -> LatLon {
    let n = TILE_PX * 2f64.powf(zoom);
    let lon = x / n * 360.0 - 180.0;
    let lat = (std::f64::consts::PI * (1.0 - 2.0 * y / n)).sinh().atan().to_degrees();
    LatLon { lat, lon }
}

pub fn distance_m(a: LatLon, b: LatLon) -> f64 {
    let (p1, p2) = (a.lat.to_radians(), b.lat.to_radians());
    let (dp, dl) = ((b.lat - a.lat).to_radians(), (b.lon - a.lon).to_radians());
    let h = (dp / 2.0).sin().powi(2) + p1.cos() * p2.cos() * (dl / 2.0).sin().powi(2);
    6_371_000.0 * 2.0 * h.sqrt().asin()
}

/// A cubic bezier easing y(x) for the control points (x1, y1), (x2, y2), as CSS does.
pub fn bezier(t: f64, (x1, y1, x2, y2): (f64, f64, f64, f64)) -> f64 {
    let t = t.clamp(0.0, 1.0);
    let at = |a: f64, b: f64, u: f64| 3.0 * a * u * (1.0 - u).powi(2) + 3.0 * b * u * u * (1.0 - u) + u.powi(3);
    let (mut lo, mut hi) = (0.0, 1.0);
    let mut u = t;
    for _ in 0..40 {
        let x = at(x1, x2, u);
        if (x - t).abs() < 1e-6 {
            break;
        }
        if x < t {
            lo = u;
        } else {
            hi = u;
        }
        u = (lo + hi) / 2.0;
    }
    at(y1, y2, u)
}

/// design/tokens.json motion.easing: `standard` (0.2, 0.8, 0.2, 1) for every shell transition, `crisp` (0.4, 0, 1, 1).
pub const STANDARD: (f64, f64, f64, f64) = (0.2, 0.8, 0.2, 1.0);
pub const CRISP: (f64, f64, f64, f64) = (0.4, 0.0, 1.0, 1.0);

// ---- the camera ----

#[derive(Clone, Debug)]
pub struct Camera {
    pub center: LatLon,
    /// where the zoom is going (a whole level after a button or a key)
    pub target: f64,
    from: f64,
    t0_ms: f64,
    zoom: f64,
}

impl Camera {
    pub fn new(center: LatLon, zoom: f64) -> Camera {
        let z = zoom.clamp(MIN_ZOOM, MAX_ZOOM);
        Camera { center, target: z, from: z, t0_ms: 0.0, zoom: z }
    }

    /// The zoom now: the transition runs over 220 ms on the standard ease from where it was (an interrupted one starts from where it got to).
    pub fn zoom(&self, now_ms: f64) -> f64 {
        let t = (now_ms - self.t0_ms) / ZOOM_MS;
        if t >= 1.0 || self.from == self.target {
            return self.target;
        }
        self.from + (self.target - self.from) * bezier(t.max(0.0), STANDARD)
    }

    /// Zoom to `level` (clamped 3 to 18) from `now_ms`; instant under Reduce motion.
    pub fn zoom_to(&mut self, level: f64, now_ms: f64, reduced: bool) {
        let level = level.clamp(MIN_ZOOM, MAX_ZOOM);
        self.from = if reduced { level } else { self.zoom(now_ms) };
        self.zoom = self.from;
        self.target = level;
        self.t0_ms = now_ms;
    }

    pub fn animating(&self, now_ms: f64) -> bool {
        now_ms - self.t0_ms < ZOOM_MS && self.from != self.target
    }

    /// Pan by a screen distance at the zoom of `now_ms`.
    pub fn pan_px(&mut self, dx: f64, dy: f64, now_ms: f64) {
        let z = self.zoom(now_ms);
        let (x, y) = world_px(self.center, z);
        self.center = latlon_at(x - dx, y - dy, z);
    }
}

// ---- tiles ----

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct TileId {
    pub z: u8,
    pub x: u32,
    pub y: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Layer {
    Water,
    Park,
    Road,
}

/// A polygon ring (Water, Park) or a polyline (Road), in tile coordinates 0..EXTENT.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Feature {
    pub layer: Layer,
    pub points: Vec<(f32, f32)>,
}

/// BL3501: a raster tile (a custom source's picture), RGBA, `w` x `h`.
#[derive(Clone, Debug, PartialEq)]
pub struct Raster {
    pub w: u32,
    pub h: u32,
    pub rgba: Vec<u8>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Tile {
    pub features: Vec<Feature>,
    /// a raster tile's picture (kept in memory only: the disk cache holds vector tiles)
    #[serde(skip)]
    pub raster: Option<Arc<Raster>>,
}

fn rect(layer: Layer, x0: f32, y0: f32, x1: f32, y1: f32) -> Feature {
    let (a, b, c, d) = (x0 * EXTENT, y0 * EXTENT, x1 * EXTENT, y1 * EXTENT);
    Feature { layer, points: vec![(a, b), (c, b), (c, d), (a, d)] }
}

/// The fixture tile: a road grid (a street across the middle each way, a diagonal from zoom 12), water in tiles where (x + y) % 3 == 0 and a
/// park where (x + 2 y) % 3 == 1: the same for the same id, on every machine.
pub fn fixture_tile(id: TileId) -> Tile {
    let mut f = vec![
        Feature { layer: Layer::Road, points: vec![(0.0, EXTENT / 2.0), (EXTENT, EXTENT / 2.0)] },
        Feature { layer: Layer::Road, points: vec![(EXTENT / 2.0, 0.0), (EXTENT / 2.0, EXTENT)] },
    ];
    if id.z >= 12 {
        f.push(Feature { layer: Layer::Road, points: vec![(0.0, 0.0), (EXTENT, EXTENT)] });
    }
    if (id.x + id.y) % 3 == 0 {
        f.push(rect(Layer::Water, 0.55, 0.55, 0.95, 0.95));
    }
    if (id.x + 2 * id.y) % 3 == 1 {
        f.push(rect(Layer::Park, 0.05, 0.05, 0.45, 0.45));
    }
    Tile { features: f, raster: None }
}

/// Where tiles come from: the network. Fixtures in tests.
pub trait TileSource: Send {
    fn fetch(&mut self, id: TileId) -> Result<Tile, String>;
    /// BL4440: a stand-in source (the fixture) that has no real places: the shipped window says there is no map instead of drawing it
    fn is_placeholder(&self) -> bool {
        false
    }
}

#[derive(Clone, Default)]
pub struct FixtureSource {
    pub fetched: Arc<AtomicUsize>,
    pub offline: Arc<AtomicBool>,
}

impl TileSource for FixtureSource {
    fn is_placeholder(&self) -> bool {
        true
    }
    fn fetch(&mut self, id: TileId) -> Result<Tile, String> {
        if self.offline.load(Ordering::SeqCst) {
            return Err("no connection".into());
        }
        self.fetched.fetch_add(1, Ordering::SeqCst);
        Ok(fixture_tile(id))
    }
}

/// What has been fetched before: served when the network is not there.
pub trait TileCache: Send {
    fn get(&self, id: TileId) -> Option<Arc<Tile>>;
    fn put(&mut self, id: TileId, tile: Tile);
    fn bytes(&self, id: TileId) -> usize;
}

#[derive(Default)]
pub struct MemoryCache {
    tiles: HashMap<TileId, Arc<Tile>>,
}

impl TileCache for MemoryCache {
    fn get(&self, id: TileId) -> Option<Arc<Tile>> {
        self.tiles.get(&id).cloned()
    }
    fn put(&mut self, id: TileId, tile: Tile) {
        self.tiles.insert(id, Arc::new(tile));
    }
    fn bytes(&self, id: TileId) -> usize {
        self.tiles.get(&id).map_or(0, |t| serde_json::to_vec(&**t).map_or(0, |v| v.len()))
    }
}

/// The cache on disk (`z-x-y.json` under a folder), so what was viewed survives a restart.
pub struct DiskCache {
    dir: PathBuf,
    mem: MemoryCache,
}

impl DiskCache {
    pub fn open(dir: PathBuf) -> DiskCache {
        let mut mem = MemoryCache::default();
        if let Ok(rd) = std::fs::read_dir(&dir) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                let parts: Vec<&str> = name.trim_end_matches(".json").split('-').collect();
                if let (3, Some(Ok(z)), Some(Ok(x)), Some(Ok(y))) = (parts.len(), parts.first().map(|s| s.parse::<u8>()), parts.get(1).map(|s| s.parse::<u32>()), parts.get(2).map(|s| s.parse::<u32>())) {
                    if let Some(t) = std::fs::read(e.path()).ok().and_then(|b| serde_json::from_slice::<Tile>(&b).ok()) {
                        mem.put(TileId { z, x, y }, t);
                    }
                }
            }
        }
        DiskCache { dir, mem }
    }
}

impl TileCache for DiskCache {
    fn get(&self, id: TileId) -> Option<Arc<Tile>> {
        self.mem.get(id)
    }
    fn put(&mut self, id: TileId, tile: Tile) {
        let _ = std::fs::create_dir_all(&self.dir);
        if let Ok(b) = serde_json::to_vec(&tile) {
            let _ = std::fs::write(self.dir.join(format!("{}-{}-{}.json", id.z, id.x, id.y)), b);
        }
        self.mem.put(id, tile);
    }
    fn bytes(&self, id: TileId) -> usize {
        self.mem.bytes(id)
    }
}

pub trait Network: Send {
    fn online(&self) -> bool;
}

#[derive(Clone)]
pub struct FixtureNetwork(pub Arc<AtomicBool>);

impl Default for FixtureNetwork {
    fn default() -> Self {
        FixtureNetwork(Arc::new(AtomicBool::new(true)))
    }
}

impl Network for FixtureNetwork {
    fn online(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

/// A tile (or the part of a neighbouring zoom that covers it) placed in the target tile's coordinates: p * scale + (dx, dy).
#[derive(Clone, Debug)]
pub struct Placed {
    pub tile: Arc<Tile>,
    pub scale: f32,
    pub dx: f32,
    pub dy: f32,
}

pub enum Resolved {
    /// the tile itself, or what the cache has of the levels beside it
    Tiles(Vec<Placed>),
    /// nothing: offline and never viewed
    Missing,
    /// online and not fetched yet (the per-frame budget ran out)
    Loading,
}

pub struct TileProvider {
    pub source: Box<dyn TileSource>,
    pub cache: Box<dyn TileCache>,
    pub network: Box<dyn Network>,
    /// fetches left in this frame (the frame is not held up by a slow network): refilled by `begin_frame`
    budget: usize,
    pub fetch_budget: usize,
    /// BL9662: why the last fetch from the configured source failed, and None once a fetch succeeds. The window offers Retry
    /// only while this is set (a source that was never configured has nothing to retry).
    pub last_error: Option<String>,
}

impl TileProvider {
    pub fn new(source: Box<dyn TileSource>, cache: Box<dyn TileCache>, network: Box<dyn Network>) -> TileProvider {
        TileProvider { source, cache, network, budget: 16, fetch_budget: 16, last_error: None }
    }

    /// BL9662: the configured source has been asked and failed.
    pub fn failed(&self) -> bool {
        self.last_error.is_some()
    }

    /// BL9662: forget the failure (a Retry starts fresh).
    pub fn clear_error(&mut self) {
        self.last_error = None;
    }

    /// BL3501: tiles now come from `source`, through `cache` (a new provider's tiles never meet the old one's).
    /// BL4440: whether the tiles come from a stand-in source with no real places (see `TileSource::is_placeholder`).
    pub fn placeholder(&self) -> bool {
        self.source.is_placeholder()
    }

    pub fn set_source(&mut self, source: Box<dyn TileSource>, cache: Box<dyn TileCache>) {
        self.source = source;
        self.cache = cache;
        // BL9662: a new source starts clean: the old one's failure says nothing about it
        self.last_error = None;
    }

    /// BL9662: a source is configured when the tiles come from a real server, not the stand-in the window draws nothing from.
    pub fn configured(&self) -> bool {
        !self.source.is_placeholder()
    }

    pub fn fixture() -> TileProvider {
        TileProvider::new(Box::new(FixtureSource::default()), Box::new(MemoryCache::default()), Box::new(FixtureNetwork::default()))
    }

    pub fn begin_frame(&mut self) {
        self.budget = self.fetch_budget;
    }

    pub fn online(&self) -> bool {
        self.network.online()
    }

    /// The tile for `id`: from the cache, else from the source when online, else (offline) from the cache's levels one above and below
    /// (the parent scaled up, the children scaled down): previously viewed regions stay usable at zoom +- 1. Live and cached tiles are the
    /// same data, so where they meet there is no seam.
    pub fn resolve(&mut self, id: TileId) -> Resolved {
        if let Some(t) = self.cache.get(id) {
            return Resolved::Tiles(vec![Placed { tile: t, scale: 1.0, dx: 0.0, dy: 0.0 }]);
        }
        if self.network.online() {
            if self.budget == 0 {
                return Resolved::Loading;
            }
            self.budget -= 1;
            match self.source.fetch(id) {
                Ok(t) => {
                    self.last_error = None;
                    self.cache.put(id, t);
                    if let Some(t) = self.cache.get(id) {
                        return Resolved::Tiles(vec![Placed { tile: t, scale: 1.0, dx: 0.0, dy: 0.0 }]);
                    }
                }
                // BL9662: the configured source could not give the tile: remembered, so the window can offer Retry
                Err(e) => self.last_error = Some(e),
            }
        }
        let mut out = Vec::new();
        if id.z > MIN_ZOOM as u8 {
            let parent = TileId { z: id.z - 1, x: id.x / 2, y: id.y / 2 };
            if let Some(t) = self.cache.get(parent) {
                out.push(Placed { tile: t, scale: 2.0, dx: -((id.x & 1) as f32) * EXTENT, dy: -((id.y & 1) as f32) * EXTENT });
            }
        }
        if out.is_empty() && id.z < MAX_ZOOM as u8 {
            for (cx, cy) in [(0u32, 0u32), (1, 0), (0, 1), (1, 1)] {
                let child = TileId { z: id.z + 1, x: id.x * 2 + cx, y: id.y * 2 + cy };
                if let Some(t) = self.cache.get(child) {
                    out.push(Placed { tile: t, scale: 0.5, dx: cx as f32 * EXTENT / 2.0, dy: cy as f32 * EXTENT / 2.0 });
                }
            }
        }
        if out.is_empty() {
            Resolved::Missing
        } else {
            Resolved::Tiles(out)
        }
    }
}

// ---- places ----

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub name: String,
    pub address: String,
    pub kind: String,
    pub at: LatLon,
}

pub trait PlaceSearch: Send {
    fn search(&mut self, query: &str) -> Result<Vec<Place>, String>;
    /// The places inside a box (an offline area keeps them for offline search).
    fn pois_in(&mut self, a: LatLon, b: LatLon) -> Vec<Place>;
}

/// The places the fixture knows, around (51.5, -0.12).
pub fn fixture_places() -> Vec<Place> {
    let p = |name: &str, address: &str, kind: &str, lat: f64, lon: f64| Place { name: name.into(), address: address.into(), kind: kind.into(), at: LatLon { lat, lon } };
    vec![
        p("Blue Door Cafe", "12 Mill Lane", "cafe", 51.5010, -0.1190),
        p("Harbour Coffee", "3 Quay Street", "cafe", 51.5042, -0.1105),
        p("Corner Cafe", "88 High Road", "cafe", 51.4980, -0.1260),
        p("Riverside Park", "Embankment Walk", "park", 51.5065, -0.1230),
        p("Central Library", "1 Library Square", "library", 51.5020, -0.1180),
        p("North Station", "Station Approach", "station", 51.5300, -0.1230),
    ]
}

#[derive(Default, Clone)]
pub struct FixtureSearch {
    pub calls: Arc<AtomicUsize>,
}

impl PlaceSearch for FixtureSearch {
    fn search(&mut self, query: &str) -> Result<Vec<Place>, String> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Ok(filter_places(&fixture_places(), query))
    }
    fn pois_in(&mut self, a: LatLon, b: LatLon) -> Vec<Place> {
        let (lo, hi) = ((a.lat.min(b.lat), a.lon.min(b.lon)), (a.lat.max(b.lat), a.lon.max(b.lon)));
        fixture_places().into_iter().filter(|p| p.at.lat >= lo.0 && p.at.lat <= hi.0 && p.at.lon >= lo.1 && p.at.lon <= hi.1).collect()
    }
}

pub fn filter_places(all: &[Place], query: &str) -> Vec<Place> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return vec![];
    }
    all.iter().filter(|p| p.name.to_lowercase().contains(&q) || p.kind.to_lowercase().contains(&q) || p.address.to_lowercase().contains(&q)).cloned().collect()
}

/// The POI database kept for offline search: every place an online search returned, and the places of each offline area.
#[derive(Default, Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PoiCache {
    pub places: Vec<Place>,
}

impl PoiCache {
    pub fn add(&mut self, ps: &[Place]) {
        for p in ps {
            if !self.places.iter().any(|q| q.name == p.name && q.at == p.at) {
                self.places.push(p.clone());
            }
        }
    }
    pub fn search(&self, query: &str) -> Vec<Place> {
        filter_places(&self.places, query)
    }
}

// ---- routes and the hand-off ----

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Walk,
    Drive,
    Bike,
}

impl Mode {
    pub const ALL: [Mode; 3] = [Mode::Walk, Mode::Drive, Mode::Bike];
    pub fn label(self) -> &'static str {
        match self {
            Mode::Walk => "Walk",
            Mode::Drive => "Drive",
            Mode::Bike => "Bike",
        }
    }
    pub fn kmh(self) -> f64 {
        match self {
            Mode::Walk => 5.0,
            Mode::Drive => 40.0,
            Mode::Bike => 15.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Route {
    pub from: LatLon,
    pub to: LatLon,
    pub mode: Mode,
    pub distance_m: f64,
    pub duration_s: f64,
}

pub trait Router: Send {
    fn route(&mut self, from: LatLon, to: LatLon, mode: Mode) -> Result<Route, String>;
}

/// The fixture router: the straight line plus a quarter, at the mode's speed.
#[derive(Default, Clone)]
pub struct FixtureRouter;

impl Router for FixtureRouter {
    fn route(&mut self, from: LatLon, to: LatLon, mode: Mode) -> Result<Route, String> {
        let d = distance_m(from, to) * 1.25;
        Ok(Route { from, to, mode, distance_m: d, duration_s: d / (mode.kmh() / 3.6) })
    }
}

pub fn format_distance(m: f64) -> String {
    if m < 1000.0 {
        format!("{} m", (m / 10.0).round() as i64 * 10)
    } else {
        format!("{:.1} km", m / 1000.0)
    }
}

pub fn format_eta(secs: f64) -> String {
    let mins = (secs / 60.0).round() as i64;
    if mins < 60 {
        format!("{} min", mins.max(1))
    } else {
        format!("{} h {} min", mins / 60, mins % 60)
    }
}

/// Opens a URI with the desktop's handler: xdg-open. Tests record.
pub trait Opener: Send {
    fn open(&mut self, uri: &str) -> Result<(), String>;
}

pub struct XdgOpen;

impl Opener for XdgOpen {
    fn open(&mut self, uri: &str) -> Result<(), String> {
        // with no application for the scheme there is nothing to hand the route to
        let handler = std::process::Command::new("xdg-mime").args(["query", "default", "x-scheme-handler/geo"]).output().ok().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
        if handler.is_empty() {
            return Err("No navigation app is installed".into());
        }
        std::process::Command::new("xdg-open").arg(uri).spawn().map(|_| ()).map_err(|e| format!("No navigation app is installed ({e})"))
    }
}

#[derive(Default, Clone)]
pub struct FixtureOpener {
    pub opened: Arc<Mutex<Vec<String>>>,
    pub no_handler: bool,
}

impl Opener for FixtureOpener {
    fn open(&mut self, uri: &str) -> Result<(), String> {
        if self.no_handler {
            return Err("No navigation app is installed".into());
        }
        self.opened.lock().unwrap().push(uri.to_string());
        Ok(())
    }
}

/// The `geo:` URI of a destination (RFC 5870, the scheme navigation apps register for): `geo:lat,lon?q=lat,lon(Name)`.
pub fn geo_uri(to: LatLon, name: &str) -> String {
    let enc: String = name.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~ ".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect::<String>().replace(' ', "%20");
    format!("geo:{:.6},{:.6}?q={:.6},{:.6}({})", to.lat, to.lon, to.lat, to.lon, enc)
}

// ---- offline areas ----

#[derive(Clone, Debug, PartialEq)]
pub enum RegionState {
    Downloading { done: usize, total: usize },
    Done,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Region {
    pub name: String,
    pub a: LatLon,
    pub b: LatLon,
    pub state: RegionState,
    pub tiles: Vec<TileId>,
    pub bytes: usize,
    /// when it finished, ms (the checkmark fades in from here)
    pub done_at_ms: Option<f64>,
}

/// The tiles of the box at each level from `min_z` to `max_z`.
pub fn tiles_in(a: LatLon, b: LatLon, min_z: u8, max_z: u8) -> Vec<TileId> {
    let mut v = Vec::new();
    for z in min_z..=max_z {
        let (x0, y0) = world_px(LatLon { lat: a.lat.max(b.lat), lon: a.lon.min(b.lon) }, z as f64);
        let (x1, y1) = world_px(LatLon { lat: a.lat.min(b.lat), lon: a.lon.max(b.lon) }, z as f64);
        for ty in (y0 / TILE_PX).floor() as u32..=(y1 / TILE_PX).floor() as u32 {
            for tx in (x0 / TILE_PX).floor() as u32..=(x1 / TILE_PX).floor() as u32 {
                v.push(TileId { z, x: tx, y: ty });
            }
        }
    }
    v
}

pub fn format_size(bytes: usize) -> String {
    if bytes >= 1_000_000 {
        format!("{:.1} MB", bytes as f64 / 1e6)
    } else {
        format!("{} KB", (bytes as f64 / 1000.0).ceil() as usize)
    }
}
/// BL3502: offline region storage directory under XDG_CACHE_HOME/sankasi/maps/offline/.
pub fn offline_dir() -> std::path::PathBuf {
 let base = std::env::var_os("XDG_CACHE_HOME")
 .map(std::path::PathBuf::from)
 .unwrap_or_else(|| {
 let home = std::env::var_os("HOME").map(std::path::PathBuf::from).unwrap_or_else(|| std::path::PathBuf::from("/root"));
 home.join(".cache")
 });
 base.join("sankasi").join("maps").join("offline")
}

/// BL3502: estimate bytes for a region by counting tiles and multiplying by average tile size (~30 KB).
pub fn estimate_region_bytes(a: LatLon, b: LatLon, min_z: u8, max_z: u8) -> usize {
 let tiles = tiles_in(a, b, min_z, max_z);
 tiles.len() * 30_000
}

#[derive(Default)]
pub struct Offline {
    pub regions: Vec<Region>,
}

impl Offline {
    pub fn start(&mut self, name: &str, a: LatLon, b: LatLon, min_z: u8, max_z: u8) {
        self.regions.push(Region { name: name.into(), a, b, state: RegionState::Downloading { done: 0, total: 0 }, tiles: tiles_in(a, b, min_z, max_z), bytes: 0, done_at_ms: None });
        let r = self.regions.last_mut().unwrap();
        r.state = RegionState::Downloading { done: 0, total: r.tiles.len() };
    }

    /// Download up to `n` tiles of the regions in progress through the provider's source into its cache (and the region's places into
    /// the POI cache). Returns whether anything is still downloading.
    pub fn step(&mut self, n: usize, p: &mut TileProvider, search: &mut dyn PlaceSearch, pois: &mut PoiCache, now_ms: f64) -> bool {
        let mut budget = n;
        for r in self.regions.iter_mut() {
            let RegionState::Downloading { done, total } = r.state else { continue };
            let mut done = done;
            while budget > 0 && done < total {
                let id = r.tiles[done];
                if p.cache.get(id).is_none() {
                    match p.source.fetch(id) {
                        Ok(t) => p.cache.put(id, t),
                        Err(_) => return true,
                    }
                }
                r.bytes += p.cache.bytes(id);
                done += 1;
                budget -= 1;
            }
            if done >= total {
                pois.add(&search.pois_in(r.a, r.b));
                r.state = RegionState::Done;
                r.done_at_ms = Some(now_ms);
            } else {
                r.state = RegionState::Downloading { done, total };
            }
        }
        self.regions.iter().any(|r| matches!(r.state, RegionState::Downloading { .. }))
    }
}

/// The machine's own idea of being online: some interface other than loopback is up.
pub struct SystemNetwork;

impl Network for SystemNetwork {
    fn online(&self) -> bool {
        std::fs::read_dir("/sys/class/net").map(|rd| rd.flatten().any(|e| e.file_name() != "lo" && std::fs::read_to_string(e.path().join("operstate")).map(|s| s.trim() == "up").unwrap_or(false))).unwrap_or(true)
    }
}

#[cfg(test)]
mod bl3502_offline_region_tests {
    use super::*;

    /// BL3502: max region size is 500 MB per design decision.
    #[test]
    fn bl3502_max_region_mb_is_500() {
        assert_eq!(MAX_REGION_MB, 500, "BL3502: max offline region must be 500 MB");
    }

    /// BL3502: selector overlay animation is base (220 ms) per look-and-feel.md §9.
    #[test]
    fn bl3502_selector_ms_is_220() {
        assert!((SELECTOR_MS - 220.0).abs() < f64::EPSILON,
            "BL3502: selector animation must be 220 ms (base token), got {}", SELECTOR_MS);
    }

    /// BL3502: offline_dir returns path under XDG_CACHE_HOME/sankasi/maps/offline/.
    #[test]
    fn bl3502_offline_dir_ends_with_expected_suffix() {
        let dir = offline_dir();
        let s = dir.to_string_lossy();
        assert!(s.ends_with("sankasi/maps/offline"),
            "BL3502: offline_dir must end with sankasi/maps/offline, got {}", s);
    }

    /// BL3502: estimate_region_bytes returns non-zero for a valid region.
    #[test]
    fn bl3502_estimate_returns_nonzero_for_valid_region() {
        let a = LatLon { lat: 51.5, lon: -0.1 };
        let b = LatLon { lat: 51.6, lon: 0.0 };
        let est = estimate_region_bytes(a, b, 10, 12);
        assert!(est > 0, "BL3502: estimate must be > 0 for valid region, got {}", est);
    }

    /// BL3502: estimate scales with zoom range — more zoom levels means more tiles.
    #[test]
    fn bl3502_estimate_scales_with_zoom_range() {
        let a = LatLon { lat: 51.5, lon: -0.1 };
        let b = LatLon { lat: 51.6, lon: 0.0 };
        let narrow = estimate_region_bytes(a, b, 12, 12);
        let wide = estimate_region_bytes(a, b, 10, 14);
        assert!(wide > narrow,
            "BL3502: wider zoom range must produce larger estimate ({} vs {})", wide, narrow);
    }

    /// BL3502: estimate for a tiny region at low zoom stays under 500 MB limit.
    #[test]
    fn bl3502_small_region_under_limit() {
        let a = LatLon { lat: 51.50, lon: -0.12 };
        let b = LatLon { lat: 51.51, lon: -0.11 };
        let est = estimate_region_bytes(a, b, 14, 16);
        let limit = MAX_REGION_MB * 1_000_000;
        assert!(est < limit,
            "BL3502: small region estimate ({}) must be under {} MB limit", format_size(est), MAX_REGION_MB);
    }

    /// BL3502: Offline::start creates a region in Downloading state.
    #[test]
    fn bl3502_offline_start_creates_downloading_region() {
        let mut off = Offline::default();
        let a = LatLon { lat: 51.5, lon: -0.1 };
        let b = LatLon { lat: 51.6, lon: 0.0 };
        off.start("Test Area", a, b, 10, 12);
        assert_eq!(off.regions.len(), 1, "BL3502: start must add one region");
        assert_eq!(off.regions[0].name, "Test Area");
        assert!(matches!(off.regions[0].state, RegionState::Downloading { .. }),
            "BL3502: new region must be in Downloading state");
    }
}
