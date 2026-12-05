//! BL1994 / BL1995 (Files side): Browse as administrator through the helper on a private bus with a fake polkit.
use crate::batch2_harness::*;
use crate::controls::Act;
use crate::rootview::TEST_BUS;
use sankasi_files_helper::*;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

struct FakePolkit(Mutex<Decision>, AtomicUsize);
impl Authority for FakePolkit {
    fn check(&self, _: &str, _: &str) -> Decision {
        self.1.fetch_add(1, Ordering::SeqCst);
        *self.0.lock().unwrap()
    }
}
struct Fixed(AtomicU64);
impl Clock for Fixed {
    fn now(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
}

struct Env {
    daemon: Child,
    _conn: zbus::blocking::Connection,
    polkit: Arc<FakePolkit>,
    _audit: tempfile::TempDir,
}
impl Drop for Env {
    fn drop(&mut self) {
        TEST_BUS.with(|b| *b.borrow_mut() = None);
        let _ = self.daemon.kill();
        let _ = self.daemon.wait();
    }
}

fn env(d: Decision) -> Env {
    let mut daemon = Command::new("dbus-daemon").args(["--session", "--nofork", "--print-address=1"]).stdout(Stdio::piped()).spawn().expect("dbus-daemon");
    let mut address = String::new();
    BufReader::new(daemon.stdout.take().unwrap()).read_line(&mut address).unwrap();
    let address = address.trim().to_string();
    let polkit = Arc::new(FakePolkit(Mutex::new(d), AtomicUsize::new(0)));
    let audit = tempfile::tempdir().unwrap();
    let helper = Arc::new(Helper::new(polkit.clone(), Arc::new(DbusCallers::at(&address)), Config { allowed_exes: vec![std::env::current_exe().unwrap()], audit_file: audit.path().join("a.log") }, Arc::new(Fixed(AtomicU64::new(1_000_000)))));
    let conn = zbus::blocking::connection::Builder::address(address.as_str()).unwrap().serve_at(OBJECT_PATH, Service(helper)).unwrap().name(BUS_NAME).unwrap().build().unwrap();
    TEST_BUS.with(|b| *b.borrow_mut() = Some(address));
    Env { daemon, _conn: conn, polkit, _audit: audit }
}

fn world() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let t = tempfile::tempdir().unwrap();
    let home = t.path().join("home");
    let vault = t.path().join("vault");
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(vault.join("keys")).unwrap();
    fs::write(vault.join("shadow.bak"), "root only").unwrap();
    fs::write(home.join("mine.txt"), "mine").unwrap();
    fs::create_dir(home.join("placeholder")).unwrap();
    (t, home, vault)
}

fn wait(w: &mut Win) {
    let deadline = std::time::Instant::now() + sankasi_test_timing::scaled(std::time::Duration::from_secs(20));
    while w.model.root_pending() && std::time::Instant::now() < deadline {
        w.model.poll_root(2_000_000);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(!w.model.root_pending(), "the helper answered");
}

fn select_folder(w: &mut Win, vault: &std::path::Path) {
    // the folder to browse is in the listing: put the vault beside what is shown
    let name = vault.file_name().unwrap().to_str().unwrap().to_string();
    w.model.navigate_to(vault.parent().unwrap().to_str().unwrap());
    w.select(&name);
}

#[test]
fn browse_as_administrator_lists_the_folder_in_the_view_under_the_root_banner_with_polkits_timer_and_allows_no_writes() {
    let (t, _home, vault) = world();
    let e = env(Decision::Allowed);
    let mut w = Win::new(t.path());
    select_folder(&mut w, &vault);
    w.model.browse_as_root();
    assert!(w.model.root_pending());
    wait(&mut w);
    assert_eq!(w.model.current_path_str(), vault.to_str().unwrap());
    let names: Vec<String> = w.model.entries().iter().map(|e| e.name.clone()).collect();
    assert!(names.contains(&"shadow.bak".to_string()) && names.contains(&"keys".to_string()), "{names:?}");
    assert!(w.model.entries().iter().find(|e| e.name == "keys").unwrap().is_dir);
    let s = w.model.root_session.clone().expect("the Root mode banner");
    assert!(s.banner_text().starts_with("Root mode: browsing") && s.banner_text().contains("as administrator"), "{}", s.banner_text());
    assert_eq!(s.expires_at(), 2_000_000 + 300, "the banner counts down polkit's five minutes");
    assert!(w.model.banner_visible());
    assert_eq!(e.polkit.1.load(Ordering::SeqCst), 1);
    // no write actions in the elevated view
    let before: Vec<_> = fs::read_dir(&vault).unwrap().map(|e| e.unwrap().file_name()).collect();
    w.select("shadow.bak");
    w.key(111, false, false, false); // Delete
    assert_eq!(w.model.error_message.as_deref(), Some("Administrator browsing is read-only: nothing can be changed here."));
    w.model.error_message = None;
    w.key(60, false, false, false); // F2: rename
    w.key(49, false, true, true); // Ctrl+Shift+N: new folder
    w.key(45, false, true, false); // Ctrl+X
    w.key(47, false, true, false); // Ctrl+V
    assert!(w.model.active_dialog.is_none() && w.model.inline_rename.is_none(), "no delete dialog and no rename field");
    let after: Vec<_> = fs::read_dir(&vault).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(before.len(), after.len());
    assert!(vault.join("shadow.bak").exists() && !vault.join("New Folder").exists());
    assert!(w.model.compress_with_progress("zip").is_err());
    // leaving the folder ends it
    w.model.navigate_to(t.path().to_str().unwrap());
    assert!(w.model.root_session.is_none() && !w.model.root_read_only());
}

#[test]
fn cancelling_the_authentication_leaves_the_previous_folder_and_selection_untouched() {
    let (t, home, vault) = world();
    let _e = env(Decision::Cancelled);
    let mut w = Win::new(&home);
    w.select("mine.txt");
    let sel_before = w.model.selected_name();
    // browse the vault from a listing that shows it
    w.model.navigate_to(t.path().to_str().unwrap());
    w.select("vault");
    w.model.browse_as_root();
    wait(&mut w);
    assert_eq!(w.model.current_path_str(), t.path().to_str().unwrap(), "still where it was");
    assert_eq!(w.model.selected_name().as_deref(), Some("vault"), "and the selection is kept");
    assert!(w.model.root_session.is_none() && !w.model.root_read_only());
    assert!(w.model.error_message.is_none(), "a cancel is not an error");
    let _ = (sel_before, vault);
}

#[test]
fn a_refusal_is_said_in_words_and_changes_nothing() {
    let (t, _home, vault) = world();
    let _e = env(Decision::Denied);
    let mut w = Win::new(t.path());
    select_folder(&mut w, &vault);
    w.model.browse_as_root();
    wait(&mut w);
    assert_eq!(w.model.error_message.as_deref(), Some("Administrator access was not authorised."));
    assert_eq!(w.model.current_path_str(), t.path().to_str().unwrap());
    // no helper at all
    let (t2, _h2, vault2) = world();
    let mut b = Command::new("dbus-daemon").args(["--session", "--nofork", "--print-address=1"]).stdout(Stdio::piped()).spawn().unwrap();
    let mut address = String::new();
    BufReader::new(b.stdout.take().unwrap()).read_line(&mut address).unwrap();
    TEST_BUS.with(|x| *x.borrow_mut() = Some(address.trim().to_string()));
    let mut w2 = Win::new(t2.path());
    select_folder(&mut w2, &vault2);
    w2.model.browse_as_root();
    wait(&mut w2);
    assert!(w2.model.error_message.as_deref().unwrap().contains("not installed"), "{:?}", w2.model.error_message);
    TEST_BUS.with(|x| *x.borrow_mut() = None);
    let _ = b.kill();
    let _ = b.wait();
}

#[test]
fn a_big_folder_arrives_page_by_page_into_the_view() {
    let (t, _home, vault) = world();
    for i in 0..12_000 {
        fs::write(vault.join(format!("f{i:05}")), b"x").unwrap();
    }
    let _e = env(Decision::Allowed);
    let mut w = Win::new(t.path());
    select_folder(&mut w, &vault);
    w.model.browse_as_root();
    wait(&mut w);
    let v = w.model.root_view.clone().unwrap();
    assert_eq!(v.total, 12_002);
    assert_eq!(w.model.entries().len(), 12_002, "every page was appended");
    assert_eq!(v.loaded, 12_002);
}

#[test]
fn the_elevated_view_ends_when_polkit_stops_keeping_the_authorisation() {
    let (t, _home, vault) = world();
    let _e = env(Decision::Allowed);
    let mut w = Win::new(t.path());
    select_folder(&mut w, &vault);
    w.model.browse_as_root();
    wait(&mut w);
    let expires = w.model.root_session.as_ref().unwrap().expires_at();
    // activity does not stretch polkit's window
    w.model.root_touch(expires - 10);
    w.model.root_tick(expires - 1);
    assert!(w.model.root_session.is_some());
    w.model.root_tick(expires);
    assert!(w.model.root_session.is_none() && !w.model.root_read_only(), "the banner timer and the view end together");
    assert!(w.model.op_notice.as_deref().unwrap().contains("Root mode ended"));
    let _ = Act::Search;
}
