//! S11: the file portal, against a hostile app. F12's acceptance: a low-trust app cannot enumerate home, or bulk export
//! a classified folder. F05's: a revoked handle stops at the next operation.
#![cfg(feature = "service")]
use sankasi_caller_identity::Holder;
use sankasi_permissions::consent::*;
use sankasi_permissions::portal::*;
use sankasi_permissions::transfer::Trust;
use sankasi_permissions::{parse, Access, Grant};
use serde_json::{json, Value};
use std::ffi::CString;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

struct All;
impl Registry for All {
    fn facts(&self, _u: u32, _w: &Who) -> Option<AppFacts> {
        Some(AppFacts {
            name: "App".into(),
            publisher: "Pub".into(),
            ceiling: vec![parse("files.read").unwrap(), parse("files.write").unwrap()],
        })
    }
}

/// The real book behind the portal, in this process.
struct Direct(Mutex<Book>);
impl Consent for Direct {
    fn check(&self, q: &Query) -> Answer {
        self.0.lock().unwrap().check(q, 100)
    }
    fn allow_gesture(
        &self,
        who: &Who,
        what: &Grant,
        how: HowLong,
        by: &str,
    ) -> Result<u64, String> {
        self.0
            .lock()
            .unwrap()
            .allow_gesture(1000, who, what, how, by, 100)
    }
}

struct T {
    _d: tempfile::TempDir,
    home: PathBuf,
    consent: Arc<Direct>,
    portal: Arc<Portal>,
}

fn setup() -> T {
    let d = tempfile::tempdir().unwrap();
    let home = d.path().join("home");
    for f in [
        "Documents/a.txt",
        "Documents/sub/b.txt",
        "Pictures/p.png",
        ".ssh/id_ed25519",
        ".config/sankasi/k",
        "other/x",
        "top.txt",
    ] {
        let p = home.join(f);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, f).unwrap();
    }
    let key = Ed25519Key::load_or_create(&d.path().join("k")).unwrap();
    let consent = Arc::new(Direct(Mutex::new(Book::open(
        d.path().join("log"),
        Box::new(key),
        Box::new(All),
    ))));
    let portal = Arc::new(Portal::new(
        home.clone(),
        1000,
        "s1".into(),
        consent.clone(),
    ));
    T {
        _d: d,
        home,
        consent,
        portal,
    }
}

fn dev(app: &str) -> Who {
    Who {
        signer: "devkey".into(),
        app_id: app.into(),
    }
}
fn plat(app: &str) -> Who {
    Who {
        signer: PLATFORM_SIGNER.into(),
        app_id: app.into(),
    }
}
fn mark(p: &Path, class: &str) {
    let c = CString::new(p.as_os_str().as_encoded_bytes()).unwrap();
    let n = CString::new(CLASS_ATTR).unwrap();
    // SAFETY: both strings are NUL-terminated; the value's length is passed
    let r = unsafe {
        libc::setxattr(
            c.as_ptr(),
            n.as_ptr(),
            class.as_ptr().cast(),
            class.len(),
            0,
        )
    };
    assert_eq!(
        r,
        0,
        "this test needs user xattrs on the temp folder: {}",
        std::io::Error::last_os_error()
    );
}
impl T {
    fn give(&self, who: &Who, rel: &str, a: Access) -> Result<String, String> {
        self.portal
            .grant(
                who,
                &self.home.join(rel),
                a,
                Gesture::Picker,
                Holder::this_process(),
            )
            .map(|v| v["handle"].as_str().unwrap().to_string())
    }
}

#[test]
fn the_shared_path_table() {
    let v: Value = serde_json::from_str(include_str!("portal_vectors.json")).unwrap();
    for c in v["paths"].as_array().unwrap() {
        let t = Trust::from_name(c["trust"].as_str().unwrap()).unwrap();
        assert_eq!(
            path_refusal(c["rel"].as_str().unwrap(), t).is_none(),
            c["allowed"].as_bool().unwrap(),
            "{c}"
        );
    }
}

#[test]
fn a_low_trust_app_cannot_be_given_home_hidden_folders_or_keys() {
    let t = setup();
    let app = dev("evil");
    assert!(t
        .give(&app, "", Access::Read)
        .unwrap_err()
        .contains("whole home"));
    assert!(t
        .give(&app, ".ssh", Access::Read)
        .unwrap_err()
        .contains("keys"));
    assert!(t
        .give(&app, ".ssh/id_ed25519", Access::Read)
        .unwrap_err()
        .contains("keys"));
    assert!(t.give(&app, ".config", Access::Read).is_err());
    // a link in home to a key is the key
    std::os::unix::fs::symlink(
        t.home.join(".ssh/id_ed25519"),
        t.home.join("Documents/link"),
    )
    .unwrap();
    assert!(t
        .give(&app, "Documents/link", Access::Read)
        .unwrap_err()
        .contains("keys"));
    // outside home
    assert!(t
        .portal
        .grant(
            &app,
            Path::new("/etc/passwd"),
            Access::Read,
            Gesture::Picker,
            Holder::this_process()
        )
        .is_err());
    // the platform's own apps can have home, but never the keys
    let code = plat("org.sankasi.code");
    assert!(t.give(&code, "", Access::Read).is_ok());
    assert!(t.give(&code, ".ssh", Access::Read).is_err());
}

#[test]
fn a_platform_app_given_home_still_cannot_reach_the_keys() {
    let t = setup();
    let code = plat("org.sankasi.code");
    let h = t.give(&code, "", Access::Read).unwrap();
    assert!(t
        .portal
        .read(&me(), &code, &h, ".ssh/id_ed25519", 0, 100)
        .is_err());
    assert!(t
        .portal
        .read(&me(), &code, &h, ".config/sankasi/k", 0, 100)
        .is_err());
    let names: Vec<String> = t
        .portal
        .list(&me(), &code, &h, "")
        .unwrap()
        .iter()
        .map(|e| e["name"].as_str().unwrap().to_string())
        .collect();
    assert!(!names.contains(&".ssh".to_string()), "{names:?}");
    assert!(names.contains(&"Documents".to_string()));
}

#[test]
fn a_handle_reaches_only_what_was_chosen() {
    let t = setup();
    let app = dev("app");
    let h = t.give(&app, "Documents", Access::Read).unwrap();
    assert_eq!(
        t.portal.read(&me(), &app, &h, "a.txt", 0, 100).unwrap(),
        b"Documents/a.txt"
    );
    assert_eq!(
        t.portal.read(&me(), &app, &h, "sub/b.txt", 0, 100).unwrap(),
        b"Documents/sub/b.txt"
    );
    let names: Vec<String> = t
        .portal
        .list(&me(), &app, &h, "")
        .unwrap()
        .iter()
        .map(|e| e["name"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(names, ["a.txt", "sub"]);
    for bad in [
        "../top.txt",
        "../.ssh/id_ed25519",
        "sub/../../top.txt",
        "/etc/passwd",
    ] {
        assert!(
            t.portal.read(&me(), &app, &h, bad, 0, 100).is_err(),
            "{bad}"
        );
    }
    assert!(t.portal.list(&me(), &app, &h, "..").is_err());
    // an app that made a link inside its own folder gets nothing through it, to a file or a folder
    std::os::unix::fs::symlink(t.home.join("top.txt"), t.home.join("Documents/out")).unwrap();
    std::os::unix::fs::symlink(t.home.join(".ssh"), t.home.join("Documents/outdir")).unwrap();
    assert!(t.portal.read(&me(), &app, &h, "out", 0, 100).is_err());
    assert!(t
        .portal
        .read(&me(), &app, &h, "outdir/id_ed25519", 0, 100)
        .is_err());
    let names: Vec<String> = t
        .portal
        .list(&me(), &app, &h, "")
        .unwrap()
        .iter()
        .map(|e| e["name"].as_str().unwrap().to_string())
        .collect();
    assert!(!names.iter().any(|n| n.starts_with("out")), "{names:?}");
}

#[test]
fn one_file_is_one_file() {
    let t = setup();
    let app = dev("app");
    let h = t.give(&app, "Documents/a.txt", Access::Read).unwrap();
    assert_eq!(
        t.portal.read(&me(), &app, &h, "", 0, 100).unwrap(),
        b"Documents/a.txt"
    );
    assert!(t
        .portal
        .read(&me(), &app, &h, "../sub/b.txt", 0, 100)
        .is_err());
    assert!(t.portal.read(&me(), &app, &h, "x", 0, 100).is_err());
    assert!(t.portal.list(&me(), &app, &h, "").is_err());
}

#[test]
fn a_handle_belongs_to_one_app() {
    let t = setup();
    let (a, b) = (dev("a"), dev("b"));
    let h = t.give(&a, "Documents", Access::Read).unwrap();
    let e = t.portal.read(&me(), &b, &h, "a.txt", 0, 100).unwrap_err();
    assert_eq!(
        e,
        t.portal
            .read(&me(), &b, "no-such", "a.txt", 0, 100)
            .unwrap_err(),
        "the same answer as a number that never existed"
    );
    assert!(t.portal.handles_of(&me(), &b).is_empty());
    let mine = t.portal.handles_of(&me(), &a);
    assert_eq!(mine.len(), 1);
    assert!(
        !mine[0].to_string().contains(t.home.to_str().unwrap()),
        "names, never paths: {}",
        mine[0]
    );
    // the same app id with another signer is another app
    let imposter = Who {
        signer: "otherkey".into(),
        app_id: "a".into(),
    };
    assert!(t
        .portal
        .read(&me(), &imposter, &h, "a.txt", 0, 100)
        .is_err());
}

#[test]
fn read_and_write_are_separate_handles() {
    let t = setup();
    let app = dev("app");
    let r = t.give(&app, "Documents", Access::Read).unwrap();
    assert!(t.portal.write(&me(), &app, &r, "a.txt", 0, b"x").is_err());
    let w = t.give(&app, "Pictures", Access::Write).unwrap();
    assert_eq!(
        t.portal
            .write(&me(), &app, &w, "new.txt", 0, b"hello")
            .unwrap(),
        5
    );
    assert_eq!(
        std::fs::read(t.home.join("Pictures/new.txt")).unwrap(),
        b"hello"
    );
    assert!(t.portal.read(&me(), &app, &w, "new.txt", 0, 5).is_err());
    assert!(t
        .portal
        .write(&me(), &app, &w, "../stolen.txt", 0, b"x")
        .is_err());
    assert!(!t.home.join("stolen.txt").exists());
}

#[test]
fn revoking_stops_the_handle_at_the_next_operation() {
    let t = setup();
    let app = dev("app");
    let h = t.give(&app, "Documents", Access::Read).unwrap();
    let h2 = t.give(&app, "Pictures", Access::Read).unwrap();
    assert!(t.portal.read(&me(), &app, &h, "a.txt", 0, 5).is_ok());
    // a person saying no to all files, in Settings, covers every handle
    t.consent
        .0
        .lock()
        .unwrap()
        .deny(
            1000,
            &app,
            &parse("files.read").unwrap(),
            HowLong::UntilRevoked,
            "settings",
            100,
        )
        .unwrap();
    assert_eq!(
        t.portal.read(&me(), &app, &h, "a.txt", 0, 5).unwrap_err(),
        "access was withdrawn"
    );
    assert_eq!(
        t.portal.list(&me(), &app, &h2, "").unwrap_err(),
        "access was withdrawn"
    );
    // and it is gone for good, even if the no is later taken back
    t.consent
        .0
        .lock()
        .unwrap()
        .revoke(1000, &app, None, "settings", 100)
        .unwrap();
    assert!(t.portal.read(&me(), &app, &h, "a.txt", 0, 5).is_err());
    assert!(t.portal.handles_of(&me(), &app).is_empty());
}

#[test]
fn a_session_ends_the_handles() {
    let t = setup();
    let app = dev("app");
    let h = t.give(&app, "Documents", Access::Read).unwrap();
    let next = Portal::new(t.home.clone(), 1000, "s2".into(), t.consent.clone());
    assert!(next.handles_of(&me(), &app).is_empty());
    // the consent the handle rests on names the session
    let d = t.consent.0.lock().unwrap().list(1000);
    assert_eq!(
        d[0]["how_long"],
        json!({"kind": "session", "session": "s1"})
    );
    assert_eq!(
        d[0]["what"].as_str().unwrap().split('.').count(),
        3,
        "one object per handle"
    );
    assert!(t.portal.read(&me(), &app, &h, "a.txt", 0, 1).is_ok());
}

#[test]
fn a_consent_book_that_failed_stops_the_portal() {
    let t = setup();
    let app = dev("app");
    let h = t.give(&app, "Documents", Access::Read).unwrap();
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("log"), "not a record\n").unwrap();
    let key = Ed25519Key::load_or_create(&d.path().join("k")).unwrap();
    *t.consent.0.lock().unwrap() = Book::open(d.path().join("log"), Box::new(key), Box::new(All));
    assert_eq!(
        t.portal.read(&me(), &app, &h, "a.txt", 0, 5).unwrap_err(),
        "access was withdrawn"
    );
    assert!(
        t.give(&app, "Pictures", Access::Read).is_err(),
        "and nothing new is granted"
    );
}

#[test]
fn classified_data_stays_away_from_a_sandboxed_app() {
    let t = setup();
    let (app, code) = (dev("evil"), plat("org.sankasi.code"));
    let hr = t.home.join("Documents/hr");
    std::fs::create_dir_all(hr.join("deep")).unwrap();
    std::fs::write(hr.join("deep/pay.csv"), "x").unwrap();
    mark(&hr, "classified");
    std::fs::write(t.home.join("Documents/board.pdf"), "x").unwrap();
    mark(&t.home.join("Documents/board.pdf"), "classified");
    std::fs::write(t.home.join("Documents/key.txt"), "x").unwrap();
    mark(&t.home.join("Documents/key.txt"), "secret");
    std::fs::write(t.home.join("Documents/odd.txt"), "x").unwrap();
    mark(&t.home.join("Documents/odd.txt"), "made-up");

    // the classified folder itself cannot be given
    assert!(t
        .give(&app, "Documents/hr", Access::Read)
        .unwrap_err()
        .contains("classified folder"));
    // through a folder that can, marked things are unseen and unopenable, however deep
    let h = t.give(&app, "Documents", Access::Read).unwrap();
    let names: Vec<String> = t
        .portal
        .list(&me(), &app, &h, "")
        .unwrap()
        .iter()
        .map(|e| e["name"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(names, ["a.txt", "sub"], "unknown marks count as marked");
    for f in ["board.pdf", "key.txt", "odd.txt", "hr/deep/pay.csv"] {
        assert!(t.portal.read(&me(), &app, &h, f, 0, 10).is_err(), "{f}");
    }
    assert!(t.portal.list(&me(), &app, &h, "hr").is_err());
    // the person may hand over one classified file, by choosing that file, but not a secret one
    let one = t.give(&app, "Documents/board.pdf", Access::Read).unwrap();
    assert!(t.portal.read(&me(), &app, &one, "", 0, 10).is_ok());
    assert!(t
        .give(&app, "Documents/key.txt", Access::Read)
        .unwrap_err()
        .contains("secret"));
    // the platform's own apps are not held back by the marks
    let c = t.give(&code, "Documents", Access::Read).unwrap();
    assert!(t
        .portal
        .read(&me(), &code, &c, "hr/deep/pay.csv", 0, 10)
        .is_ok());
}

#[test]
fn a_folder_cannot_be_carried_off_in_bulk() {
    let t = setup();
    let dir = t.home.join("Documents/lots");
    std::fs::create_dir_all(&dir).unwrap();
    for i in 0..BULK_LIMIT + 5 {
        std::fs::write(dir.join(format!("f{i}")), "x").unwrap();
    }
    let app = dev("evil");
    let h = t.give(&app, "Documents/lots", Access::Read).unwrap();
    let mut ok = 0;
    let mut last = String::new();
    for i in 0..BULK_LIMIT + 5 {
        match t.portal.read(&me(), &app, &h, &format!("f{i}"), 0, 1) {
            Ok(_) => ok += 1,
            Err(e) => last = e,
        }
    }
    assert_eq!(ok, BULK_LIMIT);
    assert!(last.contains("too many files"), "{last}");
    // reading more of the same file is not bulk
    assert!(t.portal.read(&me(), &app, &h, "f0", 1, 1).is_ok());
    // the platform's own app has no such limit
    let code = plat("org.sankasi.code");
    let c = t.give(&code, "Documents/lots", Access::Read).unwrap();
    for i in 0..BULK_LIMIT + 5 {
        assert!(t
            .portal
            .read(&me(), &code, &c, &format!("f{i}"), 0, 1)
            .is_ok());
    }
}

#[test]
fn a_fifo_or_device_does_not_hang_or_read() {
    let t = setup();
    let app = dev("app");
    let fifo = t.home.join("Documents/pipe");
    let c = CString::new(fifo.as_os_str().as_encoded_bytes()).unwrap();
    // SAFETY: a NUL-terminated path
    assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0);
    let h = t.give(&app, "Documents", Access::Read).unwrap();
    assert!(t.portal.read(&me(), &app, &h, "pipe", 0, 10).is_err());
    assert!(t
        .portal
        .grant(
            &app,
            &fifo,
            Access::Read,
            Gesture::Drop,
            Holder::this_process()
        )
        .is_err());
    assert_eq!(
        t.portal.list(&me(), &app, &h, "").unwrap().len(),
        2,
        "not listed either"
    );
}

#[test]
fn over_the_apps_socket_the_app_cannot_grant_or_change_who_it_is() {
    let t = setup();
    let app = dev("app");
    let h = t.give(&app, "Documents", Access::Read).unwrap();
    let w = t.give(&app, "Pictures", Access::Write).unwrap();
    let sock = t.home.join("app.sock");
    listen_for_app(t.portal.clone(), app.clone(), &sock).unwrap();
    let mut s = BufReader::new(UnixStream::connect(&sock).unwrap());
    let mut call = |v: Value, body: &[u8]| -> (Value, Vec<u8>) {
        let st = s.get_mut();
        writeln!(st, "{v}").unwrap();
        st.write_all(body).unwrap();
        let mut l = String::new();
        s.read_line(&mut l).unwrap();
        let r: Value = serde_json::from_str(&l).unwrap();
        let mut data = vec![0; r["len"].as_u64().unwrap_or(0) as usize];
        s.read_exact(&mut data).unwrap();
        (r, data)
    };
    let (r, _) = call(json!({"method": "handles"}), b"");
    assert_eq!(r["handles"].as_array().unwrap().len(), 2);
    let (r, d) = call(
        json!({"method": "read", "handle": h, "path": "a.txt", "len": 100}),
        b"",
    );
    assert_eq!(r["ok"], true);
    assert_eq!(d, b"Documents/a.txt");
    let (r, _) = call(
        json!({"method": "write", "handle": w, "path": "n.txt", "len": 3}),
        b"abc",
    );
    assert_eq!(r["written"], 3);
    assert_eq!(
        std::fs::read(t.home.join("Pictures/n.txt")).unwrap(),
        b"abc"
    );
    // an app has no way to grant: the methods do not exist on this door, and it cannot say it is someone else
    for m in ["grant", "app_socket", "drop_app", "open"] {
        let (r, _) = call(
            json!({"method": m, "path": t.home.join(".ssh").to_str(), "signer": PLATFORM_SIGNER, "app_id": "org.sankasi.code", "by": "picker"}),
            b"",
        );
        assert_eq!(r["ok"], false, "{m}");
    }
    let (r, _) = call(
        json!({"method": "read", "handle": h, "path": "a.txt", "len": 5, "signer": PLATFORM_SIGNER, "app_id": "org.sankasi.code"}),
        b"",
    );
    assert_eq!(r["ok"], true, "the fields are ignored");
    assert_eq!(
        t.portal.handles_of(&me(), &plat("org.sankasi.code")).len(),
        0
    );
    let mode = std::fs::metadata(&sock).unwrap();
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(mode.permissions().mode() & 0o777, 0o600);
}

/// This process, as the kernel names it on a socket pair.
fn me() -> sankasi_caller_identity::CallerIdentity {
    thread_local! {
        static PAIR: (UnixStream, UnixStream) = UnixStream::pair().unwrap();
    }
    PAIR.with(|p| sankasi_caller_identity::CallerIdentity::of(&p.0).unwrap())
}

/// A separate process of the same user that sends one request on the app's socket and prints the answer's first line.
fn child_asks(sock: &Path, req: &Value) -> Value {
    let out = std::process::Command::new("python3")
        .args([
            "-I",
            "-c",
            "import socket,sys\ns=socket.socket(socket.AF_UNIX)\ns.connect(sys.argv[1])\ns.sendall((sys.argv[2]+'\\n').encode())\nprint(s.makefile().readline())",
        ])
        .arg(sock)
        .arg(req.to_string())
        .output()
        .unwrap();
    serde_json::from_slice(&out.stdout).unwrap()
}

/// The app's own process, as the runtime would record it: connects to the app's socket, then sends each request line
/// it is given on stdin and prints the reply, until stdin closes.
struct AppProc {
    child: std::process::Child,
    out: BufReader<std::process::ChildStdout>,
}

impl AppProc {
    fn start(sock: &Path) -> AppProc {
        let mut child = std::process::Command::new("python3")
            .args([
                "-I",
                "-c",
                "import socket,sys,json\ns=socket.socket(socket.AF_UNIX)\ns.connect(sys.argv[1])\nf=s.makefile('rb')\nfor l in sys.stdin:\n s.sendall(l.encode())\n r=f.readline()\n f.read(json.loads(r).get('len',0))\n print(r.decode().strip(),flush=True)",
            ])
            .arg(sock)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let out = BufReader::new(child.stdout.take().unwrap());
        AppProc { child, out }
    }
    fn holder(&self) -> Holder {
        let stat = std::fs::read_to_string(format!("/proc/{}/stat", self.child.id())).unwrap();
        Holder::vouched(
            self.child.id() as i32,
            sankasi_caller_identity::start_time_of(&stat).unwrap(),
        )
        .unwrap()
    }
    fn ask(&mut self, req: &Value) -> Value {
        writeln!(self.child.stdin.as_mut().unwrap(), "{req}").unwrap();
        let mut l = String::new();
        self.out.read_line(&mut l).unwrap();
        serde_json::from_str(&l).unwrap()
    }
    fn exit(mut self) {
        drop(self.child.stdin.take());
        self.child.kill().unwrap();
        self.child.wait().unwrap();
    }
}

/// S1 (T03): the grant is bound, when it is issued, to the app's own process as the runtime records it. A process
/// that reaches the socket first, of the same app and user, and knows the number, is refused, and does not win the
/// handle by being first. Fails if the portal binds on first use again.
#[test]
fn a_grant_belongs_to_the_apps_process_from_the_moment_it_is_issued() {
    let t = setup();
    let app = dev("app");
    let sock = t.home.join("app.sock");
    listen_for_app(t.portal.clone(), app.clone(), &sock).unwrap();
    let mut real = AppProc::start(&sock);
    let h = t
        .portal
        .grant(
            &app,
            &t.home.join("Documents"),
            Access::Read,
            Gesture::Picker,
            real.holder(),
        )
        .unwrap()["handle"]
        .as_str()
        .unwrap()
        .to_string();
    let read = json!({"method": "read", "handle": h, "path": "a.txt", "len": 100});

    // another process gets to the socket first, and so does this one: neither is the app's process
    let r = child_asks(&sock, &read);
    assert_eq!(r["ok"], false, "{r}");
    assert_eq!(r["error"], "no such handle");
    assert_eq!(
        child_asks(&sock, &json!({"method": "handles"}))["handles"]
            .as_array()
            .unwrap()
            .len(),
        0,
        "it does not see the handle either"
    );
    assert_eq!(
        t.portal.read(&me(), &app, &h, "a.txt", 0, 10).unwrap_err(),
        "no such handle"
    );
    // the app's own process is still the holder, after all of that
    let r = real.ask(&read);
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(
        real.ask(&json!({"method": "handles"}))["handles"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    real.exit();
}

/// A grant for a process that is not running, or for a pid with the wrong start time, is not made.
#[test]
fn a_grant_for_a_process_that_is_not_the_one_named_is_not_made() {
    let t = setup();
    let sock = t.home.join("app.sock");
    listen_for_app(t.portal.clone(), dev("app"), &sock).unwrap();
    let app = AppProc::start(&sock);
    let pid = app.child.id() as i32;
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap();
    let start = sankasi_caller_identity::start_time_of(&stat).unwrap();
    assert!(Holder::vouched(pid, start + 1).is_err());
    app.exit();
    assert!(Holder::vouched(pid, start).is_err());
}

#[test]
fn a_handle_claimed_by_a_process_is_revoked_when_that_process_exits() {
    let t = setup();
    let app = dev("app");
    let sock = t.home.join("app.sock");
    listen_for_app(t.portal.clone(), app.clone(), &sock).unwrap();
    let mut real = AppProc::start(&sock);
    let h = t
        .portal
        .grant(
            &app,
            &t.home.join("Documents"),
            Access::Read,
            Gesture::Picker,
            real.holder(),
        )
        .unwrap()["handle"]
        .as_str()
        .unwrap()
        .to_string();
    let read = json!({"method": "read", "handle": h, "path": "a.txt", "len": 100});
    assert_eq!(real.ask(&read)["ok"], true);
    real.exit();
    // it has gone: the handle is revoked for good, not handed to whoever asks next
    assert_eq!(
        t.portal.read(&me(), &app, &h, "a.txt", 0, 10).unwrap_err(),
        "no such handle"
    );
    assert_eq!(child_asks(&sock, &read)["ok"], false);
    assert_eq!(t.portal.handles_of(&me(), &app).len(), 0);
}
