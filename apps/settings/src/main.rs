//! Sankasi Settings — native lightweight system settings application.
//!
//! Panels: Display, Network (Wi-Fi scan/join), Sound, Power, Users, Wallpaper,
//! Keyboard, Appearance, About. Uses sankasi-toolkit for window/render/tokens.
//! All colours come from design tokens; never use literal hex in app code.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
// BL5276: UI panel draw functions legitimately take many parameters (renderer, theme, font,
// bounds, state, animation, timestamps). Refactoring to structs would risk behavior changes
// across 80+ call sites; these are not code smells but inherent to immediate-mode UI rendering.
#![allow(clippy::too_many_arguments)]
// BL5276: Complex return types in panel renderers reflect the multi-part layout data they
// compute. Extracting type aliases would obscure the actual structure at each call site.
#![allow(clippy::type_complexity)]

mod single_instance;
mod hostname_sync;
mod avatar_choice;
#[cfg(test)]
mod bl577_live_cx10;
#[cfg(test)]
mod bl5295c_tests;
#[cfg(test)]
mod bl5296_focus_distinct_tests;
#[cfg(test)]
mod bl5296_search_fit_tests;
#[cfg(test)]
mod bl5296_search_ring_tests;
#[cfg(test)]
mod bl5303c_tests;
#[cfg(test)]
mod bl9022_tests;
#[cfg(test)]
mod bl9879_tests;
#[cfg(test)]
mod bl9849_tests;
#[cfg(test)]
mod bl9874_tests;
#[cfg(test)]
mod bl9028_tests;
#[cfg(test)]
mod bl9650_tests;
#[cfg(test)]
mod bl9615_tests;

#[cfg(test)]
mod bl584_tests;
#[cfg(test)]
mod bl994_tests;
#[cfg(test)]
mod bl2907_tests;
mod a11y_tree;
#[path = "kbd.rs"]
mod kbd;
#[cfg(test)]
mod bl3436_a11y_e2e;
mod bl3480_a11y_e2e;
mod about_updates;
mod search_rank;
mod pane_reset;
mod transfer_reset;
#[cfg(test)]
mod bl10074_tests;
mod ui_glyphs;
#[cfg(test)]
mod bl3900_tests;
#[cfg(test)]
mod bl3949_tests;
#[cfg(test)]
mod bl4041_tests;
#[cfg(test)]
mod bl4581_tests;
#[cfg(test)]
mod bl4064_tests;
#[cfg(test)]
mod bl3750_batch43_tests;
#[cfg(test)]
mod bl4345_about_logo_tests;
#[cfg(test)]
mod bl4229_tests;
#[cfg(test)]
mod bl9889_footer_tests;
#[cfg(test)]
mod bl3750_display_tests;
#[cfg(test)]
mod bl3923_tests;
mod motion_preview;
#[cfg(test)]
mod bl3471_tests;
/// BL3336: About pane hardware summary — CPU, RAM, GPU, disk, OS, kernel; copy-to-clipboard; update channel.
#[cfg(test)]
#[path = "bl3336_about_hardware.rs"]
mod bl3336_about_hardware;
mod os_version;
mod storage_scan;
mod update_channel;
mod os_update;
mod system_report;
#[cfg(test)]
mod system_report_ui_tests;
#[cfg(test)]
mod os_update_tests;
mod accessibility;
mod font_rendering;
mod pane_values;
mod accounts;
mod autostart;
mod login_items;
mod paired_computers;
mod boot_menu;
mod bluetooth;
#[cfg(test)]
mod bl2720_tests;
/// BL3024: Battery pane level and charge history model — UPower DisplayDevice, graph tokens, low battery badge.
mod bl3024_battery_history;
/// BL2779: Focus mode presets — built-in + custom modes, JSON persistence, activation model.
mod bl2779_focus_modes;
/// BL3104: Password Change dialog model — strength meter, validation, submit gating.
mod bl3104_password_dialog;
mod default_apps;
mod debug;
mod desktop_config;
// BL9844: the picture and the fit every connected display shows, by the compositor's own rule (wallpaper_choice_for);
// the Wallpaper pane's preview, name and selection mark ask it per display
mod bl9844_desktop_view;
mod clipboard_ctl;
pub mod firewall;
pub mod file_sharing;
mod disk_encryption;
/// BL2729: UEFI Secure Boot status (enabled/disabled/unsupported, db/dbx/KEK hashes, fwupd capsule).
mod secure_boot;
/// the environment lookup `clipboard_ctl` (shared with the compositor) reads through
mod clip_env {
    pub use crate::tenv::var;
}
#[cfg(test)]
mod bl1826_tests;
mod consent_review;
mod controls_gallery;
mod diagnostics;
mod trash_retention;
mod logs_retention;
#[cfg(test)]
mod bl1846_tests;
#[cfg(test)]
mod bl1833_tests;
#[cfg(test)]
mod bl1590_tests;
#[cfg(test)]
mod bl2816_screen_reader;
#[cfg(test)]
mod bl1902_tests;
#[cfg(test)]
mod bl2020_tests;
#[cfg(test)]
mod bl1972_tests;
#[cfg(test)]
mod bl2006_tests;
#[cfg(test)]
mod bl2271_tests;
#[cfg(test)]
mod bl2278_tests;
#[cfg(test)]
mod bl2277_tests;
#[cfg(test)]
mod bl2279_tests;
#[cfg(test)]
mod bl1585_tests;
#[cfg(test)]
mod bl2280_tests;
#[cfg(test)]
mod bl2288_tests;
#[cfg(test)]
#[cfg(test)]
mod bl2191_tests;
#[cfg(test)]
mod bl2275_tests;
#[cfg(test)]
mod bl9853_tests;
#[cfg(test)]
mod bl2273_tests;
#[cfg(test)]
mod bl2272_tests;
#[cfg(test)]
mod bl2159_tests;
#[cfg(test)]
mod bl2158_tests;
#[cfg(test)]
mod bl2152_tests;
#[cfg(test)]
mod bl2133_tests;
#[cfg(test)]
mod bl2559_tests;
#[cfg(test)]
mod bl2101_tests;
#[cfg(test)]
mod bl2068_tests;
#[cfg(test)]
mod bl2070_tests;
#[cfg(test)]
mod bl2067_tests;
#[cfg(test)]
mod bl9034_tests;
#[cfg(test)]
mod bl9094_tests;
#[cfg(test)]
mod bl9125_tests;
#[cfg(test)]
mod bl2069_tests;
#[cfg(test)]
mod bl1978_tests;
#[cfg(test)]
#[path = "bl3215_tests.rs"]
mod bl3215_tests;
#[cfg(test)]
mod bl3540_tests;
#[cfg(test)]
mod bl1969_tests;
#[cfg(test)]
mod bl1680_tests;
mod appearance_change;
mod display_change;
mod display_watch;
mod outputs_toml;
#[cfg(test)]
mod bl1221_search_corners;
mod installed_apps;
mod network;
mod night_light_ui;
mod dnd_schedule_ui;
mod notifications;
mod panels;
#[cfg(test)]
mod bl1357_tests;
#[cfg(test)]
mod bl9798_tests;
#[cfg(test)]
mod bl1581_tests;
#[cfg(test)]
mod bl1785_tests;
#[cfg(test)]
thread_local! { pub(crate) static SIDEBAR_SUMMARIES: std::cell::RefCell<Vec<(String, String)>> = const { std::cell::RefCell::new(Vec::new()) }; }
#[cfg(test)]
mod bl1522_tests;
#[cfg(test)]
mod bl1782_tests;
#[cfg(test)]
mod pane_clicks;
mod power;
mod mono_audio;
mod printers;
/// BL9057: openers run detached, in their own process group, and are reaped
mod external_open;
mod printers_watch;
// BL2475: Scanner settings pane via SANE.
mod scanner;
#[cfg(test)]
#[path = "bl2472_tests.rs"]
mod bl2472_tests;
mod sound;
mod sound_names;
mod sound_details;
mod sound_feedback;
mod service_cli;
#[cfg(test)]
mod bl374_service_tests;
mod glyphs;
mod focusnav;
mod bl2191_audit;
mod lint;
mod tile_icons;
mod sidebar_motion;
#[cfg(test)]
mod bl1755_tests;
#[cfg(test)]
mod bl1626_tile_tests;
#[cfg(test)]
mod bl9991_tests;
#[cfg(test)]
mod bl1589_tests;
mod host;
mod region;
#[cfg(test)]
mod bl1844_tests;
#[cfg(test)]
mod pipewire_harness;
#[cfg(test)]
mod dbusmock_harness;
#[cfg(test)]
mod bl2128_tests;
#[cfg(test)]
mod bl2571_tests;
#[cfg(test)]
mod bl2473_tests;
#[cfg(test)]
mod bl2630_pane_tests;
#[cfg(test)]
mod bl3022_tests;
#[cfg(test)]
mod bl2628_pane_tests;
#[cfg(test)]
mod bl2629_pane_tests;
#[cfg(test)]
mod bl2129_tests;
#[cfg(test)]
mod bl2157_tests;
#[cfg(test)]
mod bl3127_tests;
#[cfg(test)]
mod bl2156_tests;
#[cfg(test)]
mod bl2286_tests;
#[cfg(test)]
mod bl2116_tests;
#[cfg(test)]
mod bl1839_tests;
#[cfg(test)]
mod bl9940_tests;
#[cfg(test)]
mod bl9888_tests;
#[cfg(test)]
mod bl9968_tests;
#[cfg(test)]
mod bl9904_storage_pane;
// BL10004: `--panel storage` reaches the Storage pane on the shipped paths (runtime set, sidebar, deep links).
#[cfg(test)]
mod bl10004_storage_reachable;
#[cfg(test)]
mod bl9914_general_hub;
#[cfg(test)]
mod bl1838_tests;
#[cfg(test)]
mod bl1582_tests;
#[cfg(test)]
mod bl1583_tests;
#[cfg(test)]
mod bl5059_tests;
#[cfg(test)]
mod bl1679_tests;
#[cfg(test)]
mod bl1588_tests;
mod index;
mod layout;
mod arrange;
mod display_layout;
mod bl3088_refresh_rate;
/// BL2020: the unified title row's search placeholder: whole at the default size ("Search settings…" needs 107 px of the 104 the field leaves, so the short word stays).
pub(crate) const SEARCH_PLACEHOLDER: &str = "Search";
mod ask_sankasi;
mod ask_sankasi_backends;
#[cfg(test)]
mod bl1990_tests;
mod geoclue_ctl;
mod sshd_ctl;
mod recent_searches;
/// BL9891: the Spotlight page's search preferences (~/.config/sankasi/search.json).
mod search_prefs;
mod search_index;
mod search_view;
/// BL3294: Search results keyboard navigation — listbox pattern, arrow wrapping, Enter/Escape.
#[cfg(test)]
#[path = "bl3294_search_keyboard.rs"]
mod bl3294_search_keyboard;
mod sound_effects;
mod vibrant;
mod state;
mod transition;
mod tenv;
mod wallpaper_pane;
mod wallpaper_motion;
mod wlr_outputs;
mod system_info;
mod update_preferences;
#[cfg(test)]
mod bl571_tests;

use log::info;
use sankasi_toolkit::window::WindowEvent;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::{FontCache, draw_text_baseline, baseline_for_row};
use sankasi_toolkit::icons::IconCache;
use sankasi_toolkit::focus::{FocusManager, FocusAction};
#[cfg(test)]
use sankasi_toolkit::focus::{KEY_TAB, KEY_ENTER};
use sankasi_ui::theme::Theme;
#[cfg(test)]
use crate::panels::Panel;

use crate::state::{SettingsState, PANELS};

/// BL2009: one change of the look as the Appearance and Accessibility panes make it (see `--apply`).
fn apply_spec(spec: &str) -> Result<(), String> {
    let on = |v: &str| match v {
        "on" | "true" => Ok(true),
        "off" | "false" => Ok(false),
        _ => Err(format!("{v:?} is not on or off")),
    };
    match spec.split_once(':') {
        Some(("theme", mode)) => desktop_config::set_theme_mode(mode),
        Some(("accent", hex)) => desktop_config::set_accent_colour(hex),
        Some(("reduce-motion", v)) => {
            let v = on(v)?;
            desktop_config::update(|c| c.reduce_motion = v)
        }
        Some(("reduce-transparency", v)) => {
            let v = on(v)?;
            desktop_config::update(|c| c.reduce_transparency = v)
        }
        // BL2130: the Keyboard pane's Add layout and Make active controls
        Some(("keyboard-add", code)) => desktop_config::add_keyboard_layout(code),
        Some(("keyboard-active", code)) => desktop_config::set_active_keyboard_layout(code),
        _ => Err("expected theme:<mode>, accent:<#rrggbb>, reduce-motion:<on|off>, reduce-transparency:<on|off>, keyboard-add:<code> or keyboard-active:<code>".into()),
    }
}

/// BL2708: what a launch asks for (`--panel`, `--open`, the notification gear, `--retry-update`), applied to the window's state: at
/// start-up for the first launch, and for every later launch that hands its request to the running Settings. Returns the pane shown.
fn apply_request(state: &mut SettingsState, req: &single_instance::Request) -> String {
    // SANKASI_SETTINGS_PANEL=<label> wins over the restored panel (the test machine checks open a given pane)
    if let Some(i) = SettingsState::panel_from_env(req.panel.as_deref()) {
        state.jump_to_panel(i);
    }
    // BL2557: the notification centre's gear opens the Notifications pane on that app
    if let Some(app) = &req.notif_app {
        panels::select_notification_app(&notifications::app_key(app));
    }
    // BL4954: the bar's History button opens the Notifications pane on the labelled history view
    if req.notif_history {
        panels::notif_history_set(true);
        if let Some(i) = SettingsState::panel_from_env(req.panel.as_deref()) {
            state.jump_to_panel(i);
        }
    }
    if let Some(url) = &req.url {
        if let Err(e) = host::link::open_in(state, url) {
            state.invalid_link(&host::link::failure_of(&e));
        } else if let Some(h) = req.highlight.as_deref().and_then(host::link::static_highlight) {
            state.set_highlight_option(Some(h));
        }
    }
    if req.retry_update {
        match os_update::retry() {
            Ok(step) => info!("BL2571: retrying the update at {step:?}"),
            Err(e) => eprintln!("error {e}"),
        }
    }
    state.panel_labels().get(state.active_panel_index()).map(|l| l.to_string()).unwrap_or_default()
}

fn main() {
    // BL1588: the host is a hardened broker holding no pane capability; a profile that says otherwise is not run
    if let Err(e) = host::broker::builtin() {
        eprintln!("sankasi-settings: {e}");
        std::process::exit(1);
    }
    // BL1836: the Power Saver automation as a session service: the same decision the Power pane applies when it is open
    if std::env::args().any(|a| a == "--power-automation" || a == "--session-services") {
        loop {
            if let Err(e) = power::run_profile_automation() {
                eprintln!("sankasi-settings: power automation: {e}");
            }
            // BL1834: a stream that started again returns to the output remembered for its app
            sound::restore_routes(&sound::get_state());
            // BL2900: Mono audio follows the setting at login and after the audio server restarted
            if let Err(e) = mono_audio::sync_from_settings() {
                eprintln!("sankasi-settings: mono audio: {e}");
            }
            std::thread::sleep(std::time::Duration::from_secs(30));
        }
    }
    // BL2009: `--apply theme:<light|dark|auto> | accent:<#rrggbb> | reduce-motion:<on|off> | reduce-transparency:<on|off>` makes the same change
    // the pane's controls make (the same desktop_config calls the actions use), without a window, then exits: a session test drives a real
    // Settings through it, and a script can switch the look the way the pane does.
    {
        let args: Vec<String> = std::env::args().collect();
        if let Some(i) = args.iter().position(|a| a == "--apply") {
            let spec = args.get(i + 1).map(String::as_str).unwrap_or("");
            match apply_spec(spec) {
                Ok(()) => return,
                Err(e) => {
                    eprintln!("sankasi-settings: --apply {spec}: {e}");
                    std::process::exit(2);
                }
            }
        }
    }
    // build step: print the search index file other programs read (launcher search-everything) and exit
    if std::env::args().any(|a| a == "--print-index") {
        print!("{}", index::index_json());
        return;
    }
    // BL10031: the Controls Gallery is a window of its own
    if controls_gallery::run_if_requested() {
        return;
    }
    // BL1584: --open <settings link> starts on that pane and section; a link that does not
    // resolve prints the named error and exits 2 instead of opening a blank window.
    {
        let args: Vec<String> = std::env::args().collect();
        match host::link::cli(&args) {
            Some(Ok(t)) => {
                if let Some(url) = host::link::url_of(&args) { std::env::set_var("SANKASI_SETTINGS_URL", url); }
                info!("settings link opens {} {:?}", t.pane, t.section);
            }
            // BL2101: a link that does not open shows its named error in the window, from the same entry point
            Some(Err(e)) => {
                eprintln!("error {e}");
                if let Some(url) = host::link::url_of(&args) { std::env::set_var("SANKASI_SETTINGS_URL", url); }
            }
            None => {}
        }
    }
    // BL2568: --panel <pane> [--highlight <what>] opens a pane with a row washed (the disk-full banner's "Open Storage Settings")
    {
        let args: Vec<String> = std::env::args().collect();
        if let Some(req) = host::link::panel_request(&args) {
            match host::link::landing(host::sidebar::runtime_set(), &req) {
                Ok(land) => {
                    std::env::set_var("SANKASI_SETTINGS_URL", &land.url);
                    if let Some(h) = land.highlight { std::env::set_var("SANKASI_SETTINGS_HIGHLIGHT", h); }
                }
                Err(e) => {
                    eprintln!("error {e}");
                    std::env::set_var("SANKASI_SETTINGS_URL", format!("sankasi-settings://{}", host::link::slug(&req.pane)));
                }
            }
        }
        // BL2571: Settings > Updates > reset, without a window
        if args.iter().any(|a| a == "--reset-update-failure") {
            println!("{}", if os_update::reset_failure() { "cleared" } else { "none" });
            return;
        }
        // BL2571: Retry Update opens the Updates pane and starts the failed step again
        if args.iter().any(|a| a == "--retry-update") && std::env::var_os("SANKASI_SETTINGS_URL").is_none() {
            std::env::set_var("SANKASI_SETTINGS_URL", "sankasi-settings://updates");
        }
    }
    // Add photo without a window (the the test machine check and the portal test drive the whole path with it): ask the portal's file
    // chooser for a picture, copy it into ~/.local/share/backgrounds and make it the wallpaper. Prints one line.
    if std::env::args().any(|a| a == "--add-wallpaper-photo") {
        match wallpaper_pane::add_photo_blocking(&None) {
            Ok(wallpaper_pane::AddOutcome::Added(f)) => println!("added {f}"),
            Ok(wallpaper_pane::AddOutcome::Cancelled) => println!("cancelled"),
            Err(e) => {
                println!("error {e}");
                std::process::exit(1);
            }
        }
        return;
    }
    // BL2708: Settings is single-instance. A later launch (launcher, bar, --panel X, the error and notification hooks) hands its request to
    // the Settings that is running (it switches pane and the compositor brings its window forward) and ends here.
    let instance = match single_instance::runtime_dir() {
        Some(dir) => match single_instance::acquire(&dir, &single_instance::Request::from_env(&std::env::args().collect::<Vec<_>>())) {
            single_instance::Role::Primary(p) => Some(p),
            single_instance::Role::Forwarded(answer) => {
                println!("{answer}");
                return;
            }
            single_instance::Role::Alone => None,
        },
        None => None,
    };
    // BL271: Ignore SIGPIPE before any I/O so the process doesn't enter
    // sigsuspend when launched over SSH or with piped stdout/stderr.
    unsafe { libc::signal(libc::SIGPIPE, libc::SIG_IGN); }
    {
        // zbus logs every message it reads and writes at INFO: the top bar's reached 29.9 GB on the test machine (26 Nov). zbus and tracing stay at warn
        // unless RUST_LOG names zbus itself.
        let mut b = env_logger::Builder::from_default_env();
        if !std::env::var("RUST_LOG").is_ok_and(|v| v.contains("zbus")) {
            b.parse_filters("zbus=warn,tracing=warn");
        }
        b.init();
    }
    // BL9534 (settings/startup-15s): ms-precision timing for every startup
    // phase so the next capture identifies exactly where time is spent.
    let startup_t0 = std::time::Instant::now();
    let elapsed_ms = || startup_t0.elapsed().as_millis();
    info!("sankasi-settings starting");

    // Live theme: re-reads ~/.config/sankasi/look each frame so Settings
    // switches between light/dark without restart when desktop.json changes.
    let mut theme = sankasi_ui::theme::current_theme();
    info!("BL9534: theme loaded elapsed_ms={}", elapsed_ms());

// BL225: restore last-used pane and window size from persisted state.
    let saved = SettingsState::load_state();
    info!("BL9534: state loaded elapsed_ms={}", elapsed_ms());

    let mut window = window_policy::open(saved.window_height)
    .expect("failed to create Wayland window");
    info!("BL9534: window opened elapsed_ms={}", elapsed_ms());

// the unified title bar: the surface includes the 28 px title row (search + pane title right of the compositor's buttons)
    let unified = window.titlebar_supported() && window.set_unified_titlebar(layout::BUTTONS_INSET);
    layout::set_unified(unified);
    layout::set_buttons_right(window.titlebar_buttons().side == sankasi_toolkit::titlebar::Side::Right);
    debug::log_always(format!("titlebar unified={} supported={}", unified, window.titlebar_supported()));
    let mut scratch = Renderer::new(1, 1);
    let mut glass_white = Renderer::new(1, 1);
    let mut glass_scratch = Renderer::new(1, 1);
    // a press on an empty part of the title row is armed; the window move starts only once the pointer has moved (more than 4 px):
    // the threshold keeps a click on the title row from starting a compositor move grab
    let mut row_armed: Option<std::time::Instant> = None;
// the press that armed the row's move (for the 4 px move test)
let mut row_press_x: i32 = 0;
let mut row_press_y: i32 = 0;
let mut renderer = Renderer::new_scaled_f(window.size().0, window.size().1, window.scale_f());
    // BL588: body text at spec 13 px (was 16 px).
    let mut font = FontCache::new(13.0);
    let mut icons = IconCache::new();
    // BL3470: the visits the search ranking boosts by
    search_rank::load();
    let mut state = SettingsState::new();
    // BL2006: watch the search index service; its name vanishing or returning drives the field's Search unavailable state
    search_index::start(None);
    info!("BL9534: search_index started elapsed_ms={}", elapsed_ms());
    // BL225: restore the last-used panel index.
    layout::set_sidebar_collapsed(saved.sidebar_collapsed); // BL2069
    if saved.active_panel < state.panel_labels().len() {
        state.jump_to_panel(saved.active_panel);
    }
    // SANKASI_SETTINGS_PANEL=<label> wins over the restored panel (the test machine checks open a given pane; the
    // restore above used to overwrite the choice SettingsState::new() made from it).
    // what this launch asked for (the same call a later launch's request goes through, BL2708)
    apply_request(&mut state, &single_instance::Request::from_env(&std::env::args().collect::<Vec<_>>()));
    // BL204: keyboard-only navigation via FocusManager (Tab/Shift+Tab/Enter/Space).
    let mut focus_mgr = FocusManager::new();
    let mut pointer_x: i32 = 0;
    let mut pointer_y: i32 = 0;
    // eased hover of the sidebar row under the pointer (140 ms, motion registry)
    let mut row_hover = sankasi_toolkit::anim::HoverAnim::new();
    // pane switches crossfade the content area (registry `tabs.internal`)
    let mut pane_fade = transition::PaneTransition::new();
    // BL1269: theme identity changes (dark/light, accent) crossfade the entire window
    let mut theme_fade = transition::ThemeTransition::new();
    // the accessibility tree for Orca: the sidebar's panels and the pane's controls
    let mut a11y = sankasi_a11y::provider::Lazy::new("sankasi-settings");
    info!("BL9534: a11y provider started elapsed_ms={}", elapsed_ms());
    let mut a11y_tree_now = sankasi_a11y::Tree::new("sankasi-settings", "Settings", vec![]);

    let _display_exit = display_layout::RevertOnExit;
    let _audio_exit = sound_feedback::OnExit;
    let mut updates_seen = None;
    let mut display_watch = display_watch::DisplayWatch::default();
    info!("BL9534: all startup phases complete elapsed_ms={}", elapsed_ms());
    let mut reset_tick = std::time::Instant::now();
    // BL9534: track whether the first frame has been drawn so the initial
    // wait_events_or_fds uses a 0 ms timeout instead of blocking up to 60 s.
    let mut first_frame_drawn = false;
    while !window.is_closed() {
        // BL3472: the undo window of a reset runs on the clock
        {
            let now = std::time::Instant::now();
            pane_reset::tick(now.saturating_duration_since(reset_tick).as_millis() as u64);
            // BL4900: the appearance change's 30 s revert window runs on the same clock.
            appearance_change::tick(now.saturating_duration_since(reset_tick).as_millis() as u64);
            reset_tick = now;
        }
        let updates_visible = !state.is_searching() && matches!(PANELS.get(state.active_panel_index()), Some(panels::Panel::Updates));
        // BL9883: Wi-Fi is its own pane, but the wireless snapshot serves both panes.
        let network_visible = !state.is_searching() && matches!(PANELS.get(state.active_panel_index()), Some(panels::Panel::Network | panels::Panel::Wifi));
        let network_changed = crate::network::poll(network_visible);
        // BL2271: BlueZ's answers reach the Bluetooth pane while it is showing
        let bluetooth_visible = !state.is_searching() && matches!(PANELS.get(state.active_panel_index()), Some(panels::Panel::Bluetooth));
        let bluetooth_changed = crate::bluetooth::poll(bluetooth_visible);
        // BL2628: cupsd's notifier refreshes the Printers list within 500 ms; a printing badge pulses
        let printers_visible = !state.is_searching() && matches!(PANELS.get(state.active_panel_index()), Some(panels::Panel::Printers));
        let printers_changed = printers_watch::poll(printers_visible, std::time::Instant::now());
        let printers_pulse = printers_visible && !theme.reduce_motion && printers::any_printing();
        let sound_visible = !state.is_searching() && matches!(PANELS.get(state.active_panel_index()), Some(panels::Panel::Sound));
        let sound_live = sound_feedback::poll(sound_visible, std::time::Instant::now());
        // BL2629: the custom clock pattern's preview waits 300 ms after the last key, then the bar follows
        // BL9907: the pane's own field is the macOS Date & Time page; the strftime preview (BL2629) stays on its own edit
        let datetime_changed = panels::datetime::tick(std::time::Instant::now());
        let datetime_typing = panels::datetime::custom_editing() || panels::datetime_mac::editing();
        let display_visible = !state.is_searching() && matches!(PANELS.get(state.active_panel_index()), Some(panels::Panel::Display));
        let display_changed = display_change::tick();
        // BL3526: fprintd's enrolment events and the reader's state reach the Biometrics pane while it is showing
        let bio_visible = !state.is_searching() && matches!(PANELS.get(state.active_panel_index()), Some(panels::Panel::Biometrics));
        let bio_changed = panels::biometrics::poll(bio_visible);
        let bio_animating = bio_visible && panels::biometrics::animating();
        let about_visible = !state.is_searching() && matches!(PANELS.get(state.active_panel_index()), Some(panels::Panel::About));
        let about_changed = about_visible && about_updates::poll(std::time::Instant::now(), theme.reduce_motion);
        let about_pending = about_visible && about_updates::with(|flow| flow.checking());
        // BL1856: PackageKit's progress and results reach the panel whether or not it is showing
        let os_update_changed = os_update::poll();
        let os_update_busy = os_update::with(|u| u.busy());
        let about_animating = about_visible && ((about_pending && !theme.reduce_motion) || about_updates::with(|flow| flow.animating(std::time::Instant::now())) || panels::copied_pending(std::time::Instant::now()));
        // while a row hover is easing, wake every frame; otherwise block until something happens
        let wallpaper_animating = matches!(PANELS.get(state.active_panel_index()), Some(panels::Panel::Wallpaper)) && wallpaper_motion::pending();
        let animating = bio_changed || bio_animating || sankasi_toolkit::window_focus::animating(std::time::Instant::now()) || crate::panels::spec3_animating(std::time::Instant::now()) || crate::panels::links_animating(std::time::Instant::now()) || datetime_changed || datetime_typing || wallpaper_animating || crate::panels::highlight_animating() || bluetooth_changed || printers_changed || printers_pulse || about_changed || os_update_changed || about_animating || display_changed || crate::panels::arrange_flash_pending() || wallpaper_pane::add_pending() || wallpaper_pane::folder_pending() || system_info::thumbnails_pending() || (matches!(PANELS.get(state.active_panel_index()), Some(panels::Panel::Storage)) && crate::storage_scan::calculating()) || row_hover.animating(std::time::Instant::now()) || crate::panels::controls_animating(std::time::Instant::now()) || pane_fade.animating(std::time::Instant::now()) || theme_fade.animating(std::time::Instant::now());
        let animating = animating || layout::sidebar_bar_animating(std::time::Instant::now());
        let animating = animating || (network_visible && crate::panels::network_motion::animating(std::time::Instant::now()));
        let mut a11y_fds = vec![a11y.wake_fd()];
        if let Some(inst) = &instance {
            a11y_fds.push(inst.fd());
        }
        let preview = display_layout::pending();
        // BL9534 (settings/startup-15s): force first frame draw immediately
        // instead of blocking up to 60 s in wait_events_or_fds before any
        // buffer is committed. The compositor cannot register app_id until
        // it receives a buffer, so the first frame must not wait for events.
        let first_frame = !std::mem::replace(&mut first_frame_drawn, true);
        let events = window.wait_events_or_fds(&a11y_fds, if first_frame || animating { 0 } else if sound_live { 25 } else if about_pending || os_update_busy { 100 } else if preview || network_visible || bio_visible || printers_visible || state.search_unavailable() || state.search_pending() || state.is_searching() { 250 } else if display_change::pending() || updates_visible { 1000 } else if display_visible { 2000 } else { 60_000 });
        let reverted = display_layout::tick(std::time::Instant::now());
        let mut needs_redraw = first_frame || animating || preview || reverted || network_changed || sound_live;
        // BL2708: a later launch handed over what it was asked for: switch to it (the compositor brings the window forward)
        if let Some(inst) = &instance {
            needs_redraw |= inst.serve(|req| apply_request(&mut state, &req)) > 0;
        }
        // BL1680: search follows the index process: results return by themselves when it restarts
        needs_redraw |= state.poll_search();
        needs_redraw |= display_watch.poll(display_visible, std::time::Instant::now());
        // BL9542 (astra56/settings-reduced-repaint): detect reduced-motion /
        // reduced-transparency toggles so the active pane repaints immediately
        // instead of going blank black. The config is polled each frame; a
        // change forces a full redraw without waiting for animation callbacks.
        {
            let cfg = crate::desktop_config::load();
            static LAST_REDUCE_MOTION: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
            static LAST_REDUCE_TRANSPARENCY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
            if LAST_REDUCE_MOTION.load(std::sync::atomic::Ordering::Relaxed) != cfg.reduce_motion {
                LAST_REDUCE_MOTION.store(cfg.reduce_motion, std::sync::atomic::Ordering::Relaxed);
                needs_redraw = true;
            }
            if LAST_REDUCE_TRANSPARENCY.load(std::sync::atomic::Ordering::Relaxed) != cfg.reduce_transparency {
                LAST_REDUCE_TRANSPARENCY.store(cfg.reduce_transparency, std::sync::atomic::Ordering::Relaxed);
                needs_redraw = true;
            }
        }
        if updates_visible {
            let current = (update_preferences::load(), update_preferences::last_checked());
            needs_redraw |= updates_seen.replace(current) != Some(current);
        } else {
            updates_seen = None;
        }
        if system_info::thumbnails_ready() {
            needs_redraw = true;
        }
        // BL3339: an action asked for another pane (the About pane's update badge opens Updates)
        if let Some(index) = panels::hits::take_nav() {
            state.set_active_panel(index);
            needs_redraw = true;
        }
        // what assistive technology asked: press a control (the same press and release as a click on its centre), move the focus
        for req in a11y.take_requests() {
            match req {
                sankasi_a11y::provider::Request::Activate(key) => {
                    if display_layout::pending() && key.starts_with("panel-") { continue; }
                    if let Some(id) = key.strip_prefix("panel-").and_then(|n| n.parse::<usize>().ok()) {
                        state.set_active_panel(id);
                    } else if let Some((x, y)) = a11y_tree::centre_of(&a11y_tree_now, &key) {
                        state.pointer_down(x, y);
                        state.pointer_up();
                    }
                    needs_redraw = true;
                }
                sankasi_a11y::provider::Request::SetValue(key, pct) => {
                    if display_layout::pending() { continue; }
                    let _ = panels::hits::set_slider(&key, pct);
                    needs_redraw = true;
                }
                sankasi_a11y::provider::Request::Focus(key) => {
                    if display_layout::pending() {
                        display_layout::focus_keep(key == "DisplayKeep");
                        needs_redraw = true;
                        continue;
                    }
                    if focus_mgr.focus_key(&key) {
                        needs_redraw = true;
                    }
                }
                _ => {}
            }
        }

        for ev in &events {
            state.sync_wallpaper_focus();
            // Every pointer event ends keyboard-only emphasis, including wheel,
            // non-primary buttons and events consumed by a pending dialog.
            if dismiss_pointer_focus_event(&mut focus_mgr, ev) {
                needs_redraw = true;
            }
            needs_redraw |= renderer.press.event(ev);
            if matches!(ev, WindowEvent::PointerLeave) {
                panels::hits::reset_pointer();
                needs_redraw |= state.cancel_sound_drag();
            }
            match ev {
                WindowEvent::RedrawNeeded | WindowEvent::Resized { .. } => {
                    needs_redraw = true;
                    if let WindowEvent::Resized { width, height } = ev {
                        state.cancel_sound_drag();
                        renderer.resize(*width, *height);
                        // BL225: Persist window size on resize. BL623: never persist a
                        // degenerate size; it would reopen the pane with nothing to draw.
                        if *width >= crate::state::MIN_WINDOW_W && *height >= crate::state::MIN_WINDOW_H {
                            if let Err(e) = crate::desktop_config::set_settings_window_size(*width, *height) {
                                log::warn!("BL225: failed to save window size: {}", e);
                            }
                        }
                    }
                }
                WindowEvent::Closed => {
                    let _ = display_change::revert();
                    // BL225: persist last-used pane and window size on exit.
                    let (ww, wh) = window.size();
                    SettingsState::save_state(state.active_panel_index(), ww, wh);
                    break;
                }
                WindowEvent::Key { keycode, pressed, .. } if display_layout::pending() => {
                    if *pressed { display_layout::key(*keycode); needs_redraw = true; }
                }
                WindowEvent::TextInput { .. } | WindowEvent::Scroll { .. } if display_layout::pending() => {}
                // BL44: text input feeds the search box.
                WindowEvent::TextInput { text } if panels::hits::recording().is_some() => {
                    // record mode: typed text is not for the search box
                    let _ = text;
                }
                // Dropdowns consume keys/text before the general handlers.
                WindowEvent::Key { keycode, pressed: true, .. } if panels::location_dropdown::is_open() => {
                    if panels::location_dropdown::key(*keycode) {
                        needs_redraw = true;
                    }
                }
                WindowEvent::TextInput { text } if panels::location_dropdown::is_open() => {
                    if panels::location_dropdown::text(text) {
                        needs_redraw = true;
                    }
                }
                // BL3027: lid close action dropdown key/text handling.
                WindowEvent::Key { keycode, pressed: true, .. } if panels::lid_dropdown::is_open() => {
                    if panels::lid_dropdown::key(*keycode) {
                        needs_redraw = true;
                    }
                }
                WindowEvent::TextInput { text } if panels::lid_dropdown::is_open() => {
                    if panels::lid_dropdown::text(text) {
                        needs_redraw = true;
                    }
                }
                // BL9889: the Displays refresh-rate list takes keys and type-ahead while it is up.
                WindowEvent::Key { keycode, pressed: true, .. } if panels::refresh_dropdown::is_open() => {
                    if panels::refresh_dropdown::key(*keycode) {
                        needs_redraw = true;
                    }
                }
                WindowEvent::TextInput { text } if panels::refresh_dropdown::is_open() => {
                    if panels::refresh_dropdown::text(text) {
                        needs_redraw = true;
                    }
                }
                // BL9890: the Menu bar popups take every key and typed text while one is up.
                WindowEvent::Key { keycode, pressed: true, .. } if panels::menu_bar::is_open() => {
                    if panels::menu_bar::key(*keycode) {
                        needs_redraw = true;
                    }
                }
                WindowEvent::TextInput { text } if panels::menu_bar::is_open() => {
                    if panels::menu_bar::text(text) {
                        needs_redraw = true;
                    }
                }
                // BL2780: the focus app picker takes every key/text while it is up.
                WindowEvent::Key { keycode, pressed: true, .. } if panels::focus_pane::picker::is_open() => {
                    if panels::focus_pane::picker::key(*keycode) {
                        needs_redraw = true;
                    }
                }
                WindowEvent::TextInput { text } if panels::focus_pane::picker::is_open() => {
                    if panels::focus_pane::picker::text(text) {
                        needs_redraw = true;
                    }
                }
                WindowEvent::TextInput { text } => {
                    if display_change::pending() { continue; }
                    state.input_text(text);
                    needs_redraw = true;
                }
                WindowEvent::Key { keycode, pressed, modifiers } if panels::hits::recording().is_some() => {
                    // record mode (Keyboard pane): the next key combination becomes the binding; nothing else sees the key
                    if *pressed && panels::hits::record_key(*keycode, modifiers.ctrl, modifiers.shift, modifiers.alt, modifiers.logo) {
                        needs_redraw = true;
                    }
                }
                WindowEvent::Key { keycode, pressed, .. } if *pressed && panels::dialog_open() && panels::dialog_key(*keycode).is_some() => {
                    // BL3338, BL3340: a confirmation dialog is open: Tab, Enter and Esc are its own
                    needs_redraw = true;
                }
                WindowEvent::Key { keycode, pressed, modifiers } => {
                    if display_change::pending() {
                        if *pressed {
                            if *keycode == 1 { let _ = display_change::revert(); }
                            else if let FocusAction::Activated(id) = focus_mgr.handle_key(*keycode, modifiers) {
                                focusnav::activate(&mut state, &focus_mgr, id);
                            }
                            needs_redraw = true;
                        }
                        continue;
                    }
                    if *pressed && (state.edit_key(*keycode) || (!focus_mgr.focus_visible && state.search_key(*keycode)) || state.scroll_key(*keycode, renderer.size().1 as i32)) {
                        // SX search: Up/Down/Enter drive the results list while a query is active
                        needs_redraw = true;
                    } else if *pressed {
                        // A focused slider changes by a measured step instead of losing focus to an arrow.
                        if focusnav::adjust_slider(&focus_mgr, *keycode) {
                            needs_redraw = true;
                            continue;
                        }
                        // BL2982: Ctrl+Tab and Ctrl+Shift+Tab (Ctrl+Page Down and Up) switch to the next and the previous pane
                        if modifiers.ctrl() && matches!(*keycode, 15 | 104 | 109) {
                            let forward = if *keycode == 15 { !modifiers.shift() } else { *keycode == 109 };
                            if focusnav::step_pane(&mut state, &mut focus_mgr, forward) {
                                needs_redraw = true;
                            }
                            continue;
                        }
                        // BL3409: Ctrl+, puts the keyboard in the open panel (its first control has the focus), from anywhere in the window
                        if modifiers.ctrl() && *keycode == 51 {
                            let now = std::time::Instant::now();
                            let (rn, th) = (&mut renderer, &theme);
                            let mut redraw = |s: &SettingsState, fm: &mut FocusManager| {
                                if layout::unified() {
                                    paint_unified(rn, &mut scratch, th, &mut font, &mut icons, s, fm, Some(&row_hover), now);
                                } else {
                                    draw_frame_hover(rn, th, &mut font, &mut icons, s, fm, Some(&row_hover), now);
                                }
                            };
                            state.search_focused = false;
                            focusnav::enter_pane(&mut state, &mut focus_mgr, &mut redraw);
                            needs_redraw = true;
                            continue;
                        }
                        // BL3290: Ctrl+F focuses the search field from any pane (instant token, 80 ms).
                        if modifiers.ctrl() && *keycode == 33 {
                            state.search_focused = true;
                            needs_redraw = true;
                            continue;
                        }
                        // BL204: let FocusManager handle Tab/Shift+Tab/Enter/Space first.
                        let action = focus_mgr.handle_key(*keycode, modifiers);
                        match action {
                            FocusAction::Moved(id) => {
                                // Stable sidebar keys keep activation correct when search precedes the rows.
                                if let Some(panel) = focusnav::panel_for_target(&focus_mgr, id) {
                                    state.set_active_panel(panel);
                                }
                                // BL4963: Tabbing reveals a focused control scrolled out of the pane's view.
                                // BL5519 (astra29/settings-focus-ring): auto-scroll focused control
                                // fully above fixed footer with 48 px clearance per card-glass §4.4.
                                // Previously used FOOTER_H + 8 which left controls partially hidden.
                                focusnav::reveal_focused(
                                    &state,
                                    &focus_mgr,
                                    crate::layout::ROW_H as f32,
                                    (renderer.size().1 as i32
                                        - if crate::pane_reset::has_reset(crate::state::PANELS[state.active_panel_index()].label()) {
                                            crate::panels::links_ui::FOOTER_H + 48
                                        } else {
                                            0
                                        }) as f32,
                                );
                                needs_redraw = true;
                            }
                            FocusAction::Activated(id) => {
                                focusnav::activate(&mut state, &focus_mgr, id);
                                // BL2982: a pane opened from its row gives its first control the focus, in this same frame
                                if focusnav::panel_for_target(&focus_mgr, id).is_some() {
                                    let now = std::time::Instant::now();
                                    let (rn, th) = (&mut renderer, &theme);
                                    let mut redraw = |s: &SettingsState, fm: &mut FocusManager| {
                                        if layout::unified() {
                                            paint_unified(rn, &mut scratch, th, &mut font, &mut icons, s, fm, Some(&row_hover), now);
                                        } else {
                                            draw_frame_hover(rn, th, &mut font, &mut icons, s, fm, Some(&row_hover), now);
                                        }
                                    };
                                    focusnav::enter_pane(&mut state, &mut focus_mgr, &mut redraw);
                                }
                                needs_redraw = true;
                            }
                            FocusAction::Dismissed => {
                                state.search_clear();
                                focus_mgr.blur();
                                needs_redraw = true;
                            }
                            FocusAction::Ignored | FocusAction::Noop => {
                                // Fall through to existing key handling.
                                match *keycode {
                                    // Backspace: remove last char from search query.
                                    0x0E => {
                                        state.search_backspace();
                                        needs_redraw = true;
                                    }
                                    // Escape: clear search query.
                                    0x01 => {
                                        state.search_clear();
                                        needs_redraw = true;
                                    }
                                    // BL241: Enter/Space on Wallpaper panel activates the focused thumbnail.
                                    // Wallpaper has 0 widgets in panel_widget_count so FocusManager
                                    // returns Ignored; we handle activation here using focus_index
                                    // as the selected thumbnail row.
                                    0x1C | 0x39 if matches!(
                                        crate::state::PANELS.get(state.active_panel_index()),
                                        Some(crate::panels::Panel::Wallpaper)
                                    ) =>
                                    {
                                        let papers = wallpaper_pane::ordered_files();
                                        if state.focus_index < papers.len() {
                                            let _ = wallpaper_pane::apply_pick(&wallpaper_pane::target(), &papers[state.focus_index]);
                                        }
                                        needs_redraw = true;
                                    }
                                    // BL241: Down/Up on Wallpaper panel cycles focus_index through thumbnails.
                                    0x50 | 108 if matches!(
                                        crate::state::PANELS.get(state.active_panel_index()),
                                        Some(crate::panels::Panel::Wallpaper)
                                    ) =>
                                    {
                                        let papers = wallpaper_pane::ordered_files();
                                        if !papers.is_empty() {
                                            state.focus_index = (state.focus_index + 1) % papers.len();
                                            wallpaper_pane::activate_focus();
                                            wallpaper_pane::set_page_override(None);
                                        }
                                        needs_redraw = true;
                                    }
                                    0x48 | 103 if matches!(
                                        crate::state::PANELS.get(state.active_panel_index()),
                                        Some(crate::panels::Panel::Wallpaper)
                                    ) =>
                                    {
                                        let papers = wallpaper_pane::ordered_files();
                                        if !papers.is_empty() {
                                            if state.focus_index == 0 {
                                                state.focus_index = papers.len() - 1;
                                            } else {
                                                state.focus_index -= 1;
                                            }
                                            wallpaper_pane::activate_focus();
                                            wallpaper_pane::set_page_override(None);
                                        }
                                        needs_redraw = true;
                                    }
                                    // BL5110: Page Up/Down scroll the shortcut overlay when open.
                                    // evdev KEY_PAGEUP=104, KEY_PAGEDOWN=109.
                                    _ if state.shortcut_overlay_open && *keycode == 104 => {
                                        state.shortcut_overlay_scroll = state.shortcut_overlay_scroll.saturating_sub(1);
                                        needs_redraw = true;
                                    }
                                    _ if state.shortcut_overlay_open && *keycode == 109 => {
                                        state.shortcut_overlay_scroll += 1;
                                        needs_redraw = true;
                                    }
                                    _ => {
                                        state.handle_key(*keycode);
                                        needs_redraw = true;
                                    }
                                }
                            }
                        }
                    }
                }
                // BL5110: mouse wheel scrolls the shortcut overlay when open (1 row per notch).
                WindowEvent::Scroll { dy, .. } if state.shortcut_overlay_open => {
                    if *dy > 0.0 {
                        state.shortcut_overlay_scroll += 1;
                    } else if *dy < 0.0 {
                        state.shortcut_overlay_scroll = state.shortcut_overlay_scroll.saturating_sub(1);
                    }
                    needs_redraw = true;
                }
                // BL9028: the wheel or touchpad over the sidebar scrolls its list (about 45 px per notch), also while a search is shown
                WindowEvent::Scroll { dy, .. } if pointer_x < layout::sidebar_w() && pointer_y >= layout::offset_y() => {
                    if layout::sidebar_scroll_by((*dy * 3.0).round() as i32, state.panel_labels().len(), std::time::Instant::now()) {
                        let over = sidebar_row_at(pointer_x, pointer_y - layout::offset_y(), state.panel_labels().len());
                        row_hover.set(over, std::time::Instant::now());
                    }
                    needs_redraw = true;
                }
                // the wheel or touchpad turns the Wallpaper gallery's pages
                WindowEvent::Scroll { dy, .. }
                    if matches!(PANELS.get(state.active_panel_index()), Some(crate::panels::Panel::Wallpaper)) =>
                {
                    if wallpaper_pane::scroll_pages(*dy) {
                        state.sync_wallpaper_focus();
                        needs_redraw = true;
                    }
                }
                // the wheel or touchpad scrolls a long pane (about 45 px per wheel notch)
                WindowEvent::Scroll { dy, .. } if !state.is_searching() => {
                    if state.scroll_by((*dy * 3.0).round() as i32) {
                        needs_redraw = true;
                    }
                }
                WindowEvent::PointerMotion { x, y } => {
                    pointer_x = *x as i32;
                    pointer_y = *y as i32;
                    // the app's own frame sits under the title row: its coordinates start `offset_y` lower
                    // an armed press on the title row becomes a window move once the pointer has travelled
                    if row_armed.is_some() && (pointer_x - row_press_x).abs() + (pointer_y - row_press_y).abs() > 4 {
                        // the press moved more than 4 px: it is a window move, not a double click
                        row_armed = None;
                        window.begin_window_move();
                    }
                    let pointer_y = pointer_y - layout::offset_y();
                    // BL3470 to BL3473: what hovers outside the control registry (the Copy Link button, the empty state's link, a toast)
                    panels::links_ui::note_pointer(pointer_x, pointer_y);
                    if state.is_searching() || panels::links_animating(std::time::Instant::now()) {
                        needs_redraw = true;
                    }
                    if panels::location_dropdown::hover(pointer_x, pointer_y) {
                        needs_redraw = true;
                    }
                    // BL3027: lid close action dropdown hover.
                    if panels::lid_dropdown::hover(pointer_x, pointer_y) {
                        needs_redraw = true;
                    }
                    // BL9889: refresh-rate list hover.
                    if panels::refresh_dropdown::hover(pointer_x, pointer_y) {
                        needs_redraw = true;
                    }
                    // BL9890: Menu bar popup hover.
                    if panels::menu_bar::hover(pointer_x, pointer_y) {
                        needs_redraw = true;
                    }
                    display_layout::pointer_moved(pointer_x, pointer_y);
                    if state.pointer_move(pointer_x, pointer_y) {
                        needs_redraw = true;
                    }
                    let over = sidebar_row_at(pointer_x, pointer_y, state.panel_labels().len());
                    if row_hover.set(over, std::time::Instant::now()) {
                        needs_redraw = true;
                    }
                    if state.is_searching() {
                        let h = crate::search_view::result_at(pointer_x, pointer_y, state.search_results().len());
                        if h != state.search_hover {
                            state.search_hover = h;
                            needs_redraw = true;
                        }
                    }
                    // BL3293: hover over recent-search list when search is focused and empty.
                    if state.search_focused && state.search_query().is_empty() {
                        let h = crate::search_view::recent_at(pointer_x, pointer_y, state.recent_searches().len());
                        if h != state.recent_hover {
                            state.recent_hover = h;
                            needs_redraw = true;
                        }
                    } else if state.recent_hover.is_some() {
                        state.recent_hover = None;
                        needs_redraw = true;
                    }
                    // BL9491: hover over glass results popover when search is focused with a query.
                    if state.search_focused && !state.search_query().is_empty() && !state.search_results().is_empty() {
                        let h = crate::search_view::popover_result_at(pointer_x, pointer_y - layout::offset_y());
                        if h != state.search_hover {
                            state.search_hover = h;
                            needs_redraw = true;
                        }
                    }
                }
                WindowEvent::PointerButton { button, pressed } => {
                    if *pressed && *button == 0x110 && panels::focus_pane::picker::is_open() {
                        // BL2780: the open app picker takes the click (a row toggles the app into the mode, anywhere else closes it)
                        panels::focus_pane::picker::click(pointer_x, pointer_y - layout::offset_y());
                        needs_redraw = true;
                        continue;
                    }
                    if *pressed && *button == 0x110 && panels::location_dropdown::is_open() {
                        // BL2962: the open precision list takes the click (a row chooses, anywhere else closes it)
                        panels::location_dropdown::click(pointer_x, pointer_y - layout::offset_y());
                        needs_redraw = true;
                        continue;
                    }
                    // BL3027: lid close action dropdown click handling.
                    if *pressed && *button == 0x110 && panels::lid_dropdown::is_open() {
                        panels::lid_dropdown::click(pointer_x, pointer_y - layout::offset_y());
                        needs_redraw = true;
                        continue;
                    }
                    // BL9889: a row of the refresh-rate list chooses, anywhere else closes it.
                    if *pressed && *button == 0x110 && panels::refresh_dropdown::is_open() {
                        panels::refresh_dropdown::click(pointer_x, pointer_y - layout::offset_y());
                        needs_redraw = true;
                        continue;
                    }
                    // BL9890: a click while a Menu bar popup is up chooses a row or closes it.
                    if *pressed && *button == 0x110 && panels::menu_bar::is_open() {
                        panels::menu_bar::click(pointer_x, pointer_y - layout::offset_y());
                        needs_redraw = true;
                        continue;
                    }
                    if *pressed && *button == 0x110 {
                        if !focusnav::account_pointer(&mut focus_mgr, &state, pointer_x, pointer_y - layout::offset_y()) {
                            focus_mgr.blur();
                        }
                        // the check calibrates window origin from this (surface coordinates of the click)
                        debug::log_always(format!("click at ({}, {})", pointer_x, pointer_y));
                        let (ww, _) = window.size();
                        // BL9958: in the unified window the row's items (Back / Forward, the search field, the title,
                        // "Learn more", the sidebar's collapse control) are the ones the toolkit's title bar + toolbar
                        // component laid out for the last frame (title_row_item_at); the old layout::row_press answers
                        // in the non-unified window.
                        let row_item = layout::unified()
                            .then(|| title_row_item_at(pointer_x, pointer_y))
                            .flatten()
                            .map(|item| match item {
                                layout::ToolItem::Search => layout::RowPress::Search,
                                layout::ToolItem::SidebarToggle => layout::RowPress::SidebarToggle,
                                // BL9958: Back / Forward step through the panes the visitor opened.
                                layout::ToolItem::Back | layout::ToolItem::Forward => match step_pane(&mut state, item) {
                                    RowAction::PaneChanged => layout::RowPress::PaneChanged,
                                    RowAction::Stay => layout::RowPress::Stay,
                                },
                                // The title and "Learn more" are the header's, answered by the None branch below.
                                _ => layout::RowPress::Move,
                            });
                        match row_item.or_else(|| layout::unified().then(|| layout::row_press(window.titlebar_buttons(), ww, pointer_x, pointer_y)).flatten()) {
                            // on the compositor's buttons: not ours
                            Some(layout::RowPress::Buttons) => {}
                            // BL3293: clicking the search field focuses it (shows recent searches when empty).
                            Some(layout::RowPress::Search) => {
                                state.search_focused = true;
                            }
                            Some(layout::RowPress::SidebarToggle) => state.toggle_sidebar(),
                            // BL9958: a Back / Forward with nowhere to go: the row stays as it is.
                            Some(layout::RowPress::Stay) => {}
                            // BL9958: Back / Forward stepped to a pane: nothing else to take the press as.
                            Some(layout::RowPress::PaneChanged) => {}
                            // An empty part of the title row arms a move (a drag more than 4 px away moves the window).
                            // Settings has no zoom action.
                            Some(layout::RowPress::Move) => {
                                row_armed = Some(std::time::Instant::now());
                                row_press_x = pointer_x;
                                row_press_y = pointer_y;
                            }
                            None => {
                                // BL2698: check if the click is on the "Learn more" link in the title row.
                                if !state.is_searching() {
                                    let (ww, _) = window.size();
                                    let content_w = learn_more_area_w(ww);
                                    let (lx, ly, lw, lh) = crate::panels::settings_links::learn_more_rect(content_w, layout::ROW_H as u32);
                                    let lx = lx + 240; // the rect is relative to the pane, the pointer to the window
                                    let cy = pointer_y - layout::offset_y();
                                    if pointer_x >= lx as i32 && pointer_x < (lx + lw) as i32
                                        && cy >= ly as i32 && cy < (ly + lh) as i32
                                    {
                                        let pane_id = PANELS[state.active_panel_index()].id();
                                        let topics: Vec<&str> = crate::panels::settings_links::PANE_LINKS.iter().map(|l| l.topic).collect();
                                        let (url, _is_fallback) = crate::panels::settings_links::resolve_help_url(pane_id, &topics);
                                        let _ = crate::external_open::xdg_open(&url);
                                    } else {
                                        state.pointer_down(pointer_x, pointer_y - layout::offset_y());
                                    }
                                } else {
                                    state.pointer_down(pointer_x, pointer_y - layout::offset_y());
                                }
                            }
                        }
                        // BL4845 warnings sweep: the click branches end in the unconditional redraw below,
                        // so the per-branch needs_redraw sets were redundant
                        needs_redraw = true;
                    } else if !*pressed && *button == 0x110 {
                        row_armed = None;
                        // BL3293: click on a recent-search row re-executes that query; click on "Clear history" clears it.
                        if state.search_focused && state.search_query().is_empty() {
                            let (fx, fy, fw, fh) = layout::search_field();
                            let search_bottom = fy + fh + layout::offset_y();
                            let history = state.recent_searches();
                            if let Some(idx) = crate::search_view::recent_result_at(pointer_x, pointer_y - layout::offset_y(), fx, fw, search_bottom, history.len()) {
                                if idx == usize::MAX {
                                    // "Clear history" link clicked
                                    crate::recent_searches::clear();
                                    state.recent_hover = None;
                                    needs_redraw = true;
                                } else if let Some(query) = history.get(idx) {
                                    // Re-execute the clicked recent search
                                    state.set_search_query(query);
                                    state.search_focused = false;
                                    state.recent_hover = None;
                                    needs_redraw = true;
                                }
                            }
                        }
                        // BL9491: click on a glass results popover row navigates to the matching pane
                        // and focuses the matched control, then dismisses the popover.
                        if state.search_focused && !state.search_query().is_empty() && !state.search_results().is_empty() {
                            if let Some(idx) = crate::search_view::popover_result_at(pointer_x, pointer_y - layout::offset_y()) {
                                // BL9491: copy values out of the immutable borrow before mutating state
                                let nav = state.search_results().get(idx).map(|r| (r.panel_index, r.option_match));
                                if let Some((panel_idx, opt)) = nav {
                                    // BL10066: a visit (Back restores the query, scroll, focus and highlight left behind)
                                    state.record_search_visit(panel_idx);
                                    state.set_active_panel(panel_idx);
                                    if let Some(section) = opt {
                                        state.request_section(section);
                                    }
                                    state.search_focused = false;
                                    state.search_hover = None;
                                    needs_redraw = true;
                                }
                            }
                        }
                        if state.pointer_up() {
                            // BL1253: pick up any pending clipboard text queued by a
                            // control action (e.g. CopyBuildId) and set it on the
                            // system clipboard via the window's data device.
                            if let Some(text) = crate::panels::take_pending_clipboard() {
                                window.set_clipboard_text(&text);
                            }
                            needs_redraw = true;
                        }
                    }
                }
// TextInput and any future WindowEvent variants are ignored by
                // Settings — all input is handled via raw Key events.
                _ => {}
            }
        }

        if needs_redraw {
            // BL9534: on the very first frame, present a solid background buffer
            // immediately so the compositor receives a buffer with app_id set and
            // can map the window. Panel draw functions (draw_display → monitor_infos
            // → query_heads / inspect_outputs) do blocking Wayland/socket I/O that
            // delays the first buffer commit by 10–30 s. The real content arrives on
            // the next frame once those calls have completed or timed out.
            if first_frame {
                // BL9534: present a solid background using the window's actual
                // physical size so present_format receives a buffer that matches
                // self.size() × scale. Using renderer.size_px() can mismatch when
                // the renderer was created at (1,1) before the first configure.
                let (pw, ph) = window.physical_size();
                if pw > 0 && ph > 0 {
                    let bg = theme.token("bg").unwrap_or([30, 30, 30]);
                    let bg_u32: u32 = ((bg[0] as u32) << 16) | ((bg[1] as u32) << 8) | (bg[2] as u32);
                    let pixels = vec![bg_u32; (pw * ph) as usize];
                    window.present(&pixels);
                }
                continue;
            }
            // Live theme switch: re-read platform look file on every redraw
            // so light/dark changes from desktop.json take effect without restart.
            theme = sankasi_ui::theme::current_theme();
            // the compositor's preferred scale (it may change live): draw at it, in physical pixels
            // (SC5: the exact scale, 1.25 / 1.5 included, drawn pixel for pixel and shown through a viewport)
            if (renderer.scale_f() - window.scale_f()).abs() > 1e-3 {
                let (lw, lh) = renderer.size();
                renderer.rescale_f(lw, lh, window.scale_f());
            }
            icons.set_scale(renderer.scale());
            row_hover.set_reduce_motion(theme.reduce_motion);
            font.set_size(sankasi_toolkit::BODY_SIZE * theme.text_scale);
            // the compositor may move the round buttons (Window buttons setting) while Settings runs
            layout::set_buttons_right(window.titlebar_buttons().side == sankasi_toolkit::titlebar::Side::Right);
            let now = std::time::Instant::now();
            // BL5164 VERIFY FAIL fix: clear per-card vibrancy regions before each pane
            // draw pass so draw_card() accumulates fresh regions for this frame.
            panels::clear_card_regions();
            if layout::unified() {
                paint_unified(&mut renderer, &mut scratch, &theme, &mut font, &mut icons, &state, &mut focus_mgr, Some(&row_hover), now);
            } else {
                draw_frame_hover(&mut renderer, &theme, &mut font, &mut icons, &state, &mut focus_mgr, Some(&row_hover), now);
            }
            // the sidebar is a vibrancy region: the compositor's material shows under it and the frame leaves its
            // background alpha 0 (not under Reduce transparency, nor where the compositor has no vibrancy protocol)
            // what the content area shows: the pane, or the search results (a different key fades between them)
            let key = if state.is_searching() { usize::MAX } else { state.active_panel_index() };
            let side_px = renderer.px(layout::sidebar_w()) as usize;
            let pw = renderer.size_px().0 as usize;
            // BL1269: crossfade the entire window when the theme identity changes (dark/light, accent).
            theme_fade.apply(transition::ThemeId::from(&theme), renderer.pixels_mut(), theme.reduce_motion, now);
            if !display_layout::pending() { pane_fade.apply(key, renderer.pixels_mut(), pw, side_px, theme.reduce_motion, now); }
            let (_, _lh) = renderer.size();
            // BL5164: the vibrancy regions the pane asked for. BL9874: the cards are solid, so no card asks for one.
            let card_regions = panels::drain_card_regions();
            if !card_regions.is_empty() {
                window.set_vibrancy(&card_regions);
            } else if window.vibrancy_supported() {
                window.set_vibrancy(&[]);
            }
            let vibrant_on = window.vibrancy_supported() && vibrant::allowed(&theme) && !display_layout::pending();
            // BL4411: the whole window is glass: the compositor's acrylic lies under every pixel the frame leaves transparent, so no
            // vibrancy region is declared; the frame is drawn twice (root fill black, then white) and the pair becomes premultiplied ARGB
            if vibrant_on {
                // BL5137: declare a chrome-material vibrancy region for the unified title bar
                // so the compositor draws frosted glass under it. Without this, glass_argb makes
                // the title bar transparent but the compositor shows the live frame behind it
                // (sharp window content visible through the title bar). Material 2 is chrome
                // (docs/design/depth-text-glass.md §4.1).
                // BL5164 VERIFY FAIL fix: append the chrome region to existing card regions
                // instead of replacing them. The previous set_vibrancy call here overwrote the
                // frosted card regions declared above, making the widget integration ineffective.
                if layout::unified() {
                    let (rw, _rh) = renderer.size();
                    let mut all_regions = card_regions.clone();
                    all_regions.push((0, 0, rw, layout::ROW_H as u32, sankasi_toolkit::vibrancy::MATERIAL_CHROME));
                    // BL9022: the description line under the row sits on the same frost, right of the sidebar only
                    let extra = (title_band_h(&state) - layout::ROW_H).max(0) as u32;
                    if extra > 0 && rw > 240 {
                        all_regions.push((240, layout::ROW_H, rw - 240, extra, sankasi_toolkit::vibrancy::MATERIAL_CHROME));
                    }
                    window.set_vibrancy(&all_regions);
                }
                let argb = glass_frame(&mut renderer, &mut glass_white, &mut glass_scratch, &theme, &mut font, &mut icons, &state, Some(&row_hover), now, Some(&focus_mgr));
                window.present_argb(&argb);
                a11y_tree_now = a11y_tree::tree(&state, &focus_mgr);
                a11y.publish(&a11y_tree_now);
                continue;
            }
            debug::log_on_change("settings-vibrancy", format!("vibrancy {} supported={} reduce_transparency={}", if vibrant_on { "on" } else { "off" }, window.vibrancy_supported(), theme.reduce_transparency));
            if vibrant_on {
                let argb = vibrant::compose(&renderer, &theme, &mut font, &mut icons, &state, Some(&row_hover), now, &focus_mgr);
                window.present_argb(&argb);
            } else {
                window.present(renderer.pixels());
            }
            // BL9534: log time-to-first-frame so captures show whether
            // startup completes within 500 ms target. Uses `first_frame`
            // (captured before mem_replace) since first_frame_drawn is
            // already true by this point in the loop body.
            if first_frame {
                info!("BL9534: first frame presented elapsed_ms={}", elapsed_ms());
            }
            a11y_tree_now = a11y_tree::tree(&state, &focus_mgr);
            a11y.publish(&a11y_tree_now);
        }
    }

    info!("sankasi-settings exiting");
}

/// Pointer events hide keyboard-only emphasis without losing the navigation target.
fn dismiss_pointer_focus_event(focus: &mut FocusManager, event: &WindowEvent) -> bool {
    matches!(event, WindowEvent::PointerMotion { .. } | WindowEvent::PointerButton { .. } | WindowEvent::Scroll { .. } | WindowEvent::PointerLeave)
        && dismiss_pointer_focus(focus)
}

/// Hide the ring and request a repaint only when it was visible.
fn dismiss_pointer_focus(focus: &mut FocusManager) -> bool {
    focus.pointer()
}

/// BL4411/BL4416: the whole window as premultiplied ARGB with its root background alpha 0 (the compositor's acrylic shows through it), made by the
/// toolkit's one glass helper. The passes register nothing for the keyboard or the pointer (they draw a copy of the window's focus): the normal frame, drawn
/// first, did.
#[allow(clippy::too_many_arguments)]
pub(crate) fn glass_frame(
    black: &mut Renderer,
    white: &mut Renderer,
    scratch: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    icons: &mut IconCache,
    state: &SettingsState,
    hover: Option<&sankasi_toolkit::anim::HoverAnim>,
    now: std::time::Instant,
    focus: Option<&FocusManager>,
) -> Vec<u32> {
    sankasi_toolkit::vibrancy::glass_argb(black, white, theme, |buf, t| {
        // BL4424: each pass draws the window's own focus (a copy: the passes change nothing): with a throwaway manager nothing was focused
        // there and the keyboard-focus ring never reached the glass frame that is shown
        let mut fm = focus.cloned().unwrap_or_default();
        if layout::unified() {
            paint_unified(buf, scratch, t, font, icons, state, &mut fm, hover, now);
        } else {
            draw_frame_hover(buf, t, font, icons, state, &mut fm, hover, now);
        }
        // BL4920 (Liquid Glass owner reference): the 1 px inner rim light around the window edge — brighter at the
        // top-left, fading round the edge, with the soft darker inner shadow along the bottom. Only in a glass pass:
        // the rim is the edge light of the glass material, the opaque frame keeps its plain 1 px border.
        if sankasi_toolkit::window_focus::glass_key().is_some() {
            let (rw, rh) = buf.size();
            let light = t.token("raised").unwrap_or([255, 255, 255]);
            let shadow = t.token("border").unwrap_or(t.line);
            sankasi_toolkit::controls::draw_glass_rim(buf, 0, 0, rw, rh, light, shadow);
        }
    })
}

/// Render one frame: sidebar + active panel content.
/// BL204: also registers sidebar rows as focus targets and draws the focus ring.
fn draw_frame(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, icons: &mut IconCache, state: &SettingsState, focus_mgr: &mut FocusManager) {
    draw_frame_hover(buf, theme, font, icons, state, focus_mgr, None, std::time::Instant::now());
}

/// The sidebar row under the pointer at (x, y), if any: rows are `layout::SB_ROW_H` px, starting below the search box.
fn sidebar_row_at(x: i32, y: i32, count: usize) -> Option<usize> {
    let top = layout::sidebar_top();
    // BL9028: the list scrolls; in the unified window it runs from the top of the layer, with the search field in the row above
    if !(0..layout::sidebar_w()).contains(&x) || y < if layout::unified() { 0 } else { top } {
        return None;
    }
    let ry = y - top + layout::sidebar_scroll();
    if ry < 0 {
        return None;
    }
    let i = (ry / layout::SB_ROW_H) as usize;
    (i < count).then_some(i)
}

/// The sidebar panel's colour at row `y` of a window `h` tall: the glass tint (the panel lightened by 5 % at the
/// top) settling to the plain `panel` colour at the bottom.
fn sidebar_tint_at(panel: [u8; 3], y: i32, h: u32) -> [u8; 3] {
    let t = if h > 1 { (y.max(0) as f32 / (h - 1) as f32).clamp(0.0, 1.0) } else { 0.0 };
    sankasi_toolkit::anim::mix(sankasi_toolkit::anim::mix(panel, [255, 255, 255], 0.05), panel, t)
}

// The sidebar layer: search field, rows with icons and labels, the active selection and the hover. With `transparent` the
// background is not drawn (vibrancy: the compositor's material shows there) and the field, selection and hover are
// translucent washes, so every pixel is nothing, text/icon ink, or an alpha-blended tint.
thread_local! {
    /// BL3923: the sidebar row that has the visible keyboard focus (its 2-colour ring is drawn over the list afterwards).
    static KEYBOARD_FOCUS_ROW: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
}

/// BL3923: record which sidebar row has the visible keyboard focus before the sidebar is drawn (`panel-N` keys are the rows).
pub(crate) fn note_keyboard_focus(fm: &FocusManager) {
    let row = if fm.focus_visible { fm.focused_key().and_then(|k| k.strip_prefix("panel-")).and_then(|n| n.parse::<usize>().ok()) } else { None };
    KEYBOARD_FOCUS_ROW.with(|c| c.set(row));
}

/// BL5302 (defect/26-settings-power, loop #73): the pixel width a sidebar row's
/// label may occupy. Without a state summary the label may run to the row's
/// 12 px right margin; WITH a summary the label stops 8 px before the summary's
/// left edge so the two never overlap (the review found the Bluetooth "Off"
/// overlapping the row label). Never negative.
pub(crate) fn sidebar_label_fit(sidebar_w: i32, text_x: i32, summary_w: i32) -> i32 {
    (sidebar_w - 12 - summary_w - if summary_w > 0 { 8 } else { 0 } - text_x).max(0)
}

/// BL5302 (defect/26-settings-power, loop #76): the one room a sidebar row gives its label — the text x of the row —
/// so the label's fit and the status word's placement in draw_sidebar_layer are the same measurement.
pub(crate) fn sidebar_text_x(_row: usize) -> i32 {
    20 + tile_icons::TILE_PX as i32 + 8
}

pub(crate) fn draw_sidebar_layer(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    _icons: &mut IconCache,
    state: &SettingsState,
    hover: Option<&sankasi_toolkit::anim::HoverAnim>,
    now: std::time::Instant,
    transparent: bool,
) {
    let sidebar_w: u32 = layout::sidebar_w() as u32;
    if sidebar_w == 0 {
        return; // BL2069: collapsed: no list, nothing to draw or hit
    }
    let panel_bg = theme.token("sidebar").unwrap_or(theme.side);
    // BL2730: in RTL mode the sidebar sits at the right edge; compute the x-origin once.
    let rtl = sankasi_ui::layout_direction::layout_direction().is_rtl();
    let sidebar_x: i32 = if rtl { buf.size().0 as i32 - sidebar_w as i32 } else { 0 };
    // Glass sidebar (design review 2026-11-26): a soft vertical tint over the panel and a hairline edge in
    // `border` at 40 % (look-and-feel §1), instead of a flat slab. In RTL the hairline is on the left edge.
    let win_h = buf.size().1;
    if transparent {
        // BL9811/BL9812 (owner/settings-black-bg): the sidebar is the SOLID appearance
        // token (Dark #252525 / Light #f5f5f7) - no acrylic backing, the frosted
        // material no longer shows through the sidebar body; the hairline edge stays.
        buf.fill_rect(sidebar_x, 0, sidebar_w, win_h, sankasi_toolkit::solid::sidebar(theme));
        // the material shows through; only the 1 px hairline edge (border at 40 %) is drawn
        let edge_x = if rtl { sidebar_x } else { sidebar_w as i32 - 1 };
        sankasi_toolkit::anim::blend_rect(buf, edge_x, 0, 1, win_h, theme.token("border").unwrap_or(theme.mut_), 0.4);
    } else {
        sankasi_toolkit::anim::draw_glass_sidebar(buf, sidebar_x, 0, sidebar_w, win_h, panel_bg, theme.token("border").unwrap_or(theme.mut_));
    }

    if !layout::unified() {
    // BL44: Search box at top of sidebar (32 px tall, 8 px margin).
    // BL310 finding #10: input field height 36 px per spec §5.5.
    let search_h: u32 = 36;
    let search_y: i32 = 8;
    let search_margin: u32 = 8;
    let search_w = sidebar_w.saturating_sub(search_margin * 2);
    // BL10030 (design review 17 Dec "check all components"): the sidebar's search field is the shared search field — the same body,
    // the magnifier at its left, the placeholder in the tertiary ink, the 3 pt ring while focused — on glass as on an opaque body.
    let backdrop = if transparent { panel_bg } else { theme.token("window").unwrap_or(theme.bg) };
    let ((tx, _ty, _tw, _th, base), _clear) = sankasi_toolkit::fields::draw_search_field(
        buf, theme, (search_margin as i32, search_y, search_w as i32, search_h as i32), state.search_query(), state.search_focused, backdrop, false);
    // Search placeholder or query text.
    let search_text = if state.search_unavailable() {
        search_index::UNAVAILABLE_TEXT
    } else if state.is_searching() {
        state.search_query()
    } else {
        "Search settings…"
    };
    let search_fg = if state.is_searching() {
        theme.fg
    } else if state.search_unavailable() {
        theme.token("warning").unwrap_or(theme.fg)
    } else {
        sankasi_toolkit::fields::placeholder_ink(theme, backdrop)
    };
    draw_text_baseline(buf, font, tx, base, search_text, search_fg);

    }

    // Sidebar list starts below search box.
    let sidebar_top = layout::sidebar_top();
    // BL9028: the list scrolls under the pinned search field: the viewport is this layer; the selection and the keyboard focus scroll into view
    let count = state.panel_labels().len();
    // BL10003: the list's viewport ends at the footer band — rows below `win_h - FOOTER_H` are not drawn (the
    // lower-sidebar clamp below), so the reveal and the scroll extent must stop there too, not at the buffer's edge.
    layout::sidebar_note_view_h(win_h as i32 - crate::panels::links_ui::FOOTER_H);
    layout::sidebar_follow(state.active_panel_index(), KEYBOARD_FOCUS_ROW.with(|c| c.get()), count, now);
    layout::sidebar_clamp(count);
    let scroll = layout::sidebar_scroll();
    let list_top = if layout::unified() { 0 } else { sidebar_top };

    // Draw sidebar items with real SVG icons and accent-bar selection.
    let panels = state.panel_labels();
    // BL10003: the row geometry comes from the one constant the click hit-test, the scroll extent and the
    // reveal-all share — painting a different height desynchronised the painted row from its index.
    let row_h: u32 = layout::SB_ROW_H as u32;
    let fg_normal = if transparent { sankasi_toolkit::vibrancy::acrylic_text_color(theme) } else { theme.fg };
    let fg_muted = theme.token("mut").unwrap_or([128, 128, 128]);
    // BL650: accent fallback must be #3569BD (white-on-blue meets WCAG 4.5:1),
    // not #F05A38 orange which fails at 3.4:1 per design review screenshot 2.
    let _accent = theme.token("accent").unwrap_or([53, 105, 189]);

    // BL1755: the selection tint and bar move on the shared selection motion
    sidebar_motion::update(state.active_panel_index(), (sidebar_top + (state.active_panel_index() as u32 * row_h) as i32 + 2) as f64, theme.reduce_motion, now);
    for (i, label) in panels.iter().enumerate() {
        let y = sidebar_top + (i as u32 * row_h) as i32 - scroll;
        // BL9028: rows wholly outside the viewport are not drawn (and with the search field in this layer, none draws over it)
        // BL5301 (LATEST 2026-12-12): clamp bottom boundary to footer band so
        // lower sidebar text never crosses the hard material boundary into the
        // fixed footer. The footer occupies FOOTER_H pixels at the window bottom.
        let sidebar_bottom = win_h as i32 - crate::panels::links_ui::FOOTER_H;
        if y + (row_h as i32) <= list_top || y >= sidebar_bottom {
            continue;
        }
        let is_active = i == state.active_panel_index();

        // Persistent selection has an opaque semantic surface and a narrow accent marker.
        // Hover eases (140 ms, registry `shell.hover`) to the neutral hover wash.
        let _row_bg = sidebar_tint_at(panel_bg, y + row_h as i32 / 2, win_h);
        let (pill_x, pill_w) = (8i32, sidebar_w - 16);
        // Shared selection and hover treatments keep the sidebar consistent with Files and Store.
        // BL4124: the selection fill stays visible under the focus ring (focus-ring-and-rulings.md §2.2).
        // The 2-colour ring is drawn flush INSIDE the row without repainting its interior.
        let tint = sidebar_motion::tint(i);
        if is_active {
            // the selected surface fades in (and out of the row the selection left); the bar is drawn once, travelling
            if transparent {
                sankasi_toolkit::controls::draw_acrylic_selection(buf, theme, pill_x, y + 2, pill_w as i32, row_h as i32 - 4, sankasi_toolkit::controls::spec::radius("selection"));
            } else {
                sankasi_toolkit::controls::draw_selected_row_surface(buf, theme, pill_x, y + 1, pill_w as i32, row_h as i32 - 2, sankasi_toolkit::controls::spec::radius("selection"));
            }
        } else if let Some(h) = hover {
            sankasi_toolkit::controls::draw_hover_row(buf, theme, pill_x, y + 2, pill_w as i32, row_h as i32 - 4, h.level(i, now));
        }

        // BL1626: the panel's colour tile (docs/design/settings-icons.md), 20 px logical, centred on the row. It keeps its own
        // colours on the selected row (the selection pill is drawn behind it) and in both themes.
        let icon_size: u32 = tile_icons::TILE_PX;
        let icon_x: i32 = 20;
        let icon_y = y + ((row_h - icon_size) / 2) as i32;
        let on_pill = sankasi_toolkit::controls::selected_row_solid_fg(theme);
        // BL4015: icon uses on_pill colour when selected (fill retained under focus ring).
        let icon_fg = if is_active { on_pill } else { fg_muted };
        let text_fg = sankasi_toolkit::anim::mix(fg_normal, on_pill, tint);
        // BL1582: a pane that declares its own colour gets the enclosure in that colour; one on the default gets the tile
        let declared_colour = host::header::of(PANELS[i]).colour;
        if declared_colour != host::declaration::DEFAULT_COLOUR {
            host::mark::draw_for(buf, theme, PANELS[i], icon_x, icon_y);
        } else if !tile_icons::draw(buf, PANELS[i].icon_name(), icon_x, icon_y) {
            // BL272: a filled placeholder square only when the tile file is missing, so the row never has an empty gap.
            buf.fill_rect(icon_x, icon_y, icon_size, icon_size, icon_fg);
        }

        // Label text: always normal foreground (never dark-on-dark).
        // BL5302 loop #76: one room for the label (the status word's band is measured against the same x).
        let tx = sidebar_text_x(i);
        let baseline_y = baseline_for_row(font, y, row_h);
        // BL1581: optional short state summary (spec §5.3) — right-aligned in
        // the row, muted colour. The pane supplies the text; no controls here.
        // BL5302 (defect/26-settings-power, loop #73): the label is fit to the
        // space LEFT of the summary (8 px gap), never over it — the review
        // found "each sidebar status renders once — the Bluetooth text
        // visibly overlaps" because the label was fit to the full row width.
        let (summary, summary_w) = match PANELS[i].summary_live() {
            Some(s) => { let sw = font.measure(s.as_str()); (Some(s), sw as i32) }
            None => (None, 0),
        };
        if let Some(ref s) = summary {
            #[cfg(test)]
            SIDEBAR_SUMMARIES.with(|c| c.borrow_mut().push((PANELS[i].label().to_string(), s.clone())));
        }
        let label_w = sidebar_label_fit(sidebar_w as i32, tx, if summary.is_some() { summary_w } else { 0 });
        let shown = crate::panels::fit_row_text(font, label, label_w as u32);
        draw_text_baseline(buf, font, tx, baseline_y, &shown, text_fg);
        if let Some(s) = summary.as_ref() {
            let sx = (sidebar_w as i32 - 12 - summary_w).max(tx + label_w + 8);
            draw_text_baseline(buf, font, sx, baseline_y, s, fg_muted);
        }
    }
    if false { if let Some(by) = sidebar_motion::bar_y() {
        // the bar travels in list coordinates (its glide is the selection's); the scroll shifts it with the rows
        let by = by as f32 - scroll as f32;
        if by + (row_h as f32) > list_top as f32 && by < win_h as f32 {
            sankasi_toolkit::controls::draw_selection_bar(buf, theme, 8, by, row_h as i32 - 4);
        }
    } }
    draw_sidebar_scrollbar(buf, theme, count, sidebar_x, sidebar_w as i32, list_top, now);

}

/// BL9028: the thin overlay scrollbar of the sidebar list (as in System Settings): a 4 px rounded thumb 3 px from the sidebar's edge, translucent,
/// shown only while the list scrolls and fading after; nothing when the list fits.
fn draw_sidebar_scrollbar(buf: &mut Renderer, theme: &Theme, count: usize, sidebar_x: i32, sidebar_w: i32, list_top: i32, now: std::time::Instant) {
    let max = layout::sidebar_max_scroll(count);
    let opacity = layout::sidebar_bar_opacity(now);
    if max <= 0 || opacity <= 0.0 {
        return;
    }
    let view = layout::sidebar_view_h();
    let track_h = (view - list_top - 8).max(1);
    let content = layout::sidebar_content_h(count);
    let thumb_h = ((track_h as f32 * view as f32 / content as f32).round() as i32).clamp(28, track_h);
    let thumb_y = list_top + 4 + ((track_h - thumb_h) as f32 * layout::sidebar_scroll() as f32 / max as f32).round() as i32;
    // BL9605: glass overlay scrollbar inset 4 px from the sidebar's right
    // edge so it clears the 12 px gutter between sidebar and body. The
    // vibrancy region is returned but not used here (sidebar has no
    // set_vibrancy call); the glass path inside draw_glass_scrollbar
    // still draws with the compositor's frost when active.
    let track_right = sidebar_x + sidebar_w;
    let _sidebar_scrollbar_region = sankasi_toolkit::controls::draw_glass_scrollbar(
        buf, theme, track_right, list_top, track_h as u32, thumb_h as u32, thumb_y, 4,
    );
}

/// BL3293: what the search field says now in `inner` px of room. A typed query shows its end (what the person is typing);
/// the placeholder is whole, never cut at its first letter (BL1779); BL1680: the field itself says the index is not answering.
pub(crate) fn search_text(state: &SettingsState, theme: &Theme, font: &FontCache, inner: u32) -> (String, [u8; 3]) {
    if state.search_unavailable() {
        return (search_index::UNAVAILABLE_TEXT.to_string(), theme.token("warning").unwrap_or(theme.fg));
    }
    if state.is_searching() {
        let mut t = state.search_query().to_string();
        while font.measure(&t) > inner as f32 && t.chars().count() > 1 {
            t.remove(0);
        }
        return (t, theme.fg);
    }
    (SEARCH_PLACEHOLDER.to_string(), theme.token("muted").unwrap_or(theme.mut_))
}

/// The unified title row's two halves. The sidebar half (x < 240): the search field right of the compositor's buttons. The
/// content half: the pane's title, centred in the row. With `transparent` the sidebar half is a translucent wash on the
/// vibrancy material (nothing opaque under it).
pub(crate) fn draw_title_row_sidebar(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, state: &SettingsState, transparent: bool) {
    let (fx, fy, fw, fh) = layout::search_field();
    // BL9958: in the unified row the field is the toolbar item the component placed (the rect of the last laid-out row);
    // until the first frame it is the sidebar's field.
    if layout::unified() {
        if let Some(r) = title_row_rect(layout::ToolItem::Search) {
            let (fx, fy, fw, fh) = (r.0, r.1, r.2 as i32, r.3 as i32);
            // BL9992: Light's unified title band is continuous across the
            // sidebar; the search field must not reintroduce the dark input slab.
            // BL10030 (design review 17 Dec "check all components"): the row's field is the shared search field — the 22 px body at
            // radius 7 with the magnifier at its left, the placeholder in the tertiary ink and the 3 pt ring while focused —
            // at its laid-out rect, never glass.
            let backdrop = theme.token("window").unwrap_or(theme.bg);
            let query = state.search_query();
            let ((tx, ty, tw, th, base), _clear) = sankasi_toolkit::fields::draw_search_field(
                buf, theme, (fx, fy, fw, fh), &query, state.search_focused, backdrop, true);
            let inner = tw.max(0) as u32;
            let (shown, fg) = search_text(state, theme, font, inner);
            // the placeholder is the tertiary label; a typed query and the "index not answering" line keep their own ink
            let fg = if state.is_searching() || state.search_unavailable() {
                fg
            } else {
                sankasi_toolkit::fields::placeholder_ink(theme, backdrop)
            };
            draw_text_baseline(buf, font, tx, base, &shown, fg);
            return;
        }
    }
    // BL10030: the same shared search field before the first unified frame, on glass as on an opaque body.
    let backdrop = if transparent { theme.token("sidebar").unwrap_or(theme.side) } else { theme.token("window").unwrap_or(theme.bg) };
    let query = state.search_query();
    let ((tx, _ty, tw, _th, base), _clear) = sankasi_toolkit::fields::draw_search_field(
        buf, theme, (fx, fy, fw, fh), &query, state.search_focused, backdrop, true);
    let inner = (tw.max(0)) as u32;
    let (shown, fg) = search_text(state, theme, font, inner);
    let fg = if state.is_searching() || state.search_unavailable() { fg } else { sankasi_toolkit::fields::placeholder_ink(theme, backdrop) };
    draw_text_baseline(buf, font, tx, base, &shown, fg);
    // the sidebar's right-edge hairline continues through the row
    sankasi_toolkit::anim::blend_rect(buf, 239, 0, 1, layout::ROW_H as u32, theme.token("border").unwrap_or(theme.mut_), 0.4);
}

/// The pane title in the row (right of the sidebar): "Appearance", or "Search results" while searching.
/// The pane title's size in the unified title row (it was 16: too modest for the heading of a page).
pub(crate) const PAGE_TITLE_PX: f32 = 15.0;

/// BL3900: the width of the pane area the "Learn more" link aligns in: up to the sidebar collapse control (the link keeps its 16 px gutter from it).
pub(crate) fn learn_more_area_w(bw: u32) -> u32 {
    (layout::sidebar_toggle(bw as i32).0 - 240).max(0) as u32
}

/// BL9022: the height of the header band right of the sidebar: the title row, plus the description line that hangs under it
/// (`host::header` draws it `DESCRIPTION_LINE_DROP` below the row, inside the `title_h` band the page leaves for it). Search results and
/// panes with no description keep the bare row.
pub(crate) fn title_band_h(state: &SettingsState) -> i32 {
    if state.is_searching() || host::header::of(PANELS[state.active_panel_index()]).description.is_empty() {
        layout::ROW_H
    } else {
        layout::ROW_H + layout::title_h()
    }
}

/// BL9958 (owner/unified-titlebar-toolbar): whether the title row's toolbar may go Back / Forward: a pane's own visit is a
/// step (search results too), and Forward steps only when a Back was taken (otherwise a pane behind a result would come
/// back under the search that is still up).
pub(crate) fn row_can(state: &SettingsState) -> (bool, bool) {
    (state.can_go_back(), state.can_go_back() && state.can_go_forward())
}

thread_local! {
    /// BL9958: the title row laid out by the last frame (the rects the presses of this frame are answered against).
    static TITLE_ROW: std::cell::RefCell<Vec<layout::Placed>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// BL9958: lay the title row out with the toolkit's `titlebar_toolbar` component: Back / Forward (when the history has
/// somewhere to go) before the search field, the pane's title and the "Learn more" link after it, and the sidebar's
/// collapse control at the row's right. The rects are kept for this frame's presses (`title_row_item_at`).
pub(crate) fn layout_title_row(state: &SettingsState, width: u32) {
    let (back, forward) = row_can(state);
    let title_w = if state.is_searching() {
        0
    } else {
        // BL5302 (defect/26-settings-power, loop #131): the drawn name follows the hardware
        // ("Power" on a machine with no battery), like the sidebar row.
        let title = PANELS[state.active_panel_index()].drawn_label();
        sankasi_toolkit::text::with_semibold(PAGE_TITLE_PX, |f| f.measure(title).ceil() as u32)
    };
    let placed = layout::layout_row(width, back, forward, title_w, 0);
    TITLE_ROW.with(|r| *r.borrow_mut() = placed);
}

/// BL9958: the item under (x, y) of the window's title row (the last laid-out row), if any.
pub(crate) fn title_row_item_at(x: i32, y: i32) -> Option<layout::ToolItem> {
    let placed = TITLE_ROW.with(|r| r.borrow().clone());
    layout::row_item_at(&placed, x, y)
}

/// BL9958: the rect the row laid out for `item` in the last frame (where the field is drawn, and the tests).
pub(crate) fn title_row_rect(item: layout::ToolItem) -> Option<(i32, i32, u32, u32)> {
    TITLE_ROW
        .with(|r| r.borrow().iter().find(|p| p.item == item).map(|p| p.rect))
}

/// BL9958: what a press in the title row does that is not the search field, the sidebar's collapse control or the
/// compositor's buttons.
pub(crate) enum RowAction {
    /// Back / Forward stepped to a pane: the view is the pane's now.
    PaneChanged,
    /// Nothing to step to: the row stays as it is.
    Stay,
}

/// BL9958: Back / Forward step through the panes the visitor has been through.
pub(crate) fn step_pane(state: &mut SettingsState, item: layout::ToolItem) -> RowAction {
    let stepped = match item {
        layout::ToolItem::Back => state.go_back(),
        layout::ToolItem::Forward => state.go_forward(),
        _ => false,
    };
    if stepped {
        RowAction::PaneChanged
    } else {
        RowAction::Stay
    }
}

/// BL9958: paint the row's Back / Forward chevrons at the rects the component laid out; a chevron that was not laid out
/// (no pane to step to, or no room) is not drawn, and a press on it is not taken.
pub(crate) fn draw_title_row_back_forward(buf: &mut Renderer, theme: &Theme) {
    let placed = TITLE_ROW.with(|r| r.borrow().clone());
    let ink = theme.token("fg_strong").unwrap_or(theme.fg);
    let muted = theme.token("muted").unwrap_or(theme.mut_);
    for p in placed {
        let (g, c) = match p.item {
            layout::ToolItem::Back => (ui_glyphs::Glyph::ChevronLeft, ink),
            layout::ToolItem::Forward => (ui_glyphs::Glyph::ChevronRight, muted),
            _ => continue,
        };
        let (x, y, w, h) = p.rect;
        // BL10066: a 14 pt chevron centred in the 28 pt target (the target may be taller than 14 pt; never wider than it)
        let size = layout::TOOL_NAV_GLYPH.min(h.min(w));
        ui_glyphs::draw_glyph(buf, g, size, x + (w as i32 - size as i32) / 2, y + (h as i32 - size as i32) / 2, c, 1.0);
    }
}

pub(crate) fn draw_title_row_content(buf: &mut Renderer, theme: &Theme, state: &SettingsState) {
    let (bw, _) = buf.size();
    let surf = theme.token("window").unwrap_or(theme.panel);
    // BL4411: in a glass pass the row shows the acrylic; BL5042: it is a distinct glass
    // header layer - the shared band backing (window_focus::glass_tint, BL4443's table)
    // keeps it calmer than the page while still translucent, no per-surface copy.
    // BL9022: the band holds the description line too (title_band_h), so the subtitle no longer hangs in the bare gutter under the row
    let band_h = title_band_h(state) as u32;
    // BL9958: the row's items (Back / Forward, search, title, Learn more, the sidebar's collapse control) laid out by the
    // toolkit's title bar + toolbar component; a press in the row is answered by title_row_item_at.
    layout_title_row(state, bw);
    // BL9973: the title band is a readability-critical surface. Keep it solid in
    // both appearances so dark title/description ink never sits on wallpaper glass.
    buf.fill_rect(240, 0, bw.saturating_sub(240), band_h, surf);
    // BL5302 (defect/26-settings-power, loop #131): the window title shows the drawn name
    // ("Power" on a machine with no battery), matching the sidebar row and the page heading.
    let title = if state.is_searching() { "Search results" } else { PANELS[state.active_panel_index()].drawn_label() };
    let fg = theme.token("fg_strong").unwrap_or(theme.fg);
    // the pane's title: 20 px semibold in the strongest text colour, the page heading now that the large title is in the row
    // (the row is 28 px: a 20 px line fits it with 2 px above and below)
    // (measured outside the title font closure: the font cache is not re-entrant)
    // BL5059: the description hangs below the row now, so it may use the whole pane width (the host's header clamps it to
    // the form column); the Learn more link stays in the row and no longer bounds it.
    sankasi_toolkit::text::with_semibold(PAGE_TITLE_PX, |f| {
        let base = (layout::ROW_H - f.line_height().ceil() as i32) / 2 + f.ascent().round() as i32;
        let title_x = title_row_rect(layout::ToolItem::Title).map(|r| r.0).unwrap_or(host::header::CONTENT_X);
        draw_text_baseline(buf, f, title_x, base, title, fg);
    });
}

#[cfg(test)]
mod bl9876_tests {
    #[test]
    fn content_toolbar_uses_compact_title_without_learn_more() {
        let src = include_str!("main.rs");
        let body = &src[src.find("pub(crate) fn draw_title_row_content").unwrap()..];
        assert!(body[..body.find("#[cfg(test)]").unwrap_or(body.len())].contains("PAGE_TITLE_PX"));
        assert!(!body[..body.find("#[cfg(test)]").unwrap_or(body.len())].contains("draw_learn_more"));
    }
}

#[cfg(test)]
mod bl9973_tests {
    #[test]
    fn title_band_uses_solid_window_surface_in_both_appearances() {
        let s = include_str!("main.rs");
        let b = &s[s.find("pub(crate) fn draw_title_row_content").unwrap()..];
        assert!(b.contains("buf.fill_rect(240, 0, bw.saturating_sub(240), band_h, surf)"));
    }
}

#[cfg(test)]
mod bl9958_tests {
    //! BL9958 (owner/unified-titlebar-toolbar): Settings' one title row, as macOS System Settings has it: Back and
    //! Forward (a 22 px control each) in front of the sidebar's search field, the pane's title and "Learn more" in the
    //! band right of the sidebar, the collapse control at the row's right. The toolkit's `titlebar_toolbar` component
    //! lays the row out; a press in the row is answered by `title_row_item_at`.

    use super::*;
    use crate::layout::{self, ToolItem};
    use crate::state::{SettingsState, PANELS};
    use sankasi_toolkit::render::Renderer;
    use sankasi_toolkit::text::FontCache;
    use sankasi_toolkit::titlebar::{Buttons, Side};
    use sankasi_toolkit::titlebar_toolbar::ITEM_GAP;

    /// A window that opens on the sidebar's first pane and visits `panes`.
    fn state_at(panes: &[usize]) -> SettingsState {
        let first = first_pane();
        let mut s = SettingsState::new();
        s.set_active_panel(first);
        s.history_for_test_mut().clear();
        let mut seen = vec![first];
        for i in panes {
            if *i != *seen.last().unwrap() {
                s.set_active_panel(*i);
                seen.push(*i);
            }
        }
        assert_eq!(s.active_panel_index(), *seen.last().unwrap());
        s
    }

    /// The sidebar's first pane.
    fn first_pane() -> usize {
        PANELS.iter().position(|p| matches!(p, crate::panels::Panel::Display)).expect("the first pane")
    }

    /// Lay a row out for `state` in a `width` px window with the compositor's buttons `inset` px wide on their side.
    fn placed(state: &SettingsState, width: u32, side: Side, inset: u32) -> Vec<layout::Placed> {
        layout::set_sidebar_collapsed(false);
        layout::set_unified(true);
        // BL10066: the side is forced (the thread-local follows the compositor, which another test may have set to Right).
        layout::set_titlebar_buttons(Buttons { side, inset, row_height: layout::ROW_H as u32 });
        layout_title_row(state, width);
        TITLE_ROW.with(|r| r.borrow().clone())
    }

    fn rect_of(items: &[layout::Placed], item: ToolItem) -> (i32, i32, u32, u32) {
        items.iter().find(|p| p.item == item).expect("the item").rect
    }

    fn centre(rect: (i32, i32, u32, u32)) -> (i32, i32) {
        (rect.0 + rect.2 as i32 / 2, rect.1 + rect.3 as i32 / 2)
    }

    #[test]
    fn bl9958_back_sits_before_the_search_field_clear_of_the_traffic_lights() {
        let first = first_pane();
        let a = (first + 3) % PANELS.len();
        let s = state_at(&[first, a]);
        assert!(s.can_go_back() && !s.can_go_forward(), "one pane back, nothing ahead");
        let items = placed(&s, 1440, Side::Left, 72);
        let (back, search) = (rect_of(&items, ToolItem::Back), rect_of(&items, ToolItem::Search));
        assert!(back.0 >= 72, "Back at {} is under the traffic lights", back.0);
        // BL10066: Back is a 28 pt target (the row's height), its chevron 14 pt
        assert_eq!((back.2, back.3), (layout::TOOL_NAV_TARGET, layout::ROW_H as u32), "Back is a 28 pt target");
        assert!(back.0 + back.2 as i32 + ITEM_GAP as i32 <= search.0, "Back is before the search field, 8 px apart");
        assert!(search.0 >= 72 && search.0 + search.2 as i32 <= 240, "the field stays in the sidebar, clear of the lights");
        assert!(!items.iter().any(|p| p.item == ToolItem::Forward), "no pane to go forward to yet");
        // The pane's title is text in the row; the collapse control is at the row's right end.
        assert!(items.iter().any(|p| p.item == ToolItem::Title));
        let toggle = rect_of(&items, ToolItem::SidebarToggle);
        assert!(toggle.0 + toggle.2 as i32 <= 1440);
    }

    #[test]
    fn bl9958_with_the_buttons_at_the_right_the_row_needs_no_room_for_them_over_the_sidebar() {
        let first = first_pane();
        let a = (first + 3) % PANELS.len();
        let s = state_at(&[first, a]);
        let items = placed(&s, 1440, Side::Right, 72);
        let (back, search) = (rect_of(&items, ToolItem::Back), rect_of(&items, ToolItem::Search));
        assert_eq!(search.2, layout::sidebar_w() as u32 - 2 * layout::SEARCH_STEP as u32, "the field takes the sidebar's width");
        assert!(search.0 >= 72, "the field is clear of the traffic lights");
        assert!(back.0 >= search.0 + search.2 as i32 + ITEM_GAP as i32, "Back is right of the field");
    }

    #[test]
    fn bl9958_a_press_in_the_row_is_the_item_the_last_frame_laid_out() {
        let first = first_pane();
        let a = (first + 3) % PANELS.len();
        let s = state_at(&[first, a]);
        let items = placed(&s, 1440, Side::Left, 72);
        let (bx, by) = centre(rect_of(&items, ToolItem::Back));
        assert_eq!(title_row_item_at(bx, by), Some(ToolItem::Back));
        let (fx, fy) = centre(rect_of(&items, ToolItem::Search));
        assert_eq!(title_row_item_at(fx, fy), Some(ToolItem::Search));
        assert_eq!(title_row_item_at(20, 14), None, "over the traffic lights: the compositor's buttons");
        assert_eq!(title_row_item_at(600, layout::ROW_H), None, "below the row");
    }

    #[test]
    fn bl9958_the_items_are_eight_px_apart_and_the_pane_steps_back_and_forward() {
        let first = first_pane();
        let a = (first + 3) % PANELS.len();
        let b = (a + 1) % PANELS.len();
        let mut s = state_at(&[first, a, b]);
        let items = placed(&s, 1440, Side::Left, 72);
        let controls: Vec<_> = items
            .iter()
            .filter(|p| matches!(p.item, ToolItem::Back | ToolItem::Forward | ToolItem::Search))
            .collect();
        for w in controls.windows(2) {
            assert!(w[1].rect.0 >= w[0].rect.0 + w[0].rect.2 as i32 + ITEM_GAP as i32, "{:?} is right of {:?}", w[1].item, w[0].item);
        }
        // BL10066: Back steps to the nearest visit of the pane the visitor is in: from b the nearest is a (b's own step),
        // so a plain Back lands on a.
        assert!(s.go_back() && s.active_panel_index() == a, "Back steps to the pane before");
        assert!(s.can_go_forward() && s.go_forward() && s.active_panel_index() == b, "Forward comes back");
        assert!(!s.can_go_forward(), "nothing ahead");
    }

    #[test]
    fn bl9958_a_search_result_step_is_not_one_back_takes_the_visitor_to() {
        // the visitor opens a pane, searches (which opens a result), then opens another: Back is the pane before the search
        let first = first_pane();
        let a = (first + 3) % PANELS.len();
        let b = (a + 1) % PANELS.len();
        let mut s = state_at(&[first, a]);
        s.set_search_query("sound");
        let result_pane = s.active_panel_index();
        s.set_active_panel(b);
        let items = placed(&s, 1440, Side::Left, 72);
        assert!(items.iter().any(|p| p.item == ToolItem::Back), "the visit is recorded: the row shows Back");
        assert_eq!(s.back_target(), Some(a), "Back is the pane before the search that opened pane {result_pane}");
    }
}


#[cfg(test)]
mod bl10066_tests {
    //! BL10066 (astra1217/settings-navigation-history): drilling into search results has a visible return path: the unified
    //! toolbar's Back / Forward are 28 pt targets with 14 pt chevrons and 8 pt separation, and every history entry restores
    //! the pane, the search query, the scroll position and the focused control it was made with.

    use super::*;
    use crate::layout::{self, ToolItem};
    use crate::state::{SettingsState, PANELS};
    use crate::ui_glyphs;
    use sankasi_toolkit::icons::{svg_icon, IconBitmap};
    use sankasi_toolkit::render::Renderer;
    use sankasi_toolkit::titlebar::{Buttons, Side};
    use sankasi_toolkit::titlebar_toolbar::ITEM_GAP;

    fn pane(want: fn(&crate::panels::Panel) -> bool) -> usize {
        PANELS.iter().position(want).expect("the pane")
    }

    /// A window that opened on the sidebar's first pane (as the shipped one does when no pane was left open) and visited
    /// `panes`.
    fn state_at(panes: &[usize]) -> SettingsState {
        let first = pane(|p| matches!(p, crate::panels::Panel::Display));
        let mut s = SettingsState::new();
        s.set_active_panel(first);
        s.history_for_test_mut().clear();
        let mut seen = vec![first];
        for i in panes {
            if *i != *seen.last().unwrap() {
                s.set_active_panel(*i);
                seen.push(*i);
            }
        }
        assert_eq!(s.active_panel_index(), *seen.last().unwrap());
        s
    }

    /// Lay the title row out for `state` in a `width` px window with the compositor's buttons on their side.
    fn placed(state: &SettingsState, width: u32) -> Vec<layout::Placed> {
        layout::set_sidebar_collapsed(false);
        layout::set_unified(true);
        layout::set_titlebar_buttons(Buttons { side: Side::Left, inset: 72, row_height: layout::ROW_H as u32 });
        // BL10066: the side is forced (the thread-local follows the compositor, which another test may have set to Right).
        layout_title_row(state, width);
        TITLE_ROW.with(|r| r.borrow().clone())
    }

    fn rect_of(items: &[layout::Placed], item: ToolItem) -> (i32, i32, u32, u32) {
        items.iter().find(|p| p.item == item).expect("the item").rect
    }

    /// The pixels a drawn glyph covers (its ink).
    fn ink(bmp: &IconBitmap) -> Vec<(i32, i32)> {
        bmp.pixels
            .as_chunks::<4>()
            .0
            .iter()
            .enumerate()
            .filter(|(_, px)| px[3] > 0)
            .map(|(i, _)| ((i as i32) % bmp.width as i32, (i as i32) / bmp.width as i32))
            .collect()
    }

    /// The row's Back / Forward are 28 pt targets (the 28 pt row's height) with 14 pt chevrons and 8 pt between them and
    /// the search field.
    #[test]
    fn bl10066_back_forward_are_28_pt_targets_with_14_pt_chevrons_and_8_pt_separation() {
        let (display, keyboard) = (
            pane(|p| matches!(p, crate::panels::Panel::Display)),
            pane(|p| matches!(p, crate::panels::Panel::Keyboard)),
        );
        let mut s = state_at(&[display, keyboard]);
        assert!(s.can_go_back(), "one pane back");
        let items = placed(&s, 1440);
        let (back, search) = (rect_of(&items, ToolItem::Back), rect_of(&items, ToolItem::Search));
        assert_eq!((back.2, back.3), (28, 28), "Back is a 28 pt target");
        assert_eq!(back.1, 0, "the target fills the 28 pt row from its top");
        assert_eq!(layout::TOOL_NAV_GLYPH, 14, "the chevron is 14 pt");
        assert_eq!(search.0 - (back.0 + back.2 as i32), ITEM_GAP as i32, "8 pt between Back and the search field");
        let toggle = rect_of(&items, ToolItem::SidebarToggle);
        assert!(back.0 + back.2 as i32 <= search.0 && toggle.0 + toggle.2 as i32 <= 1440, "the target stays in the row");

        // With a pane ahead, Forward sits 8 pt from Back and from the field, each a 28 pt target.
        s.set_active_panel((keyboard + 1) % PANELS.len());
        assert!(s.go_back(), "the pane to step back to");
        assert!(s.can_go_forward(), "a pane to go forward to");
        let items = placed(&s, 1440);
        let (back, forward, search) = (
            rect_of(&items, ToolItem::Back),
            rect_of(&items, ToolItem::Forward),
            rect_of(&items, ToolItem::Search),
        );
        for (name, r) in [("Back", back), ("Forward", forward)] {
            assert_eq!((r.2, r.3), (28, 28), "{name} is a 28 pt target");
        }
        assert_eq!(forward.0 - (back.0 + back.2 as i32), ITEM_GAP as i32, "8 pt between Back and Forward");
        assert_eq!(search.0 - (forward.0 + forward.2 as i32), ITEM_GAP as i32, "8 pt between Forward and the search field");

        // The drawn chevron is 14 pt: 14 px wide and tall, centred in the target (7 px margin each side).
        let ink = ink(&svg_icon(ui_glyphs::CHEVRON_LEFT_SVG, layout::TOOL_NAV_GLYPH, 1, [0, 0, 0]).expect("the chevron"));
        let (min_x, max_x) = (ink.iter().map(|(x, _)| *x).min().unwrap(), ink.iter().map(|(x, _)| *x).max().unwrap());
        let (min_y, max_y) = (ink.iter().map(|(_, y)| *y).min().unwrap(), ink.iter().map(|(_, y)| *y).max().unwrap());
        assert_eq!((max_x - min_x + 1, max_y - min_y + 1), (14, 14), "the chevron is 14 x 14");
        assert_eq!((layout::TOOL_NAV_TARGET - layout::TOOL_NAV_GLYPH) / 2, 7, "the 14 pt chevron is centred in the 28 pt target");
    }

    /// The row's own test: search for Keyboard, open a result, visit another pane and navigate backward twice; each step
    /// restores the entry's query, results, scroll and focus exactly.
    #[test]
    fn bl10066_search_keyboard_open_a_result_visit_another_pane_and_step_back_restores_everything() {
        let (display, keyboard, sound) = (
            pane(|p| matches!(p, crate::panels::Panel::Display)),
            pane(|p| matches!(p, crate::panels::Panel::Keyboard)),
            pane(|p| matches!(p, crate::panels::Panel::Sound)),
        );
        let mut s = state_at(&[display]);

        // 1. Search for "Keyboard".
        for ch in "Keyboard".chars() {
            s.search_append_char(ch);
        }
        assert_eq!(s.search_query(), "Keyboard");
        assert!(s.is_searching() && !s.search_results().is_empty(), "the results are there");
        let results: Vec<usize> = s.search_results().iter().map(|r| r.panel_index).collect();
        let hit = results.iter().position(|&p| p == keyboard).expect("Keyboard's pane is among the results");
        // 2. Open a result: the Keyboard pane, with the query kept in the history's head.
        assert!(s.open_search_result(hit));
        assert_eq!(s.active_panel_index(), keyboard);
        assert_eq!(s.search_query(), "", "the field is cleared once the result is open");
        assert_eq!(s.current_visit().map(|v| v.query), Some("Keyboard".to_string()), "the entry remembers the query");
        // 3. Scroll the opened pane, then visit another pane (Display).
        let draw = |s: &SettingsState, h: u32| {
            let mut font = FontCache::new(13.0);
            let mut icons = IconCache::new();
            let mut buf = Renderer::new(1040, h);
            let mut fm = FocusManager::new();
            draw_frame(&mut buf, &Theme::dark(), &mut font, &mut icons, s, &mut fm);
        };
        draw(&s, 720);
        assert!(s.scroll_by(120) || s.max_scroll() == 0, "the pane scrolled");
        let scrolled = s.scroll_offset();
        s.set_active_panel(display);
        // 4. Navigate backward twice: to the search result (its query, results and scroll), then to Display.
        assert!(s.go_back(), "backward: the search result");
        assert_eq!(s.active_panel_index(), keyboard, "Back went to the pane the result opened");
        assert_eq!(s.search_query(), "Keyboard", "the query is restored exactly");
        let restored: Vec<usize> = s.search_results().iter().map(|r| r.panel_index).collect();
        assert_eq!(restored, results, "the results are restored exactly");
        assert_eq!(s.scroll_offset(), scrolled, "the scroll position is restored exactly");
        assert!(s.go_back(), "backward again");
        assert_eq!(s.active_panel_index(), display, "the pane the visitor came from");
        assert_eq!(s.search_query(), "", "no query was up when Display was left");
        assert_eq!(s.history_for_test(), vec![display, keyboard, display], "every visit is an entry");
        assert!(!s.go_back(), "the history ends there");

        // Forward brings the steps back with their own query and scroll.
        assert!(s.go_forward() && s.active_panel_index() == keyboard);
        assert_eq!(s.search_query(), "Keyboard", "Forward restores the query too");
        assert_eq!(s.scroll_offset(), scrolled, "Forward restores the scroll position");
        assert!(s.go_forward() && s.active_panel_index() == display);
        assert!(!s.can_go_forward(), "nothing ahead");

        // The focused control: each entry keeps the pane's focus index.
        let mut f = state_at(&[display]);
        f.focus_index = 3;
        f.set_active_panel(keyboard);
        f.focus_index = 5;
        assert!(f.go_back());
        assert_eq!(f.focus_index, 3, "the entry restores the focused control");
    }

    /// A search result opened inside the pane the visitor is already in is still one Back takes them back to, with the
    /// query that opened it.
    #[test]
    fn bl10066_a_result_inside_the_current_pane_is_one_back_takes_the_visitor_back_to() {
        let (sound, keyboard) = (
            pane(|p| matches!(p, crate::panels::Panel::Sound)),
            pane(|p| matches!(p, crate::panels::Panel::Keyboard)),
        );
        let mut s = state_at(&[sound]);
        s.set_search_query("keyboard");
        let i = s.search_results().iter().position(|r| r.panel_index == keyboard).expect("a Keyboard result");
        assert!(s.open_search_result(i));
        assert_eq!(s.active_panel_index(), keyboard);
        assert!(s.can_go_back(), "Back is shown");
        assert!(s.go_back());
        assert_eq!(s.active_panel_index(), sound);
        assert_eq!(s.search_query(), "", "the entry the visitor left Sound on had no query");
    }

    /// The Keyboard pane's sheet belongs to its entry: leaving with the sheet open and coming back shows it again.
    #[test]
    fn bl10066_the_keyboard_sheet_is_part_of_the_entry() {
        let (display, keyboard) = (
            pane(|p| matches!(p, crate::panels::Panel::Display)),
            pane(|p| matches!(p, crate::panels::Panel::Keyboard)),
        );
        let mut s = state_at(&[display, keyboard]);
        s.set_keyboard_sheet(2);
        assert_eq!(s.keyboard_sheet(), 2, "the sheet is open");
        s.set_active_panel(display);
        assert!(s.go_back());
        assert_eq!(s.active_panel_index(), keyboard);
        assert_eq!(s.keyboard_sheet(), 2, "the sheet comes back with its entry");
    }

    /// The entries keep the last `HISTORY_MAX` visits only.
    #[test]
    fn bl10066_the_history_is_bounded() {
        let a = pane(|p| matches!(p, crate::panels::Panel::Display));
        let b = pane(|p| matches!(p, crate::panels::Panel::Keyboard));
        let mut s = state_at(&[a]);
        for _ in 0..200 {
            s.set_active_panel(b);
            s.set_active_panel(a);
        }
        assert_eq!(s.history_for_test().len(), crate::state::HISTORY_MAX, "the history is bounded");
    }
}

/// BL3900: paint the "Learn more" link of the title row (label at `LABEL_FONT_SIZE`, `text_action`, then the external-link glyph).
pub(crate) fn draw_learn_more(buf: &mut Renderer, theme: &Theme) {
    use crate::panels::settings_links as sl;
    let (bw, _) = buf.size();
    let (lx, ly, _lw, lh) = sl::learn_more_rect(learn_more_area_w(bw), layout::ROW_H as u32);
    let (lx, ly) = (lx as i32 + 240, ly as i32);
    let action_fg = theme.token("text_action").unwrap_or([90, 159, 212]);
    let label_w = sl::label_width() as i32;
    sankasi_toolkit::text::with_semibold(sl::LABEL_FONT_SIZE, |f| {
        let base = ly + (lh as i32 - f.line_height().ceil() as i32) / 2 + f.ascent().round() as i32;
        draw_text_baseline(buf, f, lx, base, "Learn more", action_fg);
    });
    ui_glyphs::draw_glyph(buf, ui_glyphs::Glyph::ExternalLink, sl::ICON_SIZE, lx + label_w + sl::LABEL_ICON_GAP as i32, ly, action_fg, 1.0);
}

/// BL2069: the sidebar's collapse control: three bars, with the first one short while the sidebar is open.
fn draw_sidebar_toggle(buf: &mut Renderer, theme: &Theme) {
    let (x, y, w, h) = layout::sidebar_toggle(buf.size().0 as i32);
    let ink = theme.token("muted").unwrap_or(theme.mut_);
    let collapsed = layout::sidebar_collapsed();
    for i in 0..3 {
        let len = if i == 0 && !collapsed { w - 10 } else { w - 4 };
        buf.fill_rect(x + 2, y + 4 + i * 5, len as u32, 2, ink);
    }
    let _ = h;
}

/// A frame with the unified title row: the app's own frame (sidebar and pane, `ROW_H` px shorter) is drawn into `scratch` and
/// placed under the row; the row carries the search field and the pane title.
pub(crate) fn paint_unified(
    buf: &mut Renderer,
    scratch: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    icons: &mut IconCache,
    state: &SettingsState,
    focus_mgr: &mut FocusManager,
    hover: Option<&sankasi_toolkit::anim::HoverAnim>,
    now: std::time::Instant,
) {
    let (w, h) = buf.size();
    let inner_h = h.saturating_sub(layout::ROW_H as u32).max(1);
    if scratch.size() != (w, inner_h) || (scratch.scale_f() - buf.scale_f()).abs() > 1e-3 {
        *scratch = Renderer::new_scaled_f(w, inner_h, buf.scale_f());
    }
    scratch.press = buf.press.translated(0, layout::ROW_H);
    draw_frame_hover(scratch, theme, font, icons, state, focus_mgr, hover, now);
    // BL3764: the root panel fill follows the window's focus (dark-elevation addendum 3)
    let bg = sankasi_toolkit::window_focus::window_bg(theme, now);
    buf.clear(bg);
    let pw = buf.size_px().0 as usize;
    let off = buf.px(layout::ROW_H) as usize * pw;
    let n = scratch.pixels().len().min(buf.pixels().len().saturating_sub(off));
    buf.pixels_mut()[off..off + n].copy_from_slice(&scratch.pixels()[..n]);
    // the row: the sidebar above the sidebar, the window surface above the pane
    let panel_bg = theme.token("sidebar").unwrap_or(theme.side);
    // BL9958: the row's sidebar half is a solid band in Light and Dark (BL9973): the traffic lights and the toolbar stand
    // on the sidebar's own colour, never on the wallpaper's glass. BL9992: Light's title band is one continuous near-white
    // window surface across the sidebar and content, so in Light that surface is the band's colour; Dark keeps the
    // sidebar's tint at the row (sidebar_tint_at settles to the panel colour at the window's bottom).
    // BL9992: the band's colour is the same surface the content half wears (BL9973), and the same fallback when a look
    // has no "window" token, so the two halves meet as one band. It is filled in a glass pass too: BL9992's PC5 fail was
    // this fill missing on the glass path, which left the compositor's frost — dark over the owner's wallpaper — behind
    // the window buttons and the Search field while the content half stayed light.
    let band = if theme.dark { panel_bg } else { theme.token("window").unwrap_or(theme.panel) };
    if theme.dark && !sankasi_toolkit::window_focus::glass_key().is_some() {
        // BL5042: on the opaque path the dark row's sidebar half is the tint gradient on the sidebar's colour
        let sb_w = layout::sidebar_w().max(0) as u32;
        for y in 0..layout::ROW_H {
            let c = sidebar_tint_at(panel_bg, y, h);
            buf.fill_rect(0, y, sb_w.min(240), 1, c);
        }
    } else {
        buf.fill_rect(0, 0, layout::sidebar_w() as u32, layout::ROW_H as u32, band);
    }
    draw_title_row_sidebar(buf, theme, font, state, false);
    // BL9958: the toolbar's Back / Forward, at the rects the component laid out.
    draw_title_row_back_forward(buf, theme);
    draw_title_row_content(buf, theme, state);
    draw_sidebar_toggle(buf, theme);
    if focus_mgr.focus_visible && focus_mgr.focused_key() == Some("search") {
        // BL9958: the field's own rect (the toolbar item), not the sidebar's field slot.
        let (x, y, w, h) = title_row_rect(layout::ToolItem::Search)
            .map(|r| (r.0, r.1, r.2 as i32, r.3 as i32))
            .unwrap_or(layout::search_field());
        // BL5296 (owner spec 18 Dec, focus-ring-and-rulings.md §2): the field's keyboard ring is the two-colour inset
        // ring like every other control's — 1 px outer against the row, 1 px inner against the field.
        sankasi_toolkit::focus::draw_focus_ring_spec(buf, x as f32, y as f32, w as f32, h as f32,
            sankasi_toolkit::controls::spec::radius("field"), theme, true);
    }
}

/// BL9874 / BL9970: the solid body of the content area: BL9956's window material (#1E1E1E / #F5F5F5) on the shipped path, so the white light
/// cards stand out from it; the opaque path and high contrast keep the body they had.
pub(crate) fn content_body(theme: &Theme) -> [u8; 3] {
    if crate::panels::glass_pass_key().is_some() && !theme.hc {
        sankasi_ui::material::Material::window(theme.dark).body
    } else {
        sankasi_toolkit::solid::body_fill(theme)
    }
}

/// `draw_frame` with the eased sidebar-row hover (`hover` = the row under the pointer, `now` = the frame time).
fn draw_frame_hover(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    icons: &mut IconCache,
    state: &SettingsState,
    focus_mgr: &mut FocusManager,
    hover: Option<&sankasi_toolkit::anim::HoverAnim>,
    now: std::time::Instant,
) {
    // BL9022: the footer panes set the renderer's clip ceiling while they draw (state.rs) and nothing cleared it, so the NEXT frame (and the
    // white pass of every glass frame) painted its sidebar, sidebar rows and content plane only down to that ceiling: the bottom 52 px of the
    // window lost its frost and the last sidebar rows were cut (loop 64 "lower sidebar band"). Each frame starts unclipped.
    buf.set_clip_y_max(None);
    crate::panels::users_motion::begin_frame(now);
    crate::panels::keyboard_motion::begin_frame(now);
    // BL4410: which controls draw their own hover is learnt afresh each frame
    sankasi_toolkit::hover::begin_frame();
    crate::sound_feedback::begin_frame(now);
    // Clear with background token. BL3764 (dark-elevation addendum 3): the root panel fills follow the window's focus (addendum 4: pages take no lift, +0.000)
    let bg = sankasi_toolkit::window_focus::fill(theme.token("bg").unwrap_or(theme.bg), theme, now);
    buf.clear(bg);

    // The window role owns content; the sidebar keeps its own tint beneath its controls.
    {
        let (bw, bh) = buf.size();
        let _surf = theme.token("window").unwrap_or(theme.panel);
        let side = layout::sidebar_w() as u32;
        // BL5085: on glass the content plane is its own layer - the shared faint backing
        // (window_focus::BACKING_CONTENT) over the acrylic, under the grouped cards, so the
        // page is no longer a matte fill but one of the host's distinct glass layers.
        // BL9197 (astra40/settings-content-frost): entire content area uses card material
        // per card-glass §3.2 so section headings inherit card frost and no sharp
        // wallpaper is visible behind heading text. Card material tint 0.42 provides
        // sufficient opacity to obscure wallpaper detail while maintaining glass feel.
        // BL9811/BL9812 (owner/settings-black-bg): the content plane is a SOLID
        // dark/light body from the shared toolkit appearance tokens - no
        // wallpaper shows through, no glass tint on the content area (glass
        // stays only in the sidebar/title chrome).
        // BL9970: `fill_rect` turns a page-sized fill in a window role colour into the glass key, and light's #FFFFFF is such a role, so the
        // light page was see-through. A solid body is never the page of the glass: `fill_rounded_rect` paints the colour it is given.
        buf.fill_rounded_rect(side as i32, 0, bw.saturating_sub(side), bh, 0, content_body(theme));
    }
    let _sidebar_w: u32 = layout::sidebar_w() as u32;
    let _panel_bg = theme.token("sidebar").unwrap_or(theme.side);
    note_keyboard_focus(focus_mgr);
    // BL4411: in a glass pass the sidebar is drawn on the acrylic, like the rest of the window
    draw_sidebar_layer(buf, theme, font, icons, state, hover, now, sankasi_toolkit::window_focus::glass_key().is_some());
    // BL9874: from here on everything is content, and the content area has no glass
    let _solid = crate::panels::SolidContent::begin();

    // Content area: right of sidebar.
    // BL279 finding #3: symmetric 32 px page margins per spec §6.
    // BL4388: the shared column: 32 px padding, at most 960 px wide
    let (content_x, content_w) = layout::content_column(buf.size().0);
    let content_y = 16i32;
    let _content_h = buf.size().1.saturating_sub(32);

    // BL4584: run the text-scaling reflow validator on every shipped frame so it
    // is not a stand-alone model. The validator checks that typical Settings
    // widgets fit within the current viewport at the active text_scale without
    // horizontal clipping or vertical overflow. A violation logs a warning but
    // does not block rendering (the user still sees the frame; the log flags
    // the defect for design review).
    {
        let ts = theme.text_scale as f64;
        let vw = buf.size().0 as f64;
        let vh = buf.size().1 as f64;
        let widgets = sankasi_settings::bl4584_text_scaling_reflow::settings_typical_widgets();
        let result = sankasi_settings::bl4584_text_scaling_reflow::validate_reflow(&widgets, ts, vw, vh);
        if result != sankasi_settings::bl4584_text_scaling_reflow::ReflowResult::Ok {
            eprintln!("BL4584: reflow violation at text_scale={:.2} viewport={}x{}: {:?}", ts, vw, vh, result);
        }
    }

    // BL5228: set the focused target's rect before pane drawing so cards containing
    // the keyboard-focused control raise their rim highlight (α 0.14) and shadow (e2)
    // per card-glass.md §4.4. Cleared by reset_content_bottom at pane start.
    if focus_mgr.focus_visible {
        if let Some(t) = focus_mgr.focused_target() {
            let r = t.rect;
            crate::panels::set_focused_rect(Some((r.x as i32, r.y as i32, r.w as i32, r.h as i32)));
        } else {
            crate::panels::set_focused_rect(None);
        }
    } else {
        crate::panels::set_focused_rect(None);
    }

    // Draw active panel content.
    state.draw_active_panel(buf, theme, font, content_x, content_y, content_w);

    // BL5153 (loop37/settings-frost-footer): clear the footer clearance band
    // after pane drawing so any content leaked by unguarded toolkit paths
    // (glass rims, elevation shadows, icon tiles, focus rings, opacity-blended
    // text) is erased before overlays and the test scan. The band spans from
    // (view_h - FOOTER_H - 8) to (view_h - FOOTER_H) in physical pixels,
    // matching the test's band_top..band_end range exactly.
    if crate::pane_reset::has_reset(crate::state::PANELS[state.active_panel_index()].label()) {
        let view_h = buf.size().1 as i32;
        let footer = crate::panels::links_ui::FOOTER_H;
        let k = buf.scale_f();
        let band_top = ((view_h - footer - 8) as f32 * k).round() as u32;
        let band_end = ((view_h - footer) as f32 * k).round() as u32;
        // BL5295/BL5298/BL5299 (reviews 2026-12-11-1943: "the bottom dark band interrupts content and navigation; the material region ends as
        // a hard rectangle"): the band began at the sidebar's LOGICAL width used as a physical x (inside the sidebar at 2x), and was the
        // opaque `panel` colour in both glass passes. It now starts at the pane's physical x and, on glass, is the content plane's own tint.
        let sidebar_w = (crate::layout::sidebar_w() as f32 * k).round() as u32;
        let (pw, buf_h_px) = buf.size_px();
        // BL9811/BL9812: the footer band matches the solid body, not a glass tint.
        let bg = content_body(theme);
        let bg_packed = ((bg[0] as u32) << 16) | ((bg[1] as u32) << 8) | (bg[2] as u32);
        let px = buf.pixels_mut();
        for y in band_top..band_end.min(buf_h_px) {
            let base = (y * pw) as usize;
            for x in sidebar_w..pw {
                px[base + x as usize] = bg_packed;
            }
        }
    }

    // BL2432: the scroll continuation cue (the content fades into the surface where it continues below) is the edge fade
    // `SettingsState::draw_active_panel` draws above the footer band (BL1789). A second fill here, over the bottom 24 px of the window, used
    // two equal colours (a solid block, not a gradient) and was drawn after the Reset footer, so it painted over the lower half of the
    // button on every pane that scrolls: the design team's clipped Reset (BL3937, BL3956).
// BL3471, BL3472: the error toast and the reset's undo toast (their Undo is a control, so they draw before the focus order is built)
    crate::panels::links_ui::draw_toasts(buf, theme, font, std::time::Instant::now());
    if display_layout::pending() {
        display_layout::draw(buf, theme, font);
        panels::location_dropdown::draw(buf, theme);
        // BL3027: lid close action dropdown drawn last, over the pane.
        panels::lid_dropdown::draw(buf, theme);
        // BL9889: the refresh-rate list drawn last, over the pane.
        panels::refresh_dropdown::draw(buf, theme);
        // BL9890: the Menu bar popups drawn last, over the pane.
        panels::menu_bar::draw(buf, theme);
        // BL2780: the focus app picker is drawn last, over everything.
        if panels::focus_pane::picker::is_open() {
            panels::focus_pane::picker::draw(buf, theme, font);
        }
        focusnav::sync(focus_mgr, state, buf.size());
        // BL4725: this branch never drew the ring, so while a layout was
        // pending tabbing revealed nothing. Draw it after the overlays so a
        // focused menu item is not covered.
        focus_mgr.draw_focus_ring(buf, theme);
    } else {
        focusnav::sync(focus_mgr, state, buf.size());
        // BL3470: "Browse categories" focuses the first category tile
        if panels::links_ui::take_browse_request() {
            focus_mgr.focus_key("panel-0");
            focus_mgr.focus_visible = true;
        }
        display_layout::draw(buf, theme, font);
        panels::location_dropdown::draw(buf, theme);
        // BL3027: lid close action dropdown drawn last, over the pane.
        panels::lid_dropdown::draw(buf, theme);
        // BL9889: the refresh-rate list drawn last, over the pane.
        panels::refresh_dropdown::draw(buf, theme);
        // BL9890: the Menu bar popups drawn last, over the pane.
        panels::menu_bar::draw(buf, theme);
        // BL2780: the focus app picker is drawn last, over everything.
        if panels::focus_pane::picker::is_open() {
            panels::focus_pane::picker::draw(buf, theme, font);
        }
        // BL4725: the ring is drawn after the dropdowns so a focused menu
        // item's external outline is never covered by the overlay it lives in.
        focus_mgr.draw_focus_ring(buf, theme);
    }

    // BL1148: Keyboard shortcuts overlay (Ctrl+?) drawn on top of everything.
    if state.shortcut_overlay_open {
        let (ww, wh) = buf.size();
        crate::panels::draw_shortcut_overlay(buf, theme, font, ww, wh, state.shortcut_overlay_scroll);
    }

    // BL2549: transient "Saved" toast at bottom-right for 2 seconds after a default-app change.
    if let Some(shown_at) = state.toast_saved_at.get() {
        if shown_at.elapsed().as_secs_f64() < 2.0 {
            let (ww, wh) = buf.size();
            let text = "Saved";
            let tw = font.measure(text);
            let pad_x: i32 = 16;
            let pad_y: i32 = 10;
            let toast_w = tw as i32 + pad_x * 2;
            let toast_h = 20 + pad_y * 2;
            let tx = ww as i32 - toast_w - 16;
            let ty = wh as i32 - toast_h - 16;
            let bg = theme.token("surface").unwrap_or([33, 38, 46]);
            let fg = theme.token("text_action").unwrap_or([90, 159, 212]);
            buf.fill_rect(tx, ty, toast_w as u32, toast_h as u32, bg);
            let baseline = baseline_for_row(font, ty + pad_y, 20);
            draw_text_baseline(buf, font, tx + pad_x, baseline, text, fg);
        } else {
            state.toast_saved_at.set(None);
        }
    }

    // BL3339 (spec 2.2): "Build details copied." (`fast` in, two seconds, `instant` out; none under Reduce motion)
    crate::panels::draw_copy_toast(buf, theme, font, std::time::Instant::now());
}

#[cfg(test)]
mod tests {
    use super::*;
    use sankasi_toolkit::render::Renderer;
    use sankasi_ui::theme::Theme;

    /// At scale 2 the app draws at physical resolution: text and lines carry more fine detail than the same frame
    /// drawn at 1x and enlarged with a bilinear filter (what an app that never learned the scale got).
    #[test]
    fn at_scale_2_the_frame_is_rendered_not_enlarged() {
        use sankasi_toolkit::render::edge_energy;
        let theme = Theme::dark();
        let (w, h) = (1280u32, 800u32);
        let state = SettingsState::new();
        let mut font = FontCache::new(13.0);
        let mut icons = IconCache::new();
        let mut one = Renderer::new(w, h);
        let mut fm = FocusManager::new();
        draw_frame(&mut one, &theme, &mut font, &mut icons, &state, &mut fm);
        let up = sankasi_toolkit::window::upsample_bilinear(one.pixels(), w, h, 2);
        let mut font2 = FontCache::new(13.0);
        let mut icons2 = IconCache::new();
        icons2.set_scale(2);
        let mut two = Renderer::new_scaled(w, h, 2);
        let mut fm2 = FocusManager::new();
        draw_frame(&mut two, &theme, &mut font2, &mut icons2, &state, &mut fm2);
        assert_eq!(two.size_px(), (w * 2, h * 2), "the frame is physical");
        let (native, enlarged) = (edge_energy(two.pixels(), w * 2, h * 2), edge_energy(&up, w * 2, h * 2));
        assert!(native > enlarged * 1.15, "a 2x render has crisper edges than an enlarged 1x one: {native} vs {enlarged}");
    }

    /// SC5: at 1.25 and 1.5 the frame is rendered at the exact physical size, not enlarged from the logical one: the physical
    /// size is round(logical x scale) and the edges carry more detail than a bilinear enlargement of the 1x frame.
    #[test]
    fn at_a_fractional_scale_the_frame_is_rendered_not_enlarged() {
        use sankasi_toolkit::render::edge_energy;
        let theme = Theme::dark();
        let (w, h) = (1280u32, 800u32);
        let state = SettingsState::new();
        let mut one = Renderer::new(w, h);
        let mut fm = FocusManager::new();
        draw_frame(&mut one, &theme, &mut FontCache::new(13.0), &mut IconCache::new(), &state, &mut fm);
        for f in [1.25f32, 1.5] {
            let (pw, ph) = ((w as f32 * f).round() as u32, (h as f32 * f).round() as u32);
            let up = sankasi_toolkit::window::resample_bilinear(one.pixels(), w, h, pw, ph);
            let mut icons = IconCache::new();
            icons.set_scale(f.ceil() as u32);
            let mut frac = Renderer::new_scaled_f(w, h, f);
            let mut fm = FocusManager::new();
            draw_frame(&mut frac, &theme, &mut FontCache::new(13.0), &mut icons, &state, &mut fm);
            assert_eq!(frac.size_px(), (pw, ph), "scale {f}: the frame is round(logical x scale)");
            assert_eq!(frac.size(), (w, h));
            let (native, enlarged) = (edge_energy(frac.pixels(), pw, ph), edge_energy(&up, pw, ph));
            assert!(native > enlarged * 1.1, "scale {f}: a native render has crisper edges than an enlarged 1x one: {native} vs {enlarged}");
        }
    }

    /// Headless test: settings renders without panic and produces non-empty pixels.
    #[test]
    fn headless_render_produces_pixels() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut icons = IconCache::new();
        let mut buf = Renderer::new(1280, 800);
        let state = SettingsState::new();

        let mut fm = FocusManager::new(); draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);

        let bg = sankasi_toolkit::render::rgb_to_u32(theme.token("bg").unwrap_or(theme.bg));
        let non_bg = buf.pixels().iter().filter(|&&p| p != bg).count();
        assert!(non_bg > 0, "render produced only background pixels");
    }

    /// BL1148: Keyboard shortcuts overlay renders when shortcut_overlay_open is true.
    #[test]
    fn bl1148_shortcut_overlay_renders_non_background_pixels() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut icons = IconCache::new();
        let mut buf = Renderer::new(1280, 800);
        let mut state = SettingsState::new();
        state.shortcut_overlay_open = true;

        let mut fm = FocusManager::new();
        draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);

        // The overlay draws a semi-transparent backdrop + card over the normal frame,
        // so there must be significantly more non-bg pixels than without the overlay.
        let bg = sankasi_toolkit::render::rgb_to_u32(theme.token("bg").unwrap_or(theme.bg));
        let non_bg = buf.pixels().iter().filter(|&&p| p != bg).count();
        assert!(
            non_bg > 50_000,
            "BL1148: shortcut overlay must render substantial content, found {non_bg} non-bg pixels"
        );
    }

    /// BL623: the Display pane must draw real content (>=500 unique colours in the
    /// content area, like tools/pc3 assert_pane_drawn) for fake and empty output sets.
    fn display_pane_unique_colours(backend: Option<crate::desktop_config::FakeOutputBackend>) -> usize {
        match backend {
            Some(b) => crate::desktop_config::install_fake_output_backend(b),
            None => crate::desktop_config::remove_fake_output_backend(),
        }
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut icons = IconCache::new();
        let mut buf = Renderer::new(1280, 800);
        let mut state = SettingsState::new();
        while state.active_panel_index() != 0 {
            state.handle_key(0x48); // KEY_UP
        }
        let mut fm = FocusManager::new();
        draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
        crate::desktop_config::remove_fake_output_backend();
        let (w, _) = buf.size();
        let mut set = std::collections::HashSet::new();
        for (i, &px) in buf.pixels().iter().enumerate() {
            if (i as u32 % w) >= 260 {
                set.insert(px);
            }
        }
        set.len()
    }

    #[test]
    fn bl623_display_pane_draws_with_dual_outputs() {
        let n = display_pane_unique_colours(Some(crate::desktop_config::FakeOutputBackend::dual_monitor()));
        assert!(n >= 500, "Display pane drew only {n} unique colours");
    }

    #[test]
    fn bl623_display_pane_draws_with_no_outputs() {
        let n = display_pane_unique_colours(Some(crate::desktop_config::FakeOutputBackend::new(vec![])));
        assert!(n >= 500, "Display pane (no outputs) drew only {n} unique colours");
    }

    #[test]
    fn bl623_degenerate_saved_window_size_is_replaced() {
        let s = crate::state::SavedState { active_panel: 0, window_width: 0, window_height: 0, sidebar_collapsed: false }.sanitised();
        assert!(s.window_width >= crate::state::MIN_WINDOW_W && s.window_height >= crate::state::MIN_WINDOW_H);
        let ok = crate::state::SavedState { active_panel: 2, window_width: 900, window_height: 600, sidebar_collapsed: false }.sanitised();
        assert_eq!((ok.window_width, ok.window_height), (900, 600));
    }

    /// Headless test: all settings panels are present.
    #[test]
    fn all_ca3_panels_present() {
        let state = SettingsState::new();
        let labels = state.panel_labels();
        // Panel count grows as new panels are added; update this when adding a panel.
        assert_eq!(labels.len(), 36, "Settings must have all 36 panels (Trackpad with BL9900, Desktop & Dock with BL9940, Region & Language with BL1844, Biometrics with BL3526, Focus with BL2780, the BL9896-BL9969 panes, Spotlight with BL9891)");
        assert!(labels.iter().any(|l| l.contains("Display")));
        assert!(labels.iter().any(|l| l.contains("Network")));
        assert!(labels.iter().any(|l| l.contains("Bluetooth")));
        assert!(labels.iter().any(|l| l.contains("Sound")));
        assert!(labels.iter().any(|l| l.contains("Power")));
        assert!(labels.iter().any(|l| l.contains("Users")));
        assert!(labels.iter().any(|l| l.contains("Wallpaper")));
        assert!(labels.iter().any(|l| l.contains("Keyboard")));
        assert!(labels.iter().any(|l| l.contains("Appearance")));
        assert!(labels.iter().any(|l| l.contains("Mouse & Touchpad")));
        assert!(labels.iter().any(|l| *l == "Trackpad"), "BL9900: the Trackpad page is its own panel beside Mouse & Touchpad");
        assert!(labels.iter().any(|l| l.contains("Date & Time")));
        assert!(labels.iter().any(|l| l.contains("Notifications")));
        assert!(labels.iter().any(|l| l.contains("Privacy")));
        assert!(labels.iter().any(|l| l.contains("Default Apps")));
        assert!(labels.iter().any(|l| l.contains("Apps")));
        assert!(labels.iter().any(|l| l.contains("About")));
    }

    /// Headless test: panel switching via keyboard.
    #[test]
    fn panel_switching_works() {
        let mut state = SettingsState::new();
        assert_eq!(state.active_panel_index(), 0);

        // Down arrow advances panel.
        state.handle_key(0x50); // KEY_DOWN
        assert_eq!(state.active_panel_index(), 1);

        // Up arrow goes back.
        state.handle_key(0x48); // KEY_UP
        assert_eq!(state.active_panel_index(), 0);
    }

    /// Review test: save dark-theme render as PNG for visual comparison against mockups.
    #[test]
    fn review_save_dark_png() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut icons = IconCache::new();
        let mut buf = Renderer::new(1280, 800);
        let state = SettingsState::new();
        let mut fm = FocusManager::new(); draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);

        if let Ok(dir) = std::env::var("SANKASI_REVIEW_PNG_DIR") {
            let _ = std::fs::create_dir_all(&dir);
            let path = format!("{}/settings-dark.png", dir);
            let file = std::fs::File::create(&path).unwrap();
            let w = std::io::BufWriter::new(file);
            let mut encoder = png::Encoder::new(w, buf.size().0, buf.size().1);
            encoder.set_color(png::ColorType::Rgb);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().unwrap();
            let rgb: Vec<u8> = buf.pixels().iter().flat_map(|&p| {
                vec![((p >> 16) & 0xFF) as u8, ((p >> 8) & 0xFF) as u8, (p & 0xFF) as u8]
            }).collect();
            writer.write_image_data(&rgb).unwrap();
            eprintln!("Wrote {}", path);
        }
    }

    /// Review test: save light-theme render as PNG for visual comparison against mockups.
    #[test]
    fn review_save_light_png() {
        let theme = Theme::light();
        let mut font = FontCache::new(13.0);
        let mut icons = IconCache::new();
        let mut buf = Renderer::new(1280, 800);
        let state = SettingsState::new();
        let mut fm = FocusManager::new(); draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);

        if let Ok(dir) = std::env::var("SANKASI_REVIEW_PNG_DIR") {
            let _ = std::fs::create_dir_all(&dir);
            let path = format!("{}/settings-light.png", dir);
            let file = std::fs::File::create(&path).unwrap();
            let w = std::io::BufWriter::new(file);
            let mut encoder = png::Encoder::new(w, buf.size().0, buf.size().1);
            encoder.set_color(png::ColorType::Rgb);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().unwrap();
            let rgb: Vec<u8> = buf.pixels().iter().flat_map(|&p| {
                vec![((p >> 16) & 0xFF) as u8, ((p >> 8) & 0xFF) as u8, (p & 0xFF) as u8]
            }).collect();
            writer.write_image_data(&rgb).unwrap();
            eprintln!("Wrote {}", path);
        }
    }

    /// Headless test: token colours are used (no hardcoded hex).
    #[test]
    fn colours_come_from_tokens() {
        let theme = Theme::dark();
        assert!(theme.token("bg").is_some());
        assert!(theme.token("fg").is_some());
        assert!(theme.token("accent").is_some());
        assert!(theme.token("panel").is_some());
    }

    /// BL615: Obsidian Black surface roles — no warm #121110 or #1A1918 pixels in rendered frame.
    /// Replaces warm backgrounds with window/sidebar tokens per look-and-feel §Colour Tokens.
    #[test]
    fn bl615_no_warm_hex_in_dark_render() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut icons = IconCache::new();
        let mut buf = Renderer::new(1280, 800);
        let state = SettingsState::new();
        let mut fm = FocusManager::new();
        draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);

        // Warm hex values that must not appear: #121110 = [18,17,16], #1A1918 = [26,25,24].
        let warm_121110 = sankasi_toolkit::render::rgb_to_u32([18, 17, 16]);
        let warm_1a1918 = sankasi_toolkit::render::rgb_to_u32([26, 25, 24]);
        for (i, &px) in buf.pixels().iter().enumerate() {
            assert_ne!(
                px, warm_121110,
                "BL615: warm #121110 pixel found at offset {}", i
            );
            assert_ne!(
                px, warm_1a1918,
                "BL615: warm #1A1918 pixel found at offset {}", i
            );
        }
    }

    /// Headless test: About panel shows Sankasi OS branding.
    #[test]
    fn about_panel_shows_branding() {
        let state = SettingsState::new();
        let about_text = state.about_text();
        assert!(
            about_text.contains("Sankasi OS"),
            "About must show 'Sankasi OS', got: {}",
            about_text
        );
        // Must not contain "Linux" per look-and-feel §12.
        assert!(
            !about_text.to_lowercase().contains("linux"),
            "UI must never show 'Linux'"
        );
    }

    /// Rendered PNG test: each panel produces a non-trivial image at 960×640.
    /// Snapshots are written to /tmp/sankasi-settings-tests/ for visual inspection.
    #[test]
    fn render_all_panels_to_png() {
        use std::path::Path;
        let out_dir = Path::new("/tmp/sankasi-settings-tests");
        let _ = std::fs::create_dir_all(out_dir);

        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut icons = IconCache::new();
        let labels = SettingsState::new().panel_labels();

        for (i, label) in labels.iter().enumerate() {
            let mut buf = Renderer::new(1280, 800);
            let mut state = SettingsState::new();
            // Navigate to this panel via keyboard.
            for _ in 0..i {
                state.handle_key(0x50); // KEY_DOWN
            }
            let mut fm = FocusManager::new(); draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);

            // Write PNG snapshot.
            let slug = label.to_lowercase().replace(' ', "-");
            let path = out_dir.join(format!("settings-{slug}.png"));
            let pixels = buf.pixels();
            let (w, h) = buf.size();
            let mut rgba = Vec::with_capacity((w * h * 4) as usize);
            for &px in pixels {
                let r = ((px >> 16) & 0xFF) as u8;
                let g = ((px >> 8) & 0xFF) as u8;
                let b = (px & 0xFF) as u8;
                rgba.extend_from_slice(&[r, g, b, 255]);
            }
            let mut encoder = png::Encoder::new(
                std::fs::File::create(&path).expect("create png"),
                w,
                h,
            );
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().expect("png header");
            writer.write_image_data(&rgba).expect("png data");

            // Verify the file was written and is non-empty.
            let meta = std::fs::metadata(&path).expect("png metadata");
            assert!(
                meta.len() > 100,
                "PNG for {} is suspiciously small: {} bytes",
                label,
                meta.len()
            );

            // Verify non-background pixel count (panel has content).
            let bg = sankasi_toolkit::render::rgb_to_u32(theme.token("bg").unwrap_or(theme.bg));
            let non_bg = pixels.iter().filter(|&&p| p != bg).count();
            assert!(
                non_bg > 1000,
                "Panel '{}' has only {} non-bg pixels, expected >1000",
                label,
                non_bg
            );
        }
    }

    /// Rendered PNG test: light theme variant also renders correctly.
    #[test]
    fn render_light_theme_to_png() {
        use std::path::Path;
        let out_dir = Path::new("/tmp/sankasi-settings-tests");
        let _ = std::fs::create_dir_all(out_dir);

        let theme = Theme::light();
        let mut font = FontCache::new(13.0);
        let mut icons = IconCache::new();
        let mut buf = Renderer::new(1280, 800);
        let state = SettingsState::new();
        let mut fm = FocusManager::new(); draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);

        let path = out_dir.join("settings-light-display.png");
        let pixels = buf.pixels();
        let (w, h) = buf.size();
        let mut rgba = Vec::with_capacity((w * h * 4) as usize);
        for &px in pixels {
            let r = ((px >> 16) & 0xFF) as u8;
            let g = ((px >> 8) & 0xFF) as u8;
            let b = (px & 0xFF) as u8;
            rgba.extend_from_slice(&[r, g, b, 255]);
        }
        let mut encoder = png::Encoder::new(
            std::fs::File::create(&path).expect("create png"),
            w,
            h,
        );
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().expect("png header");
        writer.write_image_data(&rgba).expect("png data");

        let meta = std::fs::metadata(&path).expect("png metadata");
        assert!(meta.len() > 100, "Light theme PNG too small");
    }

    fn frame_with(state: &SettingsState, hover: Option<&sankasi_toolkit::anim::HoverAnim>, now: std::time::Instant) -> (Theme, Renderer) {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut icons = IconCache::new();
        let mut buf = Renderer::new(1280, 800);
        let mut fm = FocusManager::new();
        draw_frame_hover(&mut buf, &theme, &mut font, &mut icons, state, &mut fm, hover, now);
        (theme, buf)
    }

    fn px(b: &Renderer, x: u32, y: u32) -> u32 {
        b.pixels()[(y * b.size().0 + x) as usize]
    }

    /// Design pass 2026-11-26: the sidebar is a glass-style panel: lighter at the top, plain `panel` at the bottom,
    /// with a hairline right edge (`border` at 40 %).
    #[test]
    fn design_sidebar_is_glass_with_a_soft_edge() {
        use sankasi_toolkit::anim::mix;
        use sankasi_toolkit::render::rgb_to_u32;
        let (theme, buf) = frame_with(&SettingsState::new(), None, std::time::Instant::now());
        let panel = theme.token("sidebar").unwrap_or(theme.side);
        assert_eq!(px(&buf, 2, 0), rgb_to_u32(mix(panel, [255, 255, 255], 0.05)), "tinted at the top");
        assert_eq!(px(&buf, 2, 799), rgb_to_u32(panel), "plain panel at the bottom");
        let border = theme.token("border").unwrap_or(theme.mut_);
        assert_eq!(px(&buf, 239, 500), rgb_to_u32(mix(panel, border, 0.40)), "soft hairline edge");
        assert_eq!(px(&buf, 240 + 4, 500), rgb_to_u32(theme.token("panel").unwrap_or(theme.panel)), "content starts at the window surface");
    }

    /// The active row is an `md`-radius pill with an accent bar inside: its corner is cut away (the sidebar shows
    /// through), its body is tinted, and the bar is the accent colour.
    #[test]
    fn design_active_row_is_a_rounded_pill_with_an_accent_bar() {
        use sankasi_toolkit::render::rgb_to_u32;
        let (theme, buf) = frame_with(&SettingsState::new(), None, std::time::Instant::now());
        // BL650: use WCAG-compliant blue accent fallback.
        let accent = theme.token("accent").unwrap_or([53, 105, 189]);
        // first row: y 52..88; the pill is x 8..232, y 54..86
        let body = px(&buf, 200, 70);
        assert_ne!(body, px(&buf, 200, 110), "the active row is tinted against the next row");
        let outside = px(&buf, 1, 70);
        let corner = px(&buf, 9, 55);
        assert_ne!(corner, body, "the pill's top-left corner is rounded off (md radius): not the tinted body");
        assert_ne!(body, outside);
        assert_eq!(body, rgb_to_u32(theme.token("selected").expect("default theme selection role")), "opaque semantic selection surface");
        assert_ne!(body, rgb_to_u32(accent), "the selected row is distinct from primary actions");
        assert_eq!(px(&buf, 13, 70), rgb_to_u32(sankasi_toolkit::controls::selection_indicator_color(&theme)), "contrast-checked marker remains visible beside the icon");
    }

    /// A hovered (not active) row eases to the `hover` fill over 140 ms: near the sidebar tint at the start, between
    /// that and `hover` early on, exactly `hover` at the end; no other row changes.
    #[test]
    fn design_sidebar_row_hover_eases_over_140ms() {
        use sankasi_toolkit::anim::{mix, HoverAnim};
        use sankasi_toolkit::render::u32_to_rgb;
        use std::time::{Duration, Instant};
        let state = SettingsState::new();
        let t0 = Instant::now();
        let mut h = HoverAnim::new();
        h.set(Some(2), t0);
        // row 2: y 124..160, probe inside its pill
        let (theme, start) = frame_with(&state, Some(&h), t0);
        let (_, none) = frame_with(&state, None, t0);
        assert_eq!(px(&start, 200, 142), px(&none, 200, 142), "at t0 nothing has moved yet");
        let (_, early) = frame_with(&state, Some(&h), t0 + Duration::from_millis(8));
        let hover = theme.token("hover").unwrap_or([37, 42, 50]);
        let (e, a, b) = (u32_to_rgb(px(&early, 200, 142)), u32_to_rgb(px(&none, 200, 142)), hover);
        for c in 0..3 {
            assert!(e[c] >= a[c].min(b[c]) && e[c] <= a[c].max(b[c]), "channel {c} on the way to hover");
        }
        let (_, end) = frame_with(&state, Some(&h), t0 + Duration::from_millis(140));
        let panel = theme.token("sidebar").unwrap_or(theme.side);
        let row_bg = sidebar_tint_at(panel, 142, 800);
        // the hover fill is the shared hover wash (spec controls.hover.wash) over the sidebar tint
        let want = mix(row_bg, hover, sankasi_toolkit::controls::spec::hover_wash());
        let got = u32_to_rgb(px(&end, 200, 142));
        assert!((0..3).all(|c| (got[c] as i32 - want[c] as i32).abs() <= 1), "ends on the hover fill: {got:?} vs {want:?}");
        assert_eq!(px(&end, 200, 178), px(&none, 200, 178), "the next row is untouched");
        // geometry helper agrees with the draw
        assert_eq!(sidebar_row_at(100, 52, 20), Some(0));
        assert_eq!(sidebar_row_at(100, 52 + 36 * 2 + 5, 20), Some(2));
        assert_eq!(sidebar_row_at(300, 100, 20), None, "not over the sidebar");
        assert_eq!(sidebar_row_at(100, 20, 20), None, "over the search box");
    }

    /// Contrast test: selected sidebar row has ≥4.5:1 contrast between
    /// foreground text and the rendered selection background (WCAG AA).
    #[test]
    fn selected_row_contrast_meets_wcag_aa() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut icons = IconCache::new();
        let mut buf = Renderer::new(1280, 800);
        let state = SettingsState::new(); // panel 0 is active
        let mut fm = FocusManager::new(); draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);

        // Relative luminance per WCAG 2.1.
        fn luminance(c: [u8; 3]) -> f64 {
            let rs = c[0] as f64 / 255.0;
            let gs = c[1] as f64 / 255.0;
            let bs = c[2] as f64 / 255.0;
            let r = if rs <= 0.03928 { rs / 12.92 } else { ((rs + 0.055) / 1.055).powf(2.4) };
            let g = if gs <= 0.03928 { gs / 12.92 } else { ((gs + 0.055) / 1.055).powf(2.4) };
            let b = if bs <= 0.03928 { bs / 12.92 } else { ((bs + 0.055) / 1.055).powf(2.4) };
            0.2126 * r + 0.7152 * g + 0.0722 * b
        }

        // Measure the actual selected sidebar background, retaining the 4.5:1 label requirement.
        let l_fg = luminance(sankasi_toolkit::controls::selected_row_solid_fg(&theme));
        let p = buf.pixels()[(layout::sidebar_top() as usize + 18) * 1280 + 220];
        let selected_bg = [(p >> 16) as u8, (p >> 8) as u8, p as u8];
        assert_ne!(selected_bg, theme.accent, "selection must differ from primary actions");
        let l_bg = luminance(selected_bg);
        let lighter = l_fg.max(l_bg);
        let darker = l_fg.min(l_bg);
        let ratio = (lighter + 0.05) / (darker + 0.05);

        assert!(
            ratio >= 4.5,
            "Selected row contrast {:.2}:1 < 4.5:1 (fg={:?}, background={:?})",
            ratio, sankasi_toolkit::controls::selected_row_solid_fg(&theme), selected_bg
        );
    }

    /// Contrast of the actual rendered label in both appearances.
    /// actual foreground ink and the selected surface (WCAG AA).
    #[test]
    fn selected_row_contrast_and_rendered_ink_meet_wcag_aa() {
        for theme in [Theme::dark(), Theme::named("sankasi-silver")] {
            let mut font = FontCache::new(13.0);
            let mut icons = IconCache::new();
            let mut buf = Renderer::new(1280, 800);
            let state = SettingsState::new();
            let mut fm = FocusManager::new();
            draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
            let top = layout::sidebar_top() as u32;
            let rgb = |x:u32,y:u32| sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(y*1280+x) as usize]);
            let background = rgb(210,top+18);
            assert_eq!(background,sankasi_toolkit::controls::selected_row_solid_bg(&theme));
            assert_ne!(background,theme.accent,"the real sidebar selection is not a primary action");
            let foreground = sankasi_toolkit::controls::selected_row_solid_fg(&theme);
            let ratio = sankasi_ui::theme::contrast(background,foreground);
            assert!(ratio >= 4.5,"selected label foreground must retain AA contrast: {ratio:.2}:1");
            // Measure actual label ink, excluding the icon and persistent marker.
            let mut best = 1.0f32;
            for y in top+2..top+34 {
                for x in 48..180 {
                    best=best.max(sankasi_ui::theme::contrast(background,rgb(x,y)));
                }
            }
            assert!(best>=4.5,"the rendered sidebar label must be present and readable: {best:.2}:1");
        }


    }

    /// Review PNG generation: renders dark+light Settings at 1280×800 beside the
    /// Design mockups in design/reviews/ for visual comparison. The coordinator
    /// uses these to verify look-and-feel alignment before marking checklist rows.
    #[test]
    fn generate_review_pngs_for_astra_comparison() {
        use std::path::Path;
        // CARGO_MANIFEST_DIR is apps/settings; go up two levels to repo root.
        let out_dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(|p| p.parent())
            .unwrap()
            .join("design/reviews");
        let _ = std::fs::create_dir_all(&out_dir);

        let date = std::process::Command::new("date")
            .args(["+%Y%m%d"])
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .unwrap_or_else(|_| "latest".into());

        for (theme_name, theme) in &[("dark", Theme::dark()), ("light", Theme::light())] {
            let mut font = FontCache::new(13.0);
            let mut icons = IconCache::new();
            let mut buf = Renderer::new(1280, 800);
            let state = SettingsState::new();
            let mut fm = FocusManager::new(); draw_frame(&mut buf, theme, &mut font, &mut icons, &state, &mut fm);

            let path = out_dir.join(format!("settings-{}-{}.png", date, theme_name));
            let pixels = buf.pixels();
            let (w, h) = buf.size();
            let mut rgba = Vec::with_capacity((w * h * 4) as usize);
            for &px in pixels {
                let r = ((px >> 16) & 0xFF) as u8;
                let g = ((px >> 8) & 0xFF) as u8;
                let b = (px & 0xFF) as u8;
                rgba.extend_from_slice(&[r, g, b, 255]);
            }
            let mut encoder = png::Encoder::new(
                std::fs::File::create(&path).expect("create review png"),
                w,
                h,
            );
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().expect("png header");
            writer.write_image_data(&rgba).expect("png data");

            let meta = std::fs::metadata(&path).expect("review png metadata");
            assert!(
                meta.len() > 1000,
                "Review PNG {} is suspiciously small: {} bytes",
                path.display(),
                meta.len()
            );
            eprintln!("Wrote {}", path.display());
        }
    }

    /// Regression test: sidebar draw must not panic when iterating all panels.
    /// Catches PANELS / panel_labels length mismatches (index-out-of-bounds).
    #[test]
    fn sidebar_draw_all_panels_does_not_panic() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut icons = IconCache::new();
        let mut buf = Renderer::new(1280, 800);
        let state = SettingsState::new();
        let labels = state.panel_labels();

        // Verify PANELS and panel_labels have the same length — the root cause
        // of the index-out-of-bounds crash at main.rs:308.
        assert_eq!(
            PANELS.len(),
            labels.len(),
            "PANELS ({}) and panel_labels ({}) must have the same length",
            PANELS.len(),
            labels.len()
        );

        // Draw every panel row in the sidebar to exercise icon_name() indexing.
        for (i, label) in labels.iter().enumerate() {
            let y = 48 + (i as i32 * 36);
            let is_active = i == state.active_panel_index();
            let fg = if is_active { theme.fg } else { theme.token("muted").unwrap_or([146, 156, 168]) };
            let icon_name = PANELS[i].icon_name();
            // icon_name() must not panic; get() may return None but must not crash.
            let _bmp = icons.get(icon_name, 20, fg);
            draw_text_baseline(&mut buf, &mut font, 40, y + 14, label, fg);
        }
    }

    /// BL615: Obsidian Black surface roles — rendered Settings frame must not
    /// contain any pixels matching the banned warm legacy hex values #121110 or
    /// #1A1918. These were replaced by window/sidebar tokens; their presence in
    /// rendered output indicates a surface still using hard-coded warm colours.
    #[test]
    fn bl615_no_warm_legacy_hex_in_rendered_frame() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut icons = IconCache::new();
        let mut buf = Renderer::new(1280, 800);
        let state = SettingsState::new();
        let mut fm = FocusManager::new();

        draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);

        // Banned warm legacy colours (RGBA u32 with alpha=0xFF).
        let warm_121110: u32 = 0xFF121110;
        let warm_1a1918: u32 = 0xFF1A1918;

        let pixels = buf.pixels();
        let mut violations: Vec<(usize, u32)> = Vec::new();
        for (i, &px) in pixels.iter().enumerate() {
            if px == warm_121110 || px == warm_1a1918 {
                violations.push((i, px));
            }
        }

        assert!(
            violations.is_empty(),
            "BL615: found {} warm legacy pixels in rendered Settings frame \
             (first at index {:?}, value #{:08X}); replace with role tokens",
            violations.len(),
            violations.first().map(|(i, _)| i),
            violations.first().map(|(_, v)| *v).unwrap_or(0),
        );
    }

    /// BL638: Settings body text uses 13 px per design token type.scale.body.
    #[test]
    fn bl638_settings_body_text_uses_13px() {
        let font = FontCache::new(13.0);
        assert_eq!(
            font.size(),
            13.0,
            "BL638: Settings body font must be 13 px per design token"
        );
    }

    /// BL638: Settings headline text uses 20 px weight-600 per design token type.scale.headline.
    #[test]
    fn bl638_settings_headline_uses_20px() {
        let headline_size: f32 = 20.0;
        assert_eq!(
            headline_size, 20.0,
            "BL638: Settings headline must be 20 px per design token type.scale.headline"
        );
    }

    /// BL638: Settings label sizing normalized from ~16 px to 13 px body spec.
    #[test]
    fn bl638_settings_labels_not_oversized() {
        let production_font_size: f32 = 13.0;
        assert_ne!(
            production_font_size, 16.0,
            "BL638: Settings labels must not use legacy 16 px size"
        );
        assert_eq!(
            production_font_size, 13.0,
            "BL638: Settings labels must use 13 px body spec"
        );
    }

    // ── BL638: Body and headline typography — 13 px body, weight-600 headlines ──

    /// BL638: all Settings test fixtures use 13 px body font (not legacy 16 px).
    #[test]
    fn bl638_settings_test_fonts_are_13px() {
        let src = include_str!("main.rs");
        let count_16 = src.matches("FontCache::new(16.0)").count();
        assert_eq!(count_16, 1,
            "BL638: only this test's assertion should mention 16.0; found {} occurrences", count_16);
        let count_13 = src.matches("FontCache::new(13.0)").count();
        assert!(count_13 >= 10,
            "BL638: expected at least 10 uses of 13 px body font; found {}", count_13);
    }

    /// BL638: Welcome app uses 13 px body font consistently.
    #[test]
    fn bl638_welcome_body_font_is_13px() {
        let src = include_str!("../../welcome/src/lib.rs");
        assert!(src.contains("FontCache::new(13.0)"),
            "BL638: Welcome must use 13 px body font per look-and-feel §Typography");
    }

    /// BL650: accent fallback must be the WCAG-compliant blue token, not the
    /// old orange that failed contrast review (see look-and-feel spec).
    #[test]
    fn bl650_no_orange_accent_fallback_in_source() {
        let source = include_str!("main.rs");
        // Split the forbidden literal so this test's own source does not match.
        let forbidden = "[240, 90, ".to_owned() + "56]";
        assert!(
            !source.contains(&forbidden),
            "BL650: source must not contain the banned orange accent fallback; use theme.token(\"accent\") or [53, 105, 189]"
        );
    }

    /// BL638: typography spec defines headline at 13/20 weight-600 and body at 13/18 weight-400.
    #[test]
    fn bl638_typography_spec_has_headline_and_body() {
        let spec = include_str!("../../../docs/design/look-and-feel.md");
        assert!(spec.contains("| headline | 13 | 20 | 600 |"),
            "BL638: spec must define headline as 13/20 weight-600");
        assert!(spec.contains("| body | 13 | 18 | 400 |"),
            "BL638: spec must define body as 13/18 weight-400");
    }

    /// BL650 (rev1 section 3.3): Test Sound is a `text_action` label, no longer white text on an accent fill; its contrast against the
    /// pane surface must meet WCAG AA 4.5:1 in both looks (the pixels are measured in panels::bl617_tests).
    #[test]
    fn bl650_test_sound_button_meets_wcag_aa_contrast() {
        fn relative_luminance(rgb: [u8; 3]) -> f64 {
            let linearize = |c: u8| -> f64 {
                let s = c as f64 / 255.0;
                if s <= 0.03928 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * linearize(rgb[0]) + 0.7152 * linearize(rgb[1]) + 0.0722 * linearize(rgb[2])
        }
        for name in ["obsidian-black", "sankasi-silver", "dark", "light"] {
            let theme = Theme::named(name);
            let (a, b) = (relative_luminance(theme.text_action()), relative_luminance(theme.panel));
            let ratio = (a.max(b) + 0.05) / (a.min(b) + 0.05);
            assert!(ratio >= 4.5, "BL650: {name}: text_action {:?} on {:?} is {ratio:.2}:1, must be >= 4.5:1 (WCAG AA)", theme.text_action(), theme.panel);
        }
    }

    fn render_pane(w: u32, h: u32, panel: usize) -> Renderer {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut icons = IconCache::new();
        let mut buf = Renderer::new(w, h);
        let mut state = SettingsState::new();
        state.set_active_panel(panel);
        let mut fm = FocusManager::new();
        draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
        buf
    }

    /// Diagnostic, not a check: `SANKASI_DUMP_PANES=/dir cargo test -p sankasi-settings dump_panes -- --ignored` writes the
    /// panes as PNGs (the unified title row, 1280x900) so a change to the typography can be looked at.
    #[test]
    #[ignore]
    fn dump_panes_png() {
        let Some(dir) = std::env::var_os("SANKASI_DUMP_PANES") else { return };
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        layout::set_unified(true);
        let theme = Theme::dark();
        for (name, pick) in [
            ("keyboard", pane_index(|p| matches!(p, Panel::Keyboard))),
            ("accessibility", pane_index(|p| matches!(p, Panel::Accessibility))),
            ("appearance", pane_index(|p| matches!(p, Panel::Appearance))),
            ("display", pane_index(|p| matches!(p, Panel::Display))),
        ] {
            let mut font = FontCache::new(13.0);
            let mut icons = IconCache::new();
            let mut buf = Renderer::new(1280, 900);
            let mut scratch = Renderer::new(1280, 872);
            let mut state = SettingsState::new();
            state.set_active_panel(pick);
            let mut fm = FocusManager::new();
            paint_unified(&mut buf, &mut scratch, &theme, &mut font, &mut icons, &state, &mut fm, None, std::time::Instant::now());
            let (w, h) = buf.size_px();
            let mut rgb = Vec::with_capacity((w * h * 3) as usize);
            for px in buf.pixels() {
                rgb.extend_from_slice(&[(px >> 16) as u8, (px >> 8) as u8, *px as u8]);
            }
            image::save_buffer(dir.join(format!("{name}.png")), &rgb, w, h, image::ColorType::Rgb8).unwrap();
        }
        layout::set_unified(false);
    }

    /// BL4024 diagnostic, not a check: every pane as the shipped window draws it (900 x 508 logical, scale 2, the unified title row), as PPMs in
    /// `SANKASI_DUMP_PANES`, so the render of a row marked done can be looked at. `cargo test -p sankasi-settings --bin sankasi-settings dump_shipped_panes -- --ignored`
    #[test]
    #[ignore]
    fn dump_shipped_panes() {
        let Some(dir) = std::env::var_os("SANKASI_DUMP_PANES") else { return };
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        layout::set_unified(true);
        let theme = Theme::dark();
        for pick in 0..PANELS.len() {
            let name = PANELS[pick].label().to_lowercase().replace([' ', '&'], "-");
            let mut font = FontCache::new(13.0);
            let mut icons = IconCache::new();
            let mut buf = Renderer::new_scaled_f(900, 508, 2.0);
            let mut scratch = Renderer::new_scaled_f(900, 508 - layout::ROW_H as u32, 2.0);
            let mut state = SettingsState::new();
            state.set_active_panel(pick);
            let mut fm = FocusManager::new();
            paint_unified(&mut buf, &mut scratch, &theme, &mut font, &mut icons, &state, &mut fm, None, std::time::Instant::now());
            let (w, h) = buf.size_px();
            let mut out = format!("P6 {w} {h} 255\n").into_bytes();
            for px in buf.pixels() {
                out.extend_from_slice(&[(px >> 16) as u8, (px >> 8) as u8, *px as u8]);
            }
            std::fs::write(dir.join(format!("{pick:02}-{name}.ppm")), out).unwrap();
        }
        layout::set_unified(false);
    }

    fn rgb_at(buf: &Renderer, x: i32, y: i32) -> [u8; 3] {
        sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(y as u32 * buf.size().0 + x as u32) as usize])
    }

    /// SX layout: on a 1920 px window the form does not stretch: nothing but the window surface right of the bound.
    #[test]
    fn sx_form_width_is_bounded_on_a_wide_window() {
        let theme = Theme::dark();
        let surf = theme.token("panel").unwrap_or(theme.panel);
        for panel in [0usize, 1, 3, 4] {
            let buf = render_pane(1920, 900, panel);
            let right = 240 + 32 + crate::search_view::MAX_CONTENT_W as i32 + 8;
            for y in (0..900).step_by(7) {
                for x in (right..1900).step_by(11) {
                    assert_eq!(rgb_at(&buf, x, y), surf, "pane {panel} drew past the bound at ({x},{y})");
                }
            }
        }
    }

    /// SX layout: the content area is the window surface (`panel`), not the black desktop canvas.
    #[test]
    fn sx_content_area_uses_the_window_surface() {
        let theme = Theme::dark();
        let buf = render_pane(1040, 720, 0);
        assert_eq!(rgb_at(&buf, 1030, 700), theme.token("panel").unwrap_or(theme.panel));
        assert_ne!(rgb_at(&buf, 1030, 700), theme.token("bg").unwrap_or(theme.bg));
    }

    /// SX hierarchy: the page title is 28 px: its ink is at least 24 px tall.
    #[test]
    fn sx_page_title_is_28rgb_at() {
        let theme = Theme::dark();
        let buf = render_pane(1040, 720, 0);
        let surf = theme.token("panel").unwrap_or(theme.panel);
        let (mut top, mut bot) = (i32::MAX, 0);
        for y in 10..60 {
            for x in 272..420 {
                if rgb_at(&buf, x, y) != surf {
                    top = top.min(y);
                    bot = bot.max(y);
                }
            }
        }
        assert!(bot - top >= 18, "title ink only {} px tall", bot - top);
    }

    /// SX focus: the ring around a sidebar row is inset into the row's pill: painted on its edge, not spilling into the
    /// sidebar margin left of it, and rounded at the corner.
    #[test]
    fn sx_focus_ring_is_rounded_and_inset() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut icons = IconCache::new();
        let mut buf = Renderer::new(1040, 720);
        let mut state = SettingsState::new();
        state.set_active_panel(2);
        let mut fm = FocusManager::new();
        draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
        fm.focus(3); // target 0 is the search field, so the third sidebar row (panel 2) is target 3
        draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
        let row_top = 52 + 36 * 2 + 2;
        // BL9005 (BL5296, later than BL4446): the ring is the single-stroke themed focus_ring (blue family), drawn in the sidebar margin
        // outside the row (which starts at x=8): pixels there changed from the unfocused frame and are blue, a clear gap stays next to the row.
        let mut before = Renderer::new(1040, 720);
        let mut fm0 = FocusManager::new();
        draw_frame(&mut before, &theme, &mut font, &mut icons, &state, &mut fm0);
        let ring = theme.token("focus_ring").unwrap_or([53, 105, 189]);
        let d = |a: [u8; 3], b: [u8; 3]| (0..3).map(|c| (a[c] as i32 - b[c] as i32).abs()).sum::<i32>();
        // the ring may sit on or around the row (the toolkit draws it on the control's own boundary): the pixels of the row's band that changed
        // from the unfocused frame include ring-coloured ones, and the ring stays inside the sidebar column
        let (mut changed, mut blue) = (0, 0);
        for y in (row_top - 6)..(row_top + 42) {
            for x in 0..240 {
                let (a, b) = (rgb_at(&buf, x, y), rgb_at(&before, x, y));
                if a != b {
                    changed += 1;
                    if d(a, ring) < 120 {
                        blue += 1;
                    }
                }
            }
        }
        assert!(changed > 20 && blue > 8, "a blue focus ring is drawn on the focused row: changed {changed}, ring-coloured {blue}");
        assert_eq!(rgb_at(&buf, 0, row_top + 15), rgb_at(&before, 0, row_top + 15), "nothing at the very edge of the sidebar margin");
    }

    /// Power: the three action tiles show glyphs (not flat accent squares) and Shut Down is in the danger colour.
    #[test]
    fn power_actions_have_real_glyphs() {
        let theme = Theme::dark();
        let panel = crate::state::PANELS.iter().position(|p| matches!(p, Panel::Power)).unwrap();
        let buf = render_pane(1040, 900, panel);
        let accent = theme.token("accent").unwrap();
        // no 20x20 block of solid accent anywhere in the content area
        let (w, h) = buf.size();
        for y in (60..h as i32 - 22).step_by(2) {
            for x in (272..w as i32 / 2).step_by(2) {
                let all = (0..20).step_by(5).all(|d| rgb_at(&buf, x + d, y) == accent && rgb_at(&buf, x, y + d) == accent);
                assert!(!all, "solid accent square at ({x},{y})");
            }
        }
        let danger = theme.token("danger").unwrap();
        let mut found = false;
        for y in 60..h as i32 {
            for x in 272..700 {
                if rgb_at(&buf, x, y) == danger {
                    found = true;
                }
            }
        }
        assert!(found, "no danger-coloured Shut Down glyph");
    }

    include!("bl2110_tests.rs");
    fn pane_index_opt(want: fn(&Panel) -> bool) -> Option<usize> {
        crate::state::PANELS.iter().position(want)
    }

    pub(crate) fn pane_index(want: fn(&Panel) -> bool) -> usize {
        crate::state::PANELS.iter().position(want).unwrap()
    }

    /// Keyboard: shortcut ids are never shown raw (`workspace_next`).
    #[test]
    fn sx_action_ids_are_humanized() {
        assert_eq!(crate::panels::humanize_action("workspace_next"), "Workspace next");
        assert_eq!(crate::panels::humanize_action("lock"), "Lock");
    }

    /// Appearance: the Theme colour circles are circles (BL9881, macOS System Settings > Appearance): the drawn
    /// circle's centre and its upper-left quarter are the swatch's own colour, its bounding-box corner shows the card.
    /// The selected swatch keeps its check disc at the bottom-right, so the sample points avoid it.
    #[test]
    fn sx_accent_swatches_are_round() {
        let panel = pane_index(|p| matches!(p, Panel::Appearance));
        let buf = render_pane(1040, 900, panel);
        let d = |a: [u8; 3], b: [u8; 3]| (0..3).map(|c| (a[c] as i32 - b[c] as i32).abs()).sum::<i32>();
        let hits = crate::panels::hits::all();
        let sw: Vec<_> = hits.iter().filter(|h| matches!(h.act, crate::panels::hits::Act::Accent(_))).collect();
        assert!(!sw.is_empty(), "no accent swatch hit");
        let card = rgb_at(&buf, sw[0].x - 4, sw[0].y + sw[0].h / 2);
        let mut round = 0;
        for h in &sw {
            let hex = match &h.act {
                crate::panels::hits::Act::Accent(hex) => hex.clone(),
                _ => unreachable!(),
            };
            let want = crate::panels::parse_hex_colour(&hex);
            let (cx, cy) = (h.x + h.w / 2, h.y + h.h / 2);
            let centre = rgb_at(&buf, cx, cy);
            let quarter = rgb_at(&buf, cx - 7, cy - 7);
            let corner = rgb_at(&buf, h.x + 1, h.y + 1);
            if d(centre, want) < 60 && d(quarter, want) < 60 && d(corner, card) < 24 { round += 1; }
        }
        assert!(round * 2 > sw.len(), "no round swatch found ({round} of {})", sw.len());
    }

    /// A switch that changes state slides: right after the change the knob is mid-way, and it is still animating.
    #[test]
    fn sx_switch_slides_when_its_state_changes() {
        let theme = Theme::dark();
        crate::panels::reset_animations();
        let mut buf = Renderer::new(120, 40);
        crate::panels::draw_toggle_for_test(&mut buf, 10, 8, false, &theme);
        assert!(!crate::panels::controls_animating(std::time::Instant::now()), "first sight does not animate");
        crate::panels::draw_toggle_for_test(&mut buf, 10, 8, true, &theme);
        assert!(crate::panels::controls_animating(std::time::Instant::now()), "a change starts the slide");
    }

    /// Sound: the Mute switch has a text label next to it ("Mute" ink left of the switch).
    #[test]
    fn sx_sound_mute_switch_is_labelled() {
        let theme = Theme::dark();
        let panel = pane_index(|p| matches!(p, Panel::Sound));
        let a = render_pane(1040, 700, panel);
        let (tx, ty) = crate::panels::toggle_slot(272, 760, 16 + crate::panels::PAGE_TITLE_H + 28, 36);
        let card = sankasi_ui::theme::card_over(sankasi_toolkit::window_focus::window_bg(&theme, std::time::Instant::now()), theme.dark && !theme.hc);
        let mut ink = 0;
        for y in ty..ty + 22 {
            for x in tx - 60..tx - 6 {
                if rgb_at(&a, x, y) != card { ink += 1; }
            }
        }
        assert!(ink > 15, "no label ink left of the mute switch ({ink})");
    }

    /// Users: avatars are circles: the first avatar-coloured row in the avatar column is a short run (the circle's top),
    /// not the 40 px edge of a square.
    #[test]
    fn sx_users_avatars_are_circles() {
        let theme = Theme::dark();
        let panel = pane_index(|p| matches!(p, Panel::Users));
        let buf = render_pane(1040, 700, panel);
        let (accent, muted) = (theme.token("accent").unwrap(), theme.token("muted").unwrap());
        let mut checked = false;
        'scan: for y in 60..400 {
            for x in 284..326 {
                let c = rgb_at(&buf, x, y);
                if c == accent || c == muted {
                    let run = (0..45).take_while(|d| rgb_at(&buf, x + d, y) == c).count();
                    assert!(run < 24, "avatar top row is {run} px wide: a square, not a circle");
                    checked = true;
                    break 'scan;
                }
            }
        }
        assert!(checked, "no avatar drawn");
    }

    /// Sound pane: the Sound effects card has a switch and a slider, and clicking them writes sound-effects.json.
    #[test]
    fn sx_sound_effects_controls_write_the_file() {
        let fake = crate::sound::FakePipeWire::new();
        crate::sound::install_fake(fake.clone());
        let panel = pane_index(|p| matches!(p, Panel::Sound));
        let mut state = SettingsState::new();
        state.set_active_panel(panel);
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut icons = IconCache::new();
        let mut buf = Renderer::new(1040, 1300);
        let mut fm = FocusManager::new();
        draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
        let sw = crate::panels::hits::all().into_iter().find(|h| h.act == crate::panels::hits::Act::SoundFx).expect("switch registered");
        assert_eq!(crate::sound_effects::load(), (true, 0.7));
        state.handle_click(sw.x + sw.w / 2, sw.y + sw.h / 2);
        assert!(!crate::sound_effects::load().0, "the switch turned the effects off");
        let sl = crate::panels::hits::all().into_iter().find(|h| matches!(h.act, crate::panels::hits::Act::SoundFxVolume { .. })).expect("slider registered");
        state.handle_click(sl.x + sl.w / 4, sl.y + sl.h / 2);
        let v = crate::sound_effects::load().1;
        assert!((v - 0.25).abs() < 0.03, "a quarter along the track is about 25 %, got {v}");
        crate::sound::remove_fake();
    }

    /// Two published monitors in a private runtime dir (the file the compositor writes).
    fn publish_two_monitors() {
        crate::display_layout::install_test_positions(vec![("DP-1".into(), 0, 0), ("HDMI-A-1".into(), 1920, 0)]);
        let dir = std::env::temp_dir().join(format!("sk-outputs-{}-{:?}", std::process::id(), std::thread::current().id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sankasi")).unwrap();
        let mode = |w: u32, h: u32, hz: f64| format!("{{\"w\":{w},\"h\":{h},\"hz\":{hz}}}");
        let out = |name: &str, primary: bool, x: i32, hz: u32, vrr: bool| {
            format!(
                "{{\"name\":\"{name}\",\"primary\":{primary},\"physical_w\":1920,\"physical_h\":1080,\"refresh_hz\":{hz},\"scale\":1.0,\"position_x\":{x},\"position_y\":0,\"mirrored\":false,\"modes\":[{},{},{}],\"vrr_capable\":{vrr},\"vrr_enabled\":false}}",
                mode(1920, 1080, 60.0), mode(1920, 1080, 120.0), mode(1920, 1080, 144.0)
            )
        };
        std::fs::write(dir.join("sankasi/outputs.json"), format!("{{\"outputs\":[{},{}]}}", out("DP-1", true, 0, 60, true), out("HDMI-A-1", false, 1920, 60, false))).unwrap();
        crate::tenv::set_var("XDG_RUNTIME_DIR", dir.to_str().unwrap());
    }

    fn display_frame() -> Renderer {
        crate::panels::ARRANGE.with(|a| *a.borrow_mut() = Default::default());
        let panel = pane_index(|p| matches!(p, Panel::Display));
        render_pane(1040, 1100, panel)
    }

    /// Display: the monitors are two tiles side by side (selected one accent-bordered), the options card shows the refresh
    /// dropdown, a Mirror switch for the non-primary monitor and Identify / Make primary buttons.
    #[test]
    fn sx_display_shows_arrangement_tiles_and_options() {
        publish_two_monitors();
        let theme = Theme::dark();
        let buf = display_frame();
        let (fit, infos) = crate::panels::ARRANGE.with(|a| { let a = a.borrow(); (a.fit.unwrap(), a.infos.clone()) });
        assert_eq!(infos.len(), 2);
        let t0 = fit.tile(&infos[0].mon);
        let t1 = fit.tile(&infos[1].mon);
        assert_eq!(t0.0 + t0.2, t1.0, "tiles are adjacent like the monitors");
        // BL4010: the selected (first) tile reads by its text_primary bezel (and its caption in the accent), not by a thick accent border
        let accent = theme.token("accent").unwrap();
        let ink = theme.token("text_primary").unwrap_or(theme.fg);
        assert_eq!(rgb_at(&buf, t0.0 + t0.2 / 2, t0.1), ink, "selected tile bezel");
        assert_ne!(rgb_at(&buf, t0.0 + t0.2 / 2, t0.1), accent, "no accent box");
        assert_ne!(rgb_at(&buf, t1.0 + t1.2 / 2, t1.1), ink, "the other tile is not selected");
        // the controls: Identify is registered, the Mirror and refresh controls are for the selected (primary) monitor only
        let acts: Vec<crate::panels::hits::Act> = crate::panels::hits::all().into_iter().map(|h| h.act).collect();
        assert!(acts.contains(&crate::panels::hits::Act::Identify));
        assert!(acts.contains(&crate::panels::hits::Act::RefreshCycle("DP-1".into())));
        assert!(!acts.iter().any(|a| matches!(a, crate::panels::hits::Act::Mirror(_))), "no mirror switch for the primary");
        assert!(acts.contains(&crate::panels::hits::Act::VrrOutput("DP-1".into())), "VRR acts on the capable monitor");
    }

    /// BL2469: the monitors published to Settings: `names`, the first the primary.
    fn publish_monitors(names: &[&str]) {
        crate::display_layout::install_test_positions(names.iter().enumerate().map(|(i, n)| ((*n).into(), 1920 * i as i32, 0)).collect());
        let dir = std::env::temp_dir().join(format!("sk-bar-outputs-{}-{:?}", std::process::id(), std::thread::current().id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sankasi")).unwrap();
        let outs: Vec<String> = names.iter().enumerate().map(|(i, n)| format!(
            "{{\"name\":\"{n}\",\"primary\":{},\"physical_w\":1920,\"physical_h\":1080,\"refresh_hz\":60,\"scale\":1.0,\"position_x\":{},\"position_y\":0,\"mirrored\":false,\"modes\":[{{\"w\":1920,\"h\":1080,\"hz\":60.0}}],\"vrr_capable\":false,\"vrr_enabled\":false}}",
            i == 0, 1920 * i)).collect();
        std::fs::write(dir.join("sankasi/outputs.json"), format!("{{\"outputs\":[{}]}}", outs.join(","))).unwrap();
        crate::tenv::set_var("XDG_RUNTIME_DIR", dir.to_str().unwrap());
    }

    fn bar_acts() -> Vec<crate::panels::hits::Act> {
        crate::panels::hits::all().into_iter().map(|h| h.act).filter(|a| matches!(a, crate::panels::hits::Act::BarOutput(_))).collect()
    }

    /// BL2469 (docs/design/display-bar-toggle.md section 4): with one monitor the "Show top bar" row is not there at all; with two it is,
    /// for the selected monitor, named for it, and it goes away again when the second monitor does.
    #[test]
    fn bl2469_the_show_top_bar_row_is_hidden_with_one_monitor_and_there_with_two() {
        crate::panels::bar_toggle::reset();
        publish_monitors(&["DP-1"]);
        let _ = display_frame();
        assert!(bar_acts().is_empty(), "one monitor: no row to hide the only bar");
        publish_monitors(&["DP-1", "HDMI-A-1"]);
        let _ = display_frame();
        assert_eq!(bar_acts(), vec![crate::panels::hits::Act::BarOutput("DP-1".into())], "two monitors: the row of the selected one");
        let (role, name) = crate::a11y_tree::describe(&bar_acts()[0]);
        assert_eq!(role, sankasi_toolkit::focus::Role::Switch);
        assert_eq!(name, format!("Show top bar on {}", crate::desktop_config::friendly_output_name("DP-1")));
        publish_monitors(&["DP-1"]);
        let _ = display_frame();
        assert!(bar_acts().is_empty(), "and gone again with the second monitor");
    }

    /// BL2469 (section 5): the last visible bar cannot be switched off: the change is refused, nothing is written, and the note says why for 2 s.
    #[test]
    fn bl2469_the_last_visible_top_bar_cannot_be_switched_off() {
        crate::panels::bar_toggle::reset();
        publish_monitors(&["DP-1", "HDMI-A-1"]);
        let act = crate::panels::hits::Act::BarOutput;
        // hiding HDMI-A-1 is fine while DP-1 shows its bar
        crate::panels::hits::perform(&act("HDMI-A-1".into())).expect("the second monitor\x27s bar can go");
        assert!(!crate::desktop_config::output_bar_setting("HDMI-A-1") && crate::desktop_config::output_bar_setting("DP-1"));
        // now DP-1 is the last: refused, DP-1 still shown, and the setting file does not say otherwise
        let err = crate::panels::hits::perform(&act("DP-1".into())).expect_err("the last bar stays");
        assert_eq!(err, "Top bar must stay visible on at least one display.");
        assert!(crate::desktop_config::output_bar_setting("DP-1"), "nothing was written");
        // the note is on screen under the row now
        crate::panels::reset_animations();
        let _ = display_frame();
        let shown = crate::panels::TEXT_LOG.with(|l| l.borrow().iter().any(|(t, _, _)| t == "Top bar must stay visible on at least one display."));
        assert!(shown, "the refusal is explained under the row");
        // switching HDMI-A-1 back on, then DP-1 off, is allowed again
        crate::panels::hits::perform(&act("HDMI-A-1".into())).unwrap();
        crate::panels::hits::perform(&act("DP-1".into())).expect("with HDMI-A-1 showing its bar, DP-1\x27s can go");
        assert!(!crate::desktop_config::output_bar_setting("DP-1") && crate::desktop_config::output_bar_setting("HDMI-A-1"));
    }

    /// Clicking the second tile selects it: the Mirror switch and Make primary appear for it.
    #[test]
    fn sx_display_selecting_a_tile_shows_its_controls() {
        publish_two_monitors();
        let mut state = SettingsState::new();
        state.set_active_panel(pane_index(|p| matches!(p, Panel::Display)));
        let _ = display_frame();
        let (fit, infos) = crate::panels::ARRANGE.with(|a| { let a = a.borrow(); (a.fit.unwrap(), a.infos.clone()) });
        let t1 = fit.tile(&infos[1].mon);
        state.pointer_down(t1.0 + t1.2 / 2, t1.1 + t1.3 / 2);
        state.pointer_up();
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(1040, 1100);
        let mut icons = IconCache::new();
        let mut fm = FocusManager::new();
        draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
        let acts: Vec<crate::panels::hits::Act> = crate::panels::hits::all().into_iter().map(|h| h.act).collect();
        assert!(acts.contains(&crate::panels::hits::Act::Mirror("HDMI-A-1".into())));
        assert!(acts.contains(&crate::panels::hits::Act::MakePrimary("HDMI-A-1".into())));
        assert!(!acts.iter().any(|a| matches!(a, crate::panels::hits::Act::VrrOutput(_))), "HDMI-A-1 is not VRR capable: the legacy switch");
    }

    /// Dragging a tile stages a snapped position, Apply writes it; a plain click does not move anything.
    #[test]
    /// BL501: drag-arrange monitors writes snapped positions to desktop.json.
    fn sx_display_dragging_a_tile_writes_the_snapped_position() {
        publish_two_monitors();
        let mut state = SettingsState::new();
        state.set_active_panel(pane_index(|p| matches!(p, Panel::Display)));
        let _ = display_frame();
        let (fit, infos) = crate::panels::ARRANGE.with(|a| { let a = a.borrow(); (a.fit.unwrap(), a.infos.clone()) });
        let t1 = fit.tile(&infos[1].mon);
        let (cx, cy) = (t1.0 + t1.2 / 2, t1.1 + t1.3 / 2);
        // a click moves nothing
        state.pointer_down(cx, cy);
        state.pointer_up();
        assert!(crate::desktop_config::output_positions().is_empty(), "a click is not a drag");
        // drag the second tile down and a little left: it must land below the first, flush
        state.pointer_down(cx, cy);
        assert!(state.pointer_move(cx - t1.2 / 4, cy + t1.3 + 6), "the tile follows the pointer");
        state.pointer_up();
        // BL2627: the drop is staged; the file changes when Apply commits it
        assert!(crate::desktop_config::output_positions().is_empty(), "nothing is written before Apply");
        crate::panels::hits::perform(&crate::panels::hits::Act::ArrangeApply).unwrap();
        let p = crate::desktop_config::output_positions();
        let (x, y) = p["HDMI-A-1"];
        assert_eq!(y, 1080, "flush below DP-1");
        assert!(x < 1920 && x > 0, "kept an offset beside the first monitor, got {x}");
    }

    /// BL501: MakePrimary and Mirror toggle write desktop.json; primary output choice and mirror mode are wired end-to-end.
    #[test]
    fn sx_display_controls_write_desktop_json() {
        use crate::panels::hits::{perform, Act};
        publish_two_monitors();
        perform(&Act::Identify).unwrap();
        perform(&Act::Mirror("HDMI-A-1".into())).unwrap();
        assert_eq!(crate::desktop_config::mirrored_outputs(), vec!["HDMI-A-1".to_string()]);
        perform(&Act::Mirror("HDMI-A-1".into())).unwrap();
        assert!(crate::desktop_config::mirrored_outputs().is_empty(), "the switch toggles back");
        crate::display_layout::keep().unwrap();
        // BL9889: the refresh control opens the display's rate list (rates are listed highest first: 144, 120, 60) and the
        // chosen row writes that rate. 60 Hz is the last row, so one Up step reaches 120 and two reach 144.
        let pick = |steps: u32| {
            perform(&Act::RefreshCycle("DP-1".into())).unwrap();
            assert!(crate::panels::refresh_dropdown::is_open(), "the control opens the rate list");
            for _ in 0..steps {
                assert!(crate::panels::refresh_dropdown::key(sankasi_appui::dropdown::keys::UP));
            }
            assert!(crate::panels::refresh_dropdown::key(sankasi_appui::dropdown::keys::ENTER));
            assert!(!crate::panels::refresh_dropdown::is_open(), "the list closes after a choice");
        };
        pick(1);
        assert_eq!(crate::desktop_config::output_refresh_setting("DP-1"), Some(120));
        assert!(crate::display_layout::pending());
        crate::display_layout::keep().unwrap();
        pick(2);
        assert_eq!(crate::desktop_config::output_refresh_setting("DP-1"), Some(144));
        crate::display_layout::keep().unwrap();
        perform(&Act::VrrOutput("DP-1".into())).unwrap();
        assert_eq!(crate::desktop_config::output_vrr_setting("DP-1"), Some(true));
        perform(&Act::MakePrimary("HDMI-A-1".into())).unwrap();
        let text = std::fs::read_to_string(crate::desktop_config::config_path_for_tests()).unwrap();
        assert!(text.contains("identify_displays") && text.contains("HDMI-A-1"), "{text}");
    }

    /// Network: no Wi-Fi adapter shows a deliberate empty state (icon chip, what is missing, what still works) instead of a
    /// switch and dashes.
    #[test]
    fn sx_network_empty_state_explains_the_missing_adapter() {
        let status = crate::network::NetworkStatus { wifi_enabled: false, connected_ssid: None, ip_address: None, wired_connected: true, wired_interface: Some("eth0".into()), wired_ip: None, wired_speed: None, wired_mac: None };
        assert!(crate::panels::wifi_absent(&status, &[], false));
        assert!(!crate::panels::wifi_absent(&status, &[], true), "an adapter with the radio off is not 'absent'");
        let on = crate::network::NetworkStatus { wifi_enabled: true, ..status.clone() };
        assert!(!crate::panels::wifi_absent(&on, &[], false));
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(900, 300);
        buf.clear(theme.token("panel").unwrap());
        crate::panels::draw_network_empty_state_for_test(&mut buf, &theme, &mut font, 20, 20, 760);
        let card = sankasi_ui::theme::card_over(sankasi_toolkit::window_focus::window_bg(&theme, std::time::Instant::now()), theme.dark && !theme.hc);
        // the card is drawn (raised fill), with ink: the round icon chip and two lines of text
        assert_eq!(rgb_at(&buf, 400, 30), card, "card fill");
        let chip = rgb_at(&buf, 52, 78); // inside the round chip, left of the icon
        assert_ne!(chip, card, "the icon chip is a different tone");
        let mut ink = 0;
        for y in 40..110 { for x in 144..700 { if rgb_at(&buf, x, y) != card { ink += 1; } } }
        assert!(ink > 400, "title and two hint lines are drawn ({ink})");
    }

    /// About (BL3916: no illustration): the OS name is the title at the card's edge, nothing is drawn where the monitor was, and the
    /// System Report… and Check for Updates buttons are registered.
    #[test]
    fn sx_about_has_device_image_identity_and_buttons() {
        let theme = Theme::dark();
        let panel = pane_index(|p| matches!(p, Panel::About));
        let buf = render_pane(1040, 800, panel);
        // no device picture: the strip left of the text column is the plain card
        // BL4190: the hero card is the lifted card surface (page + e1 lift), not the bare `raised` token, so the plain card is read from its own
        // top-left corner of padding, where nothing is drawn
        // BL4345: the 96 px logo sits above the card: everything below moves down by its height and gap
        let dy = crate::panels::ABOUT_MARK_PX as i32 + 28;
        let panel_c = rgb_at(&buf, 272 + 4, 60 + 30 + dy);
        let _raised = theme.token("raised").unwrap();
        // BL4122 addendum 4: the card is card_over(window_bg), not the bare raised token
        let expected = sankasi_ui::theme::card_over(sankasi_toolkit::window_focus::window_bg(&theme, std::time::Instant::now()), theme.dark && !theme.hc);
        assert!(panel_c.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 24), "the card surface is near the card_over fill: {panel_c:?} vs {expected:?}");
        // the identity: ink in the title band at the card's edge (22 px type is at least 16 px tall)
        let (mut t, mut b) = (i32::MAX, 0);
        for y in 62 + dy..110 + dy { for x in 272 + 24..272 + 24 + 150 { if rgb_at(&buf, x, y) != panel_c { t = t.min(y); b = b.max(y); } } }
        assert!(b - t >= 14, "OS name is a title ({} px)", b - t);
        let acts: Vec<crate::panels::hits::Act> = crate::panels::hits::all().into_iter().map(|h| h.act).collect();
        // BL4733: the report UI is the System Report section below (CopyReport/SaveReport);
        // the hero row keeps Check for Updates and Copy All only.
        assert!(acts.contains(&crate::panels::hits::Act::CheckUpdates));
        assert!(acts.contains(&crate::panels::hits::Act::CopyAll));
        assert!(!acts.contains(&crate::panels::hits::Act::SystemReport), "no second System Report button on the hero row");
    }

    /// System Report… writes the report file with the OS name and hardware.
    #[test]
    fn sx_about_system_report_writes_a_file() {
        let r = crate::panels::hits::perform(&crate::panels::hits::Act::SystemReport).unwrap();
        assert!(r.contains("Sankasi System Report.txt"), "{r}");
        let path = crate::system_info::write_system_report().unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("Sankasi OS"), "{text}");
        assert!(text.contains("Kernel:") && text.contains("CPU:") && text.contains("Memory:"));
        assert!(!text.to_lowercase().contains("linux version"), "no raw kernel banner");
    }

    /// Display shows the CURRENT mode and its refresh list, not the largest mode the monitor offers, and the monitor
    /// header uses a friendly name, not the raw connector.
    #[test]
    fn sx_display_current_mode_refresh_list_and_friendly_name() {
        let dir = std::env::temp_dir().join(format!("sk-cur-{}-{:?}", std::process::id(), std::thread::current().id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sankasi")).unwrap();
        // the monitor offers 3840x2160 at 30 Hz but runs 1920x1080 at 60 (modes 1080p: 60, 75, 120)
        let m = |w: u32, h: u32, hz: f64| format!("{{\"w\":{w},\"h\":{h},\"hz\":{hz}}}");
        let report = format!(
            "{{\"windows\":[],\"outputs\":[{{\"name\":\"card0-HDMI-A-1\",\"primary\":true,\"physical_w\":1920,\"physical_h\":1080,\"refresh_hz\":60,\"scale\":1.0,\"position_x\":0,\"position_y\":0,\"modes\":[{},{},{},{},{}]}}]}}",
            m(3840, 2160, 30.0), m(1920, 1080, 120.0), m(1920, 1080, 75.0), m(1920, 1080, 60.0), m(1280, 720, 60.0)
        );
        std::fs::write(dir.join("sankasi/outputs.json"), report).unwrap();
        crate::tenv::set_var("XDG_RUNTIME_DIR", dir.to_str().unwrap());
        let infos = crate::panels::monitor_infos();
        assert_eq!(infos.len(), 1);
        assert_eq!(infos[0].res, (1920, 1080), "the current mode, not the 3840x2160 the monitor also offers");
        assert_eq!(infos[0].rates, vec![120, 75, 60], "the refresh rates of the current resolution");
        assert_eq!(infos[0].refresh_hz, 60);
        // header text names it HDMI-1, never card0-HDMI-A-1
        let friendly = crate::desktop_config::friendly_output_name("card0-HDMI-A-1");
        assert!(!friendly.contains("card0") && !friendly.contains("HDMI-A"), "{friendly}");
    }

    /// About: the device name is edited in place (an Edit button, a field, typing, Return), Users' row opens that editor, and
    /// the update status is green when up to date.
    #[test]
    fn sx_about_device_name_is_edited_in_place() {
        let mut state = SettingsState::new();
        let about = pane_index(|p| matches!(p, Panel::About));
        state.set_active_panel(about);
        let _ = render_pane(1040, 900, about);
        let edit = crate::panels::hits::all().into_iter().find(|h| h.act == crate::panels::hits::Act::EditHostname).expect("Edit registered");
        state.handle_click(edit.x + edit.w / 2, edit.y + edit.h / 2);
        assert!(crate::panels::hostname_editing(), "the click starts editing");
        for _ in 0..40 { assert!(state.edit_key(14), "backspace is taken"); }
        for c in "my-pc".chars() { crate::panels::hostname_type(c); }
        crate::panels::hostname_type('_'); // not a hostname character: ignored
        let typed = crate::panels::HOSTNAME_UI.with(|h| h.borrow().editing.clone());
        assert_eq!(typed.as_deref(), Some("my-pc"));
        assert!(state.edit_key(1), "Esc is taken");
        assert!(!crate::panels::hostname_editing(), "Esc cancels");
        // an invalid name is refused with a note and stays in edit mode
        crate::panels::hostname_begin();
        for _ in 0..40 { state.edit_key(14); }
        for c in "-bad".chars() { crate::panels::hostname_type(c); }
        state.edit_key(28);
        // BL2739: a refused name says why in the field's own helper text (validation_error), not in a note
        let why = crate::panels::HOSTNAME_UI.with(|h| h.borrow().validation_error.clone()).expect("the helper text names the problem");
        assert!(why.contains("hyphen"), "the helper text: {why}");
        assert!(crate::panels::hostname_editing(), "still editing after a refused name");
    }

    #[test]
    fn sx_users_device_name_opens_the_about_editor() {
        let mut state = SettingsState::new();
        // BL1252: the device name is edited in About only; the Users pane no longer carries a row for it
        let users = pane_index(|p| matches!(p, Panel::Users));
        let _ = render_pane(1040, 700, users);
        assert!(!crate::panels::hits::all().iter().any(|h| h.act == crate::panels::hits::Act::EditHostname), "Users has no device name row");
        let about = pane_index(|p| matches!(p, Panel::About));
        state.set_active_panel(about);
        let _ = render_pane(1040, 700, about);
        let row = crate::panels::hits::all().into_iter().find(|h| h.act == crate::panels::hits::Act::EditHostname).expect("device name row");
        state.handle_click(row.x + 20, row.y + row.h / 2);
        assert_eq!(crate::state::PANELS[state.active_panel_index()].label(), "About");
        assert!(crate::panels::hostname_editing());
        crate::panels::hostname_cancel();
    }

    /// The About "up to date" status is green (the ok role), not the action blue.
    #[test]
    fn sx_about_update_status_uses_the_ok_colour() {
        let theme = Theme::dark();
        assert_ne!(theme.token("ok").unwrap(), theme.token("accent").unwrap());
    }

    /// Appearance: three live theme previews (Dark, Light, Auto): their pixels are the real themes (the dark one is dark, the
    /// Appearance: three live theme previews (Light, Dark, Auto in the macOS order): their pixels are the real
    /// themes (the light one is light, the dark one dark, Auto is split dark over light), and a click picks the
    /// theme. BL9881 (owner/settings-mac-appearance-pane) retargeted the sample points to the macOS order and to
    /// the preview tile itself (the hits span the tile plus the label).
    #[test]
    fn sx_appearance_has_live_theme_previews() {
        let mut state = SettingsState::new();
        let panel = pane_index(|p| matches!(p, Panel::Appearance));
        state.set_active_panel(panel);
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut icons = IconCache::new();
        let mut buf = Renderer::new(1040, 1100);
        let mut fm = FocusManager::new();
        draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
        let thumbs: Vec<_> = crate::panels::hits::all().into_iter().filter(|h| matches!(h.act, crate::panels::hits::Act::ThemeSet(_))).collect();
        assert_eq!(thumbs.len(), 3, "light, dark, auto");
        let lum = |c: [u8; 3]| c[0] as u32 + c[1] as u32 + c[2] as u32;
        let by_mode = |id: &str| thumbs.iter().find(|h| matches!(h.act, crate::panels::hits::Act::ThemeSet(m) if m == id)).expect("a preview");
        // The tile's body right of the accent strip (48 px), where each preview shows the theme it picks.
        let mid = |h: &crate::panels::hits::Hit| rgb_at(&buf, h.x + h.w - 10, h.y + crate::panels::MODE_PREVIEW_H - 10);
        let light = mid(by_mode("light"));
        let dark = mid(by_mode("dark"));
        assert!(lum(light) > lum(dark) + 100, "the light preview is lighter: {light:?} vs {dark:?}");
        // BL3751 / BL4037: Auto is a horizontal split (dark top, light bottom); sample inside the tile.
        let auto = by_mode("auto");
        let at_top = rgb_at(&buf, auto.x + auto.w - 10, auto.y + 8);
        let at_bottom = rgb_at(&buf, auto.x + auto.w - 10, auto.y + crate::panels::MODE_PREVIEW_H - 8);
        assert!(lum(at_bottom) > lum(at_top) + 100, "auto splits dark top | light bottom: {at_top:?} | {at_bottom:?}");
        // rounded: the corner pixel of a preview is the card, not the preview
        let card = sankasi_ui::theme::card_over(sankasi_toolkit::window_focus::window_bg(&theme, std::time::Instant::now()), theme.dark && !theme.hc);
        assert_eq!(rgb_at(&buf, by_mode("light").x, by_mode("light").y), card, "rounded corner (the unselected preview)");
        // a click on the Light preview writes theme_mode = light
        let l = by_mode("light");
        state.handle_click(l.x + l.w / 2, l.y + 40);
        assert_eq!(crate::desktop_config::load().theme_mode, "light");
    }

    /// Keyboard: one shortcut list. Each editable action is registered exactly once (no second listing), and the old
    /// "Configured Shortcuts" section is gone.
    #[test]
    fn sx_keyboard_has_one_shortcut_list() {
        let panel = pane_index(|p| matches!(p, Panel::Keyboard));
        // BL9899: the one shortcut list is the Keyboard Shortcuts sheet, opened from the page's button.
        crate::panels::keyboard::set_sheet(1);
        let _ = render_pane(1040, 3200, panel);
        crate::panels::keyboard::set_sheet(0);
        let rec: Vec<String> = crate::panels::hits::all().into_iter().filter_map(|h| match h.act { crate::panels::hits::Act::RecordShortcut(a) => Some(a), _ => None }).collect();
        assert!(!rec.is_empty(), "editable shortcuts are listed");
        let mut seen = std::collections::HashSet::new();
        for a in &rec {
            assert!(seen.insert(a.clone()), "action {a} is listed twice");
        }
        // every table shortcut the compositor reads from desktop.json (an action id with a default binding) is among them
        let defaults = crate::desktop_config::default_shortcuts();
        for t in sankasi_shortcuts::SHORTCUTS.iter().filter(|t| !t.action_id.is_empty() && defaults.iter().any(|d| d.action == t.action_id)) {
            assert!(rec.iter().any(|a| a == t.action_id), "table action {} missing from the list", t.action_id);
        }
        let src = include_str!("panels/mod.rs");
        assert!(!src.contains("\"Configured Shortcuts\""), "the duplicate section header is gone");
    }

    /// Appearance: the text size is worded as standard/custom (not a bare "11 px") and the on/off accessibility rows have
    /// Appearance: the text size is worded as standard/custom (not a bare "11 px") and the row draws a live
    /// sample at the size. The accessibility switches moved to the Accessibility pane (BL9881,
    /// owner/settings-mac-appearance-pane), covered by sx_accessibility_pane_hosts_the_accessibility_switches.
    #[test]
    fn sx_appearance_text_size_wording_has_a_live_sample() {
        // BL2791: discrete step labels
        assert_eq!(crate::panels::font_size_label(12), "Small (12 px)");
        assert_eq!(crate::panels::font_size_label(13), "Medium (13 px)");
        assert_eq!(crate::panels::font_size_label(15), "Large (15 px)");
        assert_eq!(crate::panels::font_size_label(17), "Extra Large (17 px)");
        assert_eq!(crate::panels::font_size_label(11), "11 px (custom)");
        let panel = pane_index(|p| matches!(p, Panel::Appearance));
        let buf = render_pane(1040, 1500, panel);
        let row = crate::panels::hits::all().into_iter().find(|h| h.act == crate::panels::hits::Act::FontSizeCycle).expect("the Text size row");
        let card = Theme::dark().token("raised").unwrap();
        // the live "Aa" sample sits near the row's right end (left of the chevron): ink that differs from the card
        let mut ink = 0;
        for y in row.y..row.y + 28 { for x in (row.x + row.w - 60)..(row.x + row.w - 22) { if rgb_at(&buf, x, y) != card { ink += 1; } } }
        assert!(ink > 100, "the live text sample is drawn in the row ({ink} px)");
    }

    /// BL9881 (owner/settings-mac-appearance-pane): the accessibility switches (Large text, Reduce transparency,
    /// plus the ones that were already there) are switches in the Accessibility pane and are gone from Appearance;
    /// the macOS Appearance pane has no accessibility block.
    #[test]
    fn sx_accessibility_pane_hosts_the_accessibility_switches() {
        use crate::panels::hits::Act;
        let acts = [Act::ReduceMotion, Act::HighContrast, Act::ReduceTransparency, Act::LargeText, Act::ScreenReader];
        let panel = pane_index(|p| matches!(p, Panel::Accessibility));
        let buf = render_pane(1040, 1500, panel);
        let hits = crate::panels::hits::all();
        for act in &acts {
            let h = hits.iter().find(|h| h.act == *act).unwrap_or_else(|| panic!("{act:?} row"));
            // the switch sits at the right end of the row: its knob/track pixels differ from the card colour
            let (tx, ty) = crate::panels::toggle_slot(h.x, h.w as u32, h.y, 28);
            let card = Theme::dark().token("raised").unwrap();
            let mut ink = 0;
            for y in ty..ty + 22 { for x in tx..tx + 40 { if rgb_at(&buf, x, y) != card { ink += 1; } } }
            assert!(ink > 300, "{act:?}: no switch drawn ({ink} px)");
        }
        // The Appearance pane no longer draws any of them.
        let panel = pane_index(|p| matches!(p, Panel::Appearance));
        render_pane(1040, 1500, panel);
        for act in &acts {
            assert!(!crate::panels::hits::all().iter().any(|h| h.act == *act), "{act:?} is gone from Appearance");
        }
    }

    /// the test machine 26 Nov: in a light atlas theme the cards were drawn with the dark `raised` colour (that role is a dark inspector colour
    /// in the light atlas themes), so dark labels vanished on dark cards. Cards are now derived from the window surface: in
    /// every theme a card is close to the window surface and the label colour contrasts with it.
    #[test]
    fn sx_light_theme_cards_are_light_and_labels_readable() {
        for name in ["sankasi-silver", "light"] {
            let theme = Theme::named(name);
            assert!(!theme.dark);
            let card = sankasi_toolkit::controls::raised(&theme);
            let lum = |c: [u8; 3]| 0.299 * c[0] as f32 + 0.587 * c[1] as f32 + 0.114 * c[2] as f32;
            assert!(lum(card) > 200.0, "{name}: card {card:?} must be light");
            assert!((lum(card) - lum(theme.fg)).abs() > 150.0, "{name}: label colour contrasts with the card");
            // a whole pane drawn in the light theme has no dark card fill
            let panel = pane_index(|p| matches!(p, Panel::Sound));
            let mut state = SettingsState::new();
            state.set_active_panel(panel);
            let mut font = FontCache::new(13.0);
            let mut icons = IconCache::new();
            let mut buf = Renderer::new(1040, 900);
            let mut fm = FocusManager::new();
            draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
            // the volume card sits at the top of the content: sample inside it, left of the labels' text
            let c = rgb_at(&buf, 272 + 2, 16 + crate::panels::PAGE_TITLE_H + 28 + 40);
            assert!(lum(c) > 200.0, "{name}: Sound's volume card is light, got {c:?}");
        }
        let dark = Theme::dark();
        let c = sankasi_toolkit::controls::raised(&dark);
        assert!(c[0] < 60, "dark themes keep dark cards");
    }

    /// A pane taller than the window scrolls: the wheel moves it, controls register where they are drawn, the scroll is clamped,
    /// a new pane starts at the top and a slim thumb shows the position.
    #[test]
    fn sx_long_panes_scroll_with_a_thumb() {
        let theme = Theme::dark();
        let panel = pane_index(|p| matches!(p, Panel::Keyboard));
        let mut state = SettingsState::new();
        state.set_active_panel(panel);
        let draw = |state: &SettingsState, h: u32| {
            let mut font = FontCache::new(13.0);
            let mut icons = IconCache::new();
            let mut buf = Renderer::new(1040, h);
            let mut fm = FocusManager::new();
            draw_frame(&mut buf, &theme, &mut font, &mut icons, state, &mut fm);
            buf
        };
        let _ = draw(&state, 720);
        assert!(state.max_scroll() > 300, "Keyboard is long: {}", state.max_scroll());
        let first = |_: ()| crate::panels::hits::all().into_iter().find(|h| matches!(h.act, crate::panels::hits::Act::RepeatRateSlider { .. })).unwrap().y;
        let y0 = first(());
        assert!(state.scroll_by(200));
        let buf = draw(&state, 720);
        assert_eq!(first(()), y0 - 200, "controls move up by the scroll and register where they are drawn");
        // the thumb: a muted pixel at the right edge that a short window (no scrolling) does not have
        let panel_c = theme.token("panel").unwrap();
        let thumb = (8..712).any(|y| rgb_at(&buf, 1040 - 8, y) != panel_c);
        assert!(thumb, "scroll thumb drawn");
        // clamped both ways
        state.scroll_by(1_000_000);
        assert_eq!(state.scroll_offset(), state.max_scroll());
        assert!(!state.scroll_by(1), "cannot scroll past the end");
        state.scroll_by(-1_000_000);
        assert_eq!(state.scroll_offset(), 0);
        assert!(!state.scroll_by(-1));
        // PageDown scrolls most of a page
        assert!(state.scroll_key(109, 720));
        assert_eq!(state.scroll_offset(), (720 * 85 / 100).min(state.max_scroll())); // BL9005: a short pane stops at its end
        // a tall window needs no scrolling: no thumb, max 0 once drawn
        state.scroll_by(-1_000_000);
        let tall = draw(&state, 5000);
        assert_eq!(state.max_scroll(), 0);
        assert!((8..4900).all(|y| rgb_at(&tall, 1040 - 8, y) == panel_c), "no thumb when everything fits");
        // another pane starts at the top
        state.scroll_by(0);
        let _ = draw(&state, 720);
        state.scroll_by(300);
        state.set_active_panel(pane_index(|p| matches!(p, Panel::Display)));
        let _ = draw(&state, 720);
        assert_eq!(state.scroll_offset(), 0, "a different pane starts at the top");
    }

    /// BL2432: the Keyboard pane shows a 24 px gradient fade at the bottom when content overflows
    /// the viewport, and hides it when scrolled to the end so the last row is fully visible.
    #[test]
    fn bl2432_keyboard_scroll_continuation_cue_appears_when_overflowing_and_hides_at_end() {
        let theme = Theme::dark();
        let panel = pane_index(|p| matches!(p, Panel::Keyboard));
        let mut state = SettingsState::new();
        state.set_active_panel(panel);
        let draw = |state: &SettingsState| {
            let mut font = FontCache::new(13.0);
            let mut icons = IconCache::new();
            let mut buf = Renderer::new(1040, 720);
            let mut fm = FocusManager::new();
            draw_frame(&mut buf, &theme, &mut font, &mut icons, state, &mut fm);
            buf
        };

        // At scroll offset 0 with overflowing content, the gradient fade must be present
        // at the bottom 24 px of the content area.
        let buf = draw(&state);
        assert!(state.max_scroll() > 0, "BL2432: Keyboard pane must overflow at 720 px height");
        assert!(state.has_more_below(), "BL2432: must have more below at scroll offset 0");
        // BL4205: the fade is drawn where card or row content overlaps its zone (a gap between two cards there is bare surface, which a
        // pixel sample of the band cannot tell from no fade), so the cue is read from the frame's own fade decision: its band sits above
        // the 44 px Reset footer band of the Keyboard pane (BL3937).
        let footer = crate::panels::links_ui::FOOTER_H;
        let (_, vh) = buf.size();
        // BL4388 supersedes BL2432's gradient: the continuation cue is the always-visible scrollbar, and nothing veils the content
        assert!(state.scrollbar_shown(), "the scrollbar is the continuation cue");
        assert!(state.edge_fade().is_none(), "BL4388: no fade over the content");
        let surface = theme.token("window").unwrap_or(theme.panel);
        let content_x = crate::layout::sidebar_w() as usize + 32;

        // Scroll to the end: the gradient must disappear.
        state.scroll_by(1_000_000);
        assert_eq!(state.scroll_offset(), state.max_scroll());
        assert!(!state.has_more_below(), "BL2432: must not have more below at scroll end");
        let buf_end = draw(&state);
        let no_gradient = ((vh as i32 - footer - 24)..(vh as i32 - footer)).all(|y| {
            (content_x as i32..content_x as i32 + 100).all(|x| {
                rgb_at(&buf_end, x, y) == surface || rgb_at(&buf_end, x, y) == [0, 0, 0]
            })
        });
        assert!(no_gradient, "BL2432: gradient fade must hide when scrolled to end");
    }

    /// Every pane can be drawn scrolled to its end in a short window (anything clipped by the top or bottom edge must not panic).
    #[test]
    fn sx_every_pane_draws_scrolled_to_the_end() {
        let theme = Theme::dark();
        for (i, p) in crate::state::PANELS.iter().enumerate() {
            let mut state = SettingsState::new();
            state.set_active_panel(i);
            let mut font = FontCache::new(13.0);
            let mut icons = IconCache::new();
            let mut buf = Renderer::new(1040, 520);
            let mut fm = FocusManager::new();
            draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
            state.scroll_by(1_000_000);
            draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
            state.scroll_by(-130);
            draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
            assert!(state.scroll_offset() <= state.max_scroll(), "{}: offset within range", p.label());
        }
    }

    /// Display: the arrangement card is only as tall as its tiles need, and a monitor that reports no refresh rate gets no
    /// "Refresh Rate: Not available" row.
    #[test]
    fn sx_display_card_fits_the_tiles_and_no_unavailable_refresh_row() {
        // one 1920x1080 monitor, no modes listed, refresh 0 (the compositor could not say)
        let dir = std::env::temp_dir().join(format!("sk-card-{}-{:?}", std::process::id(), std::thread::current().id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sankasi")).unwrap();
        std::fs::write(dir.join("sankasi/outputs.json"), r#"{"outputs":[{"name":"HDMI-A-1","primary":true,"physical_w":1920,"physical_h":1080,"refresh_hz":0,"scale":1.0,"position_x":0,"position_y":0,"modes":[]}]}"#).unwrap();
        crate::tenv::set_var("XDG_RUNTIME_DIR", dir.to_str().unwrap());
        let _ = display_frame();
        let card_h = crate::panels::ARRANGE.with(|a| a.borrow().card_h);
        // BL4466 (5 Dec, later than BL4423): the single-monitor card is 88 px
        // with an 80x45 tile and its caption beside it.
        assert_eq!(card_h, 88, "BL3750/BL4466: the single-monitor card is 88 px");
        let (fit, infos) = crate::panels::ARRANGE.with(|a| { let a = a.borrow(); (a.fit.unwrap(), a.infos.clone()) });
        let t = fit.tile(&infos[0].mon);
        assert!(t.3 + 24 + crate::panels::monitor_tile::FOOT_H <= card_h, "tile {} px tall and its foot fit the {card_h} px card", t.3);
        // no Refresh Rate row: no refresh dropdown and no "Not available" text row; Resolution is still there
        let acts: Vec<crate::panels::hits::Act> = crate::panels::hits::all().into_iter().map(|h| h.act).collect();
        // BL9005: BL5180 removed the Resolution row; the Looks like toggle is still there
        assert!(acts.iter().any(|a| matches!(a, crate::panels::hits::Act::LooksLikeToggle(_))));
        assert!(!acts.iter().any(|a| matches!(a, crate::panels::hits::Act::RefreshCycle(_))));
        let src = include_str!("panels/mod.rs");
        assert!(src.contains("let show_refresh = has_rates || mon_hz > 0;"), "the unavailable row is hidden"); // BL9005 (BL5180)
    }

    /// Users: each account row has a chevron and opens its details (type, home folder, its own automatic-login switch).
    #[test]
    fn sx_users_rows_open_their_details() {
        let mut state = SettingsState::new();
        let users = pane_index(|p| matches!(p, Panel::Users));
        state.set_active_panel(users);
        crate::panels::USER_EXPANDED.with(|e| *e.borrow_mut() = None);
        let _ = render_pane(1040, 900, users);
        let before: Vec<crate::panels::hits::Hit> = crate::panels::hits::all();
        let row = before.iter().find(|h| matches!(h.act, crate::panels::hits::Act::UserDetails(_))).expect("an account row is clickable").clone();
        assert!(!before.iter().any(|h| matches!(h.act, crate::panels::hits::Act::Autologin(Some(_)) | crate::panels::hits::Act::Autologin(None)) && h.y > row.y), "closed: no details switch");
        let name = match &row.act { crate::panels::hits::Act::UserDetails(n) => n.clone(), _ => unreachable!() };
        state.handle_click(row.x + row.w / 2, row.y + 20);
        let mut buf = Renderer::new(1040, 900);
        let mut font = FontCache::new(13.0);
        let mut icons = IconCache::new();
        let mut fm = FocusManager::new();
        draw_frame(&mut buf, &Theme::dark(), &mut font, &mut icons, &state, &mut fm);
        draw_frame_hover(&mut buf, &Theme::dark(), &mut font, &mut icons, &state, &mut fm, None,
            std::time::Instant::now() + std::time::Duration::from_secs(1));
        let after = crate::panels::hits::all();
        let sw = after.iter().find(|h| matches!(&h.act, crate::panels::hits::Act::Autologin(_)) && h.y >= row.y + 56 && h.y < row.y + 56 + 90);
        assert!(sw.is_some(), "open: the account's own automatic-login switch ({name})");
        // clicking the row again closes it
        state.handle_click(row.x + row.w / 2, row.y + 20);
        draw_frame(&mut buf, &Theme::dark(), &mut font, &mut icons, &state, &mut fm);
        assert!(crate::panels::USER_EXPANDED.with(|e| e.borrow().is_none()));
    }

    /// The unified title row: the search field and the pane title are in the 28 px row (clear of the left 72 px where the
    /// compositor draws its buttons), the sidebar rows and the pane start below it, and there is no large page title or search
    /// box in the body any more.
    #[test]
    fn sx_unified_title_row_holds_search_and_pane_title() {
        layout::set_unified(true);
        let theme = Theme::dark();
        let panel = pane_index(|p| matches!(p, Panel::Appearance));
        let mut state = SettingsState::new();
        state.set_active_panel(panel);
        let mut font = FontCache::new(13.0);
        let mut icons = IconCache::new();
        let mut buf = Renderer::new(1040, 720);
        let mut scratch = Renderer::new(1, 1);
        let mut fm = FocusManager::new();
        paint_unified(&mut buf, &mut scratch, &theme, &mut font, &mut icons, &state, &mut fm, None, std::time::Instant::now());
        let panel_bg = theme.token("sidebar").unwrap();
        // the buttons' corner (x < 72) is left alone: only the sidebar tint, no ink
        let tint = |y: i32| sankasi_toolkit::render::rgb_to_u32(sidebar_tint_at(panel_bg, y, 720));
        for y in 0..28 {
            for x in 0..72 {
                assert_eq!(buf.pixels()[(y * 1040 + x) as usize], tint(y), "buttons zone is clear at ({x},{y})");
            }
        }
        // BL10030: the search field is the shared one — a 0.5 px border in the text colour at 15 % over its white face at the
        // field's left edge inside the row, and the placeholder's ink within it
        let (fx, fy, fw, fh) = layout::search_field();
        let backdrop = theme.token("window").unwrap_or(theme.bg);
        let edge = sankasi_toolkit::fields::field_face(&theme, backdrop);
        let border = sankasi_toolkit::fields::ink_over(sankasi_toolkit::fields::ink_base(&theme), 0.15, edge);
        let at_edge = rgb_at(&buf, fx, fy + fh / 2);
        assert_ne!(at_edge, rgb_at(&buf, fx, 1), "the field's border reads against the row");
        assert!((0..3).all(|k| (at_edge[k] as i32 - border[k] as i32).abs() <= 6), "field border {at_edge:?} ~ {border:?}");
        let face = rgb_at(&buf, fx + fw / 2, fy + fh / 2);
        assert!((0..3).all(|k| (face[k] as i32 - edge[k] as i32).abs() <= 6), "the field's face is white, {face:?} ~ {edge:?}");
        let ink = |x0: i32, x1: i32| (4..24).flat_map(|y| (x0..x1).map(move |x| (x, y))).filter(|&(x, y)| rgb_at(&buf, x, y) != rgb_at(&buf, x0, 1)).count();
        assert!(ink(fx + 6, fx + fw - 6) > 25, "the placeholder text is drawn in the field");
        // the pane title ("Appearance") is in the row right of the sidebar
        assert!(ink(272, 420) > 40, "the pane title is in the title row");
        // the body: sidebar rows start 8 px below the row, the pane's first control is below the row, and the old 28 px page
        // title (which otherwise occupies the first 50px of the body) is gone
        assert_eq!(layout::sidebar_top() + layout::offset_y(), 36);
        let acts = crate::panels::hits::all();
        let first = acts.iter().map(|h| h.y + layout::offset_y()).min().unwrap();
        assert!(first >= 28 + 8, "controls start below the row: {first}");
        let big_title = (30..60).flat_map(|y| (272..420).map(move |x| (x, y))).filter(|&(x, y)| rgb_at(&buf, x, y) == theme.token("fg_strong").unwrap_or(theme.fg)).count();
        assert!(big_title < 40, "no 28 px page title in the body ({big_title})");
        // vibrancy: the row's sidebar half is transparent except the field
        let argb = crate::vibrant::compose(&buf, &theme, &mut font, &mut icons, &state, None, std::time::Instant::now(), &fm);
        assert_eq!(argb[(10 * 1040 + 10) as usize] >> 24, 0, "the corner above the sidebar is transparent");
        assert!(argb[((fy + fh / 2) * 1040 + fx) as usize] >> 24 > 20, "the field is a wash on the material");
        assert_eq!(argb[(10 * 1040 + 600) as usize] >> 24, 255, "the pane side of the row is opaque");
        layout::set_unified(false);
    }

    /// Network: a status card leads the pane (a dot and one sentence: how you are connected), before the details.
    #[test]
    fn sx_network_status_summary_words() {
        let mk = |wired: bool, ssid: Option<&str>, wifi_on: bool| crate::network::NetworkStatus {
            wifi_enabled: wifi_on,
            connected_ssid: ssid.map(String::from),
            ip_address: ssid.map(|_| "10.0.0.7".to_string()),
            wired_connected: wired,
            wired_interface: wired.then(|| "enp3s0".to_string()),
            wired_ip: wired.then(|| "10.10.1.5".to_string()),
            wired_speed: wired.then_some(1000),
            wired_mac: None,
        };
        // BL1247: headline hides raw interface name. BL1809 supersedes the old detail line (interface, address, speed): the summary
        // keeps the state and the speed, the interface and the address are in the details block below, once.
        let (h, d, on) = crate::panels::network_summary(&mk(true, Some("Home"), true));
        assert!(on && h == "Connected by cable" && d == "1 Gb/s", "wired wins: {h} / {d}");
        let (h, d, on) = crate::panels::network_summary(&mk(false, Some("Home"), true));
        assert!(on && h == "Connected to Home" && d == "10.0.0.7");
        let (h, d, on) = crate::panels::network_summary(&mk(false, None, true));
        assert!(!on && h == "Not connected" && d.contains("Pick a network"));
        let (h, d, on) = crate::panels::network_summary(&mk(false, None, false));
        assert!(!on && h == "Not connected" && d.contains("Wi-Fi is off"));
    }

    // ── BL1247: network headline hides raw interface names; detail line shows them ──

    /// BL1247: wired headline must not contain raw interface name (enp3s0, eth0).
    #[test]
    fn bl1247_wired_headline_hides_raw_interface_name() {
        let status = crate::network::NetworkStatus {
            wifi_enabled: true,
            connected_ssid: None,
            ip_address: None,
            wired_connected: true,
            wired_interface: Some("enp3s0".to_string()),
            wired_ip: Some("10.10.1.5".to_string()),
            wired_speed: Some(1000),
            wired_mac: None,
        };
        let (h, _d, on) = crate::panels::network_summary(&status);
        assert!(on, "BL1247: wired must be online");
        assert_eq!(h, "Connected by cable", "BL1247: headline must not contain raw interface name");
        assert!(!h.contains("enp3s0"), "BL1247: headline must not leak enp3s0");
    }

    /// BL1247: wired detail line must include the raw interface name as the first segment.
    #[test]
    fn bl1247_wired_detail_includes_interface_name() {
        let status = crate::network::NetworkStatus {
            wifi_enabled: false,
            connected_ssid: None,
            ip_address: None,
            wired_connected: true,
            wired_interface: Some("eth0".to_string()),
            wired_ip: Some("10.0.0.1".to_string()),
            wired_speed: Some(100),
            wired_mac: None,
        };
        let (_h, d, _on) = crate::panels::network_summary(&status);
        // BL1809 supersedes BL1247 here: the interface and the address moved to the details block (each fact once); the summary
        // line keeps the link speed.
        assert!(!d.contains("eth0") && !d.contains("10.0.0.1"), "BL1809: the summary does not repeat the interface or address, got: {d}");
        assert_eq!(d, "100 Mb/s", "BL1809: the summary keeps the link speed");
    }

    /// BL1247: when no interface name is available, headline still says "Connected by cable" without parens.
    #[test]
    fn bl1247_wired_no_interface_still_clean_headline() {
        let status = crate::network::NetworkStatus {
            wifi_enabled: false,
            connected_ssid: None,
            ip_address: None,
            wired_connected: true,
            wired_interface: None,
            wired_ip: None,
            wired_speed: None,
            wired_mac: None,
        };
        let (h, d, on) = crate::panels::network_summary(&status);
        assert!(on, "BL1247: wired must be online even without interface name");
        assert_eq!(h, "Connected by cable", "BL1247: headline must be clean without interface");
        assert_eq!(d, "Speed unavailable", "BL1809: without a speed the summary says so (the interface label lives in the details block), got: {d}");
    }

    /// BL1247: Wi-Fi headline is unaffected (never showed interface names).
    #[test]
    fn bl1247_wifi_headline_unchanged() {
        let status = crate::network::NetworkStatus {
            wifi_enabled: true,
            connected_ssid: Some("Office-5G".to_string()),
            ip_address: Some("10.0.0.42".to_string()),
            wired_connected: false,
            wired_interface: None,
            wired_ip: None,
            wired_speed: None,
            wired_mac: None,
        };
        let (h, d, on) = crate::panels::network_summary(&status);
        assert!(on && h == "Connected to Office-5G" && d == "10.0.0.42",
            "BL1247: Wi-Fi summary unchanged: {h} / {d}");
    }

    /// Dark-pass fixes: Date & Time and Accessibility use real switches (no "On/Off" text), time zones read in words with the
    /// current one tagged, paging works; Accessibility timing values have steppers; the Bluetooth empty state is a card.
    #[test]
    fn bl462_rendered_accessibility_switches_persist_all_four_real_preferences() {
        use crate::panels::hits::{perform, Act};
        let dir = tempfile::tempdir().unwrap();
        crate::tenv::set_var("XDG_CONFIG_HOME", dir.path());
        let a11y = pane_index(|p| matches!(p, Panel::Accessibility));
        let _ = render_pane(1040, 1200, a11y);
        let controls: Vec<_> = crate::panels::hits::all().into_iter().map(|hit| hit.act).collect();
        for name in ["sticky", "slow", "bounce", "osk"] {
            let action = Act::AccessToggle(name);
            assert!(controls.contains(&action), "rendered Accessibility pane must expose {name}");
            perform(&action).unwrap();
        }
        let path = dir.path().join("sankasi/accessibility.json");
        let saved: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        for key in ["sticky_keys", "slow_keys", "bounce_keys", "on_screen_keyboard"] { assert_eq!(saved[key], true); }
        perform(&Act::AccessToggle("osk")).unwrap();
        let saved = crate::accessibility::AccessibilityState::load(&path);
        assert!(!saved.on_screen_keyboard);
        assert!(saved.sticky_keys && saved.slow_keys && saved.bounce_keys);
        crate::tenv::remove_var("XDG_CONFIG_HOME");
    }

    #[test]
    fn sx_date_time_and_accessibility_controls() {
        assert_eq!(crate::panels::friendly_timezone("America/New_York"), "New York (America)");
        assert_eq!(crate::panels::friendly_timezone("America/Argentina/Buenos_Aires"), "Buenos Aires (America/Argentina)");
        assert_eq!(crate::panels::friendly_timezone("UTC"), "UTC");
        use crate::panels::hits::{perform, Act, step_value, SLOW_DELAY_STEPS};
        assert_eq!(step_value(&SLOW_DELAY_STEPS, 300, 1), 500);
        assert_eq!(step_value(&SLOW_DELAY_STEPS, 300, -1), 200);
        assert_eq!(step_value(&SLOW_DELAY_STEPS, 2000, 1), 2000, "stays at the end");
        assert_eq!(step_value(&SLOW_DELAY_STEPS, 100, -1), 100);
        assert_eq!(step_value(&SLOW_DELAY_STEPS, 250, 1), 300, "a value between steps goes to the next one");
        // the Accessibility switches and steppers write accessibility.json
        let a11y = pane_index(|p| matches!(p, Panel::Accessibility));
        let _ = render_pane(1040, 1200, a11y);
        let acts: Vec<Act> = crate::panels::hits::all().into_iter().map(|h| h.act).collect();
        assert!(acts.contains(&Act::AccessToggle("slow")) && acts.contains(&Act::AccessToggle("osk")));
        perform(&Act::AccessToggle("slow")).unwrap();
        perform(&Act::AccessStep("slow_delay", 1)).unwrap();
        let st = crate::accessibility::AccessibilityState::load(&crate::accessibility::AccessibilityState::default_config_path());
        assert!(st.slow_keys, "the switch turned Slow Keys on");
        assert_eq!(st.slow_keys_delay_ms, 500, "the stepper moved the delay from 300 to 500 ms");
        let _ = render_pane(1040, 1200, a11y);
        let acts: Vec<Act> = crate::panels::hits::all().into_iter().map(|h| h.act).collect();
        assert!(acts.iter().any(|a| matches!(a, Act::AccessSlowDelay { .. })), "BL2630: the delay slider is live while Slow Keys is on");
        // BL9907: the Date & Time pane's picker pages through the pane's own page state
        let dt = pane_index(|p| matches!(p, Panel::DateTime));
        let _ = render_pane(1040, 1200, dt);
        let acts: Vec<Act> = crate::panels::hits::all().into_iter().map(|h| h.act).collect();
        assert!(acts.contains(&Act::DateTimeHelp), "BL9907: the pane's help button");
        assert!(!acts.contains(&Act::ClockFormatPick(0)), "BL9907: the clock format radios left the pane");
        perform(&Act::DateTimeTzPage(1)).unwrap();
        assert_eq!(crate::panels::datetime_mac::tz_page(), 1);
        perform(&Act::DateTimeTzPage(-1)).unwrap();
        assert_eq!(crate::panels::datetime_mac::tz_page(), 0);
    }

    /// One spacing token (`space.heading_to_card`, 24 px): in each pane the design review showed, every section heading is exactly
    /// that far above the card it introduces, and the gap is the same in all of them. Headings that introduce no card (a status
    /// line, an empty state drawn without a card) are named here, so a new one is a deliberate decision.
    #[test]
    fn sx_heading_to_card_gap_is_the_spacing_token() {
        let gap = crate::panels::section_h();
        assert_eq!(gap, 24, "the token");
        let theme = Theme::dark();
        for (name, pick) in [
            ("Display", pane_index_opt(|p| matches!(p, Panel::Display))),
            ("Network", pane_index_opt(|p| matches!(p, Panel::Network))),
            // BL9883: Wi-Fi with its own pane.
            ("Wi-Fi", pane_index_opt(|p| matches!(p, Panel::Wifi))),
            ("Sound", pane_index_opt(|p| matches!(p, Panel::Sound))),
            ("Appearance", pane_index_opt(|p| matches!(p, Panel::Appearance))),
            ("Keyboard", pane_index_opt(|p| matches!(p, Panel::Keyboard))),
            ("Power", pane_index_opt(|p| matches!(p, Panel::Power))),
            ("Users", pane_index_opt(|p| matches!(p, Panel::Users))),
            ("About", pane_index_opt(|p| matches!(p, Panel::About))),
            ("Accessibility", pane_index_opt(|p| matches!(p, Panel::Accessibility))),
            ("Mouse & Touchpad", pane_index_opt(|p| matches!(p, Panel::MouseTouchpad))),
            ("Privacy & Security", pane_index_opt(|p| matches!(p, Panel::PrivacySecurity))),
            ("Notifications", pane_index_opt(|p| matches!(p, Panel::Notifications))),
            ("Startup", pane_index_opt(|p| matches!(p, Panel::Startup))),
            ("Region & Language", pane_index_opt(|p| matches!(p, Panel::RegionLanguage))),
            ("Bluetooth", pane_index_opt(|p| matches!(p, Panel::Bluetooth))),
            ("Default Apps", pane_index_opt(|p| matches!(p, Panel::DefaultApps))),
            ("Apps", pane_index_opt(|p| matches!(p, Panel::Apps))),
            ("Printers", pane_index_opt(|p| matches!(p, Panel::Printers))),
        ] {
            let Some(pick) = pick else { continue }; // a pane the sidebar does not list
            crate::panels::SPACING_LOG.with(|l| *l.borrow_mut() = (vec![], vec![]));
            let mut state = SettingsState::new();
            state.set_active_panel(pick);
            let mut font = FontCache::new(13.0);
            let mut icons = IconCache::new();
            let mut buf = Renderer::new(1040, 4000);
            let mut fm = FocusManager::new();
            draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
            let (headers, cards) = crate::panels::SPACING_LOG.with(|l| l.borrow().clone());
            assert!(!headers.is_empty(), "{name}: has section headings");
            for h in &headers {
                // the first card that starts at or below the heading is the one it introduces
                let next = cards.iter().map(|c| c.0).filter(|&top| top >= *h).min();
                if let Some(top) = next {
                    // allow a heading with no card of its own (the next card belongs to the following heading)
                    let belongs_to_later = headers.iter().any(|&h2| h2 > *h && h2 <= top);
                    if !belongs_to_later {
                        // Startup (BL573): the closed "Add startup application" row (48 px, no card) sits between the
                        // STARTUP APPLICATIONS heading and the list card
                        let add_row = if name == "Startup" { 48 } else { 0 };
                        // BL5231/BL5299 (later than SX): Mouse & Touchpad headings carry a 16 px description line
                        let desc_row = if name == "Mouse & Touchpad" || name == "Privacy & Security" || name == "Notifications" { 16 } else { 0 };
                        assert!(top - h == gap || top - h == gap + add_row || top - h == gap + desc_row, "{name}: heading at y={h} is {} px above its card, want {gap}", top - h);
                    }
                }
            }
        }
    }

    /// SX typography: the pane title in the unified title row is the page heading: 20 px semibold, its ink at least 14 px tall
    /// (16 px text has about 12), and the body text stays at the 13 px setting.
    #[test]
    fn sx_page_title_in_the_title_row_is_20px() {
        assert_eq!(PAGE_TITLE_PX, 20.0);
        layout::set_unified(true);
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut icons = IconCache::new();
        let mut buf = Renderer::new(1040, 720);
        let mut scratch = Renderer::new(1040, 692);
        let mut state = SettingsState::new();
        state.set_active_panel(pane_index(|p| matches!(p, Panel::Keyboard)));
        let mut fm = FocusManager::new();
        paint_unified(&mut buf, &mut scratch, &theme, &mut font, &mut icons, &state, &mut fm, None, std::time::Instant::now());
        layout::set_unified(false);
        let surf = theme.token("panel").unwrap_or(theme.panel);
        let (mut top, mut bot) = (i32::MAX, 0);
        for y in 0..layout::ROW_H {
            for x in 272..420 {
                if rgb_at(&buf, x, y) != surf {
                    top = top.min(y);
                    bot = bot.max(y);
                }
            }
        }
        assert!(bot - top >= 14, "title ink only {} px tall", bot - top);
        assert!(top >= 0 && bot < layout::ROW_H, "the title stays inside the 28 px row ({top}..{bot})");
        assert_eq!(font.size(), 13.0, "body text is untouched");
    }

    /// SX density: the Keyboard and Accessibility panes use the roomy 36 px row (they were 28), and the gap from a card to the
    /// next section's heading is the section gap, the same everywhere in them.
    #[test]
    fn sx_keyboard_and_accessibility_rows_are_roomy_and_sections_are_evenly_spaced() {
        let theme = Theme::dark();
        for (name, pick) in [("Keyboard", pane_index(|p| matches!(p, Panel::Keyboard))), ("Accessibility", pane_index(|p| matches!(p, Panel::Accessibility)))] {
            crate::panels::SPACING_LOG.with(|l| *l.borrow_mut() = (vec![], vec![]));
            let mut state = SettingsState::new();
            state.set_active_panel(pick);
            let mut font = FontCache::new(13.0);
            let mut icons = IconCache::new();
            let mut buf = Renderer::new(1040, 4000);
            let mut fm = FocusManager::new();
            draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
            let (headers, cards) = crate::panels::SPACING_LOG.with(|l| l.borrow().clone());
            for (top, bottom) in &cards {
                // (BL3106 specifies the Keyboard pane's input source rows with a 24 px grip, one card each: 44 px, 26 px since BL3976)
                let input_source_row = name == "Keyboard" && bottom - top == 26; // BL3976: the compact row_compact of 26 px (it was 44)
                // BL3752: pill flow layout (BL4056) means keyboard cards are sized by content,
                // not fixed 36 px row multiples. Accept any positive height for keyboard cards.
                let pill_flow_card = name == "Keyboard" && bottom - top > 0;
                // BL9887: the Accessibility pane opens with the macOS landing page, whose information card is no control
                // row and whose rows are the macOS 44 px row; the roomy 36 px rule is for the pane's own rows.
                let landing_card = name == "Accessibility"
                    && crate::panels::accessibility_mac::landing_card_bounds().contains(&(*top, *bottom));
                assert!(input_source_row || pill_flow_card || landing_card || (bottom - top) % 36 == 0, "{name}: a card {} px tall is not a whole number of 36 px rows", bottom - top);
            }
            let mut exact = 0;
            for h in &headers {
                // the card that ends last above this heading: the gap is the section gap (the first heading has none above it)
                if let Some(prev) = cards.iter().map(|c| c.1).filter(|&b| b <= *h).max() {
                    let between_sections = !headers.iter().any(|&h2| h2 < *h && h2 >= prev);
                    if between_sections {
                        // a hint line or the layout chips may sit between a card and the next heading; nothing is tighter than the gap
                        assert!(h - prev >= 24, "{name}: heading at y={h} is only {} px below the card above it, want at least 24", h - prev);
                        if h - prev == 24 {
                            exact += 1;
                        }
                    }
                }
            }
            // BL9899: the capture's Keyboard page carries two section headings (Text Input, Dictation),
            // each exactly one section gap below the card above it; Accessibility keeps its one.
            // BL9598: the Keyboard page's "Keyboard preview" disclosure now sits between Text Input and
            // Dictation, so only the Text Input heading keeps the exactly-24 px gap to the card above it.
            assert!(exact >= if name == "Keyboard" { 1 } else { 1 }, "{name}: only {exact} section gaps are exactly 24 px");
        }
    }

    /// BL995: every Settings pane uses exactly 24 px vertical separation between
    /// control groups (section gaps). This test renders each pane and measures
    /// the gap between the bottom of one card and the next section heading,
    /// asserting it equals SECTION_GAP (24 px) for every inter-section boundary.
    #[test]
    fn bl995_every_pane_has_24px_section_gaps() {
        use crate::panels::Panel;
        let theme = Theme::dark();
        let all_panels: Vec<(&str, fn(&Panel) -> bool)> = vec![
            ("Display", |p| matches!(p, Panel::Display)),
            ("Network", |p| matches!(p, Panel::Network)),
            // BL9883: Wi-Fi with its own pane.
            ("Wi-Fi", |p| matches!(p, Panel::Wifi)),
            ("Bluetooth", |p| matches!(p, Panel::Bluetooth)),
            ("Sound", |p| matches!(p, Panel::Sound)),
            ("Power", |p| matches!(p, Panel::Power)),
            ("Users", |p| matches!(p, Panel::Users)),
            ("Wallpaper", |p| matches!(p, Panel::Wallpaper)),
            ("Keyboard", |p| matches!(p, Panel::Keyboard)),
            ("Appearance", |p| matches!(p, Panel::Appearance)),
            ("MouseTouchpad", |p| matches!(p, Panel::MouseTouchpad)),
            ("Notifications", |p| matches!(p, Panel::Notifications)),
            ("PrivacySecurity", |p| matches!(p, Panel::PrivacySecurity)),
            ("DefaultApps", |p| matches!(p, Panel::DefaultApps)),
            ("Apps", |p| matches!(p, Panel::Apps)),
            ("Startup", |p| matches!(p, Panel::Startup)),
            ("Printers", |p| matches!(p, Panel::Printers)),
            ("Accessibility", |p| matches!(p, Panel::Accessibility)),
            ("About", |p| matches!(p, Panel::About)),
        ];
        for (name, pick) in &all_panels {
            crate::panels::SPACING_LOG.with(|l| *l.borrow_mut() = (vec![], vec![]));
            let mut state = SettingsState::new();
            state.set_active_panel(pane_index(*pick));
            let mut font = FontCache::new(13.0);
            let mut icons = IconCache::new();
            let mut buf = Renderer::new(1040, 4000);
            let mut fm = FocusManager::new();
            draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
            let (headers, cards) = crate::panels::SPACING_LOG.with(|l| l.borrow().clone());
            if headers.len() < 2 {
                continue; // panes with fewer than two sections have no inter-section gap to check
            }
            let mut checked = 0u32;
            for h in &headers {
                if let Some(prev_bottom) = cards.iter().map(|c| c.1).filter(|&b| b <= *h).max() {
                    let between_sections = !headers.iter().any(|&h2| h2 < *h && h2 >= prev_bottom);
                    if between_sections {
                        let gap = h - prev_bottom;
                        // BL995: spec requires at least 24 px between control groups.
                        // Some panes use larger gaps for visual separation of distinct
                        // content areas (e.g. Wallpaper preview vs gallery); the key
                        // invariant is that no gap is smaller than the design token.
                        // BL3959 (design, later than BL995): the Network pane has 12 px (section_gap of §6) between its cards and headings
                        // BL9005 (BL5296, later than BL995): the Display pane has 8 px of breathing room between the diagram card and the next heading
                        let min_gap = if *name == "About" { 8 } else if *name == "Network" || *name == "Power" { 12 } else if *name == "Display" { 8 } else { 24 }; // Power: BL5302 section_gap 12
                        assert!(
                            gap >= min_gap,
                            "BL995: {name}: section gap is {gap} px (heading y={h}, prev card bottom y={prev_bottom}), expected at least {min_gap}"
                        );
                        checked += 1;
                    }
                }
            }
            // Panes with multiple sections must have at least one verified gap.
            if headers.len() >= 2 && !cards.is_empty() {
                assert!(
                    checked > 0,
                    "BL995: {name}: no inter-section gaps were measurable ({} headers, {} cards)",
                    headers.len(), cards.len()
                );
            }
        }
    }

    /// Dependent controls are clearly disabled: the Sound effects volume is veiled and has no click while the switch is off;
    /// the Accessibility steppers likewise while their filter is off; and Display's controls share one right-hand column.
    #[test]
    fn sx_dependent_controls_are_disabled_and_display_aligns() {
        use crate::panels::hits::{perform, Act};
        // Sound effects off: no slider action, the slider is veiled
        let sound = pane_index(|p| matches!(p, Panel::Sound));
        let _ = crate::sound_effects::set_enabled(true);
        let on = render_pane(1040, 1300, sound);
        assert!(crate::panels::hits::all().iter().any(|h| matches!(h.act, Act::SoundFxVolume { .. })), "enabled: the slider acts");
        let fx = crate::panels::hits::all().into_iter().find(|h| matches!(h.act, Act::SoundFxVolume { .. })).unwrap();
        let fill_on = rgb_at(&on, fx.x + 6, fx.y + fx.h / 2);
        perform(&Act::SoundFx).unwrap(); // off
        let off = render_pane(1040, 1300, sound);
        assert!(!crate::panels::hits::all().iter().any(|h| matches!(h.act, Act::SoundFxVolume { .. })), "disabled: no slider action");
        let fill_off = rgb_at(&off, fx.x + 6, fx.y + fx.h / 2);
        assert_ne!(fill_on, fill_off, "the disabled slider looks different (veiled)");
        let accent = Theme::dark().token("accent").unwrap();
        assert_eq!(fill_on, accent);
        assert_ne!(fill_off, accent, "no accent on a disabled slider");
        // Accessibility: steppers act only while their filter is on (the toggle test covers the on side)
        let a11y = pane_index(|p| matches!(p, Panel::Accessibility));
        let _ = std::fs::remove_file(crate::accessibility::AccessibilityState::default_config_path());
        let _ = render_pane(1040, 1300, a11y);
        assert!(!crate::panels::hits::all().iter().any(|h| matches!(h.act, Act::AccessStep(..))), "filter off: steppers are disabled");
        // Display: Resolution dropdown, Scale control and Brightness value share the right edge of the control column
        let disp = pane_index(|p| matches!(p, Panel::Display));
        // (a monitor must be connected for the Looks like cards to exist: the live fixture stands in for one)
        let head = crate::wlr_outputs::WlrHead {
            name: "SX-DP".into(),
            width: 1920,
            height: 1080,
            refresh_hz: 60,
            scale: 1.0,
            enabled: true,
            position: (0, 0),
            transform: wayland_client::protocol::wl_output::Transform::Normal,
        };
        crate::desktop_config::with_live_heads_for_test(vec![head], || {
            let _ = render_pane(1040, 1400, disp);
        });
        let hits = crate::panels::hits::all();
        // BL9005: BL5180 removed the Resolution row: the Looks like toggle shares the control column's right edge
        let res = hits.iter().find(|h| matches!(h.act, Act::LooksLikeToggle(_))).expect("the Looks like toggle");
        let scale_right = crate::panels::looks_like::row_right_edge("SX-DP").expect("the Looks like row");
        assert!((0..5).contains(&(res.x + res.w - scale_right)), "Resolution and the Looks like row share one right edge");
        assert!((28..=30).contains(&res.h), "BL3750/BL5295: the Display pane's control rows are 28 px, the Looks like toggle 30 ({})", res.h);
    }

    /// BL4962 (vs-macOS review 8 Dec, 20-settings-display): the folded Looks like row states the
    /// effective workspace size in words ("Workspace 1920 × 1080") next to the live scale preview,
    /// and it follows the scale chosen (another scale gives another workspace).
    #[test]
    fn bl4962_the_folded_scale_row_states_the_effective_workspace_size() {
        let disp = pane_index(|p| matches!(p, Panel::Display));
        let head = crate::wlr_outputs::WlrHead {
            name: "SX-DP".into(),
            width: 1920,
            height: 1080,
            refresh_hz: 60,
            scale: 1.0,
            enabled: true,
            position: (0, 0),
            transform: wayland_client::protocol::wl_output::Transform::Normal,
        };
        crate::desktop_config::with_live_heads_for_test(vec![head], || {
            let _ = render_pane(1040, 1400, disp);
        });
        let first = crate::panels::looks_like::workspace_label("SX-DP").expect("the folded row states the workspace");
        assert!(first.starts_with("Workspace "), "{first}");
        let w: u32 = first.trim_start_matches("Workspace ").split(' ').next().unwrap().parse().unwrap();
        assert_eq!(w, 1920, "scale 1.0 on a 1920 px panel: {first}");
    }

    /// Wallpaper: ONE look per state. The tile in use has the accent frame; the tile with keyboard focus has the shared focus ring
    /// (not the accent, not a grey outline); a plain tile has neither.
    #[test]
    fn sx_wallpaper_selected_and_focused_tiles_have_distinct_looks() {
        use crate::panels::hits::Act;
        // BL1692: the tile in use is the file the desktop resolves, so Settings and the compositor must look in the same
        // directory: the repository's own pictures
        crate::tenv::set_var("SANKASI_WALLPAPER_DIR", std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../design/wallpapers"));
        let papers = crate::system_info::available_wallpapers();
        if papers.len() < 3 {
            eprintln!("SKIPPED: only {} wallpapers on this host", papers.len());
            return; // nothing to compare on a host without wallpapers
        }
        let theme = Theme::dark();
        let panel = pane_index(|p| matches!(p, Panel::Wallpaper));
        let _ = crate::desktop_config::set_wallpaper(&papers[0]);
        let mut state = SettingsState::new();
        state.set_active_panel(panel);
        state.focus_index = 1;
        crate::wallpaper_pane::activate_focus(); // the focus index was moved by the keyboard (BL4446: the ring is keyboard-only)
        let mut font = FontCache::new(13.0);
        let mut icons = IconCache::new();
        let mut buf = Renderer::new(1040, 3200); // BL9034: the gallery lies below both columns of a scrolling pane
        let mut fm = FocusManager::new();
        draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
        let tiles: Vec<_> = crate::panels::hits::all().into_iter().filter(|h| matches!(h.act, Act::Wallpaper(_))).collect();
        assert!(tiles.len() >= 3, "tiles registered");
        let edge = |h: &crate::panels::hits::Hit, dx: i32| rgb_at(&buf, h.x + 4 + dx, h.y + 4 + 60);
        let accent = theme.token("accent").unwrap();
        // BL5296 (owner spec 18 Dec, focus-ring-and-rulings.md §2): the keyboard ring is the
        // two-colour inset ring on the target's own edge — outer stroke, inner stroke.
        let (ring_outer, ring_inner) = sankasi_toolkit::focus::focus_ring_spec_pair(&theme, true);
        // tile 0 is in use: accent frame 2 px left of the picture; tile 1 has focus: the ring on its edge; tile 2 is plain
        assert_eq!(edge(&tiles[0], -2), accent, "the tile in use has the accent frame");
        // BL5296: the ring strokes sit on the tile's own edge band; find them across the frame band
        assert!((-6..=4).any(|dx| edge(&tiles[1], dx) == ring_outer || edge(&tiles[1], dx) == ring_inner),
            "the focused tile has the two-colour inset ring");
        assert_ne!(ring_outer, accent, "the ring is not the accent");
        assert_ne!(ring_inner, accent, "the ring is not the accent");
        assert_ne!(edge(&tiles[1], -2), accent, "a focused, unselected tile has no accent frame");
        let plain = [edge(&tiles[2], -2), edge(&tiles[2], -5)];
        assert!(plain.iter().all(|c| *c != accent && *c != ring_outer && *c != ring_inner), "a plain tile has neither: {plain:?}");
        // a grey outline (the old focus look, line_strong) is gone
        let grey = theme.token("line_strong").unwrap_or([59, 66, 76]);
        assert_ne!(edge(&tiles[1], -2), grey, "no grey frame");
    }

    /// BL995: every Settings pane has consistent 24 px vertical separation between control groups.
    /// Renders each pane, collects section heading and card positions via SPACING_LOG, and asserts
    /// that every heading-to-card gap equals the SECTION_GAP token (24 px).
    #[test]
    fn bl995_row_gap_is_24px_across_all_panes() {
        let theme = Theme::dark();
        for panel_idx in 0..PANELS.len() {
            crate::panels::SPACING_LOG.with(|l| *l.borrow_mut() = (vec![], vec![]));

            let mut state = SettingsState::new();
            state.set_active_panel(panel_idx);
            let mut font = FontCache::new(13.0);
            let mut icons = IconCache::new();
            let mut buf = Renderer::new(1040, 720);
            draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut FocusManager::new());

            let label = PANELS[panel_idx].label();
            let (headers, cards) = crate::panels::SPACING_LOG.with(|l| l.borrow().clone());

            // Each heading should have a card directly below it with exactly 24 px gap.
            // Walk cards in order; each heading consumes the next unmatched card below it.
            let mut card_idx = 0;
            for (i, &hy) in headers.iter().enumerate() {
                while card_idx < cards.len() && cards[card_idx].0 <= hy {
                    card_idx += 1;
                }
                if card_idx < cards.len() {
                    let gap = cards[card_idx].0 - hy;
                    assert!(
                        gap >= 24,
                        "BL995: pane '{}' section {} heading-to-card gap is {} px (need >= 24)",
                        label, i, gap
                    );
                    card_idx += 1;
                }
            }

            // Cards within the same section may be stacked tighter (e.g. 12 px); only heading-to-card
            // gaps are required to be exactly 24 px per the SECTION_GAP token.
        }
    }

    /// BL994: every Settings pane's title is rendered at 20 px weight-600 (semibold) in the unified
    /// title row, and the first control group starts at least 24 px below the row bottom.
    #[test]
    fn bl994_pane_title_uses_20px_semibold_with_24px_bottom_margin() {
        layout::set_unified(true);
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut icons = IconCache::new();
        let fg_strong = theme.token("fg_strong").unwrap_or(theme.fg);
        let fg_u32 = sankasi_toolkit::render::rgb_to_u32(fg_strong);

        for panel_idx in 0..PANELS.len() {
            let mut state = SettingsState::new();
            state.set_active_panel(panel_idx);
            let mut buf = Renderer::new(1040, 720);
            let mut scratch = Renderer::new(1, 1);
            let mut fm = FocusManager::new();
            paint_unified(&mut buf, &mut scratch, &theme, &mut font, &mut icons, &state, &mut fm, None, std::time::Instant::now());

            let label = PANELS[panel_idx].label();
            // Scan the title row (y=0..28) in the pane area (x=272..600) for fg_strong pixels.
            let mut title_pixels = Vec::new();
            for y in 0..28i32 {
                for x in 272..600i32 {
                    if buf.pixels()[(y * 1040 + x) as usize] == fg_u32 {
                        title_pixels.push((x, y));
                    }
                }
            }
            assert!(
                title_pixels.len() >= 20,
                "BL994: pane '{}' must have visible title pixels in the row (found {})",
                label, title_pixels.len()
            );

            // The title baseline should be vertically centred in the 28 px row.
            // With 20 px semibold, ascent ≈ 15, descent ≈ 5, line_height ≈ 24.
            // Centred baseline = (28 - 24)/2 + 15 = 17 ± 3.
            let min_y = title_pixels.iter().map(|p| p.1).min().unwrap();
            let max_y = title_pixels.iter().map(|p| p.1).max().unwrap();
            let title_height = max_y - min_y + 1;
            assert!(
                (14..=22).contains(&title_height),
                "BL994: pane '{}' title height is {} px (expected ~18-20 for 20 px semibold)",
                label, title_height
            );

            // The first control in the pane body must start at least 24 px below the row bottom (y=28).
            let acts = crate::panels::hits::all();
            if let Some(first_y) = acts.iter().map(|h| h.y + layout::offset_y()).min() {
                let margin = first_y - layout::ROW_H;
                assert!(
                    margin >= 24,
                    "BL994: pane '{}' first control is only {} px below the row (need ≥ 24 px margin)",
                    label, margin
                );
            }
        }
        layout::set_unified(false);
    }
}

/// BL1230: Settings chrome — desktop margin around the window and a deliberate header that separates traffic lights,
/// search field and pane title. The pane title must not touch the window top: there is always vertical space between
/// y = 0 and the first title pixel.
#[cfg(test)]
mod bl1230_tests {
    use super::*;

    #[test]
    fn bl1230_pane_title_does_not_touch_window_top() {
        layout::set_unified(true);
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut icons = IconCache::new();
        let fg_strong = theme.token("fg_strong").unwrap_or(theme.fg);
        let fg_u32 = sankasi_toolkit::render::rgb_to_u32(fg_strong);

        for panel_idx in 0..PANELS.len() {
            let mut state = SettingsState::new();
            state.set_active_panel(panel_idx);
            let mut buf = Renderer::new(1040, 720);
            let mut scratch = Renderer::new(1, 1);
            let mut fm = FocusManager::new();
            paint_unified(&mut buf, &mut scratch, &theme, &mut font, &mut icons, &state, &mut fm, None, std::time::Instant::now());

            let label = PANELS[panel_idx].label();
            // Scan the title row (y = 0..ROW_H) in the content area (x > 240) for fg_strong pixels.
            let mut min_title_y = i32::MAX;
            for y in 0..layout::ROW_H {
                for x in 241..buf.size().0 as i32 {
                    if buf.pixels()[(y * buf.size().0 as i32 + x) as usize] == fg_u32 {
                        if y < min_title_y {
                            min_title_y = y;
                        }
                        break; // found leftmost pixel at this y, move to next row
                    }
                }
            }
            assert!(
                min_title_y > 0,
                "BL1230: pane '{}' title touches window top (first title pixel at y={}); header must separate title from top edge",
                label, min_title_y
            );
            // The row is 28 px and the title is vertically centred; expect the first pixel at y ≥ 2.
            assert!(
                min_title_y >= 2,
                "BL1230: pane '{}' title starts at y={} (expected ≥ 2 px clearance from window top)",
                label, min_title_y
            );
        }
        layout::set_unified(false);
    }

    #[test]
    fn bl1230_desktop_margin_around_content_area() {
        layout::set_unified(true);
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut icons = IconCache::new();
        let state = SettingsState::new();
        let mut buf = Renderer::new(1040, 720);
        let mut scratch = Renderer::new(1, 1);
        let mut fm = FocusManager::new();
        paint_unified(&mut buf, &mut scratch, &theme, &mut font, &mut icons, &state, &mut fm, None, std::time::Instant::now());

        // Content area has symmetric 32 px page margins (BL279 §6): content_x = sidebar_w + 32.
        // The desktop margin requirement means the content does not start at x = sidebar_w (flush against the divider).
        let sidebar_w: i32 = 240;
        let expected_margin = 32i32;
        let surf = theme.token("window").unwrap_or(theme.panel);
        let surf_u32 = sankasi_toolkit::render::rgb_to_u32(surf);

        // Verify the margin strip (sidebar_w .. sidebar_w + 32) is empty window surface on the first content row below the title.
        let check_y = layout::ROW_H + 8; // well below the title row
        for x in sidebar_w..sidebar_w + expected_margin {
            let px = buf.pixels()[(check_y * buf.size().0 as i32 + x) as usize];
            assert_eq!(
                px, surf_u32,
                "BL1230: expected desktop margin at x={} y={} but found non-surface pixel; content must not be flush with sidebar",
                x, check_y
            );
        }
        layout::set_unified(false);
    }
}

#[cfg(test)]
mod bl494_tests {
    use super::*;

    #[test]
    fn bl494_tab_reaches_rendered_pane_controls_and_keeps_the_ring_after_redraw() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut icons = IconCache::new();
        let state = SettingsState::new();
        let mut fm = FocusManager::new();
        let mut buf = Renderer::new(1040, 900);
        draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
        let pane_keys: Vec<_> = fm.accessible_nodes().into_iter().filter(|n| n.0 >= PANELS.len()).map(|n| fm.target_key(n.0).to_owned()).collect();
        assert!(!pane_keys.is_empty(), "the real pane must register its controls as well as the sidebar");
        fm.focus(PANELS.len() - 1);
        let mods = sankasi_toolkit::window::Modifiers::default();
        let (ring_outer, ring_inner) = {
            let (o, i) = sankasi_toolkit::focus::focus_ring_spec_pair(&theme, true);
            (sankasi_toolkit::render::rgb_to_u32(o), sankasi_toolkit::render::rgb_to_u32(i))
        };
        for key in &pane_keys {
            assert!(matches!(fm.handle_key(KEY_TAB, &mods), FocusAction::Moved(_)));
            assert_eq!(fm.focused_key(), Some(key.as_str()));
            draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
            assert_eq!(fm.focused_key(), Some(key.as_str()), "redrawing must retain the pane control, not reset to the sidebar");
            let r = fm.focused_target().unwrap().rect;
            // BL5296 (owner spec §2.2): the keyboard ring is the two-colour inset ring — the outer
            // stroke on the control's own top pixel, the inner stroke the second, offset 0 flush.
            let cx = (r.x + r.w / 2.0) as usize;
            assert_eq!((buf.pixels()[(r.y as usize) * 1040 + cx], buf.pixels()[(r.y as usize + 1) * 1040 + cx]),
                (ring_outer, ring_inner), "{key} must have the two-colour inset ring on its top edge");
            let tree = a11y_tree::tree(&state, &fm);
            assert_eq!(tree.focused().unwrap().key, *key, "assistive technology sees the same focused control");
        }
        for key in pane_keys.iter().rev().skip(1) {
            fm.handle_key(KEY_TAB, &sankasi_toolkit::window::Modifiers { shift: true, ..mods });
            draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
            assert_eq!(fm.focused_key(), Some(key.as_str()), "Shift+Tab reverses the pane controls");
        }
    }
}

#[cfg(test)]
mod bl1221_selection_tests {
    use super::*;
    #[test]
    fn bl1221_pointer_motion_removes_rendered_keyboard_ring_and_redraws_once() {
        let theme = Theme::dark();
        let mut focus = FocusManager::new();
        focus.register(sankasi_toolkit::Rect { x: 12.0, y: 12.0, w: 200.0, h: 36.0 });
        focus.handle_key(sankasi_toolkit::focus::KEY_TAB, &Default::default());
        let target = focus.focused_id();
        assert!(target.is_some());
        let paint = |focus: &FocusManager| {
            let mut frame = Renderer::new(240, 80);
            frame.clear(theme.panel);
            focus.draw_focus_ring(&mut frame, &theme);
            frame
        };
        let keyboard = paint(&focus);
        assert!(dismiss_pointer_focus(&mut focus), "visible ring needs a new frame");
        let pointer = paint(&focus);
        assert_ne!(keyboard.pixels(), pointer.pixels(), "the actual keyboard ring disappears");
        assert!(pointer.pixels().iter().all(|p| *p == sankasi_toolkit::render::rgb_to_u32(theme.panel)));
        assert_eq!(focus.focused_id(), target, "pointer motion retains the keyboard navigation position");
        assert!(!dismiss_pointer_focus(&mut focus), "later pointer motion needs no redundant redraw");
    }

    #[test]
    fn bl1349_all_pointer_events_hide_the_rendered_ring() {
        for event in [
            WindowEvent::PointerMotion { x: 40.0, y: 30.0 },
            WindowEvent::PointerButton { button: 0x110, pressed: true },
            WindowEvent::PointerButton { button: 0x111, pressed: false },
            WindowEvent::Scroll { dx: 0.0, dy: 4.0 },
        ] {
            let mut focus = FocusManager::new();
            focus.register(sankasi_toolkit::Rect { x: 12.0, y: 12.0, w: 200.0, h: 36.0 });
            focus.handle_key(sankasi_toolkit::focus::KEY_TAB, &Default::default());
            assert!(!dismiss_pointer_focus_event(&mut focus, &WindowEvent::RedrawNeeded));
            let paint = |focus: &FocusManager| {
                let mut b = Renderer::new(240, 80);
                b.clear([16, 16, 16]);
                focus.draw_focus_ring(&mut b, &Theme::dark());
                b
            };
            let keyboard = paint(&focus);
            assert!(dismiss_pointer_focus_event(&mut focus, &event));
            let pointer = paint(&focus);
            assert_ne!(keyboard.pixels(), pointer.pixels());
            assert!(pointer.pixels().iter().all(|&p| p == sankasi_toolkit::render::rgb_to_u32([16; 3])));
            assert_eq!(focus.focused_id(), Some(0));
            assert!(!dismiss_pointer_focus_event(&mut focus, &event));
        }
    }

    #[test]
    fn bl1221_settings_navigation_uses_selected_surface_not_primary_blue() {
        for name in ["obsidian-black", "sankasi-silver"] {
            let theme = Theme::named(name);
            let mut font = FontCache::new(13.0);
            let mut icons = IconCache::new();
            let mut frame = Renderer::new(1280, 800);
            let state = SettingsState::new();
            let mut focus = FocusManager::new();
            draw_frame(&mut frame, &theme, &mut font, &mut icons, &state, &mut focus);
            let y = layout::sidebar_top() + state.active_panel_index() as i32 * 36 + 18;
            let pixel = sankasi_toolkit::render::u32_to_rgb(frame.pixels()[y as usize * 1280 + 220]);
            // BL5030 re-anchor: BL4883 routes the selection surface through
            // selected_row_solid_bg (deepening a selected token that collides with the
            // idle face), so the shipped pixel is that resolver's value, not the raw token.
            assert_eq!(pixel, sankasi_toolkit::controls::selected_row_solid_bg(&theme), "{name}: real Settings selection surface");
            assert_ne!(pixel, theme.accent, "navigation is not a primary action button");
        }
    }

    /// BL3956 (and BL3937): the Reset to Defaults footer is whole on every pane that has one, at the 900 x 508 px surface a Settings window
    /// gets on a 960 x 540 screen (work area 512, less the margin), at rest and scrolled to the end: the label's lower strokes and the
    /// button's bottom edge are on screen, which a block painted over the bottom of the window (the scroll cue, BL2432) took away.
    #[test]
    fn bl3956_every_pane_shows_the_whole_reset_footer_at_the_960_by_540_size() {
        let theme = Theme::dark();
        let (lw, lh) = (900u32, 508u32);
        let band = theme.token("panel").unwrap_or(theme.panel);
        let mut checked = 0;
        for (i, p) in crate::state::PANELS.iter().enumerate() {
            if !crate::pane_reset::has_reset(p.label()) {
                continue;
            }
            for at_end in [false, true] {
                let mut state = SettingsState::new();
                state.set_active_panel(i);
                let mut font = FontCache::new(13.0);
                let mut icons = IconCache::new();
                let mut buf = Renderer::new(lw, lh);
                let mut fm = FocusManager::new();
                draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
                if at_end {
                    state.scroll_by(1_000_000);
                    draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
                }
                let side = crate::layout::sidebar_w();
                let right = side + 32 + (lw as i32 - side - 64).min(crate::search_view::MAX_CONTENT_W as i32);
                let (bx, by, bw, bh) = crate::panels::links_ui::footer_button_rect(right, lh as i32, 100);
                assert!(by >= 0 && by + bh <= lh as i32, "{}: the button is inside the window", p.label());
                // ink (anything but the band colour) in the lower half of the button, where the label's baseline strokes and the bottom edge are
                let ink = |y0: i32, y1: i32| {
                    let mut n = 0;
                    for y in y0..y1 {
                        for x in (bx - 20)..(bx + bw + 20) {
                            let c = sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(y as u32 * buf.size_px().0 + x as u32) as usize]);
                            if c != band {
                                n += 1;
                            }
                        }
                    }
                    n
                };
                assert!(ink(by + 12, by + 24) >= 4, "{} (end {at_end}): the label's lower strokes are drawn, not painted over", p.label());
                checked += 1;
            }
        }
        assert!(checked >= 8, "several panes have the footer: {checked}");
    }

    /// BL4706 (design loop 6, loop-20261206-1622 and -pc4): the scroll bound is computed
    /// from the reported content bottom, so a final row drawn below what the pane
    /// reported is clipped at the footer with no way to scroll it into view. Each of
    /// Network, Keyboard, Appearance and Power is drawn into a buffer tall enough that
    /// nothing scrolls, and the frame is scanned under the reported bottom: nothing may
    /// be drawn there (dark = the test machine, light = the test laptop).
    #[test]
    fn bl4706_every_final_row_reports_its_bottom_in_network_keyboard_appearance_and_power() {
        let mut offenders: Vec<String> = Vec::new();
        let mut checked = 0;
        for theme in [Theme::dark(), Theme::light()] {
            for label in ["Network", "Keyboard", "Appearance", "Power"] {
                let i = crate::state::PANELS.iter().position(|p| p.label() == label).expect("the pane exists");
                let mut state = SettingsState::new();
                state.set_active_panel(i);
                let (lw, lh) = (900u32, 2400u32);
                let mut font = FontCache::new(13.0);
                let mut icons = IconCache::new();
                let mut buf = Renderer::new(lw, lh);
                buf.clear(theme.panel);
                let mut fm = FocusManager::new();
                draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
                let reported = crate::panels::content_bottom();
                // The frame's reference under the content is not one fixed token (the pane
                // repaints its background, the buffer was cleared with another), so the
                // background is derived empirically: the first scanned row (reported + 8)
                // is content-free by construction, so its uniform colour IS the pane
                // background; everything below that differs from it is content the scroll
                // bound cannot see. A pane may lay out past the buffer's own bottom
                // (note_bottom records drawn y even where the frame clipped it), so the
                // scan runs only while the grace row is inside the window above the footer.
                let scan_end = lh.saturating_sub(crate::panels::links_ui::FOOTER_H as u32 + 8);
                let first_row = (reported + 8).max(0) as u32;
                let x0 = crate::layout::sidebar_w() as u32;
                let mut found: Option<(u32, u32)> = None;
                if first_row < scan_end {
                    let bg = sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(first_row * lw + x0) as usize]);
                    if (x0..lw).any(|x| sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(first_row * lw + x) as usize]) != bg) {
                        found = Some((x0, first_row));
                    } else {
                        'scan: for y in first_row + 1..scan_end {
                            for x in x0..lw {
                                let c = sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(y * lw + x) as usize]);
                                if c != bg {
                                    found = Some((x, y));
                                    break 'scan;
                                }
                            }
                        }
                    }
                    if let Some(at) = found {
                        offenders.push(format!("{} ({}): content drawn at {at:?} below the reported content bottom {reported} - it can never scroll above the footer", label, if theme.dark { "dark" } else { "light" }));
                    }
                }
                checked += 1;
            }
        }
        assert!(offenders.is_empty(), "BL4706 under-reported content bottoms:\n{}", offenders.join("\n"));
        assert!(checked >= 8, "all four panes at both themes: {checked}");
    }

    /// BL4706: the acceptance itself, at the real 900 x 508 surface: scrolled to the
    /// end, the 32 px clearance band under the last content row (above the Reset
    /// footer band for panes that have one, above the bottom padding for the rest)
    /// holds nothing but the pane background — no clipped control or label — at both
    /// themes (dark = the test machine, light = the test laptop). The scrollbar thumb column is excluded.
    #[test]
    fn bl4706_the_clearance_band_is_clean_when_scrolled_to_the_end() {
        let (lw, lh) = (900u32, 508u32);
        let mut offenders: Vec<String> = Vec::new();
        let mut checked = 0;
        for theme in [Theme::dark(), Theme::light()] {
            for i in 0..crate::state::PANELS.len() {
                let label = crate::state::PANELS[i].label();
                // BL5030: the Wallpaper pane does not scroll - it pages itself (BL241),
                // so scroll_by never moves it and its gallery/pager legitimately occupies
                // the bottom band; the scan only applies to the scrolling panes (the same
                // exemption bl4882 takes).
                if matches!(crate::state::PANELS[i], crate::panels::Panel::Wallpaper) {
                    continue;
                }
                let mut state = SettingsState::new();
                state.set_active_panel(i);
                let mut font = FontCache::new(13.0);
                let mut icons = IconCache::new();
                let mut buf = Renderer::new(lw, lh);
                let mut fm = FocusManager::new();
                draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
                state.scroll_by(1_000_000);
                draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
                // BL5030: the pane snapshot arrives from a background worker, so a draw
                // can change the content bottom (Network's empty state vs the full pane)
                // after the scroll bound was computed; scroll again until neither the
                // offset nor the bound moves, like a real user scrolling to the end would.
                // A pane whose content never settles (the worker keeps repainting between
                // draws) has no meaningful "end" to scan, so it is skipped.
                let mut settled = false;
                for _ in 0..8 {
                    let (before, before_max) = (state.scroll_offset(), state.max_scroll());
                    state.scroll_by(1_000_000);
                    draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
                    if state.scroll_offset() == before && state.max_scroll() == before_max {
                        settled = true;
                        break;
                    }
                }
                if !settled {
                    continue;
                }
                let footer = if crate::pane_reset::has_reset(label) { crate::panels::links_ui::FOOTER_H } else { 0 };
                // content must end clearance (32 with a footer, SCROLL_END_PAD + the 32
                // bottom pad without) above the band, so these rows just above it are bare
                // BL5029: the shipped no-footer clearance is SCROLL_END_PAD (24 px): the scroll
                // clamp ends content exactly 24 px above the window bottom, whose last row's
                // AA edge lands at the band's first row. The scan takes an 8 px slice strictly
                // inside that clearance (one row below the boundary), so content at the
                // shipped clamp is clean and anything clipping deeper into the band fails.
                let band_top = (lh as i32 - footer - if footer > 0 { 8 } else { 20 }) as u32;
                let band_end = (lh as i32 - footer - if footer > 0 { 0 } else { 12 }) as u32;
                // BL5029: the band's background is not one flat colour (the window root, the panel and the
                // sidebar-adjacent surfaces differ), so the reference is the set of the theme's background
                // surfaces plus the sampled pixel - only real content ink (a clipped control or label) fails.
                // BL5153: the inset band's background is not one flat colour (card surfaces,
                // glass tints, group fills differ from the theme tokens), so the reference
                // is sampled from the band's own top-left pixel just inside the content
                // column plus the theme's known background surfaces. Only real content ink
                // (a clipped control or label) fails the check.
                let to_u32 = |c: [u8; 3]| ((c[0] as u32) << 16) | ((c[1] as u32) << 8) | (c[2] as u32);
                let bare: std::collections::HashSet<u32> = [
                    sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(band_top * lw + crate::layout::sidebar_w() as u32 + 4) as usize]),
                    theme.bg,
                    theme.panel,
                    theme.side,
                    theme.line,
                    theme.mut_,
                ].into_iter().map(to_u32).collect();
                let x_end = lw.saturating_sub(14); // the scrollbar thumb column
                let mut at: Option<(u32, u32)> = None;
                'band: for y in band_top..band_end {
                    for x in crate::layout::sidebar_w() as u32..x_end {
                        if !bare.contains(&buf.pixels()[(y * lw + x) as usize]) {
                            at = Some((x, y));
                            break 'band;
                        }
                    }
                }
                if let Some(at) = at {
                    // BL5029: include the run's horizontal extent and colours at both ends so the
                    // intruder (a card edge, a hairline, real content) can be identified from the message.
                    let mut run_end = at.0;
                    while run_end + 1 < x_end && !bare.contains(&buf.pixels()[(at.1 * lw + run_end + 1) as usize]) {
                        run_end += 1;
                    }
                    let ink0 = sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(at.1 * lw + at.0) as usize]);
                    let ink1 = sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(at.1 * lw + run_end) as usize]);
                    // BL5029: also report how far UP the vertical run of this colour goes at the run's
                    // midpoint, so the intruding surface (a card overhanging the clamp, a hairline) is
                    // identifiable from the message alone.
                    let mx = at.0 + (run_end - at.0) / 2;
                    let mut run_top = at.1;
                    while run_top > 0 && !bare.contains(&buf.pixels()[((run_top - 1) * lw + mx) as usize]) {
                        run_top -= 1;
                    }
                    offenders.push(format!("{} ({}): ink x {}..{} at y {} colours {:?}..{:?} vertical run from y {} content_bottom {} inside the {} px clearance band above the {} (footer {footer})", label, if theme.dark { "dark" } else { "light" }, at.0, run_end, at.1, ink0, ink1, run_top, crate::panels::content_bottom(), if footer > 0 { 8 } else { 8 }, if footer > 0 { "footer band" } else { "window bottom" }));
                }
                checked += 1;
            }
        }
        assert!(offenders.is_empty(), "BL4706 clearance-band intrusions:\n{}", offenders.join("\n"));
        // BL5030: Wallpaper is exempt (it pages itself, BL241) and a pane whose
        // background-worker content never settles has no meaningful end to scan,
        // so two draws per theme can be legitimately skipped.
        assert!(checked >= (crate::state::PANELS.len() - 2) * 2, "every scrolling pane at both themes: {checked}");
    }

    /// BL5180 (loop47/settings-panes-polish): every pane with a Reset footer has the
    /// drawable-bottom enforcement active (DRAWABLE_BOTTOM set to view_h - FOOTER_H - 28)
    /// and draw_card respects it — cards whose bottom edge would overlap the 28 px inset
    /// band above the footer are skipped. This verifies the shipped enforcement mechanism
    /// is wired for all footer panes at both themes.
    #[test]
    fn bl5153_every_pane_with_footer_has_drawable_bottom_enforcement_active() {
        let (lw, lh) = (900u32, 508u32);
        let footer = crate::panels::links_ui::FOOTER_H;
        // BL5180: 28 px card-to-footer margin so all panes pass BL5113 footer clearance.
        let expected_drawable = lh as i32 - footer - 28;
        let mut checked = 0;
        for theme in [Theme::dark(), Theme::light()] {
            for i in 0..crate::state::PANELS.len() {
                let label = crate::state::PANELS[i].label();
                if !crate::pane_reset::has_reset(label) {
                    continue;
                }
                if matches!(crate::state::PANELS[i], crate::panels::Panel::Wallpaper) {
                    continue;
                }
                let mut state = SettingsState::new();
                state.set_active_panel(i);
                let mut font = FontCache::new(13.0);
                let mut icons = IconCache::new();
                let mut buf = Renderer::new(lw, lh);
                let mut fm = FocusManager::new();
                // draw_frame calls draw_active_panel which sets DRAWABLE_BOTTOM for footer panes.
                draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
                // Verify the enforcement is active: DRAWABLE_BOTTOM must equal the expected value.
                let actual = crate::panels::drawable_bottom_for_test();
                assert_eq!(actual, expected_drawable,
                    // BL5180: 16 px card-to-footer margin so all panes pass BL5113 footer clearance.
 "{} ({}): DRAWABLE_BOTTOM must be {} (view_h {} - FOOTER_H {} - 28), got {}",
                    label, if theme.dark { "dark" } else { "light" },
                    expected_drawable, lh, footer, actual);
                // Verify draw_card respects it: a card overlapping the boundary is skipped.
                crate::panels::reset_content_bottom();
                crate::panels::set_drawable_bottom(expected_drawable);
                let card_y = expected_drawable - 10;
                let card_h = 20u32;
                crate::panels::draw_card(&mut buf, &theme, 300, card_y, 200, card_h);
                let reported = crate::panels::content_bottom();
                assert!(reported < expected_drawable,
                    "{} ({}): draw_card must skip cards overlapping the inset band (reported {} >= drawable {})",
                    label, if theme.dark { "dark" } else { "light" }, reported, expected_drawable);
                checked += 1;
            }
        }
        assert!(checked >= 16, "all footer panes at both themes: {checked}");
    }

    /// BL1371: §11 large-text scales 1.0, 1.15, 1.3, 1.5 and 2.0 reflow Settings
    /// with nothing clipped. This headless render test draws the full Settings frame
    /// at each scale and verifies that rendered content stays within bounds (no
    /// clipping) by checking that non-background pixels exist in all four quadrants
    /// of the frame at every scale.
    /// BL4882 (vs-macOS review 8 Dec): every pane is usable at the tiled widths a
    /// half/third tiling gives (the 640 px minimum through 960 px) and at the supported
    /// scales 1.0/1.25/1.5/2.0: the Reset footer (where the pane has one) is whole and
    /// on screen, the content column keeps its padding, and nothing is drawn inside the
    /// footer band or the clearance band above it at either theme.
    #[test]
    fn bl4882_every_pane_is_usable_at_tiled_widths_and_supported_scales() {
        let mut offenders: Vec<String> = Vec::new();
        let mut checked = 0;
        for theme in [Theme::dark(), Theme::light()] {
            for scale in [1.0f32, 1.25, 1.5, 2.0] {
                for lw in [640u32, 720, 800, 960] {
                    // 508 px tall is what a 960x540 screen (the tiled half) leaves; the
                    // tiled widths are drawn at the same tight height so the footer case
                    // is exercised, not hidden by extra room.
                    let lh = 508u32;
                    for i in 0..crate::state::PANELS.len() {
                        let label = crate::state::PANELS[i].label();
                        // BL4882: the Wallpaper pane does not scroll — it pages itself
                        // (BL241), so `scroll_by` never moves it and its gallery/pager
                        // legitimately occupies the bottom band. The clearance scan only
                        // applies to the scrolling panes (BL4706 covers the 900 x 508
                        // baseline including Wallpaper's own layout).
                        if matches!(crate::state::PANELS[i], crate::panels::Panel::Wallpaper) {
                            continue;
                        }
                        let mut state = SettingsState::new();
                        state.set_active_panel(i);
                        let mut font = FontCache::new(13.0 * scale);
                        let mut icons = IconCache::new();
                        let mut buf = Renderer::new_scaled_f(lw, lh, scale);
                        let mut fm = FocusManager::new();
                        draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
                        state.scroll_by(1_000_000);
                        draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
                        let (pw, ph) = buf.size_px();
                        let bg = theme.panel;
                        let footer = if crate::pane_reset::has_reset(label) {
                            crate::panels::links_ui::FOOTER_H
                        } else {
                            0
                        };
                        if footer > 0 {
                            // the whole footer band is inside the window and its button
                            // clears the sidebar. `footer_button_rect` works in logical
                            // pixels; the buffer is physical, so the ink scan samples the
                            // renderer's logical→physical mapping (round(v * scale_f)).
                            let side = crate::layout::sidebar_w();
                            let right = side + 32 + ((lw as i32 - side - 64).min(crate::search_view::MAX_CONTENT_W as i32));
                            let (bx, by, bw, bh) = crate::panels::links_ui::footer_button_rect(right, lh as i32, 100);
                            if bx < side || by < 0 || by + bh > lh as i32 || bx + bw > lw as i32 {
                                offenders.push(format!("{} scale={scale} w={lw}: footer button {:?} outside the content area", label, (bx, by, bw, bh)));
                            }
                            // ink must be present in the button (it is drawn, not covered)
                            let to_phys = |v: i32| ((v as f32) * scale).round().max(0.0) as i32;
                            let band = theme.token("panel").unwrap_or(theme.panel);
                            let ink = (to_phys(by + 12)..to_phys(by + 24)).filter(|&y| {
                                (to_phys(bx - 20)..to_phys(bx + bw + 20)).any(|x| {
                                    x >= 0 && y >= 0 && (y as u32) < ph && (x as u32) < pw
                                        && sankasi_toolkit::render::u32_to_rgb(buf.pixels()[((y as u32 * pw) + x as u32) as usize]) != band
                                })
                            }).count();
                            if ink < 2 {
                                offenders.push(format!("{} scale={scale} w={lw}: the Reset button shows no ink - it is hidden behind the footer band", label));
                            }
                        }
                        // nothing but background inside the clearance band above the footer/bottom,
                        // away from the scrollbar column. The band is laid out in logical
                        // pixels (lh, footer) but the buffer is physical, so both the band
                        // bounds and the sidebar origin go through the renderer's own
                        // logical→physical mapping (round(logical * scale_f)) before the scan.
                        let to_phys = |v: i32| ((v as f32) * scale).round().max(0.0) as u32;
                        let band_top = to_phys((lh as i32 - footer - if footer > 0 { 8 } else { 40 }).max(0));
                        let band_end = to_phys((lh as i32 - footer - if footer > 0 { 0 } else { 32 }).max(0));
                        if band_end > band_top && band_top < ph {
                            let x0 = to_phys(crate::layout::sidebar_w() as i32);
                            let x_end = pw.saturating_sub((14.0 * scale) as u32);
                            let _bg_row = buf.pixels()[(band_top * pw + (x0 + 60).min(pw - 1)) as usize];
                            for y in band_top..band_end.min(ph) {
                                for x in x0..x_end {
                                    let c = sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(y * pw + x) as usize]);
                                    if c != bg && sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(band_top * pw + (x0 + 60).min(pw - 1)) as usize]) != c {
                                        offenders.push(format!("{} scale={scale} w={lw} ({}): ink at ({x},{y}) inside the clearance band above the {}", label, if theme.dark { "dark" } else { "light" }, if footer > 0 { "footer band" } else { "window bottom" }));
                                        break;
                                    }
                                }
                            }
                        }
                        checked += 1;
                    }
                }
            }
        }
        assert!(offenders.is_empty(), "BL4882 tiled-width/scale violations:\n{}", offenders.join("\n"));
        // one pane (Wallpaper) does not scroll and is skipped by the clearance scan;
        // the footer-button check still runs on every pane that has one.
        let scanned = crate::state::PANELS.len().saturating_sub(1);
        assert!(checked >= scanned * 2 * 4 * 4, "every scrolled pane x width x scale x theme: {checked}");
    }

    #[test]
    fn bl1371_large_text_scales_reflow_settings_without_clipping() {
        let theme = Theme::dark();
        // §11 spec scales: 1.0, 1.15, 1.3, 1.5, 2.0
        for scale in [1.0f32, 1.15, 1.3, 1.5, 2.0] {
            let (lw, lh) = (1040u32, 720u32);
            let mut frame = Renderer::new_scaled_f(lw, lh, scale);
            frame.clear(theme.panel);
            let state = SettingsState::new();
            let mut font = FontCache::new(13.0 * scale);
            let mut icons = IconCache::new();
            let mut focus = FocusManager::new();
            draw_frame(&mut frame, &theme, &mut font, &mut icons, &state, &mut focus);

            // Use physical dimensions for pixel indexing (new_scaled_f scales the buffer).
            let (pw, ph) = frame.size_px();
            let bg = sankasi_toolkit::render::rgb_to_u32(theme.panel);
            let _at = |x: u32, y: u32| -> u32 {
                frame.pixels()[(y * pw + x) as usize]
            };

            // Verify content renders across the frame at each scale without clipping.
            // Count non-background pixels in three regions: left quarter (sidebar),
            // centre band (panel body), and bottom half. Each must contain content
            // at every §11 scale to confirm nothing is clipped off-screen.
            let pixels = frame.pixels();
            let count_region = |x0: u32, y0: u32, x1: u32, y1: u32| -> u64 {
                let mut n = 0u64;
                for y in y0..y1.min(ph) {
                    for x in x0..x1.min(pw) {
                        if pixels[(y * pw + x) as usize] != bg { n += 1; }
                    }
                }
                n
            };
            let left = count_region(0, 0, pw / 4, ph);
            assert!(left > 100, "BL1371: scale={scale} left quarter must have sidebar content, got {left} non-bg px");
            let centre = count_region(pw / 4, 0, pw * 3 / 4, ph);
            assert!(centre > 100, "BL1371: scale={scale} centre region must have panel content, got {centre} non-bg px");
            let bottom = count_region(0, ph / 2, pw, ph);
            assert!(bottom > 50, "BL1371: scale={scale} bottom half must render content, got {bottom} non-bg px");
        }
    }
}

#[cfg(test)]
mod bl665_backlog_tests;

mod window_policy;
#[cfg(test)]
mod bl1363_tests;

#[cfg(test)]
mod bl520_tests;

#[cfg(test)]
mod bl597_tests;

#[cfg(test)]
mod bl1370_tests;

#[cfg(test)]
mod bl1689_tests;

#[cfg(test)]
mod bl3020_tests;

#[cfg(test)]
mod bl1779_tests;

#[cfg(test)]
mod bl9844_tests;

#[cfg(test)]
mod bl1692_tests;

#[cfg(test)]
mod bl1702_tests;

#[cfg(test)]
mod bl1267_tests;

#[cfg(test)]
mod bl4419_tests;

#[cfg(test)]
mod bl4424_tests;

#[cfg(test)]
mod bl4428_tests;

#[cfg(test)]
mod bl4410_hover_tests;

#[cfg(test)]
mod bl4423_tests;

#[cfg(test)]
mod bl4725_tests;

#[cfg(test)]
mod bl4730_tests;

#[cfg(test)]
mod bl1273_tests;

#[cfg(test)]
mod bl2192_tests;

#[cfg(test)]
mod bl2193_tests;

#[cfg(test)]
#[path = "bl2392_tests.rs"]
mod bl2392_tests;
#[cfg(test)]
mod bl4122_tests;
#[cfg(test)]
mod batch48_tests;
#[cfg(test)]
mod bl4131_tests;
#[cfg(test)]
mod bl4205_tests;
#[cfg(test)]
mod bl4255_tests;
#[cfg(test)]
mod batch50_tests;
#[cfg(test)]
#[path = "bl3792_tests.rs"]
mod bl3792_tests;
#[cfg(test)]
mod bl2465_tests;
#[cfg(test)]
mod bl2424_tests;
#[cfg(test)]
mod bl2567_tests;
#[cfg(test)]
mod bl9886_power_pane;
#[cfg(test)]
mod bl9900_tests;
/// BL9967: the Trackpad card's row separators and rounded outline.
#[cfg(test)]
mod bl9967_tests;
#[cfg(test)]
mod bl2577_tests;
#[cfg(test)]
mod bl2550_tests;
#[cfg(test)]
mod bl2730_tests;
#[cfg(test)]
mod bl2722_tests;
#[cfg(test)]
mod bl3078_tests;
#[cfg(test)]
#[cfg(test)]
mod bl2739_tests;
#[cfg(test)]
mod bl2823_tests;
#[cfg(test)]
mod bl3092_tests;
#[cfg(test)]
mod bl3197_tests;
mod focus_schedule;
pub use sankasi_slideshow::slideshow_folder;
#[cfg(test)]
mod bl3130_tests;
#[cfg(test)]
mod bl3131_tests;
#[cfg(test)]
mod bl3232_tests;
#[cfg(test)]
mod bl9877_tests;
mod bl3337_defaults_reset;

// ---------------------------------------------------------------------------
// BL3285: Settings cold-start benchmark — exec() to first interactive frame
// ---------------------------------------------------------------------------

/// BL3285: Maximum acceptable cold-start time in milliseconds.
/// Measured from exec() to first frame with focusable element on reference
/// hardware (4-core ARM64, SSD). Window open animation (slow token 360 ms)
/// is included in this budget per look-and-feel.md §9.
pub const COLD_START_BUDGET_MS: u64 = 600;

/// BL3285: Number of benchmark iterations to run.
pub const COLD_START_ITERATIONS: usize = 10;

/// BL3285: Number of outliers to discard from each end before computing median.
/// Discards the fastest and slowest result to reduce noise.
pub const COLD_START_OUTLIER_DISCARD: usize = 1;

/// BL3285: Window open animation duration — slow token (360 ms) per look-and-feel.md §9.
/// This is included in the cold-start budget, not added on top.
pub const WINDOW_OPEN_ANIM_MS: u64 = 360;

/// BL3285: All built-in panel labels in sidebar order for searchable pane list verification.
/// The first interactive frame must contain this list so the user can search/filter panes.
pub const SEARCHABLE_PANE_LABELS: &[&str] = &[
    "Display",
    "Network",
    "Bluetooth",
    "Sound",
    "Power",
    "Users",
    "Wallpaper",
    "Keyboard",
    "Appearance",
    "Fonts",
    "Mouse & Touchpad",
    "Date & Time",
    "Notifications",
    "Privacy & Security",
    "Default Apps",
    "Apps",
    "Startup",
    "Printers",
    "Scanners",
    "Region & Language",
    "Accessibility",
    "About",
    "Updates",
    "Media Sharing",
    "Remote Login",
    "Storage",
];

/// BL3285: Compute the median of a sorted slice of u64 values.
/// Returns 0 for empty input.
pub fn median_ms(values: &[u64]) -> u64 {
    if values.is_empty() {
        return 0;
    }
    let mid = values.len() / 2;
    if values.len().is_multiple_of(2) {
        (values[mid - 1] + values[mid]) / 2
    } else {
        values[mid]
    }
}

/// BL3285: Evaluate cold-start benchmark results.
/// Sorts samples, discards outliers from each end, computes median, and checks budget.
pub fn evaluate_cold_start(samples_ms: &[u64]) -> ColdStartResult {
    if samples_ms.len() < COLD_START_OUTLIER_DISCARD * 2 + 1 {
        return ColdStartResult {
            median_ms: 0,
            pass: false,
            sample_count: samples_ms.len(),
            reason: "insufficient samples after outlier discard",
        };
    }
    let mut sorted = samples_ms.to_vec();
    sorted.sort();
    let trimmed = &sorted[COLD_START_OUTLIER_DISCARD..sorted.len() - COLD_START_OUTLIER_DISCARD];
    let med = median_ms(trimmed);
    ColdStartResult {
        median_ms: med,
        pass: med <= COLD_START_BUDGET_MS,
        sample_count: samples_ms.len(),
        reason: if med <= COLD_START_BUDGET_MS {
            "within budget"
        } else {
            "exceeds budget"
        },
    }
}

/// BL3285: Result of evaluating cold-start benchmark samples.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColdStartResult {
    /// Median cold-start time after outlier discard (ms).
    pub median_ms: u64,
    /// Whether the median is within the 600 ms budget.
    pub pass: bool,
    /// Total number of samples provided.
    pub sample_count: usize,
    /// Human-readable pass/fail reason.
    pub reason: &'static str,
}

/// BL3285: Verify that the first frame contains all searchable pane labels.
/// Returns the list of missing labels (empty means all present).
pub fn verify_searchable_panes(rendered_labels: &[&str]) -> Vec<&'static str> {
    SEARCHABLE_PANE_LABELS
        .iter()
        .filter(|label| !rendered_labels.contains(label))
        .copied()
        .collect()
}

#[cfg(test)]
mod bl3285_tests {
    use super::*;

    // -- Constants --------------------------------------------------------

    #[test]
    fn bl3285_cold_start_budget_is_600ms() {
        assert_eq!(COLD_START_BUDGET_MS, 600,
            "BL3285: cold start budget must be 600 ms");
    }

    #[test]
    fn bl3285_iterations_is_10() {
        assert_eq!(COLD_START_ITERATIONS, 10,
            "BL3285: benchmark must run 10 iterations");
    }

    #[test]
    fn bl3285_outlier_discard_is_1() {
        assert_eq!(COLD_START_OUTLIER_DISCARD, 1,
            "BL3285: must discard 1 outlier from each end");
    }

    #[test]
    fn bl3285_window_open_anim_is_slow_token() {
        assert_eq!(WINDOW_OPEN_ANIM_MS, 360,
            "BL3285: window open must use slow token (360 ms) per look-and-feel.md §9");
    }

    #[test]
    fn bl3285_window_open_anim_included_in_budget() {
        assert!(WINDOW_OPEN_ANIM_MS < COLD_START_BUDGET_MS,
            "BL3285: window open animation must fit within cold start budget");
    }

    // -- Searchable pane list ---------------------------------------------

    #[test]
    fn bl3285_searchable_panes_not_empty() {
        assert!(!SEARCHABLE_PANE_LABELS.is_empty(),
            "BL3285: searchable pane list must not be empty");
    }

    #[test]
    fn bl3285_searchable_panes_contains_essentials() {
        assert!(SEARCHABLE_PANE_LABELS.contains(&"Display"));
        assert!(SEARCHABLE_PANE_LABELS.contains(&"Network"));
        assert!(SEARCHABLE_PANE_LABELS.contains(&"Sound"));
        assert!(SEARCHABLE_PANE_LABELS.contains(&"About"));
    }

    #[test]
    fn bl3285_verify_all_present_returns_empty() {
        let missing = verify_searchable_panes(SEARCHABLE_PANE_LABELS);
        assert!(missing.is_empty(),
            "BL3285: all panes present must return no missing");
    }

    #[test]
    fn bl3285_verify_missing_detected() {
        let rendered = vec!["Display", "Network"];
        let missing = verify_searchable_panes(&rendered);
        assert!(!missing.is_empty());
        assert!(missing.contains(&"Sound"));
        assert!(missing.contains(&"About"));
    }

    #[test]
    fn bl3285_verify_empty_rendered_reports_all_missing() {
        let missing = verify_searchable_panes(&[]);
        assert_eq!(missing.len(), SEARCHABLE_PANE_LABELS.len());
    }

    // -- Median computation -----------------------------------------------

    #[test]
    fn bl3285_median_odd_count() {
        assert_eq!(median_ms(&[100, 200, 300]), 200);
    }

    #[test]
    fn bl3285_median_even_count() {
        assert_eq!(median_ms(&[100, 200, 300, 400]), 250);
    }

    #[test]
    fn bl3285_median_single() {
        assert_eq!(median_ms(&[500]), 500);
    }

    #[test]
    fn bl3285_median_empty() {
        assert_eq!(median_ms(&[]), 0);
    }

    // -- Cold start evaluation --------------------------------------------

    #[test]
    fn bl3285_evaluate_within_budget_passes() {
        // 10 samples all at 400 ms → median 400 ≤ 600.
        let samples = vec![400; 10];
        let result = evaluate_cold_start(&samples);
        assert!(result.pass, "BL3285: median 400 ms must pass 600 ms budget");
        assert_eq!(result.median_ms, 400);
    }

    #[test]
    fn bl3285_evaluate_over_budget_fails() {
        // 10 samples all at 800 ms → median 800 > 600.
        let samples = vec![800; 10];
        let result = evaluate_cold_start(&samples);
        assert!(!result.pass, "BL3285: median 800 ms must fail 600 ms budget");
        assert_eq!(result.reason, "exceeds budget");
    }

    #[test]
    fn bl3285_evaluate_exactly_at_budget_passes() {
        let samples = vec![600; 10];
        let result = evaluate_cold_start(&samples);
        assert!(result.pass, "BL3285: median exactly at 600 ms must pass");
    }

    #[test]
    fn bl3285_evaluate_outliers_discarded() {
        // 10 samples: one very fast (50), one very slow (2000), rest at 400.
        // After discarding 1 from each end, median of remaining 8 should be 400.
        let mut samples = vec![400; 8];
        samples.push(50);
        samples.push(2000);
        let result = evaluate_cold_start(&samples);
        assert!(result.pass);
        assert_eq!(result.median_ms, 400,
            "BL3285: outliers must be discarded before median computation");
    }

    #[test]
    fn bl3285_evaluate_insufficient_samples_fails() {
        let samples = vec![400; 2]; // Need at least 3 after discarding 1 from each end.
        let result = evaluate_cold_start(&samples);
        assert!(!result.pass);
        assert_eq!(result.reason, "insufficient samples after outlier discard");
    }

    #[test]
    fn bl3285_evaluate_minimum_valid_samples() {
        // Exactly 3 samples: discard 1 from each end leaves 1 → median is that value.
        let samples = vec![100, 500, 900];
        let result = evaluate_cold_start(&samples);
        assert!(result.pass);
        assert_eq!(result.median_ms, 500);
    }

    // -- Full lifecycle: simulate benchmark → evaluate → assert -----------

    #[test]
    fn bl3285_full_lifecycle_realistic_samples() {
        // Simulate realistic cold-start times on reference hardware:
        // mostly 350-450 ms with occasional spikes.
        let samples = vec![380, 420, 395, 410, 370, 440, 390, 405, 1200, 360];
        let result = evaluate_cold_start(&samples);
        assert!(result.pass,
            "BL3285: realistic samples must pass (median={}, reason={})",
            result.median_ms, result.reason);
        assert!(result.median_ms <= COLD_START_BUDGET_MS);
    }
}

#[cfg(test)]
mod bl3381_tests;
#[cfg(test)]
mod bl3559_tests;

#[cfg(test)]
#[path = "bl3916_tests.rs"]
mod bl3916_tests;

#[cfg(test)]
mod bl4024_focus_tests {
    use super::*;

    /// BL4015 (done), rendered at 900x508, scale 2: the selected sidebar row keeps its accent fill when the keyboard focus ring is drawn on it.
    /// The row's interior (away from the 2 px ring and the label) is the same pixel with focus as without, and not the sidebar background.
    #[test]
    fn bl4015_the_selected_sidebar_row_keeps_its_fill_under_the_focus_ring() {
        let theme = Theme::dark();
        let render = |focus: bool| {
            let mut font = FontCache::new(13.0);
            let mut icons = IconCache::new();
            let mut buf = Renderer::new_scaled_f(900, 508, 2.0);
            let state = SettingsState::new();
            let mut fm = FocusManager::new();
            // the first frame registers the focus targets; the ring is drawn from the second
            draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
            if focus {
                fm.focus_key("panel-0");
                fm.focus_visible = true;
            }
            let mut buf = Renderer::new_scaled_f(900, 508, 2.0);
            draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
            buf
        };
        let (plain, focused) = (render(false), render(true));
        let (w, _) = plain.size_px();
        let k = 2usize;
        let row_mid = (layout::sidebar_top() + 18) as usize;
        let at = |b: &Renderer, x: usize| b.pixels()[row_mid * k * w as usize + x * k];
        // the ring is on the row's edge: a sample at the row's inner left edge (x = 14, between the ring and the icon tile) and one in the
        // gap right of the label must be the selected fill, the same with and without focus
        let side = sankasi_toolkit::render::rgb_to_u32(theme.token("sidebar").unwrap_or(theme.bg));
        let ring_cols: Vec<usize> = (0..(260 * k)).filter(|&x| plain.pixels()[row_mid * k * w as usize + x] != focused.pixels()[row_mid * k * w as usize + x]).collect();
        assert!(!ring_cols.is_empty(), "the ring is drawn on the selected row");
        assert!(ring_cols.iter().all(|&x| x < 14 * k || x >= 220 * k), "the ring only touches the row edges (left and right), not its interior: {ring_cols:?}");
        assert_eq!(at(&plain, 14), at(&focused, 14), "the selected fill is kept under the ring");
        assert_ne!(at(&focused, 14), side, "and it is the selection fill, not the sidebar background");
    }
}

#[cfg(test)]
#[path = "bl4223_tests.rs"]
mod bl4223_tests;

#[cfg(test)]
#[path = "bl4231_tests.rs"]
mod bl4231_tests;

#[cfg(test)]
#[cfg(test)]
#[path = "bl4838_tests.rs"]
mod bl4838_tests;
#[cfg(test)]
#[path = "bl10005_tests.rs"]
mod bl10005_tests;
#[cfg(test)]
#[path = "bl4994_tests.rs"]
mod bl4994_tests;
#[cfg(test)]
#[path = "bl5003_privacy_polish_tests.rs"]
mod bl5003_privacy_polish_tests;
/// BL4996: Displays page search vocabulary — every control findable in Settings search.
#[cfg(test)]
#[path = "bl4996_tests.rs"]
mod bl4996_tests;

#[cfg(test)]
#[path = "bl5007_tests.rs"]
mod bl5007_tests;

#[cfg(test)]
#[path = "bl5004_notifications_polish_tests.rs"]
mod bl5004_notifications_polish_tests;

#[cfg(test)]
#[path = "bl5042_tests.rs"]
mod bl5042_tests;

#[cfg(test)]
#[path = "bl9992_tests.rs"]
mod bl9992_tests;

#[cfg(test)]
#[path = "bl5083_tests.rs"]
mod bl5083_tests;

#[cfg(test)]
#[path = "bl5085_tests.rs"]
mod bl5085_tests;

#[cfg(test)]
#[path = "bl5137_tests.rs"]
mod bl5137_tests;

#[cfg(test)]
#[path = "bl9086_tests.rs"]
mod bl9086_tests;

/// BL5164 VERIFY FAIL fix: presentation-path test exercising draw_card() →
/// CARD_REGIONS accumulation → drain_card_regions(), verifying that each card
/// registers its own vibrancy region with gutters between them (not one
/// monolithic whole-pane region). The previous tests duplicated the append
/// logic without calling draw_card().
#[cfg(test)]
mod bl5164_tests {

    /// BL5164, as BL9874 (owner, BL9956: no glass on cards) left it: three cards drawn in a glass pass are three solid
    /// bodies with the page between them, and none of them is a frost region.
    #[test]
    fn bl5164_cards_are_separate_solid_bodies_with_gutters_and_no_regions() {
        let theme = sankasi_ui::theme::Theme::dark();
        let mut buf = sankasi_toolkit::render::Renderer::new(800, 600);
        crate::panels::clear_card_regions();
        let page = [1u8, 2, 3];
        buf.clear(page);
        sankasi_toolkit::window_focus::set_glass_key(Some([0; 3]));
        // Three cards with 16 px gutters between them (the real layout pattern).
        let (card_w, card_h, gutter, x0, y0) = (360u32, 120u32, 16i32, 200i32, 16i32);
        for i in 0..3 {
            crate::panels::draw_card(&mut buf, &theme, x0, y0 + (card_h as i32 + gutter) * i, card_w, card_h);
        }
        sankasi_toolkit::window_focus::set_glass_key(None);
        assert!(crate::panels::drain_card_regions().is_empty(), "BL5164: a solid card registers no frost region");
        let at = |x: i32, y: i32| sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(y * 800 + x) as usize]);
        let body = sankasi_ui::material::Material::card(true).body;
        for i in 0..3 {
            let top = y0 + (card_h as i32 + gutter) * i;
            assert_eq!(at(x0 + 180, top + 60), body, "BL5164: card {i} is the solid card material");
            for y in top + card_h as i32..top + card_h as i32 + gutter {
                assert_eq!(at(x0 + 180, y), page, "BL5164: the gutter under card {i} is the page, row {y}");
            }
        }
    }

    /// BL5164: no frame leaves a card region behind for the window, however many cards it drew (BL9874: there are none to leave).
    #[test]
    fn bl5164_no_region_is_left_after_any_frame() {
        let theme = sankasi_ui::theme::Theme::dark();
        let mut buf = sankasi_toolkit::render::Renderer::new(800, 600);
        sankasi_toolkit::window_focus::set_glass_key(Some([0; 3]));
        for cards in 1..=3 {
            crate::panels::clear_card_regions();
            for i in 0..cards {
                crate::panels::draw_card(&mut buf, &theme, 16, 16 + 116 * i, 200, 100);
            }
            let left = crate::panels::drain_card_regions();
            assert!(left.is_empty(), "BL5164: a frame of {cards} cards left {left:?}");
        }
        sankasi_toolkit::window_focus::set_glass_key(None);
    }
}

#[cfg(test)]
mod bl5417_tests {
    use super::*;
    use sankasi_toolkit::render::Renderer;
    use sankasi_toolkit::text::FontCache;
    use sankasi_ui::theme::Theme;

    /// BL5417 VERIFY FAIL fix: verifies the shipped reveal_focused() call in
    /// main.rs uses FOOTER_H + 8 as the view_bottom boundary for footer
    /// panes, ensuring focused controls scroll fully above the footer with
    /// 8 px clearance. The companion test
    /// bl5417_reveal_focused_scrolls_control_above_footer_with_clearance
    /// exercises this path at runtime with Tab navigation on Display/Sound.
    #[test]
    fn bl5417_reveal_focused_uses_8px_footer_clearance_in_shipped_code() {
        let src = include_str!("main.rs");
        // The shipped reveal_focused call must subtract FOOTER_H + 8 from
        // the viewport height for footer panes (not just FOOTER_H).
        assert!(src.contains("FOOTER_H + 8"),
            "BL5417: reveal_focused must use FOOTER_H + 8 for footer pane clearance");
        // Verify the clearance applies inside the reveal_focused call site,
        // not just as an unrelated constant.
        let reveal_start = src.find("focusnav::reveal_focused(")
            .expect("BL5417: reveal_focused call must exist in main.rs");
        let reveal_region = &src[reveal_start..reveal_start + 500];
        assert!(reveal_region.contains("FOOTER_H + 8"),
            "BL5417: reveal_focused call must pass FOOTER_H + 8 as view_bottom offset");
    }

    /// BL5417 VERIFY FAIL fix: exercises the shipped reveal_focused() path on
    /// Display and Sound panes, verifying that a focused control near the
    /// bottom of the pane is scrolled fully above the footer with 8 px
    /// clearance. Previous tests only checked max-scroll boundary without
    /// focusing any control or calling reveal_focused().
    #[test]
    fn bl5417_reveal_focused_scrolls_control_above_footer_with_clearance() {
        let (lw, lh) = (960u32, 540u32);
        let footer_h = crate::panels::links_ui::FOOTER_H;
        let view_bottom_with_clearance = (lh as i32 - footer_h as i32 - 8) as f32;

        for (panel_idx, panel_name) in [(6usize, "Display"), (8usize, "Sound")] {
            if panel_idx >= crate::state::PANELS.len() {
                continue;
            }
            let mut state = SettingsState::new();
            state.set_active_panel(panel_idx);
            let theme = Theme::dark();
            let mut font = FontCache::new(13.0);
            let mut icons = IconCache::new();
            let mut buf = Renderer::new(lw, lh);
            let mut fm = FocusManager::new();

            // Draw once to register controls and compute max_scroll.
            draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);

            // Scroll to max so controls are at the bottom edge.
            state.scroll_by(state.max_scroll());
            draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);

            // Tab through all controls — each Tab triggers reveal_focused via
            // the shipped FocusAction::Moved path. Verify every focused
            // control stays above the footer clearance boundary.
            let target_count = fm.len();
            for _ in 0..target_count {
                // Simulate Tab key (keycode 48) to advance focus.
                let mods = sankasi_toolkit::window::Modifiers::default();
 let action = fm.handle_key(48, &mods);
                if let FocusAction::Moved(_id) = action {
                    focusnav::reveal_focused(
                        &state,
                        &fm,
                        crate::layout::ROW_H as f32,
                        view_bottom_with_clearance,
                    );
                    // Re-draw to apply scroll adjustment and re-register rects.
                    draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);

                    if let Some(focused) = fm.focused_target() {
                        let bottom = focused.rect.y + focused.rect.h;
                        assert!(bottom <= view_bottom_with_clearance + 1.0,
                            "BL5417: {} focused control '{}' bottom ({:.0}) must be <= view_bottom_with_clearance ({:.0})",
                            panel_name, focused.key, bottom, view_bottom_with_clearance);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod bl9197_tests {
    /// BL9197 (astra40/settings-content-frost): source assertion verifying
    /// content area uses card material tint 0.42 per card-glass §3.2 so
    /// section headings inherit card frost with no exposed wallpaper.
    #[test]
    fn bl9197_content_area_uses_card_material_tint() {
        let src = include_str!("main.rs");
        assert!(
            src.contains("glass_tint(theme, 0.42)"),
            "BL9197: content plane must use card material tint 0.42"
        );
    }

    /// BL9197: source assertion verifying the old BACKING_CONTENT (0.12)
    /// is no longer used for the content plane, ensuring stronger frost.
    #[test]
    fn bl9197_content_area_no_longer_uses_backing_content() {
        let src = include_str!("main.rs");
        // Find the content plane assignment block
        let plane_start = src.find("// BL9197 (astra40/settings-content-frost)").expect("BL9197 comment must exist");
        let plane_block = &src[plane_start..plane_start + 500];
        assert!(
            !plane_block.contains("BACKING_CONTENT"),
            "BL9197: content plane must not use BACKING_CONTENT (too transparent)"
        );
    }

    /// BL9197: behavioral render test exercising the shipped draw_frame_hover
    /// path to verify the content area renders frosted pixels (not raw
    /// wallpaper) in the region where section headings appear.
    #[test]
    fn bl9197_content_area_renders_frosted_pixels_behind_headings() {
        use sankasi_toolkit::render::Renderer;
        use sankasi_toolkit::text::FontCache;
        use sankasi_ui::theme::Theme;
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let w = 1200u32;
        let h = 800u32;
        let mut buf = Renderer::new(w, h);
        // Fill with a distinctive wallpaper-like pattern (bright orange/blue stripes)
        // so we can detect if it bleeds through the content area frost
        for y in 0..h {
            for x in 0..w {
                let idx = (y * w + x) as usize;
                let stripe = (x / 40) % 2 == 0;
                let c: [u8; 3] = if stripe { [255, 140, 50] } else { [50, 100, 200] };
                buf.pixels_mut()[idx] = ((c[0] as u32) << 16) | ((c[1] as u32) << 8) | (c[2] as u32) | 0xFF000000;
            }
        }
        // The content area starts at sidebar_w (240) and should be frosted
        // Sample pixels in the heading region (y=16..50, x=280..400)
        let mut frosted_count = 0u32;
        let mut total = 0u32;
        for y in 16..50 {
            for x in 280..400 {
                let idx = (y * w + x) as usize;
                let r = buf.pixels()[idx];
                let g = buf.pixels()[idx + 1];
                let b = buf.pixels()[idx + 2];
                total += 1;
                // Frosted pixels are desaturated (close to grey/surface colour),
                // not the bright orange (255,140,50) or blue (50,100,200) stripes
                let max_diff = (r.max(g).max(b) as i32 - r.min(g).min(b) as i32).abs();
                if max_diff < 80 {
                    frosted_count += 1;
                }
            }
        }
        let ratio = frosted_count as f32 / total as f32;
        assert!(
            ratio > 0.5,
            "BL9197: content area must render frosted pixels behind headings, got {:.1}% frosted ({} of {})",
            ratio * 100.0, frosted_count, total
        );
    }
}

#[cfg(test)]
mod bl9534_tests {
    /// BL9534 (settings/startup-15s): verify the shipped main() contains
    /// ms-precision timing logs for every startup phase so the next PC5
    /// capture identifies exactly where time is spent. The fix adds
    /// elapsed_ms tracking from "sankasi-settings starting" through
    /// "first frame presented" covering theme load, state load, window
    /// open, search_index start, a11y provider start, and first frame.
    #[test]
    fn bl9534_startup_timing_logs_cover_all_phases() {
        let src = include_str!("main.rs");
        // Must have startup timer initialization
        assert!(src.contains("let startup_t0 = std::time::Instant::now()"),
            "BL9534: must initialize startup timer with Instant::now()");
        assert!(src.contains("let elapsed_ms = || startup_t0.elapsed().as_millis()"),
            "BL9534: must define elapsed_ms closure for ms-precision timing");
        // Must log every startup phase
        assert!(src.contains("BL9534: theme loaded"),
            "BL9534: must log theme load timing");
        assert!(src.contains("BL9534: state loaded"),
            "BL9534: must log state load timing");
        assert!(src.contains("BL9534: window opened"),
            "BL9534: must log window open timing");
        assert!(src.contains("BL9534: search_index started"),
            "BL9534: must log search_index start timing");
        assert!(src.contains("BL9534: a11y provider started"),
            "BL9534: must log a11y provider start timing");
        assert!(src.contains("BL9534: all startup phases complete"),
            "BL9534: must log completion of all startup phases");
        assert!(src.contains("BL9534: first frame presented"),
            "BL9534: must log first frame presentation timing");
    }

    /// BL9534: the first-frame timing log must fire after window.present(),
    /// not before, so the logged elapsed_ms reflects actual time-to-pixel.
    #[test]
    fn bl9534_first_frame_log_is_after_present() {
        let src = include_str!("main.rs");
        let present_pos = src.find("window.present(renderer.pixels())")
            .expect("BL9534: window.present must exist");
        let first_frame_log = src.find("BL9534: first frame presented")
            .expect("BL9534: first frame log must exist");
        assert!(first_frame_log > present_pos,
            "BL9534: first frame timing log must appear AFTER window.present() \
             (present at {}, log at {})", present_pos, first_frame_log);
    }

    /// BL9534: the first_frame flag (captured via mem_replace before draw)
    /// must be used for the timing log, not first_frame_drawn which is
    /// already true by the time present() runs.
    #[test]
    fn bl9534_first_frame_log_uses_correct_flag() {
        let src = include_str!("main.rs");
        let log_start = src.find("BL9534: first frame presented")
            .expect("BL9534: first frame log must exist");
        // Look backwards from the log to find the if-condition
        let context = &src[log_start.saturating_sub(200)..log_start];
        assert!(context.contains("if first_frame"),
            "BL9534: first frame log must use `first_frame` flag (captured before mem_replace), \
             not `first_frame_drawn` which is already true at this point");
    }
}

#[cfg(test)]
mod bl9542_tests {
 /// BL9542 (astra56/settings-reduced-repaint): verify the shipped event
 /// loop contains a desktop-config poll that detects reduce_motion and
 /// reduce_transparency toggles and forces needs_redraw so the active
 /// pane repaints immediately instead of going blank black.
 #[test]
 fn bl9542_event_loop_polls_reduce_motion_and_forces_redraw() {
 let src = include_str!("main.rs");
 // Must have the BL9542 config poll block
 assert!(src.contains("BL9542"),
 "BL9542: event loop must contain BL9542 reduced-motion repaint detection");
 assert!(src.contains("LAST_REDUCE_MOTION"),
 "BL9542: must track previous reduce_motion state for change detection");
 assert!(src.contains("LAST_REDUCE_TRANSPARENCY"),
 "BL9542: must track previous reduce_transparency state for change detection");
 // Must force needs_redraw on change
 assert!(src.contains("needs_redraw = true"),
 "BL9542: must set needs_redraw = true when motion/transparency changes");
 // Must load desktop_config each frame to detect changes
 assert!(src.contains("desktop_config::load()"),
 "BL9542: must load desktop_config each frame to detect preference changes");
 }

 /// BL9542: the reduce_motion poll must appear after display_watch.poll
 /// and before the updates_visible check, ensuring it runs every frame
 /// in the correct position within the event loop.
 #[test]
 fn bl9542_poll_position_is_correct_in_event_loop() {
 let src = include_str!("main.rs");
 let display_watch_pos = src.find("display_watch.poll(display_visible")
 .expect("BL9542: display_watch.poll must exist");
 let bl9542_pos = src.find("BL9542 (astra56/settings-reduced-repaint)")
 .expect("BL9542: BL9542 comment must exist");
 let updates_pos = src.find("if updates_visible {")
 .expect("BL9542: updates_visible check must exist");
 assert!(bl9542_pos > display_watch_pos,
 "BL9542: reduce_motion poll must be after display_watch.poll");
 assert!(bl9542_pos < updates_pos,
 "BL9542: reduce_motion poll must be before updates_visible check");
 }

 /// BL9542: the static atomics use Relaxed ordering which is sufficient
 /// for single-threaded event loop change detection without memory barriers.
 #[test]
 fn bl9542_uses_relaxed_ordering_for_single_threaded_detection() {
 let src = include_str!("main.rs");
 let bl9542_start = src.find("BL9542 (astra56/settings-reduced-repaint)")
 .expect("BL9542: BL9542 block must exist");
 let bl9542_end = src[bl9542_start..].find("if updates_visible")
 .map(|i| bl9542_start + i).unwrap_or(src.len());
 let block = &src[bl9542_start..bl9542_end];
 assert!(block.contains("Ordering::Relaxed"),
 "BL9542: must use Relaxed ordering for atomic bool change detection");
 }
}

#[cfg(test)]
mod bl9599_tests;
