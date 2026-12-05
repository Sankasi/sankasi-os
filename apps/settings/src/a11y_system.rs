//! BL2109 and BL2110: the sign-in screen's accessibility settings. The greeter runs before anyone is chosen and cannot read a
//! person's own files, so when "Use on login screen" is on, Settings asks a polkit-gated helper (pkexec) to copy the person's
//! large text, high contrast, on-screen keyboard, reduce motion and reduce transparency values to
//! `/etc/sankasi/accessibility.json`, which the greeter reads (BL1974, BL2111). Turning the switch off removes that file. The
//! helper takes `on <five key=value pairs>` or `off`, validates them, and writes only that one path, atomically.
use std::{
    cell::RefCell,
    fs,
    io::Write,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    rc::Rc,
};

pub const HELPER: &str = "/usr/bin/sankasi-set-accessibility";
pub const FILE: &str = "/etc/sankasi/accessibility.json";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Flags {
    pub reduce_motion: bool,
    pub reduce_transparency: bool,
    pub large_text: bool,
    pub high_contrast: bool,
    pub on_screen_keyboard: bool,
}

const KEYS: [&str; 5] = ["reduce_motion", "reduce_transparency", "large_text", "high_contrast", "on_screen_keyboard"];

impl Flags {
    fn get(self, i: usize) -> bool {
        [self.reduce_motion, self.reduce_transparency, self.large_text, self.high_contrast, self.on_screen_keyboard][i]
    }

    fn from_values(v: [bool; 5]) -> Flags {
        Flags { reduce_motion: v[0], reduce_transparency: v[1], large_text: v[2], high_contrast: v[3], on_screen_keyboard: v[4] }
    }

    /// None when the text is not a JSON object (a damaged file is not "on").
    pub fn from_json(text: &str) -> Option<Flags> {
        let v: serde_json::Value = serde_json::from_str(text).ok().filter(|v: &serde_json::Value| v.is_object())?;
        let mut out = [false; 5];
        for (i, k) in KEYS.iter().enumerate() {
            out[i] = v.get(*k).and_then(|b| b.as_bool()).unwrap_or(false);
        }
        Some(Flags::from_values(out))
    }

    pub fn to_json(self) -> String {
        let body: Vec<String> = KEYS.iter().enumerate().map(|(i, k)| format!("  \"{k}\": {}", self.get(i))).collect();
        format!("{{\n{}\n}}\n", body.join(",\n"))
    }

    fn args(self) -> Vec<String> {
        KEYS.iter().enumerate().map(|(i, k)| format!("{k}={}", self.get(i))).collect()
    }
}

/// `pkexec helper on reduce_motion=.. ..` or `pkexec helper off`.
pub fn request_change(flags: Option<Flags>, run: &dyn Fn(&[String]) -> Result<(), String>) -> Result<(), String> {
    let mut args = vec!["pkexec".to_string(), HELPER.to_string()];
    match flags {
        Some(f) => {
            args.push("on".into());
            args.extend(f.args());
        }
        None => args.push("off".into()),
    }
    run(&args)
}

pub fn run_pkexec(args: &[String]) -> Result<(), String> {
    let output = Command::new(&args[0]).args(&args[1..]).stdin(Stdio::null()).output().map_err(|e| format!("Could not ask for authorization: {e}"))?;
    match output.status.code() {
        Some(0) => Ok(()),
        Some(126) | Some(127) => Err("The administrator did not approve the change".into()),
        _ => Err(String::from_utf8_lossy(&output.stderr).trim().to_string()),
    }
}

type Runner = Rc<dyn Fn(&[String]) -> Result<(), String>>;

thread_local! {
    /// Tests put a recording runner here; without one the real pkexec is used.
    static RUNNER: RefCell<Option<Runner>> = const { RefCell::new(None) };
    static CURRENT: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
    /// Why the last attempt to turn the switch on failed, shown beside it.
    static REASON: RefCell<Option<String>> = const { RefCell::new(None) };
}

pub fn has_test_runner() -> bool {
    RUNNER.with(|c| c.borrow().is_some())
}

pub fn set_test_runner(r: Option<Runner>) {
    RUNNER.with(|c| *c.borrow_mut() = r);
}

/// Where the system file is read from (tests point it at a private file).
pub fn set_test_current(p: Option<PathBuf>) {
    CURRENT.with(|c| *c.borrow_mut() = p);
}

pub fn reason() -> Option<String> {
    REASON.with(|r| r.borrow().clone())
}

/// The values the sign-in screen follows now, or None while "Use on login screen" is off.
pub fn system_values() -> Option<Flags> {
    let p = CURRENT.with(|c| c.borrow().clone()).unwrap_or_else(|| PathBuf::from(FILE));
    fs::read_to_string(p).ok().and_then(|t| Flags::from_json(&t))
}

/// The switch reads back from the system file.
pub fn enabled() -> bool {
    system_values().is_some()
}

fn run(flags: Option<Flags>) -> Result<(), String> {
    match RUNNER.with(|c| c.borrow().clone()) {
        Some(r) => request_change(flags, &*r),
        None => request_change(flags, &run_pkexec),
    }
}

/// Turn "Use on login screen" on or off. On asks the helper once with the current values; a refusal is returned and remembered as
/// the reason shown beside the switch, and the switch (which reads the file) stays as it was.
pub fn set_enabled(on: bool, current: Flags) -> Result<(), String> {
    let r = run(on.then_some(current));
    REASON.with(|c| *c.borrow_mut() = r.as_ref().err().cloned());
    r
}

/// A value changed in Settings: while the switch is on and the file differs, ask again. While it is off nothing is asked.
pub fn resync(current: Flags) -> Result<(), String> {
    match system_values() {
        Some(v) if v != current => run(Some(current)),
        _ => Ok(()),
    }
}

/// Write the file under `root` (production: `/`) with a staged file and an atomic rename; `None` removes it.
pub fn apply(root: &Path, flags: Option<Flags>) -> Result<(), String> {
    apply_with(root, flags, || Ok(()))
}

/// As `apply`, with a hook that runs after the new file is staged and before it replaces the old one (a test fails it to stand in
/// for a crash: the old file must survive).
pub fn apply_with(root: &Path, flags: Option<Flags>, before_rename: impl FnOnce() -> Result<(), String>) -> Result<(), String> {
    apply_file_with(&root.join(FILE.trim_start_matches('/')), flags, before_rename)
}

/// The same for an explicit file path (tests use a private one).
pub fn apply_file(target: &Path, flags: Option<Flags>) -> Result<(), String> {
    apply_file_with(target, flags, || Ok(()))
}

fn apply_file_with(target: &Path, flags: Option<Flags>, before_rename: impl FnOnce() -> Result<(), String>) -> Result<(), String> {
    let dir = target.parent().unwrap().to_path_buf();
    let Some(flags) = flags else {
        return match fs::remove_file(target) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.to_string()),
        };
    };
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut tmp = tempfile::Builder::new().prefix(".accessibility-").tempfile_in(&dir).map_err(|e| e.to_string())?;
    tmp.write_all(flags.to_json().as_bytes()).map_err(|e| e.to_string())?;
    tmp.as_file().sync_all().map_err(|e| e.to_string())?;
    fs::set_permissions(tmp.path(), fs::Permissions::from_mode(0o644)).map_err(|e| e.to_string())?;
    before_rename()?;
    tmp.persist(target).map_err(|e| e.to_string())?;
    Ok(())
}

/// `off`, or `on` followed by exactly the five keys in order, each `true` or `false`: nothing else is accepted.
pub fn parse_args(args: &[String]) -> Result<Option<Flags>, String> {
    const USAGE: &str = "usage: sankasi-set-accessibility off | on reduce_motion=<bool> reduce_transparency=<bool> large_text=<bool> high_contrast=<bool> on_screen_keyboard=<bool>";
    match args.split_first() {
        Some((a, rest)) if a == "off" && rest.is_empty() => Ok(None),
        Some((a, rest)) if a == "on" && rest.len() == KEYS.len() => {
            let mut v = [false; 5];
            for (i, k) in KEYS.iter().enumerate() {
                v[i] = match rest[i].strip_prefix(k).and_then(|r| r.strip_prefix('=')) {
                    Some("true") => true,
                    Some("false") => false,
                    _ => return Err(format!("expected {k}=true or {k}=false")),
                };
            }
            Ok(Some(Flags::from_values(v)))
        }
        _ => Err(USAGE.into()),
    }
}

pub fn helper_main(args: Vec<String>) -> Result<(), String> {
    let flags = parse_args(&args)?;
    // pkexec sets PKEXEC_UID and cleans the environment: a test root is never honoured on that path
    let root = crate::autologin::helper_root(std::env::var_os("SANKASI_TEST_ROOT").map(PathBuf::from), std::env::var_os("PKEXEC_UID").is_some(), unsafe { libc::geteuid() })?;
    apply(&root, flags)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIXED: Flags = Flags { reduce_motion: true, reduce_transparency: false, large_text: true, high_contrast: false, on_screen_keyboard: true };

    fn recorder() -> (Rc<RefCell<Vec<Vec<String>>>>, Runner) {
        let calls = Rc::new(RefCell::new(Vec::new()));
        let c = calls.clone();
        (calls, Rc::new(move |a: &[String]| {
            c.borrow_mut().push(a.to_vec());
            Ok(())
        }))
    }

    /// A fake polkit: authorized runs the helper's real logic under a private root, denied changes nothing.
    fn fake_polkit(root: PathBuf, allow: bool) -> Runner {
        Rc::new(move |a: &[String]| {
            if !allow {
                return Err("The administrator did not approve the change".into());
            }
            assert_eq!(&a[..2], ["pkexec".to_string(), HELPER.to_string()]);
            apply(&root, parse_args(&a[2..])?)
        })
    }

    #[test]
    fn bl2109_enabling_copies_the_users_values_into_the_system_file_atomically_with_mode_0644() {
        let root = tempfile::tempdir().unwrap();
        set_test_runner(Some(fake_polkit(root.path().to_path_buf(), true)));
        let file = root.path().join("etc/sankasi/accessibility.json");
        set_test_current(Some(file.clone()));
        assert!(!enabled());
        set_enabled(true, MIXED).unwrap();
        assert_eq!(Flags::from_json(&fs::read_to_string(&file).unwrap()), Some(MIXED), "the system file equals the user values");
        assert!(enabled());
        assert_eq!(fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o644);
        assert_eq!(fs::read_dir(file.parent().unwrap()).unwrap().count(), 1, "no staging file left behind");
        set_test_runner(None);
        set_test_current(None);
    }

    #[test]
    fn bl2109_denial_leaves_the_file_unchanged_and_off_removes_it() {
        let root = tempfile::tempdir().unwrap();
        let file = root.path().join("etc/sankasi/accessibility.json");
        set_test_current(Some(file.clone()));
        set_test_runner(Some(fake_polkit(root.path().to_path_buf(), false)));
        assert!(set_enabled(true, MIXED).unwrap_err().contains("did not approve"));
        assert!(!file.exists() && !enabled(), "denied: nothing written, the switch stays off");
        assert!(reason().unwrap().contains("did not approve"));
        set_test_runner(Some(fake_polkit(root.path().to_path_buf(), true)));
        set_enabled(true, MIXED).unwrap();
        assert!(reason().is_none());
        let before = fs::read(&file).unwrap();
        set_test_runner(Some(fake_polkit(root.path().to_path_buf(), false)));
        assert!(set_enabled(true, Flags::default()).is_err());
        assert_eq!(fs::read(&file).unwrap(), before, "denial leaves an existing file unchanged");
        set_test_runner(Some(fake_polkit(root.path().to_path_buf(), true)));
        set_enabled(false, MIXED).unwrap();
        assert!(!file.exists(), "off removes the user-specific keys");
        assert!(!enabled());
        set_enabled(false, MIXED).unwrap(); // already off: still fine
        set_test_runner(None);
        set_test_current(None);
    }

    #[test]
    fn bl2109_a_crash_before_the_rename_keeps_the_old_file() {
        let root = tempfile::tempdir().unwrap();
        apply(root.path(), Some(MIXED)).unwrap();
        let file = root.path().join("etc/sankasi/accessibility.json");
        let old = fs::read(&file).unwrap();
        let e = apply_with(root.path(), Some(Flags::default()), || Err("power cut".into())).unwrap_err();
        assert_eq!(e, "power cut");
        assert_eq!(fs::read(&file).unwrap(), old, "the old file is intact");
        assert_eq!(fs::read_dir(file.parent().unwrap()).unwrap().count(), 1, "and the unfinished staging file is gone");
    }

    #[test]
    fn bl2109_the_helper_takes_off_or_on_with_the_five_fixed_pairs_and_nothing_else() {
        let ok = |a: &[&str]| parse_args(&a.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(ok(&["off"]).unwrap(), None);
        assert_eq!(ok(&["on", "reduce_motion=true", "reduce_transparency=false", "large_text=true", "high_contrast=false", "on_screen_keyboard=true"]).unwrap(), Some(MIXED));
        let full = ["on", "reduce_motion=true", "reduce_transparency=false", "large_text=true", "high_contrast=false", "on_screen_keyboard=true"];
        for bad in [&[][..], &["on"], &["off", "x"], &["ON", "reduce_motion=true"], &full[..5], &["on", "large_text=true", "reduce_motion=true", "reduce_transparency=false", "high_contrast=false", "on_screen_keyboard=true"], &["on", "reduce_motion=1", "reduce_transparency=false", "large_text=true", "high_contrast=false", "on_screen_keyboard=true"], &["on", "reduce_motion=true", "reduce_transparency=false", "large_text=true", "high_contrast=false", "on_screen_keyboard=true;id"]] {
            assert!(ok(bad).is_err(), "{bad:?}");
        }
        // the polkit boundary drops a caller's test root
        assert!(crate::autologin::helper_root(Some("/tmp/x".into()), true, 1000).is_err());
        assert_eq!(crate::autologin::helper_root(Some("/tmp/x".into()), true, 0).unwrap(), PathBuf::from("/"));
    }

    #[test]
    fn bl2110_later_changes_resync_only_while_the_switch_is_on() {
        let (calls, run) = recorder();
        set_test_runner(Some(run));
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("a.json");
        set_test_current(Some(f.clone()));
        resync(MIXED).unwrap();
        assert!(calls.borrow().is_empty(), "off: nothing is asked");
        fs::write(&f, MIXED.to_json()).unwrap();
        resync(MIXED).unwrap();
        assert!(calls.borrow().is_empty(), "on and already the same: nothing is asked");
        resync(Flags::default()).unwrap();
        assert_eq!(calls.borrow().len(), 1, "on and different: one request");
        assert_eq!(calls.borrow()[0][2], "on");
        set_test_runner(None);
        set_test_current(None);
    }

    #[test]
    fn bl2109_the_greeters_keys_are_the_ones_written() {
        let text = MIXED.to_json();
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        for (k, want) in [("reduce_motion", true), ("reduce_transparency", false), ("large_text", true), ("high_contrast", false), ("on_screen_keyboard", true)] {
            assert_eq!(v[k], want, "{k}");
        }
        assert!(Flags::from_json("not json").is_none() && Flags::from_json("[1]").is_none());
    }
}
