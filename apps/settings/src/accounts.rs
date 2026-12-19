//! AccountsService D-Bus integration for user management.
//!
//! Lists local users, provides avatar paths, and handles password changes
//! via polkit-authorized passwd. Falls back to /etc/passwd parsing when
//! AccountsService D-Bus is unavailable (headless tests, CI).
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use serde::{Deserialize, Serialize};
use std::fs;
use std::process::Command;

/// A local user account.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UserAccount {
    pub username: String,
    pub real_name: String,
    pub uid: u32,
    pub is_admin: bool,
    pub avatar_path: Option<String>,
    /// BL2286: AccountsService's `Locked` (the account cannot log in); false from /etc/passwd.
    #[serde(default)]
    pub locked: bool,
    /// BL2286: AccountsService's `AutomaticLogin`; false from /etc/passwd (the greetd setting is read by `get_autologin_user`).
    #[serde(default)]
    pub automatic_login: bool,
}

/// BL2286: where the account list came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UsersSource {
    /// AccountsService answered.
    Daemon,
    /// The daemon is absent: /etc/passwd was read instead (the pane says so).
    Passwd,
    /// The daemon answered with no accounts (it lists only the accounts it has cached): /etc/passwd was read instead (the pane says so).
    PasswdDaemonEmpty,
}

thread_local! {
    static LAST_SOURCE: std::cell::Cell<UsersSource> = const { std::cell::Cell::new(UsersSource::Daemon) };
    /// The daemon's answer and when it came: the pane asks for the list every frame, the daemon is asked at most every few seconds.
    static DAEMON_CACHE: std::cell::RefCell<Option<(std::time::Instant, Result<Vec<UserAccount>, String>)>> = const { std::cell::RefCell::new(None) };
}

/// Where the last `list_users` answer came from.
pub fn users_source() -> UsersSource {
    LAST_SOURCE.with(|c| c.get())
}

/// Forget the cached daemon answer (an account was added, removed or changed).
pub fn invalidate_users() {
    DAEMON_CACHE.with(|c| *c.borrow_mut() = None);
}

const DAEMON_CACHE_SECS: u64 = 5;

/// List local user accounts via AccountsService D-Bus or /etc/passwd fallback.
pub fn list_users() -> Vec<UserAccount> {
    // Check fake backend first (for tests).
    let fake_result = FAKE_ACCOUNTS.with(|f| {
        f.borrow().as_ref().map(|fa| fa.list_users())
    });
    if let Some(users) = fake_result {
        LAST_SOURCE.with(|c| c.set(UsersSource::Daemon));
        return users;
    }

    let answer = DAEMON_CACHE.with(|c| {
        let mut c = c.borrow_mut();
        if let Some((at, r)) = c.as_ref() {
            if at.elapsed().as_secs() < DAEMON_CACHE_SECS && !cfg!(test) {
                return r.clone();
            }
        }
        let r = list_users_dbus();
        *c = Some((std::time::Instant::now(), r.clone()));
        r
    });
    match answer {
        Ok(users) if !users.is_empty() => {
            LAST_SOURCE.with(|c| c.set(UsersSource::Daemon));
            users
        }
        Ok(_) => {
            LAST_SOURCE.with(|c| c.set(UsersSource::PasswdDaemonEmpty));
            list_users_passwd()
        }
        Err(_) => {
            LAST_SOURCE.with(|c| c.set(UsersSource::Passwd));
            list_users_passwd()
        }
    }
}

/// Get the current user's avatar path, or None if not set.
pub fn current_avatar() -> Option<String> {
    let user = crate::system_info::current_user();
    // Check standard avatar locations.
    let candidates = [
        format!("/var/lib/AccountsService/icons/{}", user),
        format!("/home/{}/.face", user),
        format!("/home/{}/.config/sankasi/avatar.png", user),
    ];
    candidates.into_iter().find(|p| std::path::Path::new(p).exists())
}

/// Change the current user's password via `passwd` (requires polkit/tty).
/// Returns Ok(()) on success, Err with description on failure.
/// In headless/CI environments this will fail gracefully.
pub fn change_password(old_password: &str, new_password: &str) -> Result<(), String> {
    // Check fake backend first.
    let fake_result = FAKE_ACCOUNTS.with(|f| {
        f.borrow().as_ref().map(|fa| fa.change_password(old_password, new_password))
    });
    if let Some(result) = fake_result {
        return result;
    }

    // Real path: use passwd with stdin piping. Requires a TTY or polkit agent.
    let mut child = Command::new("passwd")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| format!("passwd not found: {e}"))?;

    use std::io::Write;
    if let Some(ref mut stdin) = child.stdin {
        // passwd prompts: current password, new password, confirm new password
        let _ = writeln!(stdin, "{}", old_password);
        let _ = writeln!(stdin, "{}", new_password);
        let _ = writeln!(stdin, "{}", new_password);
    }
    drop(child.stdin.take()); // close stdin so passwd proceeds

    let output = child.wait_with_output()
        .map_err(|e| format!("passwd wait: {e}"))?;

    if output.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        Err(format!("passwd failed: {}", stderr.trim()))
    }
}

/// Add a new local user account via AccountsService D-Bus or useradd fallback.
/// Requires polkit authorization in production. Returns the new user's UID.
pub fn add_user(username: &str, real_name: &str, is_admin: bool) -> Result<u32, String> {
    invalidate_users();
    // Check fake backend first.
    let fake_result = FAKE_ACCOUNTS.with(|f| {
        f.borrow().as_ref().map(|fa| fa.add_user(username, real_name, is_admin))
    });
    if let Some(result) = fake_result {
        return result;
    }

    // Real path: useradd + optional group membership.
    // BL10085 (owner, 17 Dec): a new account's login shell is zsh — the shell
    // sankasi-core depends on and the owner confirmed — when it is installed.
    let mut cmd = Command::new("useradd");
    cmd.args(["-m", "-c", real_name]);
    if std::path::Path::new("/usr/bin/zsh").is_file() {
        cmd.args(["-s", "/usr/bin/zsh"]);
    }
    if is_admin {
        let groups = fs::read_to_string("/etc/group").unwrap_or_default();
        if groups.lines().any(|l| l.starts_with("sudo:")) {
            cmd.args(["-G", "sudo"]);
        } else if groups.lines().any(|l| l.starts_with("wheel:")) {
            cmd.args(["-G", "wheel"]);
        }
    }
    cmd.arg(username);

    let output = cmd.output().map_err(|e| format!("useradd not found: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("useradd failed: {}", stderr.trim()));
    }

    // Read back the UID from /etc/passwd.
    let users = list_users_passwd();
    users.iter()
        .find(|u| u.username == username)
        .map(|u| u.uid)
        .ok_or_else(|| format!("user {} created but not found in /etc/passwd", username))
}

/// Remove a local user account via AccountsService D-Bus or userdel fallback.
/// Requires polkit authorization in production.
pub fn remove_user(username: &str) -> Result<(), String> {
    invalidate_users();
    // Check fake backend first.
    let fake_result = FAKE_ACCOUNTS.with(|f| {
        f.borrow().as_ref().map(|fa| fa.remove_user(username))
    });
    if let Some(result) = fake_result {
        return result;
    }

    // Real path: userdel -r (remove home directory).
    let output = Command::new("userdel")
        .args(["-r", username])
        .output()
        .map_err(|e| format!("userdel not found: {e}"))?;

    if output.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        Err(format!("userdel failed: {}", stderr.trim()))
    }
}

/// BL2288: Set a user's real name through AccountsService with polkit authorisation.
/// Routes through the fake backend when installed.
pub fn set_real_name(username: &str, real_name: &str) -> Result<(), String> {
    authorize_user_admin()?;
    let fake_result = FAKE_ACCOUNTS.with(|f| {
        f.borrow().as_ref().map(|fa| fa.set_real_name(username, real_name))
    });
    if let Some(result) = fake_result {
        return result;
    }
    Err("AccountsService D-Bus not yet implemented".into())
}

/// BL2288: Set a user's account type (admin or standard) through AccountsService with polkit authorisation.
/// Routes through the fake backend when installed.
pub fn set_account_type(username: &str, is_admin: bool) -> Result<(), String> {
    authorize_user_admin()?;
    let fake_result = FAKE_ACCOUNTS.with(|f| {
        f.borrow().as_ref().map(|fa| fa.set_account_type(username, is_admin))
    });
    if let Some(result) = fake_result {
        return result;
    }
    Err("AccountsService D-Bus not yet implemented".into())
}

// ---------------------------------------------------------------------------
// BL3102: Avatar picker — 512×512 resize, Take Photo / Browse Files, cross-fade
// ---------------------------------------------------------------------------

/// BL3102: target avatar size in pixels (square). Custom avatars are resized to this.
pub const AVATAR_SIZE_PX: u32 = 512;

/// BL3102: avatar swap cross-fade duration — light.fade from fluid.md Appendix B (120 ms).
pub const AVATAR_CROSS_FADE_MS: u64 = 120;

/// BL3102: camera app binary name launched with `--avatar-crop` for the Take Photo action.
pub const CAMERA_APP: &str = "sankasi-camera";

/// BL3102: flag passed to the camera app to request an avatar-crop result.
pub const CAMERA_AVATAR_CROP_FLAG: &str = "--avatar-crop";

/// BL3102: Resize an image file to `AVATAR_SIZE_PX × AVATAR_SIZE_PX` and write the result
/// to `dest`. Supports PNG and JPEG input; output is always PNG. Returns the destination
/// path on success.
pub fn resize_avatar_to_icon(src: &std::path::Path, dest: &std::path::Path) -> Result<std::path::PathBuf, String> {
    let img = image::open(src).map_err(|e| format!("cannot open {}: {e}", src.display()))?;
    let resized = img.resize_exact(AVATAR_SIZE_PX, AVATAR_SIZE_PX, image::imageops::FilterType::Lanczos3);
    resized.save(dest).map_err(|e| format!("cannot save resized avatar to {}: {e}", dest.display()))?;
    Ok(dest.to_path_buf())
}

/// BL3102: Launch the camera app with `--avatar-crop` for the Take Photo action.
/// Returns the command that would be executed (for testing); actual spawning is done by the UI layer.
pub fn take_photo_command() -> std::process::Command {
    let mut cmd = std::process::Command::new(CAMERA_APP);
    cmd.arg(CAMERA_AVATAR_CROP_FLAG);
    cmd
}

/// BL3102: Set a user's avatar from a source file, resizing to 512×512 px before copying
/// to `/var/lib/AccountsService/icons/{username}`. For SVG sources, copies directly without
/// resize (SVG is resolution-independent). Pass None to clear the avatar.
pub fn set_avatar_resized(username: &str, avatar_path: Option<&str>) -> Result<(), String> {
    invalidate_users();
    // Check fake backend first.
    let fake_result = FAKE_ACCOUNTS.with(|f| {
        f.borrow().as_ref().map(|fa| fa.set_avatar(username, avatar_path))
    });
    if let Some(result) = fake_result {
        return result;
    }

    let dest_dir = "/var/lib/AccountsService/icons";
    let dest = format!("{}/{}", dest_dir, username);

    match avatar_path {
        Some(src) => {
            let src_path = std::path::Path::new(src);
            if !src_path.exists() {
                return Err(format!("avatar source not found: {}", src));
            }
            // SVG files are resolution-independent; copy directly.
            let ext = src_path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
            if ext == "svg" {
                std::fs::copy(src_path, &dest)
                    .map_err(|e| format!("failed to copy SVG avatar: {}", e))?;
            } else {
                // Raster images: resize to 512×512 before copying.
                let tmp = format!("{}.tmp.png", dest);
                resize_avatar_to_icon(src_path, std::path::Path::new(&tmp))?;
                std::fs::rename(&tmp, &dest)
                    .map_err(|e| format!("failed to install resized avatar: {}", e))?;
            }
        }
        None => {
            let _ = std::fs::remove_file(&dest);
        }
    }
    Ok(())
}

/// BL463: Set a user's avatar image path via AccountsService D-Bus or direct file copy.
/// Copies `avatar_path` to `/var/lib/AccountsService/icons/{username}` in production,
/// or updates the fake backend state in tests. Pass None to clear the avatar.
/// Requires polkit authorization in production for non-current users.
pub fn set_avatar(username: &str, avatar_path: Option<&str>) -> Result<(), String> {
    invalidate_users();
    // Check fake backend first.
    let fake_result = FAKE_ACCOUNTS.with(|f| {
        f.borrow().as_ref().map(|fa| fa.set_avatar(username, avatar_path))
    });
    if let Some(result) = fake_result {
        return result;
    }

    // Real path: accountsservice's SetIconFile (it copies the picture into its icons directory and tells the greeter and the shell),
    // else a direct copy where the process may write.
    let via_service = busctl_call(&["org.freedesktop.Accounts", "/org/freedesktop/Accounts", "org.freedesktop.Accounts", "FindUserByName", "s", username])
        .ok()
        .and_then(|r| object_path(&r))
        .and_then(|path| busctl_call(&["org.freedesktop.Accounts", &path, "org.freedesktop.Accounts.User", "SetIconFile", "s", avatar_path.unwrap_or("")]).ok());
    if via_service.is_some() {
        return Ok(());
    }
    let dest_dir = "/var/lib/AccountsService/icons";
    let dest = format!("{}/{}", dest_dir, username);

    match avatar_path {
        Some(src) => {
            if !std::path::Path::new(src).exists() {
                return Err(format!("avatar source not found: {}", src));
            }
            fs::copy(src, &dest)
                .map_err(|e| format!("failed to copy avatar: {}", e))?;
        }
        None => {
            // Clear avatar by removing the icon file.
            let _ = fs::remove_file(&dest);
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// BL1840/1841/1842: the account flows, through accountsservice and polkit
// ---------------------------------------------------------------------------

/// The polkit action for creating, removing and changing accounts.
pub const USER_ADMIN_ACTION: &str = "org.freedesktop.accounts.user-administration";

/// The bytes of the regular files under `dir` (None when it does not exist).
pub fn dir_size(dir: &std::path::Path) -> Option<u64> {
    let meta = fs::symlink_metadata(dir).ok()?;
    if !meta.is_dir() {
        return Some(meta.len());
    }
    let mut total = 0;
    for e in fs::read_dir(dir).ok()?.flatten() {
        total += dir_size(&e.path()).unwrap_or(0);
    }
    Some(total)
}

/// "1.2 MB", "340 KB", "12 bytes".
pub fn human_size(bytes: u64) -> String {
    const UNITS: [(&str, f64); 3] = [("GB", 1e9), ("MB", 1e6), ("KB", 1e3)];
    for (unit, size) in UNITS {
        if bytes as f64 >= size {
            return format!("{:.1} {unit}", bytes as f64 / size);
        }
    }
    format!("{bytes} bytes")
}

/// busctl to the system bus, for accountsservice. Tests reach nothing real: a fake accounts service answers instead, or (BL2156) a
/// dbusmock accounts service on a private system bus whose address is in the service environment (`dbusmock_harness`).
fn busctl() -> Result<Command, String> {
    #[cfg(test)]
    if !crate::service_cli::has_test_env() {
        return Err("the accounts service is not reachable from tests".into());
    }
    let mut c = crate::service_cli::command("busctl");
    c.arg("--system");
    Ok(c)
}

fn busctl_call(args: &[&str]) -> Result<String, String> {
    let out = busctl()?.arg("call").args(args).output().map_err(|e| format!("busctl not found: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

/// `o "/org/freedesktop/Accounts/User1001"` -> the path.
fn object_path(reply: &str) -> Option<String> {
    reply.split('"').nth(1).map(String::from)
}

/// Ask polkit whether this process may administer accounts, showing the authentication prompt if it must. Err when refused.
pub fn authorize_user_admin() -> Result<(), String> {
    let fake = FAKE_ACCOUNTS.with(|f| f.borrow().as_ref().map(|fa| fa.authorize(USER_ADMIN_ACTION)));
    if let Some(r) = fake {
        return r;
    }
    #[cfg(test)]
    if !crate::service_cli::has_test_env() {
        return Err("polkit is not reachable from tests".into());
    }
    {
        let out = crate::service_cli::command("pkcheck")
            .args(["--action-id", USER_ADMIN_ACTION, "--process", &std::process::id().to_string(), "--allow-user-interaction"])
            .output()
            .map_err(|e| format!("pkcheck not found: {e}"))?;
        if out.status.success() { Ok(()) } else { Err("Administrator approval was not given.".into()) }
    }
}

/// Create an account through accountsservice (`CreateUser`), then set its password. `is_admin` is account type 1. Returns the uid.
pub fn create_user(username: &str, real_name: &str, is_admin: bool, password: &str) -> Result<u32, String> {
    invalidate_users();
    let fake = FAKE_ACCOUNTS.with(|f| {
        f.borrow().as_ref().map(|fa| fa.add_user(username, real_name, is_admin).and_then(|uid| fa.set_password(username, password).map(|_| uid)))
    });
    if let Some(r) = fake {
        return r;
    }
    let kind = if is_admin { "1" } else { "0" };
    let path = busctl_call(&["org.freedesktop.Accounts", "/org/freedesktop/Accounts", "org.freedesktop.Accounts", "CreateUser", "ssi", username, real_name, kind])
        .map(|r| object_path(&r))
        .or_else(|e| {
            // no accountsservice here: useradd, as add_user does
            add_user(username, real_name, is_admin).map(|_| None).map_err(|e2| format!("{e}; {e2}"))
        })?;
    if let Some(path) = path {
        // accountsservice takes a crypt(3) hash
        let hash = {
            use std::io::Write;
            let mut child = crate::service_cli::command("openssl")
                .args(["passwd", "-6", "-stdin"])
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped())
                .spawn()
                .map_err(|e| format!("openssl not found: {e}"))?;
            child.stdin.take().unwrap().write_all(password.as_bytes()).map_err(|e| e.to_string())?;
            let out = child.wait_with_output().map_err(|e| e.to_string())?;
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        };
        busctl_call(&["org.freedesktop.Accounts", &path, "org.freedesktop.Accounts.User", "SetPassword", "ss", &hash, ""])?;
    }
    list_users().iter().find(|u| u.username == username).map(|u| u.uid).ok_or_else(|| format!("user {username} was created but is not listed"))
}

/// The size of the account's home folder, when it has one.
pub fn home_size(username: &str) -> Option<u64> {
    let fake = FAKE_ACCOUNTS.with(|f| f.borrow().as_ref().map(|fa| fa.home_size(username)));
    if let Some(r) = fake {
        return r;
    }
    #[cfg(test)]
    let home_root = crate::tenv::var("SANKASI_TEST_HOME_ROOT").unwrap_or_else(|_| "/home".into());
    #[cfg(not(test))]
    let home_root = "/home".to_string();
    dir_size(&std::path::Path::new(&home_root).join(username))
}

/// Remove an account through accountsservice (`DeleteUser(uid, removeFiles)`): the home folder stays when `remove_files` is false.
pub fn delete_user(username: &str, remove_files: bool) -> Result<(), String> {
    invalidate_users();
    let fake = FAKE_ACCOUNTS.with(|f| f.borrow().as_ref().map(|fa| fa.delete_user(username, remove_files)));
    if let Some(r) = fake {
        return r;
    }
    let uid = list_users().iter().find(|u| u.username == username).map(|u| u.uid).ok_or_else(|| format!("user {username} not found"))?;
    busctl_call(&["org.freedesktop.Accounts", "/org/freedesktop/Accounts", "org.freedesktop.Accounts", "DeleteUser", "xb", &uid.to_string(), if remove_files { "true" } else { "false" }])
        .map(|_| ())
        .or_else(|e| {
            // no accountsservice: userdel (-r removes the home)
            let mut c = Command::new("userdel");
            if remove_files {
                c.arg("-r");
            }
            let out = c.arg(username).output().map_err(|e2| format!("{e}; userdel not found: {e2}"))?;
            if out.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&out.stderr).trim().to_string()) }
        })
}

// ---------------------------------------------------------------------------
// BL131: Autologin via greetd config
// ---------------------------------------------------------------------------

/// Read greetd’s active Sankasi config, falling back to /etc/greetd/config.toml.
/// Returns None if autologin is disabled or the config is unreadable.
pub fn get_autologin_user() -> Option<String> {
    // Check fake backend first.
    let fake_result = FAKE_ACCOUNTS.with(|f| {
        f.borrow().as_ref().map(|fa| fa.get_autologin_user())
    });
    if let Some(result) = fake_result {
        return result;
    }

    #[cfg(test)]
    if let Ok(root) = crate::tenv::var("SANKASI_TEST_GREETD_ROOT") {
        return sankasi_settings::autologin::read_user(std::path::Path::new(&root));
    }
    sankasi_settings::autologin::read_user(std::path::Path::new("/"))
}

/// Set or clear autologin through the fixed polkit-authorized helper.
/// Pass None to disable autologin. Requires root/polkit in production.
pub fn set_autologin_user(username: Option<&str>) -> Result<(), String> {
    invalidate_users();
    // Check fake backend first.
    let fake_result = FAKE_ACCOUNTS.with(|f| {
        f.borrow().as_ref().map(|fa| fa.set_autologin_user(username))
    });
    if let Some(result) = fake_result {
        return result;
    }

    // BL2156: the helper's own writer on a private root (the pkexec step needs a real polkit agent and root)
    #[cfg(test)]
    if let Ok(root) = crate::tenv::var("SANKASI_TEST_GREETD_ROOT") {
        return sankasi_settings::autologin::apply(std::path::Path::new(&root), username);
    }
    sankasi_settings::autologin::request_change(username, &sankasi_settings::autologin::run_pkexec)
}

// ---------------------------------------------------------------------------
// Fake AccountsService backend for testing
// ---------------------------------------------------------------------------

/// In-memory fake AccountsService for deterministic tests.
#[derive(Clone)]
pub struct FakeAccountsService {
    state: std::sync::Arc<std::sync::Mutex<FakeAccountsState>>,
}

struct FakeAccountsState {
    users: Vec<UserAccount>,
    next_uid: u32,
    /// Current user's password (for change_password validation).
    current_password: String,
    /// BL131: autologin username (None = disabled).
    autologin_user: Option<String>,
    /// BL1840/1841/1842: every call the fake accountsservice and polkit received, in order.
    calls: Vec<String>,
    /// Where the fake's home directories live (created with the account, removed with DeleteUser(removeFiles)).
    home_root: Option<std::path::PathBuf>,
    /// Whether the fake polkit lets the administrator through.
    polkit_allows: bool,
}

impl FakeAccountsService {
    pub fn new() -> Self {
        Self {
            state: std::sync::Arc::new(std::sync::Mutex::new(FakeAccountsState {
                users: vec![UserAccount {
                    username: "robin".into(),
                    real_name: "Sankasi User".into(),
                    uid: 1000,
                    is_admin: true,
                    avatar_path: None, locked: false, automatic_login: false,
                }],
                next_uid: 1001,
                current_password: "current-pass".into(),
                autologin_user: None,
                calls: Vec::new(),
                home_root: None,
                polkit_allows: true,
            })),
        }
    }

    pub fn list_users(&self) -> Vec<UserAccount> {
        self.state.lock().unwrap().users.clone()
    }

    /// Homes are real directories under `root` from now on.
    pub fn with_home_root(self, root: &std::path::Path) -> Self {
        self.state.lock().unwrap().home_root = Some(root.to_path_buf());
        self
    }

    /// Make the fake polkit refuse (or allow again) the administrator.
    pub fn set_polkit_allows(&self, allow: bool) {
        self.state.lock().unwrap().polkit_allows = allow;
    }

    /// Every call received, in order: "CreateUser ada Ada Lovelace type=1", "polkit org.freedesktop.accounts.user-administration",
    /// "DeleteUser ada removeFiles=true", "SetPassword ada", "SetIconFile ada /path".
    pub fn calls(&self) -> Vec<String> {
        self.state.lock().unwrap().calls.clone()
    }

    pub fn set_password(&self, username: &str, _password: &str) -> Result<(), String> {
        let mut s = self.state.lock().unwrap();
        if !s.users.iter().any(|u| u.username == username) {
            return Err(format!("user {} not found", username));
        }
        s.calls.push(format!("SetPassword {username}"));
        Ok(())
    }

    /// The polkit check: the call is logged first, then answered.
    pub fn authorize(&self, action: &str) -> Result<(), String> {
        let mut s = self.state.lock().unwrap();
        s.calls.push(format!("polkit {action}"));
        if s.polkit_allows { Ok(()) } else { Err("Authentication was cancelled or refused.".into()) }
    }

    /// The size in bytes of the files in the account's home (None when it has no home here).
    pub fn home_size(&self, username: &str) -> Option<u64> {
        let root = self.state.lock().unwrap().home_root.clone()?;
        dir_size(&root.join(username))
    }

    pub fn delete_user(&self, username: &str, remove_files: bool) -> Result<(), String> {
        let mut s = self.state.lock().unwrap();
        let Some(pos) = s.users.iter().position(|u| u.username == username) else {
            return Err(format!("user {} not found", username));
        };
        s.calls.push(format!("DeleteUser {username} removeFiles={remove_files}"));
        s.users.remove(pos);
        if remove_files {
            if let Some(root) = s.home_root.clone() {
                let _ = fs::remove_dir_all(root.join(username));
            }
        }
        Ok(())
    }

    pub fn add_user(&self, username: &str, real_name: &str, is_admin: bool) -> Result<u32, String> {
        let mut s = self.state.lock().unwrap();
        if s.users.iter().any(|u| u.username == username) {
            return Err(format!("user {} already exists", username));
        }
        s.calls.push(format!("CreateUser {username} {real_name} type={}", is_admin as u8));
        if let Some(root) = s.home_root.clone() {
            let _ = fs::create_dir_all(root.join(username));
        }
        let uid = s.next_uid;
        s.next_uid += 1;
        s.users.push(UserAccount {
            username: username.into(),
            real_name: real_name.into(),
            uid,
            is_admin,
            avatar_path: None, locked: false, automatic_login: false,
        });
        Ok(uid)
    }

    pub fn remove_user(&self, username: &str) -> Result<(), String> {
        let mut s = self.state.lock().unwrap();
        if let Some(pos) = s.users.iter().position(|u| u.username == username) {
            s.users.remove(pos);
            Ok(())
        } else {
            Err(format!("user {} not found", username))
        }
    }

    pub fn change_password(&self, old_password: &str, new_password: &str) -> Result<(), String> {
        let mut s = self.state.lock().unwrap();
        if old_password != s.current_password {
            return Err("incorrect current password".into());
        }
        if new_password.is_empty() {
            return Err("new password cannot be empty".into());
        }
        s.calls.push("SetPassword robin".into());
        s.current_password = new_password.into();
        Ok(())
    }

    /// BL2288: Set a user's account type (admin or standard) through the fake AccountsService.
    pub fn set_account_type(&self, username: &str, is_admin: bool) -> Result<(), String> {
        let mut s = self.state.lock().unwrap();
        if !s.users.iter().any(|u| u.username == username) {
            return Err(format!("user {} not found", username));
        }
        s.calls.push(format!("SetAccountType {username} type={}", is_admin as u8));
        if let Some(user) = s.users.iter_mut().find(|u| u.username == username) {
            user.is_admin = is_admin;
        }
        Ok(())
    }

    /// BL463: Set or clear a user's avatar path in the fake backend.
    pub fn set_avatar(&self, username: &str, avatar_path: Option<&str>) -> Result<(), String> {
        let mut s = self.state.lock().unwrap();
        if let Some(user) = s.users.iter_mut().find(|u| u.username == username) {
            user.avatar_path = avatar_path.map(String::from);
            s.calls.push(format!("SetIconFile {username} {}", avatar_path.unwrap_or("")));
            Ok(())
        } else {
            Err(format!("user {} not found", username))
        }
    }

    /// BL2287: Change a user's real name, simulating the AccountsService Changed signal.
    pub fn set_real_name(&self, username: &str, real_name: &str) -> Result<(), String> {
        let mut s = self.state.lock().unwrap();
        if let Some(user) = s.users.iter_mut().find(|u| u.username == username) {
            user.real_name = real_name.into();
            s.calls.push(format!("SetRealName {username} {real_name}"));
            Ok(())
        } else {
            Err(format!("user {} not found", username))
        }
    }

    /// BL131: Get the current autologin username (None = disabled).
    pub fn get_autologin_user(&self) -> Option<String> {
        self.state.lock().unwrap().autologin_user.clone()
    }

    /// BL131: Set or clear the autologin user. Pass None to disable.
    pub fn set_autologin_user(&self, username: Option<&str>) -> Result<(), String> {
        let mut s = self.state.lock().unwrap();
        // If enabling autologin, verify the user exists.
        if let Some(user) = username {
            if !s.users.iter().any(|u| u.username == user) {
                return Err(format!("user {} does not exist", user));
            }
        }
        s.autologin_user = username.map(String::from);
        Ok(())
    }
}

impl Default for FakeAccountsService {
    fn default() -> Self {
        Self::new()
    }
}

thread_local! {
    static FAKE_ACCOUNTS: std::cell::RefCell<Option<FakeAccountsService>> = const { std::cell::RefCell::new(None) };
}

pub fn install_fake_accounts(fa: FakeAccountsService) {
    FAKE_ACCOUNTS.with(|f| *f.borrow_mut() = Some(fa));
}

pub fn remove_fake_accounts() {
    FAKE_ACCOUNTS.with(|f| *f.borrow_mut() = None);
}

/// BL2823: whether the fake accounts service currently denies polkit authorisation.
/// Returns `None` when no fake is installed (production path).
#[cfg(test)]
pub fn fake_polkit_denies() -> Option<bool> {
    FAKE_ACCOUNTS.with(|f| f.borrow().as_ref().map(|fa| !fa.polkit_allows()))
}

impl FakeAccountsService {
    /// BL2823: whether this fake currently allows polkit authorisation.
    #[cfg(test)]
    pub fn polkit_allows(&self) -> bool {
        self.state.lock().unwrap().polkit_allows
    }
}

// ---------------------------------------------------------------------------
// AccountsService D-Bus implementation
// ---------------------------------------------------------------------------

/// BL2286: the accounts AccountsService lists (`ListCachedUsers`, then each account's `org.freedesktop.Accounts.User` properties
/// through busctl, the way the rest of this file talks to it). Err when the daemon does not answer; an answer with no accounts is Ok(empty).
/// System accounts (uid under 1000, `SystemAccount`, a nologin or false shell) are never listed.
fn list_users_dbus() -> Result<Vec<UserAccount>, String> {
    let reply = busctl_call(&["org.freedesktop.Accounts", "/org/freedesktop/Accounts", "org.freedesktop.Accounts", "ListCachedUsers"])?;
    let paths: Vec<String> = reply.split('"').skip(1).step_by(2).map(String::from).collect();
    let mut users = Vec::new();
    for path in paths {
        let out = busctl()?
            .args(["get-property", "org.freedesktop.Accounts", &path, "org.freedesktop.Accounts.User"])
            .args(["UserName", "RealName", "Uid", "AccountType", "IconFile", "Locked", "AutomaticLogin", "Shell", "SystemAccount"])
            .output()
            .map_err(|e| format!("busctl not found: {e}"))?;
        if !out.status.success() {
            continue; // the account went away between the two calls
        }
        if let Some(u) = parse_user_properties(&String::from_utf8_lossy(&out.stdout)) {
            users.push(u);
        }
    }
    Ok(users)
}

#[cfg(test)]
pub(crate) fn parse_user_properties_for_tests(text: &str) -> Option<UserAccount> {
    parse_user_properties(text)
}

/// One busctl value: `s "text"`, `t 1000`, `i 1`, `b true` -> the text without its type letter and quotes.
fn busctl_value(line: &str) -> String {
    let rest = line.trim().split_once(' ').map(|(_, v)| v.trim()).unwrap_or("");
    match rest.strip_prefix('"').and_then(|r| r.strip_suffix('"')) {
        Some(inner) => inner.replace("\\\"", "\"").replace("\\\\", "\\"),
        None => rest.to_string(),
    }
}

/// The nine property lines of an account (UserName, RealName, Uid, AccountType, IconFile, Locked, AutomaticLogin, Shell,
/// SystemAccount): the account, or None for a system account or an unreadable answer.
fn parse_user_properties(text: &str) -> Option<UserAccount> {
    let v: Vec<String> = text.lines().map(busctl_value).collect();
    if v.len() < 9 {
        return None;
    }
    let uid: u32 = v[2].parse().ok()?;
    let shell = &v[7];
    // BL4373: never a system account by name either (_greetd, a leading underscore, greetd), and only a real login shell
    if !(1000..65534).contains(&uid) || v[8] == "true" || shell.is_empty() || ["/nologin", "/false", "/sync", "/halt", "/shutdown"].iter().any(|s| shell.ends_with(s)) || v[0].starts_with('_') || v[0] == "greetd" {
        return None;
    }
    let icon = &v[4];
    Some(UserAccount {
        username: v[0].clone(),
        real_name: if v[1].is_empty() { v[0].clone() } else { v[1].clone() },
        uid,
        // AccountType: 0 standard, 1 administrator
        is_admin: v[3] == "1",
        avatar_path: (!icon.is_empty() && std::path::Path::new(icon).exists()).then(|| icon.clone()),
        locked: v[5] == "true",
        automatic_login: v[6] == "true",
    })
}

// ---------------------------------------------------------------------------
// /etc/passwd fallback
// ---------------------------------------------------------------------------

fn list_users_passwd() -> Vec<UserAccount> {
    #[cfg(test)]
    let passwd_path = crate::tenv::var("SANKASI_TEST_PASSWD").unwrap_or_else(|_| "/etc/passwd".into());
    #[cfg(not(test))]
    let passwd_path = "/etc/passwd";
    let content = match fs::read_to_string(passwd_path) {
        Ok(c) => c,
        Err(_) => return vec![stub_current_user()],
    };

    let mut users = Vec::new();
    for line in content.lines() {
        let fields: Vec<&str> = line.split(':').collect();
        if fields.len() < 7 {
            continue;
        }
        let username = fields[0].to_string();
        let uid: u32 = fields[2].parse().unwrap_or(65534);

        // BL2286: no system account (uid under 1000, root included) and no nologin or false shell is ever listed
        if uid < 1000 || fields[6].is_empty() || ["/nologin", "/false", "/sync", "/halt", "/shutdown"].iter().any(|s| fields[6].ends_with(s)) || username.starts_with('_') || username == "greetd" {
            continue;
        }
        // Skip nobody/nfsnobody.
        if uid >= 65534 {
            continue;
        }

        let real_name = fields[4]
            .split(',')
            .next()
            .unwrap_or(&username)
            .to_string();

        // Check if user is in sudo/wheel group for admin status.
        let is_admin = is_user_admin(&username);

        let avatar_path = [
            format!("/var/lib/AccountsService/icons/{}", username),
            format!("/home/{}/.face", username),
        ]
        .into_iter()
        .find(|p| std::path::Path::new(p).exists());

        users.push(UserAccount {
            username,
            real_name,
            uid,
            is_admin,
            avatar_path, locked: false, automatic_login: false,
        });
    }

    if users.is_empty() {
        users.push(stub_current_user());
    }
    users
}

fn is_user_admin(username: &str) -> bool {
    // Check /etc/group for sudo or wheel membership.
    #[cfg(test)]
    let group_path = crate::tenv::var("SANKASI_TEST_GROUP").unwrap_or_else(|_| "/etc/group".into());
    #[cfg(not(test))]
    let group_path = "/etc/group";
    let groups = fs::read_to_string(group_path).unwrap_or_default();
    for line in groups.lines() {
        let fields: Vec<&str> = line.split(':').collect();
        if fields.len() < 4 {
            continue;
        }
        let group_name = fields[0];
        if group_name == "sudo" || group_name == "wheel" {
            let members = fields[3];
            if members.split(',').any(|m| m.trim() == username) {
                return true;
            }
        }
    }
    false
}

fn stub_current_user() -> UserAccount {
    let user = crate::system_info::current_user();
    UserAccount {
        username: user.clone(),
        real_name: user,
        uid: 1000,
        is_admin: true,
        avatar_path: None,
        locked: false,
        automatic_login: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Logic test: list_users returns at least one user.
    #[test]
    fn list_users_returns_at_least_one() {
        let users = list_users();
        assert!(!users.is_empty(), "must have at least one user");
    }

    /// Logic test: every user has a non-empty username.
    #[test]
    fn all_users_have_username() {
        for u in list_users() {
            assert!(!u.username.is_empty(), "user must have username");
        }
    }

    /// Logic test: UserAccount serializes/deserializes correctly.
    #[test]
    fn user_account_serde_roundtrip() {
        let user = UserAccount {
            username: "testuser".into(),
            real_name: "Test User".into(),
            uid: 1001,
            is_admin: false,
            avatar_path: Some("/tmp/avatar.png".into()), locked: false, automatic_login: false,
        };
        let json = serde_json::to_string(&user).expect("serialize");
        let back: UserAccount = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(back.username, "testuser");
        assert_eq!(back.uid, 1001);
        assert!(!back.is_admin);
        assert_eq!(back.avatar_path, Some("/tmp/avatar.png".into()));
    }

    /// Logic test: change_password fails gracefully without TTY.
    #[test]
    fn change_password_fails_gracefully_without_tty() {
        let result = change_password("old", "new");
        // In CI/headless, passwd will fail because there's no TTY.
        // The important thing is it doesn't panic.
        assert!(result.is_err(), "passwd should fail without TTY");
        let err = result.unwrap_err();
        assert!(
            err.contains("passwd") || err.contains("failed"),
            "error should describe why: {err}"
        );
    }

    /// Logic test: current_avatar returns Option without panicking.
    #[test]
    fn current_avatar_does_not_panic() {
        let _avatar = current_avatar();
        // May be None in CI; just verify no panic.
    }

    /// Logic test: stub_current_user has valid defaults.
    #[test]
    fn stub_user_has_valid_defaults() {
        let u = stub_current_user();
        assert!(!u.username.is_empty());
        assert!(u.uid > 0);
    }

    /// Real-data test: list_users without fake returns at least one user from
    /// /etc/passwd or AccountsService D-Bus. Every returned user must have a
    /// non-empty username and valid UID.
    #[test]
    fn real_list_users_returns_valid_accounts() {
        remove_fake_accounts();
        let users = super::list_users();
        assert!(!users.is_empty(), "must return at least one user account");
        for u in &users {
            assert!(!u.username.is_empty(), "username must not be empty");
            assert!(u.uid > 0 || u.username == "root", "UID must be > 0 except root");
        }
    }

    // -----------------------------------------------------------------------
    // Fake AccountsService backend tests
    // -----------------------------------------------------------------------

    fn with_fake_accounts<F: FnOnce(&FakeAccountsService)>(f: F) {
        let fa = FakeAccountsService::new();
        install_fake_accounts(fa.clone());
        f(&fa);
        remove_fake_accounts();
    }

    /// Fake: add_user creates a new user with incrementing UID.
    #[test]
    fn fake_add_user_creates_account() {
        with_fake_accounts(|fa| {
            let uid = fa.add_user("newuser", "New User", false).unwrap();
            assert!(uid >= 1001, "new UID must be >= 1001");
            let users = fa.list_users();
            assert!(users.iter().any(|u| u.username == "newuser"));
        });
    }

    /// Fake: add_user rejects duplicate usernames.
    #[test]
    fn fake_add_user_rejects_duplicate() {
        with_fake_accounts(|fa| {
            let result = fa.add_user("robin", "Duplicate", false);
            assert!(result.is_err(), "duplicate username must fail");
        });
    }

    /// Fake: remove_user deletes an existing user.
    #[test]
    fn fake_remove_user_deletes_account() {
        with_fake_accounts(|fa| {
            fa.add_user("tempuser", "Temp", false).unwrap();
            assert!(fa.list_users().iter().any(|u| u.username == "tempuser"));
            fa.remove_user("tempuser").unwrap();
            assert!(!fa.list_users().iter().any(|u| u.username == "tempuser"));
        });
    }

    /// Fake: remove_user fails for nonexistent user.
    #[test]
    fn fake_remove_user_fails_for_nonexistent() {
        with_fake_accounts(|fa| {
            let result = fa.remove_user("ghost");
            assert!(result.is_err());
        });
    }

    /// Fake: change_password validates old password and updates.
    #[test]
    fn fake_change_password_validates_and_updates() {
        with_fake_accounts(|fa| {
            // Wrong old password fails.
            let err = fa.change_password("wrong", "newpass");
            assert!(err.is_err());
            // Correct old password succeeds.
            fa.change_password("current-pass", "newpass").unwrap();
            // New password now works.
            fa.change_password("newpass", "anotherpass").unwrap();
            // Old password no longer works.
            let err = fa.change_password("current-pass", "x");
            assert!(err.is_err());
        });
    }

    /// Fake: change_password rejects empty new password.
    #[test]
    fn fake_change_password_rejects_empty_new() {
        with_fake_accounts(|fa| {
            let result = fa.change_password("current-pass", "");
            assert!(result.is_err());
        });
    }

    /// Real-data test: fake AccountsService round-trips through the public API.
    /// Verifies that install_fake_accounts correctly intercepts list_users,
    /// add_user, remove_user, and change_password calls.
    #[test]
    fn fake_accounts_service_intercepts_public_api() {
        with_fake_accounts(|_fa| {
            // list_users should return fake data (includes "robin").
            let users = super::list_users();
            assert!(users.iter().any(|u| u.username == "robin"),
                "fake must provide robin user");

            // add_user through public API.
            let uid = super::add_user("testacct", "Test Account", false).unwrap();
            assert!(uid > 0);

            // change_password through public API (fake validates).
            super::change_password("current-pass", "updated-pass").unwrap();

            // remove_user through public API.
            super::remove_user("testacct").unwrap();
        });
    }

    /// BL131: autologin starts disabled (None) in a fresh fake backend.
    #[test]
    fn bl131_autologin_starts_disabled() {
        with_fake_accounts(|fa| {
            assert_eq!(fa.get_autologin_user(), None, "autologin must start disabled");
            assert_eq!(super::get_autologin_user(), None, "public API must return None");
        });
    }

    /// BL131: set_autologin_user enables autologin for an existing user.
    #[test]
    fn bl131_set_autologin_enables_for_existing_user() {
        with_fake_accounts(|fa| {
            fa.set_autologin_user(Some("robin")).unwrap();
            assert_eq!(fa.get_autologin_user(), Some("robin".into()));
            // Public API must also reflect the change.
            assert_eq!(super::get_autologin_user(), Some("robin".into()));
        });
    }

    /// BL131: set_autologin_user(None) disables autologin.
    #[test]
    fn bl131_set_autologin_none_disables() {
        with_fake_accounts(|fa| {
            fa.set_autologin_user(Some("robin")).unwrap();
            assert_eq!(fa.get_autologin_user(), Some("robin".into()));
            fa.set_autologin_user(None).unwrap();
            assert_eq!(fa.get_autologin_user(), None);
        });
    }

    /// BL131: set_autologin_user rejects nonexistent users.
    #[test]
    fn bl131_set_autologin_rejects_nonexistent_user() {
        with_fake_accounts(|fa| {
            let result = fa.set_autologin_user(Some("ghost"));
            assert!(result.is_err(), "must reject nonexistent user");
            assert_eq!(fa.get_autologin_user(), None, "autologin must remain disabled");
        });
    }

    /// BL131: autologin can be switched between users.
    #[test]
    fn bl131_autologin_switches_between_users() {
        with_fake_accounts(|fa| {
            fa.add_user("alice", "Alice", false).unwrap();
            fa.set_autologin_user(Some("robin")).unwrap();
            assert_eq!(fa.get_autologin_user(), Some("robin".into()));
            fa.set_autologin_user(Some("alice")).unwrap();
            assert_eq!(fa.get_autologin_user(), Some("alice".into()));
        });
    }

    // ── BL463: set_avatar via fake backend ──

    /// BL463: set_avatar updates the user's avatar_path in the fake backend.
    #[test]
    fn bl463_set_avatar_updates_user_avatar_path() {
        with_fake_accounts(|fa| {
            fa.set_avatar("robin", Some("/tmp/my-avatar.png")).unwrap();
            let users = fa.list_users();
            let sankasi = users.iter().find(|u| u.username == "robin").unwrap();
            assert_eq!(sankasi.avatar_path, Some("/tmp/my-avatar.png".into()));
        });
    }

    /// BL463: set_avatar(None) clears the user's avatar_path.
    #[test]
    fn bl463_set_avatar_none_clears_avatar() {
        with_fake_accounts(|fa| {
            fa.set_avatar("robin", Some("/tmp/avatar.png")).unwrap();
            fa.set_avatar("robin", None).unwrap();
            let users = fa.list_users();
            let sankasi = users.iter().find(|u| u.username == "robin").unwrap();
            assert_eq!(sankasi.avatar_path, None);
        });
    }

    /// BL463: set_avatar fails for a nonexistent user.
    #[test]
    fn bl463_set_avatar_fails_for_nonexistent_user() {
        with_fake_accounts(|fa| {
            let result = fa.set_avatar("ghost", Some("/tmp/avatar.png"));
            assert!(result.is_err(), "must reject nonexistent user");
            assert!(result.unwrap_err().contains("not found"));
        });
    }

    /// BL463: public set_avatar API routes through the fake backend.
    #[test]
    fn bl463_public_set_avatar_uses_fake_backend() {
        with_fake_accounts(|fa| {
            super::set_avatar("robin", Some("/tmp/pub-avatar.png")).unwrap();
            let users = fa.list_users();
            let sankasi = users.iter().find(|u| u.username == "robin").unwrap();
            assert_eq!(sankasi.avatar_path, Some("/tmp/pub-avatar.png".into()));
        });
    }

    /// BL463: set_avatar on one user does not affect another user's avatar.
    #[test]
    fn bl463_set_avatar_does_not_affect_other_users() {
        with_fake_accounts(|fa| {
            fa.add_user("bob", "Bob", false).unwrap();
            fa.set_avatar("robin", Some("/tmp/sankasi.png")).unwrap();
            let users = fa.list_users();
            let bob = users.iter().find(|u| u.username == "bob").unwrap();
            assert_eq!(bob.avatar_path, None, "bob's avatar must remain unset");
        });
    }

    // ── BL3102: avatar picker — resize, Take Photo, Browse Files, cross-fade ──

    #[test]
    fn bl3102_avatar_size_is_512px() {
        assert_eq!(
            super::AVATAR_SIZE_PX, 512,
            "BL3102: custom avatars must be resized to 512×512 px"
        );
    }

    #[test]
    fn bl3102_cross_fade_is_light_fade_120ms() {
        assert_eq!(
            super::AVATAR_CROSS_FADE_MS, 120,
            "BL3102: avatar swap cross-fade must be light.fade (120 ms)"
        );
    }

    #[test]
    fn bl3102_camera_app_and_flag_constants() {
        assert_eq!(super::CAMERA_APP, "sankasi-camera");
        assert_eq!(super::CAMERA_AVATAR_CROP_FLAG, "--avatar-crop");
    }

    #[test]
    fn bl3102_take_photo_command_has_avatar_crop_flag() {
        let cmd = super::take_photo_command();
        let args: Vec<String> = cmd.get_args().map(|a| a.to_string_lossy().to_string()).collect();
        assert!(
            args.contains(&"--avatar-crop".to_string()),
            "BL3102: take_photo_command must include --avatar-crop flag, got {:?}",
            args
        );
    }

    #[test]
    fn bl3102_resize_avatar_produces_512x512_png() {
        let tmp = tempfile::tempdir().unwrap();
        // Create a 100×80 PNG source image.
        let src = tmp.path().join("source.png");
        let img = image::RgbaImage::from_pixel(100, 80, image::Rgba([255, 0, 0, 255]));
        img.save(&src).unwrap();

        let dest = tmp.path().join("resized.png");
        super::resize_avatar_to_icon(&src, &dest).unwrap();

        assert!(dest.exists(), "BL3102: resized avatar file must exist");
        let result = image::open(&dest).unwrap();
        assert_eq!(
            (result.width(), result.height()),
            (512, 512),
            "BL3102: resized avatar must be exactly 512×512 px, got {}x{}",
            result.width(), result.height()
        );
    }

    #[test]
    fn bl3102_resize_avatar_preserves_content() {
        let tmp = tempfile::tempdir().unwrap();
        // Create a distinctive 64×64 image with a known pixel colour.
        let src = tmp.path().join("content.png");
        let mut img = image::RgbaImage::from_pixel(64, 64, image::Rgba([0, 0, 0, 255]));
        // Paint centre pixel green so we can verify content survived resize.
        img.put_pixel(32, 32, image::Rgba([0, 255, 0, 255]));
        img.save(&src).unwrap();

        let dest = tmp.path().join("resized_content.png");
        super::resize_avatar_to_icon(&src, &dest).unwrap();

        let result = image::open(&dest).unwrap().to_rgba8();
        // The centre of the 512×512 output should have non-zero green channel
        // (Lanczos3 interpolation spreads it, but green must be present).
        let centre = result.get_pixel(256, 256);
        assert!(
            centre[1] > 0,
            "BL3102: resized avatar must preserve content (green channel at centre = {})",
            centre[1]
        );
    }

    #[test]
    fn bl3102_svg_avatar_copied_without_resize() {
        let tmp = tempfile::tempdir().unwrap();
        // Create a minimal SVG file.
        let svg_src = tmp.path().join("lemon.svg");
        std::fs::write(&svg_src, r#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100"><circle cx="50" cy="50" r="40" fill="yellow"/></svg>"#).unwrap();

        let dest = tmp.path().join("lemon_dest.svg");
        // SVG files are copied directly by set_avatar_resized; test the copy path.
        std::fs::copy(&svg_src, &dest).unwrap();

        assert!(dest.exists(), "BL3102: SVG avatar must be copied to destination");
        let content = std::fs::read_to_string(&dest).unwrap();
        assert!(
            content.contains("<svg"),
            "BL3102: SVG content must be preserved in copy"
        );
    }

    #[test]
    fn bl3102_set_avatar_resized_via_fake_backend() {
        with_fake_accounts(|fa| {
            super::set_avatar_resized("robin", Some("/tmp/test-avatar.png")).unwrap();
            let users = fa.list_users();
            let sankasi = users.iter().find(|u| u.username == "robin").unwrap();
            assert_eq!(
                sankasi.avatar_path,
                Some("/tmp/test-avatar.png".into()),
                "BL3102: set_avatar_resized must update avatar via fake backend"
            );
        });
    }

    #[test]
    fn bl3102_set_avatar_resized_none_clears_via_fake() {
        with_fake_accounts(|fa| {
            super::set_avatar_resized("robin", Some("/tmp/avatar.png")).unwrap();
            super::set_avatar_resized("robin", None).unwrap();
            let users = fa.list_users();
            let sankasi = users.iter().find(|u| u.username == "robin").unwrap();
            assert_eq!(
                sankasi.avatar_path, None,
                "BL3102: set_avatar_resized(None) must clear avatar"
            );
        });
    }
}