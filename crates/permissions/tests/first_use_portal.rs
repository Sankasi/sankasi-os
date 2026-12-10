//! BL2843: the files prompt's answer becomes portal handles scoped to the chosen folder: read-only gives a read handle that cannot
//! write; read and write gives a separate write handle; another folder and an unanswered prompt give nothing; revoking stops them.
#![cfg(feature = "service")]
use sankasi_caller_identity::Holder;
use sankasi_permissions::consent::*;
use sankasi_permissions::first_use::*;
use sankasi_permissions::portal::*;
#[allow(unused_imports)] // BL4845 warnings sweep
use sankasi_permissions::{parse, Access, Grant};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

struct App;
impl Registry for App {
    fn facts(&self, _u: u32, _w: &Who) -> Option<AppFacts> {
        Some(AppFacts { name: "App".into(), publisher: "Pub".into(), ceiling: vec![parse("files.read").unwrap(), parse("files.write").unwrap()] })
    }
}

struct Direct(Mutex<Book>);
impl Consent for Direct {
    fn check(&self, q: &Query) -> Answer {
        self.0.lock().unwrap().check(q, 100)
    }
    fn allow_gesture(&self, who: &Who, what: &Grant, how: HowLong, by: &str) -> Result<u64, String> {
        self.0.lock().unwrap().allow_gesture(1000, who, what, how, by, 100)
    }
}

struct T {
    _d: tempfile::TempDir,
    home: PathBuf,
    consent: Arc<Direct>,
    portal: Portal,
}

fn setup() -> T {
    let d = tempfile::tempdir().unwrap();
    let home = d.path().join("home");
    for f in ["Documents/a.txt", "Pictures/p.png", ".ssh/id_ed25519"] {
        let p = home.join(f);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, f).unwrap();
    }
    let key = Ed25519Key::load_or_create(&d.path().join("k")).unwrap();
    let consent = Arc::new(Direct(Mutex::new(Book::open(d.path().join("log"), Box::new(key), Box::new(App)))));
    let portal = Portal::new(home.clone(), 1000, "s1".into(), consent.clone());
    T { _d: d, home, consent, portal }
}

fn app() -> Who {
    Who { signer: "devkey".into(), app_id: "app".into() }
}

fn me() -> sankasi_caller_identity::CallerIdentity {
    thread_local! {
        static PAIR: (UnixStream, UnixStream) = UnixStream::pair().unwrap();
    }
    PAIR.with(|p| sankasi_caller_identity::CallerIdentity::of(&p.0).unwrap())
}

fn request(scope: FileScope, mode: FileMode) -> Request {
    Request { user: 1000, who: app(), session: "s1".into(), ask: Ask::Files { scope, mode }, purpose: None }
}

fn answer(t: &T, scope: FileScope, asked: FileMode, chosen: FileMode) {
    let r = request(scope, asked);
    let mut b = t.consent.0.lock().unwrap();
    assert!(matches!(first_use(&mut b, &r, 100), Flow::Ask(_)));
    complete(&mut b, &r, &Decision { outcome: Outcome::Allow(Selection::Files(chosen)), remember: true }, 100).unwrap();
}

#[test]
fn a_read_only_answer_gives_one_read_handle_on_the_folder_that_cannot_write() {
    let t = setup();
    // nothing answered: nothing given
    assert!(t.portal.grant_scope(&app(), FileScope::Documents, FileMode::ReadOnly, &Holder::this_process).is_err());
    answer(&t, FileScope::Documents, FileMode::ReadOnly, FileMode::ReadOnly);
    let hs = t.portal.grant_scope(&app(), FileScope::Documents, FileMode::ReadOnly, &Holder::this_process).unwrap();
    assert_eq!(hs.len(), 1);
    let h = hs[0]["handle"].as_str().unwrap().to_string();
    assert_eq!(hs[0]["access"], "read");
    assert_eq!(t.portal.read(&me(), &app(), &h, "a.txt", 0, 100).unwrap(), b"Documents/a.txt");
    assert!(t.portal.write(&me(), &app(), &h, "new.txt", 0, b"x").is_err(), "read-only: the write is refused");
    assert!(!t.home.join("Documents/new.txt").exists());
    // the write handle was never granted, so asking for read and write fails on the write
    assert!(t.portal.grant_scope(&app(), FileScope::Documents, FileMode::ReadWrite, &Holder::this_process).is_err());
    // the scope is the folder: Pictures was not answered
    assert!(t.portal.grant_scope(&app(), FileScope::Pictures, FileMode::ReadOnly, &Holder::this_process).is_err());
    assert!(t.portal.read(&me(), &app(), &h, "../Pictures/p.png", 0, 10).is_err(), "and the handle does not leave its folder");
}

#[test]
fn a_read_and_write_answer_gives_separate_read_and_write_handles() {
    let t = setup();
    answer(&t, FileScope::Pictures, FileMode::ReadWrite, FileMode::ReadWrite);
    let hs = t.portal.grant_scope(&app(), FileScope::Pictures, FileMode::ReadWrite, &Holder::this_process).unwrap();
    assert_eq!(hs.len(), 2);
    let find = |a: &str| hs.iter().find(|h| h["access"] == a).unwrap()["handle"].as_str().unwrap().to_string();
    let (r, w) = (find("read"), find("write"));
    assert_eq!(t.portal.write(&me(), &app(), &w, "new.txt", 0, b"hello").unwrap(), 5);
    assert_eq!(std::fs::read(t.home.join("Pictures/new.txt")).unwrap(), b"hello");
    assert!(t.portal.read(&me(), &app(), &r, "new.txt", 0, 5).is_ok());
    assert!(t.portal.write(&me(), &app(), &r, "x.txt", 0, b"x").is_err(), "the read handle cannot write");
}

#[test]
fn revoking_in_settings_stops_the_handles_at_the_next_operation() {
    let t = setup();
    answer(&t, FileScope::Pictures, FileMode::ReadWrite, FileMode::ReadWrite);
    let hs = t.portal.grant_scope(&app(), FileScope::Pictures, FileMode::ReadOnly, &Holder::this_process).unwrap();
    let h = hs[0]["handle"].as_str().unwrap().to_string();
    assert!(t.portal.read(&me(), &app(), &h, "p.png", 0, 10).is_ok());
    revoke(&mut t.consent.0.lock().unwrap(), 1000, &app(), Kind::Files, 101).unwrap();
    assert!(t.portal.read(&me(), &app(), &h, "p.png", 0, 10).is_err(), "revoked: the handle no longer works");
    assert!(t.portal.grant_scope(&app(), FileScope::Pictures, FileMode::ReadOnly, &Holder::this_process).is_err());
}
