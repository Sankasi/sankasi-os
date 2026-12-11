//! BL166: Flatpak apps from Flathub in the Store (optional source toggle); tests.
//!
//! Verifies that:
//! 1. The unified catalog contains both Deb and Flatpak apps.
//! 2. Source filter correctly restricts search results to one source.
//! 3. FakeFlatpak backend install/remove/update flows work end-to-end.
//! 4. Sample Flatpak apps have correct metadata (source, origin, package_name).

use sankasi_store::store_core::appstream::{AppInfo, CategoriesWrapper, CustomValuesWrapper, ScreenshotsWrapper};
use sankasi_store::store_core::catalog::{Catalog, SearchFilter};
use sankasi_store::store_core::flatpak::{FakeFlatpak, FakeFlatpakOp, FlatpakBackend, FlatpakError};
use sankasi_store::store_core::flathub;
use sankasi_store::store_core::AppSource;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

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
        urls: vec![], licence: String::new(), homepage: String::new(), content_rating: Default::default(),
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
        urls: vec![], licence: String::new(), homepage: String::new(), content_rating: Default::default(),
        source: AppSource::Flatpak,
        permissions: vec![],
        custom_values: CustomValuesWrapper { items: vec![] },
        releases: Default::default(),
        rating: 0.0,
        sources: vec![],
    }
}

fn unified_catalog() -> Catalog {
    let apps = vec![
        make_deb_app("gedit", "Text Editor", "gedit"),
        make_deb_app("firefox", "Firefox", "firefox-esr"),
        make_flatpak_app("org.gimp.GIMP", "GIMP"),
        make_flatpak_app("org.videolan.VLC", "VLC"),
        make_flatpak_app("com.spotify.Client", "Spotify"),
    ];
    Catalog::new(apps)
}

#[test]
fn unified_catalog_contains_both_sources() {
    let catalog = unified_catalog();
    assert_eq!(catalog.len(), 5);

    let filter = SearchFilter::default();
    let all = catalog.search(&filter);
    assert_eq!(all.len(), 5);

    let deb_count = all.iter().filter(|a| a.source == AppSource::Deb).count();
    let flatpak_count = all.iter().filter(|a| a.source == AppSource::Flatpak).count();
    assert_eq!(deb_count, 2, "should have 2 deb apps");
    assert_eq!(flatpak_count, 3, "should have 3 flatpak apps");
}

#[test]
fn source_filter_deb_only() {
    let catalog = unified_catalog();
    let filter = SearchFilter {
        source: Some(AppSource::Deb),
        ..SearchFilter::default()
    };
    let results = catalog.search(&filter);
    assert_eq!(results.len(), 2);
    for app in &results {
        assert_eq!(app.source, AppSource::Deb, "{} should be Deb", app.id);
    }
}

#[test]
fn source_filter_flatpak_only() {
    let catalog = unified_catalog();
    let filter = SearchFilter {
        source: Some(AppSource::Flatpak),
        ..SearchFilter::default()
    };
    let results = catalog.search(&filter);
    assert_eq!(results.len(), 3);
    for app in &results {
        assert_eq!(app.source, AppSource::Flatpak, "{} should be Flatpak", app.id);
    }
}

#[test]
fn source_filter_combined_with_search_query() {
    let catalog = unified_catalog();

    // Search "firefox" with Flatpak filter → no results (firefox is deb only)
    let filter = SearchFilter {
        query: "firefox".into(),
        source: Some(AppSource::Flatpak),
        ..SearchFilter::default()
    };
    let results = catalog.search(&filter);
    assert_eq!(results.len(), 0, "firefox is deb-only, should not appear in Flatpak filter");

    // Search "gimp" with Flatpak filter → 1 result
    let filter = SearchFilter {
        query: "gimp".into(),
        source: Some(AppSource::Flatpak),
        ..SearchFilter::default()
    };
    let results = catalog.search(&filter);
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].id, "org.gimp.GIMP");
}

#[test]
fn source_filter_none_returns_all() {
    let catalog = unified_catalog();
    let filter = SearchFilter {
        source: None,
        ..SearchFilter::default()
    };
    let results = catalog.search(&filter);
    assert_eq!(results.len(), 5, "no source filter should return all apps");
}

#[test]
fn sample_flatpak_apps_are_valid_catalog_entries() {
    let apps = flathub::sample_flatpak_apps();
    assert!(apps.len() >= 5, "should have at least 5 sample Flatpak apps");

    for app in &apps {
        assert_eq!(app.source, AppSource::Flatpak);
        assert_eq!(app.origin, "flathub");
        assert!(!app.id.is_empty());
        assert!(!app.name.is_empty());
        assert!(!app.package_name.is_empty());
        assert!(!app.categories.items.is_empty());
    }
}

#[tokio::test]
async fn fake_flatpak_install_remove_lifecycle() {
    let fp = FakeFlatpak::new();
    fp.add_available("org.gimp.GIMP", "2.10.38");

    // Not installed initially
    assert!(!fp.is_installed("org.gimp.GIMP").await.unwrap());

    // Install
    let progress_count = Arc::new(AtomicUsize::new(0));
    let pc = progress_count.clone();
    fp.install("org.gimp.GIMP", move |_p| {
        pc.fetch_add(1, Ordering::Relaxed);
    })
    .await
    .unwrap();

    assert!(fp.is_installed("org.gimp.GIMP").await.unwrap());
    assert_eq!(
        fp.installed_version("org.gimp.GIMP").await.unwrap().as_deref(),
        Some("2.10.38")
    );
    assert!(progress_count.load(Ordering::Relaxed) >= 2, "should receive multiple progress updates");

    // Remove
    fp.remove("org.gimp.GIMP", |_| {}).await.unwrap();
    assert!(!fp.is_installed("org.gimp.GIMP").await.unwrap());

    // Verify operations were recorded
    let ops = fp.operations();
    assert_eq!(ops.len(), 2);
    assert_eq!(ops[0], FakeFlatpakOp::Install("org.gimp.GIMP".into()));
    assert_eq!(ops[1], FakeFlatpakOp::Remove("org.gimp.GIMP".into()));
}

#[tokio::test]
async fn fake_flatpak_update_flow() {
    let fp = FakeFlatpak::new();
    fp.set_installed("org.mozilla.firefox", "132.0");
    fp.add_update("org.mozilla.firefox", "133.0");

    let updates = fp.check_updates().await.unwrap();
    assert_eq!(updates.len(), 1);
    assert_eq!(updates[0], ("org.mozilla.firefox".into(), "133.0".into()));

    fp.update_all(|_| {}).await.unwrap();

    assert_eq!(
        fp.installed_version("org.mozilla.firefox").await.unwrap().as_deref(),
        Some("133.0")
    );
    assert!(fp.check_updates().await.unwrap().is_empty());
}

#[tokio::test]
async fn fake_flatpak_error_propagation() {
    let fp = FakeFlatpak::new();
    fp.add_available("org.test.App", "1.0");

    // Auth cancelled error
    fp.fail_next(FlatpakError::AuthCancelled);
    let result = fp.install("org.test.App", |_| {}).await;
    assert_eq!(result, Err(FlatpakError::AuthCancelled));
    assert!(!fp.is_installed("org.test.App").await.unwrap());

    // Network error on remove
    fp.set_installed("org.test.App", "1.0");
    fp.fail_next(FlatpakError::NetworkDown("DNS failure".into()));
    let result = fp.remove("org.test.App", |_| {}).await;
    assert_eq!(result, Err(FlatpakError::NetworkDown("DNS failure".into())));
    // Should still be installed after failed remove
    assert!(fp.is_installed("org.test.App").await.unwrap());
}

#[tokio::test]
async fn fake_flatpak_list_installed() {
    let fp = FakeFlatpak::new();
    fp.set_installed("org.gimp.GIMP", "2.10.38");
    fp.set_installed("org.videolan.VLC", "3.0.21");

    let installed = fp.list_installed().await.unwrap();
    assert_eq!(installed.len(), 2);

    let ids: Vec<&str> = installed.iter().map(|(id, _, _)| id.as_str()).collect();
    assert!(ids.contains(&"org.gimp.GIMP"));
    assert!(ids.contains(&"org.videolan.VLC"));
}

#[tokio::test]
async fn fake_flatpak_availability_check() {
    let fp = FakeFlatpak::new();
    assert!(fp.is_available().await);

    fp.set_available(false);
    assert!(!fp.is_available().await);
}

#[test]
fn app_source_display_names() {
    assert_eq!(AppSource::Deb.display_name(), "Debian");
    assert_eq!(AppSource::Flatpak.display_name(), "Flathub");
}

#[test]
fn app_source_default_is_deb() {
    let source = AppSource::default();
    assert_eq!(source, AppSource::Deb);
}