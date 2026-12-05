//! BL1211: real cache, unavailable loopback server, UI banner, and reconnect.
use super::*;
use crate::store_core::catalog_cache::{
    tests::{catalog, server},
    CatalogCache,
};

fn refresh(state: &mut StoreState, cache: CatalogCache) {
    state.refresh_catalog_from_test_cache(cache);
    assert!(state.catalog_status.refreshing);
    let mut wake = libc::pollfd {
        fd: state
            .catalog_refresh_fd()
            .expect("refresh must start the actual worker"),
        events: libc::POLLIN,
        revents: 0,
    };
    assert_eq!(
        unsafe { libc::poll(&mut wake, 1, 6000) },
        1,
        "catalog worker must finish"
    );
    assert!(state.poll_catalog_refresh());
    assert!(state.catalog_refresh_fd().is_none());
    assert!(!state.catalog_status.refreshing);
}

#[test]
fn bl1211_connection_loss_keeps_disk_catalog_browsable_and_paints_offline_banner() {
    let directory = tempfile::tempdir().unwrap();
    let (url, online_server) = server(vec![Some(catalog("1"))]);
    let mut cache = CatalogCache {
        path: directory.path().join("catalog.gz"),
        url,
    };
    let mut state = StoreState::new_for_test();
    state.auto_update_schedule = state::AutoUpdateSchedule::Manual;
    state.discover_all = true;
    let debian_count = state.catalog.len();
    refresh(&mut state, cache.clone());
    online_server.join().unwrap(); // listener is now closed: subsequent requests really fail
    assert!(cache.path.is_file());
    assert_eq!(state.catalog.len(), debian_count + 1);
    assert!(banner_text(&state).is_none());
    let saved_bytes = std::fs::read(&cache.path).unwrap();
    let saved_time = std::fs::metadata(&cache.path).unwrap().modified().unwrap();
    let themes = [Theme::dark(), Theme::light()];
    let mut font = FontCache::new(13.0);
    let mut renderer = Renderer::new(1200, 800);
    let online_frames: Vec<_> = themes
        .iter()
        .map(|theme| {
            draw_frame(&mut renderer, theme, &mut font, &state);
            renderer.pixels().to_vec()
        })
        .collect();

    // A fresh state has no in-memory Flathub entries. The failed refresh must recover
    // them from disk, through the worker and poll-result merger (not synthetic flags).
    state = StoreState::new_for_test();
    state.auto_update_schedule = state::AutoUpdateSchedule::Manual;
    state.discover_all = true;
    assert!(state
        .catalog
        .find_by_package("org.example.Editor")
        .is_none());
    refresh(&mut state, cache.clone());
    assert!(
        state.is_offline(),
        "actual connection failure must enter offline mode: {:?}",
        state.catalog_status
    );
    assert_eq!(state.catalog_status.fetched_at, Some(saved_time));
    assert_eq!(
        std::fs::read(&cache.path).unwrap(),
        saved_bytes,
        "offline refresh must not overwrite cache"
    );
    assert_eq!(
        state.catalog.len(),
        debian_count + 1,
        "Debian and cached Flathub entries survive"
    );
    let editor = state.catalog.find_by_package("org.example.Editor").unwrap();
    assert_eq!(editor.version, "1");
    assert_eq!(editor.source, crate::store_core::AppSource::Flatpak);
    let banner = banner_text(&state).expect("offline banner must exist").0;
    assert!(
        banner.contains("No connection") && banner.contains("saved catalogue"),
        "{banner}"
    );
    for (theme, online) in themes.iter().zip(&online_frames) {
        draw_frame(&mut renderer, theme, &mut font, &state);
        // BL2461/BL2820: offline the content area is the full-page offline state (illustration, headline, body, Retry), not the old
        // banner at the foot: the frame changes over the whole page and the headline has ink
        let changed = (60..760)
            .flat_map(|y| (230..1180).map(move |x| y * 1200 + x))
            .filter(|&i| renderer.pixels()[i] != online[i])
            .count();
        assert!(
            changed > 1000,
            "the offline state must actually change the rendered page: {changed}"
        );
        let panel = sankasi_toolkit::render::pack(theme.token("panel").unwrap_or(theme.panel));
        let ink = (385..420)
            .flat_map(|y| (300..900).map(move |x| y * 1200 + x))
            .filter(|&i| renderer.pixels()[i] != panel)
            .count();
        assert!(
            ink > 100,
            "the offline headline must be readable: {ink}"
        );
    }
    let slot = state
        .browse_apps()
        .iter()
        .position(|app| app.package_name == "org.example.Editor")
        .unwrap();
    assert!(slot < browse_model::PER_PAGE);
    let (x, y, _, _) = browse_model::card_rect_t(slot, 1200, state.grid_top());
    // BL3004: offline with a saved catalogue the cards stay (under the offline banner) and can be opened; the full-page offline state of
    // BL2461 is only for no saved catalogue
    assert_eq!(state.handle_click(x + 20, y + 20, 1200), state::ClickAction::Redraw);
    state.selected_app = state.catalog.find_by_package("org.example.Editor").cloned();
    state.active_tab = state::Tab::AppPage;
    assert_eq!(
        state.selected_app.as_ref().unwrap().package_name,
        "org.example.Editor"
    );

    let (url, reconnected_server) = server(vec![Some(catalog("2"))]);
    cache.url = url;
    refresh(&mut state, cache.clone());
    reconnected_server.join().unwrap();
    assert!(!state.is_offline());
    assert!(state.catalog_status.refresh_error.is_none());
    assert!(
        banner_text(&state).is_none(),
        "successful reconnect clears the offline notice"
    );
    assert_eq!(state.catalog.len(), debian_count + 1);
    assert_eq!(
        state.selected_app.as_ref().unwrap().version,
        "2",
        "open cached page updates after reconnect"
    );
    assert_eq!(
        cache.cached().apps[0].version,
        "2",
        "successful refresh replaces disk cache"
    );
}
