#![allow(clippy::type_complexity)]
//! DP1: the compositor reads the file the theme service writes (/run/sankasi/theme.json), without a parse failure, and a
//! change shows live: the watcher sends the new theme, and applying it changes the colours the window titlebars take
//! from it and asks for a new frame. The service's own writer (platform/theme-service write_cache) writes the file.
use sankasi_compositor::shell::SsdLook;
use sankasi_compositor::state::{CompositorState, OutputConfig};
use sankasi_compositor::theme::{apply_live_theme, load_theme_cache_at, subscribe_theme_events_at};
use sankasi_theme_service as svc;
use std::time::Duration;

fn dark() -> svc::Theme {
    let base = svc::Theme::default();
    let mut o = base.clone();
    o.colours.surface = "#1E1F24".into();
    o.colours.surface_alt = "#2A2B31".into();
    o.colours.on_surface = "#ECEDEF".into();
    o.colours.accent = "#3AA59D".into();
    o.typography.body_size = 15.0;
    svc::merge_overrides(&base, &o)
}

/// An atlas theme with a distinct chrome section so the compositor-drawn title bars change colour on switch.
/// Uses obsidian-black which has a known chrome.bar_top in design/tokens.json.
/// merge_overrides preserves base.id, so the atlas ID is set on the merged result directly.
fn atlas_dark() -> svc::Theme {
    let base = svc::Theme::default();
    let mut o = base.clone();
    o.colours.surface = "#15181D".into();
    o.colours.surface_alt = "#21262E".into();
    o.colours.on_surface = "#F4F6F9".into();
    o.colours.accent = "#3569BD".into();
    let mut t = svc::merge_overrides(&base, &o);
    t.id = "obsidian-black".into();
    t.name = "Obsidian Black".into();
    t
}

/// A light atlas theme with a different chrome.bar_top so switching from dark to light changes the title bar.
fn atlas_light() -> svc::Theme {
    let base = svc::Theme::default();
    let mut o = base.clone();
    o.colours.surface = "#FBFCFD".into();
    o.colours.surface_alt = "#FFFFFF".into();
    o.colours.on_surface = "#20242B".into();
    o.colours.accent = "#2868C7".into();
    let mut t = svc::merge_overrides(&base, &o);
    t.id = "sankasi-silver".into();
    t.name = "Sankasi Silver".into();
    t
}

#[test]
fn the_service_file_parses_and_a_change_shows_live() {
    let dir = std::env::temp_dir().join(format!("sankasi-theme-dp1-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let cache = dir.join("theme.json");
    svc::write_cache(&svc::Theme::default(), &cache).unwrap();
    // the service's output, as the compositor reads it
    let first = load_theme_cache_at(&cache).expect("the compositor parses the service's file");
    assert_eq!(
        first.colours.surface.to_uppercase(),
        svc::Theme::default().colours.surface.to_uppercase()
    );

    let rx = subscribe_theme_events_at(cache.clone(), Duration::from_millis(20));
    std::thread::sleep(Duration::from_millis(60));
    let mut state = CompositorState::new(OutputConfig {
        name: "HEADLESS-1".into(),
        physical_size: (1280, 800),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    });
    state.active_theme = first;
    let before = SsdLook::for_state(&state);

    // the user picks a dark look: the service writes it
    std::thread::sleep(Duration::from_millis(30)); // a later mtime than the first write
    svc::write_cache(&dark(), &cache).unwrap();
    let t = rx
        .recv_timeout(Duration::from_secs(5))
        .expect("the change arrives");
    state.wayland_dirty = false;
    apply_live_theme(&mut state, t);
    assert!(
        state.wayland_dirty,
        "a frame is drawn for it even when nothing else changed"
    );
    assert_eq!(state.active_theme.colours.surface.to_uppercase(), "#1E1F24");
    assert_eq!(state.active_theme.colours.accent.to_uppercase(), "#3AA59D");
    // the titlebars take the service's text size; chrome colours follow the atlas theme when one is set
    let after = SsdLook::for_state(&state);
    assert_eq!(after.text_px, 15.0);
    // dark() carries no atlas ID (default graphite-dark), so bar_top stays at the default pair
    assert_eq!(
        after.bar_top, before.bar_top,
        "without an atlas ID the default pair is used"
    );

    // a file caught half written is read again at the next poll, so the change is not lost
    std::thread::sleep(Duration::from_millis(30));
    std::fs::write(&cache, "{\"schema\": 1, \"colours\": {").unwrap();
    std::thread::sleep(Duration::from_millis(80));
    assert!(rx.try_recv().is_err(), "half a theme is never applied");
    let mut light = svc::Theme::default();
    light.colours.accent = "#C4381F".into();
    // finish the write in place: the same file, only its content changes
    std::fs::write(&cache, serde_json::to_string(&light).unwrap()).unwrap();
    let t = rx
        .recv_timeout(Duration::from_secs(5))
        .expect("the finished file is applied");
    assert_eq!(t.colours.accent.to_uppercase(), "#C4381F");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Switching between atlas themes changes the compositor-drawn title bar colour live: the chrome section of the
/// chosen atlas theme drives `bar_top`, not the default dark/light pair. This is the contract the task asks for.
#[test]
fn switching_atlas_theme_changes_title_bar_colour_live() {
    let dir =
        std::env::temp_dir().join(format!("sankasi-theme-atlas-chrome-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let cache = dir.join("theme.json");

    // Start with obsidian-black (dark atlas theme)
    svc::write_cache(&atlas_dark(), &cache).unwrap();
    let first = load_theme_cache_at(&cache).expect("parses atlas dark");
    assert_eq!(first.id, "obsidian-black");

    let rx = subscribe_theme_events_at(cache.clone(), Duration::from_millis(20));
    std::thread::sleep(Duration::from_millis(60));

    let mut state = CompositorState::new(OutputConfig {
        name: "HEADLESS-1".into(),
        physical_size: (1280, 800),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    });
    state.active_theme = first;
    let dark_look = SsdLook::for_state(&state);

    // Read the expected bar_top from tokens for obsidian-black
    let tokens = sankasi_ui::theme::tokens();
    let expected_dark_bar = sankasi_ui::theme::hex(
        tokens["theme"]["obsidian-black"]["chrome"]["bar_top"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        dark_look.bar_top, expected_dark_bar,
        "obsidian-black chrome.bar_top is used"
    );

    // Switch to sankasi-silver (light atlas theme)
    std::thread::sleep(Duration::from_millis(30));
    svc::write_cache(&atlas_light(), &cache).unwrap();
    let t = rx
        .recv_timeout(Duration::from_secs(5))
        .expect("atlas switch arrives");
    assert_eq!(t.id, "sankasi-silver");
    state.wayland_dirty = false;
    apply_live_theme(&mut state, t);
    assert!(state.wayland_dirty, "frame requested on atlas switch");

    let light_look = SsdLook::for_state(&state);
    let expected_light_bar = sankasi_ui::theme::hex(
        tokens["theme"]["sankasi-silver"]["chrome"]["bar_top"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        light_look.bar_top, expected_light_bar,
        "sankasi-silver chrome.bar_top is used after switch"
    );
    assert_ne!(
        dark_look.bar_top, light_look.bar_top,
        "title bar colour changed between atlas themes"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// A titanium-noir atlas theme with its own chrome section so the three required themes are all covered.
fn atlas_titanium() -> svc::Theme {
    let base = svc::Theme::default();
    let mut o = base.clone();
    o.colours.surface = "#1A1C20".into();
    o.colours.surface_alt = "#24272D".into();
    o.colours.on_surface = "#E8EAED".into();
    o.colours.accent = "#5B8DEF".into();
    let mut t = svc::merge_overrides(&base, &o);
    t.id = "titanium-noir".into();
    t.name = "Titanium Noir".into();
    t
}

/// Each of the three required atlas themes (sankasi-silver, obsidian-black, titanium-noir) drives a distinct
/// bar_top from design/tokens.json when applied live. This is the contract: colour theme choice changes
/// compositor chrome (top bar, dock, window title bars) from the 9-theme tokens without restart.
#[test]
fn silver_obsidian_titanium_each_drive_their_chrome_tokens_live() {
    let dir = std::env::temp_dir().join(format!("sankasi-theme-three-atlas-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let cache = dir.join("theme.json");

    let tokens = sankasi_ui::theme::tokens();
    let expected_bar = |id: &str| {
        sankasi_ui::theme::hex(
            tokens["theme"][id]["chrome"]["bar_top"]
                .as_str()
                .unwrap_or_else(|| panic!("tokens missing chrome.bar_top for {id}")),
        )
        .unwrap()
    };
    let expected_border = |id: &str| {
        sankasi_ui::theme::hex(
            tokens["theme"][id]["chrome"]["border_active"]
                .as_str()
                .unwrap_or_else(|| panic!("tokens missing chrome.border_active for {id}")),
        )
        .unwrap()
    };

    // Seed with obsidian-black so the first read has an atlas ID.
    svc::write_cache(&atlas_dark(), &cache).unwrap();
    let first = load_theme_cache_at(&cache).expect("parses seed");
    assert_eq!(first.id, "obsidian-black");

    let rx = subscribe_theme_events_at(cache.clone(), Duration::from_millis(20));
    std::thread::sleep(Duration::from_millis(60));

    let mut state = CompositorState::new(OutputConfig {
        name: "HEADLESS-1".into(),
        physical_size: (1280, 800),
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
        scale: 1.0,
    });
    state.active_theme = first;

    // The three themes under test, in switch order.
    #[allow(clippy::type_complexity)]
    let cases: &[(&str, fn() -> svc::Theme)] = &[
        ("sankasi-silver", atlas_light),
        ("obsidian-black", atlas_dark),
        ("titanium-noir", atlas_titanium),
    ];

    let mut prev_bar: Option<[u8; 3]> = None;
    for &(id, make) in cases {
        std::thread::sleep(Duration::from_millis(30));
        svc::write_cache(&make(), &cache).unwrap();
        let t = rx
            .recv_timeout(Duration::from_secs(5))
            .unwrap_or_else(|_| panic!("{id} switch did not arrive"));
        assert_eq!(t.id, id, "the watcher delivers the written theme");
        state.wayland_dirty = false;
        apply_live_theme(&mut state, t);
        assert!(state.wayland_dirty, "{id}: frame requested on atlas switch");

        let look = SsdLook::for_state(&state);
        let want_bar = expected_bar(id);
        assert_eq!(look.bar_top, want_bar, "{id}: bar_top matches tokens");
        let want_border = expected_border(id);
        assert_eq!(
            look.border_active, want_border,
            "{id}: border_active matches tokens"
        );
        if let Some(p) = prev_bar {
            assert_ne!(
                p, look.bar_top,
                "{id}: bar_top differs from the previous theme"
            );
        }
        prev_bar = Some(look.bar_top);
    }

    let _ = std::fs::remove_dir_all(&dir);
}
