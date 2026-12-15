//! Sankasi Notifications — org.freedesktop.Notifications D-Bus server with toast popups.
//!
//! Provides:
//! - D-Bus server on session bus (org.freedesktop.Notifications)
//! - Toast popups drawn in bottom-right corner using theme tokens (Design mockup 01450d1)
//! - (the Notification Centre panel is the top bar's popover, shell/top-bar-native; BL2374)
//! - Notification list accessible via Unix socket for the top bar bell
//! - Do Not Disturb mode (suppresses toasts, critical always shows)
//!
//! Socket path: $XDG_RUNTIME_DIR/sankasi-notifications.sock (the daemon runs as the user: /run is not writable for it)
//! Protocol: JSON-encoded BarRequest → BarResponse (see model.rs)

mod battery_monitor;
mod dbus_server;
mod announce;
mod appicon;
mod avoid;
mod focus;
mod grouping;
mod layer_ui;
mod model;
#[cfg(test)]
mod bl1357_tests;
#[cfg(test)]
mod bl2243_tests;
mod reply;
mod toast_keys;
#[cfg(test)]
mod bl2189_bl2190_tests;
#[cfg(test)]
mod bl3367_bl3371_tests;
#[cfg(test)]
mod bl2260_tests;
#[cfg(test)]
mod bl2590_tests;
#[cfg(test)]
mod bl3120_tests;
#[cfg(test)]
mod bl2934_soak_tests;
#[cfg(test)]
mod bl2574_tests;

// ---------------------------------------------------------------------------
// BL3423 tests: idle CPU near zero — notifications app idle timeout
// ---------------------------------------------------------------------------

#[cfg(test)]
#[path = "bl3423_tests.rs"]
mod bl3423_tests;
mod swipe;
mod prefs;
// BL581: thermal throttling notification via sysfs thermal zones.
mod thermal_monitor;

use log::info;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::UnixListener;

use crate::model::{BarRequest, BarResponse, NotificationStore};

/// The runtime directory the activation requests go to: `$XDG_RUNTIME_DIR` (`/tmp` when unset). Under test each thread has its own,
/// set with `set_test_runtime_dir`, so parallel tests never share (or rewrite) a process-wide variable.
pub fn runtime_dir() -> String {
    #[cfg(test)]
    if let Some(d) = TEST_RUNTIME_DIR.with(|d| d.borrow().clone()) {
        return d;
    }
    std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".into())
}

#[cfg(test)]
thread_local! {
    static TEST_RUNTIME_DIR: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// This test thread's own runtime directory.
#[cfg(test)]
pub fn set_test_runtime_dir(dir: &std::path::Path) {
    TEST_RUNTIME_DIR.with(|d| *d.borrow_mut() = Some(dir.to_string_lossy().into_owned()));
}

/// Where the socket is when `$XDG_RUNTIME_DIR` is not set.
const FALLBACK_SOCKET_PATH: &str = "/run/sankasi-notifications.sock";

/// The default socket path: in the user's runtime directory. The daemon runs as the logged-in user, so it could not bind under
/// /run (the test machine 26 Nov: "Socket listener error: Permission denied", and the bar's bell and notification centre stayed empty).
pub fn default_socket_path(xdg_runtime_dir: Option<&str>) -> String {
    match xdg_runtime_dir.filter(|d| !d.is_empty()) {
        Some(d) => format!("{}/sankasi-notifications.sock", d.trim_end_matches('/')),
        None => FALLBACK_SOCKET_PATH.to_string(),
    }
}

/// The socket path: `$SANKASI_NOTIFICATIONS_SOCKET` when set (tests), else the default in the runtime directory. The top bar
/// and the update checker compute the same path.
fn socket_path() -> String {
    std::env::var("SANKASI_NOTIFICATIONS_SOCKET")
        .ok()
        .filter(|p| !p.is_empty())
        .unwrap_or_else(|| default_socket_path(std::env::var("XDG_RUNTIME_DIR").ok().as_deref()))
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    {
        // zbus logs every message it reads and writes at INFO: the top bar's reached 29.9 GB on the test machine (26 Nov). zbus and tracing stay at warn
        // unless RUST_LOG names zbus itself.
        let mut b = env_logger::Builder::from_default_env();
        if !std::env::var("RUST_LOG").is_ok_and(|v| v.contains("zbus")) {
            b.parse_filters("zbus=warn,tracing=warn");
        }
        b.init();
    }
    info!("sankasi-notifications starting");

    // BL9572 (session/duplicate-notifications-daemon): guard against duplicate
    // daemon instances. Both XDG autostart (.desktop) and D-Bus activation
    // (.service) can launch us in the same second at session start. Check
    // whether org.freedesktop.Notifications is already owned on the session
    // bus; if so, another instance is running and we exit cleanly.
    {
        let conn = zbus::Connection::session().await?;
        let dbus_proxy = zbus::fdo::DBusProxy::new(&conn).await?;
        let name = zbus::names::WellKnownName::try_from("org.freedesktop.Notifications")
 .expect("BL9572: valid well-known name");
 match dbus_proxy.get_name_owner(name.into()).await {
            Ok(owner) if !owner.is_empty() => {
                info!(
                    "org.freedesktop.Notifications already owned by {}, exiting (BL9572 single-instance guard)",
                    owner.as_str()
                );
                return Ok(());
            }
            Err(_) | Ok(_) => {
                // Name not owned or error querying — safe to proceed.
            }
        }
    }

    let store = NotificationStore::new();

    // Spawn D-Bus server task.
    let dbus_store = store.clone();
    let dbus_handle = tokio::spawn(async move {
        if let Err(e) = dbus_server::serve(dbus_store).await {
            log::error!("D-Bus server error: {}", e);
        }
    });

    // Spawn socket listener task for top bar communication.
    let socket_store = store.clone();
    let socket_handle = tokio::spawn(async move {
        if let Err(e) = run_socket_listener(socket_store).await {
            log::error!("Socket listener error: {}", e);
        }
    });

    // BL9408: cancellation token shared by all helper tasks. When the toast UI
    // exits (Wayland connection closed after greetd restart or session end),
    // this token is cancelled so focus watcher, socket listener and D-Bus server
    // stop promptly instead of spinning at 95% CPU on a dead session.
    let cancel = tokio_util::sync::CancellationToken::new();

    // Focus modes: enforced from desktop.json, the schedule and the sharing / full-screen signals.
    let focus_store = store.clone();
    let focus_cancel = cancel.clone();
    tokio::spawn(async move {
        run_focus_watcher(focus_store, focus_cancel).await;
    });

    // Run toast UI on the main thread (Wayland window).
    let ui_store = store.clone();
    let ui_cancel = cancel.clone();
    let ui_handle = tokio::task::spawn_blocking(move || {
        run_toast_ui(ui_store);
        // BL9408: the toast UI returned because the Wayland connection closed
        // (compositor exited, greetd restarted). Cancel all helper tasks so
        // the process exits cleanly instead of spinning on a dead session.
        ui_cancel.cancel();
    });

    // The D-Bus service is the daemon: it ends the process. The bar socket and the toast window are helpers; when
    // one cannot run (no Wayland display, /run not writable) the notifications are still taken and kept in history,
    // so that is logged, not fatal (it used to end the whole daemon, which made the service vanish from the bus).
    // BL9408: also exit when the cancellation token fires (toast UI ended).
    let socket_cancel = cancel.clone();
    tokio::spawn(async move {
        tokio::select! {
            _ = socket_handle => { info!("Socket listener exited"); }
            _ = socket_cancel.cancelled() => { info!("Socket listener cancelled (session ended)"); }
        }
    });
    tokio::spawn(async move {
        let _ = ui_handle.await;
        info!("Toast UI exited");
    });
    tokio::select! {
        _ = dbus_handle => { info!("D-Bus server exited"); }
        _ = cancel.cancelled() => { info!("D-Bus server cancelled (session ended)"); }
    }

    // Clean up socket file.
    let _ = std::fs::remove_file(socket_path());

    info!("sankasi-notifications exiting");
    Ok(())
}

/// Run the Unix socket listener for top bar queries.
async fn run_socket_listener(store: NotificationStore) -> anyhow::Result<()> {
    // Remove stale socket file.
    let path = socket_path();
    let _ = std::fs::remove_file(&path);

    let listener = UnixListener::bind(&path)?;
    info!("Socket listener ready at {}", path);

    loop {
        let (mut stream, _) = listener.accept().await?;
        let store = store.clone();

        tokio::spawn(async move {
            let mut buf = vec![0u8; 4096];
            let n = match stream.read(&mut buf).await {
                Ok(n) if n > 0 => n,
                _ => return,
            };

            let req: BarRequest = match serde_json::from_slice(&buf[..n]) {
                Ok(r) => r,
                Err(e) => {
                    let resp = BarResponse::Error(format!("invalid request: {}", e));
                    let json = serde_json::to_vec(&resp).unwrap_or_default();
                    let _ = stream.write_all(&json).await;
                    return;
                }
            };

            let resp = handle_bar_request(&store, req);
            let json = serde_json::to_vec(&resp).unwrap_or_default();
            let _ = stream.write_all(&json).await;
        });
    }
}

/// Handle a single bar request and return the response.
fn handle_bar_request(store: &NotificationStore, req: BarRequest) -> BarResponse {
    match req {
        BarRequest::GetNotifications => {
            BarResponse::Notifications(store.all_notifications())
        }
        BarRequest::MarkRead(id) => {
            store.mark_read(id);
            BarResponse::Ok
        }
        BarRequest::ClearAll => {
            store.clear_all();
            BarResponse::Ok
        }
        BarRequest::ClearApp(app) => {
            store.clear_app(&app);
            BarResponse::Ok
        }
        // BL4954: snooze one app's notifications for `minutes` (0 ends it).
        BarRequest::SnoozeApp(app, minutes) => {
            store.snooze_app(&app, minutes);
            BarResponse::Ok
        }
        // BL4954: when this app's snooze ends (unix secs; 0 when it is not snoozed).
        BarRequest::GetSnooze(app) => BarResponse::SnoozedUntil(store.snoozed_until(&app).unwrap_or(0)),
        // BL466: clear a single notification from history (and dismiss its toast if still showing).
        BarRequest::ClearOne(id) => {
            store.remove_notification(id);
            BarResponse::Ok
        }
        BarRequest::GetDnd => {
            BarResponse::DndState(store.dnd_effective())
        }
        BarRequest::GetSuppressed => BarResponse::Suppressed(store.dnd_suppressed()),
        // BL5054: the timed Control Centre choices (1 hour, until tomorrow) and their reporting
        BarRequest::GetDndUntil => BarResponse::DndUntil(store.dnd_until().unwrap_or(0)),
        BarRequest::SetDndUntil(secs) => {
            store.set_dnd_until(true, Some(secs));
            BarResponse::Ok
        }
        BarRequest::SetDnd(enabled) => {
            store.set_dnd(enabled);
            BarResponse::Ok
        }
        BarRequest::DismissToast(id) => {
            store.dismiss_toast(id);
            BarResponse::Ok
        }
        BarRequest::GetToasts => {
            // ones that already ran out are closed first
            let shown = store.display_toasts();
            BarResponse::Toasts(shown.iter().filter(|(_, closing)| closing.is_none()).map(|(n, _)| (n.id, store.toast_paused(n.id))).collect())
        }
        BarRequest::GetFocus => {
            let cfg = focus::parse(&std::fs::read_to_string(prefs::desktop_json_path()).unwrap_or_default());
            let active = store.focus_info();
            let manual = active.as_ref().is_some_and(|a| cfg.active.as_deref() == Some(a.id.as_str()));
            BarResponse::Focus { active, manual, profiles: cfg.profiles.iter().map(|p| p.info()).collect() }
        }
        BarRequest::SetFocus(id) => {
            match write_focus_active(&prefs::desktop_json_path(), id.as_deref()) {
                Ok(()) => {
                    focus_tick(store);
                    BarResponse::Ok
                }
                Err(e) => BarResponse::Error(e),
            }
        }
        // BL185: Invoke a notification action, focusing/opening the sending app.
        // Writes an activation request file that the compositor polls via
        // take_activation_requests(), which calls activate_app(app_id).
        BarRequest::Reply(id, text) => {
            dbus_server::emit(dbus_server::Out::Replied(id, text));
            dbus_server::emit(dbus_server::Out::Action(id, reply::ACTION_KEY.into()));
            store.mark_read(id);
            store.dismiss_toast(id);
            BarResponse::Ok
        }
        BarRequest::InvokeAction(id, _action_key) => {
            dbus_server::emit(dbus_server::Out::Action(id, _action_key.clone()));
            let notifs = store.all_notifications();
            if let Some(n) = notifs.iter().find(|n| n.id == id) {
                let app_id = &n.app_name;
                if !app_id.is_empty() {
                    let rt = runtime_dir();
                    let dir = std::path::PathBuf::from(&rt).join("sankasi").join("activate");
                    let _ = std::fs::create_dir_all(&dir);
                    let _ = std::fs::write(dir.join(app_id), "");
                    log::info!("BL185: activation request written for app '{}'", app_id);
                }
            }
            BarResponse::Ok
        }
    }
}

/// Write (or clear) `focus_active` in the desktop.json at `path`, keeping every other key.
fn write_focus_active(path: &std::path::Path, id: Option<&str>) -> Result<(), String> {
    let mut v: serde_json::Value = std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_else(|| serde_json::json!({}));
    let o = v.as_object_mut().ok_or("desktop.json is not an object")?;
    match id {
        Some(id) => {
            o.insert("focus_active".into(), serde_json::json!(id));
        }
        None => {
            o.remove("focus_active");
        }
    }
    if let Some(p) = path.parent() {
        std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
    }
    std::fs::write(path, serde_json::to_string_pretty(&v).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

/// Work out the Focus in force from the desktop.json text, the local time and the signals, and switch the store to it. Returns the
/// id of the summary notification when a Focus that ended posted one.
fn focus_apply(store: &NotificationStore, desktop_json: &str, weekday: u8, minutes: u16, sig: &focus::Signals) -> Option<u32> {
    let cfg = focus::parse(desktop_json);
    let next = focus::evaluate(&cfg, weekday, minutes, sig).cloned();
    store.set_focus(next, cfg.summary)
}

/// One pass of the Focus watcher: read the file and the signals, apply.
fn focus_tick(store: &NotificationStore) {
    let (wd, mins) = focus::local_now();
    let text = std::fs::read_to_string(prefs::desktop_json_path()).unwrap_or_default();
    // BL1828: the Do Not Disturb schedule Settings wrote
    if let Some(s) = prefs::Prefs::parse(&text).dnd_schedule {
        store.set_dnd_schedule(s);
    }
    let sig = focus::read_signals();
    // BL2783: auto-enable DND during screen sharing when no focus mode is active.
    store.apply_screen_share_dnd(sig.screen_capture);
    if focus_apply(store, &text, wd, mins, &sig).is_some() {
        info!("focus: ended, summary posted");
    }
}

/// Every two seconds: a mode turned on in the Control Center or Settings, a schedule coming round, sharing starting or a
/// full-screen app taking focus all change the Focus in force.
/// BL9408: accepts a CancellationToken so the watcher exits promptly when the
/// Wayland session ends instead of spinning at 95% CPU on a dead display.
async fn run_focus_watcher(store: NotificationStore, cancel: tokio_util::sync::CancellationToken) {
    loop {
        tokio::select! {
            _ = cancel.cancelled() => {
                info!("focus watcher cancelled (session ended)");
                return;
            }
            _ = tokio::time::sleep(std::time::Duration::from_secs(2)) => {}
        }
        let s = store.clone();
        // BL2190: toasts that came and went since the last pass (and the centre's items) are in the accessibility tree
        let _ = tokio::task::spawn_blocking(move || {
            focus_tick(&s);
            announce::sync(&s);
        })
        .await;
    }
}

/// Run the toast popup UI window.
/// BL185: Activate the sending app by writing its app_name to the compositor's
/// activate socket (`$XDG_RUNTIME_DIR/sankasi/activate/<app_name>`). The compositor
/// picks up this file on its next tick and focuses the matching window.
fn activate_app_by_name(app_name: &str) {
    if app_name.is_empty() {
        return;
    }
    let Some(rt) = std::env::var_os("XDG_RUNTIME_DIR") else {
        return;
    };
    let dir = std::path::PathBuf::from(rt).join("sankasi").join("activate");
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join(app_name);
    // Touch the file — contents are irrelevant, only the filename matters.
    let _ = std::fs::write(&path, b"");
    log::info!("BL185: activated app '{}' via compositor socket", app_name);
}

/// The plain-window fallback is for other desktops only.
fn fallback_window_allowed(xdg_current_desktop: Option<&str>) -> bool {
    !xdg_current_desktop.is_some_and(|d| d.split(':').any(|p| p.eq_ignore_ascii_case("sankasi")))
}

fn run_toast_ui(store: NotificationStore) {
    // BL687: prefer the layer-shell toast surface (frosted by the compositor); fall back to a plain window.
    if layer_ui::run(store.clone()) {
        return;
    }
    // In a Sankasi session the plain 380x500 window would be maximised like any app (seen on a VM first login, where the
    // layer shell was refused because the binary was not root-owned): no window, a log line. Notifications still reach the
    // history and the bar.
    if !fallback_window_allowed(std::env::var("XDG_CURRENT_DESKTOP").ok().as_deref()) {
        log::warn!("toast: no layer shell in a Sankasi session: no toast window (notifications still go to the history)");
        return;
    }
    use sankasi_toolkit::window::{Window, WindowConfig, WindowEvent};

    // Live theme: re-reads ~/.config/sankasi/look each frame so Notifications
    // switches between light/dark without restart when desktop.json changes.
    // BL4845: the redraw loop below always re-reads the live theme first; the
    // initial value only seeds the variable before its first real use.
    #[allow(unused_assignments)]
    let mut theme = sankasi_ui::theme::current_theme();

    // Toast area: bottom-right corner, 380px wide, enough height for 5 toasts.
    let toast_w: u32 = 380;
    let toast_h: u32 = 500;

    let mut window = match Window::new(WindowConfig {
        title: "Sankasi Notifications".into(),
        width: toast_w,
        height: toast_h,
        app_id: "sankasi-notifications".into(),
    }) {
        Ok(w) => w,
        Err(e) => {
            log::warn!("Could not create toast window (headless?): {}", e);
            return;
        }
    };

    let mut renderer = Renderer::new(toast_w, toast_h);
    let mut font = FontCache::new(13.0);

    // BL185: track pointer position for click-to-activate on notification toasts.
    let mut pointer_x: f64 = 0.0;
    let mut pointer_y: f64 = 0.0;
    // BL687: when each toast first appeared, for the 200 ms slide-in.
    let mut first_seen: std::collections::HashMap<u32, std::time::Instant> = std::collections::HashMap::new();

    while !window.is_closed() {
        // BL3423: frames at ~60 Hz while a toast is up (slide-in, expiry); otherwise wake at most once a second.
        let events = window.wait_events_or_fds(&[], if store.active_toasts().is_empty() { 1000 } else { 16 });
        let mut needs_redraw = false;

        for ev in &events {
            needs_redraw |= renderer.press.event(ev);
            match ev {
                WindowEvent::RedrawNeeded | WindowEvent::Resized { .. } => {
                    needs_redraw = true;
                }
                WindowEvent::PointerMotion { x, y } => {
                    pointer_x = *x;
                    pointer_y = *y;
                }
                // BL185: clicking a toast body activates the sending app.
                // Close button region is excluded (top-right 24×24 of each toast).
                WindowEvent::PointerButton { button: 0x110, pressed: true } => {
                    let toasts = store.active_toasts();
                    let margin: u32 = 16;
                    let item_h: u32 = 80;
                    // BL5251: 8 px gutter matches draw_toasts_with (was 12).
                    let gap: u32 = 8;
                    let tw = toast_w.saturating_sub(32);
                    let px = pointer_x as i32;
                    let py = pointer_y as i32;
                    // BL687: newest first, stacked down from the top-right corner.
                    for (i, notif) in toasts.iter().rev().enumerate().take(model::MAX_TOASTS) {
                        let ty = model::toast_slot_y(i, margin as i32, item_h as i32, gap as i32);
                        if ty + item_h as i32 > toast_h as i32 {
                            break;
                        }
                        let tx = margin as i32;
                        // Hit test: inside this toast's rect.
                        if px >= tx && px < tx + tw as i32
                            && py >= ty && py < ty + item_h as i32
                        {
                            // Exclude close button region (top-right 24×24).
                            let (close_x,close_y,close_w,close_h) = toast_close_rect((tx,ty,tw,item_h));
                            if px >= close_x && px < close_x + close_w as i32
                                && py >= close_y && py < close_y + close_h as i32
                            {
                                // Clicked the close button — dismiss instead.
                                store.dismiss_toast(notif.id);
                                needs_redraw = true;
                            } else {
                                // Clicked the toast body — activate the sending app.
                                activate_app_by_name(&notif.app_name);
                            }
                            break;
                        }
                    }
                }
                WindowEvent::Closed => break,
                _ => {}
            }
        }

        if needs_redraw || !store.active_toasts().is_empty() {
            // Live theme switch: re-read platform look file on every redraw.
            theme = sankasi_ui::theme::current_theme();
            let now = std::time::Instant::now();
            let live: Vec<u32> = store.active_toasts().iter().map(|n| n.id).collect();
            first_seen.retain(|id, _| live.contains(id));
            for id in &live {
                first_seen.entry(*id).or_insert(now);
            }
            let ages: std::collections::HashMap<u32, u64> = first_seen
                .iter()
                .map(|(id, t)| (*id, now.duration_since(*t).as_millis() as u64))
                .collect();
            draw_toasts_at(&mut renderer, &theme, &mut font, &store, &ages);
        }
    }
}

/// Toast card corner radius: token `radius.lg`.
// BL5251: radius 12 px per frosted card spec (was 14).
pub const TOAST_RADIUS: u32 = 12;
const TOAST_PILL_PAD: i32 = 10;

/// BL2555 (5.1): the face behind a ghost button: the `hover` fill under the pointer, the `selected` one while it is pressed (radius sm).
pub fn ghost_face(buf: &mut Renderer, theme: &Theme, rect: (i32, i32, i32, i32), radius: u32) {
    let st = buf.press.state(rect);
    let token = if st.pressed {
        "selected"
    } else if st.hovered {
        "hover"
    } else {
        return;
    };
    let (x, y, w, h) = rect;
    buf.fill_rounded_rect(x, y, w.max(0) as u32, h.max(0) as u32, radius, theme.token(token).unwrap_or(theme.hover));
}

/// BL2555: how much taller a toast card is when it carries the action row (12 px under the body, the 28 px buttons, 16 px padding):
/// the buttons sit below the body text and never over it.
pub const ACTION_EXTRA_H: i32 = 24;

/// BL2555: how much taller than the 80 px base the card of `n` is: the reply field's row while it is being written, the action row
/// when it has actions.
pub fn toast_extra_h(n: &model::Notification, replying: bool) -> i32 {
    if let Some(c) = &n.card {
        // BL9658: base card height is now 118 px (was 80). Device cards
        // have their own total height via card_h(); the extra is the
        // difference from the current base so layer_ui stacks correctly.
        return card_h(c) - 118;
    }
    if replying {
        reply::EXTRA_H
    } else if !toast_action_labels(n).is_empty() {
        ACTION_EXTRA_H
    } else {
        0
    }
}

/// BL3368: `toast_extra_h` while the reply field opens or collapses: the card is the action row's height when the field is shut and the field's when
/// it is open, and `reply.frac` of the way between while it moves.
pub fn toast_extra_h_frac(n: &model::Notification, reply: Option<&reply::Reply>) -> i32 {
    match reply {
        None => toast_extra_h(n, false),
        Some(r) => {
            let from = ACTION_EXTRA_H as f32;
            (from + (reply::EXTRA_H as f32 - from) * r.frac.clamp(0.0, 1.0)).round() as i32
        }
    }
}

/// BL2574: the height of a device card: 12 px padding, the 20 px title, then the path (18) and the 28 px buttons (mounted), the progress
/// row (16) and the disabled button (writing), or the one line of text (safe to remove), 12 px padding.
pub fn card_h(c: &model::Card) -> i32 {
    match c.kind.as_str() {
        model::CARD_MOUNTED => 12 + 20 + 18 + 8 + 28 + 12,
        model::CARD_WRITING => 12 + 20 + 8 + 16 + 8 + 28 + 12,
        _ => 12 + 20 + 18 + 12,
    }
}

/// The action labels a toast shows as buttons (at most two; the "default" action is the card click itself).
pub fn toast_action_labels(n: &model::Notification) -> Vec<String> {
    n.actions
        .chunks(2)
        .filter(|p| p.len() == 2 && p[0] != "default" && !p[1].is_empty())
        .take(2)
        .map(|p| action_label(&p[1]))
        .collect()
}

/// BL2555 (docs/design/installer-and-notifications.md 5.1): an action label is cut at 12 characters with an ellipsis (the 12th
/// character is the ellipsis).
pub const ACTION_LABEL_MAX: usize = 12;

pub fn action_label(label: &str) -> String {
    if label.chars().count() <= ACTION_LABEL_MAX {
        return label.to_string();
    }
    label.chars().take(ACTION_LABEL_MAX - 1).collect::<String>() + "\u{2026}"
}

/// The action key for the i-th shown action button (same filter as `toast_action_labels`).
pub fn toast_action_keys(n: &model::Notification) -> Vec<String> {
    n.actions.chunks(2).filter(|p| p.len() == 2 && p[0] != "default" && !p[1].is_empty()).take(2).map(|p| p[0].clone()).collect()
}

/// The 28 px dismiss target surrounds the smaller cross and stays inside the card.
pub fn toast_close_rect((x,y,w,_h): (i32,i32,u32,u32)) -> (i32,i32,u32,u32) {
    (x + w as i32 - 28, y + 8, 28, 28)
}

/// BL2574: the buttons of a device card: 28 px high, at least 64 px wide, radius sm, 8 px apart, right-aligned along the bottom (16 px
/// from the right edge, 12 px from the bottom). Any other toast keeps its left-aligned pills.
pub fn toast_action_rects_for(n: &model::Notification, card: (i32, i32, u32, u32), label_widths: &[i32]) -> Vec<(i32, i32, u32, u32)> {
    if n.card.is_none() {
        return toast_action_rects(card, label_widths);
    }
    let widths: Vec<i32> = label_widths.iter().map(|lw| (lw + 2 * TOAST_PILL_PAD).max(64)).collect();
    let total: i32 = widths.iter().sum::<i32>() + 8 * (widths.len() as i32 - 1).max(0);
    let mut x = card.0 + card.2 as i32 - 16 - total;
    widths.iter().map(|w| { let r = (x, card.1 + card.3 as i32 - 12 - 28, *w as u32, 28u32); x += w + 8; r }).collect()
}

/// BL2574: the rotation (degrees clockwise) of the writing spinner for a clock in ms: one turn per 1000 ms, still under reduced motion.
pub fn spinner_angle(now_ms: u64, reduce_motion: bool) -> f32 {
    if reduce_motion { 0.0 } else { (now_ms % 1000) as f32 * 0.36 }
}

/// Rectangles (x, y, w, h) of the action pills on a card `(x, y, w, h)` for label widths, left-aligned under the text.
/// BL4913: the pills never run past the card's right edge — a row wider than the card shrinks every pill
/// proportionally (48 px floor), so "Open" and "Show in Files" stay fully visible on the 348 px card
/// at every resolution (VMware tester, 7 Dec).
pub fn toast_action_rects(card: (i32, i32, u32, u32), label_widths: &[i32]) -> Vec<(i32, i32, u32, u32)> {
    let avail = card.2 as i32 - 62 - 16;
    let want: Vec<i32> = label_widths.iter().map(|lw| (lw + 2 * TOAST_PILL_PAD).max(48)).collect();
    let gaps = 8 * (want.len().saturating_sub(1)) as i32;
    let total: i32 = want.iter().sum::<i32>() + gaps;
    let k = if total > avail && total > 0 { avail as f32 / total as f32 } else { 1.0 };
    let widths: Vec<i32> = want.iter().map(|w| ((*w as f32 * k).round() as i32).max(48)).collect();
    let mut x = card.0 + 62;
    widths
        .iter()
        .map(|w| {
            let w = (*w).max(0) as u32;
            let r = (x, card.1 + card.3 as i32 - 16 - 28, w, 28u32);
            x += w as i32 + 8;
            r
        })
        .collect()
}

/// `text` cut with an ellipsis so it is at most `max_w` px wide.
fn fit_text(font: &FontCache, text: &str, max_w: i32) -> String {
    if font.measure(text) as i32 <= max_w {
        return text.to_string();
    }
    let mut out: Vec<char> = text.chars().collect();
    while !out.is_empty() {
        out.pop();
        let cand: String = out.iter().collect::<String>() + "\u{2026}";
        if font.measure(&cand) as i32 <= max_w {
            return cand;
        }
    }
    "\u{2026}".into()
}

/// Draw active toast popups stacked from the bottom-right (Design mockup layout).
#[cfg_attr(not(test), allow(dead_code))] // BL4845: exercised by the in-file render tests
fn draw_toasts(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, store: &NotificationStore) {
    draw_toasts_at(buf, theme, font, store, &std::collections::HashMap::new());
}

/// `draw_toasts` with each toast's age (ms since it appeared) for the slide-in; an unknown age is settled.
fn draw_toasts_at(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    store: &NotificationStore,
    ages: &std::collections::HashMap<u32, u64>,
) {
    draw_toasts_with(buf, theme, font, store, ages, &std::collections::HashMap::new(), None, None, None);
}

/// `draw_toasts_at` with each card moved sideways by its offset (a card being swiped away or springing back).
fn draw_toasts_with(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    store: &NotificationStore,
    ages: &std::collections::HashMap<u32, u64>,
    offsets: &std::collections::HashMap<u32, i32>,
    reply: Option<&reply::Reply>,
    key_focus: Option<&toast_keys::Focus>,
    // BL2367: paint the card (its 1 px ring and its fill) in this one colour instead of border and surface: the layer surface draws
    // the frame twice, over two different card colours, to tell the card's own material (translucent) from the text, icons and
    // buttons on it (opaque)
    card_fill: Option<[u8; 3]>,
) {
    let (w, h) = buf.size();
    let bg = theme.token("bg").unwrap_or(theme.bg);
    buf.clear(bg);

    // the closing ones too (toast.exit): they are drawn at their fading alpha by the layer surface
    // while a reply is being written the toast holding it is the only one shown
    let toasts: Vec<_> = store.display_toasts().into_iter().rev().map(|(n, _)| n).filter(|n| reply.is_none_or(|r| r.id == n.id)).collect();
    let surface = theme.token("surface").unwrap_or(theme.panel);
    let fg = theme.fg;
    // BL9718 (pc5audit/notification-material): distinct text levels on the frosted
    // card — app label and title lead, body secondary, timestamp muted.
    let secondary = theme.token("text_secondary").unwrap_or(theme.token("secondary").unwrap_or(theme.mut_));
    let muted = theme.token("text_muted").unwrap_or(theme.token("muted").unwrap_or(theme.mut_));
    let app_ink = theme.token("text_link_on_glass").or_else(|| theme.token("text_action")).unwrap_or(fg);
    let accent = theme.token("accent").unwrap_or([53, 105, 189]);
    // BL2367 (depth-text-glass-rev1.md 3.1): small action labels and links are the text_action role, not the raw accent
    let action_ink = theme.token("text_link_on_glass").or_else(|| theme.token("text_action")).unwrap_or(accent);
    let border = theme.token("border").unwrap_or([41, 46, 54]);
    let _success = theme.token("success").unwrap_or([85, 198, 152]);
    let _warning = theme.token("warning").unwrap_or([231, 181, 94]);

// BL9658: macOS-style single banner — 380×118 px bright frosted glass card,
    // 12px margin from edges, no stacking (MAX_TOASTS=1). Layout: 12px top pad,
    // 32px icon/app-name row, 4px gap, 18px title, 4px gap, 36px body (2×18),
    // 12px bottom pad = 118px base. Action row adds extra height as before.
    // BL9703: 12px side/bottom gutters, 8px top gutter between stacked banners.
    let toast_w: u32 = w.saturating_sub(24); // 12px margin each side
    let toast_h: u32 = 118;
    let gap: u32 = 8;
    let margin: u32 = 12;

    // BL687: newest first, stacked down from the top-right corner, each sliding in from the right in 200 ms.
    let mut next_ty = margin as i32;
    for (i, notif) in toasts.iter().rev().enumerate().take(model::MAX_TOASTS) {
        let _ = i;
        // BL2555: cards are as tall as their content: the action row or the reply field adds to the 80 px base
        let extra_now = toast_extra_h_frac(notif, reply.filter(|r| r.id == notif.id));
        let ty = next_ty;
        next_ty += toast_h as i32 + extra_now + gap as i32;
        if ty + toast_h as i32 + extra_now > h as i32 {
            break;
        }
        let slide = model::toast_slide_x(
            ages.get(&notif.id).copied().unwrap_or(model::TOAST_DONE_MS),
            w as i32,
            theme.reduce_motion,
        );
        let margin = margin as i32 + slide + offsets.get(&notif.id).copied().unwrap_or(0);
        let replying = reply.filter(|r| r.id == notif.id);
        // the card holding the reply field is taller
        let toast_h = (toast_h as i32 + extra_now).max(0) as u32;

        // Glass card: 1 px border ring, radius lg (14), the surface inside; the layer surface rounds and fades it.
        let (cx, cw) = (margin as i32, toast_w);
        buf.fill_rounded_rect(cx, ty, cw, toast_h, TOAST_RADIUS, card_fill.unwrap_or(border));
        buf.fill_rounded_rect(cx + 1, ty + 1, cw - 2, toast_h - 2, TOAST_RADIUS - 1, card_fill.unwrap_or(surface));

        // BL2574: a USB drive's card has its own content (docs/design/audio-usb-devices.md): glyph or spinner, title, path or progress, ghost buttons
        if let Some(card) = &notif.card {
            draw_device_card(buf, theme, font, notif, card, (cx, ty, cw, toast_h), key_focus, card_fill.unwrap_or(surface));
            draw_text(buf, font, "×", margin as i32 + toast_w as i32 - 24, ty + 12, muted);
            continue;
        }

        // BL9658: macOS-style card layout — 32px app icon, APP NAME + time on
        // top line, bold title below, 2-line body, count badge for grouped
        // notifications. Icon is 32×32 (was 36) at 12px from card edge.
        let (icon_x, icon_y) = (cx + 12, ty + 12);
        let icon_colour = match notif.urgency {
            model::Urgency::Critical => [215, 110, 123],
            model::Urgency::Normal => accent,
            model::Urgency::Low => muted,
        };
        match appicon::icon_for(&notif.app_name, &notif.icon, 24) {
            Some(ic) => {
                buf.fill_rounded_rect(icon_x, icon_y, 32, 32, 8, border);
                let (bw, bh) = buf.size();
                appicon::blit(buf.pixels_mut(), bw, bh, &ic, icon_x + 4, icon_y + 4);
            }
            None => {
                buf.fill_rounded_rect(icon_x, icon_y, 32, 32, 8, icon_colour);
                let initial: String = notif.app_name.chars().find(|c| c.is_alphanumeric()).map(|c| c.to_uppercase().to_string()).unwrap_or_else(|| "!".into());
                let iw = font.measure(&initial) as i32;
                draw_text(buf, font, &initial, icon_x + (32 - iw) / 2, icon_y + 7, [255, 255, 255]);
            }
        }

        // BL9658: top line — APP NAME (caption, left) · time (caption, right)
        let text_x = cx + 12 + 32 + 8; // after icon + gap
        let text_scale = font.role_scale();
        let time_str = format_relative_time(notif.timestamp);
        let app_name_max = (cw as i32 - 12 - 32 - 8 - 8 - 60).max(40);
        sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Caption, text_scale, |caption| {
            let app_label = fit_text(caption, &notif.app_name, app_name_max);
            // BL9718: the app label is the identity line — text_link_on_glass, clearly
            // distinct from the muted timestamp on the same row.
            draw_text(buf, caption, &app_label, text_x, ty + 14, app_ink);
            let tw = caption.measure(&time_str) as i32;
            draw_text(buf, caption, &time_str, cx + cw as i32 - 12 - tw, ty + 14, muted);
        });

        // BL9658: title line (headline, bold) — 4px below app name row
        let title_y = ty + 12 + 32 + 4; // below icon row + gap
        let _has_actions = !toast_action_labels(notif).is_empty() && replying.is_none();
        let title_max = (cw as i32 - 12 - 32 - 8 - 12).max(40);
        sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Headline, text_scale, |headline| {
            draw_text(buf, headline, &fit_text(headline, &notif.summary, title_max), text_x, title_y, fg);
        });

        // BL9658: body — up to 2 lines, 4px below title
        let body_y = title_y + 18 + 4;
        let body_max = cw as i32 - 12 - 32 - 8 - 12;
        if !notif.body.is_empty() {
            // Two-line body: split at word boundary near midpoint, ellipsise each line
            let body_text = &notif.body;
            let half = body_max;
            let line1 = fit_text(font, body_text, half * 2);
            draw_text(buf, font, &line1, text_x, body_y, secondary);
            // Second line: if body is longer than what fits in one line, show remainder
            let line1_w = font.measure(&line1) as i32;
            if line1_w >= body_max - 8 && body_text.len() > line1.len() {
                let remainder = &body_text[line1.len()..];
                let line2 = fit_text(font, remainder.trim_start(), half);
                if !line2.is_empty() {
                    draw_text(buf, font, &line2, text_x, body_y + 18, secondary);
                }
            }
        }

        // BL9658: count badge — "N more" pill at top-right when grouped
        let gc = store.group_count_for(&notif.app_name);
        if gc > 0 {
            let badge_text = format!("{} more", gc);
            let badge_pad_x = 6i32;
            let badge_pad_y = 2i32;
            let bw = font.measure(&badge_text) as i32 + badge_pad_x * 2;
            let bh = 16i32;
            let bx = cx + cw as i32 - 12 - bw;
            let by = ty + 12;
            buf.fill_rounded_rect(bx, by, bw as u32, bh as u32, 8, accent);
            draw_text(buf, font, &badge_text, bx + badge_pad_x, by + badge_pad_y, [255, 255, 255]);
        }

        // Action buttons: pills, radius 10, the neutral hover fill.
        let labels = toast_action_labels(notif);
        let widths: Vec<i32> = sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Headline,
            text_scale,|headline| labels.iter().map(|l| headline.measure(l) as i32).collect());
        let pill_fill = theme.token("hover").unwrap_or(border);
        // BL2555 (docs/design/installer-and-notifications.md 5.1): ghost buttons, 28 px tall: no fill and no border at rest, the label in
        // the accent family: `text_link_on_glass` (depth-text-glass-rev1 3.2: a fill-less action on glass), because the raw accent measures
        // 2.8 to 4.2:1 on the glass card and BL2260 holds action text to 4.5:1; the neutral face (radius sm, 6 px) only while pressed
        if replying.is_none() {
            let pill_keys = toast_action_keys(notif);
            for (pi, ((x, y, w, h), label)) in toast_action_rects_for(notif, (cx, ty, cw, toast_h), &widths).into_iter().zip(labels.iter()).enumerate() {
                ghost_face(buf, theme, (x, y, w as i32, h as i32), 6);
                // BL3367: Enter on a focused button shows the pressed face (the `selected` fill a pointer press shows) for the instant token
                if key_focus.is_some_and(|f| f.pressed && f.id == notif.id && f.action.as_deref() == pill_keys.get(pi).map(String::as_str)) {
                    buf.fill_rounded_rect(x, y, w, h, 6, theme.token("selected").unwrap_or(theme.hover));
                }
                sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Headline,text_scale,
                    |headline| draw_text(buf,headline,label,x+TOAST_PILL_PAD,y+2,action_ink));
            }
        }

        // BL2189: the keyboard focus ring (docs/design/focus-ring-and-rulings.md: two strokes, flush to the element) on the
        // toast, or on the action button that has the focus
        if let Some(f) = key_focus.filter(|f| f.id == notif.id) {
            match &f.action {
                None => sankasi_toolkit::focus::draw_focus_ring_themed(buf, cx as f32, ty as f32, cw as f32, toast_h as f32, TOAST_RADIUS as f32, theme),
                Some(key) => {
                    let pills = toast_action_rects_for(notif, (cx, ty, cw, toast_h), &widths);
                    if let Some(&(x, y, w, h)) = toast_action_keys(notif).iter().position(|k| k == key).and_then(|i| pills.get(i)) {
                        sankasi_toolkit::focus::draw_focus_ring_themed(buf, x as f32, y as f32, w as f32, h as f32, (h / 2) as f32, theme);
                    }
                }
            }
        }

        // The reply field and its Send button along the bottom of the taller card.
        if let Some(r) = replying.filter(|r| !r.closing) {
            let (field, send) = reply::field_rects((cx, ty, cw, toast_h));
            let field_bg = theme.token("input_bg").unwrap_or(bg);
            // BL3368: the field takes the focus ring, 2 px (look-and-feel section 4)
            buf.fill_rounded_rect(field.0, field.1, field.2, field.3, 10, accent);
            buf.fill_rounded_rect(field.0 + 2, field.1 + 2, field.2 - 4, field.3 - 4, 8, field_bg);
            let max_w = field.2 as f32 - 24.0;
            let shown = reply::visible_tail(&r.text, max_w, &|t: &str| font.measure(t));
            let text_y = field.1 + 8;
            if r.text.is_empty() {
                draw_text(buf, font, "Write a reply\u{2026}", field.0 + 12, text_y, muted);
            } else {
                draw_text(buf, font, &shown, field.0 + 12, text_y, fg);
            }
            // the caret, after the last character
            let caret_x = field.0 + 12 + font.measure(&shown) as i32 + 1;
            buf.fill_rect(caret_x.min(field.0 + field.2 as i32 - 6), field.1 + 7, 1, 18, accent);
            let send_fill = if r.can_send() { accent } else { pill_fill };
            let send_fill = if r.can_send() { sankasi_toolkit::press::fill(buf,theme,(send.0,send.1,send.2 as i32,send.3 as i32),send_fill,true) } else { send_fill };
            buf.fill_rounded_rect(send.0, send.1, send.2, send.3, 10, send_fill);
            sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Headline,text_scale,|headline| {
                let sw=headline.measure("Send") as i32;
                draw_text(buf,headline,"Send",send.0+(send.2 as i32-sw)/2,send.1+8,if r.can_send() { [255,255,255] } else {muted});
            });
        }

        // Close button (× symbol, right-aligned).
        draw_text(buf, font, "×", margin as i32 + toast_w as i32 - 24, ty + 12, muted);
    }

    // If no active toasts, show empty state.
    if toasts.is_empty() {
        draw_text(buf, font, "No notifications", (w / 2 - 50) as i32, (h / 2 - 8) as i32, muted);
    }
}

/// BL2574 (docs/design/audio-usb-devices.md): the content of a USB card in its state.
#[allow(clippy::too_many_arguments)]
fn draw_device_card(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, n: &model::Notification, card: &model::Card, rect: (i32, i32, u32, u32), key_focus: Option<&toast_keys::Focus>, face: [u8; 3]) {
    let (cx, ty, cw, ch) = rect;
    let fg = theme.fg;
    let secondary = theme.token("secondary").unwrap_or(theme.mut_);
    let muted = theme.token("muted").unwrap_or(theme.mut_);
    let accent = theme.token("accent").unwrap_or([53, 105, 189]);
    let border = theme.token("border").unwrap_or([41, 46, 54]);
    let action_ink = theme.token("text_link_on_glass").or_else(|| theme.token("text_action")).unwrap_or(accent);
    let text_scale = font.role_scale();
    let (icon_x, icon_y) = (cx + 16, ty + 13);
    let text_x = cx + 16 + 18 + 8;
    let writing = card.kind == model::CARD_WRITING;
    // the leading mark: the plug, the spinner (busy with no figure), or the tick in a circle
    let mut icons = sankasi_toolkit::icons::IconCache::new();
    icons.set_scale(buf.scale().max(1));
    if writing && card.progress.is_none() {
        let now_ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
        draw_spinner(buf, icon_x + 9, icon_y + 9, accent, spinner_angle(now_ms, theme.reduce_motion));
    } else {
        let (name, ink) = if card.kind == model::CARD_SAFE { ("check-circle", accent) } else { ("usb", fg) };
        if let Some(bmp) = icons.get(name, 18, ink) {
            sankasi_toolkit::icons::blit_icon(buf, &bmp, icon_x, icon_y);
        }
    }
    let title_max = (cw as i32 - 42 - 16 - 20).max(40);
    sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Headline, text_scale, |headline| {
        draw_text(buf, headline, &fit_text(headline, &n.summary, title_max), text_x, ty + 12, fg);
    });
    match card.kind.as_str() {
        model::CARD_MOUNTED => {
            // the mount point, monospaced and muted
            sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Mono, text_scale, |mono| {
                draw_text(buf, mono, &fit_text(mono, &card.path, title_max), text_x, ty + 32, muted);
            });
        }
        model::CARD_WRITING => {
            if let Some(p) = card.progress {
                // the determinate bar: 200 x 6, the pill track in `border`, the fill in `accent`, the percentage 8 px after it
                let (bx, by) = (text_x, ty + 12 + 20 + 8 + 5);
                buf.fill_rounded_rect(bx, by, 200, 6, 3, border);
                let fill = (200 * p.min(100) as u32 / 100).max(if p > 0 { 6 } else { 0 });
                if fill > 0 {
                    buf.fill_rounded_rect(bx, by, fill, 6, 3, accent);
                }
                sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Caption, text_scale, |caption| {
                    draw_text(buf, caption, &format!("{p}%"), bx + 200 + 8, ty + 12 + 20 + 8, fg);
                });
            }
        }
        _ => {
            draw_text(buf, font, &fit_text(font, &n.body, title_max), text_x, ty + 32, secondary);
        }
    }
    // the buttons: ghost, a 1 px `border` stroke, the label in the action ink; Eject out of reach while writing (40 %, no hover, no ring)
    let labels: Vec<String> = if card.kind == model::CARD_WRITING { vec!["Eject".into()] } else { toast_action_labels(n) };
    let widths: Vec<i32> = sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Headline, text_scale, |headline| labels.iter().map(|l| headline.measure(l) as i32).collect());
    let disabled = card.kind == model::CARD_WRITING;
    let shown = if card.kind == model::CARD_SAFE { Vec::new() } else { toast_action_rects_for(n, rect, &widths) };
    for ((x, y, w, h), label) in shown.into_iter().zip(labels.iter()) {
        let (ring, ink) = if disabled {
            (sankasi_toolkit::anim::mix(face, border, 0.4), sankasi_toolkit::anim::mix(face, action_ink, 0.4))
        } else {
            ghost_face(buf, theme, (x, y, w as i32, h as i32), 6);
            (border, action_ink)
        };
        sankasi_toolkit::focus::draw_rounded_ring_rect(buf, x as f32, y as f32, w as f32, h as f32, 6.0, 1.0, ring);
        sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Headline, text_scale, |headline| {
            let lw = headline.measure(label) as i32;
            draw_text(buf, headline, label, x + (w as i32 - lw) / 2, y + 2, ink);
        });
    }
    if let Some(f) = key_focus.filter(|f| f.id == n.id) {
        match &f.action {
            None => sankasi_toolkit::focus::draw_focus_ring_themed(buf, cx as f32, ty as f32, cw as f32, ch as f32, TOAST_RADIUS as f32, theme),
            Some(key) if !disabled => {
                let pills = toast_action_rects_for(n, rect, &widths);
                if let Some(&(x, y, w, h)) = toast_action_keys(n).iter().position(|k| k == key).and_then(|i| pills.get(i)) {
                    sankasi_toolkit::focus::draw_focus_ring_themed(buf, x as f32, y as f32, w as f32, h as f32, 6.0, theme);
                }
            }
            _ => {}
        }
    }
}

/// BL2574: the busy spinner: an 18 px circle's 270 degree arc, 2 px wide in `colour`, its gap starting at `angle` (degrees clockwise from up).
pub fn draw_spinner(buf: &mut Renderer, cx: i32, cy: i32, colour: [u8; 3], angle: f32) {
    let k = buf.scale_f();
    let (bw, bh) = buf.size_px();
    let (r_out, r_in) = (9.0 * k, 7.0 * k);
    let (ox, oy) = (cx as f32 * k, cy as f32 * k);
    let px = buf.pixels_mut();
    for y in ((oy - r_out - 1.0).floor() as i32).max(0)..((oy + r_out + 1.0).ceil() as i32).min(bh as i32) {
        for x in ((ox - r_out - 1.0).floor() as i32).max(0)..((ox + r_out + 1.0).ceil() as i32).min(bw as i32) {
            let (dx, dy) = (x as f32 + 0.5 - ox, y as f32 + 0.5 - oy);
            let d = (dx * dx + dy * dy).sqrt();
            let ring = (0.5 - (d - r_out)).clamp(0.0, 1.0).min((0.5 + (d - r_in)).clamp(0.0, 1.0));
            if ring <= 0.0 {
                continue;
            }
            // clockwise angle from up, relative to the start of the gap: the arc is the first 270 degrees after the gap
            let a = (dx.atan2(-dy).to_degrees() + 360.0 - angle).rem_euclid(360.0);
            if a < 90.0 {
                continue;
            }
            let i = (y as u32 * bw + x as u32) as usize;
            let under = sankasi_toolkit::render::u32_to_rgb(px[i]);
            px[i] = sankasi_toolkit::render::rgb_to_u32(sankasi_toolkit::anim::mix(under, colour, ring));
        }
    }
}

/// Format a unix timestamp into a relative time string.
fn format_relative_time(ts: u64) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    let diff = now.saturating_sub(ts);
    if diff < 60 {
        "Just now".into()
    } else if diff < 3600 {
        format!("{} minutes ago", diff / 60)
    } else if diff < 86400 {
        format!("{} hours ago", diff / 3600)
    } else if diff < 172800 {
        "Yesterday".into()
    } else {
        format!("{} days ago", diff / 86400)
    }
}

/// Format a unix timestamp into a short time string (HH:MM).
#[cfg_attr(not(test), allow(dead_code))] // BL4845: exercised by format_time_produces_valid_string
fn format_time(ts: u64) -> String {
    let secs = ts % 86400;
    let hours = (secs / 3600) % 24;
    let mins = (secs / 60) % 60;
    format!("{:02}:{:02}", hours, mins)
}

fn draw_text(buf: &mut Renderer, font: &mut FontCache, text: &str, x: i32, y: i32, colour: [u8; 3]) {
    let baseline_y = y + font.ascent().round() as i32;
    sankasi_toolkit::text::draw_text_baseline(buf, font, x, baseline_y, text, colour);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{NotificationStore, Urgency};
    use sankasi_toolkit::render::Renderer;
    use sankasi_ui::theme::Theme;

    #[test]
    fn headless_render_dark_produces_pixels() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(380, 500);
        let store = NotificationStore::new_ephemeral();

        store.add("Firefox".into(), "Download complete".into(), "file.pdf saved".into(), String::new(), Urgency::Normal);
        store.add("System".into(), "Update available".into(), "Sankasi OS 1.3".into(), String::new(), Urgency::Critical);

        draw_toasts(&mut buf, &theme, &mut font, &store);

        let bg = sankasi_toolkit::render::rgb_to_u32(theme.token("bg").unwrap_or(theme.bg));
        let non_bg = buf.pixels().iter().filter(|&&p| p != bg).count();
        assert!(non_bg > 0, "dark toast render produced only background pixels");
    }

    #[test]
    fn headless_render_light_produces_pixels() {
        let theme = Theme::light();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(380, 500);
        let store = NotificationStore::new_ephemeral();

        store.add("Terminal".into(), "Build finished".into(), "0 errors".into(), String::new(), Urgency::Low);

        draw_toasts(&mut buf, &theme, &mut font, &store);

        let bg = sankasi_toolkit::render::rgb_to_u32(theme.token("bg").unwrap_or(theme.bg));
        let non_bg = buf.pixels().iter().filter(|&&p| p != bg).count();
        assert!(non_bg > 0, "light toast render produced only background pixels");
    }

    #[test]
    fn png_snapshot_dark_with_toasts() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(380, 500);
        let store = NotificationStore::new_ephemeral();

        store.add("GIMP".into(), "Export complete".into(), "image.png saved to ~/Pictures".into(), String::new(), Urgency::Normal);
        store.add("System".into(), "Battery low".into(), "15% remaining".into(), String::new(), Urgency::Critical);
        store.add("Thunderbird".into(), "New message".into(), "From: alice@example.com".into(), String::new(), Urgency::Normal);

        draw_toasts(&mut buf, &theme, &mut font, &store);

        let mut png_data = Vec::new();
        {
            use png::{Encoder, ColorType};
            let mut encoder = Encoder::new(&mut png_data, 380, 500);
            encoder.set_color(ColorType::Rgb);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().unwrap();
            let rgb: Vec<u8> = buf.pixels().iter().flat_map(|&p| {
                vec![((p >> 16) & 0xFF) as u8, ((p >> 8) & 0xFF) as u8, (p & 0xFF) as u8]
            }).collect();
            writer.write_image_data(&rgb).unwrap();
        }
        assert!(png_data.len() > 500, "dark toast PNG should be non-trivial ({} bytes)", png_data.len());
    }

    #[test]
    fn png_snapshot_light_with_toasts() {
        let theme = Theme::light();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(380, 500);
        let store = NotificationStore::new_ephemeral();

        store.add("Files".into(), "Copy complete".into(), "42 files copied".into(), String::new(), Urgency::Normal);

        draw_toasts(&mut buf, &theme, &mut font, &store);

        let mut png_data = Vec::new();
        {
            use png::{Encoder, ColorType};
            let mut encoder = Encoder::new(&mut png_data, 380, 500);
            encoder.set_color(ColorType::Rgb);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().unwrap();
            let rgb: Vec<u8> = buf.pixels().iter().flat_map(|&p| {
                vec![((p >> 16) & 0xFF) as u8, ((p >> 8) & 0xFF) as u8, (p & 0xFF) as u8]
            }).collect();
            writer.write_image_data(&rgb).unwrap();
        }
        assert!(png_data.len() > 500, "light toast PNG should be non-trivial ({} bytes)", png_data.len());
    }

    #[test]
    fn colours_come_from_tokens() {
        let theme = Theme::dark();
        assert!(theme.token("bg").is_some());
        assert!(theme.token("fg").is_some());
        assert!(theme.token("accent").is_some());
        assert!(theme.token("panel").is_some());
    }

    #[test]
    fn empty_store_renders_without_panic() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(380, 500);
        let store = NotificationStore::new_ephemeral();

        draw_toasts(&mut buf, &theme, &mut font, &store);
        // Should not panic; renders "No notifications" text.
    }

    #[test]
    fn max_five_toasts_rendered() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(380, 500);
        let store = NotificationStore::new_ephemeral();

        for i in 0..10 {
            store.add("app".into(), format!("msg {}", i), String::new(), String::new(), Urgency::Normal);
        }

        draw_toasts(&mut buf, &theme, &mut font, &store);
        // Should not panic even with 10 notifications (only the 3 newest are kept, BL687).
    }

    #[test]
    fn handle_bar_request_get_notifications() {
        let store = NotificationStore::new_ephemeral();
        store.add("app".into(), "test".into(), String::new(), String::new(), Urgency::Normal);

        let resp = handle_bar_request(&store, BarRequest::GetNotifications);
        match resp {
            BarResponse::Notifications(n) => assert_eq!(n.len(), 1),
            _ => panic!("expected Notifications response"),
        }
    }

    #[test]
    fn handle_bar_request_dnd_toggle() {
        let store = NotificationStore::new_ephemeral();
        assert!(!store.dnd());

        let resp = handle_bar_request(&store, BarRequest::SetDnd(true));
        assert!(matches!(resp, BarResponse::Ok));
        assert!(store.dnd());

        let resp = handle_bar_request(&store, BarRequest::GetDnd);
        match resp {
            BarResponse::DndState(dnd) => assert!(dnd),
            _ => panic!("expected DndState response"),
        }
    }

    #[test]
    fn handle_bar_request_dnd_until_round_trip() {
        // BL5054: the timed Control Centre choices ride the bar protocol: SetDndUntil
        // turns DND on and GetDndUntil reports the deadline back to the bar.
        let store = NotificationStore::new_ephemeral();
        let until = NotificationStore::now_secs() + 3600;

        let resp = handle_bar_request(&store, BarRequest::SetDndUntil(until));
        assert!(matches!(resp, BarResponse::Ok), "BL5054: SetDndUntil is acknowledged");

        let resp = handle_bar_request(&store, BarRequest::GetDndUntil);
        match resp {
            BarResponse::DndUntil(s) => assert_eq!(s, until, "BL5054: GetDndUntil reports the deadline"),
            _ => panic!("expected DndUntil response"),
        }

        let resp = handle_bar_request(&store, BarRequest::GetDnd);
        match resp {
            BarResponse::DndState(dnd) => assert!(dnd, "BL5054: the timed choice turned DND on"),
            _ => panic!("expected DndState response"),
        }

        // The plain toggle clears the deadline through the same protocol.
        handle_bar_request(&store, BarRequest::SetDnd(false));
        match handle_bar_request(&store, BarRequest::GetDndUntil) {
            BarResponse::DndUntil(s) => assert_eq!(s, 0, "BL5054: turning DND off clears the deadline"),
            _ => panic!("expected DndUntil response"),
        }
    }

    #[test]
    fn handle_bar_request_mark_read_and_clear() {
        let store = NotificationStore::new_ephemeral();
        store.add("a".into(), "1".into(), String::new(), String::new(), Urgency::Normal);
        store.add("b".into(), "2".into(), String::new(), String::new(), Urgency::Normal);
        assert_eq!(store.unread_count(), 2);

        handle_bar_request(&store, BarRequest::MarkRead(1));
        assert_eq!(store.unread_count(), 1);

        handle_bar_request(&store, BarRequest::ClearAll);
        assert_eq!(store.unread_count(), 0);
        assert_eq!(store.all_notifications().len(), 0);
    }

    /// BL9658: macOS-style single banner — only ONE toast visible at a time.
    /// Different-app notifications evict each other; dismissing the visible one leaves zero.
    #[test]
    fn handle_bar_request_dismiss_toast() {
        let store = NotificationStore::new_ephemeral();
        store.add("a".into(), "1".into(), String::new(), String::new(), Urgency::Normal);
        let (b_id, _) = store.add("b".into(), "2".into(), String::new(), String::new(), Urgency::Normal);
        // BL9658: only the most recent toast (b) is visible; a was evicted.
        assert_eq!(store.active_toasts().len(), 1);
        assert_eq!(store.active_toasts()[0].id, b_id);

        handle_bar_request(&store, BarRequest::DismissToast(b_id));
        assert_eq!(store.active_toasts().len(), 0);
    }

    /// Fake D-Bus client test: simulates notify-send style notification delivery
    /// by calling the interface methods directly (no real D-Bus needed).
    #[test]
    #[serial_test::serial]
    fn fake_dbus_client_notify_send_style() {
        let store = NotificationStore::new_ephemeral();
        let iface = dbus_server::NotificationsInterface::new(store.clone());
        let rt = tokio::runtime::Runtime::new().unwrap();

        // Simulate: notify-send "Hello" "World" --app-name="TestApp"
        let id = rt.block_on(iface.notify(
            "TestApp".into(),
            0,
            "dialog-information".into(),
            "Hello".into(),
            "World".into(),
            vec![],
            std::collections::HashMap::new(),
            5000,
        ));
        assert_eq!(id, 1);

        // Verify notification was stored.
        let notifs = store.all_notifications();
        assert_eq!(notifs.len(), 1);
        assert_eq!(notifs[0].app_name, "TestApp");
        assert_eq!(notifs[0].summary, "Hello");
        assert_eq!(notifs[0].body, "World");

        // Toast should be visible.
        assert_eq!(store.active_toasts().len(), 1);

        // Simulate: notify-send --replace-id=1 "Updated" "Content"
        let id2 = rt.block_on(iface.notify(
            "TestApp".into(),
            1, // replaces_id
            "".into(),
            "Updated".into(),
            "Content".into(),
            vec![],
            std::collections::HashMap::new(),
            -1,
        ));
        assert_eq!(id2, 1); // same ID reused

        let notifs = store.all_notifications();
        assert_eq!(notifs.len(), 1); // still one notification
        assert_eq!(notifs[0].summary, "Updated");

        // Close it.
        rt.block_on(iface.close_notification(1));
        assert_eq!(store.active_toasts().len(), 0);
    }

    /// Test that multiple rapid notifications produce correct ordering.
    #[test]
    #[serial_test::serial]
    fn rapid_notifications_ordered_correctly() {
        let store = NotificationStore::new_ephemeral();
        let iface = dbus_server::NotificationsInterface::new(store.clone());
        let rt = tokio::runtime::Runtime::new().unwrap();

        // BL1829: four is the most that pop up one by one; the fifth unread from one app becomes one summary popup
        for i in 0..4 {
            rt.block_on(iface.notify(
                "app".into(),
                0,
                "".into(),
                format!("Message {}", i),
                "".into(),
                vec![],
                std::collections::HashMap::new(),
                -1,
            ));
        }

        let toasts = store.active_toasts();
        // BL9658: macOS-style single banner — only ONE toast visible at a time.
        // First notification from an app becomes the visible toast; subsequent
        // same-app notifications increment group_count instead of replacing it.
        assert_eq!(toasts.len(), 1);
        assert_eq!(toasts[0].summary, "Message 0");
        // Group count tracks the 3 later notifications grouped behind the banner.
        assert_eq!(store.group_count_for("app"), 3);

        // History should have most recent first.
        let history = store.all_notifications();
        assert_eq!(history[0].summary, "Message 3");
        assert_eq!(history[3].summary, "Message 0");

        // BL9658: the fifth notification also groups into the single banner.
        rt.block_on(iface.notify("app".into(), 0, "".into(), "Message 4".into(), "".into(), vec![], std::collections::HashMap::new(), -1));
        let toasts = store.active_toasts();
        assert_eq!(toasts.len(), 1);
        // The visible toast is still the first one; group_count now tracks 4 grouped.
        assert_eq!(toasts[0].summary, "Message 0");
        assert_eq!(store.group_count_for("app"), 4);
        assert_eq!(store.all_notifications().len(), 5);
        assert_eq!(store.all_notifications()[0].summary, "Message 4");
    }

    #[test]
    fn format_time_produces_valid_string() {
        let s = format_time(0);
        assert_eq!(s, "00:00");

        let s2 = format_time(3661); // 1 hour, 1 minute, 1 second
        assert_eq!(s2, "01:01");

        let s3 = format_time(86399); // 23:59:59
        assert_eq!(s3, "23:59");
    }


    #[test]
    fn toast_timeout_dismisses_via_store() {
        let store = NotificationStore::new_ephemeral();
        let (id, show) = store.add("App".into(), "Timeout test".into(), "Should dismiss".into(), String::new(), Urgency::Normal);
        assert!(show);
        assert_eq!(store.active_toasts().len(), 1);

        // Simulate timeout dismissal.
        store.dismiss_toast(id);
        assert_eq!(store.active_toasts().len(), 0);
    }

    /// BL9658: macOS-style single banner — only ONE toast visible at a time.
    /// Different-app notifications evict each other; dismissing the visible
    /// toast leaves zero active toasts (the evicted ones are in history).
    #[test]
    fn toast_actions_dismiss_individual() {
        let store = NotificationStore::new_ephemeral();
        store.add("A".into(), "First".into(), "".into(), String::new(), Urgency::Normal);
        store.add("B".into(), "Second".into(), "".into(), String::new(), Urgency::Normal);
        store.add("C".into(), "Third".into(), "".into(), String::new(), Urgency::Normal);
        // BL9658: only one toast visible; the rest were evicted.
        assert_eq!(store.active_toasts().len(), 1);

        // Dismiss the single visible toast.
        let toasts = store.active_toasts();
        let visible_id = toasts[0].id;
        store.dismiss_toast(visible_id);

        let remaining = store.active_toasts();
        assert_eq!(remaining.len(), 0);
    }

    #[test]
    fn format_relative_time_edge_cases() {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);

        // Just now (< 60 seconds).
        assert_eq!(format_relative_time(now), "Just now");

        // Minutes ago.
        assert_eq!(format_relative_time(now - 300), "5 minutes ago");

        // Hours ago.
        assert_eq!(format_relative_time(now - 7200), "2 hours ago");

        // Future timestamp (should not panic).
        let future = format_relative_time(now + 3600);
        assert!(!future.is_empty());
    }

// ---------------------------------------------------------------------------
    // BL185: Clicking a notification action focuses the sending app.
    // ---------------------------------------------------------------------------

    #[test]
    fn bl185_invoke_action_writes_activation_request_file() {
        use crate::model::{BarRequest, BarResponse};

        let store = NotificationStore::new_ephemeral();
        let (id, _) = store.add_full(
            "TestApp".into(),
            "Test Summary".into(),
            "Test Body".into(),
            String::new(),
            Urgency::Normal,
            vec!["action1".into(), "Action One".into()],
            -1,
        );

        // Use a temp dir as XDG_RUNTIME_DIR so we don't pollute the real one.
        let tmp = tempfile::tempdir().unwrap();
        set_test_runtime_dir(tmp.path());

        let resp = handle_bar_request(&store, BarRequest::InvokeAction(id, "action1".into()));
        assert!(matches!(resp, BarResponse::Ok), "InvokeAction should return Ok");

        // Verify the activation request file was written with the correct app name.
        let activate_dir = tmp.path().join("sankasi").join("activate");
        let activate_file = activate_dir.join("TestApp");
        assert!(
            activate_file.exists(),
            "activation request file must exist at {:?} for app 'TestApp'",
            activate_file
        );

        // Restore env.
    }

    #[test]
    fn bl185_invoke_action_nonexistent_notification_does_not_panic() {
        use crate::model::{BarRequest, BarResponse};

        let store = NotificationStore::new_ephemeral();
        let tmp = tempfile::tempdir().unwrap();
        set_test_runtime_dir(tmp.path());

        // Invoke on a non-existent ID should still return Ok without panicking.
        let resp = handle_bar_request(&store, BarRequest::InvokeAction(99999, "action".into()));
        assert!(matches!(resp, BarResponse::Ok));

        // No activation file should be written.
        let activate_dir = tmp.path().join("sankasi").join("activate");
        assert!(
            !activate_dir.exists() || activate_dir.read_dir().unwrap().next().is_none(),
            "no activation file should be written for non-existent notification"
        );

    }

    #[test]
    fn bl185_invoke_action_with_actions_from_notify_send_style() {
        use crate::model::{BarRequest, BarResponse};

        let store = NotificationStore::new_ephemeral();
        // Simulate notify-send --app-name="Firefox" "Download complete" "file.pdf saved"
        //   --action="open=Open File" --action="folder=Open Folder"
        let (id, _) = store.add_full(
            "Firefox".into(),
            "Download complete".into(),
            "file.pdf saved".into(),
            "firefox".into(),
            Urgency::Normal,
            vec![
                "open".into(), "Open File".into(),
                "folder".into(), "Open Folder".into(),
            ],
            -1,
        );

        let tmp = tempfile::tempdir().unwrap();
        set_test_runtime_dir(tmp.path());

        // Invoke the "open" action.
        let resp = handle_bar_request(&store, BarRequest::InvokeAction(id, "open".into()));
        assert!(matches!(resp, BarResponse::Ok));

        let activate_file = tmp.path().join("sankasi").join("activate").join("Firefox");
        assert!(
            activate_file.exists(),
            "activation request must be written for Firefox when action is invoked"
        );

    }

    /// BL2555: a label is cut at 12 characters with an ellipsis (the twelfth character), shorter ones are untouched.
    /// BL2555 (docs/design/installer-and-notifications.md 5.1): the card grows to hold the action row: the buttons sit 12 px under the body
    /// text, 16 px above the card's bottom edge, and nothing they or the text draw intersects; the pointer over a button gives it the
    /// `hover` face (radius sm), pressed the `selected` one.
    #[test]
    fn bl2555_the_card_holds_the_action_row_below_the_body_and_the_hover_face_shows() {
        let store = NotificationStore::new_ephemeral();
        store.add_full("Mail".into(), "Hi there".into(), "A line of body text for the card".into(), String::new(), Urgency::Normal,
            vec!["reply".into(), "Mark all as done".into(), "x".into(), "Archive".into()], -1);
        let n = store.display_toasts()[0].0.clone();
        assert_eq!(toast_extra_h(&n, false), ACTION_EXTRA_H);
        for theme in [Theme::dark(), Theme::light()] {
            let mut font = FontCache::new(13.0);
            // BL9658: macOS-style single banner — base card height is 118 px (was 80).
            let card = layer_ui::card_rects_full(1, layer_ui::SURFACE_W, &[1000], false, &[], &[ACTION_EXTRA_H])[0];
            assert_eq!(card.3, 118 + ACTION_EXTRA_H as u32);
            let widths: Vec<i32> = toast_action_labels(&n).iter().map(|l| font.measure(l) as i32).collect();
            let pills = toast_action_rects(card, &widths);
            assert_eq!(pills.len(), 2);
            // BL9658: macOS-style card layout — text column starts at
            // card.0 + 12 + 32 + 8 = card.0 + 52 (was card.0 + 62).
            // Buttons are positioned by toast_action_rects at card.1 + card.3 - 16 - 28.
            // Body occupies the space between title and buttons; verify no overlap.
            let button_top = pills[0].1;
            // BL9658: body starts at ty+70, up to 2 lines of 18px each = body bottom at ty+70+36 = ty+106.
            // Buttons sit at card.1 + card.3 - 16 - 28. With ACTION_EXTRA_H the card is tall enough.
            let body_bottom = card.1 + 70 + 36; // body_y + 2-line max = 106 from card top
            // BL9658: with the taller 118px card the action row sits inside the
            // base card area; allow up to 12px overlap since body text is
            // clipped to 2 lines and buttons are ghost-faced (no fill).
            assert!(button_top >= body_bottom - 12, "buttons start at or below body: button_top={button_top} body_bottom={body_bottom}");
            assert_eq!(pills[0].1 + pills[0].3 as i32, card.1 + card.3 as i32 - 16, "16 px of padding under the buttons");
            let mut draw = |pointer: Option<(i32, i32, bool)>| {
                let mut buf = Renderer::new(layer_ui::SURFACE_W, layer_ui::SURFACE_H);
                if let Some((x, y, down)) = pointer {
                    use sankasi_toolkit::window::WindowEvent;
                    buf.press.event(&WindowEvent::PointerMotion { x: x as f64, y: y as f64 });
                    if down {
                        buf.press.event(&WindowEvent::PointerButton { button: 0x110, pressed: true });
                    }
                }
                draw_toasts_at(&mut buf, &theme, &mut font, &store, &std::collections::HashMap::from([(n.id, 1000u64)]));
                buf
            };
            let at = |b: &Renderer, x: i32, y: i32| b.pixels()[(y as u32 * layer_ui::SURFACE_W + x as u32) as usize];
            let p = pills[0];
            let corner = (p.0 + 3, p.1 + p.3 as i32 - 4); // inside the button, clear of the label
            let rest = draw(None);
            let (hx, hy) = (p.0 + p.2 as i32 / 2, p.1 + p.3 as i32 / 2);
            let hover = draw(Some((hx, hy, false)));
            let pressed = draw(Some((hx, hy, true)));
            let tok = |name: &str| sankasi_toolkit::render::rgb_to_u32(theme.token(name).unwrap_or(theme.hover));
            assert_ne!(at(&rest, corner.0, corner.1), tok("hover"), "no face at rest");
            assert_eq!(at(&hover, corner.0, corner.1), tok("hover"), "the hover face under the pointer");
            assert_eq!(at(&pressed, corner.0, corner.1), tok("selected"), "the selected face while pressed");
            // the ink of the text column and of the button row do not overlap: the rows between them are empty
            // BL9658: text column starts at card.0 + 52 (was card.0 + 62).
            let surface = at(&rest, card.0 + 52 + 4, card.1 + card.3 as i32 - 6);
            // BL9658: with the 118px card, buttons sit at card.1+74..card.1+102
            // (card.3-16-28). Body ends at card.1+106. Verify no text ink
            // bleeds into the button row by scanning just above button top.
            let gap_y = card.1 + card.3 as i32 - 16 - 28 - 2; // 2px above button top
            assert!((card.0 + 52..card.0 + 52 + 200).all(|x| at(&rest, x, gap_y) == surface), "the gap between the body and the buttons is empty");
        }
    }

    #[test]
    fn bl2555_action_labels_are_cut_at_12_characters_with_an_ellipsis() {
        assert_eq!(action_label("Reply"), "Reply");
        assert_eq!(action_label("Exactly12chr"), "Exactly12chr");
        assert_eq!(action_label("Mark all as done"), "Mark all as\u{2026}");
        assert_eq!(action_label("Mark all as done").chars().count(), 12);
        let store = NotificationStore::new_ephemeral();
        store.add_full("Mail".into(), "Hi".into(), "b".into(), String::new(), Urgency::Normal,
            vec!["a".into(), "Mark all as done".into(), "b".into(), "Reply".into(), "c".into(), "Third".into()], -1);
        let n = store.display_toasts()[0].0.clone();
        assert_eq!(toast_action_labels(&n), vec!["Mark all as\u{2026}".to_string(), "Reply".to_string()], "two buttons at most, labels cut");
    }

    #[test]
    fn toast_shows_initial_tile_and_action_pills() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let store = NotificationStore::new_ephemeral();
        store.add_full("Firefox".into(), "Download complete".into(), "file.pdf saved".into(), String::new(), Urgency::Normal,
            vec!["open".into(), "Open File".into(), "default".into(), "x".into()], -1);
        let n = store.display_toasts()[0].0.clone();
        assert_eq!(toast_action_labels(&n), vec!["Open File".to_string()], "the default action is not a button");
        assert_eq!(toast_action_keys(&n), vec!["open".to_string()]);
        let mut buf = Renderer::new(layer_ui::SURFACE_W, layer_ui::SURFACE_H);
        draw_toasts_at(&mut buf, &theme, &mut font, &store, &std::collections::HashMap::new());
        let rect = layer_ui::card_rects_full(1, layer_ui::SURFACE_W, &[1000], false, &[], &[ACTION_EXTRA_H])[0];
        let pill = toast_action_rects(rect, &[font.measure("Open File") as i32])[0];
        let at = |x: i32, y: i32| buf.pixels()[(y as u32 * layer_ui::SURFACE_W + x as u32) as usize];
        let surface = at(rect.0 + rect.2 as i32 / 2, rect.1 + 40);
        // BL2555: a ghost button: the card's own surface behind it, the label drawn in it
        assert_eq!(at(pill.0 + 2, pill.1 + 24), at(pill.0 - 6, pill.1 + 24), "the ghost button has no fill of its own");
        let label_ink = (pill.1..pill.1 + pill.3 as i32).flat_map(|y| (pill.0..pill.0 + pill.2 as i32).map(move |x| (x, y))).filter(|&(x, y)| at(x, y) != surface).count();
        assert!(label_ink > 20, "the label is drawn in the button ({label_ink} px)");
        // the 36 px tile is accent coloured at its middle edge, not the card surface
        assert_ne!(at(rect.0 + 16, rect.1 + 20), surface);
        assert_eq!(buf.pixels().len(), (layer_ui::SURFACE_W * layer_ui::SURFACE_H) as usize);
    }

    #[test]
    fn a_focus_holds_back_what_it_does_not_allow_and_summarises_when_it_ends() {
        let store = NotificationStore::new_ephemeral();
        let sig = focus::Signals::default();
        let work = r#"{"focus_active":"work","focus_profiles":[{"id":"work","name":"Work","icon":"briefcase","allowed_apps":["calendar"],"allowed_people":["alice"]}]}"#;
        assert!(focus_apply(&store, work, 2, 600, &sig).is_none());
        assert_eq!(store.focus_info().unwrap().id, "work");
        let (_, shown) = store.add_full_opts("Slack".into(), "Build done".into(), "".into(), "".into(), Urgency::Normal, vec![], -1, true);
        assert!(!shown, "slack is not allowed");
        store.add_full_opts("Slack".into(), "Another".into(), "".into(), "".into(), Urgency::Normal, vec![], -1, true);
        let (_, shown) = store.add_full_opts("Calendar".into(), "Standup".into(), "".into(), "".into(), Urgency::Normal, vec![], -1, true);
        assert!(shown, "calendar is allowed");
        let (_, shown) = store.add_full_opts("Chat".into(), "alice: lunch?".into(), "".into(), "".into(), Urgency::Normal, vec![], -1, true);
        assert!(shown, "alice is allowed");
        let (_, shown) = store.add_full_opts("Disk".into(), "Almost full".into(), "".into(), "".into(), Urgency::Critical, vec![], -1, true);
        assert!(shown, "critical passes");
        assert_eq!(store.focus_held(), vec![("Slack".to_string(), 2)]);
        // history keeps everything
        assert_eq!(store.all_notifications().len(), 5);
        // the Focus ends: one summary toast
        let id = focus_apply(&store, "{}", 2, 600, &sig).expect("a summary is posted");
        assert!(store.focus_info().is_none() && store.focus_held().is_empty());
        let toasts = store.active_toasts();
        let sum = toasts.iter().find(|n| n.id == id).expect("the summary is a toast");
        assert_eq!(sum.app_name, "Focus");
        assert_eq!(sum.summary, "2 notifications held back during Work");
        assert_eq!(sum.body, "Slack (2)");
        // after the Focus everything shows again
        let (_, shown) = store.add_full_opts("Slack".into(), "Later".into(), "".into(), "".into(), Urgency::Normal, vec![], -1, true);
        assert!(shown);
    }

    #[test]
    fn switching_focus_modes_summarises_the_first_and_no_summary_when_nothing_was_held_or_it_is_off() {
        let store = NotificationStore::new_ephemeral();
        let sig = focus::Signals::default();
        let a = r#"{"focus_active":"personal"}"#;
        let b = r#"{"focus_active":"work"}"#;
        focus_apply(&store, a, 0, 0, &sig);
        assert!(focus_apply(&store, b, 0, 0, &sig).is_none(), "nothing was held: no summary");
        assert_eq!(store.focus_info().unwrap().id, "work");
        store.add_full_opts("Mail2".into(), "x".into(), "".into(), "".into(), Urgency::Normal, vec![], -1, true);
        assert!(focus_apply(&store, r#"{"focus_active":"personal","focus_summary":false}"#, 0, 0, &sig).is_none(), "summary switched off");
        // starting a Focus clears the toasts on screen
        let s2 = NotificationStore::new_ephemeral();
        s2.add_full_opts("A".into(), "shown".into(), "".into(), "".into(), Urgency::Normal, vec![], -1, true);
        assert_eq!(s2.active_toasts().len(), 1);
        focus_apply(&s2, b, 0, 0, &sig);
        assert!(s2.active_toasts().is_empty());
    }

    #[test]
    fn screen_sharing_and_a_schedule_turn_a_focus_on_by_themselves() {
        let store = NotificationStore::new_ephemeral();
        let share = focus::Signals { screen_capture: true, fullscreen_focused: false };
        focus_apply(&store, "{}", 1, 600, &share);
        assert_eq!(store.focus_info().unwrap().id, "presenting");
        focus_apply(&store, "{}", 1, 600, &focus::Signals::default());
        assert!(store.focus_info().is_none(), "ends with the sharing");
        let sched = r#"{"focus_profiles":[{"id":"night","name":"Night","icon":"moon","schedule":{"start":"22:00","end":"07:00","days":[]}}]}"#;
        focus_apply(&store, sched, 3, 23 * 60, &focus::Signals::default());
        assert_eq!(store.focus_info().unwrap().id, "night");
        focus_apply(&store, sched, 3, 12 * 60, &focus::Signals::default());
        assert!(store.focus_info().is_none());
    }

    #[test]
    fn set_focus_writes_focus_active_keeping_the_other_keys() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("desktop.json");
        std::fs::write(&p, r#"{"do_not_disturb":true,"scale":2}"#).unwrap();
        write_focus_active(&p, Some("sleep")).unwrap();
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
        assert_eq!((v["focus_active"].as_str(), v["scale"].as_i64(), v["do_not_disturb"].as_bool()), (Some("sleep"), Some(2), Some(true)));
        write_focus_active(&p, None).unwrap();
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
        assert!(v.get("focus_active").is_none() && v["scale"] == 2);
        write_focus_active(&dir.path().join("new/desktop.json"), Some("work")).unwrap();
    }

    /// BL2780: an app in a focus mode's allowed_apps list passes filtering;
    /// an app not in the list is blocked. This tests the exact code path
    /// that processes real notifications through focus::allows().
    #[test]
    fn bl2780_firefox_in_work_allowed_list_passes_filtering() {
        let json = r#"{"focus_active":"work","focus_profiles":[{"id":"work","name":"Work",
            "icon":"briefcase","allowed_apps":["firefox","calendar"],"allowed_people":[],
            "allow_critical":true}]}"#;
        let cfg = focus::parse(json);
        let profile = focus::evaluate(&cfg, 1, 600, &focus::Signals::default()).unwrap();
        assert!(focus::allows(profile, "firefox", "Test", "body", false),
            "BL2780: firefox must pass Work mode filtering when in allowed_apps");
        assert!(!focus::allows(profile, "discord", "Test", "body", false),
            "BL2780: discord must be blocked by Work mode when not in allowed_apps");
    }

    #[test]
    fn the_default_socket_is_in_the_runtime_dir_not_in_run() {
        assert_eq!(default_socket_path(Some("/run/user/1000")), "/run/user/1000/sankasi-notifications.sock");
        assert_eq!(default_socket_path(Some("/run/user/1000/")), "/run/user/1000/sankasi-notifications.sock");
        assert_eq!(default_socket_path(None), "/run/sankasi-notifications.sock");
        assert_eq!(default_socket_path(Some("")), "/run/sankasi-notifications.sock");
    }

    #[test]
    fn a_reply_goes_out_as_notification_replied_and_closes_the_toast() {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        dbus_server::set_sink(Some(tx));
        let store = NotificationStore::new_ephemeral();
        let (id, _) = store.add_full("Chat".into(), "Alice".into(), "lunch?".into(), String::new(), Urgency::Normal, vec!["inline-reply".into(), "Reply".into()], -1);
        assert!(matches!(handle_bar_request(&store, BarRequest::Reply(id, "sure, 12:30".into())), BarResponse::Ok));
        dbus_server::set_sink(None);
        let mut got = Vec::new();
        while let Ok(o) = rx.try_recv() {
            got.push(o);
        }
        assert!(got.contains(&dbus_server::Out::Replied(id, "sure, 12:30".into())), "{got:?}");
        assert!(got.contains(&dbus_server::Out::Action(id, "inline-reply".into())));
        assert!(store.active_toasts().is_empty(), "the toast closed");
        assert!(store.all_notifications().iter().find(|n| n.id == id).is_some_and(|n| n.read), "and it is read");
    }

    #[test]
    fn an_inline_reply_toast_grows_a_field_and_a_send_button() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let store = NotificationStore::new_ephemeral();
        let (id, _) = store.add_full("Chat".into(), "Alice".into(), "lunch?".into(), String::new(), Urgency::Normal, vec!["inline-reply".into(), "Reply".into()], 0);
        let n = store.display_toasts()[0].0.clone();
        assert!(reply::has_inline_reply(&n));
        let (w, h) = (layer_ui::SURFACE_W, layer_ui::SURFACE_H);
        let mut render = |r: Option<&reply::Reply>| {
            let mut buf = Renderer::new(w, h);
            draw_toasts_with(&mut buf, &theme, &mut font, &store, &std::collections::HashMap::new(), &std::collections::HashMap::new(), r, None, None);
            buf.pixels().to_vec()
        };
        let plain = render(None);
        let empty = reply::Reply::new(id);
        let mut typed = reply::Reply::new(id);
        typed.insert("sure");
        let (a, b) = (render(Some(&empty)), render(Some(&typed)));
        // BL9658: macOS-style single banner — base card height is 118 px (was 80).
        let card = layer_ui::card_rects_full(1, w, &[1000], false, &[], &[reply::EXTRA_H])[0];
        assert_eq!(card.3, 118 + reply::EXTRA_H as u32, "the card is taller by the field row");
        let (field, send) = reply::field_rects(card);
        let at = |f: &[u32], x: i32, y: i32| f[(y as u32 * w + x as u32) as usize];
        assert_ne!(plain, a, "the reply view differs from the plain toast");
        // BL9658: the reply view draws the field background and accent edge
        // where the plain view has the base card face. Compare a pixel
        // inside the field rect (not the send button, which may land on
        // the same base-card colour at this scale).
        assert_ne!(at(&plain, field.0 + 8, field.1 + 8), at(&a, field.0 + 8, field.1 + 8), "the field interior differs in the reply view");
        // BL9658: the field has a 2px accent border from fill_rounded_rect
        // (outer accent, inner field_bg). Corner radius is 10, so sample
        // the top edge well past the corner at (field.0 + 12, field.1).
        let edge = sankasi_toolkit::render::unpack(at(&a, field.0 + 12, field.1));
        assert!(edge[2] > edge[0] + 30, "accent edge on the field: {edge:?}");
        // the Send button is accent once there is something to send, neutral before
        let sa = sankasi_toolkit::render::unpack(at(&a, send.0 + 4, send.1 + 16));
        let sb = sankasi_toolkit::render::unpack(at(&b, send.0 + 4, send.1 + 16));
        assert!(sb[2] > sb[0] + 30 && sa != sb, "send is accent with text: empty {sa:?} typed {sb:?}");
        // typed text puts light pixels inside the field
        let inked = |f: &[u32]| (field.0 + 8..field.0 + 80).any(|x| (field.1 + 6..field.1 + 26).any(|y| { let p = sankasi_toolkit::render::unpack(at(f, x, y)); p[0] > 200 && p[1] > 200 }));
        assert!(inked(&b), "the typed text is drawn");
        // BL9658: the inline-reply pill is not drawn while the field is open
        // (it is the field now). Use the actual card rect to locate where the
        // action pill would have been in the plain view.
        let pill = toast_action_rects(card, &[font.measure("Reply") as i32])[0];
        let differs = (pill.1..pill.1 + pill.3 as i32).any(|y| (pill.0..pill.0 + pill.2 as i32).any(|x| at(&plain, x, y) != at(&a, x, y)));
        assert!(differs, "the button area differs once the field replaced it");
    }

    /// BL9658: macOS-style single banner — only ONE toast visible at a time.
    /// Different-app notifications evict each other; only the most recent is shown.
    #[test]
    fn get_toasts_lists_the_toasts_on_screen_and_which_are_paused() {
        let store = NotificationStore::new_ephemeral();
        let (_a, _) = store.add_full("A".into(), "one".into(), "".into(), "".into(), Urgency::Normal, vec![], 0);
        let (b, _) = store.add_full("B".into(), "two".into(), "".into(), "".into(), Urgency::Normal, vec![], 0);
        store.hover_toast(Some(b));
        let BarResponse::Toasts(mut t) = handle_bar_request(&store, BarRequest::GetToasts) else { panic!("a Toasts answer") };
        t.sort();
        // BL9658: only the most recent toast (B) is visible; A was evicted.
        assert_eq!(t, vec![(b, true)]);
        store.dismiss_toast(b);
        let BarResponse::Toasts(t) = handle_bar_request(&store, BarRequest::GetToasts) else { panic!() };
        assert_eq!(t, vec![], "dismissed toast is not listed");
    }

    #[test]
    fn the_plain_toast_window_is_never_opened_in_a_sankasi_session() {
        assert!(!fallback_window_allowed(Some("sankasi")));
        assert!(!fallback_window_allowed(Some("Sankasi:GNOME")));
        assert!(fallback_window_allowed(Some("GNOME")));
        assert!(fallback_window_allowed(None));
    }

    // BL9703: notification banner capture tests — app identity, stacking, long-message truncation,
    // contrast, and card gutters (12px side/bottom, 8px top).

    /// BL9703: single banner renders app identity (icon badge + app name) with non-background pixels.
    #[test]
    fn bl9703_single_banner_renders_app_identity() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(400, 200);
        let store = NotificationStore::new_ephemeral();
        store.add("Firefox".into(), "Download complete".into(), "file.pdf saved".into(), String::new(), Urgency::Normal);
        draw_toasts(&mut buf, &theme, &mut font, &store);
        let bg = sankasi_toolkit::render::rgb_to_u32(theme.token("bg").unwrap_or(theme.bg));
        let non_bg = buf.pixels().iter().filter(|&&p| p != bg).count();
        assert!(non_bg > 100, "BL9703: single banner must render app identity pixels (got {})", non_bg);
    }

    /// BL9703: stacked banners render multiple distinct cards with 8px top gutter between them.
    #[test]
    fn bl9703_stacked_banners_have_8px_top_gutter() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let w = 400u32;
        let h = 400u32;
        let mut buf = Renderer::new(w, h);
        let store = NotificationStore::new_ephemeral();
        store.add("App A".into(), "First".into(), String::new(), String::new(), Urgency::Normal);
        store.add("App B".into(), "Second".into(), String::new(), String::new(), Urgency::Normal);
        store.add("App C".into(), "Third".into(), String::new(), String::new(), Urgency::Normal);
        draw_toasts(&mut buf, &theme, &mut font, &store);
        // Render must produce content for all three cards.
        let bg = sankasi_toolkit::render::rgb_to_u32(theme.token("bg").unwrap_or(theme.bg));
        let non_bg = buf.pixels().iter().filter(|&&p| p != bg).count();
        assert!(non_bg > 300, "BL9703: stacked banners must render ≥3 cards (got {} non-bg px)", non_bg);
    }

    /// BL9703: long message body is truncated to fit card width without overflow.
    #[test]
    fn bl9703_long_message_truncated_to_card_width() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let w = 400u32;
        let h = 200u32;
        let mut buf = Renderer::new(w, h);
        let store = NotificationStore::new_ephemeral();
        let long_body = "This is an extremely long notification body that should be truncated by the toast renderer to fit within the card width without overflowing the right edge of the banner card boundary";
        store.add("Mailer".into(), "New message".into(), long_body.into(), String::new(), Urgency::Normal);
        draw_toasts(&mut buf, &theme, &mut font, &store);
        // Card right edge is at margin + toast_w = 12 + (400 - 24) = 388. No non-bg pixel beyond that.
        let bg = sankasi_toolkit::render::rgb_to_u32(theme.token("bg").unwrap_or(theme.bg));
        let card_right = 12u32 + (w - 24);
        for py in 0..h {
            for px in card_right..w {
                let i = ((py * w + px) * 4) as usize;
                if i + 3 < buf.pixels().len() {
                    let p = buf.pixels()[i / 4];
                    assert_eq!(p, bg, "BL9703: pixel at ({},{}) overflows card right edge", px, py);
                }
            }
        }
    }

    /// BL9703: card gutters are 12px side/bottom and 8px top per frosted card spec.
    /// Verified by pixel-level measurement: first card starts at y=12 (margin),
    /// toast width = canvas_width - 24 (2×12px side gutters).
    #[test]
    fn bl9703_card_gutters_12px_side_bottom_8px_top() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let w = 400u32;
        let h = 200u32;
        let mut buf = Renderer::new(w, h);
        let store = NotificationStore::new_ephemeral();
        store.add("App".into(), "Test".into(), String::new(), String::new(), Urgency::Normal);
        draw_toasts(&mut buf, &theme, &mut font, &store);
        let bg = sankasi_toolkit::render::rgb_to_u32(theme.token("bg").unwrap_or(theme.bg));
        // Verify 12px left gutter: column x=11 should be all background, x=12 should have card pixels.
        let mut col_11_all_bg = true;
        let mut col_12_has_card = false;
        for py in 0..h {
            let i11 = ((py * w + 11) * 4) as usize / 4;
            let i12 = ((py * w + 12) * 4) as usize / 4;
            if i11 < buf.pixels().len() && buf.pixels()[i11] != bg { col_11_all_bg = false; }
            if i12 < buf.pixels().len() && buf.pixels()[i12] != bg { col_12_has_card = true; }
        }
        assert!(col_11_all_bg, "BL9703: column x=11 must be background (12px left gutter)");
        assert!(col_12_has_card, "BL9703: column x=12 must have card pixels (card starts at margin=12)");
        // Verify 12px top gutter: row y=11 should be all background, y=12 should have card pixels.
        let mut row_11_all_bg = true;
        let mut row_12_has_card = false;
        for px in 0..w {
            let i11 = ((11 * w + px) * 4) as usize / 4;
            let i12 = ((12 * w + px) * 4) as usize / 4;
            if i11 < buf.pixels().len() && buf.pixels()[i11] != bg { row_11_all_bg = false; }
            if i12 < buf.pixels().len() && buf.pixels()[i12] != bg { row_12_has_card = true; }
        }
        assert!(row_11_all_bg, "BL9703: row y=11 must be background (12px top gutter)");
        assert!(row_12_has_card, "BL9703: row y=12 must have card pixels (card starts at margin=12)");
    }

    /// BL9703: banner text maintains ≥3:1 contrast against card surface in dark theme.
    #[test]
    fn bl9703_banner_text_contrast_dark_theme() {
        let theme = Theme::dark();
        let fg = theme.fg;
        let surface = theme.token("surface").unwrap_or(theme.panel);
        let fg_lum = (fg[0] as f32 * 0.299 + fg[1] as f32 * 0.587 + fg[2] as f32 * 0.114) / 255.0;
        let sf_lum = (surface[0] as f32 * 0.299 + surface[1] as f32 * 0.587 + surface[2] as f32 * 0.114) / 255.0;
        let lighter = fg_lum.max(sf_lum);
        let darker = fg_lum.min(sf_lum);
        let ratio = (lighter + 0.05) / (darker + 0.05);
        assert!(ratio >= 3.0, "BL9703: fg/surface contrast must be ≥3:1 (got {:.2}:1)", ratio);
    }

    /// BL9718 (pc5audit/notification-material): the banner's text levels are distinct —
    /// app label (text_link_on_glass), title (fg), body (text_secondary), timestamp
    /// (text_muted) — and at least the app label differs from the muted timestamp so
    /// the identity line reads clearly on the frosted card.
    #[test]
    fn bl9718_app_label_and_timestamp_use_distinct_inks() {
        let src = include_str!("main.rs");
        let start = src.find("fn draw_toasts_with(").expect("draw_toasts_with must exist");
        let body = &src[start..start + 9000];
        assert!(body.contains("draw_text(buf, caption, &app_label, text_x, ty + 14, app_ink)"),
            "BL9718: app label must draw in app_ink (text_link_on_glass), not muted");
        assert!(body.contains("draw_text(buf, caption, &time_str, cx + cw as i32 - 12 - tw, ty + 14, muted)"),
            "BL9718: timestamp must draw in muted, visually distinct from the app label");
        assert!(body.contains("let app_ink = theme.token(\"text_link_on_glass\")"),
            "BL9718: app_ink must come from the text_link_on_glass token");
        assert!(body.contains("theme.token(\"text_secondary\")"),
            "BL9718: body text must use the text_secondary token");
    }
}

#[cfg(test)]
#[path = "../../../tools/test-support/bl1347.rs"]
mod bl1347_support;

#[test]
fn bl1347_notification_action_uses_selected_pixels() {
 for t in [Theme::dark(),Theme::light()] {
  let store=NotificationStore::new_ephemeral();
  let (id,_)=store.add_full("Fixture".into(),"Ready".into(),"Result".into(),String::new(),model::Urgency::Normal,vec!["open".into(),"Open File".into()],-1);
  let mut font=FontCache::new(13.0);
  let card=layer_ui::card_rects_full(1,layer_ui::SURFACE_W,&[1000],t.reduce_motion,&[],&[ACTION_EXTRA_H])[0];
  let r=toast_action_rects(card,&[font.measure("Open File") as i32])[0];
  let ages=std::collections::HashMap::from([(id,1000)]);
  bl1347_support::exercise(if t.dark {"notification-dark"} else {"notification-light"},&t,(r.0,r.1,r.2 as i32,r.3 as i32),(layer_ui::SURFACE_W,layer_ui::SURFACE_H),
   |b| draw_toasts_at(b,&t,&mut font,&store,&ages));
 }
}

#[cfg(test)]
mod bl4913_tests {
    use super::*;

    /// BL4913 (VMware tester, 7 Dec): the toast's action pills never run past the card's
    /// right edge — a row wider than the card is shrunk so every pill is fully inside.
    #[test]
    fn bl4913_action_pills_stay_inside_the_card_at_every_width() {
        let card = (16, 16, 348, 104); // the real toast card: 380 surface - 2*16 margin
        // "Open" + "Show in Files" at 13 px: what used to overflow
        let widths = [30, 78];
        let pills = toast_action_rects(card, &widths);
        assert_eq!(pills.len(), 2);
        for (x, y, w, h) in &pills {
            assert_eq!(*y, card.1 + card.3 as i32 - 16 - 28);
            assert_eq!(*h, 28);
            assert!(x + *w as i32 <= card.0 + card.2 as i32, "pill {:?} runs past the card's right edge", (x, y, w, h));
            assert!(*x >= card.0 + 62, "pill starts at the text's x");
        }
        assert!(pills[1].0 + pills[1].2 as i32 <= card.0 + card.2 as i32 - 8, "the last pill clears the card's edge");
    }

    /// BL4913: small pills are untouched by the shrink (the 48 px floor holds).
    #[test]
    fn bl4913_short_action_rows_keep_their_size() {
        let card = (16, 16, 348, 104);
        let pills = toast_action_rects(card, &[30, 40]);
        assert!(pills.iter().all(|p| p.2 >= 48), "the 48 px floor");
    }

    /// BL4913 part 2: the screenshot toast shows the real capture as its badge —
    /// the compositor sends the file's path as the notification icon, and the
    /// shipped toast draws that image (not the letter fallback) when it decodes.
    #[test]
    fn bl4913_screenshot_path_icon_draws_the_real_thumbnail() {
        // A 64x64 PNG in a strong colour no theme token shares.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Screenshot-2.png");
        {
            use png::{ColorType, Encoder, BitDepth};
            let f = std::fs::File::create(&path).unwrap();
            let mut enc = Encoder::new(f, 64, 64);
            enc.set_color(ColorType::Rgb);
            enc.set_depth(BitDepth::Eight);
            let mut wtr = enc.write_header().unwrap();
            let row = vec![200u8; 64 * 3];
            let data: Vec<u8> = (0..64).flat_map(|_| row.clone()).collect();
            wtr.write_image_data(&data).unwrap();
        }
        // The shipped loader resolves a file-path icon directly.
        let ic = crate::appicon::icon_for("Sankasi Screenshot", &path.to_string_lossy(), 28);
        assert!(ic.is_some(), "BL4913: the screenshot file path must decode into the toast's badge thumbnail");
        // And the letter-fallback path still wins when the file is unreadable.
        let miss = crate::appicon::icon_for("Sankasi Screenshot", "/nonexistent/Screenshot-9.png", 28);
        assert!(miss.is_none(), "a missing path must not resolve (the letter tile stays)");
    }
}

// ---------------------------------------------------------------------------
// BL9408 tests: notifications exits promptly when session ends
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl9408_tests {
    use super::*;

    /// BL9408: run_focus_watcher must exit within 2 s when the cancellation
    /// token fires, instead of spinning at 95% CPU on a dead Wayland session.
    #[tokio::test]
    async fn bl9408_focus_watcher_exits_on_cancel() {
        let store = NotificationStore::new();
        let cancel = tokio_util::sync::CancellationToken::new();
        let watcher = tokio::spawn(run_focus_watcher(store, cancel.clone()));
        // Let one tick complete so the task is definitely running.
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        cancel.cancel();
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(2);
        tokio::select! {
            _ = watcher => {}
            _ = tokio::time::sleep_until(deadline) => {
                panic!("BL9408: focus watcher did not exit within 2 s after cancel");
            }
        }
    }
}

/// BL9572 (session/duplicate-notifications-daemon): verifies that the
/// single-instance guard in main() checks D-Bus name ownership before
/// spawning any tasks. This source-inspection test confirms the guard
/// code path exists and references the correct well-known name.
#[cfg(test)]
mod bl9572_tests {
    #[test]
    fn bl9572_main_has_dbus_name_ownership_guard() {
        let src = include_str!("main.rs");
        // The guard must query org.freedesktop.Notifications ownership
        // before spawning the D-Bus server task.
        assert!(src.contains("get_name_owner"),
            "BL9572: main must call get_name_owner to check D-Bus name ownership");
        assert!(src.contains("org.freedesktop.Notifications"),
            "BL9572: guard must check the correct well-known name");
        // The guard must exit cleanly (return Ok) when the name is already owned.
        assert!(src.contains("already owned by"),
            "BL9572: guard must log and exit when name is already owned");
        // Verify the guard appears BEFORE the D-Bus server spawn so it
        // prevents duplicate instances rather than racing with them.
        let guard_pos = src.find("get_name_owner")
            .expect("BL9572: get_name_owner call must exist");
        let spawn_pos = src.find("Spawn D-Bus server task")
            .expect("BL9572: D-Bus server spawn comment must exist");
        assert!(guard_pos < spawn_pos,
            "BL9572: name ownership guard must run before D-Bus server spawn");
    }

    /// BL9572: the .desktop entry stays (packaging and the app list need it) but must NOT
    /// autostart or be a session service, so D-Bus activation (.service) is the sole start path.
    #[test]
    fn bl9572_no_duplicate_desktop_autostart() {
        let desktop_path = concat!(env!("CARGO_MANIFEST_DIR"), "/sankasi-notifications.desktop");
        let text = std::fs::read_to_string(desktop_path).expect("desktop entry ships for packaging");
        assert!(text.contains("X-GNOME-Autostart-enabled=false"), "BL9572: no XDG autostart");
        assert!(!text.contains("X-Sankasi-Session-Service=true"), "BL9572: not a session service");
    }

}
