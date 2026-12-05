//! BL1992 to BL1997 and BL2040 against a private bus, a fake polkit and an injected clock.
use sankasi_files_helper::*;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

struct Fake {
    decision: Mutex<Decision>,
    prompts: AtomicUsize,
}
impl Fake {
    fn new(d: Decision) -> Arc<Fake> {
        Arc::new(Fake { decision: Mutex::new(d), prompts: AtomicUsize::new(0) })
    }
    fn prompts(&self) -> usize {
        self.prompts.load(Ordering::SeqCst)
    }
}
impl Authority for Fake {
    fn check(&self, _bus_name: &str, action: &str) -> Decision {
        assert_eq!(action, "org.sankasi.files.browse-root");
        self.prompts.fetch_add(1, Ordering::SeqCst);
        *self.decision.lock().unwrap()
    }
}

struct Manual(AtomicU64);
impl Manual {
    fn at(t: u64) -> Arc<Manual> {
        Arc::new(Manual(AtomicU64::new(t)))
    }
    fn advance(&self, s: u64) {
        self.0.fetch_add(s, Ordering::SeqCst);
    }
}
impl Clock for Manual {
    fn now(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
}

struct ThisProcess;
impl Callers for ThisProcess {
    fn identify(&self, _bus_name: &str) -> Result<Caller, String> {
        identify_pid(std::process::id() as i32, unsafe { libc::geteuid() })
    }
}

struct Bus {
    daemon: Child,
    address: String,
    _conn: Option<zbus::blocking::Connection>,
}
impl Drop for Bus {
    fn drop(&mut self) {
        let _ = self.daemon.kill();
        let _ = self.daemon.wait();
    }
}

fn bus() -> Bus {
    let mut daemon = Command::new("dbus-daemon").args(["--session", "--nofork", "--print-address=1"]).stdout(Stdio::piped()).spawn().expect("dbus-daemon");
    let mut address = String::new();
    BufReader::new(daemon.stdout.take().unwrap()).read_line(&mut address).unwrap();
    Bus { daemon, address: address.trim().to_string(), _conn: None }
}

fn serve(bus: &mut Bus, helper: Arc<Helper>) {
    bus._conn = Some(zbus::blocking::connection::Builder::address(bus.address.as_str()).unwrap().serve_at(OBJECT_PATH, Service(helper)).unwrap().name(BUS_NAME).unwrap().build().unwrap());
}

fn cfg(audit: &Path, allowed: Vec<PathBuf>) -> Config {
    Config { allowed_exes: allowed, audit_file: audit.join("audit.log") }
}

fn me() -> PathBuf {
    std::env::current_exe().unwrap()
}

fn service(allowed: Vec<PathBuf>, d: Decision, audit: &Path) -> (Bus, Arc<Fake>, Arc<Manual>, Client) {
    let mut b = bus();
    let fake = Fake::new(d);
    let clock = Manual::at(1_000_000);
    let helper = Arc::new(Helper::new(fake.clone(), Arc::new(DbusCallers::at(&b.address)), cfg(audit, allowed), clock.clone()));
    serve(&mut b, helper);
    let client = Client::connect(Some(&b.address)).unwrap();
    (b, fake, clock, client)
}

fn fixture() -> tempfile::TempDir {
    let t = tempfile::tempdir().unwrap();
    std::fs::create_dir(t.path().join("sub")).unwrap();
    std::fs::write(t.path().join("secret-plan.txt"), "twelve bytes").unwrap();
    std::fs::write(t.path().join("sub/inner.txt"), "i").unwrap();
    t
}

fn named(e: ClientError) -> String {
    match e {
        ClientError::Service { name, .. } => name,
        other => format!("{other:?}"),
    }
}

// ---- BL1992 ---------------------------------------------------------------------------------------------------------------

#[test]
fn an_allowed_call_lists_names_kinds_sizes_modes_and_owners_and_a_denied_one_is_an_authorisation_error() {
    let t = fixture();
    let audit = tempfile::tempdir().unwrap();
    let (_b, fake, _c, client) = service(vec![me()], Decision::Allowed, audit.path());
    let page = client.list_dir(t.path(), 0, 100).unwrap();
    assert_eq!(page.total, 2);
    let by: std::collections::HashMap<_, _> = page.entries.iter().map(|e| (e.name.as_str(), e)).collect();
    assert_eq!((by["secret-plan.txt"].kind.as_str(), by["secret-plan.txt"].size), ("file", 12));
    assert_eq!(by["sub"].kind, "dir");
    assert_eq!(by["secret-plan.txt"].uid, unsafe { libc::geteuid() });
    assert!(!by["secret-plan.txt"].owner.is_empty() && by["secret-plan.txt"].mode & 0o400 != 0);
    assert_eq!(fake.prompts(), 1);
    // the same helper, now refused by polkit
    let audit2 = tempfile::tempdir().unwrap();
    let (_b2, _f2, _c2, client2) = service(vec![me()], Decision::Denied, audit2.path());
    assert_eq!(named(client2.list_dir(t.path(), 0, 100).unwrap_err()), "NotAuthorized");
    // a dismissed prompt is its own answer
    let (_b3, _f3, _c3, client3) = service(vec![me()], Decision::Cancelled, audit2.path());
    assert_eq!(client3.list_dir(t.path(), 0, 100).unwrap_err(), ClientError::Cancelled);
}

#[test]
fn the_interface_has_one_method_and_nothing_that_writes() {
    let audit = tempfile::tempdir().unwrap();
    let (b, _f, _c, _client) = service(vec![me()], Decision::Allowed, audit.path());
    let conn = zbus::blocking::connection::Builder::address(b.address.as_str()).unwrap().build().unwrap();
    let reply = conn.call_method(Some(BUS_NAME), OBJECT_PATH, Some("org.freedesktop.DBus.Introspectable"), "Introspect", &()).unwrap();
    let xml: String = reply.body().deserialize().unwrap();
    let ours = xml.split("<interface name=\"org.sankasi.FilesHelper1\">").nth(1).unwrap().split("</interface>").next().unwrap();
    assert_eq!(ours.matches("<method name=").count(), 1, "{ours}");
    assert!(ours.contains("<method name=\"ListDir\">"));
    for bad in ["Write", "Rename", "Delete", "Remove", "Create", "Chmod", "Chown", "Move", "Copy", "Open", "Read"] {
        assert!(!ours.contains(bad), "{bad} in {ours}");
    }
    // calling something that is not there is an error, not an effect
    assert!(conn.call_method(Some(BUS_NAME), OBJECT_PATH, Some(BUS_NAME), "DeleteFile", &("/tmp/x",)).is_err());
}

// ---- BL1993 ---------------------------------------------------------------------------------------------------------------

#[test]
fn symlinks_dot_dot_and_pseudo_filesystems_are_refused_by_name_and_a_normal_folder_lists() {
    let t = fixture();
    std::os::unix::fs::symlink("/etc", t.path().join("to-etc")).unwrap();
    std::os::unix::fs::symlink("sub", t.path().join("to-sub")).unwrap();
    assert_eq!(list_dir(&t.path().join("to-etc"), 0, 10).unwrap_err(), Refusal::Symlink);
    assert_eq!(list_dir(&t.path().join("to-sub"), 0, 10).unwrap_err(), Refusal::Symlink, "even a link that stays inside is not followed");
    assert_eq!(list_dir(&t.path().join("sub/../sub"), 0, 10).unwrap_err(), Refusal::DotDot);
    assert_eq!(list_dir(&t.path().join("./sub"), 0, 10).unwrap_err(), Refusal::DotDot);
    assert!(matches!(list_dir(Path::new("/proc/self"), 0, 10).unwrap_err(), Refusal::Pseudo("/proc")));
    assert!(matches!(list_dir(Path::new("/sys/kernel"), 0, 10).unwrap_err(), Refusal::Pseudo("/sys")));
    assert!(matches!(list_dir(Path::new("/dev"), 0, 10).unwrap_err(), Refusal::Pseudo("/dev")));
    assert_eq!(list_dir(Path::new("relative/dir"), 0, 10).unwrap_err(), Refusal::NotAbsolute);
    assert_eq!(list_dir(&t.path().join("nope"), 0, 10).unwrap_err(), Refusal::NotFound);
    assert_eq!(list_dir(&t.path().join("secret-plan.txt"), 0, 10).unwrap_err(), Refusal::NotADirectory);
    let ok = list_dir(&t.path().join("sub"), 0, 10).unwrap();
    assert_eq!(ok.entries.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["inner.txt"]);
    // the named errors reach the caller over the bus
    let audit = tempfile::tempdir().unwrap();
    let (_b, _f, _c, client) = service(vec![me()], Decision::Allowed, audit.path());
    assert_eq!(named(client.list_dir(&t.path().join("to-etc"), 0, 10).unwrap_err()), "SymlinkRefused");
    assert_eq!(named(client.list_dir(&t.path().join("sub/../sub"), 0, 10).unwrap_err()), "DotDotRefused");
    assert_eq!(named(client.list_dir(Path::new("/proc/self"), 0, 10).unwrap_err()), "PseudoFilesystemRefused");
}

#[test]
fn swapping_a_directory_for_a_symlink_between_calls_never_returns_entries_from_outside() {
    let t = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("OUTSIDE-ONLY.txt"), "x").unwrap();
    std::fs::create_dir(t.path().join("d")).unwrap();
    std::fs::write(t.path().join("d/inside.txt"), "i").unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let swapper = {
        let (stop, root, target) = (stop.clone(), t.path().to_path_buf(), outside.path().to_path_buf());
        std::thread::spawn(move || {
            while !stop.load(Ordering::SeqCst) {
                let _ = std::fs::rename(root.join("d"), root.join("d.real"));
                let _ = std::os::unix::fs::symlink(&target, root.join("d"));
                let _ = std::fs::remove_file(root.join("d"));
                let _ = std::fs::rename(root.join("d.real"), root.join("d"));
            }
        })
    };
    let (mut ok, mut refused) = (0, 0);
    for _ in 0..3000 {
        match list_dir(&t.path().join("d"), 0, 10) {
            Ok(p) => {
                assert!(p.entries.iter().all(|e| e.name != "OUTSIDE-ONLY.txt"), "listed from outside");
                ok += 1;
            }
            Err(_) => refused += 1,
        }
    }
    stop.store(true, Ordering::SeqCst);
    swapper.join().unwrap();
    assert!(ok + refused == 3000 && ok > 0);
}

// ---- BL1995 ---------------------------------------------------------------------------------------------------------------

#[test]
fn authorisation_is_kept_five_minutes_the_banner_timer_matches_and_the_helper_exits_after_sixty_idle_seconds() {
    let t = fixture();
    let audit = tempfile::tempdir().unwrap();
    let fake = Fake::new(Decision::Allowed);
    let clock = Manual::at(5_000);
    let make = |fake: Arc<Fake>, clock: Arc<Manual>| Helper::new(fake, Arc::new(ThisProcess), cfg(audit.path(), vec![me()]), clock);
    let helper = make(fake.clone(), clock.clone());
    let first = helper.list(":1.1", t.path(), 0, 10).unwrap();
    assert_eq!((fake.prompts(), first.auth_valid_secs), (1, 300));
    clock.advance(200);
    let second = helper.list(":1.1", t.path(), 0, 10).unwrap();
    assert_eq!(fake.prompts(), 1, "a second call inside five minutes does not ask again");
    assert_eq!(second.auth_valid_secs, 100, "the banner timer counts down with polkit's keep window");
    clock.advance(101); // 301 s after the grant
    helper.list(":1.1", t.path(), 0, 10).unwrap();
    assert_eq!(fake.prompts(), 2, "after five minutes it asks again");
    // the retention is polkit's: the policy file keeps the admin authentication for the active session
    let policy = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../image/polkit/org.sankasi.files.policy")).unwrap();
    let action = policy.split("org.sankasi.files.browse-root").nth(1).expect("the action is in the policy file");
    assert!(action.split("</action>").next().unwrap().contains("<allow_active>auth_admin_keep</allow_active>"));
    assert_eq!(AUTH_RETENTION_SECS, 300);
    // idle exit
    let clock2 = Manual::at(10_000);
    let idle = Arc::new(make(Fake::new(Decision::Allowed), clock2.clone()));
    clock2.advance(59);
    assert!(!idle.idle_expired());
    idle.list(":1.1", t.path(), 0, 10).unwrap(); // a request resets the timer
    clock2.advance(59);
    assert!(!idle.idle_expired());
    let ticker = {
        let c = clock2.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(50));
            c.advance(1);
        })
    };
    wait_until_idle(&idle, &*clock2, std::time::Duration::from_millis(5));
    ticker.join().unwrap();
    assert!(idle.idle_expired(), "it returned (the process exits) after 60 idle seconds");
    // the next call finds a fresh helper (the bus starts the service again) that works from scratch
    let restarted = make(Fake::new(Decision::Allowed), Manual::at(20_000));
    assert_eq!(restarted.list(":1.1", t.path(), 0, 10).unwrap().total, 2);
}

// ---- BL1996 ---------------------------------------------------------------------------------------------------------------

fn rss_kb() -> u64 {
    std::fs::read_to_string("/proc/self/status").unwrap().lines().find(|l| l.starts_with("VmRSS:")).and_then(|l| l.split_whitespace().nth(1)?.parse().ok()).unwrap_or(0)
}

#[test]
fn twenty_thousand_files_list_in_four_consistent_pages_without_much_memory_and_cancel_stops_more() {
    let t = tempfile::tempdir().unwrap();
    for i in 0..20_000 {
        std::fs::write(t.path().join(format!("file_{i:05}.txt")), b"x").unwrap();
    }
    let audit = tempfile::tempdir().unwrap();
    let (_b, _f, _c, client) = service(vec![me()], Decision::Allowed, audit.path());
    let before = rss_kb();
    let mut pages = Vec::new();
    let total = client.list_all(t.path(), &AtomicBool::new(false), |p| pages.push((p.entries.len(), p.next, p.total, p.entries.first().map(|e| e.name.clone()), p.entries.last().map(|e| e.name.clone())))).unwrap();
    assert_eq!(total, 20_000);
    assert_eq!(pages.len(), 4);
    assert_eq!(pages.iter().map(|p| p.0).collect::<Vec<_>>(), [5000; 4]);
    assert_eq!(pages.iter().map(|p| p.1).collect::<Vec<_>>(), [Some(5000), Some(10_000), Some(15_000), None], "cursors are consistent");
    assert!(pages.iter().all(|p| p.2 == 20_000));
    assert_eq!(pages[0].3.as_deref(), Some("file_00000.txt"));
    assert_eq!(pages[3].4.as_deref(), Some("file_19999.txt"));
    // no duplicates and nothing missing
    let mut seen = std::collections::HashSet::new();
    client.list_all(t.path(), &AtomicBool::new(false), |p| p.entries.iter().for_each(|e| assert!(seen.insert(e.name.clone()), "duplicate {}", e.name))).unwrap();
    assert_eq!(seen.len(), 20_000);
    let grown = rss_kb().saturating_sub(before);
    assert!(grown < 64 * 1024, "peak memory grew by {grown} kB");
    // a limit above the maximum is cut to it
    assert_eq!(client.list_dir(t.path(), 0, 1_000_000).unwrap().entries.len(), 5000);
    // cancelling stops further pages
    let stop = AtomicBool::new(false);
    let mut got = 0;
    let r = client.list_all(t.path(), &stop, |_| {
        got += 1;
        stop.store(true, Ordering::SeqCst);
    });
    assert_eq!(r, Err(ClientError::Stopped));
    assert_eq!(got, 1, "no page after the cancel");
}

// ---- BL1997 ---------------------------------------------------------------------------------------------------------------

#[test]
fn every_call_writes_one_audit_entry_with_uid_path_decision_and_count_and_no_file_names() {
    let t = fixture();
    let audit = tempfile::tempdir().unwrap();
    let (_b, fake, _c, client) = service(vec![me()], Decision::Allowed, audit.path());
    client.list_dir(t.path(), 0, 10).unwrap();
    *fake.decision.lock().unwrap() = Decision::Denied;
    // a new caller key would be needed to ask again; a different path on a fresh helper shows the denied entry
    let audit2 = tempfile::tempdir().unwrap();
    let (_b2, _f2, _c2, client2) = service(vec![me()], Decision::Denied, audit2.path());
    assert!(client2.list_dir(t.path(), 0, 10).is_err());
    let allowed: Vec<serde_json::Value> = std::fs::read_to_string(audit.path().join("audit.log")).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    let denied: Vec<serde_json::Value> = std::fs::read_to_string(audit2.path().join("audit.log")).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    assert_eq!((allowed.len(), denied.len()), (1, 1), "one entry per call");
    let uid = unsafe { libc::geteuid() } as u64;
    assert_eq!((allowed[0]["decision"].as_str(), allowed[0]["count"].as_u64(), allowed[0]["uid"].as_u64()), (Some("allowed"), Some(2), Some(uid)));
    assert_eq!(allowed[0]["path"].as_str(), Some(t.path().to_str().unwrap()));
    assert_eq!((denied[0]["decision"].as_str(), denied[0]["count"].is_null()), (Some("denied"), true));
    for f in [audit.path(), audit2.path()] {
        let raw = std::fs::read_to_string(f.join("audit.log")).unwrap();
        for name in ["secret-plan", "inner.txt", "sub\""] {
            assert!(!raw.contains(name), "{name} in the audit log: {raw}");
        }
    }
}

// ---- BL2040 ---------------------------------------------------------------------------------------------------------------

#[test]
fn only_the_files_executable_reaches_polkit_and_any_other_caller_is_refused_before_a_prompt() {
    let t = fixture();
    let audit = tempfile::tempdir().unwrap();
    // the Files binary's identity (here: this executable) reaches the polkit step
    let (_b, fake, _c, client) = service(vec![me()], Decision::Allowed, audit.path());
    client.list_dir(t.path(), 0, 10).unwrap();
    assert_eq!(fake.prompts(), 1);
    // a helper that only trusts /usr/bin/sankasi-files treats this process as a stranger
    let audit2 = tempfile::tempdir().unwrap();
    let (b2, fake2, _c2, client2) = service(vec![PathBuf::from("/usr/bin/sankasi-files")], Decision::Allowed, audit2.path());
    let err = client2.list_dir(t.path(), 0, 10).unwrap_err();
    assert_eq!(named(err), "CallerRefused");
    assert_eq!(fake2.prompts(), 0, "refused before any polkit prompt, though the user could have authorised");
    let log = std::fs::read_to_string(audit2.path().join("audit.log")).unwrap();
    assert!(log.contains("refused_caller"));
    // a real second program: busctl is a different executable
    if let Ok(out) = Command::new("busctl").args(["--address", &b2.address, "call", BUS_NAME, OBJECT_PATH, BUS_NAME, "ListDir", "stu", t.path().to_str().unwrap(), "0", "10"]).output() {
        let text = String::from_utf8_lossy(&out.stderr).to_string() + &String::from_utf8_lossy(&out.stdout);
        if !text.contains("not found") {
            assert!(text.contains("may not use the administrator browsing helper"), "{text}");
        }
    }
    assert_eq!(fake2.prompts(), 0);
}
