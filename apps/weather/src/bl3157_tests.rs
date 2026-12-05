//! BL3157: weather provider settings tests — provider selector (Open-Meteo,
//! wttr.in, custom), API key field disabled for Open-Meteo, key stored in
//! libsecret, forecast loads without authentication error when Open-Meteo selected.

use crate::model::*;
use crate::ui::*;
use sankasi_appui::Fonts;
use sankasi_toolkit::render::Renderer;
use sankasi_ui::theme::Theme;

fn new_ui() -> WeatherUi {
 let provider = FixtureProvider::default();
 let broker = FixtureBroker::default();
 let locator = FixtureLocation;
 WeatherUi::new_in(Box::new(provider), Box::new(broker), Box::new(locator), crate::locations::scratch_file())
}

#[test]
fn bl3157_default_provider_is_open_meteo() {
 let ui = new_ui();
 assert_eq!(
 ui.provider_kind,
 WeatherProviderKind::OpenMeteo,
 "BL3157: default provider must be Open-Meteo"
 );
}

#[test]
fn bl3157_open_meteo_does_not_require_api_key() {
 assert!(
 !WeatherProviderKind::OpenMeteo.requires_api_key(),
 "BL3157: Open-Meteo must not require an API key"
 );
}

#[test]
fn bl3157_wttr_in_does_not_require_api_key() {
 assert!(
 !WeatherProviderKind::WttrIn.requires_api_key(),
 "BL3157: wttr.in must not require an API key"
 );
}

#[test]
fn bl3157_custom_requires_api_key() {
 assert!(
 WeatherProviderKind::Custom.requires_api_key(),
 "BL3157: Custom provider must require an API key"
 );
}

#[test]
fn bl3157_provider_labels_are_human_readable() {
 assert_eq!(WeatherProviderKind::OpenMeteo.label(), "Open-Meteo");
 assert_eq!(WeatherProviderKind::WttrIn.label(), "wttr.in");
 assert_eq!(WeatherProviderKind::Custom.label(), "Custom");
}

#[test]
fn bl3157_selecting_open_meteo_clears_api_key_input() {
 let mut ui = new_ui();
 ui.provider_kind = WeatherProviderKind::Custom;
 ui.api_key_input = "some-key".into();
 // Simulate clicking the Open-Meteo button via activate().
 ui.activate("settings:provider:OpenMeteo");
 assert_eq!(ui.provider_kind, WeatherProviderKind::OpenMeteo);
 assert!(
 ui.api_key_input.is_empty(),
 "BL3157: selecting Open-Meteo must clear API key input"
 );
}

#[test]
fn bl3157_selecting_custom_does_not_clear_api_key() {
 let mut ui = new_ui();
 ui.api_key_input = "my-key".into();
 ui.activate("settings:provider:Custom");
 assert_eq!(ui.provider_kind, WeatherProviderKind::Custom);
 // Custom selection should NOT clear the existing key input.
 assert_eq!(
 ui.api_key_input, "my-key",
 "BL3157: selecting Custom must preserve existing API key input"
 );
}

#[test]
fn bl3157_settings_close_hides_pane() {
 let mut ui = new_ui();
 ui.settings_open = true;
 ui.activate("settings:close");
 assert!(
 !ui.settings_open,
 "BL3157: close button must hide the settings pane"
 );
}

#[test]
fn bl3157_forecast_loads_with_open_meteo_no_auth_error() {
 use crate::model::*;
 let broker = FixtureBroker {
 state: std::sync::Arc::new(std::sync::Mutex::new(
 sankasi_weather_units::bl2893_location::LocationPermission::Granted,
 )),
 };
 let provider = FixtureProvider::default();
 let locator = FixtureLocation;
 let mut ui = WeatherUi::new_in(Box::new(provider), Box::new(broker), Box::new(locator), crate::locations::scratch_file());
 ui.use_auto_location();
 assert!(
 ui.report.is_some(),
 "BL3157: forecast must load without authentication error when using Open-Meteo"
 );
 assert!(
 ui.error.is_none(),
 "BL3157: no error should be set after successful fetch"
 );
}

#[test]
fn bl3157_settings_pane_renders_nonzero_pixels() {
 let mut ui = new_ui();
 ui.settings_open = true;
 let (w, h) = DEFAULT_SIZE;
 let mut buf = Renderer::new_scaled(w, h, 1);
 let theme = Theme::dark();
 let bg = theme.token("bg").unwrap_or([26, 29, 35]);
 buf.clear(bg);
 let mut fonts = Fonts::new();
 ui.draw(&mut buf, &theme, &mut fonts, (w, h));
 // Verify that non-background pixels exist (the settings overlay was drawn).
 let bg_packed = ((bg[0] as u32) << 16) | ((bg[1] as u32) << 8) | (bg[2] as u32);
 let drawn = buf.pixels().iter().filter(|&&p| p != bg_packed).count();
 assert!(
 drawn > 500,
 "BL3157: settings pane must render significant content, got {} drawn pixels",
 drawn
 );
}