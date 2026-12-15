//! BL9790 (owner/webapp-identity): Sankasi web apps as first-class apps.
//!
//! A Chrome `--app` launcher (YouTube, Teams) that only passes `--class=…` loses its identity the
//! moment a Chrome process is already running: Chrome forwards the command line to that process,
//! which ignores `--class`, so the window keeps the generic Chrome WM_CLASS, the bar shows no
//! YouTube icon, and a second launch opens a new instance instead of raising the first.
//!
//! The fix the owner proved by hand on PC5 (YouTube got its own `--user-data-dir`) is made the rule
//! here: every Sankasi web app runs in its **own Chrome profile directory**, so it is a separate
//! browser process that honours `--class`. Its `.desktop` entry carries a matching `StartupWMClass`,
//! the bar resolves the window's WM_CLASS to that entry (icon + name), and launching an app that is
//! already running **raises its window** through the compositor's activation request instead of
//! starting another instance.
//!
//! Single-instance uses the same debounce-lock shape as the compositor's engine-app launch path
//! (`launch_socket.rs`): a `flock` on `<tmp>/sankasi-open/<stem>.lock` whose open fd is inherited by
//! the browser, so the lock lives exactly as long as the browser process. When the lock is already
//! held the app is running, and we write `<rt>/sankasi/activate/<stem>` (drained by
//! `windows::take_activation_requests` → `activate_app`, which matches the XWayland window by its
//! WM_CLASS) rather than spawning.

use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};

/// A Sankasi web app: a Chrome `--app` window with its own profile, class and desktop identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WebApp {
    /// The reverse-DNS app id the launcher and key bindings use (`org.sankasi.youtube`).
    pub id: &'static str,
    /// The `.desktop` basename, the Chrome `--class` and the window's WM_CLASS (`sankasi-youtube`).
    pub stem: &'static str,
    /// Human-readable name (`YouTube`).
    pub name: &'static str,
    /// The URL the app window opens.
    pub url: &'static str,
    /// `Icon=` name (the shipped `sankasi-youtube` tile).
    pub icon: &'static str,
    /// `Categories=` for the launcher's category tabs.
    pub categories: &'static str,
}

/// The Sankasi web apps. Each gets its own Chrome profile so it is a distinct, identifiable process.
pub const WEB_APPS: &[WebApp] = &[
    WebApp {
        id: "org.sankasi.youtube",
        stem: "sankasi-youtube",
        name: "YouTube",
        url: "https://www.youtube.com",
        icon: "sankasi-youtube",
        categories: "Network;Video;",
    },
    WebApp {
        id: "org.sankasi.teams",
        stem: "sankasi-teams",
        name: "Microsoft Teams",
        url: "https://teams.microsoft.com",
        icon: "sankasi-teams",
        categories: "Network;InstantMessaging;",
    },
];

/// The web app for an app id, matching either form (`org.sankasi.youtube` or `sankasi-youtube`),
/// case-insensitively. None for an app that is not one of ours.
pub fn by_id(app_id: &str) -> Option<&'static WebApp> {
    let lower = app_id.to_ascii_lowercase();
    WEB_APPS.iter().find(|a| a.id == lower || a.stem == lower)
}

/// The web app's own Chrome profile directory: `<data_home>/sankasi/webapps/<stem>`. A separate
/// profile is what makes Chrome start a new process that honours `--class` (the owner's PC5 fix).
pub fn profile_dir(app: &WebApp, data_home: &Path) -> PathBuf {
    data_home.join("sankasi").join("webapps").join(app.stem)
}

/// The Chrome/Chromium binary names tried, in order, on `PATH`.
const CHROME_NAMES: &[&str] = &["google-chrome-stable", "google-chrome", "chromium-browser", "chromium"];

/// Find a Chrome/Chromium binary on the given `PATH` value (None = not found). Tests pass a directory
/// holding a stand-in browser; production passes `$PATH`.
pub fn chrome_binary_in(path_env: Option<&str>) -> Option<PathBuf> {
    let path = path_env?;
    for dir in std::env::split_paths(path) {
        for name in CHROME_NAMES {
            let p = dir.join(name);
            if is_exec(&p) {
                return Some(p);
            }
        }
    }
    None
}

/// Find a Chrome/Chromium binary on the session's `PATH`.
pub fn chrome_binary() -> Option<PathBuf> {
    chrome_binary_in(std::env::var("PATH").ok().as_deref())
}

fn is_exec(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(p)
        .map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

/// The Chrome arguments that give the web app its own profile and window class. `--user-data-dir` is
/// the identity fix: a distinct profile means a distinct process that honours `--class`.
pub fn chrome_args(app: &WebApp, data_home: &Path) -> Vec<String> {
    vec![
        format!("--app={}", app.url),
        format!("--class={}", app.stem),
        format!("--user-data-dir={}", profile_dir(app, data_home).display()),
        "--no-first-run".to_string(),
        "--no-default-browser-check".to_string(),
    ]
}

/// The full `Exec=` value for the web app's `.desktop` entry.
pub fn exec_line(app: &WebApp, chrome: &Path, data_home: &Path) -> String {
    let mut s = chrome.display().to_string();
    for a in chrome_args(app, data_home) {
        s.push(' ');
        s.push_str(&a);
    }
    s
}

/// The `.desktop` entry that makes the web app a first-class app: its own profile in `Exec=` and a
/// `StartupWMClass` matching the window's WM_CLASS so the bar resolves its icon and name.
pub fn desktop_entry(app: &WebApp, chrome: &Path, data_home: &Path) -> String {
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Version=1.0\n\
         Name={name}\n\
         Comment={name} web app\n\
         Exec={exec}\n\
         Icon={icon}\n\
         Terminal=false\n\
         Categories={cats}\n\
         StartupWMClass={stem}\n\
         Keywords=web;{stem};\n",
        name = app.name,
        exec = exec_line(app, chrome, data_home),
        icon = app.icon,
        cats = app.categories,
        stem = app.stem,
    )
}

/// Write the web apps' `.desktop` entries into `apps_dir` when a browser is available. Idempotent: an
/// entry whose content already matches is left alone. Returns how many entries were written. With no
/// browser (`chrome` None) nothing is installed — a web app that cannot start is not offered.
pub fn ensure_installed_in(apps_dir: &Path, chrome: Option<&Path>, data_home: &Path) -> usize {
    let Some(chrome) = chrome else { return 0 };
    if std::fs::create_dir_all(apps_dir).is_err() {
        return 0;
    }
    let mut written = 0;
    for app in WEB_APPS {
        let path = apps_dir.join(format!("{}.desktop", app.stem));
        let want = desktop_entry(app, chrome, data_home);
        if std::fs::read_to_string(&path).map(|c| c == want).unwrap_or(false) {
            continue; // already current
        }
        if std::fs::write(&path, want).is_ok() {
            written += 1;
        }
    }
    written
}

/// The user's `.desktop` directory and data home from the environment (`$XDG_DATA_HOME`, else
/// `$HOME/.local/share`). None when there is no home to install into.
fn user_dirs() -> Option<(PathBuf, PathBuf)> {
    let data_home = std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))?;
    Some((data_home.join("applications"), data_home))
}

/// Install the web apps' `.desktop` entries into the user's applications directory (the shipped path
/// the launcher's app scan calls, so YouTube and Teams appear in the Apps grid). Returns how many
/// entries were written; 0 when no browser is installed or there is no home directory.
pub fn ensure_installed() -> usize {
    let Some((apps_dir, data_home)) = user_dirs() else { return 0 };
    ensure_installed_in(&apps_dir, chrome_binary().as_deref(), &data_home)
}

/// What launching a web app did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Launch {
    /// The app was already running: its window was raised (activation requested), nothing spawned.
    Raised,
    /// A new browser process was started in the app's own profile.
    Spawned,
    /// No Chrome/Chromium is installed: the app cannot start.
    NoBrowser,
}

/// The debounce lock path for a web app: `<tmp>/sankasi-open/<stem>.lock` (the same directory the
/// compositor's engine-app launch path uses).
fn lock_path(tmp: &Path, app: &WebApp) -> PathBuf {
    tmp.join("sankasi-open").join(format!("{}.lock", app.stem))
}

/// The activation request path: `<rt>/sankasi/activate/<stem>` — the compositor brings the window
/// whose WM_CLASS is `stem` to the front.
fn activate_path(rt: &Path, app: &WebApp) -> PathBuf {
    rt.join("sankasi").join("activate").join(app.stem)
}

/// Clear the close-on-exec flag on `fd` so the spawned browser inherits it and holds the flock for
/// its lifetime (the lock goes with the process's last copy of the fd).
///
/// SAFETY: `fd` is an open file descriptor we own; `fcntl(F_SETFD)` is async-signal-safe.
unsafe fn inherit_in_child(fd: i32) -> std::io::Result<()> {
    let flags = libc::fcntl(fd, libc::F_GETFD);
    if flags < 0 {
        return Err(std::io::Error::last_os_error());
    }
    if libc::fcntl(fd, libc::F_SETFD, flags & !libc::FD_CLOEXEC) < 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

/// Launch a web app single-instance, with explicit paths (tests pass a temp `rt`/`tmp` and a stand-in
/// browser; production uses [`launch_from_env`]).
///
/// Takes the debounce lock: when it is already held the app is running, so we request activation of
/// its window and spawn nothing (`Raised`); otherwise we start Chrome in the app's own profile with
/// the lock fd inherited, so the lock lives as long as the browser (`Spawned`).
pub fn launch(app: &WebApp, chrome: &Path, data_home: &Path, rt: &Path, tmp: &Path) -> Launch {
    let lock = lock_path(tmp, app);
    if let Some(dir) = lock.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let f = match std::fs::OpenOptions::new().write(true).create(true).truncate(false).mode(0o644).open(&lock) {
        Ok(f) => f,
        Err(_) => return Launch::NoBrowser, // cannot even take the lock: treat as unable to start
    };
    use std::os::fd::AsRawFd;
    // SAFETY: flock on an fd we own; LOCK_NB makes it non-blocking.
    let got = unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0;
    if !got {
        // Already running: raise its window, start nothing.
        if let Some(dir) = activate_path(rt, app).parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::File::create(activate_path(rt, app));
        return Launch::Raised;
    }
    // We hold the lock: start the browser in the app's own profile, inheriting the lock fd.
    let _ = std::fs::create_dir_all(profile_dir(app, data_home));
    let mut cmd = std::process::Command::new(chrome);
    cmd.args(chrome_args(app, data_home))
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    for k in ["WAYLAND_DISPLAY", "DISPLAY", "XDG_RUNTIME_DIR", "HOME", "PATH"] {
        if let Ok(v) = std::env::var(k) {
            cmd.env(k, v);
        }
    }
    let lfd = f.as_raw_fd();
    // SAFETY: only fcntl, which pre_exec allows; the fd stays open until spawn returns.
    unsafe {
        cmd.pre_exec(move || inherit_in_child(lfd));
    }
    match cmd.spawn() {
        Ok(_child) => {
            // The browser holds its own copy of the fd now; drop ours so the lock is the browser's.
            drop(f);
            Launch::Spawned
        }
        Err(_) => {
            // Could not start: release the lock so a later attempt can try again.
            unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_UN) };
            Launch::NoBrowser
        }
    }
}

/// Launch a web app single-instance from the session environment (the shipped path the launcher and
/// the compositor's `open_app` call). `NoBrowser` when no Chrome/Chromium is installed or there is no
/// runtime directory to request activation through.
pub fn launch_from_env(app: &WebApp) -> Launch {
    let Some(chrome) = chrome_binary() else { return Launch::NoBrowser };
    let Some((_apps_dir, data_home)) = user_dirs() else { return Launch::NoBrowser };
    let Some(rt) = std::env::var_os("XDG_RUNTIME_DIR").filter(|v| !v.is_empty()).map(PathBuf::from) else {
        return Launch::NoBrowser;
    };
    let tmp = std::env::var_os("TMPDIR")
        .or_else(|| std::env::var_os("TMP"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    launch(app, &chrome, &data_home, &rt, &tmp)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("bl9790-{}-{}", std::process::id(), name));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// A stand-in browser: a shell script that records its argv and stays alive holding the inherited
    /// lock fd, so a second launch sees the lock held (the real Chrome holds it for its lifetime).
    fn fake_browser(dir: &Path) -> PathBuf {
        let p = dir.join("google-chrome");
        std::fs::write(&p, "#!/bin/sh\necho \"$@\" >> \"$BL9790_ARGV\"\nsleep 30\n").unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        p
    }

    #[test]
    fn by_id_matches_both_forms_case_insensitively() {
        assert_eq!(by_id("org.sankasi.youtube").unwrap().stem, "sankasi-youtube");
        assert_eq!(by_id("sankasi-youtube").unwrap().id, "org.sankasi.youtube");
        assert_eq!(by_id("SANKASI-YOUTUBE").unwrap().stem, "sankasi-youtube");
        assert_eq!(by_id("org.sankasi.teams").unwrap().name, "Microsoft Teams");
        assert!(by_id("org.sankasi.files").is_none());
        assert!(by_id("google-chrome").is_none());
    }

    #[test]
    fn each_web_app_has_its_own_profile_and_matching_class() {
        let data = Path::new("/data");
        let yt = by_id("sankasi-youtube").unwrap();
        let teams = by_id("sankasi-teams").unwrap();
        assert_eq!(profile_dir(yt, data), Path::new("/data/sankasi/webapps/sankasi-youtube"));
        assert_ne!(profile_dir(yt, data), profile_dir(teams, data), "distinct profiles");
        let args = chrome_args(yt, data);
        assert!(args.iter().any(|a| a == "--class=sankasi-youtube"), "class set: {args:?}");
        assert!(args.iter().any(|a| a == "--user-data-dir=/data/sankasi/webapps/sankasi-youtube"), "own profile: {args:?}");
        assert!(args.iter().any(|a| a == "--app=https://www.youtube.com"), "app url: {args:?}");
    }

    #[test]
    fn desktop_entry_has_startupwmclass_matching_the_class() {
        let data = Path::new("/data");
        let yt = by_id("sankasi-youtube").unwrap();
        let entry = desktop_entry(yt, Path::new("/usr/bin/google-chrome"), data);
        assert!(entry.contains("StartupWMClass=sankasi-youtube\n"), "StartupWMClass matches the class:\n{entry}");
        assert!(entry.contains("--class=sankasi-youtube"), "Exec sets the class:\n{entry}");
        assert!(entry.contains("--user-data-dir=/data/sankasi/webapps/sankasi-youtube"), "Exec uses the own profile:\n{entry}");
        assert!(entry.contains("Name=YouTube\n"), "name:\n{entry}");
        assert!(entry.contains("Icon=sankasi-youtube\n"), "icon:\n{entry}");
    }

    #[test]
    fn ensure_installed_writes_entries_only_with_a_browser_and_is_idempotent() {
        let root = tmp("install");
        let apps = root.join("applications");
        let data = root.join("data");
        // no browser: nothing installed
        assert_eq!(ensure_installed_in(&apps, None, &data), 0);
        assert!(!apps.join("sankasi-youtube.desktop").exists());
        // with a browser: both entries written
        let chrome = fake_browser(&root);
        assert_eq!(ensure_installed_in(&apps, Some(&chrome), &data), WEB_APPS.len());
        assert!(apps.join("sankasi-youtube.desktop").exists());
        assert!(apps.join("sankasi-teams.desktop").exists());
        // idempotent: a second call writes nothing
        assert_eq!(ensure_installed_in(&apps, Some(&chrome), &data), 0);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn installed_entry_is_discovered_and_resolved_by_wm_class() {
        let root = tmp("discover");
        let apps = root.join("applications");
        let data = root.join("data");
        let chrome = fake_browser(&root);
        ensure_installed_in(&apps, Some(&chrome), &data);
        // the bar's icon path: lookup_by_id and lookup_by_startup_wm_class both find the entry
        let dirs = vec![apps.clone()];
        let by_id = crate::lookup_by_id_in("sankasi-youtube", &dirs, &[]).expect("discovered by id");
        assert_eq!(by_id.name, "YouTube");
        assert_eq!(by_id.icon, "sankasi-youtube");
        let by_class = crate::lookup_by_startup_wm_class_in("sankasi-youtube", &dirs).expect("resolved by WM_CLASS");
        assert_eq!(by_class.app_id, "sankasi-youtube");
        // a generic Chrome window does not resolve to YouTube
        assert!(crate::lookup_by_startup_wm_class_in("google-chrome", &dirs).is_none());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn second_launch_raises_the_running_window_instead_of_spawning() {
        let root = tmp("single");
        let data = root.join("data");
        let rt = root.join("rt");
        let tmpd = root.join("tmp");
        let chrome = fake_browser(&root);
        let argv_log = root.join("argv.log");
        std::env::set_var("BL9790_ARGV", &argv_log);
        let yt = by_id("sankasi-youtube").unwrap();

        // first launch: spawns the browser in its own profile
        assert_eq!(launch(yt, &chrome, &data, &rt, &tmpd), Launch::Spawned);
        assert!(profile_dir(yt, &data).is_dir(), "the own profile dir is created");
        assert!(!activate_path(&rt, yt).exists(), "a fresh launch requests no activation");
        // wait for the stand-in browser to record its argv (it holds the inherited lock fd)
        let mut waited = 0;
        while !argv_log.exists() && waited < 200 {
            std::thread::sleep(std::time::Duration::from_millis(10));
            waited += 1;
        }
        let argv = std::fs::read_to_string(&argv_log).unwrap_or_default();
        assert!(argv.contains("--user-data-dir=") && argv.contains("--class=sankasi-youtube"), "browser got the identity args: {argv}");

        // second launch while the first holds the lock: raises, spawns nothing new
        assert_eq!(launch(yt, &chrome, &data, &rt, &tmpd), Launch::Raised);
        assert!(activate_path(&rt, yt).exists(), "the running window's activation is requested");
        let argv2 = std::fs::read_to_string(&argv_log).unwrap_or_default();
        assert_eq!(argv, argv2, "no second browser process was started");

        // a different web app is independent: it still spawns (its own lock)
        let teams = by_id("sankasi-teams").unwrap();
        assert_eq!(launch(teams, &chrome, &data, &rt, &tmpd), Launch::Spawned);

        std::env::remove_var("BL9790_ARGV");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn chrome_binary_found_on_path() {
        let root = tmp("chrome");
        let bin = root.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        assert!(chrome_binary_in(Some(bin.to_str().unwrap())).is_none(), "no browser yet");
        fake_browser(&bin);
        let found = chrome_binary_in(Some(bin.to_str().unwrap())).expect("found");
        assert_eq!(found, bin.join("google-chrome"));
        assert!(chrome_binary_in(None).is_none());
        let _ = std::fs::remove_dir_all(&root);
    }
}
