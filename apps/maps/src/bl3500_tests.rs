#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
/// BL3500: Maps provider API key validation — debounced async validation,
/// checkmark indicator, inline error display. Headless render and state
/// machine tests verify the full validation lifecycle.
use crate::model::*;
use crate::provider::{
    KeyValidationResult, ProviderConfig, TileProviderKind, VALIDATION_CHECKMARK_SIZE_PX,
    VALIDATION_DEBOUNCE_MS, VALIDATION_ERROR_MESSAGE, VALIDATION_SUCCESS_ANIM_MS,
};
use crate::ui::*;
use sankasi_appui::{Fonts, Rgb};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::window::Modifiers;
use sankasi_ui::theme::Theme;

fn pixel(r: &Renderer, x: i32, y: i32) -> Rgb {
    let (w, h) = r.size();
    if x < 0 || y < 0 || x >= w as i32 || y >= h as i32 {
        return [0, 0, 0];
    }
    let i = ((y as u32 * w + x as u32) * 4) as usize;
    let p = r.pixels();
    [p[i] as u8, p[i + 1] as u8, p[i + 2] as u8]
}

struct H {
    ui: MapsUi,
    fonts: Fonts,
    theme: Theme,
    r: Renderer,
}

impl H {
    fn new() -> H {
        let tiles = TileProvider::new(
            Box::new(FixtureSource::default()),
            Box::new(MemoryCache::default()),
            Box::new(FixtureNetwork::default()),
        );
        let mut ui = MapsUi::new(
            tiles,
            Box::new(FixtureSearch::default()),
            Box::new(FixtureRouter),
            Box::new(FixtureOpener::default()),
        );
        ui.tiles.fetch_budget = 10_000;
        let mut h = H {
            ui,
            fonts: Fonts::new(),
            theme: Theme::dark(),
            r: Renderer::new_scaled(1200, 800, 1),
        };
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
    fn key(&mut self, code: u32) {
        self.ui.key(code, &Modifiers::default());
        self.draw();
    }
    fn type_key(&mut self, s: &str) {
        self.ui.text_input(s);
        self.draw();
    }
}

const ENTER: u32 = sankasi_toolkit::focus::KEY_ENTER;
const BACKSPACE: u32 = 14;
const ESC: u32 = sankasi_toolkit::focus::KEY_ESC;

/// BL3500: selecting Mapbox provider shows it in the provider list.
#[test]
fn bl3500_mapbox_provider_appears_in_list() {
    let mut h = H::new();
    // Open the provider sheet.
    h.click("search:provider");
    // The Mapbox row must exist as a hit target.
    assert!(
        h.ui.hits.rect_of("provider:mapbox").is_some(),
        "BL3500: provider:mapbox must appear in the provider sheet"
    );
}

/// BL3500: clicking Mapbox selects it and enables key field.
#[test]
fn bl3500_clicking_mapbox_enables_key_field() {
    let mut h = H::new();
    h.click("search:provider");
    h.click("provider:mapbox");
    assert_eq!(h.ui.selected_kind, TileProviderKind::Mapbox);
    // The key field hit target must exist when Mapbox is selected.
    assert!(
        h.ui.hits.rect_of("provider:key").is_some(),
        "BL3500: provider:key field must appear when Mapbox is selected"
    );
}

/// BL3500: clicking key field activates editing mode.
#[test]
fn bl3500_clicking_key_field_activates_editing() {
    let mut h = H::new();
    h.click("search:provider");
    h.click("provider:mapbox");
    h.click("provider:key");
    assert!(h.ui.editing_key, "BL3500: clicking key field must set editing_key");
}

/// BL3500: typing in key field records text and resets validation.
#[test]
fn bl3500_typing_records_text_and_resets_validation() {
    let mut h = H::new();
    h.click("search:provider");
    h.click("provider:mapbox");
    h.click("provider:key");
    h.ui.now_ms = 1000.0;
    h.type_key("pk.test");
    assert_eq!(h.ui.key_text, "pk.test");
    assert!(
        matches!(h.ui.key_validation, KeyValidationResult::Pending),
        "BL3500: typing must reset validation to Pending"
    );
}

/// BL3500: backspace removes character and resets validation.
#[test]
fn bl3500_backspace_removes_char_and_resets() {
    let mut h = H::new();
    h.click("search:provider");
    h.click("provider:mapbox");
    h.click("provider:key");
    h.type_key("pk.test123");
    h.ui.now_ms = 2000.0;
    h.key(BACKSPACE);
    assert_eq!(h.ui.key_text, "pk.test12");
    assert!(matches!(h.ui.key_validation, KeyValidationResult::Pending));
}

/// BL3500: Enter commits key and triggers immediate validation.
#[test]
fn bl3500_enter_commits_and_validates() {
    let mut h = H::new();
    h.click("search:provider");
    h.click("provider:mapbox");
    h.click("provider:key");
    h.type_key("pk.eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9"); // gitleaks:allow (test fixture, not a real key)
    h.ui.now_ms = 3000.0;
    h.key(ENTER);
    assert!(!h.ui.editing_key, "BL3500: Enter must deactivate editing_key");
    assert!(
        matches!(h.ui.key_validation, KeyValidationResult::Valid),
        "BL3500: valid key format must produce Valid on Enter"
    );
}

/// BL3500: Escape deactivates key field without validating.
#[test]
fn bl3500_escape_deactivates_without_validation() {
    let mut h = H::new();
    h.click("search:provider");
    h.click("provider:mapbox");
    h.click("provider:key");
    h.type_key("invalid");
    h.key(ESC);
    assert!(!h.ui.editing_key, "BL3500: Escape must deactivate editing_key");
    assert!(
        matches!(h.ui.key_validation, KeyValidationResult::Pending),
        "BL3500: Escape must not trigger validation"
    );
}

/// BL3500: debounce fires validation after 300 ms of inactivity.
#[test]
fn bl3500_debounce_fires_after_300ms() {
    let mut h = H::new();
    h.click("search:provider");
    h.click("provider:mapbox");
    h.click("provider:key");
    h.type_key("pk.eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9"); // gitleaks:allow (test fixture, not a real key)
    h.ui.now_ms = 1000.0;
    h.ui.key_last_keystroke_ms = 1000.0;
    h.ui.key_validation = KeyValidationResult::Pending;

    // Before debounce window: still Pending.
    h.at(1200.0);
    assert!(matches!(h.ui.key_validation, KeyValidationResult::Pending));

    // After debounce window: validation fires.
    h.at(1301.0);
    assert!(
        matches!(h.ui.key_validation, KeyValidationResult::Valid),
        "BL3500: debounce must fire validation after {} ms",
        VALIDATION_DEBOUNCE_MS
    );
}

/// BL3500: invalid key format produces Invalid result with correct message.
#[test]
fn bl3500_invalid_key_produces_error_message() {
    let result = crate::provider::validate_api_key_sync("not-a-valid-key");
    match result {
        KeyValidationResult::Invalid(msg) => {
            assert_eq!(msg, VALIDATION_ERROR_MESSAGE);
        }
        other => panic!("BL3500: expected Invalid, got {:?}", other),
    }
}

/// BL3500: switching away from Mapbox does not trigger key validation.
#[test]
fn bl3500_non_mapbox_skips_key_validation() {
    let mut h = H::new();
    h.click("search:provider");
    h.click("provider:osm");
    h.ui.key_text = "pk.test".into();
    h.ui.key_last_keystroke_ms = 0.0;
    h.ui.key_validation = KeyValidationResult::Pending;
    h.at(1000.0);
    assert!(
        matches!(h.ui.key_validation, KeyValidationResult::Pending),
        "BL3500: non-Mapbox provider must not trigger key validation"
    );
}

/// BL3500: validation constants match spec values.
#[test]
fn bl3500_constants_match_spec() {
    assert_eq!(VALIDATION_DEBOUNCE_MS, 300, "BL3500: debounce must be 300 ms");
    assert_eq!(
        VALIDATION_SUCCESS_ANIM_MS, 80,
        "BL3500: checkmark anim must be 80 ms (instant)"
    );
    assert_eq!(VALIDATION_CHECKMARK_SIZE_PX, 16, "BL3500: checkmark must be 16 px");
    assert_eq!(VALIDATION_ERROR_MESSAGE, "Invalid API key");
}

/// BL3500: key validation animation keeps animating() true during fade.
#[test]
fn bl3500_validation_animation_keeps_animating() {
    let mut h = H::new();
    h.ui.selected_kind = TileProviderKind::Mapbox;
    h.ui.key_validation = KeyValidationResult::Valid;
    h.ui.key_result_since_ms = 1000.0;
    h.at(1050.0); // within 80 ms window
    assert!(
        h.ui.animating(),
        "BL3500: must be animating during checkmark fade"
    );
}
/// BL3500: a validated key is stored on disk and reloaded at startup (the shipped
/// MapsUi path: debounce validation stores a valid key; load_provider re-validates it).
#[test]
fn bl3500_valid_key_is_stored_and_reloaded_at_startup() {
    let _lock = crate::provider::ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!("bl3500-key-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
    std::fs::create_dir_all(&dir).unwrap();
    let key_path = dir.join("api-key");
    std::env::set_var("SANKASI_MAPS_API_KEY", &key_path);

    let key = "pk.eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9"; // gitleaks:allow (test fixture, not a real key)
    // Type a valid key through the real UI path and let the debounce validate it.
    let mut h = H::new();
    h.click("search:provider");
    h.click("provider:mapbox");
    h.click("provider:key");
    h.ui.now_ms = 1000.0;
    h.type_key(key);
    h.ui.key_last_keystroke_ms = 1000.0;
    h.at(1301.0);
    assert!(matches!(h.ui.key_validation, KeyValidationResult::Valid), "BL3500: debounce must validate the typed key");
    assert_eq!(std::fs::read_to_string(&key_path).unwrap().trim(), key, "BL3500: a validated key must be stored on disk by the shipped path");

    // A fresh window (load_provider, what app.rs does at startup) starts with it.
    let tiles = TileProvider::new(
        Box::new(FixtureSource::default()),
        Box::new(MemoryCache::default()),
        Box::new(FixtureNetwork::default()),
    );
    let mut ui = MapsUi::new(tiles, Box::new(FixtureSearch::default()), Box::new(FixtureRouter), Box::new(FixtureOpener::default()));
    ui.load_provider(ProviderConfig { kind: TileProviderKind::Mapbox, ..Default::default() });
    assert_eq!(ui.key_text, key, "BL3500: startup must load the stored key");
    assert!(matches!(ui.key_validation, KeyValidationResult::Valid), "BL3500: startup must re-validate the stored key");

    std::env::remove_var("SANKASI_MAPS_API_KEY");
    let _ = std::fs::remove_dir_all(&dir);
}
