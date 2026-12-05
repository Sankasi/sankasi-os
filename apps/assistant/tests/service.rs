//! BL1923 (the service skeleton), BL1982 (plan scope validation) and BL1932 (the data boundary), over a real private
//! session bus with a deterministic fake backend.
use sankasi_assistant::*;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Fake {
    reply: Mutex<String>,
    seen: Mutex<Vec<BackendInput>>,
    cancelled: Mutex<Vec<String>>,
}
impl Fake {
    fn say(&self, s: impl Into<String>) {
        *self.reply.lock().unwrap() = s.into();
    }
}
impl Backend for Fake {
    fn propose(&self, input: &BackendInput) -> Result<String, BackendError> {
        self.seen.lock().unwrap().push(input.clone());
        Ok(self.reply.lock().unwrap().clone())
    }
    fn cancel(&self, id: &str) {
        self.cancelled.lock().unwrap().push(id.to_string());
    }
}

struct Toggle(AtomicBool);
impl Settings for Toggle {
    fn enabled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
    fn set_enabled(&self, on: bool) -> Result<(), String> {
        self.0.store(on, Ordering::SeqCst);
        Ok(())
    }
}

struct Bus {
    daemon: Child,
    address: String,
    _conn: zbus::blocking::Connection,
}
impl Drop for Bus {
    fn drop(&mut self) {
        let _ = self.daemon.kill();
        let _ = self.daemon.wait();
    }
}

fn start(backend: Arc<Fake>, enabled: bool, roots: Vec<PathBuf>) -> (Bus, Arc<Toggle>) {
    let mut daemon = Command::new("dbus-daemon").args(["--session", "--nofork", "--print-address=1"]).stdout(Stdio::piped()).spawn().expect("dbus-daemon");
    let mut address = String::new();
    BufReader::new(daemon.stdout.take().unwrap()).read_line(&mut address).unwrap();
    let address = address.trim().to_string();
    let toggle = Arc::new(Toggle(AtomicBool::new(enabled)));
    let service = Service::new(backend, toggle.clone(), Scope::new(roots));
    let conn = zbus::blocking::connection::Builder::address(address.as_str()).unwrap().serve_at(OBJECT_PATH, service).unwrap().name(BUS_NAME).unwrap().build().unwrap();
    (Bus { daemon, address, _conn: conn }, toggle)
}

fn plan_json(kind: &str, sources: &[&Path], target: Option<&Path>) -> String {
    serde_json::json!({
        "kind": kind, "sources": sources, "target": target, "overwrite": "keep_both",
        "required_rights": [], "explanation": "I would put the invoices together."
    })
    .to_string()
}

fn home() -> (tempfile::TempDir, PathBuf) {
    let t = tempfile::tempdir().unwrap();
    let home = t.path().join("me");
    std::fs::create_dir_all(home.join("Invoices")).unwrap();
    std::fs::write(home.join("a.pdf"), "a").unwrap();
    std::fs::write(home.join("b.pdf"), "b").unwrap();
    (t, home)
}

fn ctx(home: &Path) -> Context {
    Context { location: home.to_path_buf(), selection: vec![home.join("a.pdf")], snippets: vec![] }
}

fn named(e: ClientError) -> String {
    match e {
        ClientError::Service { name, .. } => name,
        other => panic!("a named service error was expected, got {other:?}"),
    }
}

#[test]
fn propose_returns_a_well_formed_plan_and_cancel_reaches_the_backend() {
    let (t, home) = home();
    let fake = Arc::new(Fake::default());
    let (bus, _) = start(fake.clone(), true, vec![home.clone()]);
    fake.say(plan_json("move", &[&home.join("a.pdf"), &home.join("b.pdf")], Some(&home.join("Invoices"))));
    let client = Client::connect(Some(&bus.address)).unwrap();
    let plan = client.propose("Put my invoices in the Invoices folder", &ctx(&home)).unwrap();
    assert_eq!(plan.kind, Kind::Move);
    assert_eq!(plan.sources, [home.join("a.pdf"), home.join("b.pdf")]);
    assert_eq!(plan.target, Some(home.join("Invoices")));
    assert_eq!(plan.overwrite, Overwrite::KeepBoth);
    assert_eq!(plan.explanation, "I would put the invoices together.");
    assert_eq!(plan.id, "plan-1");
    assert_eq!(fake.seen.lock().unwrap()[0].request, "Put my invoices in the Invoices folder");
    assert_eq!(fake.seen.lock().unwrap()[0].selection, [home.join("a.pdf")]);
    // the same request again is a new plan
    assert_eq!(client.propose("again", &ctx(&home)).unwrap().id, "plan-2");
    client.cancel("plan-1").unwrap();
    assert_eq!(*fake.cancelled.lock().unwrap(), ["plan-1"]);
    drop(t);
}

#[test]
fn a_backend_reply_that_is_not_an_operation_plan_is_refused_with_a_named_error() {
    let (_t, home) = home();
    let fake = Arc::new(Fake::default());
    let (bus, _) = start(fake.clone(), true, vec![home.clone()]);
    let client = Client::connect(Some(&bus.address)).unwrap();
    for bad in [
        "I think you should move your files".to_string(),
        r#"{"kind":"explode","sources":[],"overwrite":"skip","explanation":"x"}"#.to_string(),
        plan_json("copy", &[&home.join("a.pdf")], None), // a copy without a target
        plan_json("delete", &[], None),                  // no files
        plan_json("delete", &[&home.join("a.pdf")], Some(&home)), // a delete with a target
    ] {
        fake.say(bad.clone());
        let name = named(client.propose("x", &ctx(&home)).expect_err(&bad));
        assert_eq!(name, "InvalidPlan", "{bad}");
    }
}

#[test]
fn a_plan_outside_the_users_scope_or_under_protected_paths_is_refused_before_it_reaches_the_sheet() {
    let (t, home) = home();
    let other_home = t.path().join("someone-else");
    std::fs::create_dir_all(&other_home).unwrap();
    std::fs::write(other_home.join("secret.txt"), "s").unwrap();
    let fake = Arc::new(Fake::default());
    let (bus, _) = start(fake.clone(), true, vec![home.clone()]);
    let client = Client::connect(Some(&bus.address)).unwrap();
    let ask = |json: String| {
        fake.say(json);
        client.propose("x", &ctx(&home)).map_err(named)
    };
    assert_eq!(ask(plan_json("delete", &[Path::new("/etc/passwd")], None)), Err("ProtectedPath".into()));
    assert_eq!(ask(plan_json("copy", &[&home.join("a.pdf")], Some(Path::new("/usr/local")))), Err("ProtectedPath".into()));
    assert_eq!(ask(plan_json("copy", &[&home.join("a.pdf")], Some(&other_home))), Err("OutsideScope".into()), "another user's home");
    assert_eq!(ask(plan_json("copy", &[&other_home.join("secret.txt")], Some(&home))), Err("OutsideScope".into()));
    assert_eq!(ask(plan_json("move", &[Path::new("relative/a.pdf")], Some(&home))), Err("PathNotAbsolute".into()));
    let dotdot = home.join("Invoices/../../someone-else/secret.txt");
    assert_eq!(ask(plan_json("delete", &[&dotdot], None)), Err("PathNotAbsolute".into()), ".. is refused outright");
    // a link inside the home that leads out of it does not widen the scope
    std::os::unix::fs::symlink(&other_home, home.join("link-out")).unwrap();
    assert_eq!(ask(plan_json("copy", &[&home.join("a.pdf")], Some(&home.join("link-out")))), Err("OutsideScope".into()));
    // a plan inside the home passes
    let ok = ask(plan_json("copy", &[&home.join("a.pdf")], Some(&home.join("Invoices")))).unwrap();
    assert_eq!(ok.kind, Kind::Copy);
    // not readable by this user: refused too
    let locked = home.join("locked");
    std::fs::create_dir(&locked).unwrap();
    std::fs::write(locked.join("x"), "x").unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
    if unsafe { libc_geteuid() } != 0 {
        assert_eq!(ask(plan_json("delete", &[&locked.join("x")], None)), Err("NotPermitted".into()));
    }
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
}

unsafe fn libc_geteuid() -> u32 {
    extern "C" {
        fn geteuid() -> u32;
    }
    geteuid()
}

#[test]
fn nothing_reaches_the_backend_while_ask_sankasi_is_off_and_only_the_listed_snippets_once_it_is_on() {
    let (_t, home) = home();
    let fake = Arc::new(Fake::default());
    let (bus, toggle) = start(fake.clone(), false, vec![home.clone()]);
    fake.say(plan_json("copy", &[&home.join("a.pdf")], Some(&home.join("Invoices"))));
    let client = Client::connect(Some(&bus.address)).unwrap();
    let mut c = ctx(&home);
    c.snippets = vec![Snippet { path: home.join("a.pdf"), text: "Invoice 1: 100 EUR".into() }, Snippet { path: home.join("b.pdf"), text: "Invoice 2: 250 EUR, due Friday".into() }];
    // off: a named disabled error, and the backend was never called
    assert_eq!(named(client.propose("sort these", &c).unwrap_err()), "Disabled");
    assert!(fake.seen.lock().unwrap().is_empty(), "the backend recorded nothing");
    // on: the backend gets exactly the approved snippets
    toggle.0.store(true, Ordering::SeqCst);
    client.propose("sort these", &c).unwrap();
    let seen = fake.seen.lock().unwrap();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].snippets, c.snippets);
    let recorded: usize = seen[0].snippets.iter().map(|s| s.text.len()).sum();
    // the sentence shown before the first send matches what was recorded
    let d = Disclosure::of(&c.snippets);
    assert_eq!(d.bytes, recorded);
    assert_eq!(d.text(), format!("2 files and {recorded} bytes of text will be sent: a.pdf (18 bytes), b.pdf (30 bytes)."));
    assert!(Disclosure::of(&[]).text().starts_with("No file content will be sent"));
    drop(seen);
    // a request carrying more than the limit is refused whole
    c.snippets = vec![Snippet { path: home.join("a.pdf"), text: "x".repeat(MAX_SNIPPET_BYTES + 1) }];
    assert_eq!(named(client.propose("big", &c).unwrap_err()), "TooMuchData");
    assert_eq!(fake.seen.lock().unwrap().len(), 1);
}

#[test]
fn the_setting_is_the_settings_app_key_in_desktop_json_and_keeps_the_other_keys() {
    let d = tempfile::tempdir().unwrap();
    let file = d.path().join("sankasi/desktop.json");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, r#"{"theme":"dark","ask_sankasi_enabled":false,"night_light":true}"#).unwrap();
    let s = FileSettings { path: Some(file.clone()) };
    assert!(!s.enabled());
    // Settings flips its key
    std::fs::write(&file, r#"{"theme":"dark","ask_sankasi_enabled":true,"night_light":true}"#).unwrap();
    assert!(s.enabled());
    // the service writing it keeps everything else
    s.set_enabled(false).unwrap();
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(v["ask_sankasi_enabled"], false);
    assert_eq!((v["theme"].as_str(), v["night_light"].as_bool()), (Some("dark"), Some(true)));
    // no file at all: off
    assert!(!FileSettings { path: Some(d.path().join("none/desktop.json")) }.enabled());
}

#[test]
fn the_old_ask_sankasi_json_is_read_once_into_desktop_json_and_removed() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("sankasi");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(sankasi_env::legacy::ASSISTANT_FIRST_FILE), r#"{"enabled":true}"#).unwrap();
    std::fs::write(dir.join("desktop.json"), r#"{"theme":"dark"}"#).unwrap();
    let s = FileSettings { path: Some(dir.join("desktop.json")) };
    assert!(s.enabled(), "the earlier choice carries over");
    assert!(!dir.join(sankasi_env::legacy::ASSISTANT_FIRST_FILE).exists(), "the old file is gone");
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(dir.join("desktop.json")).unwrap()).unwrap();
    assert_eq!((v["ask_sankasi_enabled"].as_bool(), v["theme"].as_str()), (Some(true), Some("dark")));
    // a key Settings already wrote wins over a stale old file
    std::fs::write(dir.join(sankasi_env::legacy::ASSISTANT_FIRST_FILE), r#"{"enabled":true}"#).unwrap();
    std::fs::write(dir.join("desktop.json"), r#"{"ask_sankasi_enabled":false}"#).unwrap();
    assert!(!s.enabled());
    assert!(!dir.join(sankasi_env::legacy::ASSISTANT_FIRST_FILE).exists());
}

#[test]
fn toggling_in_settings_makes_propose_return_disabled_and_back() {
    let (_t, home) = home();
    let cfg = tempfile::tempdir().unwrap();
    let file = cfg.path().join("sankasi/desktop.json");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    let fake = Arc::new(Fake::default());
    // a real service over the real file settings
    let mut daemon = Command::new("dbus-daemon").args(["--session", "--nofork", "--print-address=1"]).stdout(Stdio::piped()).spawn().unwrap();
    let mut address = String::new();
    BufReader::new(daemon.stdout.take().unwrap()).read_line(&mut address).unwrap();
    let address = address.trim().to_string();
    let service = Service::new(fake.clone(), Arc::new(FileSettings { path: Some(file.clone()) }), Scope::new(vec![home.clone()]));
    let _conn = zbus::blocking::connection::Builder::address(address.as_str()).unwrap().serve_at(OBJECT_PATH, service).unwrap().name(BUS_NAME).unwrap().build().unwrap();
    fake.say(plan_json("copy", &[&home.join("a.pdf")], Some(&home.join("Invoices"))));
    let client = Client::connect(Some(&address)).unwrap();
    let c = ctx(&home);
    // Settings has never been touched: off
    assert_eq!(named(client.propose("x", &c).unwrap_err()), "Disabled");
    // Settings turns the switch on: it writes the key, then tells the service
    std::fs::write(&file, r#"{"ask_sankasi_enabled":true}"#).unwrap();
    client.set_enabled(true).unwrap();
    assert!(client.propose("x", &c).is_ok());
    // Settings turns it off: the very next request is refused, and the backend saw only the one request
    std::fs::write(&file, r#"{"ask_sankasi_enabled":false}"#).unwrap();
    client.set_enabled(false).unwrap();
    assert_eq!(named(client.propose("x", &c).unwrap_err()), "Disabled");
    assert_eq!(fake.seen.lock().unwrap().len(), 1);
    // even a service that was not told (it only reads the key) follows the switch
    std::fs::write(&file, r#"{"ask_sankasi_enabled":true}"#).unwrap();
    assert!(client.propose("x", &c).is_ok());
    // SetEnabled alone, without Settings having written anything, also moves it
    client.set_enabled(false).unwrap();
    assert_eq!(named(client.propose("x", &c).unwrap_err()), "Disabled");
    let _ = daemon.kill();
    let _ = daemon.wait();
}

#[test]
fn a_missing_service_is_unavailable() {
    let mut daemon = Command::new("dbus-daemon").args(["--session", "--nofork", "--print-address=1"]).stdout(Stdio::piped()).spawn().unwrap();
    let mut address = String::new();
    BufReader::new(daemon.stdout.take().unwrap()).read_line(&mut address).unwrap();
    let client = Client::connect(Some(address.trim())).unwrap();
    assert_eq!(client.propose("x", &Context::default()).unwrap_err(), ClientError::Unavailable);
    let _ = daemon.kill();
    let _ = daemon.wait();
}

/// A desktop.json the compositor has not migrated yet still carries the old key: the service reads it, and its next write
/// moves the value to the current key.
#[test]
fn a_desktop_json_not_migrated_yet_is_still_read() {
    use sankasi_assistant::Settings;
    let d = tempfile::tempdir().unwrap();
    let f = d.path().join("desktop.json");
    let old = sankasi_assistant::legacy_key(sankasi_assistant::SETTING_KEY);
    assert!(!old.is_empty());
    std::fs::write(&f, format!(r#"{{"{old}": true}}"#)).unwrap();
    let s = sankasi_assistant::FileSettings { path: Some(f.clone()) };
    assert!(s.enabled());
    s.set_enabled(false).unwrap();
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&f).unwrap()).unwrap();
    assert_eq!(v[sankasi_assistant::SETTING_KEY], false);
    assert!(v.get(old).is_none());
}
