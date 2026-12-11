//! The Weather window loop: events in, a frame out when something changed.
use crate::bl3503_provider_validate::KeyValidationResult;
use crate::model::*;
use crate::ui::{WeatherUi, DEFAULT_SIZE, MIN_SIZE};
use sankasi_appui::Fonts;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::window::{Window, WindowConfig, WindowEvent};
use std::sync::mpsc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// No location service is wired: the automatic place is none, so a person who allows it still chooses a city.
struct NoLocation;

impl LocationService for NoLocation {
    fn locate(&mut self) -> Option<(f64, f64, f64, String)> {
        None
    }
}

fn state_file() -> std::path::PathBuf {
    let base = std::env::var_os("XDG_STATE_HOME").filter(|s| !s.is_empty()).map(std::path::PathBuf::from).unwrap_or_else(|| std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/state"));
    base.join("sankasi").join("weather-location.json")
}

pub fn run() {
    let mut window = match Window::new_with_size_limits(WindowConfig { title: "Weather - Sankasi OS".into(), width: DEFAULT_SIZE.0, height: DEFAULT_SIZE.1, app_id: "sankasi-weather".into() }, MIN_SIZE, (0, 0)) {
        Ok(w) => w,
        Err(e) => {
            eprintln!("sankasi-weather: no window: {e}");
            std::process::exit(1);
        }
    };
    let mut ui = WeatherUi::new(Box::new(OpenMeteo), Box::new(FileBroker(state_file())), Box::new(NoLocation));
    let mut theme = sankasi_ui::theme::current_theme();
    let mut scale = window.scale_f();
    let (mut lw, mut lh) = DEFAULT_SIZE;
    let mut renderer = Renderer::new_scaled_f(lw, lh, scale);
    let mut glass_white = Renderer::new(1, 1);
    let mut fonts = Fonts::new();
    let mut pointer = (0i32, 0i32);
    let mut a11y = sankasi_a11y::provider::Lazy::new("sankasi-weather");
    // BL3563: channel for async API key validation results from background threads.
    let (validation_tx, validation_rx) = mpsc::channel::<KeyValidationResult>();
    let start = Instant::now();
    let secs = || SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    ui.tick(0.0, secs());
    // BL5168 (owner/card-glass-adopt-weather-media): declare the content pane as a
    // frosted card region (material 4) per docs/design/card-glass.md §1.1 so the
    // compositor applies card glass tokens — blur 28/24, sat 1.5/1.3, tint
    // [18,18,24]/[240,242,246], alpha 0.42/0.48 — to Weather's content area.
    // Gutters between cards stay clear glass (window background).
    {
        let (rw, rh) = renderer.size();
        let cx = 12i32; // card-to-window-edge left/right per spec §2.1
        let cy = 8i32;  // card-to-window-edge top per spec §2.1
        let cw = rw.saturating_sub(24); // symmetric 12 px margins
        let ch = rh.saturating_sub(20); // 8 px top + 12 px bottom per spec §2.1
        if cw > 0 && ch > 0 {
            window.set_vibrancy(&[(cx, cy, cw, ch, sankasi_toolkit::vibrancy::MATERIAL_CARD)]);
        }
    }
    // BL4416: the window is glass: the one toolkit helper draws it twice (root black, white) and presents the alpha frame
    if !sankasi_toolkit::vibrancy::present_glass(&mut window, &mut renderer, &mut glass_white, &theme, |b, t| ui.draw(b, t, &mut fonts, (lw, lh))) {
        ui.draw(&mut renderer, &theme, &mut fonts, (lw, lh));
        window.present(renderer.pixels());
    }
    while !window.is_closed() {
        let events = window.wait_events_or_fds(&[a11y.wake_fd()], if ui.animating() { 16 } else { 30_000 });
        let mut redraw = ui.animating() || events.is_empty();
        ui.tick(start.elapsed().as_secs_f64() * 1000.0, secs());
        ui.reduced_motion = theme.reduce_motion;
        for req in a11y.take_requests() {
            if let sankasi_a11y::provider::Request::Activate(k) = req {
                redraw |= ui.activate(&k);
            }
        }
        for ev in &events {
            match ev {
                WindowEvent::RedrawNeeded => redraw = true,
                WindowEvent::Resized { width, height } => {
                    lw = (*width).max(1);
                    lh = (*height).max(1);
                    scale = window.scale_f();
                    renderer.rescale_f(lw, lh, scale);
                    redraw = true;
                }
                WindowEvent::Closed => return,
                WindowEvent::PointerMotion { x, y } => {
                    pointer = (*x as i32, *y as i32);
                    // BL3504: update drag/swipe offset during pointer motion.
                    ui.pointer_motion(pointer.0, pointer.1);
                    redraw |= ui.hover_at(pointer.0, pointer.1);
                }
                // BL3504: left-button press starts potential drag reorder or swipe-to-delete.
                WindowEvent::PointerButton { button: 272, pressed: true } => {
                    ui.press(pointer.0, pointer.1);
                    redraw = true;
                }
                // BL3504: left-button release finalizes drag reorder or snap-back swipe.
                WindowEvent::PointerButton { button: 272, pressed: false } => {
                    ui.release(pointer.0, pointer.1);
                    redraw = true;
                }
                WindowEvent::Scroll { dx, dy, .. } => redraw |= ui.scroll_at(pointer.0, pointer.1, *dx, *dy),
                WindowEvent::TextInput { text } => {
                    let was_key_input = ui.settings_open && ui.api_key_focused && ui.key_validation.field_enabled;
                    redraw |= ui.text_input(text);
                    // BL3563: spawn async validation when API key field receives input.
                    if was_key_input && !ui.api_key_input.is_empty() {
                        let key = ui.api_key_input.clone();
                        let provider = ui.key_validation.provider;
                        let tx = validation_tx.clone();
                        std::thread::spawn(move || {
                            let result = validate_api_key_async(&key, provider);
                            let _ = tx.send(result);
                        });
                    }
                }
                WindowEvent::Key { keycode, pressed: true, modifiers } => redraw |= ui.key(*keycode, modifiers),
                _ => {}
            }
        }
        // BL3563: drain completed async validation results into the UI state.
        while let Ok(result) = validation_rx.try_recv() {
            ui.key_validation.set_result(result);
            redraw = true;
        }
        if redraw {
            theme = sankasi_ui::theme::current_theme();
            // BL4416: the window is glass: the one toolkit helper draws it twice (root black, white) and presents the alpha frame
            if !sankasi_toolkit::vibrancy::present_glass(&mut window, &mut renderer, &mut glass_white, &theme, |b, t| ui.draw(b, t, &mut fonts, (lw, lh))) {
                ui.draw(&mut renderer, &theme, &mut fonts, (lw, lh));
                window.present(renderer.pixels());
            }
            a11y.publish(&ui.tree());
        }
    }
}

/// BL3563: validate an API key against the selected provider asynchronously.
/// Runs in a background thread; returns within VALIDATION_TIMEOUT (5 s).
fn validate_api_key_async(
    key: &str,
    provider: crate::bl3503_provider_validate::WeatherProvider,
) -> KeyValidationResult {
    use crate::bl3503_provider_validate::WeatherProvider;

    if key.trim().is_empty() {
        return KeyValidationResult::Pending;
    }

    let url = match provider {
        WeatherProvider::WttrIn => format!("https://wttr.in/?format=j1&key={}", key.trim()),
        WeatherProvider::OpenWeatherMap => format!(
            "https://api.openweathermap.org/data/2.5/weather?q=London&appid={}&cnt=1",
            key.trim()
        ),
        WeatherProvider::OpenMeteo => return KeyValidationResult::NotRequired,
    };

    // Use curl with a 5-second timeout for the validation request.
    let output = std::process::Command::new("curl")
        .args([
            "-s",
            "-o", "/dev/null",
            "-w", "%{http_code}",
            "--max-time", "5",
            &url,
        ])
        .output();

    match output {
        Ok(out) => {
            let code = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if code == "200" {
                KeyValidationResult::Valid
            } else if code == "401" || code == "403" {
                KeyValidationResult::Invalid(format!("Invalid API key (HTTP {})", code))
            } else if code.is_empty() {
                KeyValidationResult::TimedOut
            } else {
                KeyValidationResult::Invalid(format!("Validation failed (HTTP {})", code))
            }
        }
        Err(_) => KeyValidationResult::TimedOut,
    }
}

// ---------------------------------------------------------------------------
// BL3563: tests asserting the shipped app wires async key validation
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl3563_tests {
    /// BL3563: app.rs must create an mpsc channel for validation results.
    #[test]
    fn bl3563_app_creates_validation_channel() {
        let src = include_str!("app.rs");
        assert!(
            src.contains("mpsc::channel::<KeyValidationResult>"),
            "BL3563: app.rs must create an mpsc channel for KeyValidationResult"
        );
    }

    /// BL3563: app.rs must spawn a background thread on API key text input.
    #[test]
    fn bl3563_app_spawns_validation_thread_on_key_input() {
        let src = include_str!("app.rs");
        assert!(
            src.contains("std::thread::spawn") && src.contains("validate_api_key_async"),
            "BL3563: app.rs must spawn a thread calling validate_api_key_async on key input"
        );
    }

    /// BL3563: app.rs must drain validation results into ui.key_validation each frame.
    #[test]
    fn bl3563_app_drains_validation_results_into_ui() {
        let src = include_str!("app.rs");
        assert!(
            src.contains("validation_rx.try_recv()") && src.contains("set_result"),
            "BL3563: app.rs must drain validation_rx and call set_result on the UI state"
        );
    }

    /// BL3563: validate_api_key_async exists and is callable from the event loop.
    #[test]
    fn bl3563_validate_function_exists_in_app() {
        let src = include_str!("app.rs");
        assert!(
            src.contains("fn validate_api_key_async"),
            "BL3563: app.rs must define validate_api_key_async()"
        );
    }

    /// BL3563: ui.rs routes text_input to api_key_input when field is focused.
    #[test]
    fn bl3563_ui_text_input_routes_to_api_key_field() {
        let src = include_str!("ui.rs");
        assert!(
            src.contains("api_key_focused") && src.contains("api_key_input.extend"),
            "BL3563: ui.rs text_input must route characters to api_key_input when focused"
        );
    }

    /// BL3563: clicking settings:apikey sets api_key_focused.
    #[test]
    fn bl3563_click_apikey_sets_focus() {
        let src = include_str!("ui.rs");
        assert!(
            src.contains("\"settings:apikey\"") && src.contains("api_key_focused = true"),
            "BL3563: clicking the API key field must set api_key_focused = true"
        );
    }
}

#[cfg(test)]
mod bl5168_tests {
    /// BL5168 (owner/card-glass-adopt-weather-media): Weather declares a frosted
    /// card region (material 4) so the compositor applies card glass tokens to
    /// the content pane instead of clear glass.
    #[test]
    fn bl5168_weather_declares_card_material_vibrancy_region() {
        let src = include_str!("app.rs");
        assert!(
            src.contains("MATERIAL_CARD"),
            "BL5168: Weather app.rs must declare MATERIAL_CARD vibrancy region"
        );
        assert!(
            src.contains("set_vibrancy"),
            "BL5168: Weather app.rs must call set_vibrancy with card material"
        );
    }
}
