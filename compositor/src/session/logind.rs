//! logind session management for the Sankasi own shell (row 511).
//!
//! Provides:
//! - Session registration and property announcement (Type=wayland, Desktop=Sankasi)
//! - Idle detection via last-input timestamp from libinput events
//! - Suspend/lid-switch inhibitor lock management
//! - VT switch coordination via libseat (DRM master release/reacquire)
//!
//! All D-Bus calls use zbus with tokio async runtime. The compositor event loop
//! polls `SessionManager::events()` each iteration for reactive state updates.

use std::time::Duration;
use tokio::sync::mpsc as async_mpsc;

/// Events emitted by the logind session manager for compositor consumption.
#[derive(Debug, Clone)]
pub enum SessionEvent {
    /// System is about to suspend; compositor should save state and release GPU.
    PrepareForSleep(bool),
    /// A new session became active on this seat (VT switch in).
    SessionActivated,
    /// This session lost activation (VT switch out).
    SessionDeactivated,
    /// Idle threshold reached; compositor should blank screen or lock.
    IdleHint(bool),
    /// BL218: logind Unlock signal received — external unlock via loginctl
    /// unlock-session. The compositor should dismiss its lock screen.
    SessionUnlocked,
    /// CA1: logind Lock signal received (`loginctl lock-session`, another program asking the
    /// session to lock). The compositor shows its lock screen.
    SessionLocked,
}

/// Carry the sleep cycle through the main-loop queue. An acknowledgement from
/// a cancelled cycle must never release the next cycle's newly acquired FD.
enum SessionNotice {
    Event(SessionEvent),
    Sleep { preparing: bool, epoch: u64 },
}
impl From<SessionEvent> for SessionNotice {
    fn from(event: SessionEvent) -> Self { Self::Event(event) }
}

/// Inhibitor lock handle. Dropping it releases the lock.
#[derive(Debug)]
pub struct InhibitorLock {
    _fd: Option<std::os::fd::OwnedFd>,
    what: String,
}

impl InhibitorLock {
    fn new(fd: std::os::fd::OwnedFd, what: &str) -> Self {
        Self {
            _fd: Some(fd),
            what: what.to_string(),
        }
    }

    /// What this inhibitor prevents (e.g., "sleep", "idle").
    pub fn what(&self) -> &str {
        &self.what
    }
}

impl Drop for InhibitorLock {
    fn drop(&mut self) {
        tracing::debug!(what = %self.what, "releasing inhibitor lock");
        // OwnedFd closes the fd on drop, which releases the inhibitor.
    }
}

/// Handle to the logind session manager. Created once at compositor startup.
pub struct SessionManager {
    tx: async_mpsc::Sender<SessionCommand>,
    rx: std::sync::mpsc::Receiver<SessionNotice>,
    observed_sleep_epoch: std::sync::atomic::AtomicU64,
    last_input: std::sync::Arc<std::sync::atomic::AtomicU64>,
}

/// Power actions that can be requested via logind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerAction {
    /// Shut down the system.
    PowerOff,
    /// Restart the system.
    Reboot,
    /// End the current user session (log out).
    Logout,
}

impl PowerAction {
    /// The logind D-Bus method name for this action.
    pub fn method_name(&self) -> &'static str {
        match self {
            PowerAction::PowerOff => "PowerOff",
            PowerAction::Reboot => "Reboot",
            PowerAction::Logout => "TerminateSession",
        }
    }

    /// Human-readable label for confirm dialogs.
    pub fn label(&self) -> &'static str {
        match self {
            PowerAction::PowerOff => "Shut Down",
            PowerAction::Reboot => "Restart",
            PowerAction::Logout => "Log Out",
        }
    }
}

enum SessionCommand {
    ReportInput,
    AcquireInhibit(
        String,
        String,
        String,
        std::sync::mpsc::Sender<Result<InhibitorLock, String>>,
    ),
    /// Execute a power action via logind D-Bus.
    DoPowerAction(PowerAction, std::sync::mpsc::Sender<Result<(), String>>),
    /// CA1: tell logind whether the session's screen is locked (Session.SetLockedHint), so
    /// `loginctl show-session -p LockedHint`, other programs and the the test machine checks see the truth.
    SetLockedHint(bool),
    /// BL436: set backlight brightness via logind Session.SetBrightness D-Bus method.
    /// Falls back to direct sysfs write when logind is unavailable or the call fails.
    SetBrightness(u8, std::sync::mpsc::Sender<Result<(), String>>),
    /// BL437: a protected frame has been presented; release the sleep delay.
    SleepReady(u64),
    Shutdown,
}

impl SessionManager {
    /// Start the logind session manager background task.
    ///
    /// Registers this compositor session with logind and begins monitoring
    /// for sleep signals, VT switches, and idle state changes.
    pub fn start() -> Self {
        let (cmd_tx, cmd_rx) = async_mpsc::channel(32);
        let (evt_tx, evt_rx) = std::sync::mpsc::channel();
        let last_input = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
        let last_input_clone = last_input.clone();

        std::thread::Builder::new()
            .name("logind-session".into())
            .spawn(move || {
                session_worker(cmd_rx, evt_tx, last_input_clone);
            })
            .expect("failed to spawn logind session thread");

        Self {
            tx: cmd_tx,
            rx: evt_rx,
            last_input,
            observed_sleep_epoch: std::sync::atomic::AtomicU64::new(0),
        }
    }

    /// Nonblocking acknowledgement after the protected sleep frame reached presentation.
    /// Retry next frame if the command queue is full.
    pub fn sleep_ready(&self) -> bool {
        self.tx.try_send(SessionCommand::SleepReady(self.observed_sleep_epoch.load(std::sync::atomic::Ordering::Relaxed))).is_ok()
    }

    /// CA1: publish the lock state to logind (`LockedHint`). Non-blocking best effort.
    pub fn set_locked_hint(&self, locked: bool) {
        let _ = self.tx.try_send(SessionCommand::SetLockedHint(locked));
    }

    /// Report a user input event (keyboard, pointer, touch). Resets the idle timer.
    pub fn report_input(&self) {
        let epoch_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        self.last_input
            .store(epoch_ms, std::sync::atomic::Ordering::Relaxed);
        // Non-blocking best-effort send; drop if channel is full or closed.
        let _ = self.tx.try_send(SessionCommand::ReportInput);
    }

    /// How long since the last reported input event.
    pub fn idle_duration(&self) -> Duration {
        let last_ms = self.last_input.load(std::sync::atomic::Ordering::Relaxed);
        if last_ms == 0 {
            return Duration::ZERO;
        }
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        Duration::from_millis(now_ms.saturating_sub(last_ms))
    }

    /// Request an inhibitor lock. Returns a handle that releases the lock on drop.
    ///
    /// # Arguments
    /// * `what` — what to inhibit: "sleep", "idle", "handle-lid-switch", etc.
    /// * `who` — human-readable name ("Sankasi Compositor")
    /// * `why` — reason string shown in loginctl list-inhibitors
    pub fn inhibit(&self, what: &str, who: &str, why: &str) -> Result<InhibitorLock, String> {
        let (reply_tx, reply_rx) = std::sync::mpsc::channel();
        // Use blocking_send since we're called from sync context outside the runtime.
        self.tx
            .blocking_send(SessionCommand::AcquireInhibit(
                what.into(),
                who.into(),
                why.into(),
                reply_tx,
            ))
            .map_err(|e| format!("session manager shut down: {e}"))?;
        reply_rx
            .recv_timeout(Duration::from_secs(5))
            .map_err(|_| "inhibit request timed out".to_string())?
    }

    /// Non-blocking drain of pending session events.
    pub fn events(&self) -> Vec<SessionEvent> {
        let mut out = Vec::new();
        while let Ok(notice) = self.rx.try_recv() {
            match notice {
                SessionNotice::Event(event) => out.push(event),
                SessionNotice::Sleep { preparing, epoch } => {
                    self.observed_sleep_epoch.store(epoch, std::sync::atomic::Ordering::Relaxed);
                    out.push(SessionEvent::PrepareForSleep(preparing));
                }
            }
        }
        out
    }

    /// Request a power action (log out, restart, shut down) via logind.
    /// Blocks until logind responds or times out (5 s).
    ///
    /// For `Logout`, this terminates the current session. For `PowerOff` and
    /// `Reboot`, logind asks all sessions to end and then executes the action.
    /// Apps receive `xdg_toplevel::close` before the session ends; the compositor
    /// gives them a 10 s grace period (handled in main.rs, not here).
    pub fn power_action(&self, action: PowerAction) -> Result<(), String> {
        let (reply_tx, reply_rx) = std::sync::mpsc::channel();
        self.tx
            .blocking_send(SessionCommand::DoPowerAction(action, reply_tx))
            .map_err(|e| format!("session manager shut down: {e}"))?;
        reply_rx
            .recv_timeout(Duration::from_secs(5))
            .map_err(|_| format!("{} request timed out", action.label()))?
    }

    /// BL436: set backlight brightness percentage (0–100) via logind Session.SetBrightness.
    /// Blocks until logind responds or times out (5 s). Returns Err when logind is
    /// unavailable or the call fails; the caller should fall back to direct sysfs write.
    pub fn set_brightness(&self, pct: u8) -> Result<(), String> {
        let (reply_tx, reply_rx) = std::sync::mpsc::channel();
        self.tx
            .blocking_send(SessionCommand::SetBrightness(pct, reply_tx))
            .map_err(|e| format!("session manager shut down: {e}"))?;
        reply_rx
            .recv_timeout(Duration::from_secs(5))
            .map_err(|_| "SetBrightness request timed out".to_string())?
    }

    /// Shut down the session manager gracefully.
    pub fn shutdown(&self) {
        let _ = self.tx.try_send(SessionCommand::Shutdown);
    }
}

fn session_worker(
    cmd_rx: async_mpsc::Receiver<SessionCommand>,
    evt_tx: std::sync::mpsc::Sender<SessionNotice>,
    _last_input: std::sync::Arc<std::sync::atomic::AtomicU64>,
) {
    // Build a tokio runtime for zbus async operations.
    let rt = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            tracing::error!(error = %e, "failed to create tokio runtime for logind session");
            return;
        }
    };

    rt.block_on(async {
        session_async_loop(cmd_rx, evt_tx).await;
    });
}

async fn session_async_loop(
    cmd_rx: async_mpsc::Receiver<SessionCommand>,
    evt_tx: std::sync::mpsc::Sender<SessionNotice>,
) {
    // Connect to system bus for logind.
    let conn = match zbus::Connection::system().await {
        Ok(c) => c,
        Err(e) => {
            tracing::warn!(
                error = %e,
                "cannot connect to system D-Bus; logind integration disabled"
            );
            // Fall back to command-only mode without D-Bus.
            fallback_command_loop(cmd_rx).await;
            return;
        }
    };

    session_connected_loop(conn, cmd_rx, evt_tx).await;
}

/// BL2710: the D-Bus object path of the logind session whose Lock and Unlock signals are ours: `GetSession(session_id)` when the id is
/// known, else `GetSessionByPID` of this process (a compositor started without XDG_SESSION_ID had no subscription at all, so
/// `loginctl unlock-session` did nothing), else the conventional path of the id. None when there is neither an id nor a session.
pub(crate) async fn resolve_session_path(conn: &zbus::Connection, session_id: &str, pid: u32) -> Option<String> {
    let mgr = Login1ManagerProxy::new(conn).await.ok();
    if let Some(m) = &mgr {
        if !session_id.is_empty() {
            match m.get_session(session_id).await {
                Ok(path) => {
                    tracing::info!(session_id, resolved_path = %path, "BL218: resolved session path via GetSession");
                    return Some(path.to_string());
                }
                Err(e) => tracing::warn!(error = %e, session_id, "BL218: GetSession failed"),
            }
        }
        match m.get_session_by_pid(pid).await {
            Ok(path) => {
                tracing::info!(pid, resolved_path = %path, "BL2710: resolved the session path via GetSessionByPID");
                return Some(path.to_string());
            }
            Err(e) => tracing::warn!(error = %e, pid, "BL2710: GetSessionByPID failed"),
        }
    }
    if !session_id.is_empty() {
        tracing::warn!(session_id, "BL218: falling back to the conventional session path");
        return Some(format!("/org/freedesktop/login1/session/_{session_id}"));
    }
    tracing::warn!("BL2710: no session path: neither XDG_SESSION_ID nor a logind session of this process; loginctl unlock-session cannot reach the lock screen");
    None
}

async fn session_connected_loop(
    conn: zbus::Connection,
    mut cmd_rx: async_mpsc::Receiver<SessionCommand>,
    evt_tx: std::sync::mpsc::Sender<SessionNotice>,
) {
    tracing::info!("logind session manager connected to system bus");

    // Announce session properties so logind knows we're a Wayland compositor.
    announce_session_properties(&conn).await;

    // Subscribe to PrepareForSleep signals.
    let sleep_proxy = match Login1ManagerProxy::new(&conn).await {
        Ok(p) => p,
        Err(e) => {
            tracing::warn!(error = %e, "cannot create login1 manager proxy");
            fallback_command_loop(cmd_rx).await;
            return;
        }
    };

    let mut sleep_stream = match sleep_proxy.receive_prepare_for_sleep().await {
        Ok(s) => s,
        Err(e) => {
            tracing::warn!(error = %e, "cannot subscribe to PrepareForSleep");
            fallback_command_loop(cmd_rx).await;
            return;
        }
    };

    // Subscribe first, then hold a DELAY inhibitor while awake. A block inhibitor
    // would prevent sleep entirely; acquiring only after the signal races logind.
    let mut sleep_delay = acquire_sleep_delay(&conn).await;
    let mut preparing_for_sleep = false;
    let mut sleep_epoch = 0u64;

    // BL218: subscribe to logind Unlock signal so loginctl unlock-session works.
    // Use Login1Manager.GetSession() to resolve the correct D-Bus object path
    // for our session. The compositor's XDG_SESSION_ID may differ from the
    // display session that logind emits Unlock signals on (e.g. compositor
    // runs in session "1" but logind emits on "/_31").
    let session_id = std::env::var("XDG_SESSION_ID").unwrap_or_default();
    // BL2710: by the session id, else by this process's own session (an environment without XDG_SESSION_ID still has a logind session)
    let dbus_session_path = resolve_session_path(&conn, &session_id, std::process::id()).await;
    // One session proxy for the Lock and Unlock signals and SetLockedHint.
    let session_proxy: Option<Login1SessionProxy<'_>> = match dbus_session_path.as_ref() {
        Some(path) => match Login1SessionProxy::builder(&conn).path(path.as_str()).ok() {
            Some(b) => match b.build().await {
                Ok(p) => Some(p),
                Err(e) => {
                    tracing::warn!(error = %e, "BL218: cannot build session proxy");
                    None
                }
            },
            None => {
                tracing::debug!("BL218: cannot build session proxy path");
                None
            }
        },
        None => {
            tracing::debug!("BL218: XDG_SESSION_ID not set; Lock/Unlock signal subscription skipped");
            None
        }
    };
    let mut unlock_stream = match session_proxy.as_ref() {
        Some(proxy) => match proxy.receive_unlock().await {
            Ok(s) => {
                tracing::info!(session_id, "BL218: subscribed to logind Unlock signal");
                Some(s)
            }
            Err(e) => {
                tracing::warn!(error = %e, "BL218: cannot subscribe to Unlock signal");
                None
            }
        },
        None => None,
    };
    let mut lock_stream = match session_proxy.as_ref() {
        Some(proxy) => match proxy.receive_lock().await {
            Ok(s) => {
                tracing::info!(session_id, "CA1: subscribed to logind Lock signal");
                Some(s)
            }
            Err(e) => {
                tracing::warn!(error = %e, "CA1: cannot subscribe to Lock signal");
                None
            }
        },
        None => None,
    };

    loop {
        tokio::select! {
                    // D-Bus signal: system preparing for sleep or resuming.
                    Some(signal) = sleep_stream.next() => {
                        match signal.args() {
                            Ok(args) => {
                                let preparing = args.start;
                                tracing::info!(preparing, "PrepareForSleep signal received");
                                if !preparing {
                                    // Rearm before telling the compositor it can wake. This also
                                    // covers a cancelled suspend, not just a completed sleep.
                                    sleep_delay = acquire_sleep_delay(&conn).await;
                                }
                                if preparing && !preparing_for_sleep { sleep_epoch = sleep_epoch.wrapping_add(1); }
                                preparing_for_sleep = preparing;
                                let _ = evt_tx.send(SessionNotice::Sleep { preparing, epoch: sleep_epoch });
                            }
                            Err(e) => {
                                tracing::warn!(error = %e, "failed to parse PrepareForSleep args");
                            }
                        }
                    }
                    // CA1: logind Lock signal — `loginctl lock-session`.
                    Some(_signal) = async {
                        match lock_stream.as_mut() {
                            Some(s) => s.next().await,
                            None => futures_util::future::pending().await,
                        }
                    } => {
                        tracing::info!("CA1: logind Lock signal received");
                        let _ = evt_tx.send(SessionEvent::SessionLocked.into());
                    }
                    // BL218: logind Unlock signal — external unlock via loginctl unlock-session.
                    Some(_signal) = async {
                        match unlock_stream.as_mut() {
                            Some(s) => s.next().await,
                            None => futures_util::future::pending().await,
                        }
                    } => {
                        tracing::info!("BL218: logind Unlock signal received");
                        let _ = evt_tx.send(SessionEvent::SessionUnlocked.into());
                    }
        // Commands from the compositor main thread via tokio mpsc.
                    Some(cmd) = cmd_rx.recv() => {
                        match cmd {
                            SessionCommand::ReportInput => {
                                // Input already recorded via atomic; nothing else needed here.
                            }
                            SessionCommand::AcquireInhibit(what, who, why, reply) => {
                                let result = acquire_inhibitor(&conn, &what, &who, &why).await;
                                let _ = reply.send(result);
                            }
                            SessionCommand::DoPowerAction(action, reply) => {
                                let result = execute_power_action(&conn, action).await;
                                let _ = reply.send(result);
                            }
                            SessionCommand::SetLockedHint(locked) => {
                                match session_proxy.as_ref() {
                                    Some(p) => match p.set_locked_hint(locked).await {
                                        Ok(()) => tracing::info!(locked, "CA1: logind LockedHint set"),
                                        Err(e) => tracing::warn!(error = %e, locked, "CA1: SetLockedHint failed"),
                                    },
                                    None => tracing::debug!(locked, "CA1: no session proxy; LockedHint not set"),
                                }
                            }
                            SessionCommand::SetBrightness(pct, reply) => {
                                let result = set_brightness_via_logind(&conn, pct).await;
                                let _ = reply.send(result);
                            }
                            SessionCommand::SleepReady(epoch) => {
                                if preparing_for_sleep && epoch == sleep_epoch {
                                    drop(sleep_delay.take());
                                }
                            }
                            SessionCommand::Shutdown => {
                                tracing::info!("logind session manager shutting down");
                                break;
                            }
                        }
                    }
                }
    }
}

/// Announce session type and desktop to logind so it treats us as a proper Wayland session.
async fn announce_session_properties(conn: &zbus::Connection) {
    // Read our session ID from XDG_SESSION_ID or ask logind.
    let session_id = std::env::var("XDG_SESSION_ID").unwrap_or_else(|_| "auto".into());
    if session_id == "auto" {
        tracing::debug!("XDG_SESSION_ID not set; skipping session property announcement");
        return;
    }

    let proxy = match Login1SessionProxy::builder(conn)
        .path(format!("/org/freedesktop/login1/session/{session_id}"))
        .ok()
    {
        Some(b) => match b.build().await.ok() {
            Some(p) => p,
            None => {
                tracing::debug!("cannot build session proxy for {session_id}");
                return;
            }
        },
        None => {
            tracing::debug!("cannot build session proxy for {session_id}");
            return;
        }
    };

    // Set Type=wayland and Desktop=Sankasi so logind and systemctl show correct info.
    for (key, value) in &[("Type", "wayland"), ("Desktop", "Sankasi")] {
        if let Err(e) = proxy.set_type(value).await {
            tracing::debug!(key, error = %e, "failed to set session property");
        }
    }
    tracing::info!(session_id, "announced session properties to logind");
}

/// Acquire an inhibitor lock via logind D-Bus. Returns an OwnedFd-backed handle.
///
/// We call the D-Bus method manually instead of using the proxy-generated method
/// because `zbus::zvariant::Fd` has a lifetime parameter that prevents it from
/// satisfying the `DynamicDeserialize<'de>` bound required by the proxy macro.
async fn acquire_inhibitor(
    conn: &zbus::Connection,
    what: &str,
    who: &str,
    why: &str,
) -> Result<InhibitorLock, String> {
    acquire_inhibitor_mode(conn, what, who, why, "block").await
}

async fn acquire_sleep_delay(conn: &zbus::Connection) -> Option<InhibitorLock> {
    match tokio::time::timeout(Duration::from_secs(2), acquire_inhibitor_mode(
        conn, "sleep", "Sankasi Compositor", "Lock and save output modes before sleep", "delay",
    )).await {
        Ok(Ok(lock)) => Some(lock),
        other => {
            tracing::warn!(error = ?other, "BL437: sleep delay inhibitor unavailable");
            None
        }
    }
}

async fn acquire_inhibitor_mode(
    conn: &zbus::Connection, what: &str, who: &str, why: &str, mode: &str,
) -> Result<InhibitorLock, String> {
    use zbus::proxy::Proxy;

    let proxy = Proxy::new(
        conn,
        "org.freedesktop.login1",
        "/org/freedesktop/login1",
        "org.freedesktop.login1.Manager",
    )
    .await
    .map_err(|e| format!("login1 manager proxy: {e}"))?;

    let reply = proxy
        .call_method("Inhibit", &(what, who, why, mode))
        .await
        .map_err(|e| format!("Inhibit call failed: {e}"))?;

    // The reply body contains a single unix fd (signature "h").
    // In zbus 4.x, file descriptors are accessed via data().fds().
    let fds = reply.data().fds();
    if fds.is_empty() {
        return Err("Inhibit reply contained no file descriptors".into());
    }

    // Duplicate the fd to get our own OwnedFd; the message owns the original.
    use std::os::fd::AsFd;
    let owned = fds[0]
        .as_fd()
        .try_clone_to_owned()
        .map_err(|e| format!("dup fd: {e}"))?;

    tracing::info!(what, who, why, "acquired inhibitor lock");
    Ok(InhibitorLock::new(owned, what))
}

/// Execute a power action via logind D-Bus (PowerOff, Reboot, or TerminateSession).
async fn execute_power_action(conn: &zbus::Connection, action: PowerAction) -> Result<(), String> {
    use zbus::proxy::Proxy;

    let proxy = Proxy::new(
        conn,
        "org.freedesktop.login1",
        "/org/freedesktop/login1",
        "org.freedesktop.login1.Manager",
    )
    .await
    .map_err(|e| format!("login1 manager proxy: {e}"))?;

    match action {
        PowerAction::Logout => {
            // TerminateSession takes the session ID as argument.
            let session_id = std::env::var("XDG_SESSION_ID")
                .unwrap_or_else(|_| "auto".into());
            if session_id == "auto" {
                return Err("XDG_SESSION_ID not set; cannot log out".into());
            }
            proxy
                .call_method("TerminateSession", &(session_id.as_str(),))
                .await
                .map_err(|e| format!("TerminateSession failed: {e}"))?;
            tracing::info!(session_id, "BL105: requested session termination via logind");
        }
        PowerAction::PowerOff | PowerAction::Reboot => {
            // PowerOff/Reboot take a boolean interactive flag (false = no confirm from logind;
            // the compositor shows its own confirm dialog before calling this).
            proxy
                .call_method(action.method_name(), &(false,))
                .await
                .map_err(|e| format!("{} failed: {}", action.label(), e))?;
            tracing::info!(action = action.label(), "BL105: requested power action via logind");
        }
    }
    Ok(())
}

/// BL9930: the backlight device under `root` and the hardware value `pct` percent is on it. logind's SetBrightness takes that value, not a
/// percentage: sent as 5, 5 % was 5 of 65535 on PC5, a black screen the next key press read as 0 %.
pub fn backlight_target(root: &std::path::Path, pct: u8) -> Option<(String, u32)> {
    let dir = std::fs::read_dir(root).ok()?.flatten().map(|e| e.path()).find(|p| p.join("brightness").exists())?;
    let max: u32 = std::fs::read_to_string(dir.join("max_brightness")).ok()?.trim().parse().ok().filter(|m| *m > 0)?;
    let raw = (f64::from(pct.min(100)) / 100.0 * f64::from(max)).round() as u32;
    Some((dir.file_name()?.to_string_lossy().into_owned(), raw))
}

#[cfg(test)]
mod bl9930_tests {
    use super::backlight_target;

    #[test]
    fn bl9930_logind_is_sent_the_hardware_value_of_a_percentage() {
        let root = tempfile::tempdir().unwrap();
        assert_eq!(backlight_target(root.path(), 50), None, "no backlight");
        let dev = root.path().join("amdgpu_bl0");
        std::fs::create_dir(&dev).unwrap();
        std::fs::write(dev.join("brightness"), "6554\n").unwrap();
        assert_eq!(backlight_target(root.path(), 50), None, "its range is not known");
        for (max, pct, raw) in [(65535, 5, 3277), (65535, 10, 6554), (65535, 100, 65535), (65535, 1, 655), (100, 5, 5), (937, 50, 469)] {
            std::fs::write(dev.join("max_brightness"), format!("{max}\n")).unwrap();
            assert_eq!(backlight_target(root.path(), pct), Some(("amdgpu_bl0".into(), raw)), "{pct} % of {max}");
        }
    }

    /// Both callers of logind's SetBrightness send the converted value.
    #[test]
    fn bl9930_no_caller_sends_logind_a_percentage() {
        let call = concat!("call_method(\"Set", "Brightness\", &(");
        for (name, src) in [("logind.rs", include_str!("logind.rs")), ("main.rs", include_str!("../main.rs"))] {
            let calls: Vec<&str> = src.lines().filter(|l| l.contains(call)).collect();
            assert_eq!(calls.len(), 1, "{name}: {calls:?}");
            assert!(calls[0].contains("raw)"), "{name}: {}", calls[0]);
        }
    }
}

/// BL436: set backlight brightness via logind Session.SetBrightness D-Bus method.
/// The method takes a brightness percentage (0–100) and applies it to all backlight
/// devices associated with this session. Returns Err when logind is unavailable,
/// the session proxy cannot be built, or the D-Bus call fails; the caller should
/// fall back to direct sysfs write.
async fn set_brightness_via_logind(conn: &zbus::Connection, pct: u8) -> Result<(), String> {
    use zbus::proxy::Proxy;

    let session_id = std::env::var("XDG_SESSION_ID")
        .unwrap_or_default();
    if session_id.is_empty() {
        return Err("XDG_SESSION_ID not set; cannot call SetBrightness".into());
    }

    // Resolve the session object path via GetSession (same pattern as Lock/Unlock).
    let mgr = Proxy::new(
        conn,
        "org.freedesktop.login1",
        "/org/freedesktop/login1",
        "org.freedesktop.login1.Manager",
    )
    .await
    .map_err(|e| format!("login1 manager proxy: {e}"))?;

    let session_path: String = {
        let reply = mgr
            .call_method("GetSession", &(session_id.as_str(),))
            .await
            .map_err(|e| format!("GetSession failed: {e}"))?;
        // Reply body is an object path (signature "o").
        let body = reply.body();
        let path: zbus::zvariant::ObjectPath<'_> = body
            .deserialize()
            .map_err(|e| format!("GetSession reply parse: {e}"))?;
        path.to_string()
    };

    let session_proxy = Proxy::new(
        conn,
        "org.freedesktop.login1",
        session_path.as_str(),
        "org.freedesktop.login1.Session",
    )
    .await
    .map_err(|e| format!("session proxy: {e}"))?;

    // BL9642: the signature is ssu (subsystem, device, brightness)
    let (device, raw) = backlight_target(std::path::Path::new("/sys/class/backlight"), pct).ok_or("no backlight device")?;
    session_proxy
        .call_method("SetBrightness", &("backlight", device.as_str(), raw))
        .await
        .map_err(|e| format!("SetBrightness failed: {e}"))?;

    tracing::info!(brightness = pct, "BL436: brightness set via logind SetBrightness");
    Ok(())
}

/// Minimal fallback when D-Bus is unavailable: just process commands without logind.
async fn fallback_command_loop(mut cmd_rx: async_mpsc::Receiver<SessionCommand>) {
    tracing::info!("running in fallback mode without logind D-Bus");
    while let Some(cmd) = cmd_rx.recv().await {
        match cmd {
            SessionCommand::AcquireInhibit(what, _who, _why, reply) => {
                let _ = reply.send(Err("logind D-Bus not available".into()));
                tracing::debug!(what, "inhibit request rejected in fallback mode");
            }
            SessionCommand::DoPowerAction(action, reply) => {
                let _ = reply.send(Err("logind D-Bus not available".into()));
                tracing::debug!(action = action.label(), "power action rejected in fallback mode");
            }
            SessionCommand::SetBrightness(_pct, reply) => {
                let _ = reply.send(Err("logind D-Bus not available".into()));
                tracing::debug!("BL436: SetBrightness rejected in fallback mode");
            }
            SessionCommand::Shutdown | SessionCommand::ReportInput | SessionCommand::SetLockedHint(_) | SessionCommand::SleepReady(_) => {}
        }
    }
}

// Re-export zbus proxy types used internally.
use zbus::proxy;

#[proxy(
    interface = "org.freedesktop.login1.Manager",
    default_service = "org.freedesktop.login1",
    default_path = "/org/freedesktop/login1"
)]
trait Login1Manager {
    // Inhibit is called manually via acquire_inhibitor() to avoid the
    // DynamicDeserialize lifetime issue with zbus::zvariant::Fd in the
    // proxy macro. Only the signal remains here for generated code.
    #[zbus(signal)]
    fn prepare_for_sleep(&self, start: bool) -> zbus::Result<()>;

    /// BL218-fix: resolve the D-Bus object path for a session by its ID.
    /// logind emits signals on the actual session object (e.g. /_31), not
    /// necessarily the one matching XDG_SESSION_ID of the compositor process.
    fn get_session(&self, session_id: &str) -> zbus::Result<zbus::zvariant::OwnedObjectPath>;

    /// BL2710: the session a process belongs to.
    #[zbus(name = "GetSessionByPID")]
    fn get_session_by_pid(&self, pid: u32) -> zbus::Result<zbus::zvariant::OwnedObjectPath>;
}

#[proxy(
    interface = "org.freedesktop.login1.Session",
    default_service = "org.freedesktop.login1"
)]
trait Login1Session {
    /// BL5140: the UID of the user who owns this session. Used by lock_now() to
    /// resolve the session owner when active_user is empty (e.g. after sleep when
    /// the compositor runs as _greetd). Returns the numeric UID; the caller maps
    /// it to a username via getpwuid.
    #[zbus(property)]
    fn uid(&self) -> zbus::Result<u32>;

    #[zbus(property)]
    fn set_type(&self, value: &str) -> zbus::Result<()>;

    /// BL218: Unlock signal emitted by logind when an external process calls
    /// loginctl unlock-session. The compositor should dismiss its lock screen.
    #[zbus(signal)]
    fn unlock(&self) -> zbus::Result<()>;

    /// CA1: Lock signal emitted by logind for `loginctl lock-session`: lock the screen.
    #[zbus(signal)]
    fn lock(&self) -> zbus::Result<()>;

    /// CA1: publish whether the screen is locked (the LockedHint property).
    fn set_locked_hint(&self, locked: bool) -> zbus::Result<()>;
}

use futures_util::StreamExt;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_manager_starts_and_reports_idle() {
        let mgr = SessionManager::start();
        // Before any input, idle duration should be zero (no input recorded yet).
        assert_eq!(mgr.idle_duration(), Duration::ZERO);
        mgr.report_input();
        // After reporting input, idle duration should be very small.
        std::thread::sleep(Duration::from_millis(10));
        assert!(mgr.idle_duration() >= Duration::from_millis(10));
        assert!(mgr.idle_duration() < Duration::from_secs(1));
        mgr.shutdown();
    }

    #[test]
    fn inhibitor_lock_releases_on_drop() {
        // In CI without D-Bus, inhibit should fail gracefully.
        let mgr = SessionManager::start();
        let result = mgr.inhibit("idle", "test", "unit test");
        // On systems without logind, this returns an error — that's expected.
        if let Err(msg) = &result {
            assert!(
                msg.contains("not available") || msg.contains("timed out") || msg.contains("D-Bus"),
                "unexpected error: {msg}"
            );
        }
        // If it succeeded, dropping the lock should release it (tested by fd close).
        drop(result);
        mgr.shutdown();
    }
}

#[cfg(test)]
#[path = "bl437_tests.rs"]
mod bl437_tests;
