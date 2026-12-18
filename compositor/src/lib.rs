#![allow(unused_variables, unused_mut, unused_imports, dead_code)]
#![allow(clippy::type_complexity, clippy::single_match, clippy::map_identity)]
#![allow(clippy::unnecessary_cast, clippy::suspicious_open_options)]
#![allow(clippy::items_after_test_module, clippy::expect_fun_call)]
#![allow(clippy::collapsible_match)]
#![allow(clippy::new_without_default)]
#![allow(clippy::too_many_arguments)]
#![allow(clippy::identity_op)]
#![allow(clippy::manual_range_contains)]
#![allow(clippy::needless_range_loop)]
//! Sankasi compositor library crate (row 575).
//!
//! Exposes backend, state and shell modules for testing and integration.
//! The binary entry point is in main.rs; this lib.rs exists solely to
//! enable `cargo test --lib` for unit tests embedded in each module.

// Row 582: many structs, enums and functions are defined as public API surface
// for future compositor integration (desktop-actions, XWayland, decorations,
// catalogue parsing). Suppress dead_code at crate level rather than per-item.

#[cfg(feature = "wayland")]
/// Tests that change the process-wide HOME (or XDG_CONFIG_HOME) hold this for their whole run, so two of them never
/// interleave (one's temporary HOME was read or removed by the other: `live_theme_switch_updates_platform_look` failed
/// with "No such file" only when the suite ran in parallel). Poison-tolerant: a failed test must not fail the next.
#[cfg(test)]
pub(crate) fn home_guard() -> std::sync::MutexGuard<'static, ()> {
    static HOME: std::sync::Mutex<()> = std::sync::Mutex::new(());
    HOME.lock().unwrap_or_else(|e| e.into_inner())
}

/// Settings sources that the compositor includes by path (wlr_outputs) read the environment through `crate::tenv`: the same
/// per-thread lookup as the settings crate, so those tests do not share process-wide env state (BL1728).
#[cfg(test)]
#[path = "../../apps/settings/src/tenv.rs"]
pub mod tenv;

/// BL1826: the environment lookup `seat::clip_ctl` (one file shared with Settings) reads through: the per-thread test
/// environment under test, the process environment otherwise.
pub(crate) mod clip_env {
    #[cfg(test)]
    pub use crate::tenv::var;
    #[cfg(not(test))]
    pub fn var(name: &str) -> Result<String, std::env::VarError> {
        std::env::var(name)
    }
}
#[cfg(test)]
mod test_env;
pub mod a11y_protocol;
pub mod accessibility;
pub mod autostart;
pub mod backend;
pub mod bigcache;
pub mod app_switch_latency;
pub mod budget;
#[cfg(feature = "wayland")]
pub mod probe;
pub mod frame_session;
pub mod capture;
pub mod capture_notify;
pub mod osk_autoshow;
pub mod osk_feedback;
pub mod osk_access;
/// BL2691: OSK layout (QWERTY/AZERTY), sticky modifiers, locale switching.
pub mod osk_layout;
pub mod sounds;
pub mod client_text;
pub mod colour;
pub mod night_light;
pub mod config;
/// S14: the trusted consent surface.
pub mod consent;
/// BL86: ext-image-copy-capture-v1 protocol server for modern screen capture.
#[cfg(feature = "wayland")]
pub mod ext_image_copy_capture;
#[cfg(feature = "wayland")]
pub mod gamma_control;
pub mod data_label;
/// BL86: xdg-desktop-portal ScreenCast D-Bus service for PipeWire-based screen sharing.
pub mod portal_screencast;
pub mod decode;
pub mod denials;
pub mod desk_state;
pub mod game_mode;
pub mod gpu;
pub mod hang;
pub mod icon_theme;
pub mod ipc_channel;
pub mod input;
pub mod trackpad_gestures;
pub mod touchpad_raw;
mod kinetic_scroll;
pub mod vt;
#[cfg(feature = "wayland")]
pub mod input_method_protocol;
pub mod inspect;
pub mod inspect_fluid;
pub mod inspect_socket;
// TS5–TS12: tessera arrangement decisions wired into the compositor
pub mod installed_app;
pub mod launch_socket;
pub mod layer_shell;
pub mod shell_trust;
pub mod layout_tx;
pub mod logfile;
pub mod motion_protocol;
pub mod sheaf_transition;
pub mod transition_protocol;
pub mod occlusion;
pub(crate) mod bar_watchdog;
pub(crate) mod airplane_key;
pub(crate) mod level_osd;
#[cfg(test)]
mod frame_bench_tests;
pub mod offscreen_frame;
pub mod or10;
pub mod touch_gesture;
pub mod frame_rates;
pub mod telemetry;
pub mod spring_load;
#[cfg(feature = "wayland")]
pub mod output_management;
pub(crate) mod output_power;
pub(crate) mod battery_budget;
pub(crate) mod suspend_resume;
pub(crate) mod thermal_throttle;
pub mod or12;
pub mod output;
pub mod live_regions;
pub mod output_hotplug;
pub mod degraded_gpu;
pub mod shortcut_overlay;
pub mod gesture_feedback;
pub mod display_arrangement;
pub mod palette;
pub mod pane_link;
pub mod perf;
pub mod picker_door;
pub mod portal_capture_door;
pub mod platform_client;
#[cfg(feature = "wayland")]
pub mod prewarm_wiring;
pub mod priority;
pub mod remote;
#[cfg(feature = "wayland")]
pub mod screencopy_protocol;
pub mod session_lock_protocol;
pub mod seat;
pub mod session;
pub mod session_restore;
pub mod zoom;
pub mod glass_metrics;
pub mod material_report;
pub mod scene_dump;
pub mod window_menu;
/// BL4799: the input-source popover (Super+K): active source, other enabled sources, a Settings action.
pub mod input_source_menu;
pub mod elevation_profile;
pub mod low_memory;
pub mod shell;
pub mod shell_clients;
pub mod sink;
pub mod ssd;
pub mod stall;
pub mod damage_stats;
pub mod startup_clock;
pub mod a11y_bridge;
#[cfg(test)]
mod bl3437_tests;
#[cfg(test)]
mod bl3463_tests;
pub mod a11y_keyboard;
pub mod boot_handoff;
pub mod startup_phases;
pub mod startup_feedback;
pub mod state;
#[cfg(all(test,feature="wayland"))]
mod bl1006_tests;
#[cfg(test)]
mod bl1977_tests;
pub mod surface_pool;
pub mod tempo;
pub mod tessera_integration;
pub mod text_input_protocol;
pub mod theme;
pub mod timeline;
pub mod toolbar_mgmt;
#[cfg(feature = "wayland")]
pub mod vibrancy_mgmt;
// BL4413: org_kde_kwin_blur protocol for third-party app glass body.
pub mod blur_behind_mgmt;
// BL9871: where a Wayland window's own menus are on the bus.
pub mod appmenu_mgmt;
pub mod appmenu_env;
pub mod composition_mgmt;
pub mod titlebar_mgmt;
pub mod theme_gen;
#[cfg(feature = "wayland")]
pub mod toplevel_mgmt;
pub mod transaction;
#[cfg(test)]
mod bl2119_tests;

#[cfg(test)]
mod bl2122_tests;
pub mod wake;
pub mod wayland_socket;
pub mod window_rules;
pub mod window_acrylic;
pub mod window_opacity;
pub mod gpu_recovery;
pub mod hotplug_fullscreen;
pub mod x11_output;
pub mod ws_swipe;
pub mod bg_throttle;
pub mod windows;
pub mod workspace_mgmt;
/// BL4899: saved workspace layouts (save and restore the tiling of a workspace under a name).
pub mod workspace_layouts;
pub mod output_workspaces;
/// BL2748: per-monitor workspace strips in the overview.
pub mod overview_per_monitor;
/// BL2756: login-to-desktop performance tracking (≤ 2 s target, ≤ 500 ms restore budget).
pub mod login_perf;
/// BL2769: desktop right-click context menu with Sort By submenu.
pub mod desktop_menu;
/// BL2772: drag files to desktop surface (copy semantics, conflict resolution, icons-disabled rejection).
pub mod desktop_drop;
/// BL2777: instant preview on Night Light toggle (140 ms fast ease).
pub mod night_light_preview;
/// BL2728: screen lock timeout dropdown and idle timer.
pub mod screen_lock_timeout;
/// BL2758: memory-after-idle budget enforcement and leak detection.
pub mod memory_budget;
pub mod xdg_activation;
pub mod xdg_shell;
pub mod shortcuts;
pub mod xwayland;
pub mod x11_fullscreen;
pub mod fullscreen_bar;

pub mod workspace_thumbnails;

#[cfg(test)]
mod bl642_motion_tests;
#[cfg(test)]
mod bl1255_motion_tests;
#[cfg(test)]
mod bl621_motion_tests;
#[cfg(test)]
#[path = "bl5163_tests.rs"]
mod bl5163_tests;
/// BL10077 (PREPARE): the Xwayland feature gate — runs in both feature configurations.
#[cfg(test)]
mod bl10077_tests;
#[cfg(test)]
#[path = "bl5178_tests.rs"]
mod bl5178_tests;

#[cfg(feature = "wayland")]
pub(crate) mod portal_parent_wire;

pub mod portal_sheets;

#[cfg(all(test, feature = "wayland"))]
mod bl1275_motion_tests;
#[cfg(test)]
mod bl1629_tests;
#[cfg(test)]
mod bl1633_tests;
#[cfg(test)]
mod bl2468_tests;
/// BL9890: the menu bar auto-hide choice of Settings > Appearance.
#[cfg(test)]
mod bl9890_tests;
#[cfg(test)]
mod cpu_budget_tests;
#[cfg(test)]
mod bl2308_multi_output_scale_tests;
#[cfg(test)]
mod hidpi_fractional_tests;
#[cfg(test)]
mod bl2333_tests;
#[cfg(test)]
mod bl1864_torn_frame_tests;

#[cfg(test)]
mod bl2534_tests;

#[cfg(test)]
mod bl2566_tests;
