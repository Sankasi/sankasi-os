//! BL295: Flatpak/Flathub listing and install in the App Store next to Debian packages;
//! fake-backend tests.
//!
//! Verifies that:
//! 1. StoreState tracks Flatpak installed apps separately from Debian packages.
//! 2. `is_app_installed()` routes by app source (Deb → installed_packages, Flatpak → installed_flatpaks).
//! 3. `mark_flatpak_installed()` / `mark_flatpak_removed()` correctly update state.
//! 4. Unified catalog lists both Deb and Flatpak apps side by side.
//! 5. FakeFlatpak install/remove flows integrate with StoreState tracking.

use sankasi_store::store_core::appstream::{AppInfo, CategoriesWrapper, CustomValuesWrapper, ScreenshotsWrapper};
use sankasi_store::store_core::catalog::{Catalog, SearchFilter};
use sankasi_store::store_core::flatpak::{FakeFlatpak, FakeFlatpakOp, FlatpakBackend};
use sankasi_store::store_core::AppSource;
use sankasi_store::state::StoreState;

fn make_deb_app(id: &str, name: &str, pkg: &str) -> AppInfo {
    AppInfo {
        id: id.into(),
        name: name.into(),
        summary: format!("{} deb application", name),
        description: String::new(),
        package_name: pkg.into(),
        categories: CategoriesWrapper { items: vec!["Utility".into()] },
        icon: None,
        screenshots: ScreenshotsWrapper { items: vec![] },
        installed_size: 10_000_000,
        version: "1.0".into(),
        origin: "debian-stable-main".into(),
        licence: String::new(),
        urls: vec![],
        homepage: String::new(), content_rating: Default::default(),
        source: AppSource::Deb,
        permissions: vec![],
        custom_values: CustomValuesWrapper { items: vec![] },
        releases: Default::default(),
        rating: 0.0,
        sources: vec![],
    }
}

fn make_flatpak_app(id: &str, name: &str) -> AppInfo {
    AppInfo {
        id: id.into(),
        name: name.into(),
        summary: format!("{} flatpak application", name),
        description: String::new(),
        package_name: id.into(),
        categories: CategoriesWrapper { items: vec!["Graphics".into()] },
        icon: None,
        screenshots: ScreenshotsWrapper { items: vec![] },
        installed_size: 50_000_000,
        version: "2.0".into(),
        origin: "flathub".into(),
        licence: String::new(),
        urls: vec![],
        homepage: String::new(), content_rating: Default::default(),
        source: AppSource::Flatpak,
        permissions: vec![],
        custom_values: CustomValuesWrapper { items: vec![] },
        releases: Default::default(),
        rating: 0.0,
        sources: vec![],
    }
}

// ---------------------------------------------------------------------------
// BL295: StoreState Flatpak tracking
// ---------------------------------------------------------------------------

#[test]
fn bl295_is_app_installed_routes_deb_to_installed_packages() {
    let mut state = StoreState::new();
    let deb_app = make_deb_app("firefox", "Firefox", "firefox-esr");
    // Hermetic: StoreState::new() reads the build machine's real installed packages.
    state.installed_packages.clear();

    // Not installed initially
    assert!(!state.is_app_installed(&deb_app));

    // Mark as installed via Debian path
    state.installed_packages.insert("firefox-esr".into());
    assert!(state.is_app_installed(&deb_app));
}

#[test]
fn bl295_is_app_installed_routes_flatpak_to_installed_flatpaks() {
    let mut state = StoreState::new();
    let fp_app = make_flatpak_app("org.gimp.GIMP", "GIMP");

    // Not installed initially
    assert!(!state.is_app_installed(&fp_app));

    // Marking installed_packages should NOT affect Flatpak app
    state.installed_packages.insert("org.gimp.GIMP".into());
    assert!(!state.is_app_installed(&fp_app), "Flatpak app must not match installed_packages");

    // Mark via Flatpak path
    state.mark_flatpak_installed("org.gimp.GIMP");
    assert!(state.is_app_installed(&fp_app));
}

#[test]
fn bl295_mark_flatpak_installed_and_removed() {
    let mut state = StoreState::new();
    let fp_app = make_flatpak_app("org.videolan.VLC", "VLC");

    assert!(!state.is_app_installed(&fp_app));

    state.mark_flatpak_installed("org.videolan.VLC");
    assert!(state.is_app_installed(&fp_app));
    assert!(state.installed_flatpaks.contains("org.videolan.VLC"));

    state.mark_flatpak_removed("org.videolan.VLC");
    assert!(!state.is_app_installed(&fp_app));
    assert!(!state.installed_flatpaks.contains("org.videolan.VLC"));
}

#[test]
fn bl295_mark_flatpak_removed_on_nonexistent_is_noop() {
    let mut state = StoreState::new();
    // Should not panic
    state.mark_flatpak_removed("org.nonexistent.App");
    assert!(state.installed_flatpaks.is_empty());
}

// ---------------------------------------------------------------------------
// BL295: Unified catalog listing
// ---------------------------------------------------------------------------

#[test]
fn bl295_unified_catalog_lists_deb_and_flatpak_side_by_side() {
    let apps = vec![
        make_deb_app("gedit", "Text Editor", "gedit"),
        make_deb_app("firefox", "Firefox", "firefox-esr"),
        make_flatpak_app("org.gimp.GIMP", "GIMP"),
        make_flatpak_app("com.spotify.Client", "Spotify"),
    ];
    let catalog = Catalog::new(apps);

    let filter = SearchFilter::default();
    let results = catalog.search(&filter);
    assert_eq!(results.len(), 4, "unified catalog must list all apps");

    let deb_count = results.iter().filter(|a| a.source == AppSource::Deb).count();
    let fp_count = results.iter().filter(|a| a.source == AppSource::Flatpak).count();
    assert_eq!(deb_count, 2);
    assert_eq!(fp_count, 2);
}

#[test]
fn bl295_search_returns_mixed_sources() {
    let apps = vec![
        make_deb_app("gimp-deb", "GIMP", "gimp"),
        make_flatpak_app("org.gimp.GIMP", "GIMP"),
    ];
    let catalog = Catalog::new(apps);

    let filter = SearchFilter {
        query: "gimp".into(),
        ..SearchFilter::default()
    };
    let results = catalog.search(&filter);
    // BL5161 (newer): the same app from two sources is ONE card; the other edition is its folded twin
    assert_eq!(results.len(), 1, "search for 'gimp' returns the one card of the app");
    assert_eq!(catalog.twins().len(), 1, "and the other edition is kept as its twin");

    let sources: Vec<AppSource> = catalog.all_with_twins().map(|a| a.source.clone()).collect();
    assert!(sources.contains(&AppSource::Deb));
    assert!(sources.contains(&AppSource::Flatpak));
}

// ---------------------------------------------------------------------------
// BL295: FakeFlatpak install/remove integrates with StoreState
// ---------------------------------------------------------------------------

#[tokio::test]
async fn bl295_fake_flatpak_install_updates_state_tracking() {
    let fp = FakeFlatpak::new();
    fp.add_available("org.gimp.GIMP", "2.10.38");

    // new_for_test() avoids nested tokio runtime from PackageKit sync queries.
    let mut state = StoreState::new_for_test();
    let fp_app = make_flatpak_app("org.gimp.GIMP", "GIMP");

    // Before install
    assert!(!state.is_app_installed(&fp_app));

    // Install via FakeFlatpak
    fp.install("org.gimp.GIMP", |_| {}).await.unwrap();

    // Update state to reflect install
    state.mark_flatpak_installed("org.gimp.GIMP");
    assert!(state.is_app_installed(&fp_app));

    // Verify backend agrees
    assert!(fp.is_installed("org.gimp.GIMP").await.unwrap());
}

#[tokio::test]
async fn bl295_fake_flatpak_remove_updates_state_tracking() {
    let fp = FakeFlatpak::new();
    fp.set_installed("org.videolan.VLC", "3.0.21");

    // new_for_test() avoids nested tokio runtime from PackageKit sync queries.
    let mut state = StoreState::new_for_test();
    state.mark_flatpak_installed("org.videolan.VLC");

    let fp_app = make_flatpak_app("org.videolan.VLC", "VLC");
    assert!(state.is_app_installed(&fp_app));

    // Remove via FakeFlatpak
    fp.remove("org.videolan.VLC", |_| {}).await.unwrap();

    // Update state to reflect removal
    state.mark_flatpak_removed("org.videolan.VLC");
    assert!(!state.is_app_installed(&fp_app));

    // Verify backend agrees
    assert!(!fp.is_installed("org.videolan.VLC").await.unwrap());
}

#[tokio::test]
async fn bl295_fake_flatpak_install_records_operation() {
    let fp = FakeFlatpak::new();
    fp.add_available("com.spotify.Client", "1.2.0");

    fp.install("com.spotify.Client", |_| {}).await.unwrap();

    let ops = fp.operations();
    assert_eq!(ops.len(), 1);
    assert_eq!(ops[0], FakeFlatpakOp::Install("com.spotify.Client".into()));
}

#[tokio::test]
async fn bl295_deb_and_flatpak_installed_states_are_independent() {
    // new_for_test() avoids nested tokio runtime from PackageKit sync queries.
    let mut state = StoreState::new_for_test();
    let deb_app = make_deb_app("gimp", "GIMP", "gimp");
    let fp_app = make_flatpak_app("org.gimp.GIMP", "GIMP");

    // Install only the Flatpak version
    state.mark_flatpak_installed("org.gimp.GIMP");

    assert!(state.is_app_installed(&fp_app));
    assert!(!state.is_app_installed(&deb_app), "installing Flatpak GIMP must not mark Deb GIMP as installed");

    // Install only the Deb version
    state.installed_packages.insert("gimp".into());

    assert!(state.is_app_installed(&deb_app));
    assert!(state.is_app_installed(&fp_app), "Flatpak GIMP must remain installed");

    // Remove Flatpak version
    state.mark_flatpak_removed("org.gimp.GIMP");
    assert!(!state.is_app_installed(&fp_app));
    assert!(state.is_app_installed(&deb_app), "removing Flatpak GIMP must not affect Deb GIMP");
}