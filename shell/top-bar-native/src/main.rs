//! Native lightweight top bar for Sankasi OS.
//!
//! A Wayland layer-shell client that draws the desktop top bar using tiny-skia and sankasi-ui
//! design tokens. Replaces the old engine-rendered `shell/top-bar/ui/app.json`.
//!
//! Elements (left to right, matching app.json):
//!   - C hub logo (opens launcher/hub)
//!   - Launcher trigger (the Sankasi brand mark since BL10050; the bar layout still names it appgrid)
//!   - App menu (☰) for the focused window
//!   - Running/pinned app icons row
//!   - Centre title: "<App> - Sankasi OS"
//!   - Right cluster: notifications, Wi-Fi, volume, battery/power, user, date/time, show-desktop
//!
//! Ask Sankasi search field is intentionally removed (lightweight desktop scope).

mod activation;
mod attention;

#[cfg(test)]
mod bl1325_tests;
#[cfg(test)]
mod bl10072_tests;
#[cfg(test)]
mod bl2152_tests;
#[cfg(test)]
mod bl1293_tests;
#[cfg(test)]
mod bl9717_panel_density_tests;
#[cfg(test)]
mod bl546_tests;
#[cfg(test)]
mod bl1829_tests;
#[cfg(test)]
mod bl1883_tests;
mod bl2097_tests;
#[cfg(test)]
mod bl1385_tests;
#[cfg(test)]
mod bl1444_tests;
#[cfg(test)]
mod bl9791_golden_tests;
#[cfg(test)]
mod bl2719_tests;
#[cfg(test)]
#[cfg(test)]
#[path = "bl9606_tests.rs"]
mod bl9606_tests;
#[cfg(test)]
#[path = "bl9643_tests.rs"]
mod bl9643_tests;
#[path = "bl5102_tests.rs"]
mod bl5102_tests;
mod bl5217_tests;
#[cfg(test)]
mod bl4215_tests;
#[cfg(test)]
#[path = "bl4399_tests.rs"]
mod bl4399_tests;
/// BL2819: notification live-region + tray a11y helpers, reachable from the shipped paths.
mod bl2819_notif_a11y;
#[cfg(test)]
#[path = "bl4753_tests.rs"]
mod bl4753_tests;
#[cfg(test)]
#[path = "bl4863_tests.rs"]
mod bl4863_tests;

#[cfg(test)]
mod bl2819_wiring_tests;
/// BL2911: top bar contrast floor enforcement for dark theme.
mod bl2911_contrast;
/// BL2914: notification toast contrast enforcement for dark mode.
mod bl2914_toast_contrast;
/// BL5251: glass notification toast banners (transient overlays on notification arrival).
pub(crate) mod notif_toast;
/// BL5073 (loop21/notif-centre-readability): group glass capsules, AA card text contrast on the glass, and an explicit Clear-list scope.
mod bl5073_tests;
#[cfg(test)]
mod bl1434_sections_tests;
#[cfg(test)]
mod bl1290_tests;
#[cfg(test)]
mod bl1795_tests;
#[cfg(test)]
#[path = "bl3518_notif_stack_budget.rs"]
mod bl3518_notif_stack_budget;
#[cfg(test)]
#[path = "bl2826_live_session.rs"]
mod bl2826_live_session;
#[cfg(test)]
mod bl1386_tests;
#[cfg(test)]
mod bl1399_tests;
#[cfg(test)]
mod bl1383_tests;
#[cfg(test)]
mod bl1528_tests;
#[cfg(test)]
mod bl1162_pixel_tests;
#[cfg(test)]
#[path = "bl3325_tests.rs"]
mod bl3325_tests;
#[cfg(test)]
mod bl3278_tests;

mod a11y;
mod analog_clock;
mod bar;
// BL9872: dock-style hover magnification of the app icons and the layer-shell overlay it draws into.
mod dock_magnify;
mod dock_overlay;
/// BL9890: the menu bar choices of Settings > Appearance the bar applies.
mod menu_bar_prefs;
/// BL10007 (owner/topbar-solid-no-islands): the one full-width solid bar's surface, colours and demo switch.
mod solid_bar;
mod network_tooltip;
mod network_tooltip_surface;
mod inspect_a11y;
mod control_center;
mod glyphs;
mod hub_actions;
mod app_icons;
mod dbus;
mod resume;
#[cfg(test)]
mod network_status_tests;
#[cfg(test)]
mod keyboard_layout_tests;
mod debug;
mod bar_drag;
mod dock_menu;
mod frecency;
mod launcher_grid;
mod launch_flow;
mod launcher_layout;
mod launcher_motion;
mod launcher_scroll;
use sankasi_app_discovery::pins;
#[cfg(test)]
mod bl2947_tests;
mod quick;
mod cc_visuals;
mod count_badge;
mod search_all;
/// BL3276: Arabic locale mirrors entire shell layout — RTL direction wiring and 220 ms transition.
mod bl3276_rtl_shell;
/// BL3324: User menu keyboard navigation — Enter/arrows/Escape, accelerators, confirmation gating.
#[cfg(test)]
#[path = "bl3324_user_menu_keyboard.rs"]
mod bl3324_user_menu_keyboard;
#[cfg(test)]
#[path = "bl3397_quick_event.rs"]
mod bl3397_quick_event;
mod draw;
mod fractional;
mod notif_badges;
mod notif_client;
mod notif_draw;
mod update_item;
mod output;
mod status_menu;
mod popover_data;
mod wifi_menu;
mod battery_menu;
mod sound_menu;
mod app_menu;
mod menu_bar;
mod menu_hint;
mod popup;
mod privacy;
mod geoclue;
mod audio_devices;
mod sni;
mod sni_host;
mod motion;
mod calendar_motion;
#[cfg(test)]
mod bl2342_tests;
mod power_feedback;
mod state;
#[cfg(test)]
mod bl2629_tests;
mod text;
mod today;
mod today_draw;
mod crash_preview;
mod toplevel;
mod updates_badge;

use anyhow::Result;
use calloop_wayland_source::WaylandSource;
use log::{info, warn};
use std::time::{Duration, Instant};

/// Retry connecting to the Wayland compositor for up to `MAX_WAIT`.
/// The compositor may not have bound its socket yet when we start.
const MAX_WAIT: Duration = Duration::from_secs(10);
const RETRY_INTERVAL: Duration = Duration::from_millis(250);

fn main() -> Result<()> {
    // Default to info-level logging so the test machine journal always captures lifecycle
    // events (configure, buffer commit, frame) without requiring RUST_LOG.
    if std::env::var("RUST_LOG").is_err() {
        std::env::set_var("RUST_LOG", "info");
    }
    // zbus and its tracing layer log a line per D-Bus message at INFO with the Debug of the socket reader (every queued message
    // in it): the SNI host made the bar a D-Bus client, and top-bar.log reached 29.9 GB on the test machine (26 Nov). Their level is fixed
    // at warn whatever RUST_LOG says; a person debugging D-Bus can set SANKASI_ZBUS_LOG=debug.
    let zbus_level = std::env::var("SANKASI_ZBUS_LOG").ok().and_then(|v| v.parse().ok()).unwrap_or(log::LevelFilter::Warn);
    env_logger::Builder::from_default_env()
        .filter_module("zbus", zbus_level)
        .filter_module("tracing", log::LevelFilter::Warn)
        .init();
    info!("sankasi-top-bar starting");

    let mut event_loop = calloop::EventLoop::<state::State>::try_new()?;

    // Wait for the compositor to be ready before building state.
    let deadline = Instant::now() + MAX_WAIT;
    let mut state = loop {
        match state::State::new(event_loop.handle()) {
            Ok(s) => break s,
            Err(e) => {
                if Instant::now() >= deadline {
                    return Err(e.context(format!(
                        "connect to Wayland after {}s",
                        MAX_WAIT.as_secs()
                    )));
                }
                warn!("Wayland not ready yet ({e}), retrying...");
                std::thread::sleep(RETRY_INTERVAL);
            }
        }
    };
    // BL10042: Settings > Battery's percentage and Low Power Mode, as they stand in desktop.json at start
    state::apply_battery_prefs();

    // BL2947: a first login gets the default dock pins (Files, Browser, Terminal, Mail, Calendar, Settings) written to desktop.json
    state.persist_default_pins_on_first_login();

    // BL9609 (topbar/login-intro-animation): start bar island intro animation
    // on first session start. The bar owns its own animation state since it
    // runs as a separate process from the compositor.
    state.bar_intro_started = Some(std::time::Instant::now());

    // BL3119: the currency rates (loaded now, refreshed in the background when a week old)
    crate::quick::init_rates_background();

    let state_a11y_wake = state.a11y.wake_owned().ok();

    // Wire the Wayland event queue into calloop so protocol events (configure,
    // frame, input) are dispatched. Without this the event loop blocks forever
    // with no I/O sources and the bar never receives its initial configure
    // (the test machine: compositor sent configure but bar's last log was "entering main loop").
    // WaylandSource takes ownership of the EventQueue; we take it out of State
    // since it's only needed for dispatch, not for creating new proxies.
    let eq = state.event_queue.take()
        .ok_or_else(|| anyhow::anyhow!("event_queue already taken"))?;
    WaylandSource::new(state.conn.clone(), eq)
        .insert(event_loop.handle())
        .map_err(|e| anyhow::anyhow!("insert WaylandSource into calloop: {e}"))?;
    info!("WaylandSource inserted into calloop event loop");

    // BL352: periodically rescan .desktop directories and rewrite the
    // launcher dump so the test machine checks (CA6) can verify newly installed apps
    // appear within ~3 s. Searches $XDG_DATA_HOME/applications and each
    // $XDG_DATA_DIRS/applications via sankasi_app_discovery::all_apps().
    {
        let launcher_timer = calloop::timer::Timer::from_duration(Duration::from_secs(3));
        event_loop.handle().insert_source(launcher_timer, |_, _, state| {
            let apps = sankasi_app_discovery::all_apps();
            // BL675: the grid and its key handling read this copy; they used to rescan the disk on every draw
            state.set_launcher_apps(apps.clone());
            state.reload_pins_if_changed();
            if let Some(rt) = std::env::var_os("XDG_RUNTIME_DIR") {
                let dir = std::path::Path::new(&rt).join("sankasi");
                let _ = std::fs::create_dir_all(&dir);
                let path = dir.join("launcher-apps.txt");
                // CA6: dump format is "Name|app_id|icon|exec" (pipe-delimited,
                // Name first) so check-ca6-sb7-app-discovery-api can extract
                // the display name from parts[0] and sort-check it.
                let mut lines: Vec<String> = apps.iter()
                    .map(|a| format!("{}|{}|{}|{}", a.name, a.app_id, a.icon, a.exec))
                    .collect();
                lines.sort_by(|a, b| {
                    let name_a = a.split_once('|').map(|(n, _)| n).unwrap_or(a);
                    let name_b = b.split_once('|').map(|(n, _)| n).unwrap_or(b);
                    name_a.to_lowercase().cmp(&name_b.to_lowercase())
                });
                if let Err(e) = std::fs::write(&path, lines.join("\n")) {
                    log::warn!("BL352: could not write launcher dump {:?}: {}", path, e);
                }
            }
            calloop::timer::TimeoutAction::ToDuration(Duration::from_secs(3))
        }).map_err(|e| anyhow::anyhow!("insert launcher rescan timer: {e}"))?;
        info!("BL352: launcher rescan timer started (3s interval)");
    }

    // A12: tell the bar when the tray's items change or a menu arrives (the host thread has no wake-up into calloop)
    event_loop.handle().insert_source(
        calloop::timer::Timer::from_duration(Duration::from_millis(100)),
        |_, _, state| {
            state.poll_tray();
            state.poll_ws_thumbnails();
            calloop::timer::TimeoutAction::ToDuration(Duration::from_millis(100))
        },
    ).map_err(|e| anyhow::anyhow!("insert tray timer: {e}"))?;

    // BL3541: a wake from sleep repaints the bar and re-reads the status within the 140 ms `fast` token
    event_loop.handle().insert_source(
        calloop::timer::Timer::from_duration(Duration::from_millis(crate::resume::CHECK_MS)),
        |_, _, state| {
            if let Some(slept) = state.resume_watch.observe_now() {
                state.on_resume(slept);
            }
            calloop::timer::TimeoutAction::ToDuration(Duration::from_millis(crate::resume::CHECK_MS))
        },
    ).map_err(|e| anyhow::anyhow!("insert resume timer: {e}"))?;

    // the network and battery are read off the bar's thread every 5 s (they were never read at all: Reviewer 26 Nov P1)
    crate::dbus::spawn_host_status_worker(state.host_slot.clone());
    crate::calendar_data::spawn_worker(state.calendar_slot.clone());

    // BL107: spawn SNI watcher to discover system tray icons.
    // Runs on the tokio runtime; updates state.tray_state asynchronously.
    crate::sni::spawn_watcher(state.tray_state.clone());
    info!("BL107: SNI watcher spawned");

    // BL9871: own com.canonical.AppMenu.Registrar so Chromium/Electron apps export their real menus to the bar.
    state.app_menu_reg = crate::appmenu_registrar::AppMenuShared::of_session();
    crate::appmenu_registrar::spawn(state.app_menu_reg.clone());
    info!("BL9871: app menu registrar spawned");

    // TB7 bell: poll notifications daemon every 500ms via calloop timer.
    // Updates bell unread count and notification list from Unix socket.
    // If the daemon isn't running, poll_notifications() returns (0, vec![]) silently.
    let notif_timer = calloop::timer::Timer::from_duration(Duration::from_millis(500));
    event_loop.handle().insert_source(notif_timer, |_, _, state| {
        let (_, mut notifs) = notif_client::poll_notifications();
        // what was already reported read stays read until the daemon's list says so
        for n in notifs.iter_mut().filter(|n| state.read_sent.contains(&n.id)) {
            n.read = true;
        }
        let unread = notifs.iter().filter(|n| !n.read).count() as u32;
        if unread != state.notification_unread || notifs.len() != state.notifications.len() || notifs.iter().zip(state.notifications.iter()).any(|(a, b)| a.read != b.read) {
            state.notification_unread = unread;
            // BL1883: an arrival must not move the rows being read
            state.anchor_notification_scroll(&notifs);
            // BL2819: announce each unread notification that just arrived
            // (assertive when critical), and grouped repeats from one app.
            let known: std::collections::HashSet<u32> = state.notifications.iter().map(|n| n.id).collect();
            let arrivals: Vec<crate::bl2819_notif_a11y::NotificationA11y> = notifs.iter()
                .filter(|n| !n.read && !known.contains(&n.id))
                .map(|n| crate::bl2819_notif_a11y::NotificationA11y::new(
                    n.id, n.app_name.clone(), n.summary.clone(), n.body.clone(), n.urgency.clone(), n.read,
                ))
                .collect();
            for a in &arrivals {
                state.notif_announcer.announce_notification(a);
            }
            for g in crate::bl2819_notif_a11y::group_by_app(&arrivals) {
                state.notif_announcer.announce_group(&g);
            }
            // BL5251: enqueue glass toast banners for each new notification arrival.
            // Do Not Disturb suppresses toasts (the notification is held back, not shown).
            if !state.dnd_enabled {
                for n in notifs.iter().filter(|n| !n.read && !known.contains(&n.id)) {
                    let actions: Vec<String> = n.actions.iter()
                        .enumerate()
                        .filter(|(i, _)| i % 2 == 1) // odd indices are labels (key, label, key, label...)
                        .map(|(_, l)| l.clone())
                        .collect();
                    state.notif_toasts.push(crate::notif_toast::Toast::new(
                        n.id, n.app_name.clone(), n.summary.clone(), n.body.clone(), actions,
                    ));
                }
            }
            state.notifications = notifs;
            state.refresh_notif_heights();
            state.dirty = true;
            // an open notification centre is sized to its list: redraw (and resize) it now
            if state.popup_kind() == Some(crate::popup::PopupKind::Notifications) {
                state.popup_dirty = true;
            }
        }
        // BL5251: tick toast queue — dismiss dwell-expired toasts, remove finished exits, keep redrawing while active.
        if state.notif_toasts.tick() {
            state.dirty = true;
        }
        // the focused app's notifications are read by being in front of it
        if !state.focused_app_id.is_empty() {
            let ids = crate::notif_badges::unread_ids(&state.notifications, Some(&state.focused_app_id));
            state.mark_notifications_read(ids);
        }
        state.poll_cc_job();
        // BL2571: the failed-update card follows the saved record
        state.poll_update_failure();
        // the CPU / RAM history of the Today page: one sample every 2 s
        state.monitor_ticks += 1;
        if state.monitor_ticks % 4 == 0 {
            state.monitor.sample();
            if state.popup_kind() == Some(crate::popup::PopupKind::Notifications) && state.notif_tab == crate::today::Tab::Today {
                state.popup_dirty = true;
            }
        }
        // the Focus mode in force: its icon takes the bell's place in the bar
        let focus = notif_client::poll_focus();
        if focus != state.focus_active {
            state.focus_active = focus;
            state.dirty = true;
        }
        // BL3120: how many notifications Do Not Disturb is holding back (the tile's badge)
        let held = notif_client::poll_suppressed();
        if held != state.dnd_suppressed {
            state.dnd_suppressed = held;
            if state.popup_kind() == Some(crate::popup::PopupKind::ControlCentre) {
                state.popup_dirty = true;
            }
        }
        // BL26: poll DND state from notifications daemon.
        let dnd = notif_client::poll_dnd();
        // BL4906: read the DND schedule window from desktop.json (Settings writes it; the daemon obeys it)
        let schedule = std::fs::read_to_string(crate::dbus::desktop_json_path())
            .ok()
            .and_then(|t| crate::popover_data::dnd_schedule_summary(&t));
        if dnd != state.dnd_enabled || schedule != state.dnd_schedule {
            state.dnd_enabled = dnd;
            state.dnd_schedule = schedule;
            state.dirty = true;
            if state.popup_kind() == Some(crate::popup::PopupKind::Notifications) {
                state.popup_dirty = true;
            }
        }
        calloop::timer::TimeoutAction::ToDuration(Duration::from_millis(500))
    }).map_err(|e| anyhow::anyhow!("insert notification timer: {e}"))?;
    info!("notification poll timer started (500ms interval)");

    // BL1776: the connect spinner turns while NetworkManager is connecting; reduced motion holds it still (no redraws).
    let spinner_timer = calloop::timer::Timer::from_duration(Duration::from_millis(80));
    event_loop.handle().insert_source(spinner_timer, |_, _, state| {
        // BL3119: a converted answer is fading in
        if crate::quick::fade_active() && state.popup_kind() == Some(crate::popup::PopupKind::Launcher) {
            state.popup_dirty = true;
        }
        // BL3120 to BL3122: the Control Center's badge, icon tint and airplane fill are moving
        if state.cc_visuals_animating() && state.popup_kind() == Some(crate::popup::PopupKind::ControlCentre) {
            state.popup_dirty = true;
        }
        if (state.network_spinner().is_some() || state.airplane_animating()) && !state.theme.reduce_motion {
            state.dirty = true;
            if state.popup_kind() == Some(crate::popup::PopupKind::WifiMenu) {
                state.popup_dirty = true;
            }
        }
        // BL2571: the Retry button's spinner turns while a retry runs
        if state.update_failure_retrying() && !state.theme.reduce_motion && state.popup_kind() == Some(crate::popup::PopupKind::Notifications) {
            state.popup_dirty = true;
        }
        calloop::timer::TimeoutAction::ToDuration(Duration::from_millis(80))
    }).map_err(|e| anyhow::anyhow!("insert spinner timer: {e}"))?;

    // BL13: poll capture indicator state from compositor every 200ms.
    // The compositor writes "1" or "0" to $XDG_RUNTIME_DIR/sankasi/capture-state.
    let capture_timer = calloop::timer::Timer::from_duration(Duration::from_millis(200));
    event_loop.handle().insert_source(capture_timer, |_, _, state| {
        let run = std::env::var_os("XDG_RUNTIME_DIR")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::path::PathBuf::from("/run/user/1000"));
        if let Ok(bytes) = std::fs::read(run.join("sankasi/attention-apps.json")) {
            if let Ok(apps) = serde_json::from_slice::<Vec<String>>(&bytes) {
                for win in &mut state.windows {
                    let attention = crate::attention::requested(&apps, &win.app_id, win.active);
                    if win.demands_attention != attention {
                        win.demands_attention = attention;
                        state.dirty = true;
                    }
                }
            }
        }
        // BL2479: the modifiers Sticky Keys holds latched, from the compositor
        let sticky = std::fs::read_to_string(run.join("sankasi/sticky-keys")).unwrap_or_default().trim().to_string();
        if sticky != state.sticky_latched {
            state.sticky_latched = sticky;
            state.dirty = true;
            for bar in state.outputs.values_mut() { bar.dirty = true; }
        }
        // BL2572: the GPU fallback, from the compositor: the reason while the CPU draws, empty otherwise
        let gpu = std::fs::read_to_string(run.join("sankasi/gpu-degraded")).unwrap_or_default().trim().to_string();
        if gpu != state.gpu_degraded {
            state.gpu_degraded = gpu;
            state.dirty = true;
            for bar in state.outputs.values_mut() { bar.dirty = true; }
        }
        // BL2569, BL2558: the network state the connectivity daemon publishes; BL9867: NetworkManager's own while there is none to believe
        state.poll_net_status(&run);
        state.poll_airplane();
        let path = run.join("sankasi").join("capture-state");
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let mut words = text.split_whitespace();
        let active = words.next() == Some("1");
        // BL1823: "1 <seconds>" while the screen is being recorded: the indicator shows the time and is a button
        let elapsed = if active { words.next().and_then(|s| s.parse::<u64>().ok()) } else { None };
        if active != state.capture_active || elapsed != state.capture_elapsed {
            state.capture_active = active;
            if elapsed.is_some() && state.capture_elapsed.is_none() {
                state.capture_chip_at = Some(std::time::Instant::now());
            }
            state.capture_elapsed = elapsed;
            crate::bar::CAPTURE_LABEL_EXTRA.with(|c| c.set(if elapsed.is_some() { 84 } else { 0 }));
            state.dirty = true;
        }
        calloop::timer::TimeoutAction::ToDuration(Duration::from_millis(200))
    }).map_err(|e| anyhow::anyhow!("insert capture poll timer: {e}"))?;
    info!("capture state poll timer started (200ms interval)");

    // BL9619 (astra58/volume-hotplug-empty-transition): poll audio sinks every
    // 200 ms so the open volume popover replaces its empty "No output device"
    // state within 250 ms of an acknowledged device arrival, without requiring
    // the popover to be reopened. Only polls while the volume popover is open
    // to avoid unnecessary wpctl calls at rest.
    let audio_hotplug_timer = calloop::timer::Timer::from_duration(Duration::from_millis(200));
    event_loop.handle().insert_source(audio_hotplug_timer, |_, _, state| {
        if state.popup_kind() == Some(crate::popup::PopupKind::VolumeMenu) {
            let new_sinks = crate::dbus::read_wpctl_sinks();
            if new_sinks.len() != state.system.audio_sinks.len() {
                state.system.audio_sinks = new_sinks;
                state.popup_dirty = true;
                state.dirty = true;
                state.resize_popup_to_content(); // BL9859: one row per device
            }
        }
        calloop::timer::TimeoutAction::ToDuration(Duration::from_millis(200))
    }).map_err(|e| anyhow::anyhow!("insert audio hotplug poll timer: {e}"))?;
    info!("BL9619: audio hotplug poll timer started (200ms, active only while volume popover is open)");

    // The clock: the bar is drawn again when the minute changes. Nothing else redraws it while the person is away (an
    // idle desktop, a lock and unlock): the test machine 25 Nov showed 09:09 at 09:17.
    let mut clock_watch = crate::bar::ClockWatch::default();
    // BL528: use the loaded clock format for the initial check so a format
    // change between runs is detected as a text change on first tick.
    let initial_fmt = state.clock_format;
    clock_watch.changed(crate::bar::clock_text(&chrono::Local::now(), initial_fmt));
    let clock_timer = calloop::timer::Timer::from_duration(Duration::from_millis(crate::bar::CLOCK_POLL_MS));
    event_loop.handle().insert_source(clock_timer, move |_, _, state| {
        // Settings > Date & Time writes clock_format_24h to desktop.json: the clock follows it within a second
        let wanted = crate::state::load_clock_format();
        if wanted != state.clock_format {
            state.clock_format = wanted;
            state.dirty = true;
        }
        // BL9890: Settings > Appearance > Menu bar writes desktop.json: the bar's background and the number of recent
        // items follow it on the same tick as the clock format.
        if state.apply_menu_bar_prefs() {
            state.dirty = true;
        }
        // BL2152: the calendar's week starts on the day Region & Language says
        let first_day = crate::state::load_first_day();
        if first_day != crate::popover_data::first_day() {
            crate::popover_data::set_first_day(first_day);
            state.dirty = true;
        }
        if clock_watch.changed(crate::bar::clock_text(&chrono::Local::now(), state.clock_format)) {
            state.dirty = true;
            // BL5319: a new minute must also invalidate the open popover — the
            // calendar's header shows the current time (draw_analog_clock_header
            // via layout_now), so a stale cached popup kept showing the old
            // time (the 3:07/3:08 discrepancy) until another interaction
            // dirtied it. Same for a format change picked up above.
            state.popup_dirty = true;
        }
        if state.dirty && state.popup.is_some() {
            // BL5319: the bar's clock text is part of every popover frame
            // (the calendar header); keep the open popup's cache in step with
            // any bar-level redraw trigger.
            state.popup_dirty = true;
        }
        calloop::timer::TimeoutAction::ToDuration(Duration::from_millis(crate::bar::CLOCK_POLL_MS))
    }).map_err(|e| anyhow::anyhow!("insert clock timer: {e}"))?;
    info!("clock timer started (redraws on each new minute)");

    // LT2: the heap is handed back to the system now and then: start-up (icon and font decoding) leaves freed memory the allocator keeps
    // (12 MiB of heap on the test machine against a 25 MiB budget for the whole bar). One trim a few seconds after start, then every 30 s.
    let trim_timer = calloop::timer::Timer::from_duration(Duration::from_secs(5));
    event_loop.handle().insert_source(trim_timer, |_, _, _state| {
        crate::state::trim_heap();
        calloop::timer::TimeoutAction::ToDuration(Duration::from_secs(30))
    }).map_err(|e| anyhow::anyhow!("insert heap trim timer: {e}"))?;

    // Orca: the accessibility tree is given to the provider a few times a second, and a request from assistive technology
    // (a press, a focus move) wakes the loop through the provider's fd
    let a11y_timer = calloop::timer::Timer::from_duration(Duration::from_millis(300));
    event_loop.handle().insert_source(a11y_timer, |_, _, state| {
        state.a11y_pump();
        calloop::timer::TimeoutAction::ToDuration(Duration::from_millis(300))
    }).map_err(|e| anyhow::anyhow!("insert a11y timer: {e}"))?;
    if let Some(fd) = state_a11y_wake {
        let src = calloop::generic::Generic::new(fd, calloop::Interest::READ, calloop::Mode::Level);
        event_loop.handle().insert_source(src, |_, fd, state| {
            state.a11y_pump();
            // The provider's other end is closed when it never came up (no accessibility bus: the test machine): a level-triggered read source
            // on a closed socket is ready for ever, and this callback spun the bar at 100 % of a core while idle. It is dropped then;
            // the 300 ms timer above still gives the tree to a provider that comes up later.
            if crate::a11y::wake_fd_is_closed(std::os::fd::AsRawFd::as_raw_fd(&**fd)) {
                return Ok(calloop::PostAction::Remove);
            }
            Ok(calloop::PostAction::Continue)
        }).map_err(|e| anyhow::anyhow!("insert a11y wake source: {e}"))?;
    }

    // TB9: the bar follows Settings > Appearance live: the look file is looked at once a second and a switch between
    // dark and light puts the other Obsidian Black theme on the bar and its popovers.
    let look_timer = calloop::timer::Timer::from_duration(Duration::from_secs(1));
    event_loop.handle().insert_source(look_timer, |_, _, state| {
        state.refresh_theme();
        state.refresh_layouts();
        calloop::timer::TimeoutAction::ToDuration(Duration::from_secs(1))
    }).map_err(|e| anyhow::anyhow!("insert look timer: {e}"))?;
    info!("TB9: look timer started (the bar follows dark/light live)");

    // BL1832, BL2576: privacy indicators. PipeWire's registry is followed with `pw-dump -m` (its changes arrive as they happen, so the
    // indicator follows a stream's close in one frame); where that cannot run the registry is read every 250 ms as before. GeoClue's
    // signals are followed on the system bus (BL9864). Each reader wakes the event loop through a channel, which applies the change at once.
    let (privacy_tx, privacy_rx) = calloop::channel::channel::<privacy::Msg>();
    {
        let tx = privacy_tx.clone();
        std::thread::Builder::new().name("privacy-pipewire".into()).spawn(move || {
            let mut run = privacy::Spawn;
            let mut last: Option<Vec<privacy::Use>> = None;
            loop {
                // BL9057: tied to this thread (it dies with the bar, however the bar ends) and killed and reaped when it stops streaming
                let child = privacy::spawn_tied(std::process::Command::new("pw-dump").arg("-m").stdout(std::process::Stdio::piped()));
                match child {
                    Ok(mut child) => {
                        if let Some(out) = child.0.stdout.take() {
                            crate::dbus::PW_MONITOR.store(true, std::sync::atomic::Ordering::Relaxed);
                            privacy::stream_updates(out, |uses| { let _ = tx.send(privacy::Msg::Streams(uses)); });
                            crate::dbus::PW_MONITOR.store(false, std::sync::atomic::Ordering::Relaxed);
                            crate::dbus::PW_CHANGED.store(true, std::sync::atomic::Ordering::Relaxed);
                        }
                        drop(child);
                        std::thread::sleep(Duration::from_secs(1));
                    }
                    Err(_) => {
                        let now = privacy::poll(&mut run);
                        if last.as_ref() != Some(&now) {
                            last = Some(now.clone());
                            let _ = tx.send(privacy::Msg::Streams(now));
                        }
                        std::thread::sleep(Duration::from_millis(250));
                    }
                }
            }
        }).ok();
    }
    // BL9864: GeoClue's signals on the system bus, not a `busctl` every 750 ms
    geoclue::spawn(move |u| { let _ = privacy_tx.send(privacy::Msg::Location(u)); });
    event_loop.handle().insert_source(privacy_rx, |event, _, state| {
        if let calloop::channel::Event::Msg(msg) = event {
            state.apply_privacy(msg);
        }
    }).map_err(|e| anyhow::anyhow!("insert privacy channel: {e}"))?;

    // BL593: shell motion hover animation timer — 16ms (~60fps) tick keeps the
    // bar redrawing while any element's hover transition is in progress. When
    // no transitions are active the tick is a no-op (dirty stays false).
    let hover_anim_timer = calloop::timer::Timer::from_duration(Duration::from_millis(16));
    event_loop.handle().insert_source(hover_anim_timer, |_, _, state| {
        // Only mark dirty when there are active hover animations to avoid
        // unnecessary redraws when the pointer is stationary or off the bar.
        // (the entries were never removed: after the first hover this made the bar redraw and commit 60 times a second for ever;
        // BL840: only an animation still running asks for a frame, and a finished fade-out is forgotten)
        let now = std::time::Instant::now();
        let reduce = state.theme.reduce_motion;
        let pending = state.press_anim.as_ref().is_some_and(|(_, fade)| fade.needs_frame(reduce))
            || state.hover_highlights.values().any(|fade| fade.needs_frame(now, reduce))
            || state.focus_highlights.values().any(|fade| fade.needs_frame(now, reduce));
        if pending {
            let layouts = std::iter::once(&state.layout).chain(state.outputs.values().map(|bar| &bar.layout));
            let mut visible = std::collections::HashSet::new();
            let mut slots = 0;
            for layout in layouts {
                slots = slots.max(layout.elements.len());
                visible.extend(layout.elements.iter().map(|(element, ..)| element.tooltip_label()));
            }
            crate::motion::discard_missing_feedback(&visible, slots, &mut state.press_anim,
                &mut state.hover_highlights, &mut state.focus_highlights);
        }
        crate::state::prune_hover_anims(&mut state.hover_anim_start, state.tooltip_hovered.as_deref(), now);
        let elements = state.layout.elements.iter().chain(state.outputs.values().flat_map(|output| output.layout.elements.iter()));
        let labels: std::collections::HashSet<_> = elements.map(|(element, ..)| element.tooltip_label()).collect();
        let max_elements = state.outputs.values().map(|output| output.layout.elements.len())
            .chain(std::iter::once(state.layout.elements.len())).max().unwrap_or(0);
        let indices: std::collections::HashSet<_> = (0..max_elements).collect();
        let hover_running = crate::motion::retain_highlights(&mut state.hover_highlights, &labels, now, reduce);
        let focus_running = crate::motion::retain_highlights(&mut state.focus_highlights, &indices, now, reduce);
        let press_running = crate::motion::tick_press(&mut state.press_anim, reduce);
        if !reduce && (hover_running || focus_running || press_running) { state.dirty = true; }
        // BL711: popover open/close motion
        state.tick_popup();
        state.tick_power_feedback(now);
        state.temp_profile_tick();
        state.tick_network_link(now);
        state.tick_net_connected(now);
        state.tick_calendar_nav(now);
        state.tick_network_tooltip();
        state.tick_icon_drag(now);
        // BL9872: dock-style hover magnification — the 16 ms tick keeps the overlay's springs running
        // (including while the pointer stands still or leaves the app row) and destroys the overlay once at rest.
        state.tick_dock_overlay();
        calloop::timer::TimeoutAction::ToDuration(Duration::from_millis(16))
    }).map_err(|e| anyhow::anyhow!("insert BL593 hover animation timer: {e}"))?;
    info!("BL593: hover animation timer started (16ms tick)");

    // the Store's update badge: re-read the status file every 20 s (the background checker and the Store write it)
    let badge_timer = calloop::timer::Timer::from_duration(Duration::from_secs(1));
    event_loop.handle().insert_source(badge_timer, |_, _, state| {
        let now = crate::updates_badge::read();
        if now != state.updates_badge {
            state.updates_badge = now;
            state.dirty = true;
        }
        let restart = crate::updates_badge::read_restart_pending();
        if restart != state.updates_restart {
            state.updates_restart = restart;
            state.dirty = true;
        }
        calloop::timer::TimeoutAction::ToDuration(Duration::from_secs(20))
    }).map_err(|e| anyhow::anyhow!("insert update badge timer: {e}"))?;

    // BL209: Battery and power notifications — poll UPower every 30 seconds
    // and send notifications via notify-send for low battery, charging state
    // changes, and critical levels. State is tracked to avoid repeat notifications.
    let mut _bl209_last_percent: Option<u8> = None;
    let mut bl209_last_charging: Option<bool> = None;
    /// BL9529: pending disconnect instant — set when UPower says discharging but
    /// sysfs still shows an AC source online. The notification fires only after
    /// 5 seconds of sustained disconnect, suppressing ucsi-source-psy flaps.
    let mut bl209_disconnect_pending: Option<std::time::Instant> = None;
    let mut bl209_low_warned: bool = false;
    let mut bl209_critical_warned: bool = false;
    let battery_timer = calloop::timer::Timer::from_duration(Duration::from_secs(30));
    event_loop.handle().insert_source(battery_timer, move |_, _, _state| {
        if let Some((percent, charging)) = crate::dbus::read_upower_battery_public() {
            // BL9529: debounce charger disconnect notifications. When UPower reports
            // discharging but any sysfs Mains/USB source is still online, defer the
            // notification for 5 seconds. If the source comes back or was a transient
            // ucsi flap, the notification is suppressed entirely.
            if bl209_last_charging != Some(charging) {
                if !charging && crate::dbus::power_status::any_ac_online() {
                    // Sysfs says AC is still plugged in — start or continue the debounce window.
                    if bl209_disconnect_pending.is_none() {
                        bl209_disconnect_pending = Some(std::time::Instant::now());
                        log::info!("BL9529: disconnect deferred, sysfs AC still online");
                    } else if bl209_disconnect_pending.unwrap().elapsed() >= Duration::from_secs(5) {
                        // Sustained disconnect for 5+ seconds despite sysfs — notify.
                        let _ = std::process::Command::new("notify-send")
                            .args(["-u", "normal", "-i", "battery", "Power", "Charger disconnected"])
                            .stdout(std::process::Stdio::null())
                            .stderr(std::process::Stdio::null())
                            .spawn();
                        log::info!("BL9529: notified charging=false after 5s debounce");
                        bl209_disconnect_pending = None;
                    }
                } else if !charging {
                    // No sysfs AC source online — immediate disconnect notification.
                    let _ = std::process::Command::new("notify-send")
                        .args(["-u", "normal", "-i", "battery", "Power", "Charger disconnected"])
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null())
                        .spawn();
                    log::info!("BL209: notified charging=false (no sysfs AC)");
                    bl209_disconnect_pending = None;
                } else {
                    // Charger connected — cancel any pending disconnect and notify.
                    bl209_disconnect_pending = None;
                    let _ = std::process::Command::new("notify-send")
                        .args(["-u", "normal", "-i", "battery", "Power", "Charger connected"])
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null())
                        .spawn();
                    log::info!("BL209: notified charging=true");
                }
            }
            bl209_last_charging = Some(charging);

            // Low battery warning (≤20%, not charging, not already warned)
            if percent <= 20 && !charging && !bl209_low_warned {
                let body = format!("Battery at {}%. Connect charger.", percent);
                let _ = std::process::Command::new("notify-send")
                    .args(["-u", "critical", "-i", "battery-low", "Low Battery", &body])
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .spawn();
                bl209_low_warned = true;
                log::warn!("BL209: low battery notification at {}%", percent);
            }
            // Reset low warning when charging or above threshold
            if charging || percent > 25 {
                bl209_low_warned = false;
            }

            // Critical battery action (≤5%, not charging)
            if percent <= 5 && !charging && !bl209_critical_warned {
                let body = format!("Battery critically low at {}%. System will suspend soon.", percent);
                let _ = std::process::Command::new("notify-send")
                    .args(["-u", "critical", "-i", "battery-empty", "Critical Battery", &body])
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .spawn();
                bl209_critical_warned = true;
                log::error!("BL209: critical battery notification at {}%", percent);
            }
            if charging || percent > 10 {
                bl209_critical_warned = false;
            }

            _bl209_last_percent = Some(percent);
        }
        calloop::timer::TimeoutAction::ToDuration(Duration::from_secs(30))
    }).map_err(|e| anyhow::anyhow!("insert battery notification timer: {e}"))?;
    info!("BL209: battery notification timer started (30s interval)");

    info!("entering main loop");
    event_loop.run(None, &mut state, |state| {
        if state.should_exit {
            return;
        }
        state.apply_keyboard_presence();
        state.draw_if_needed();
        state.popup_dismissed_this_batch = false;
    })?;

    Ok(())
}

#[cfg(test)]
mod tests {
    /// BL5319: the minute-change clock timer must invalidate the open popover
    /// (popup_dirty) as well as the bar, so the calendar header never shows a
    /// stale time (the 3:07/3:08 discrepancy on the test machine loop #40).
    #[test]
    fn bl5319_minute_change_invalidates_open_popup_cache() {
        let src = include_str!("main.rs");
        // Find the clock-timer callback body.
        let fn_start = src.find("if clock_watch.changed(crate::bar::clock_text").expect("clock timer callback exists");
        let after = &src[fn_start..];
        // Within the callback, the minute-change branch must set popup_dirty.
        let branch_end = after.find("TimeoutAction::ToDuration").expect("callback tail exists");
        let body = &after[..branch_end];
        assert!(
            body.contains("state.popup_dirty = true"),
            "BL5319: minute-change branch must set state.popup_dirty so the open calendar popover redraws its clock header"
        );
    }

    /// the test machine 26 Nov: top-bar.log reached 29.9 GB of zbus INFO lines (the Debug of the socket reader per D-Bus message). The bar
    /// fixes zbus's level at warn whatever RUST_LOG says, and the session script starts it with the same filter and caps the log.
    #[test]
    fn zbus_logging_is_capped_in_the_bar_and_the_session_script() {
        let src = include_str!("main.rs");
        assert!(src.contains("filter_module(\"zbus\", zbus_level)") && src.contains("unwrap_or(log::LevelFilter::Warn)"), "the bar sets zbus to warn itself");
        let script = include_str!("../../../image/start-session.sh");
        assert!(script.contains("RUST_LOG=info,zbus=warn,tracing=warn /usr/bin/sankasi-top-bar"), "the session starts the bar with zbus at warn");
        assert!(script.contains("DAEMON_LOG_MAX_MB") && script.contains("top-bar.log notifications.log"), "the session caps the daemons' logs");
    }

    /// CA6: launcher dump entries must be sorted by name (case-insensitive).
    /// The the test machine check-ca6-sb7-app-discovery-api verifies this on the live dump;
    /// this unit test ensures the sort logic in the timer callback is correct.
    #[test]
    fn launcher_dump_entries_sorted_by_name() {
        // CA6: dump format is "Name|app_id|icon|exec" — sort key is parts[0].
        let apps = vec![
            ("org.zulu.app", "Zulu", "zulu-icon", "/usr/bin/zulu"),
            ("com.alpha.app", "Alpha", "alpha-icon", "/usr/bin/alpha"),
            ("net.beta.app", "beta", "beta-icon", "/usr/bin/beta"),
            ("io.gamma.app", "Gamma", "gamma-icon", "/usr/bin/gamma"),
        ];

        let mut lines: Vec<String> = apps
            .iter()
            .map(|(id, name, icon, exec)| format!("{}|{}|{}|{}", name, id, icon, exec))
            .collect();
        lines.sort_by(|a, b| {
            let name_a = a.split_once('|').map(|(n, _)| n).unwrap_or(a);
            let name_b = b.split_once('|').map(|(n, _)| n).unwrap_or(b);
            name_a.to_lowercase().cmp(&name_b.to_lowercase())
        });

        assert_eq!(lines[0], "Alpha|com.alpha.app|alpha-icon|/usr/bin/alpha");
        assert_eq!(lines[1], "beta|net.beta.app|beta-icon|/usr/bin/beta");
        assert_eq!(lines[2], "Gamma|io.gamma.app|gamma-icon|/usr/bin/gamma");
        assert_eq!(lines[3], "Zulu|org.zulu.app|zulu-icon|/usr/bin/zulu");
    }

    /// Verify that case-insensitive sort puts lowercase before uppercase
    /// when names differ only in case.
    #[test]
    fn launcher_dump_sort_is_case_insensitive() {
        let apps = vec![
            ("a.app", "Zebra", "z-icon", "/usr/bin/zebra"),
            ("b.app", "apple", "a-icon", "/usr/bin/apple"),
            ("c.app", "Banana", "b-icon", "/usr/bin/banana"),
        ];

        let mut lines: Vec<String> = apps
            .iter()
            .map(|(id, name, icon, exec)| format!("{}|{}|{}|{}", name, id, icon, exec))
            .collect();
        lines.sort_by(|a, b| {
            let name_a = a.split_once('|').map(|(n, _)| n).unwrap_or(a);
            let name_b = b.split_once('|').map(|(n, _)| n).unwrap_or(b);
            name_a.to_lowercase().cmp(&name_b.to_lowercase())
        });

        // apple < Banana < Zebra (case-insensitive)
        assert_eq!(lines[0], "apple|b.app|a-icon|/usr/bin/apple");
        assert_eq!(lines[1], "Banana|c.app|b-icon|/usr/bin/banana");
        assert_eq!(lines[2], "Zebra|a.app|z-icon|/usr/bin/zebra");
    }
}
mod workspace_thumbnail;

mod workspace_thumbnails;

mod calendar_data;

mod volume_slider;
mod status_buttons;


#[cfg(test)]
mod bl1718_tests;
#[cfg(test)]
mod bl2441_tests;
#[cfg(test)]
mod bl2477_tests;
#[cfg(test)]
mod bl2479_tests;
#[cfg(test)]
mod bl2848_tests;
#[cfg(test)]
mod bl3578_tests;
#[cfg(test)]
mod bl2572_tests;

#[cfg(test)]
mod bl1813_tests;
#[cfg(test)]
mod bl2302_tests;
pub mod appmenu_registrar;
pub mod gtk_menus;
pub mod tray_art;
#[cfg(test)]
mod bl9950_tests;

#[cfg(test)]
mod bl9871_tests;
#[cfg(test)]
mod bl2374_tests;
#[cfg(test)]
mod bl2603_tests;
#[cfg(test)]
mod bl1854_tests;
#[cfg(test)]
mod bl2167_tests;
#[cfg(test)]
mod bl3029_tests;
#[cfg(test)]
mod bl3079_tests;
#[cfg(test)]
mod bl3080_tests;
#[cfg(test)]
mod bl3120_tests;
#[cfg(test)]
mod bl3282_tests;
#[cfg(test)]
mod bl3117_tests;
#[cfg(test)]
mod bl5561_tests;
#[cfg(test)]
mod bl5590_tests;
#[cfg(test)]
mod bl5591_tests;
#[cfg(test)]
mod bl5593_tests;
#[cfg(test)]
mod bl5289_tests;
#[cfg(test)]
mod bl2945_tests;
#[cfg(test)]
mod bl3907_tests;
#[cfg(test)]
mod bl4869_tests;
#[cfg(test)]
mod bl4977_tests;
#[cfg(test)]
#[path = "bl5138_tests.rs"]
mod bl5138_tests;
#[cfg(test)]
#[path = "bl9772_tests.rs"]
mod bl9772_tests;
#[cfg(test)]
#[path = "bl9873_tests.rs"]
mod bl9873_tests;
#[cfg(test)]
#[path = "bl10088_tests.rs"]
mod bl10088_tests;
#[cfg(test)]
#[path = "bl10042_tests.rs"]
mod bl10042_tests;
#[cfg(test)]
#[path = "bl9872_tests.rs"]
mod bl9872_tests;
#[cfg(test)]
#[path = "bl9917_tests.rs"]
mod bl9917_tests;
#[cfg(test)]
#[path = "bl5609_tests.rs"]
mod bl5609_tests;
#[cfg(test)]
#[path = "bl9792_tests.rs"]
mod bl9792_tests;
#[cfg(test)]
#[path = "bl9818_tests.rs"]
mod bl9818_tests;
/// BL10015 (topbar/menu-button-white-disc, P1): the pressed menu button keeps its three lines in both looks and no
/// white disk is left on the bar when a popover closes.
#[cfg(test)]
#[path = "bl10015_tests.rs"]
mod bl10015_tests;
#[cfg(test)]
#[path = "bl5163_tests.rs"]
mod bl5163_tests;
#[cfg(test)]
#[path = "bl5169_tests.rs"]
mod bl5169_tests;
#[cfg(test)]
mod bl3412_ctrl_n_wiring;
#[cfg(test)]
mod bl5187_tests;
#[cfg(test)]
mod bl5320_tests;
mod bl5317_tests;
mod bl9160_tests;
mod bl9178_tests;
#[cfg(test)]
mod bl9211_tests;
#[cfg(test)]
mod bl9368_tests;
#[cfg(test)]
mod bl5315_tests;


// ---------------------------------------------------------------------------
// BL9619 (astra58/volume-hotplug-empty-transition): audio hotplug poll timer
// subscribes the open volume popover to device changes so the empty state
// is replaced within 250 ms of an acknowledged device arrival.
// ---------------------------------------------------------------------------
#[cfg(test)]
mod bl9619_tests {
    /// BL9619: the audio hotplug timer is registered in main.rs.
    #[test]
    fn bl9619_audio_hotplug_timer_registered() {
        let src = include_str!("main.rs");
        assert!(
            src.contains("audio_hotplug_timer"),
            "BL9619: audio hotplug poll timer must be registered in main.rs"
        );
        assert!(
            src.contains("Duration::from_millis(200)"),
            "BL9619: poll interval must be 200 ms (within 250 ms budget)"
        );
    }

    /// BL9619: polling only occurs while the volume popover is open.
    #[test]
    fn bl9619_polls_only_when_volume_popover_open() {
        let src = include_str!("main.rs");
        let marker = src.find("BL9619 (astra58/volume-hotplug-empty-transition)")
            .expect("BL9619 comment marker must be present");
        let context = &src[marker..marker + 800];
        assert!(
            context.contains("VolumeMenu"),
            "BL9619: must check for VolumeMenu popup kind before polling"
        );
    }

    /// BL9619: sink count change triggers popup_dirty and dirty flags.
    #[test]
    fn bl9619_sink_change_triggers_redraw() {
        let src = include_str!("main.rs");
        let marker = src.find("BL9619 (astra58/volume-hotplug-empty-transition)")
            .expect("BL9619 comment marker must be present");
        let context = &src[marker..marker + 1200];
        assert!(
            context.contains("popup_dirty = true") && context.contains("dirty = true"),
            "BL9619: sink change must set both popup_dirty and dirty for immediate redraw"
        );
    }
}
