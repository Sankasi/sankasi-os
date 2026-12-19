//! BL9666 (pc5audit/weather-location-flow): "Use my location" is offered while the
//! screen says no location service is connected. The unavailable, denied and successful
//! location states must each lead to a working city forecast or a clear recovery action.

use crate::model::*;
use crate::ui::WeatherUi;
use sankasi_appui::Fonts;
use sankasi_toolkit::focus::KEY_ENTER;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::window::Modifiers;
use sankasi_ui::theme::Theme;
use sankasi_weather_units::bl2893_location::LocationPermission;
use std::sync::Mutex;
use std::sync::Arc;

/// A machine with no location service connected (what app.rs wires: `NoLocation`).
struct NoService;
impl LocationService for NoService {
    fn available(&self) -> bool {
        false
    }
    fn locate(&mut self) -> Option<(f64, f64, f64, String)> {
        None
    }
}

struct T {
    _state: tempfile::TempDir,
    ui: WeatherUi,
    fonts: Fonts,
    theme: Theme,
    r: Renderer,
}

impl T {
    fn build(locator: Box<dyn LocationService>, permission: LocationPermission) -> T {
        let state = tempfile::tempdir().unwrap();
        let broker_state = Arc::new(Mutex::new(permission));
        struct FixedBroker(Arc<Mutex<LocationPermission>>);
        impl PermissionBroker for FixedBroker {
            fn location(&mut self) -> LocationPermission {
                *self.0.lock().unwrap()
            }
            fn answer(&mut self, allow: bool) -> LocationPermission {
                let p = if allow { LocationPermission::Granted } else { LocationPermission::Denied };
                *self.0.lock().unwrap() = p;
                p
            }
        }
        let ui = WeatherUi::new_in(
            Box::new(FixtureProvider::default()),
            Box::new(FixedBroker(broker_state)),
            locator,
            state.path().join("weather-locations.json"),
        );
        let mut t = T { _state: state, ui, fonts: Fonts::new(), theme: Theme::dark(), r: Renderer::new_scaled(1000, 700, 1) };
        t.draw();
        t
    }

    fn draw(&mut self) {
        self.ui.draw(&mut self.r, &self.theme, &mut self.fonts, (1000u32, 700u32));
    }

    fn click(&mut self, id: &str) {
        let r = self.ui.hits.rect_of(id).unwrap_or_else(|| panic!("no hit {id}"));
        self.ui.click(r.0 + r.2 / 2, r.1 + r.3 / 2);
        self.draw();
    }
}

/// Unavailable: the card offers city selection only — "Use my location" is not there —
/// and choosing a city leads to a working forecast.
#[test]
fn bl9666_unavailable_service_offers_city_selection_and_reaches_a_forecast() {
    let mut t = T::build(Box::new(NoService), LocationPermission::NotAsked);
    assert!(t.ui.hits.rect_of("perm:manual").is_some(), "Pick a city is offered");
    assert!(t.ui.hits.rect_of("perm:allow").is_none(), "Use my location is NOT offered with no service connected");
    t.click("perm:manual");
    assert!(t.ui.typing);
    t.ui.text_input("lon");
    t.ui.text_input("don");
    t.ui.key(KEY_ENTER, &Modifiers::default());
    t.draw();
    assert_eq!(t.ui.places[0].name, "London");
    assert!(t.ui.report.is_some(), "the typed city's forecast loads");
    assert!(t.ui.hits.rect_of("perm:allow").is_none(), "the question does not come back");
}

/// Unavailable, odd path: if "Use my location" is ever reached with no service (a stale
/// hit region), it falls back to choosing a city instead of recording an answer nothing
/// can act on.
#[test]
fn bl9666_allow_with_no_service_falls_back_to_chosing_a_city() {
    let mut t = T::build(Box::new(NoService), LocationPermission::NotAsked);
    t.ui.allow_location();
    t.draw();
    assert!(t.ui.typing, "no dead end: the person is left choosing a city");
    assert_eq!(t.ui.permission, LocationPermission::Denied);
    assert!(t.ui.places.is_empty(), "nothing was invented from a service that is not there");
}

/// Successful: with a service connected "Use my location" is offered and works as before.
#[test]
fn bl9666_connected_service_offers_use_my_location_and_loads_the_place() {
    let mut t = T::build(Box::new(FixtureLocation), LocationPermission::NotAsked);
    t.click("perm:allow");
    assert_eq!(t.ui.permission, LocationPermission::Granted);
    assert_eq!(t.ui.places[0].source, PlaceSource::Auto);
    assert!(t.ui.report.is_some());
}

/// Denied: the person who answered "no" and has no place keeps a clear recovery action —
/// the empty state says the location is off and "Add a location" brings the weather back.
#[test]
fn bl9666_denied_state_keeps_a_clear_recovery_action() {
    let mut t = T::build(Box::new(FixtureLocation), LocationPermission::Denied);
    // the empty state's explanation is shipped copy: assert the source carries it (the
    // bl4519 precedent) so the sentence cannot be dropped silently
    let src = include_str!("ui.rs");
    assert!(src.contains("Location is off. Add a city to see the weather."));
    // and the recovery works end to end
    let r = t.ui.hits.rect_of("add_location").expect("Add a location is there");
    // the app's pointer path goes through press() (app.rs), where the button lives
    t.ui.press(r.0 + r.2 / 2, r.1 + r.3 / 2);
    t.draw();
    assert!(t.ui.typing);
    t.ui.text_input("chen");
    t.ui.text_input("nai");
    t.ui.key(KEY_ENTER, &Modifiers::default());
    t.draw();
    assert!(!t.ui.places.is_empty());
    assert!(t.ui.report.is_some(), "adding a city after a denial loads a forecast");
}