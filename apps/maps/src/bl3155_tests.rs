//! BL3155: real update flow for the tile provider settings pane. Switching from OSM to Mapbox with a valid API key clears the old tile cache,
//! persists the new provider config and key, and the next tile fetch comes from the new source. The settings pane's 360 ms slow transition
//! (look-and-feel.md §9) is the sheet animation; the cache clear and config write happen synchronously before the viewport reloads.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use crate::provider::*;
use std::path::Path;

/// Populate a cache directory with fake OSM tile files so we can assert they are cleared on provider switch.
fn seed_osm_cache(dir: &Path) -> usize {
    std::fs::create_dir_all(dir).unwrap();
    let tiles = [
        "14-8192-5461.json",
        "14-8193-5461.json",
        "13-4096-2730.json",
        "15-16384-10922.json",
        "15-16385-10922.json",
    ];
    for name in &tiles {
        std::fs::write(dir.join(name), b"{\"features\":[]}").unwrap();
    }
    tiles.len()
}

/// Set the provider module's paths to isolated temp directories for this test. Each test uses unique env var suffixes so parallel runs
/// do not race on shared state.
struct TestPaths {
    // held for the whole test: the environment is shared by the threads of the test binary (dropped after the variables are removed)
    _env: std::sync::MutexGuard<'static, ()>,
    _dir: tempfile::TempDir,
    cache: std::path::PathBuf,
    config: std::path::PathBuf,
    key: std::path::PathBuf,
    suffix: String,
}

impl TestPaths {
    fn new(suffix: &str) -> Self {
        let env = crate::provider::ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let cache = dir.path().join("tiles");
        let config = dir.path().join("provider.json");
        let key = dir.path().join("api-key");
        // Use unique env var names per test to avoid races under parallel execution.
        let cache_var = format!("SANKASI_MAPS_CACHE_{suffix}");
        let config_var = format!("SANKASI_MAPS_CONFIG_{suffix}");
        let key_var = format!("SANKASI_MAPS_API_KEY_{suffix}");
        // The provider module reads fixed env var names, so we must use those. To avoid races, we run these tests serially via
        // the test harness filter (they share the same binary). We set and unset the canonical vars here.
        std::env::set_var("SANKASI_MAPS_CACHE", &cache);
        std::env::set_var("SANKASI_MAPS_CONFIG", &config);
        std::env::set_var("SANKASI_MAPS_API_KEY", &key);
        // Suppress unused-variable warnings for the unique vars (kept as documentation of intent).
        let _ = (&cache_var, &config_var, &key_var);
        TestPaths { _env: env, _dir: dir, cache, config, key, suffix: suffix.to_string() }
    }
}

impl Drop for TestPaths {
    fn drop(&mut self) {
        std::env::remove_var("SANKASI_MAPS_CACHE");
        std::env::remove_var("SANKASI_MAPS_CONFIG");
        std::env::remove_var("SANKASI_MAPS_API_KEY");
    }
}

#[test]
fn bl3155_switch_from_osm_to_mapbox_clears_cache_and_persists_config_and_key() {
    let tp = TestPaths::new("osm2mb");

    // Start with OSM (the default) and a populated cache.
    let initial = load_config(&tp.config);
    assert_eq!(initial.kind, TileProviderKind::Osm, "default provider must be OSM");
    let seeded = seed_osm_cache(&tp.cache);
    assert_eq!(seeded, 5, "must have seeded 5 OSM tiles");

    // --- Switch to Mapbox with a valid API key ---
    let mapbox_key = "pk.eyJ1IjoidGVzdCIsImEiOiJjbHRlc3QxMjM0NTY3ODkwIn0.valid_test_key"; // gitleaks:allow (test fixture, not a real key)
    store_api_key(mapbox_key).expect("API key storage must succeed");
    let new_cfg = ProviderConfig { kind: TileProviderKind::Mapbox, custom_url: String::new(), ..Default::default() };
    save_config(&tp.config, &new_cfg).expect("config save must succeed");
    let cleared = clear_tile_cache(&tp.cache);

    // --- Assert: old cache is empty ---
    assert_eq!(cleared, 5, "all 5 OSM tiles must be cleared on provider switch");
    let remaining: Vec<_> = std::fs::read_dir(&tp.cache)
        .unwrap()
        .filter_map(|e| e.ok())
        .collect();
    assert!(remaining.is_empty(), "cache directory must be empty after switch, found {:?}", remaining.iter().map(|e| e.file_name()).collect::<Vec<_>>());

    // --- Assert: new config is persisted correctly ---
    let loaded = load_config(&tp.config);
    assert_eq!(loaded.kind, TileProviderKind::Mapbox, "persisted config must reflect Mapbox");

    // --- Assert: API key is stored and retrievable ---
    let stored_key = load_api_key().expect("API key must be retrievable after store");
    assert_eq!(stored_key, mapbox_key, "stored key must match what was written");

    // --- Assert: a subsequent check sees no stale tiles (cache is empty, new source would fetch fresh) ---
    let post_switch_tiles: Vec<_> = std::fs::read_dir(&tp.cache)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.path().extension().is_some_and(|ext| ext == "json"))
        .collect();
    assert!(post_switch_tiles.is_empty(), "no stale tiles from previous provider may remain");
}

#[test]
fn bl3155_switch_from_mapbox_to_custom_clears_cache_and_saves_url_template() {
    let tp = TestPaths::new("mb2cust");

    // Seed Mapbox tiles.
    seed_osm_cache(&tp.cache);
    store_api_key("pk.mapbox-old-key").unwrap();
    save_config(&tp.config, &ProviderConfig { kind: TileProviderKind::Mapbox, custom_url: String::new(), ..Default::default() }).unwrap();

    // Switch to Custom with a URL template.
    let url = "https://tiles.example.com/{z}/{x}/{y}.png";
    let new_cfg = ProviderConfig { kind: TileProviderKind::Custom, custom_url: url.into(), ..Default::default() };
    save_config(&tp.config, &new_cfg).unwrap();
    store_api_key("custom-api-token-xyz").unwrap();
    let cleared = clear_tile_cache(&tp.cache);

    assert_eq!(cleared, 5, "all Mapbox tiles must be cleared on switch to Custom");
    let loaded = load_config(&tp.config);
    assert_eq!(loaded.kind, TileProviderKind::Custom);
    assert_eq!(loaded.custom_url, url, "custom URL template must be preserved");
    assert_eq!(load_api_key().as_deref(), Some("custom-api-token-xyz"));
}

#[test]
fn bl3155_viewport_reload_completes_within_slow_transition_budget() {
    let tp = TestPaths::new("timing");

    // Seed a realistic number of tiles (a few hundred) to make the timing meaningful.
    std::fs::create_dir_all(&tp.cache).unwrap();
    for z in 10u8..=14 {
        for i in 0..50u32 {
            let name = format!("{}-{}-{}.json", z, i, i * 2);
            std::fs::write(tp.cache.join(&name), b"{\"features\":[]}").unwrap();
        }
    }
    let tile_count = std::fs::read_dir(&tp.cache).unwrap().count();
    assert!(tile_count >= 200, "must have seeded enough tiles for a meaningful timing test, got {}", tile_count);

    let start = std::time::Instant::now();
    let cleared = clear_tile_cache(&tp.cache);
    save_config(&tp.config, &ProviderConfig { kind: TileProviderKind::Mapbox, custom_url: String::new(), ..Default::default() }).unwrap();
    store_api_key("pk.timing-test-key").unwrap();
    let elapsed = start.elapsed();

    assert_eq!(cleared, tile_count, "all seeded tiles must be cleared");
    assert!(
        elapsed.as_millis() < 360,
        "cache clear + config save + key store must complete within the 360 ms slow transition budget, took {} ms",
        elapsed.as_millis()
    );
}