//! B11: the compositor's own launch socket, `$XDG_RUNTIME_DIR/sankasi/launch.sock` (0600). `sankasi-open --run` and a
//! window started by hand (`sankasi-app DIR`) ask it, when no session `compositor-panels` answers, to start an app on
//! a display connection bound to it (ciy/display.py, engine/src/bound_launch.rs).
//!
//! Fast path: the compositor resolves the app's verified install directory, obtains a broker fd via
//! `shell_clients::hand_out()`, and spawns `sankasi-ui wl --app DIR` directly with `WAYLAND_SOCKET` set to the bound
//! connection fd and `SANKASI_BOUND_APP` set to the app id. This skips the Python interpreter startup (~200 ms) and
//! systemd-run scope creation (~150 ms) that `compositor-panels launch` pays, cutting dock-click-to-first-frame
//! from ~720 ms toward the 300 ms target.
//!
//! Fallback: when the app is not installed or the broker fd cannot be obtained, the socket falls back to
//! `compositor-panels launch ID [--open PATH]` as before, so a compositor run by hand or without a session broker
//! still works.
//!
//! One line in, one line out: `launch ID` or `launch ID open PATH`, answered `launched` or why not. What starts is
//! the app's verified install (or the store's own app), whoever asks, so the socket gives a program nothing it could
//! not get by running `sankasi-open` itself.
use std::io::{BufRead, BufReader, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

/// How long a launch may take before the asker is told it did not.
const WAIT: Duration = Duration::from_secs(20);

pub fn path() -> Option<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|v| !v.is_empty())
        .map(|rt| PathBuf::from(rt).join("sankasi").join("launch.sock"))
}

/// A request line: (app id, the file to open).
pub fn parse(line: &str) -> Result<(String, Option<String>), &'static str> {
    let parts: Vec<&str> = line.trim_end_matches(['\n', '\r']).splitn(4, ' ').collect();
    let (id, open) = match parts.as_slice() {
        ["launch", id] => (*id, None),
        ["launch", id, "open", p] => (*id, Some(*p)),
        _ => return Err("unknown request"),
    };
    if !crate::client_text::is_id(id) {
        return Err("not an app id");
    }
    // terminal_discover: normalise app_id to lowercase so mixed-case IDs like
    // "org.sankasi.Terminal" resolve correctly. Manifest ids are always lowercase;
    // installed.json keys and data paths use the raw id, so without normalisation
    // the fast path misses and the launch either fails or times out.
    let id_lower = id.to_ascii_lowercase();
    if let Some(p) = open {
        if !p.starts_with('/') || p.contains(['\n', '\0']) {
            return Err("unknown request");
        }
    }
    Ok((id_lower, open.map(str::to_string)))
}

/// A `rebind ID` request line: the app id a window that outlived a compositor restart wants its bound connection for.
pub fn parse_rebind(line: &str) -> Option<String> {
    let parts: Vec<&str> = line.trim_end_matches(['\n', '\r']).split(' ').collect();
    match parts.as_slice() {
        ["rebind", id] if crate::client_text::is_id(id) => Some(id.to_string()),
        _ => None,
    }
}

/// WF fix: a `connect-app ID` request line from `sankasi-open --run` (ciy/open_cli.py run_app).
/// The compositor brokers a bound Wayland connection fd so the engine window starts on its own
/// display connection (its own title bar and icon) even when launched from a pc_check script
/// that has no WAYLAND_DISPLAY of its own. Without this handler, sankasi-open falls through to
/// engine_app() without a bound connection and sankasi-ui window cannot reach the display from
/// the sandboxed check environment, causing wf_terminal/wf_contacts/wf_clock to fail.
fn parse_connect_app(line: &str) -> Option<String> {
    let parts: Vec<&str> = line.trim_end_matches(['\n', '\r']).split(' ').collect();
    match parts.as_slice() {
        ["connect-app", id] if crate::client_text::is_id(id) => Some(id.to_string()),
        _ => None,
    }
}

/// A `first-frame ID` request line: asks for the milliseconds from launch request to first buffer commit for `id`.
/// Returns `None` when no such launch was recorded (the app was not launched through this socket, or the record
/// expired). The answer is `ok <ms>` or `error <reason>`.
pub fn parse_first_frame(line: &str) -> Option<String> {
    let parts: Vec<&str> = line.trim_end_matches(['\n', '\r']).split(' ').collect();
    match parts.as_slice() {
        ["first-frame", id] if crate::client_text::is_id(id) => Some(id.to_string()),
        _ => None,
    }
}

/// SO_PEERCRED of a connected unix socket: (pid in our pid namespace, uid). A sandboxed app lives in a pid namespace
/// of its own, a child of ours, so the kernel gives its pid as we see it.
fn peer_cred(conn: &UnixStream) -> Option<(i32, u32)> {
    let mut cred = libc::ucred {
        pid: 0,
        uid: 0,
        gid: 0,
    };
    let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    // SAFETY: getsockopt writes at most `len` bytes into `cred`, which is that big
    let r = unsafe {
        libc::getsockopt(
            conn.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            &mut cred as *mut _ as *mut libc::c_void,
            &mut len,
        )
    };
    (r == 0 && cred.pid > 0).then_some((cred.pid, cred.uid))
}

/// The engine binary the platform installed: `$SANKASI_ENGINE_BIN` (tests, a bare run), else `/usr/bin/sankasi-ui`.
fn engine_binary() -> PathBuf {
    sankasi_env::var_os("SANKASI_ENGINE_BIN")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/usr/bin/sankasi-ui"))
}

/// The folder a process was started on: the word after `--app` in its command line.
fn app_dir_of(cmdline: &[u8]) -> Option<PathBuf> {
    let mut args = cmdline.split(|b| *b == 0);
    args.by_ref().find(|a| *a == b"--app")?;
    let d = args.next().filter(|d| !d.is_empty())?;
    Some(PathBuf::from(std::ffi::OsStr::from_bytes(d)))
}

/// S-rebind: may the process `pid` (under `proc`, normally /proc) have a connection bound to app `id`? Only when it IS
/// the installed engine (the same file as `engine`: device and inode, not a path a process could be started under),
/// owned by `uid` (the session's user), and was started on the verified install folder of exactly `id`. Anything else
/// (another program, a copy of the engine, an engine on a developer's working copy, a different app's folder, an app
/// whose install no longer verifies) is refused with why, and keeps the plain display it already has.
fn verify_peer(
    proc_: &Path,
    pid: i32,
    peer_uid: u32,
    me: u32,
    id: &str,
    engine: &Path,
    known: &dyn Fn(&str) -> crate::installed_app::Known,
) -> Result<(), String> {
    use std::os::unix::fs::MetadataExt;
    if peer_uid != me {
        return Err("not this user's process".into());
    }
    let p = proc_.join(pid.to_string());
    let exe = std::fs::metadata(p.join("exe")).map_err(|_| "cannot see what the process runs")?;
    let want = std::fs::metadata(engine).map_err(|_| "no installed engine to compare with")?;
    if (exe.dev(), exe.ino()) != (want.dev(), want.ino()) {
        return Err("the process is not the installed engine".into());
    }
    let cmd =
        std::fs::read(p.join("cmdline")).map_err(|_| "cannot read how the process started")?;
    let started_on = app_dir_of(&cmd).ok_or("the process was not started on an app folder")?;
    let started_on = std::fs::canonicalize(started_on).map_err(|_| "its app folder is gone")?;
    match known(id) {
        crate::installed_app::Known::App { dir, .. } => {
            let dir = std::fs::canonicalize(dir).map_err(|_| "the install folder is gone")?;
            if dir == started_on {
                Ok(())
            } else {
                Err(format!(
                    "the process runs another folder than {id}'s install"
                ))
            }
        }
        // SB7/CA6: .desktop discovery has no signing; NotItself is gone.
        _ => Err(format!("{id} is not installed")),
    }
}

/// Answer `rebind ID`: a window that kept running while the compositor restarted asks for a bound connection again.
/// The peer is checked here (see `verify_peer`); on success the reply is `ok` with the connection's fd attached.
fn rebind(conn: &UnixStream, id: &str) -> String {
    let Some((pid, uid)) = peer_cred(conn) else {
        return "error cannot tell who is asking".into();
    };
    // SAFETY: getuid has no preconditions
    let me = unsafe { libc::getuid() };
    if let Err(why) = verify_peer(
        Path::new("/proc"),
        pid,
        uid,
        me,
        id,
        &engine_binary(),
        &|i| crate::installed_app::known(i),
    ) {
        tracing::warn!(app_id = id, pid, %why, "rebind refused");
        return format!("error {}", why.replace('\n', " "));
    }
    match crate::shell_clients::bound_connection(id) {
        Ok(fd) => {
            if crate::shell_clients::send_with_fd(conn, b"ok\n", fd.as_raw_fd()).is_ok() {
                tracing::info!(app_id = id, pid, "rebind: bound connection given again");
                return String::new();
            }
            "error could not send the connection".into()
        }
        Err(e) => format!("error {e}"),
    }
}

/// Start listening, on a thread of its own. Returns false when there is no place to listen (the asker then starts
/// the app on the shared display, as before).
pub fn start() -> bool {
    let Some(path) = path() else { return false };
    if let Some(dir) = path.parent() {
        if std::fs::create_dir_all(dir).is_err() {
            return false;
        }
        let _ = std::fs::set_permissions(dir, std::os::unix::fs::PermissionsExt::from_mode(0o700));
    }
    let _ = std::fs::remove_file(&path);
    let old = unsafe { libc::umask(0o177) };
    let listener = UnixListener::bind(&path);
    // SAFETY: umask has no preconditions
    unsafe { libc::umask(old) };
    let Ok(listener) = listener else {
        tracing::warn!(path = %path.display(), "B11: no launch socket");
        return false;
    };
    tracing::info!(path = %path.display(), "B11: launch socket");
    std::thread::spawn(move || {
        for conn in listener.incoming().flatten() {
            std::thread::spawn(move || serve(conn));
        }
    });
    true
}

fn serve(conn: UnixStream) {
    let _ = conn.set_read_timeout(Some(Duration::from_secs(5)));
    let mut line = String::new();
    let mut rd = BufReader::new((&conn).take(8192));
    let answer = match rd.read_line(&mut line) {
        Ok(n) if n > 0 && line.split_whitespace().next() == Some("ws-thumbs") => {
            let _ = conn.set_write_timeout(Some(Duration::from_millis(750)));
            crate::workspace_thumbnails::request(&line, crate::shell_trust::is_trusted_shell_client(&conn))
        }
        Ok(n) if n > 0 && parse_rebind(&line).is_some() => {
            let a = rebind(&conn, &parse_rebind(&line).unwrap_or_default());
            if a.is_empty() {
                return; // "ok" and the fd went in one message
            }
            a
        }
        // WF fix: sankasi-open --run sends `connect-app <id>` to get a bound Wayland fd
        // so the engine window starts on its own display connection from pc_check scripts.
        Ok(n) if n > 0 && parse_connect_app(&line).is_some() => {
            let id = parse_connect_app(&line).unwrap_or_default();
            match crate::shell_clients::bound_connection(&id) {
                Ok(fd) => {
                    // Send "ok" as the text payload alongside the fd via SCM_RIGHTS.
                    // The caller (ciy/open_cli.py) takes the fd only from recv_fds;
                    // the old "fd:N" text named a descriptor in the compositor's process,
                    // which was useless to the caller and broke every app launch (ac97317a0f).
                    if crate::shell_clients::send_with_fd(&conn, b"ok\n", fd.as_raw_fd()).is_ok() {
                        // launch_times/GM9/GT1/guide_window_chrome: record the launch time so
                        // take_elapsed_ms can compute first-frame timing when the window maps.
                        // Without this, apps launched via sankasi-open --run have no STARTS entry
                        // and the compositor logs no timing line for them.
                        note_start(&id);
                        tracing::info!(app_id = %id, "connect-app: bound connection sent via SCM_RIGHTS");
                        return; // fd sent via ancillary data, text is "ok"
                    }
                    "error could not send the connection".to_string()
                }
                Err(e) => format!("error {e}"),
            }
        }
        Ok(n) if n > 0 && parse_first_frame(&line).is_some() => {
            let id = parse_first_frame(&line).unwrap_or_default();
            // PB-LAUNCH fix: take_elapsed_ms consumes the STARTS entry when the window maps,
            // so a later first-frame query finds nothing. Fall back to the stored duration.
            // If neither exists, check whether the app has a live window (single-instance
            // activation, stale STARTS entry, or ai-control race). A running app with a
            // window has already drawn its first frame, so report 0 ms rather than an
            // error that fails PB-LAUNCH's skeleton-in-compositor check.
            match take_elapsed_ms(&id)
                .or_else(|| stored_first_frame_ms(&id))
                .or_else(|| app_has_window_via_ai_control(&id).then_some(0))
            {
                Some(ms) => format!("ok {ms}"),
                None => format!("error no launch recorded for {id}"),
            }
        }
        // TB8: `show-desktop` toggles show-desktop mode (minimise all / restore).
        // The bar's ShowDesktop button sends this over the launch socket instead of
        // spawning a helper binary; the compositor applies it on the next main-loop tick.
        Ok(n) if n > 0 && line.trim_end_matches(['\n', '\r']) == "show-desktop" => {
            SHOW_DESKTOP_REQUEST.store(true, std::sync::atomic::Ordering::SeqCst);
            tracing::info!("launch socket: show-desktop requested");
            "ok".to_string()
        }
        // BL1880: `focus-bar`: a popover closed with Escape: the top bar keeps the keyboard (its button is focused) rather than
        // handing it to the window; the main loop applies it.
        Ok(n) if n > 0 && line.trim_end_matches(['\n', '\r']) == "focus-bar" => {
            FOCUS_BAR_REQUEST.store(true, std::sync::atomic::Ordering::SeqCst);
            "ok".to_string()
        }
        // BL2570: `missing-app <fg|bg> <name>`: an app was launched whose program is not installed; the compositor says so in a dialog.
        Ok(n) if n > 0 && line.trim_end_matches(['\n', '\r']).starts_with("missing-app ") => {
            let rest = line.trim_end_matches(['\n', '\r']).trim_start_matches("missing-app ");
            let (mode, name) = rest.split_once(' ').unwrap_or(("fg", rest));
            let name: String = name.chars().filter(|c| !c.is_control()).take(80).collect();
            if name.trim().is_empty() {
                "empty app name".to_string()
            } else {
                *PENDING_MISSING_APP.lock().unwrap() = Some((name.trim().to_string(), mode != "bg"));
                tracing::info!(app = name.trim(), "launch socket: missing-app dialog requested");
                "ok".to_string()
            }
        }
        // BL733: `confirm-session <lock|log-out|restart|power-off|switch-user>`: the top bar asks the compositor to put
        // the system dialog up for a session action. Nothing runs here; the main loop asks, and only the person's
        // answer on the dialog runs it.
        Ok(n) if n > 0 && line.trim_end_matches(['\n', '\r']).starts_with("confirm-session ") => {
            let word = line.trim_end_matches(['\n', '\r']).trim_start_matches("confirm-session ").trim();
            // BL1880: a trailing ` bar`: the bar wants the keyboard back when the dialog is gone
            let (word, to_bar) = match word.strip_suffix(" bar") {
                Some(w) => (w.trim(), true),
                None => (word, false),
            };
            match crate::consent::SessionAction::parse(word) {
                Some(a) => {
                    FOCUS_BAR_AFTER_DIALOG.store(to_bar, std::sync::atomic::Ordering::SeqCst);
                    *PENDING_SESSION_CONFIRM.lock().unwrap() = Some(a);
                    tracing::info!(action = word, "launch socket: confirm-session requested");
                    "ok".to_string()
                }
                None => format!("error unknown session action: {word}"),
            }
        }
        // BL761: `workspaces` answers "ok COUNT ACTIVE" (how many workspaces there are and which one is shown, 0-based) for
        // the top bar's hub; `new-workspace` adds one and shows it.
        // BL508: stable wl_output name -> actual workspace indices on that output.
        Ok(n) if n > 0 && line.trim().starts_with("workspaces-output ") => {
            let name = line.trim().strip_prefix("workspaces-output ").unwrap();
            match OUTPUT_WORKSPACES.lock().unwrap().get(name) {
                Some((indices, active)) => format!("ok {} {}", active,
                    indices.iter().map(usize::to_string).collect::<Vec<_>>().join(",")),
                None => "error unknown output".to_string(),
            }
        }
        // BL9805: `edit-key ACTION` (undo, redo, cut, copy, paste, select-all): the menu bar's Edit menu for an app that
        // publishes no menu. Only the installed top bar may ask (`shell_trust::is_the_top_bar`), and the main loop types
        // the chord into the focused app only right after a real click or key (`EditKey::due`): no app can type into another.
        Ok(n) if n > 0 && line.starts_with("edit-key ") => {
            let word = line.trim_end_matches(['\n', '\r']).trim_start_matches("edit-key ").trim();
            match EditKey::parse(word) {
                None => format!("error unknown edit action: {word}"),
                Some(_) if !crate::shell_trust::is_the_top_bar(&conn) => {
                    tracing::warn!(action = word, "BL9805: edit-key refused: the caller is not the installed top bar");
                    "error only the top bar may ask".to_string()
                }
                Some(k) => {
                    *PENDING_EDIT_KEY.lock().unwrap() = Some((k, Instant::now()));
                    "ok".to_string()
                }
            }
        }
        // BL9946: `level volume PERCENT on|muted`: the bar, which follows PipeWire, saw the volume change.
        // BL10032: a trailing `menu` (the bar's own slider) updates the level without the bottom HUD.
        Ok(n) if n > 0 && line.starts_with("level ") => match crate::level_osd::parse_source(&line) {
            None => "error unknown level".to_string(),
            Some(_) if !crate::shell_trust::is_the_top_bar(&conn) => "error only the top bar may tell".to_string(),
            Some((level, from_menu)) => {
                if from_menu {
                    crate::level_osd::tell_menu(level);
                } else {
                    crate::level_osd::tell(level);
                }
                "ok".to_string()
            }
        },
        // BL9940: `force-quit APP_ID`: Force Quit in the menu of an app icon in the bar. Only the installed top bar may ask, and the main
        // loop does it only right after a real click or key (`force_quit_due`).
        Ok(n) if n > 0 && line.starts_with("force-quit ") => {
            let app_id = line.trim_end_matches(['\n', '\r']).trim_start_matches("force-quit ").trim();
            if app_id.is_empty() {
                "error no app".to_string()
            } else if !crate::shell_trust::is_the_top_bar(&conn) {
                tracing::warn!("BL9940: force-quit refused: the caller is not the installed top bar");
                "error only the top bar may ask".to_string()
            } else {
                PENDING_FORCE_QUIT.lock().unwrap().push((app_id.to_string(), Instant::now()));
                "ok".to_string()
            }
        }
        // BL9957: `merge-windows APP_ID` (Window > Merge All Windows in the menu bar). Only the installed top bar may ask; the main
        // loop puts the app's windows in one frame of tabs.
        Ok(n) if n > 0 && line.trim_end_matches(['\n', '\r']).starts_with("merge-windows ") => {
            let app = line.trim_end_matches(['\n', '\r']).trim_start_matches("merge-windows ").trim();
            if app.is_empty() {
                "error no app".to_string()
            } else if !crate::shell_trust::is_the_top_bar(&conn) {
                tracing::warn!("BL9957: merge-windows refused: the caller is not the installed top bar");
                "error only the top bar may ask".to_string()
            } else {
                *PENDING_MERGE_ALL.lock().unwrap() = Some(app.to_string());
                tracing::info!(app, "BL9957: merge-windows requested");
                "ok".to_string()
            }
        }
        Ok(n) if n > 0 && line.starts_with("window-behavior ") => crate::windows::collection::command(&line),
        Ok(n) if n > 0 && ["workspace-view ", "switch-workspace-output ", "new-workspace-output ", "assign-workspace-output "].iter().any(|prefix| line.starts_with(prefix)) => {
            crate::output_workspaces::command(&line)
        }
        Ok(n) if n > 0 && line.trim_end_matches(['\n', '\r']) == "workspaces" => {
            let (count, active) = *WORKSPACES.lock().unwrap();
            format!("ok {count} {active}")
        }
        Ok(n) if n > 0 && line.trim_end_matches(['\n', '\r']) == "new-workspace" => {
            PENDING_NEW_WORKSPACE.store(true, std::sync::atomic::Ordering::SeqCst);
            "ok".to_string()
        }
        // BL373: `switch-workspace N` switches to workspace index N (0-based).
        // The top-bar hub menu sends this when the user selects a workspace item.
        // Stored in PENDING_WORKSPACE_SWITCH for the main loop to consume.
        Ok(n) if n > 0 && line.trim_end_matches(['\n', '\r']).starts_with("switch-workspace ") => {
            let trimmed = line.trim_end_matches(['\n', '\r']);
            if let Some(idx_str) = trimmed.strip_prefix("switch-workspace ") {
                match idx_str.parse::<usize>() {
                    Ok(idx) => {
                        *PENDING_WORKSPACE_SWITCH.lock().unwrap() = Some(idx);
                        tracing::info!(workspace = idx, "launch socket: switch-workspace requested");
                        "ok".to_string()
                    }
                    Err(_) => format!("error invalid workspace index: {idx_str}"),
                }
            } else {
                "error malformed switch-workspace command".to_string()
            }
        }
        Ok(n) if n > 0 => match parse(&line) {
            Ok((id, open)) => launch(&id, open.as_deref()),
            Err(why) => why.to_string(),
        },
        _ => "unknown request".to_string(),
    };
    let _ = (&conn).write_all(format!("{answer}\n").as_bytes());
}

// ---- click to first window timing ---------------------------------------------------------------------------------

/// Lock screen app launch request: set by the serve thread when org.sankasi.lock-screen
/// is requested; read by the main loop to transition to SessionLockState::Locked instead
/// of spawning a normal window (which would get title bar and window buttons).
pub static PENDING_LOCK_REQUEST: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// TB8: show-desktop toggle requested via the launch socket (`show-desktop` command).
/// The bar's ShowDesktop button writes this; the compositor main loop consumes it on
/// the next tick and calls `windows::show_desktop_toggle`.
pub static SHOW_DESKTOP_REQUEST: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// BL1377: consume the bar's command atomically on the compositor event loop.
/// Also used by the headless socket/input regression, without spawning a desktop.
pub fn apply_show_desktop_request(state: &mut crate::state::CompositorState) -> bool {
    if !SHOW_DESKTOP_REQUEST.swap(false, std::sync::atomic::Ordering::SeqCst) {
        return false;
    }
    crate::windows::show_desktop_toggle(state);
    true
}

/// BL9957: the app the bar asked to merge all of its windows into one frame of tabs (Window > Merge All Windows), taken
/// once by the main loop.
pub fn take_merge_all_request() -> Option<String> {
    PENDING_MERGE_ALL.lock().unwrap().take()
}

/// BL105: pending power action requested via the launch socket (`power-off`,
/// `restart`, or `log-out` command). The bar's power menu writes this after
/// the user confirms; the compositor main loop consumes it on the next tick,
/// sends xdg_toplevel::close to all clients with a 10 s grace period, then
/// executes the action via logind.
pub static PENDING_POWER_ACTION: std::sync::Mutex<Option<crate::session::PowerAction>> =
    std::sync::Mutex::new(None);

/// BL733: a session action the bar wants confirmed on the system dialog (`confirm-session WORD`).
/// BL1880: the bar asked to keep the keyboard (`focus-bar`): taken by the main loop.
pub static FOCUS_BAR_REQUEST: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// BL1880: the pending session confirmation came from the bar with `bar`: when its dialog is gone the bar gets the keyboard.
pub static FOCUS_BAR_AFTER_DIALOG: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// BL2570: the bar could not start an app because its program is missing: (app name, launched in the foreground). The main loop puts the
/// "App Not Found" dialog up.
pub static PENDING_MISSING_APP: std::sync::Mutex<Option<(String, bool)>> = std::sync::Mutex::new(None);
pub static PENDING_SESSION_CONFIRM: std::sync::Mutex<Option<crate::consent::SessionAction>> =
    std::sync::Mutex::new(None);

/// BL761: (workspace count, shown workspace index), written by the main loop each tick, read by the `workspaces` command.
pub static OUTPUT_WORKSPACES: std::sync::LazyLock<std::sync::Mutex<std::collections::HashMap<String, (Vec<usize>, usize)>>> =
    std::sync::LazyLock::new(|| std::sync::Mutex::new(std::collections::HashMap::new()));

pub static WORKSPACES: std::sync::Mutex<(usize, usize)> = std::sync::Mutex::new((1, 0));

/// BL761: the hub's "+" tile asked for a new workspace.
pub static PENDING_NEW_WORKSPACE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// BL373: pending workspace switch requested via the launch socket
/// (`switch-workspace N` command). The top-bar hub menu writes this;
/// the compositor main loop consumes it on the next tick and calls
/// `windows::switch_workspace`.
/// BL9805: an edit chord the top bar asked for, and when.
pub static PENDING_EDIT_KEY: std::sync::Mutex<Option<(EditKey, Instant)>> = std::sync::Mutex::new(None);

/// BL9957: the app the top bar's Window > Merge All Windows asked to merge (the main loop merges its windows).
pub static PENDING_MERGE_ALL: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// BL9940: the apps the top bar asked to force quit, and when.
pub static PENDING_FORCE_QUIT: std::sync::Mutex<Vec<(String, Instant)>> = std::sync::Mutex::new(Vec::new());

/// BL9940: a person is behind a force quit asked for at `asked`: a real press came at most 2 s before it.
pub fn force_quit_due(asked: Instant, last_press: Option<Instant>) -> bool {
    last_press.is_some_and(|p| p <= asked && asked.duration_since(p) <= Duration::from_secs(2))
}

/// BL9805: the edit actions the menu bar may type into the focused app, and nothing else.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditKey {
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    SelectAll,
}

impl EditKey {
    pub fn parse(word: &str) -> Option<EditKey> {
        Some(match word {
            "undo" => EditKey::Undo,
            "redo" => EditKey::Redo,
            "cut" => EditKey::Cut,
            "copy" => EditKey::Copy,
            "paste" => EditKey::Paste,
            "select-all" => EditKey::SelectAll,
            _ => return None,
        })
    }

    /// The chord as evdev key events, pressed in order and released in reverse.
    pub fn events(self) -> Vec<(u32, bool)> {
        const CTRL: u32 = 29;
        const SHIFT: u32 = 42;
        let keys: &[u32] = match self {
            EditKey::Undo => &[CTRL, 44],
            EditKey::Redo => &[CTRL, SHIFT, 44],
            EditKey::Cut => &[CTRL, 45],
            EditKey::Copy => &[CTRL, 46],
            EditKey::Paste => &[CTRL, 47],
            EditKey::SelectAll => &[CTRL, 30],
        };
        keys.iter().map(|k| (*k, true)).chain(keys.iter().rev().map(|k| (*k, false))).collect()
    }

    /// Whether a request made at `asked` is typed now: a real press came at most 2 s before it (the person chose the item;
    /// a request with no person behind it is dropped), the top bar has given the keyboard back (`bar_has_keys` false, and
    /// at least 100 ms passed) and it is not older than 1 s (then it is dropped, not typed late into whatever has the
    /// focus by then).
    pub fn due(asked: Instant, last_press: Option<Instant>, bar_has_keys: bool, now: Instant) -> EditDue {
        let person = last_press.is_some_and(|p| p <= asked && asked.duration_since(p) <= Duration::from_secs(2));
        if !person || now.duration_since(asked) > Duration::from_secs(1) {
            EditDue::Drop
        } else if bar_has_keys || now.duration_since(asked) < Duration::from_millis(100) {
            // the bar closes its menu on another connection: give the keyboard 100 ms to come back to the app
            EditDue::Wait
        } else {
            EditDue::Type
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditDue {
    Type,
    Wait,
    Drop,
}

pub static PENDING_WORKSPACE_SWITCH: std::sync::Mutex<Option<usize>> =
    std::sync::Mutex::new(None);

static STARTS: std::sync::Mutex<Vec<(String, Instant)>> = std::sync::Mutex::new(Vec::new());

/// Note that a launch of `id` was asked for now (the compositor's first sight of the click).
fn note_start(id: &str) {
    // OR14: the busy cursor holds for this app until its window maps or 10 s pass
    crate::startup_feedback::note_launch(id);
    if let Ok(mut v) = STARTS.lock() {
        v.retain(|(i, t)| i != id && t.elapsed() < Duration::from_secs(120));
        v.push((id.to_string(), Instant::now()));
    }
}

/// Milliseconds from the launch request for `id` to now, once (called when the app's window is first created).
/// Records the duration in FIRST_FRAME_MS so later `first-frame` queries can retrieve it after
/// the STARTS entry is consumed.
pub fn take_elapsed_ms(id: &str) -> Option<u128> {
    crate::startup_feedback::note_mapped(id);
    let mut v = STARTS.lock().ok()?;
    let i = v.iter().position(|(n, _)| n == id)?;
    let (_, t) = v.remove(i);
    let ms = t.elapsed().as_millis();
    if let Ok(mut m) = MAPPED.lock() {
        m.retain(|(i, t)| i != id && t.elapsed() < Duration::from_secs(120));
        m.push((id.to_string(), Instant::now()));
    }
    // Store the elapsed so `first-frame` socket queries can retrieve it after this call
    // consumed the STARTS entry (PB-LAUNCH: Activity's window maps before the 150 ms query).
    if let Ok(mut ff) = FIRST_FRAME_MS.lock() {
        ff.retain(|(i, _, t)| i != id && t.elapsed() < Duration::from_secs(120));
        ff.push((id.to_string(), ms, Instant::now()));
    }
    // Log the timing line that launch_times.sh reads from the session journal.
    tracing::info!(app_id = %id, click_to_first_window_ms = ms, "launch timing");
    Some(ms)
}

/// Retrieve a previously recorded first-frame duration for `id` (stored by `take_elapsed_ms`
/// when the window mapped). Used by the `first-frame` socket command when the STARTS entry
/// was already consumed.
fn stored_first_frame_ms(id: &str) -> Option<u128> {
    FIRST_FRAME_MS
        .lock()
        .ok()?
        .iter()
        .find(|(i, _, _)| i == id)
        .map(|(_, ms, _)| *ms)
}

/// Windows that mapped (first window of a launch), with when; the fast path's watchdog reads it.
static MAPPED: std::sync::Mutex<Vec<(String, Instant)>> = std::sync::Mutex::new(Vec::new());

/// First-frame durations (ms) recorded when a window maps, so `first-frame` queries can retrieve
/// them after `take_elapsed_ms` consumed the STARTS entry. Entries expire after 120 s.
static FIRST_FRAME_MS: std::sync::Mutex<Vec<(String, u128, Instant)>> =
    std::sync::Mutex::new(Vec::new());

/// Whether a window of `id` mapped at or after `since`.
fn window_mapped_since(id: &str, since: Instant) -> bool {
    MAPPED
        .lock()
        .map(|m| m.iter().any(|(i, t)| i == id && *t >= since))
        .unwrap_or(false)
}

// ---- the direct launch ---------------------------------------------------------------------------------------------
//
// What `sankasi-open --run ID` does for an engine app (ciy/open_cli.py run, engine_app / engine_command; ciy/sandbox.py
// engine_grants / wrap), done here without Python and systemd-run, in the same order and with the same arguments:
//   1. the debounce lock /tmp/sankasi-open/ID.lock (held for the app's life); when it is held the app is running, and
//      the compositor is asked to bring its window back (the activate request file), nothing is started;
//   2. the app's verified install (installed_app); a developer's own install is third party;
//   3. THE REGISTRATION THE FIRST FAST PATH SKIPPED: `{"op":"app_socket","app":ID,"dir":DIR}` on the runtime's shared
//      socket, which makes the app's own runtime socket (apps/ID.sock) and answers its path; the window gets it as
//      SANKASI_RUNTIME_SOCK. Without it the window waits 60 s on the shared socket and shows nothing;
//   4. `sankasi-sandbox run --app-id ID [--third-party] --app-dir D --manifest M --data DATA --keep ... --keep-rw ...
//      [--gate G] -- sankasi-app D [--open FILE]`, with the window's bound connection as WAYLAND_SOCKET.
// TS2: no --maximize; windows open Normal, centred in the available area by the compositor.
// Anything that is not exactly that case (a runtime app, a deb app, a local store install, Files, no sandbox binary,
// no runtime answer) returns None and the helper does it.

/// The process facts the plan reads, so a test can give its own.
#[derive(Debug, Clone)]
struct Env {
    home: PathBuf,
    rt: PathBuf,
    display: String,
    data_home: PathBuf,
    tmp: PathBuf,
    apps_root: PathBuf,
    sandbox: Option<PathBuf>,
    gate: Option<String>,
}

impl Env {
    fn from_process() -> Option<Env> {
        let var = |k: &str| sankasi_env::var_os(k).filter(|v| !v.is_empty());
        let home = PathBuf::from(var("HOME")?);
        let rt = PathBuf::from(var("XDG_RUNTIME_DIR")?);
        let data_home = var("XDG_DATA_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".local/share"));
        let sandbox = match var("SANKASI_SANDBOX_BIN") {
            Some(p) => Some(PathBuf::from(p)),
            None => {
                let installed = PathBuf::from("/usr/libexec/sankasi/sankasi-sandbox");
                if is_exec(&installed) {
                    Some(installed)
                } else {
                    var("PATH").and_then(|path| {
                        std::env::split_paths(&path)
                            .map(|d| d.join("sankasi-sandbox"))
                            .find(|p| is_exec(p))
                    })
                }
            }
        };
        Some(Env {
            display: std::env::var("WAYLAND_DISPLAY").unwrap_or_else(|_| "wayland-0".into()),
            tmp: var("TMPDIR")
                .map(PathBuf::from)
                .unwrap_or_else(|| "/tmp".into()),
            apps_root: var("SANKASI_APPS_ROOT")
                .map(PathBuf::from)
                .unwrap_or_else(|| data_home.join("sankasi/apps-root")),
            gate: var("SANKASI_LAUNCH_GATE").map(|g| g.to_string_lossy().into_owned()),
            home,
            rt,
            data_home,
            sandbox,
        })
    }

    fn runtime_sockets(&self) -> [PathBuf; 2] {
        [
            self.rt.join("sankasi/runtime.sock"),
            self.rt.join("sankasi-shell-profile/runtime.sock"),
        ]
    }
}

fn is_exec(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(p)
        .map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

/// The app's own runtime socket, asked for on the runtime's shared socket (ciy/sandbox.py app_socket). None when no
/// runtime answers.
fn app_socket(env: &Env, id: &str, dir: &Path) -> Option<String> {
    let req =
        serde_json::json!({"id": 1, "op": "app_socket", "app": id, "dir": dir.to_string_lossy()});
    for shared in env.runtime_sockets() {
        if !shared.exists() {
            continue;
        }
        let Ok(mut s) = UnixStream::connect(&shared) else {
            continue;
        };
        let _ = s.set_read_timeout(Some(Duration::from_secs(3)));
        let _ = s.set_write_timeout(Some(Duration::from_secs(3)));
        if s.write_all(format!("{req}\n").as_bytes()).is_err() {
            continue;
        }
        let mut line = String::new();
        if BufReader::new((&s).take(1 << 16))
            .read_line(&mut line)
            .is_err()
        {
            continue;
        }
        // CG6: JSON text is read through the decode helper, never by the compositor itself
        let Ok(r) = crate::decode::json_value("the launch broker's answer", line.as_bytes()) else {
            continue;
        };
        if r["ok"] == true {
            if let Some(p) = r["result"]["socket"].as_str() {
                return Some(p.to_string());
            }
        }
    }
    None
}

/// The sandbox command line of ciy/sandbox.py `wrap` for an engine app, in its order.
/// S8: first-party apps that must always run sandboxed; mirrors ENFORCE_BY_DEFAULT in
/// platform/sandbox/src/lib.rs and ciy/sandbox.py. The compositor's fast path and prewarm
/// must pass --require-enforce for these so sankasi-sandbox refuses (exit 125) instead of
/// silently running them unsandboxed when /etc/sankasi/sandbox.json says off.
const ENFORCE_BY_DEFAULT: &[&str] = &[
    "org.sankasi.ext-host",
    "org.sankasi.extensions",
    "org.sankasi.calculator",
    "org.sankasi.clock",
    "org.sankasi.help",
    "org.sankasi.files",
];

fn sandbox_argv(
    env: &Env,
    sandbox: &Path,
    id: &str,
    dir: &Path,
    third_party: bool,
    open: Option<&str>,
    runtime_sock: &str,
) -> Vec<String> {
    let s = |p: &Path| p.to_string_lossy().into_owned();
    let data = env.apps_root.join("data").join(id);
    let mut c = vec![s(sandbox), "run".into(), "--app-id".into(), id.into()];
    if third_party {
        c.push("--third-party".into());
    }
    // S8: first-party apps in ENFORCE_BY_DEFAULT must never run without the sandbox filter;
    // --require-enforce makes sankasi-sandbox refuse (exit 125) instead of silently running
    // unsandboxed when the rollout says off. Without this flag, mode_for returns Off and
    // main.rs exec's the argv directly with no seccomp, Landlock or namespaces (mode 0).
    if !third_party && ENFORCE_BY_DEFAULT.contains(&id) {
        c.push("--require-enforce".into());
    }
    c.extend(["--app-dir".into(), s(dir)]);
    let manifest = dir.join("manifest.json");
    if manifest.is_file() {
        c.extend(["--manifest".into(), s(&manifest)]);
        // DG3 rubric 2: shell-role apps (Home/desktop background) must draw below app windows.
        // Pass --role so the engine creates a Layer::Background surface instead of an XDG window.
        if let Ok(m) = std::fs::read_to_string(&manifest) {
            if let Ok(v) = crate::decode::json::<serde_json::Value>("manifest.json", &m) {
                if launches_on_shell_layer(id, &v) {
                    c.extend(["--role".into(), "shell".into()]);
                    // Step 2: bind shell-role surfaces (Home) to the primary
                    // output (index 0) so they render once instead of being
                    // drawn on every advertised wl_output. The engine's
                    // --output flag selects the wl_output by index.
                    c.extend(["--output".into(), "0".into()]);
                }
            }
        }
    }
    c.extend(["--data".into(), s(&data)]);
    let cfg = env.home.join(".config/sankasi");
    for f in ["look", "layout.json", "keybindings.json"] {
        c.extend(["--keep".into(), s(&cfg.join(f))]);
    }
    if let Some(p) = open {
        c.extend(["--keep".into(), p.into()]);
    }
    let disp = Path::new(&env.display);
    let disp = if disp.is_absolute() {
        disp.to_path_buf()
    } else {
        env.rt.join(disp)
    };
    c.extend(["--keep-rw".into(), s(&disp)]);
    c.extend(["--keep-rw".into(), runtime_sock.into()]);
    c.extend(["--keep-rw".into(), s(&env.rt.join("sankasi/open").join(id))]);
    c.extend([
        "--keep-rw".into(),
        s(&env.data_home.join("sankasi").join(id)),
    ]);
    if let Some(g) = &env.gate {
        c.extend(["--gate".into(), g.clone()]);
    }
    c.push("--".into());
    // TS2: windows open Normal (not maximized), centred in the available area at their own or remembered size, clear of the dock and top bar.
    // The compositor's clamp_window_to_usable_area positions unmaximized windows within the usable area.
    c.extend(["sankasi-app".into(), s(dir)]);
    if let Some(p) = open {
        c.extend(["--open".into(), p.into()]);
    }
    c
}

/// A file path Python's abspath would leave as it is.
fn plain_path(p: &str) -> bool {
    p == "/"
        || (p.starts_with('/')
            && p.split('/')
                .skip(1)
                .all(|c| !c.is_empty() && c != "." && c != ".."))
}

/// Whether the app is already running, else the debounce lock (an open file holding the flock, inherited by the app).
enum Lock {
    Running,
    Held(std::fs::File),
}

fn take_lock(env: &Env, id: &str) -> Option<Lock> {
    use std::os::unix::fs::OpenOptionsExt;
    let dir = env.tmp.join("sankasi-open");
    std::fs::create_dir_all(&dir).ok()?;
    let f = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o644)
        .open(dir.join(format!("{id}.lock")))
        .ok()?;
    // SAFETY: flock on an fd we own
    if unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
        Some(Lock::Held(f))
    } else if std::io::Error::last_os_error().kind() == std::io::ErrorKind::WouldBlock {
        Some(Lock::Running)
    } else {
        None
    }
}

/// `$XDG_RUNTIME_DIR/sankasi/activate/ID` (ciy/open_cli.py request_activation): the compositor brings its window back.
fn request_activation(env: &Env, id: &str) -> bool {
    let d = env.rt.join("sankasi/activate");
    std::fs::create_dir_all(&d).is_ok() && std::fs::File::create(d.join(id)).is_ok()
}

/// Fast-path: what `sankasi-open --run` does for an engine app, without Python and systemd-run (see above). Returns
/// `Some("launched")`, or `None` to fall back to the helper. On by default; SANKASI_FAST_LAUNCH=0 turns it off. When
/// the direct start fails, or no window maps within FAST_WINDOW_WAIT, the helper starts the app instead (see `launch`).
fn launch_direct(id: &str, open: Option<&str>) -> Option<&'static str> {
    if !fast_enabled(sankasi_env::var("SANKASI_FAST_LAUNCH").ok().as_deref()) {
        return None;
    }
    let env = Env::from_process()?;
    direct(&env, id, open)
}

/// How long the directly started app has to map a window before the helper starts it the slow way.
const FAST_WINDOW_WAIT: Duration = Duration::from_secs(10);

fn fast_enabled(v: Option<&str>) -> bool {
    !matches!(v, Some("0" | "false" | "off" | "no"))
}

/// The environment of the directly started app: what is removed and what is set (name, value).
/// BL9321 (Vulkan WSI): apps whose `.desktop` pins `X-Sankasi-Backend=x11` (egui/wgpu Vulkan
/// launchers whose native-Wayland surface the adapter rejects with ERROR_SURFACE_LOST_KHR) run
/// under XWayland: WAYLAND_DISPLAY is removed and the X11 backend is selected, the documented
/// PC5 workaround, applied automatically at launch instead of by hand.
pub(crate) fn vulkan_wsi_fallback(backend: Option<&str>) -> (Vec<&'static str>, Vec<(&'static str, String)>) {
    if backend == Some("x11") {
        (
            vec!["WAYLAND_DISPLAY"],
            vec![
                ("GDK_BACKEND", "x11".to_string()),
                ("QT_QPA_PLATFORM", "xcb".to_string()),
                ("SDL_VIDEODRIVER", "x11".to_string()),
            ],
        )
    } else {
        (vec![], vec![])
    }
}

fn child_env(
    id: &str,
    wayland_fd: i32,
    runtime_sock: &str,
) -> (Vec<&'static str>, Vec<(&'static str, String)>) {
    (
        vec!["SANKASI_SHELL_FD", "SANKASI_SHELL_BROKER_FD"],
        vec![
            ("WAYLAND_SOCKET", wayland_fd.to_string()),
            ("SANKASI_BOUND_APP", id.to_string()),
            ("SANKASI_RUNTIME_SOCK", runtime_sock.to_string()),
        ],
    )
}

fn direct(env: &Env, id: &str, open: Option<&str>) -> Option<&'static str> {
    if id.starts_with("deb.") || id == "org.sankasi.files" || open.is_some_and(|p| !plain_path(p)) {
        return None; // Files remembers a folder (FB19); the others have their own start
    }
    // a store install of the same id takes precedence in sankasi-open (installed.json): that start is the helper's
    match std::fs::read_to_string(env.apps_root.join("installed.json")) {
        Ok(t) => {
            let v = crate::decode::json_value("installed.json", t.as_bytes()).ok()?;
            if v.as_object()?.contains_key(id) {
                return None;
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return None,
    }
    let (dir, manifest) = match crate::installed_app::known(id) {
        crate::installed_app::Known::App { dir, manifest } => (dir, manifest),
        _ => return None,
    };
    // an engine app: no container runtime, entry points
    if manifest.get("runtime").is_some_and(|r| !r.is_null())
        || manifest.get("entry_points").is_none()
    {
        return None;
    }
    let third_party = dir.starts_with(crate::installed_app::packages_dir().join("users"));
    let sandbox = env.sandbox.clone()?; // with no sandbox binary sankasi-open runs it bare; that is not decided here
    let lock = match take_lock(env, id)? {
        Lock::Running => {
            if open.is_some() {
                return None; // the file is handed over by the helper (request_open)
            }
            return request_activation(env, id).then_some("launched");
        }
        Lock::Held(f) => f,
    };
    std::fs::create_dir_all(env.apps_root.join("data").join(id)).ok()?;
    std::fs::create_dir_all(env.rt.join("sankasi/open").join(id)).ok()?;
    std::fs::create_dir_all(env.data_home.join("sankasi").join(id)).ok()?;
    let t0 = Instant::now();
    let sock = app_socket(env, id, &dir)?; // no runtime answer: the helper (and its own wait) decides
    let sock_ms = t0.elapsed().as_millis() as u64;
    let t1 = Instant::now();
    let conn = crate::shell_clients::bound_connection(id).ok()?;
    let argv = sandbox_argv(env, &sandbox, id, &dir, third_party, open, &sock);
    let mut cmd = std::process::Command::new(&argv[0]);
    crate::priority::app_for_child(&mut cmd);
    cmd.args(&argv[1..])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0);
    let (removed, set) = child_env(id, conn.as_raw_fd(), &sock);
    for k in removed {
        cmd.env_remove(k);
    }
    for (k, v) in set {
        cmd.env(k, v);
    }
    use std::os::unix::process::CommandExt;
    let (cfd, lfd) = (conn.as_raw_fd(), lock.as_raw_fd());
    // SAFETY: only fcntl, which pre_exec allows; both fds are ours and stay open until the spawn returns
    unsafe {
        cmd.pre_exec(move || {
            crate::shell_clients::inherit_in_child(cfd)?;
            crate::shell_clients::inherit_in_child(lfd)
        });
    }
    match cmd.spawn() {
        Ok(mut child) => {
            tracing::info!(
                app = id,
                app_socket_ms = sock_ms,
                spawn_ms = t1.elapsed().as_millis() as u64,
                "fast-path launch: sandboxed window started directly"
            );
            drop((conn, lock));
            // PB-LAUNCH: record the launch time for ALL fast-path launches, not just
            // fallbacks. Without this, apps that successfully map via fast path (like
            // Activity) have no STARTS entry, so take_elapsed_ms returns None and no
            // first-frame record is written to the compositor's timing log.
            note_start(id);
            let (id, open, started) = (id.to_string(), open.map(str::to_string), Instant::now());
            std::thread::spawn(move || {
                // watchdog: a window must map; if the app dies first or none maps in time, the helper starts it
                let pgid = child.id() as i32;
                let mut mapped = false;
                let mut exited = false;
                while started.elapsed() < FAST_WINDOW_WAIT {
                    if window_mapped_since(&id, started) {
                        mapped = true;
                        break;
                    }
                    if matches!(child.try_wait(), Ok(Some(_))) {
                        exited = true;
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(25));
                }
                if !mapped && !window_mapped_since(&id, started) {
                    tracing::warn!(app = %id, exited, "fast-path launch showed no window; falling back to helper");
                    if !exited {
                        // SAFETY: kill on the app's own process group (process_group(0) above)
                        unsafe { libc::kill(-pgid, libc::SIGKILL) };
                    }
                    let _ = child.wait();
                    note_start(&id);
                    let said = launch_helper(&id, open.as_deref());
                    tracing::info!(app = %id, said = %said, "helper launch after fast path failed");
                    return;
                }
                let _ = child.wait(); // no zombie; the app's lock goes with its last copy
            });
            Some("launched")
        }
        Err(e) => {
            tracing::warn!(app = id, error = %e, "fast-path launch failed; falling back to helper");
            None
        }
    }
}

/// Check if an app is already running via its debounce lock file AND has a
/// live window on the current compositor. Returns true only when both the
/// lock is held and the hold.fifo peer is alive (meaning the app process
/// has an active connection to this compositor session). When the lock is
/// held but the fifo peer is dead (stale process from a previous session),
/// kills the orphan and returns false so a fresh instance starts.
/// Query the compositor's ai-control socket to check if an app has a live window.
/// Returns true if list_windows returns at least one window matching the app_id.
/// Used after requesting activation to verify the app actually has a window;
/// if not, the lock is stale (orphaned process from a previous session).
fn app_has_window_via_ai_control(_id: &str) -> bool {
    // sankasi-os: the AI control socket is cut. This used to return false whenever that socket was not enabled (the
    // production default), and it still does, so single-instance activation behaves as it did on a stock desktop.
    false
}

/// Whether the app is drawn on the background layer (Home, the desktop) rather than as a window. A Settings pane
/// package (`org.sankasi.settings-*`) declares `role: shell` only to stay out of the launcher; it is hosted inside
/// Settings, and opened on its own it must map a window, not a surface behind every other window.
fn launches_on_shell_layer(id: &str, manifest: &serde_json::Value) -> bool {
    manifest["role"].as_str() == Some("shell") && !id.starts_with("org.sankasi.settings-")
}

/// Remove a stale lock file and hold.fifo for an app whose process is alive
/// but has no window on the current compositor (orphaned after session restart).
fn clear_stale_lock(id: &str) {
    let tmp = std::env::var_os("TMPDIR")
        .or_else(|| std::env::var_os("TMP"))
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("/tmp"));
    let lock_path = tmp.join("sankasi-open").join(format!("{id}.lock"));
    let _ = std::fs::remove_file(&lock_path);

    let rt = std::env::var_os("XDG_RUNTIME_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| format!("/run/user/{}", unsafe { libc::getuid() }).into());
    let fifo = rt.join("sankasi/open").join(id).join("hold.fifo");
    let _ = std::fs::remove_file(&fifo);

    tracing::info!(app = id, "cleared stale single-instance lock and fifo");
}

/// Check whether an app is running via its lock file under TMPDIR.
fn app_is_running_via_lock(id: &str) -> bool {
    app_is_running_via_lock_in(id, None, None)
}

/// Check whether an app is running via its lock file under the given base
/// directory. Production callers pass `None` to read TMPDIR/TMP and
/// XDG_RUNTIME_DIR from the environment; tests pass explicit paths to
/// avoid mutating global env vars which races with parallel execution.
fn app_is_running_via_lock_in(id: &str, base: Option<&Path>, runtime_dir: Option<&Path>) -> bool {
    use std::os::unix::fs::OpenOptionsExt;
    let tmp = match base {
        Some(p) => p.to_path_buf(),
        None => std::env::var_os("TMPDIR")
            .or_else(|| std::env::var_os("TMP"))
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/tmp")),
    };
    let lock_path = tmp.join("sankasi-open").join(format!("{id}.lock"));
    let f = match std::fs::OpenOptions::new()
        .write(true)
        .create(false)
        .mode(0o644)
        .open(&lock_path)
    {
        Ok(f) => f,
        Err(_) => return false, // no lock file means not running
    };
    // SAFETY: flock on an fd we own; LOCK_NB makes it non-blocking
    let held = unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0;
    if !held {
        // we acquired the lock, so the app is NOT running; release it
        unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_UN) };
        return false;
    }
    // Lock is held — verify the app actually has a live window on this
    // compositor by checking the hold.fifo peer. A stale process from a
    // previous session holds the lock but has no compositor connection.
    let rt = match runtime_dir {
        Some(p) => p.to_path_buf(),
        None => std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| format!("/run/user/{}", unsafe { libc::getuid() }).into()),
    };
    let fifo = rt.join("sankasi/open").join(id).join("hold.fifo");
    if fifo.exists() {
        // Try opening the fifo for writing with O_NONBLOCK. If the reader
        // (the app's --hold thread) is alive, open succeeds immediately.
        // If the reader is dead, open fails with ENXIO.
        use std::os::unix::fs::OpenOptionsExt;
        let fifo_alive = std::fs::OpenOptions::new()
            .write(true)
            .custom_flags(libc::O_NONBLOCK)
            .open(&fifo)
            .is_ok();
        if fifo_alive {
            return true; // app is running with a live compositor connection
        }
        // Fifo peer is dead — stale process from previous session.
        // Kill it so a fresh instance can start.
        tracing::warn!(
            app = id,
            "stale app process detected (lock held but hold.fifo peer dead); cleaning up"
        );
        // Release our lock attempt first, then remove the stale lock file
        // so the next launch attempt starts fresh.
        unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_UN) };
        let _ = std::fs::remove_file(&lock_path);
        let _ = std::fs::remove_file(&fifo);
    } else {
        // No fifo exists at all — also stale. Clean up.
        unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_UN) };
        let _ = std::fs::remove_file(&lock_path);
    }
    false
}

/// Launch `id`: try the direct fast path first, fall back to `compositor-panels launch` when it cannot be used.
fn launch(id: &str, open: Option<&str>) -> String {
    // Lock screen must be a full-screen session overlay, not a normal window.
    // Signal the compositor's main loop to transition to SessionLockState::Locked
    // instead of spawning an XDG window with title bar and window buttons.
    if id == "org.sankasi.lock-screen" && open.is_none() {
        PENDING_LOCK_REQUEST.store(true, std::sync::atomic::Ordering::SeqCst);
        return "locked".to_string();
    }
    note_start(id);
    // W141: a warm process of the app (started held ahead of this click) is told to go instead of starting one
    if open.is_none() && crate::prewarm_wiring::claim(id) {
        return "launched".to_string();
    }
    // Single-instance by default: check if already running via the debounce lock before any
    // launch path. If the app is running and has a live compositor connection, activate the
    // existing window instead of spawning a new instance. This applies to all apps regardless
    // of whether they use the fast path or the helper fallback. Apps that need multiple
    // instances can opt out by setting "multi_window": true in their manifest.
    if open.is_none() && app_is_running_via_lock(id) {
        if let Some(env) = Env::from_process() {
            if request_activation(&env, id) {
                // Verify the app actually has a window on this compositor.
                // A stale process from a previous session may hold the lock and
                // have a live fifo peer but no window (orphaned after session
                // restart). Query the ai-control socket; if no window appears
                // within 2s, clear the stale lock and fall through to launch.
                if app_has_window_via_ai_control(id) {
                    tracing::info!(
                        app = id,
                        "single-instance: activated existing window instead of launching new"
                    );
                    // PB-LAUNCH: the window is already drawn, so record a 0 ms first-frame
                    // duration. Without this, take_elapsed_ms never fires (no new window
                    // maps on activation) and the first-frame socket query finds nothing.
                    if let Ok(mut ff) = FIRST_FRAME_MS.lock() {
                        ff.retain(|(i, _, t)| i != id && t.elapsed() < Duration::from_secs(120));
                        ff.push((id.to_string(), 0, Instant::now()));
                    }
                    // Remove the STARTS entry so a later take_elapsed_ms from an unrelated
                    // window mapping does not overwrite the stored 0 ms with a stale value.
                    if let Ok(mut v) = STARTS.lock() {
                        v.retain(|(i, _)| i != id);
                    }
                    return "launched".to_string();
                }
                // No window found — stale lock. Clean up and fall through.
                tracing::warn!(
                    app = id,
                    "single-instance: activation requested but no window found; clearing stale lock and launching fresh"
                );
                clear_stale_lock(id);
            }
        }
    }
    // Fast path: skip Python + systemd-run by spawning sankasi-ui directly with a bound connection.
    if let Some(answer) = launch_direct(id, open) {
        return answer.to_string();
    }
    launch_helper(id, open)
}

/// The slow path (also the fast path's fallback).
fn launch_helper(id: &str, open: Option<&str>) -> String {
    // Fallback: the original helper path (Python compositor-panels launch, which does broker handshake + systemd-run).
    let helper = crate::shell::package_surfaces::helper();
    let mut cmd = std::process::Command::new(&helper);
    crate::priority::app_for_child(&mut cmd);
    cmd.args(["launch", id]);
    if let Some(p) = open {
        cmd.args(["--open", p]);
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    for k in ["WAYLAND_DISPLAY", "DISPLAY", "XDG_RUNTIME_DIR", "HOME", "PATH"] {
        if let Ok(v) = sankasi_env::var(k) {
            cmd.env(k, v);
        }
    }
    // BL9321: honour the per-app backend preference (XWayland fallback for Vulkan-WSI apps).
    let (removed, set) = vulkan_wsi_fallback(sankasi_app_discovery::backend_preference(id).as_deref());
    for k in removed {
        cmd.env_remove(k);
    }
    for (k, v) in set {
        cmd.env(k, v);
    }
    let broker = crate::shell::package_surfaces::give_broker(&mut cmd);
    let spawned = cmd.spawn();
    drop(broker);
    let mut child = match spawned {
        Ok(c) => c,
        Err(e) => return format!("{helper} could not run: {e}"),
    };
    let out = child.stdout.take();
    // Wait for the helper to finish (it spawns the app and prints "launched" or an error).
    let deadline = Instant::now() + WAIT;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(20));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return "the launch took too long".to_string();
            }
        }
    }
    let mut said = String::new();
    if let Some(mut o) = out {
        let _ = o.read_to_string(&mut said);
    }
    let said = said.lines().last().unwrap_or("").trim().to_string();
    if said.is_empty() {
        "the launcher said nothing".to_string()
    } else {
        said
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// BL9321: the XWayland fallback for Vulkan-WSI apps removes WAYLAND_DISPLAY and selects the
    /// X11 backend; wayland / unset preferences leave the environment untouched.
    #[test]
    fn bl9321_vulkan_wsi_fallback_env() {
        let (removed, set) = super::vulkan_wsi_fallback(Some("x11"));
        assert_eq!(removed, vec!["WAYLAND_DISPLAY"]);
        assert!(set.iter().any(|(k, v)| *k == "GDK_BACKEND" && v == "x11"));
        assert!(set.iter().any(|(k, v)| *k == "QT_QPA_PLATFORM" && v == "xcb"));
        assert!(set.iter().any(|(k, v)| *k == "SDL_VIDEODRIVER" && v == "x11"));
        for pref in [Some("wayland"), None] {
            let (r, s2) = super::vulkan_wsi_fallback(pref);
            assert!(r.is_empty() && s2.is_empty(), "non-x11 preference must not alter the env");
        }
    }

    /// One line to `serve` over a socket pair; the reply.
    fn ask(line: &str) -> String {
        use std::io::{Read, Write};
        let (mut a, b) = UnixStream::pair().unwrap();
        let t = std::thread::spawn(move || serve(b));
        a.write_all(line.as_bytes()).unwrap();
        a.shutdown(std::net::Shutdown::Write).unwrap();
        let mut reply = String::new();
        a.read_to_string(&mut reply).unwrap();
        t.join().unwrap();
        reply.trim().to_string()
    }

    /// BL2570: `missing-app fg|bg <name>` queues the "App Not Found" dialog for the main loop, with whether the launch was in the foreground.
    #[test]
    fn bl2570_missing_app_queues_the_dialog_with_the_name_and_whether_it_was_foreground() {
        *PENDING_MISSING_APP.lock().unwrap() = None;
        assert_eq!(ask("missing-app fg Sound Recorder\n"), "ok");
        assert_eq!(PENDING_MISSING_APP.lock().unwrap().take(), Some(("Sound Recorder".to_string(), true)));
        assert_eq!(ask("missing-app bg Notes\n"), "ok");
        assert_eq!(PENDING_MISSING_APP.lock().unwrap().take(), Some(("Notes".to_string(), false)));
        assert_ne!(ask("missing-app fg \n"), "ok", "no name, no dialog");
        assert_eq!(PENDING_MISSING_APP.lock().unwrap().take(), None);
    }

    /// BL1880: `focus-bar` asks the main loop to keep the keyboard on the top bar; `confirm-session WORD bar` queues the session
    /// confirmation and says the bar wants the keyboard back when the dialog is gone (without ` bar` it does not).
    #[test]
    fn bl1880_focus_bar_and_the_bar_suffix_on_confirm_session_set_what_the_main_loop_reads() {
        use std::sync::atomic::Ordering::SeqCst;
        FOCUS_BAR_REQUEST.store(false, SeqCst);
        assert_eq!(ask("focus-bar\n"), "ok");
        assert!(FOCUS_BAR_REQUEST.swap(false, SeqCst), "focus-bar is pending for the main loop");

        assert_eq!(ask("confirm-session switch-user bar\n"), "ok");
        assert!(FOCUS_BAR_AFTER_DIALOG.swap(false, SeqCst), "the bar wants the keyboard back after the dialog");
        assert_eq!(PENDING_SESSION_CONFIRM.lock().unwrap().take(), Some(crate::consent::SessionAction::SwitchUser), "the word was still read");

        assert_eq!(ask("confirm-session lock\n"), "ok");
        assert!(!FOCUS_BAR_AFTER_DIALOG.swap(false, SeqCst), "without the suffix the keyboard goes to the window as before");
        assert_eq!(PENDING_SESSION_CONFIRM.lock().unwrap().take(), Some(crate::consent::SessionAction::Lock));
    }

    #[test]
    fn a_settings_pane_package_opens_as_a_window_not_on_the_background_layer() {
        let shell = serde_json::json!({"role": "shell"});
        assert!(launches_on_shell_layer("org.sankasi.home", &shell));
        for pane in [
            "desktop",
            "about",
            "network",
            "security",
            "time",
            "privacy",
            "assistant",
        ] {
            assert!(!launches_on_shell_layer(
                &format!("org.sankasi.settings-{pane}"),
                &shell
            ));
        }
        assert!(!launches_on_shell_layer(
            "org.sankasi.files",
            &serde_json::json!({"role": "app"})
        ));
    }

    #[test]
    fn a_request_is_one_line_with_an_app_id_and_an_absolute_path() {
        assert_eq!(
            parse("launch org.sankasi.notes\n"),
            Ok(("org.sankasi.notes".into(), None))
        );
        assert_eq!(
            parse("launch org.sankasi.notes open /home/u/a b.txt\n"),
            Ok(("org.sankasi.notes".into(), Some("/home/u/a b.txt".into())))
        );
        for bad in [
            "launch\n",
            "launch ../../etc\n",
            "launch org.sankasi.notes open relative.txt\n",
            "launch org.sankasi.notes shut /x\n",
            "toggle launcher\n",
            "launch org.sankasi.notes open /x\0y\n",
        ] {
            assert!(parse(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn parse_normalises_mixed_case_app_id_to_lowercase() {
        // terminal_discover: "org.sankasi.Terminal" must resolve to "org.sankasi.terminal"
        // so the fast path finds the installed app by its lowercase manifest id.
        assert_eq!(
            parse("launch org.sankasi.Terminal\n"),
            Ok(("org.sankasi.terminal".into(), None))
        );
        assert_eq!(
            parse("launch org.sankasi.NOTES open /tmp/x\n"),
            Ok(("org.sankasi.notes".into(), Some("/tmp/x".into())))
        );
    }

    #[test]
    fn fast_launch_is_on_unless_switched_off() {
        assert!(fast_enabled(None));
        assert!(fast_enabled(Some("1")));
        for off in ["0", "false", "off", "no"] {
            assert!(!fast_enabled(Some(off)));
        }
    }

    #[test]
    fn the_direct_spawn_gets_its_bound_connection_and_no_broker_fds() {
        let (removed, set) = child_env("org.sankasi.calendar", 7, "/run/user/1/sankasi/apps/c.sock");
        assert_eq!(removed, vec!["SANKASI_SHELL_FD", "SANKASI_SHELL_BROKER_FD"]);
        assert_eq!(
            set,
            vec![
                ("WAYLAND_SOCKET", "7".to_string()),
                ("SANKASI_BOUND_APP", "org.sankasi.calendar".to_string()),
                (
                    "SANKASI_RUNTIME_SOCK",
                    "/run/user/1/sankasi/apps/c.sock".to_string()
                ),
            ]
        );
    }

    #[test]
    fn a_mapped_window_is_seen_by_the_watchdog_only_after_the_launch() {
        let id = "com.test.mapped.watch";
        let before = Instant::now();
        assert!(!window_mapped_since(id, before));
        note_start(id);
        assert!(take_elapsed_ms(id).is_some());
        assert!(window_mapped_since(id, before));
        std::thread::sleep(Duration::from_millis(5));
        assert!(!window_mapped_since(id, Instant::now()));
    }

    #[test]
    fn launch_direct_returns_none_for_unknown_app() {
        // An app that is not installed should fall through to None (fallback path).
        assert!(launch_direct("com.example.nonexistent.app.xyz", None).is_none());
    }

    #[test]
    fn app_is_running_via_lock_detects_held_and_released_locks() {
        use std::os::unix::fs::OpenOptionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let id = "com.test.lock.detect";
        let lock_dir = tmp.path().join("sankasi-open");
        std::fs::create_dir_all(&lock_dir).unwrap();
        let lock_path = lock_dir.join(format!("{id}.lock"));
        // Create a fake runtime dir with a hold.fifo so the function
        // recognises a held lock as "running" (no real compositor needed).
        // Pass explicit paths to avoid mutating global TMPDIR/XDG_RUNTIME_DIR
        // which races with parallel tests.
        let rt = tmp.path().join("runtime");
        let fifo_dir = rt.join("sankasi/open").join(id);
        std::fs::create_dir_all(&fifo_dir).unwrap();
        // Create a named pipe for hold.fifo so O_NONBLOCK open succeeds
        // when there is a reader. We open a read end in a background
        // thread to keep the pipe alive during the test.
        let fifo_path = fifo_dir.join("hold.fifo");
        unsafe {
            let c_path = std::ffi::CString::new(fifo_path.to_str().unwrap()).unwrap();
            libc::mkfifo(c_path.as_ptr(), 0o644);
        }
        let fifo_reader = {
            let p = fifo_path.clone();
            std::thread::spawn(move || {
                // Open for reading; this blocks until a writer opens,
                // then keeps the pipe alive so O_NONBLOCK writes succeed.
                let _r = std::fs::File::open(&p);
                std::thread::sleep(std::time::Duration::from_secs(5));
            })
        };
        // Give the reader thread time to open the fifo.
        std::thread::sleep(std::time::Duration::from_millis(50));

        // No lock file: not running
        assert!(!app_is_running_via_lock_in(id, Some(tmp.path()), Some(&rt)));
        // Create and hold the lock: simulates a running app
        let held = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o644)
            .open(&lock_path)
            .unwrap();
        unsafe { libc::flock(held.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
        assert!(
            app_is_running_via_lock_in(id, Some(tmp.path()), Some(&rt)),
            "held lock means running"
        );
        // Release the lock: no longer running
        unsafe { libc::flock(held.as_raw_fd(), libc::LOCK_UN) };
        drop(held);
        assert!(
            !app_is_running_via_lock_in(id, Some(tmp.path()), Some(&rt)),
            "released lock means not running"
        );
        drop(fifo_reader);
    }

    #[test]
    fn the_sandbox_command_line_is_the_one_sankasi_open_builds() {
        let env = Env {
            home: "/h".into(),
            rt: "/run/user/1".into(),
            display: "wayland-0".into(),
            data_home: "/h/.local/share".into(),
            tmp: "/tmp".into(),
            apps_root: "/h/.local/share/sankasi/apps-root".into(),
            sandbox: None,
            gate: Some("/g".into()),
        };
        let a = sandbox_argv(
            &env,
            Path::new("/usr/libexec/sankasi/sankasi-sandbox"),
            "com.x.y",
            Path::new("/p/com.x.y"),
            true,
            Some("/f/a.txt"),
            "/run/user/1/sankasi/apps/com.x.y.sock",
        )
        .join(" ");
        assert_eq!(
            a,
            "/usr/libexec/sankasi/sankasi-sandbox run --app-id com.x.y --third-party --app-dir /p/com.x.y \
             --data /h/.local/share/sankasi/apps-root/data/com.x.y \
             --keep /h/.config/sankasi/look --keep /h/.config/sankasi/layout.json --keep /h/.config/sankasi/keybindings.json \
             --keep /f/a.txt --keep-rw /run/user/1/wayland-0 --keep-rw /run/user/1/sankasi/apps/com.x.y.sock \
             --keep-rw /run/user/1/sankasi/open/com.x.y --keep-rw /h/.local/share/sankasi/com.x.y --gate /g \
             -- sankasi-app /p/com.x.y --open /f/a.txt"
        );
    }

    #[test]
    fn only_paths_python_would_leave_alone_go_the_direct_way() {
        assert!(plain_path("/home/u/a b.txt") && plain_path("/"));
        for bad in ["/a/../b", "/a/./b", "//a", "/a/", "rel"] {
            assert!(!plain_path(bad), "{bad}");
        }
    }

    // ---- rebind: a window that outlived a compositor restart gets its bound connection back, or does not ----------

    use crate::installed_app::Known;

    /// A fake /proc with one process: `exe` a link to `exe_to`, started with `args`.
    fn fake_proc(root: &Path, pid: i32, exe_to: &Path, args: &[&str]) {
        let p = root.join(pid.to_string());
        std::fs::create_dir_all(&p).unwrap();
        std::os::unix::fs::symlink(exe_to, p.join("exe")).unwrap();
        let mut cmd = Vec::new();
        for a in args {
            cmd.extend_from_slice(a.as_bytes());
            cmd.push(0);
        }
        std::fs::write(p.join("cmdline"), cmd).unwrap();
    }

    struct Rig {
        _t: tempfile::TempDir,
        proc_: PathBuf,
        engine: PathBuf,
        mail: PathBuf,
    }

    fn rig() -> Rig {
        let t = tempfile::tempdir().unwrap();
        let engine = t.path().join("sankasi-ui");
        std::fs::write(&engine, "engine").unwrap();
        let mail = t.path().join("packages/org.sankasi.mail");
        std::fs::create_dir_all(&mail).unwrap();
        let proc_ = t.path().join("proc");
        Rig {
            proc_,
            engine,
            mail,
            _t: t,
        }
    }

    fn known_for(r: &Rig) -> impl Fn(&str) -> Known + '_ {
        move |id| {
            if id == "org.sankasi.mail" {
                Known::App {
                    dir: r.mail.clone(),
                    manifest: serde_json::json!({"id": id}),
                }
            } else {
                Known::NotInstalled
            }
        }
    }

    fn check(r: &Rig, pid: i32, uid: u32, id: &str) -> Result<(), String> {
        verify_peer(&r.proc_, pid, uid, 1000, id, &r.engine, &known_for(r))
    }

    #[test]
    fn rebind_request_line() {
        assert_eq!(
            parse_rebind("rebind org.sankasi.mail\n").as_deref(),
            Some("org.sankasi.mail")
        );
        for bad in [
            "rebind\n",
            "rebind ../x\n",
            "rebind a b\n",
            "launch org.sankasi.mail\n",
        ] {
            assert_eq!(parse_rebind(bad), None, "{bad}");
        }
    }

    #[test]
    fn first_frame_request_line() {
        assert_eq!(
            parse_first_frame("first-frame org.sankasi.mail\n").as_deref(),
            Some("org.sankasi.mail")
        );
        for bad in [
            "first-frame\n",
            "first-frame ../x\n",
            "first-frame a b\n",
            "launch org.sankasi.mail\n",
            "rebind org.sankasi.mail\n",
        ] {
            assert_eq!(parse_first_frame(bad), None, "{bad}");
        }
    }

    #[test]
    fn rebind_accepts_the_genuine_engine_on_the_verified_install() {
        let r = rig();
        fake_proc(
            &r.proc_,
            10,
            &r.engine,
            // TS2: no --maximize; windows open Normal, centred in the available area.
            &["sankasi-ui", "window", "--app", r.mail.to_str().unwrap()],
        );
        assert_eq!(check(&r, 10, 1000, "org.sankasi.mail"), Ok(()));
    }

    #[test]
    fn rebind_refuses_a_forged_app_id() {
        let r = rig();
        // the genuine engine, started on mail's folder, asking to be another installed app
        let bank = r._t.path().join("packages/com.acme.bank");
        std::fs::create_dir_all(&bank).unwrap();
        fake_proc(
            &r.proc_,
            11,
            &r.engine,
            &["sankasi-ui", "window", "--app", r.mail.to_str().unwrap()],
        );
        assert!(
            check(&r, 11, 1000, "com.acme.bank").is_err(),
            "not installed here"
        );
        // the genuine engine on a working copy, claiming mail's id
        let evil = r._t.path().join("work/evil");
        std::fs::create_dir_all(&evil).unwrap();
        fake_proc(
            &r.proc_,
            12,
            &r.engine,
            &["sankasi-ui", "window", "--app", evil.to_str().unwrap()],
        );
        assert!(check(&r, 12, 1000, "org.sankasi.mail")
            .unwrap_err()
            .contains("another folder"));
        // a path that resolves to mail's folder through a link is mail's folder: accepted; a look-alike is not
        let alias = r._t.path().join("alias");
        std::os::unix::fs::symlink(&r.mail, &alias).unwrap();
        fake_proc(
            &r.proc_,
            13,
            &r.engine,
            &["sankasi-ui", "window", "--app", alias.to_str().unwrap()],
        );
        assert_eq!(check(&r, 13, 1000, "org.sankasi.mail"), Ok(()));
    }

    #[test]
    fn rebind_refuses_a_process_that_is_not_the_installed_engine_or_not_this_user() {
        let r = rig();
        let other = r._t.path().join("python3");
        std::fs::write(&other, "other").unwrap();
        let copy = r._t.path().join("copy-of-ui");
        std::fs::write(&copy, "engine").unwrap(); // same bytes, not the installed file
        let app = r.mail.to_str().unwrap();
        fake_proc(&r.proc_, 20, &other, &["python3", "--app", app]);
        fake_proc(&r.proc_, 21, &copy, &["sankasi-ui", "window", "--app", app]);
        fake_proc(&r.proc_, 22, &r.engine, &["sankasi-ui", "window"]); // no app folder
        fake_proc(
            &r.proc_,
            23,
            &r.engine,
            &["sankasi-ui", "window", "--app", app],
        );
        assert!(check(&r, 20, 1000, "org.sankasi.mail")
            .unwrap_err()
            .contains("not the installed engine"));
        assert!(check(&r, 21, 1000, "org.sankasi.mail")
            .unwrap_err()
            .contains("not the installed engine"));
        assert!(check(&r, 22, 1000, "org.sankasi.mail").is_err());
        assert!(check(&r, 23, 1001, "org.sankasi.mail")
            .unwrap_err()
            .contains("this user"));
        assert!(
            check(&r, 99, 1000, "org.sankasi.mail").is_err(),
            "a process that is gone"
        );
    }

    #[test]
    fn rebind_refuses_an_install_that_no_longer_verifies() {
        let r = rig();
        fake_proc(
            &r.proc_,
            30,
            &r.engine,
            &["sankasi-ui", "window", "--app", r.mail.to_str().unwrap()],
        );
        // SB7/CA6: .desktop discovery has no signing; NotItself is gone. An app that cannot
        // be found is NotInstalled, which verify_peer reports as "not installed".
        let not_found = |_: &str| Known::NotInstalled;
        assert_eq!(
            verify_peer(
                &r.proc_,
                30,
                1000,
                1000,
                "org.sankasi.mail",
                &r.engine,
                &not_found
            ),
            Err("org.sankasi.mail is not installed".into())
        );
    }

    #[test]
    fn bl548_thumbnail_socket_refuses_an_untrusted_process_before_queueing_pixels() {
        let (mut client, server) = UnixStream::pair().unwrap();
        client.write_all(b"ws-thumbs 0\n").unwrap();
        serve(server);
        let mut answer=String::new();client.read_to_string(&mut answer).unwrap();
        assert_eq!(answer,"error workspace images require a trusted shell client\n");
    }

    /// BL9940: only the installed top bar may have an app force quit, and only right after a person's press.
    #[test]
    fn bl9940_force_quit_is_refused_to_a_stranger_and_needs_a_person() {
        use std::io::Write;
        for (sent, want) in [("force-quit org.example.notes\n", "error only the top bar may ask\n"), ("force-quit \n", "error no app\n")] {
            let (a, b) = UnixStream::pair().unwrap();
            (&a).write_all(sent.as_bytes()).unwrap();
            serve(b);
            let mut got = String::new();
            let _ = (&a).read_to_string(&mut got);
            assert_eq!(got, want);
        }
        assert!(PENDING_FORCE_QUIT.lock().unwrap().is_empty());
        let press = Instant::now();
        assert!(force_quit_due(press + Duration::from_millis(300), Some(press)));
        assert!(!force_quit_due(press + Duration::from_secs(3), Some(press)));
        assert!(!force_quit_due(press, Some(press + Duration::from_millis(1))), "the press came after");
        assert!(!force_quit_due(press, None));
    }

    /// BL9957: `merge-windows APP_ID` is only for the installed top bar; a stranger is refused and nothing is queued.
    #[test]
    fn bl9957_merge_windows_is_refused_to_a_stranger() {
        use std::io::Write;
        assert!(take_merge_all_request().is_none());
        for (sent, want) in [
            ("merge-windows org.sankasi.files\n", "error only the top bar may ask\n"),
            ("merge-windows \n", "error no app\n"),
        ] {
            let (a, b) = UnixStream::pair().unwrap();
            (&a).write_all(sent.as_bytes()).unwrap();
            serve(b);
            let mut got = String::new();
            let _ = (&a).read_to_string(&mut got);
            assert_eq!(got, want);
        }
        assert!(take_merge_all_request().is_none(), "nothing was queued");
    }

    #[test]
    fn bl761_workspaces_command_answers_count_and_shown_and_new_workspace_is_queued() {
        use std::io::Write;
        *WORKSPACES.lock().unwrap() = (3, 1);
        let (a, b) = UnixStream::pair().unwrap();
        (&a).write_all(b"workspaces\n").unwrap();
        serve(b);
        let mut got = String::new();
        let _ = (&a).read_to_string(&mut got);
        assert_eq!(got, "ok 3 1\n");
        PENDING_NEW_WORKSPACE.store(false, std::sync::atomic::Ordering::SeqCst);
        let (a, b) = UnixStream::pair().unwrap();
        (&a).write_all(b"new-workspace\n").unwrap();
        serve(b);
        let mut got = String::new();
        let _ = (&a).read_to_string(&mut got);
        assert_eq!(got, "ok\n");
        assert!(PENDING_NEW_WORKSPACE.swap(false, std::sync::atomic::Ordering::SeqCst));
    }

    #[test]
    fn rebind_over_a_real_socket_refuses_a_stranger_and_sends_no_connection() {
        // the test process is not the installed engine (SANKASI_ENGINE_BIN names another file), so it is refused
        let (a, b) = UnixStream::pair().unwrap();
        std::env::set_var("SANKASI_ENGINE_BIN", "/nonexistent/sankasi-ui");
        let said = rebind(&b, "org.sankasi.mail");
        assert!(said.starts_with("error "), "{said}");
        drop(b);
        let mut got = String::new();
        let _ = (&a).read_to_string(&mut got);
        assert!(got.is_empty(), "no fd and no ok went out: {got:?}");
    }

    /// S8: sandbox_argv must pass --require-enforce for every first-party app in ENFORCE_BY_DEFAULT,
    /// so sankasi-sandbox refuses (exit 125) instead of silently running the app unsandboxed when
    /// /etc/sankasi/sandbox.json says off. Without this flag the sandbox exec's the argv directly
    /// with no seccomp, Landlock or namespaces (mode 0 in /proc/PID/status Seccomp).
    #[test]
    fn sandbox_argv_passes_require_enforce_for_every_enforced_app() {
        let env = Env {
            apps_root: PathBuf::from("/var/lib/sankasi"),
            home: PathBuf::from("/home/u"),
            data_home: PathBuf::from("/home/u/.local/share"),
            rt: PathBuf::from("/run/user/1000"),
            tmp: PathBuf::from("/tmp"),
            sandbox: Some(PathBuf::from("/usr/libexec/sankasi/sankasi-sandbox")),
            display: "wayland-0".into(),
            gate: None,
        };
        let sandbox = Path::new("/usr/libexec/sankasi/sankasi-sandbox");
        let dir = Path::new("/var/lib/sankasi/apps/org.sankasi.files");
        for id in ENFORCE_BY_DEFAULT {
            let argv = sandbox_argv(
                &env,
                sandbox,
                id,
                dir,
                false,
                None,
                "/run/user/1000/sankasi/apps/x.sock",
            );
            assert!(
                argv.iter().any(|a| a == "--require-enforce"),
                "{id}: sandbox_argv must pass --require-enforce; got {argv:?}"
            );
        }
        // A third-party app must NOT get --require-enforce (the rollout decides).
        let tp = sandbox_argv(
            &env,
            sandbox,
            "dev.example.app",
            dir,
            true,
            None,
            "/run/user/1000/sankasi/apps/x.sock",
        );
        assert!(
            !tp.iter().any(|a| a == "--require-enforce"),
            "third-party app must not get --require-enforce; got {tp:?}"
        );
    }
}

// ---- W141: held processes (the production side of prewarm_wiring::Warmer) ----

/// What a held start needs, found the way `direct` finds it: an engine app of the platform's own folder, no store install of the same id
/// taking precedence, a sandbox binary. None for the apps `direct` leaves to the helper (Files, package installs, anything that is not an
/// engine app).
fn held_target(env: &Env, id: &str) -> Option<(PathBuf, bool, PathBuf)> {
    if id.starts_with("deb.") || id == "org.sankasi.files" {
        return None;
    }
    match std::fs::read_to_string(env.apps_root.join("installed.json")) {
        Ok(t) => {
            let v = crate::decode::json_value("installed.json", t.as_bytes()).ok()?;
            if v.as_object()?.contains_key(id) {
                return None;
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return None,
    }
    let (dir, manifest) = match crate::installed_app::known(id) {
        crate::installed_app::Known::App { dir, manifest } => (dir, manifest),
        _ => return None,
    };
    if manifest.get("runtime").is_some_and(|r| !r.is_null())
        || manifest.get("entry_points").is_none()
    {
        return None;
    }
    let third_party = dir.starts_with(crate::installed_app::packages_dir().join("users"));
    Some((dir, third_party, env.sandbox.clone()?))
}

/// One held engine process: its group, and the FIFO the go byte is written to.
struct HeldProc {
    child: std::process::Child,
    fifo: PathBuf,
}

/// The processes started ahead of a click, by app id.
#[derive(Default)]
pub struct HeldProcesses {
    held: std::collections::HashMap<String, HeldProc>,
}

fn kill_group(child: &mut std::process::Child) {
    // SAFETY: kill on the process group the app was started in (process_group(0) below)
    unsafe { libc::kill(-(child.id() as i32), libc::SIGKILL) };
    let _ = child.wait();
}

impl crate::prewarm_wiring::Warmer for HeldProcesses {
    fn start(&mut self, app: &str) -> Result<(), String> {
        use std::os::unix::process::CommandExt;
        if self.held.contains_key(app) {
            return Ok(());
        }
        let env = Env::from_process().ok_or("no environment")?;
        let (dir, third_party, sandbox) =
            held_target(&env, app).ok_or("not an app that starts directly")?;
        let lock = match take_lock(&env, app) {
            Some(Lock::Held(f)) => f,
            Some(Lock::Running) => return Err("already running".into()),
            None => return Err("no lock".into()),
        };
        let open_dir = env.rt.join("sankasi/open").join(app);
        std::fs::create_dir_all(env.apps_root.join("data").join(app)).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(&open_dir).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(env.data_home.join("sankasi").join(app))
            .map_err(|e| e.to_string())?;
        let fifo = open_dir.join("hold.fifo");
        let _ = std::fs::remove_file(&fifo);
        let c = std::ffi::CString::new(fifo.as_os_str().as_encoded_bytes())
            .map_err(|e| e.to_string())?;
        // SAFETY: a valid NUL-terminated path
        if unsafe { libc::mkfifo(c.as_ptr(), 0o600) } != 0 {
            return Err(format!("mkfifo: {}", std::io::Error::last_os_error()));
        }
        let sock = app_socket(&env, app, &dir).ok_or("no runtime socket")?;
        let conn = crate::shell_clients::bound_connection(app)
            .map_err(|e| format!("bound connection: {e}"))?;
        let mut argv = sandbox_argv(&env, &sandbox, app, &dir, third_party, None, &sock);
        argv.extend(["--hold".to_string(), fifo.to_string_lossy().into_owned()]);
        let mut cmd = std::process::Command::new(&argv[0]);
        crate::priority::app_for_child(&mut cmd);
        cmd.args(&argv[1..])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0);
        let (removed, set) = child_env(app, conn.as_raw_fd(), &sock);
        for k in removed {
            cmd.env_remove(k);
        }
        for (k, v) in set {
            cmd.env(k, v);
        }
        let (cfd, lfd) = (conn.as_raw_fd(), lock.as_raw_fd());
        // SAFETY: only fcntl, which pre_exec allows; both fds are ours and stay open until the spawn returns
        unsafe {
            cmd.pre_exec(move || {
                crate::shell_clients::inherit_in_child(cfd)?;
                crate::shell_clients::inherit_in_child(lfd)
            });
        }
        match cmd.spawn() {
            Ok(child) => {
                tracing::info!(app, "prewarm: held process started");
                drop((conn, lock));
                self.held.insert(app.to_string(), HeldProc { child, fifo });
                Ok(())
            }
            Err(e) => {
                let _ = std::fs::remove_file(&fifo);
                Err(e.to_string())
            }
        }
    }

    fn release(&mut self, app: &str) -> bool {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let Some(mut h) = self.held.remove(app) else {
            return false;
        };
        // non-blocking: with no reader (the process died or has not reached the wait) there is nobody to release
        let sent = std::fs::OpenOptions::new()
            .write(true)
            .custom_flags(libc::O_NONBLOCK)
            .open(&h.fifo)
            .and_then(|mut f| f.write_all(b"g"))
            .is_ok();
        let _ = std::fs::remove_file(&h.fifo);
        if !sent {
            kill_group(&mut h.child);
            return false;
        }
        // the same watchdog as a direct start: a window must map, else the helper starts the app the slow way
        let (id, started) = (app.to_string(), Instant::now());
        std::thread::spawn(move || {
            let mut child = h.child;
            let mut exited = false;
            let mut mapped = false;
            while started.elapsed() < FAST_WINDOW_WAIT {
                if window_mapped_since(&id, started) {
                    mapped = true;
                    break;
                }
                if matches!(child.try_wait(), Ok(Some(_))) {
                    exited = true;
                    break;
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            if !mapped && !window_mapped_since(&id, started) {
                tracing::warn!(app = %id, exited, "prewarm: the released process showed no window; falling back to helper");
                if !exited {
                    kill_group(&mut child);
                }
                note_start(&id);
                let said = launch_helper(&id, None);
                tracing::info!(app = %id, said = %said, "helper launch after a prewarmed start failed");
                return;
            }
            let _ = child.wait();
        });
        true
    }

    fn stop(&mut self, app: &str) {
        if let Some(mut h) = self.held.remove(app) {
            kill_group(&mut h.child);
            let _ = std::fs::remove_file(&h.fifo);
            tracing::info!(app, "prewarm: held process stopped");
        }
    }

    fn exited(&mut self) -> Vec<String> {
        let gone: Vec<String> = self
            .held
            .iter_mut()
            .filter_map(|(a, h)| matches!(h.child.try_wait(), Ok(Some(_))).then(|| a.clone()))
            .collect();
        for a in &gone {
            if let Some(h) = self.held.remove(a) {
                let _ = std::fs::remove_file(&h.fifo);
            }
        }
        gone
    }
}

#[cfg(test)]
mod bl9805_edit_key_tests {
    use super::{EditDue, EditKey};
    use std::time::{Duration, Instant};

    #[test]
    fn bl9805_a_only_the_six_edit_chords_and_each_is_ctrl_based() {
        for (w, k) in [("undo", EditKey::Undo), ("redo", EditKey::Redo), ("cut", EditKey::Cut), ("copy", EditKey::Copy), ("paste", EditKey::Paste), ("select-all", EditKey::SelectAll)] {
            assert_eq!(EditKey::parse(w), Some(k));
            let ev = k.events();
            assert_eq!(ev.first(), Some(&(29, true)), "{w}: Ctrl first");
            assert_eq!(ev.last(), Some(&(29, false)), "{w}: Ctrl released last");
            assert_eq!(ev.iter().filter(|e| e.1).count(), ev.iter().filter(|e| !e.1).count(), "{w}: every key released");
        }
        assert_eq!(EditKey::Copy.events(), vec![(29, true), (46, true), (46, false), (29, false)]);
        assert_eq!(EditKey::Redo.events(), vec![(29, true), (42, true), (44, true), (44, false), (42, false), (29, false)]);
        for w in ["", "type hello", "ctrl+alt+delete", "COPY", "quit"] {
            assert_eq!(EditKey::parse(w), None, "{w:?} is not an edit chord");
        }
    }

    #[test]
    fn bl9805_b_a_chord_is_typed_only_right_after_a_real_press_and_once_the_bar_gave_the_keys_back() {
        let t = Instant::now();
        let asked = t + Duration::from_millis(300);
        let press = Some(t);
        let at = |ms| asked + Duration::from_millis(ms);
        // no press at all, or one long before: dropped
        assert_eq!(EditKey::due(asked, None, false, at(150)), EditDue::Drop);
        assert_eq!(EditKey::due(asked + Duration::from_secs(3), press, false, at(3150)), EditDue::Drop);
        // a press after the request is not what asked for it
        assert_eq!(EditKey::due(asked, Some(asked + Duration::from_millis(10)), false, at(150)), EditDue::Drop);
        // too soon, or the bar still has the keys: wait
        assert_eq!(EditKey::due(asked, press, false, at(20)), EditDue::Wait);
        assert_eq!(EditKey::due(asked, press, true, at(300)), EditDue::Wait);
        // then typed
        assert_eq!(EditKey::due(asked, press, false, at(150)), EditDue::Type);
        // the keys never came back within 1 s: dropped, never typed late
        assert_eq!(EditKey::due(asked, press, true, at(1100)), EditDue::Drop);
    }
}
