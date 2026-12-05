//! B10, SEC20: denial ownership against the real service process. A refusal is in the signed records, the person is told
//! through the surface's door and nothing else, a repeat is reported, and a hostile app cannot use any of it to flood the
//! log or the screen. Each test fails if its part is taken out.
#![cfg(feature = "service")]
mod signed_fixture;
use sankasi_permissions::consent::*;
use sankasi_permissions::parse;
use sankasi_permissions::portal::{Gesture, Portal};
use sankasi_permissions::service::Client;
use sankasi_permissions::Access;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::Arc;

struct Apps;
impl Registry for Apps {
    fn facts(&self, _u: u32, who: &Who) -> Option<AppFacts> {
        (who.app_id == "notes").then(|| AppFacts {
            name: "Notes".into(),
            publisher: "Acme".into(),
            ceiling: vec![parse("files.read").unwrap()],
        })
    }
}

fn notes() -> Who {
    Who {
        signer: "dev".into(),
        app_id: "notes".into(),
    }
}

fn book(d: &Path) -> Book {
    let key = Ed25519Key::load_or_create(&d.join("k")).unwrap();
    Book::open(d.join("log"), Box::new(key), Box::new(Apps))
}

fn records(log: &Path) -> Vec<Value> {
    std::fs::read_to_string(log)
        .unwrap_or_default()
        .lines()
        .map(|l| {
            let v: Value = serde_json::from_str(l).unwrap();
            serde_json::from_str(v["body"].as_str().unwrap()).unwrap()
        })
        .collect()
}

#[test]
fn a_refusal_is_a_signed_record_and_comes_back_after_a_restart() {
    let d = tempfile::tempdir().unwrap();
    let mut b = book(d.path());
    b.refused(1000, &notes(), "files.read", "not allowed", "files", 100)
        .unwrap();
    let r = records(&d.path().join("log"));
    assert_eq!(r.len(), 1);
    assert_eq!(r[0]["decision"], "denied");
    assert_eq!(r[0]["type"], RECORD_TYPE);
    assert_eq!(r[0]["boundary"], "files");
    // changed on disk, the book closes as for any other record
    drop(b);
    let b = book(d.path());
    assert!(b.broken().is_none());
    let l = b.denials(1000);
    assert_eq!(l.len(), 1);
    assert_eq!(l[0]["count"], 1);
    assert_eq!(l[0]["told"], false);
    assert_eq!(
        l[0]["text"],
        "Notes was stopped: read your files. not allowed"
    );
    let raw = std::fs::read_to_string(d.path().join("log")).unwrap();
    std::fs::write(d.path().join("log"), raw.replace("not allowed", "was fine")).unwrap();
    assert!(book(d.path()).broken().is_some(), "an edited refusal");
}

#[test]
fn a_refusal_changes_no_decision() {
    let d = tempfile::tempdir().unwrap();
    let mut b = book(d.path());
    let q = Query {
        user: 1000,
        who: notes(),
        object: "files".into(),
        access: Access::Read,
        session: "s".into(),
    };
    b.refused(1000, &notes(), "files.read", "x", "files", 1)
        .unwrap();
    assert_eq!(b.check(&q, 2).state, State::Unset);
    assert!(b.list(1000).is_empty());
}

#[test]
fn repeats_are_reported_and_cost_few_records() {
    let d = tempfile::tempdir().unwrap();
    let mut b = book(d.path());
    for i in 0..1000 {
        b.refused(1000, &notes(), "files.read", "no", "files", 100 + i / 100)
            .unwrap();
        if i == 3 {
            assert_eq!(b.denials(1000)[0]["repeated"], false);
        }
        if i == 4 {
            assert_eq!(
                b.denials(1000)[0]["repeated"],
                true,
                "the fifth is a repeat"
            );
            assert_eq!(b.denials(1000)[0]["count"], 5);
        }
    }
    let r = records(&d.path().join("log"));
    let counts: Vec<u64> = r.iter().map(|x| x["count"].as_u64().unwrap()).collect();
    assert_eq!(counts, [1, 5, 10, 20, 40, 80, 160, 320, 640]);
    assert_eq!(b.denials(1000)[0]["count"], 1000, "the rest are counted");
    assert_eq!(
        b.denials(1000)[0]["text"]
            .as_str()
            .unwrap()
            .contains("1000 times"),
        true
    );
    // a new run starts over, and keeps the total
    b.refused(1000, &notes(), "files.read", "no", "files", 100_000)
        .unwrap();
    let l = b.denials(1000);
    assert_eq!(
        (l[0]["count"].as_u64(), l[0]["total"].as_u64()),
        (Some(1), Some(1001))
    );
}

#[test]
fn an_app_cannot_grow_the_log_by_naming_new_things() {
    let d = tempfile::tempdir().unwrap();
    let mut b = book(d.path());
    for i in 0..5000 {
        b.refused(1000, &notes(), &format!("o{i}.read"), "no", "files", 100)
            .unwrap();
    }
    let n = records(&d.path().join("log")).len();
    assert!(n < MAX_DENIAL_KINDS_PER_APP + 16, "{n} records");
    let many = b.denials(1000);
    assert!(many
        .iter()
        .any(|x| x["what"] == MANY_THINGS && x["repeated"] == true));
}

#[test]
fn words_on_a_refusal_are_one_plain_line() {
    let d = tempfile::tempdir().unwrap();
    let mut b = book(d.path());
    let long = "y".repeat(500);
    b.refused(1000, &notes(), "a\nb", &format!("r\n{long}"), "x\ny", 1)
        .unwrap();
    let t = b.denials(1000)[0]["text"].as_str().unwrap().to_string();
    assert!(!t.contains('\n'));
    assert!(t.chars().count() < 320);
    drop(b);
    assert!(book(d.path()).broken().is_none(), "it reads back");
}

#[test]
fn the_persons_own_no_is_told_only_if_the_app_keeps_coming_back() {
    let d = tempfile::tempdir().unwrap();
    let mut b = book(d.path());
    let all = |_: u32| true;
    b.refused(1000, &notes(), "files.read", YOU_SAID_NO, "consent", 1)
        .unwrap();
    assert!(b.untold(all, 0).is_empty(), "they just said it");
    assert_eq!(b.denials(1000).len(), 1, "and it is kept");
    for _ in 0..4 {
        b.refused(1000, &notes(), "files.read", YOU_SAID_NO, "consent", 2)
            .unwrap();
    }
    assert_eq!(b.untold(all, 0).len(), 1);
}

#[test]
fn told_is_a_record_and_a_repeat_tells_again() {
    let d = tempfile::tempdir().unwrap();
    let mut b = book(d.path());
    let all = |_: u32| true;
    b.refused(1000, &notes(), "files.read", "no", "files", 1)
        .unwrap();
    let rec = b.untold(all, 0)[0]["record"].as_u64().unwrap();
    assert!(b.told(|u| u == 7, rec, 2).is_err(), "not this person's");
    b.told(all, rec, 2).unwrap();
    assert!(b.untold(all, 0).is_empty());
    drop(b);
    let mut b = book(d.path());
    assert!(b.untold(all, 0).is_empty(), "told holds across a restart");
    for _ in 0..4 {
        b.refused(1000, &notes(), "files.read", "no", "files", 3)
            .unwrap();
    }
    assert_eq!(b.untold(all, 0).len(), 1, "the repeat");
    assert!(
        b.untold(all, b.record_count()).is_empty(),
        "not offered twice"
    );
}

#[test]
fn a_closed_book_cannot_keep_it_and_says_so() {
    let d = tempfile::tempdir().unwrap();
    let mut b = book(d.path());
    b.refused(1000, &notes(), "files.read", "no", "files", 1)
        .unwrap();
    std::fs::write(d.path().join("log"), "not a record\n").unwrap();
    let mut b2 = book(d.path());
    assert!(b2
        .refused(1000, &notes(), "files.read", "no", "files", 1)
        .is_err());
    drop(b);
}

// ---- the real process

struct Svc {
    child: Child,
    host: PathBuf,
    surface: PathBuf,
    _d: tempfile::TempDir,
}

impl Drop for Svc {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn start_in(d: tempfile::TempDir) -> Svc {
    let (host, surface) = (d.path().join("host.sock"), d.path().join("surface.sock"));
    // S3: the app is found by its signed install, under the test platform key the service is told to trust
    signed_fixture::testing::install(
        &d.path().join("pkgs"),
        &serde_json::json!({"id": "notes", "name": "Notes", "permissions": ["files.read"]}),
        &[],
    );
    std::fs::create_dir_all(d.path().join("apps")).unwrap();
    // SAFETY: getegid has no failure mode and touches no memory
    let gid = unsafe { libc::getegid() };
    let child = Command::new(env!("CARGO_BIN_EXE_permissions-service"))
        .args(["--socket", host.to_str().unwrap()])
        .args(["--surface-socket", surface.to_str().unwrap()])
        .args(["--state-dir", d.path().join("state").to_str().unwrap()])
        .args(["--packages-dir", d.path().join("pkgs").to_str().unwrap()])
        .args(["--apps-dir", d.path().join("apps").to_str().unwrap()])
        .args(["--surface-gid", &gid.to_string()])
        .env_remove("LISTEN_PID")
        .env("SANKASI_TRUST_DIR", d.path().join("trust-does-not-exist"))
        .env(
            "SANKASI_TRUSTED_SIGNING_KEY",
            signed_fixture::testing::platform_key_hex(),
        )
        .spawn()
        .unwrap();
    // poll until both doors answer; the wait scales with the machine's load (a loaded PC took over the old fixed 5 s)
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30 * load_scale());
    loop {
        if UnixStream::connect(&host).is_ok() && UnixStream::connect(&surface).is_ok() {
            break;
        }
        assert!(std::time::Instant::now() < deadline, "the service's doors did not open in time");
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    Svc {
        child,
        host,
        surface,
        _d: d,
    }
}

/// How many times longer than usual the machine makes things take: 1 when idle, up to 8 when the one-minute load is several
/// times the number of CPUs (the build host ran at load 45 on 24 threads while four builders worked). Time limits are multiplied by it;
/// no limit is dropped.
fn load_scale() -> u64 {
    let load: f64 = std::fs::read_to_string("/proc/loadavg")
        .ok()
        .and_then(|t| t.split_whitespace().next().and_then(|v| v.parse().ok()))
        .unwrap_or(0.0);
    let cpus = std::thread::available_parallelism().map(|n| n.get() as f64).unwrap_or(1.0);
    (load / cpus).ceil().clamp(1.0, 8.0) as u64
}

fn start() -> Svc {
    start_in(tempfile::tempdir().unwrap())
}

struct Conn(BufReader<UnixStream>);
impl Conn {
    fn open(p: &Path) -> Conn {
        Conn(BufReader::new(UnixStream::connect(p).unwrap()))
    }
    fn call(&mut self, v: Value) -> Value {
        writeln!(self.0.get_mut(), "{v}").unwrap();
        let mut l = String::new();
        self.0.read_line(&mut l).unwrap();
        serde_json::from_str(&l).unwrap_or(Value::Null)
    }
}

fn app_req(method: &str, what: &str) -> Value {
    json!({"method": method, "signer": PLATFORM_SIGNER, "app_id": "notes", "what": what, "session": "s"})
}

#[test]
fn every_no_of_the_real_service_is_kept_and_a_look_is_not_an_attempt() {
    let s = start();
    let mut h = Conn::open(&s.host);
    let mut peek = app_req("check", "camera.read");
    peek["peek"] = json!(true);
    assert_eq!(h.call(peek)["state"], "denied");
    let l = h.call(json!({"method": "denials"}));
    assert_eq!(
        l["denials"],
        json!([]),
        "a screen showing the state tried nothing"
    );

    // past the manifest
    assert_eq!(h.call(app_req("check", "camera.read"))["state"], "denied");
    // no surface to ask
    assert_eq!(h.call(app_req("ask", "files.read"))["state"], "denied");
    // the person's no, which an unsandboxed host set
    assert_eq!(h.call(app_req("deny", "files.read"))["ok"], true);
    assert_eq!(h.call(app_req("take", "files.read"))["state"], "denied");
    let l = h.call(json!({"method": "denials"}));
    let reasons: Vec<&str> = l["denials"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["reason"].as_str().unwrap())
        .collect();
    assert_eq!(l["denials"].as_array().unwrap().len(), 2, "{l}");
    assert!(reasons.contains(&NOT_IN_MANIFEST), "{reasons:?}");
    assert_eq!(
        l["denials"][0]["app"], "Notes",
        "the name, from the registry"
    );
}

#[test]
fn another_boundary_reports_through_the_same_door_and_book() {
    let s = start();
    let mut h = Conn::open(&s.host);
    let r = h.call(json!({"method": "refused", "signer": "unverified", "app_id": "x"}));
    assert_eq!(r["ok"], false, "a refusal says what, why and where");
    let r = h.call(json!({"method": "refused", "signer": "unverified", "app_id": "some.app",
                          "what": "paste secret data", "reason": "secret data does not go there", "boundary": "clipboard"}));
    assert_eq!(r["ok"], true);
    let l = h.call(json!({"method": "denials"}));
    assert_eq!(l["denials"][0]["boundary"], "clipboard");
    assert_eq!(
        h.call(json!({"method": "verify"}))["records"],
        1,
        "the same chain as every decision"
    );
}

#[test]
fn the_surface_is_told_at_once_once_and_only_it_can_say_it_was_shown() {
    let s = start();
    let mut door = Conn::open(&s.surface);
    let empty = door.call(json!({"method": "next", "wait_ms": 0}));
    assert_eq!(empty["notices"], json!([]));

    // the surface is waiting in a long poll; the refusal wakes it, well before the 20 seconds are up
    let surface = s.surface.clone();
    let (up_tx, up_rx) = std::sync::mpsc::channel();
    let waiting = std::thread::spawn(move || {
        let mut door = Conn::open(&surface);
        up_tx.send(()).unwrap();
        let at = std::time::Instant::now();
        let v = door.call(json!({"method": "next", "wait_ms": 20000, "notices_after": 0}));
        (v, at.elapsed())
    });
    // the surface is connected (not just spawned): a moment for its poll to begin, then the refusal
    up_rx.recv_timeout(std::time::Duration::from_secs(30 * load_scale())).expect("the waiting surface never connected");
    std::thread::sleep(std::time::Duration::from_millis(200));
    let mut h = Conn::open(&s.host);
    h.call(app_req("check", "camera.read"));
    let (v, took) = waiting.join().unwrap();
    assert!(took.as_secs() < 10 * load_scale(), "{took:?}");
    let n = &v["notices"][0];
    assert_eq!(
        n["text"],
        "Notes was stopped: use your camera. the app's signed manifest does not list"
    );
    let rec = n["record"].as_u64().unwrap();

    // what it was given is not given again, so a surface that is showing it does not spin
    let again = door.call(json!({"method": "next", "wait_ms": 0, "notices_after": rec}));
    assert_eq!(again["notices"], json!([]));
    // but a surface that restarts before showing it still hears of it
    let again = door.call(json!({"method": "next", "wait_ms": 0}));
    assert_eq!(again["notices"][0]["record"], rec);

    // the platform door is no way to say the person saw it
    let r = h.call(json!({"method": "told", "record": rec}));
    assert_eq!(r["ok"], false, "{r}");
    assert_eq!(
        h.call(json!({"method": "denials"}))["denials"][0]["told"],
        false
    );

    assert_eq!(
        door.call(json!({"method": "told", "record": rec}))["ok"],
        true
    );
    assert_eq!(
        h.call(json!({"method": "denials"}))["denials"][0]["told"],
        true
    );
    let v = door.call(json!({"method": "next", "wait_ms": 0}));
    assert_eq!(v["notices"], json!([]));
}

#[test]
fn a_refusal_outlives_the_service() {
    let d = tempfile::tempdir().unwrap();
    let keep = d.path().to_path_buf();
    let mut s = start_in(d);
    Conn::open(&s.host).call(app_req("check", "camera.read"));
    let _ = s.child.kill();
    let _ = s.child.wait();
    let log = keep.join("state/decisions.log");
    let r = records(&log);
    assert_eq!(r.last().unwrap()["decision"], "denied");
}

#[test]
fn a_file_the_portal_refuses_reaches_the_person() {
    let s = start();
    let home = tempfile::tempdir().unwrap();
    let secret = home.path().join("docs");
    std::fs::create_dir(&secret).unwrap();
    let c = std::ffi::CString::new(secret.to_str().unwrap()).unwrap();
    let (name, val) = (
        std::ffi::CString::new("user.sankasi.class").unwrap(),
        b"secret",
    );
    // SAFETY: both strings are NUL-terminated and the value's length is passed
    let set = unsafe { libc::setxattr(c.as_ptr(), name.as_ptr(), val.as_ptr().cast(), 6, 0) };
    if set != 0 {
        eprintln!("NOT TESTED: this filesystem has no user attributes");
        return;
    }
    let p = Portal::new(
        home.path().to_path_buf(),
        // SAFETY: getuid has no failure mode
        unsafe { libc::getuid() },
        "s".into(),
        Arc::new(Client::new(&s.host)),
    );
    let who = Who {
        signer: "devkey".into(),
        app_id: "other".into(),
    };
    assert!(p
        .grant(
            &who,
            &secret,
            Access::Read,
            Gesture::Picker,
            sankasi_caller_identity::Holder::this_process()
        )
        .is_err());
    // a file simply not there is no refusal
    assert!(p
        .grant(
            &who,
            &home.path().join("nope"),
            Access::Read,
            Gesture::Picker,
            sankasi_caller_identity::Holder::this_process()
        )
        .is_err());
    let l = Conn::open(&s.host).call(json!({"method": "denials"}));
    let d = l["denials"].as_array().unwrap();
    assert_eq!(d.len(), 1, "{l}");
    assert_eq!(d[0]["boundary"], "files");
    assert_eq!(d[0]["what"], "files.read");
    assert_eq!(d[0]["app_id"], "other");
}

/// A process of this user and group that connects to the surface door, sends each line, prints each reply, and (when
/// `stay`) waits until its stdin closes. Not this test's process, so the service names it as another caller.
fn other_surface(door: &Path, lines: &[Value], stay: bool) -> Child {
    surface_proc(door, lines, if stay { "1" } else { "0" })
}

/// `mode`: 0 leaves when done, 1 stays with its door open, 2 closes its door and stays alive.
fn surface_proc(door: &Path, lines: &[Value], mode: &str) -> Child {
    let script = "import socket,sys\ns=socket.socket(socket.AF_UNIX)\ns.connect(sys.argv[1])\nprint('ready',flush=True)\nf=s.makefile()\nfor l in sys.argv[3:]:\n s.sendall((l+'\\n').encode())\n print(f.readline().strip(),flush=True)\nif sys.argv[2]=='2':\n import time;time.sleep(1.5);f.close();s.close()\nif sys.argv[2]!='0': sys.stdin.read()";
    let mut c = Command::new("python3");
    c.args(["-I", "-c", script]).arg(door).arg(mode);
    for l in lines {
        c.arg(l.to_string());
    }
    let mut child = c
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    // wait until the process has really connected (python starting up took longer than a fixed sleep under load), reading its
    // "ready" line byte by byte so no later reply is swallowed by a buffer; then a moment for the service to take the connection
    {
        use std::io::Read;
        let out = child.stdout.as_mut().unwrap();
        let mut line = Vec::new();
        let mut b = [0u8; 1];
        while out.read(&mut b).unwrap_or(0) == 1 && b[0] != b'\n' {
            line.push(b[0]);
        }
        assert_eq!(line, b"ready", "the surface process did not connect");
    }
    std::thread::sleep(std::time::Duration::from_millis(150));
    child
}

fn replies(c: &mut Child, n: usize) -> Vec<Value> {
    let mut r = BufReader::new(c.stdout.as_mut().unwrap());
    (0..n)
        .map(|_| {
            let mut l = String::new();
            r.read_line(&mut l).unwrap();
            serde_json::from_str(&l).unwrap()
        })
        .collect()
}

/// S1 (T03): a refusal's record number is handed to the surface process that was told of it. Another process in the
/// surface's group, which learns the number, is not told of it and cannot mark it as shown.
#[test]
fn a_refusal_reference_is_good_only_for_the_process_it_was_shown_to() {
    let s = start();
    Conn::open(&s.host).call(app_req("check", "camera.read"));
    let mut door = Conn::open(&s.surface);
    let v = door.call(json!({"method": "next", "wait_ms": 0}));
    let rec = v["notices"][0]["record"].as_u64().unwrap();

    let mut other = other_surface(
        &s.surface,
        &[
            json!({"method": "next", "wait_ms": 0}),
            json!({"method": "told", "record": rec}),
        ],
        false,
    );
    let r = replies(&mut other, 2);
    other.wait().unwrap();
    assert_eq!(
        r[0]["notices"],
        json!([]),
        "not shown to a second process: {}",
        r[0]
    );
    assert_eq!(r[1]["ok"], false, "{}", r[1]);
    assert_eq!(
        Conn::open(&s.host).call(json!({"method": "denials"}))["denials"][0]["told"],
        false
    );
    assert_eq!(
        door.call(json!({"method": "told", "record": rec}))["ok"],
        true
    );
}

/// A question's id and nonce too: only the process that was shown the question answers it, and when that process
/// exits the question can be shown to, and answered by, another.
#[test]
fn a_question_is_answered_only_by_the_process_it_was_shown_to_and_is_released_when_it_exits() {
    let s = start();
    // the first surface process sees it, and stays
    let mut first = other_surface(
        &s.surface,
        &[json!({"method": "next", "wait_ms": 5000})],
        true,
    );
    std::thread::sleep(std::time::Duration::from_millis(400));
    let host = s.host.clone();
    let asker = std::thread::spawn(move || {
        let mut c = Conn::open(&host);
        let mut q = app_req("ask", "files.read");
        q["how_long"] = json!({"kind": "session", "session": "s"});
        c.call(q)
    });
    let p = replies(&mut first, 1).remove(0)["prompt"].clone();
    let (id, nonce) = (p["id"].as_u64().unwrap(), p["nonce"].clone());

    // this process: the question is not shown to it, and it cannot answer with the numbers
    let mut door = Conn::open(&s.surface);
    assert_eq!(
        door.call(json!({"method": "next", "wait_ms": 0}))["prompt"],
        Value::Null
    );
    let r = door.call(json!({"method": "answer", "id": id, "nonce": nonce, "allow": true}));
    assert_eq!(r["ok"], false, "{r}");
    assert!(!asker.is_finished(), "nothing answered it");

    // the holder exits: the question is shown to this process, which can then answer it
    drop(first.stdin.take());
    first.kill().unwrap();
    first.wait().unwrap();
    let v = door.call(json!({"method": "next", "wait_ms": 5000}));
    assert_eq!(v["prompt"]["id"], id, "{v}");
    let r = door
        .call(json!({"method": "answer", "id": id, "nonce": v["prompt"]["nonce"], "allow": true}));
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(asker.join().unwrap()["state"], "allowed");
}

/// S1: a question whose surface goes away is handed to the next surface at once. Here the first surface closes its door
/// while its process is still alive (an exit closes the door a moment before the kernel marks the process gone, so
/// the process's death cannot be what hands the question on): the second is given the question inside a second.
#[test]
fn a_question_whose_surface_closes_its_door_is_handed_to_the_next_surface_at_once() {
    let s = start();
    // the first surface process takes the question's turn and holds it for a moment, then closes its door
    let mut first = surface_proc(
        &s.surface,
        &[json!({"method": "next", "wait_ms": 20000})],
        "2",
    );
    std::thread::sleep(std::time::Duration::from_millis(400));
    let host = s.host.clone();
    let asker = std::thread::spawn(move || {
        let mut c = Conn::open(&host);
        let mut q = app_req("ask", "files.read");
        q["how_long"] = json!({"kind": "session", "session": "s"});
        c.call(q)
    });
    let p = replies(&mut first, 1).remove(0)["prompt"].clone();
    let id = p["id"].as_u64().unwrap();

    // a second surface is up and waiting: it is not shown a question the first holds
    let surface = s.surface.clone();
    let second = std::thread::spawn(move || {
        let mut door = Conn::open(&surface);
        let v = door.call(json!({"method": "next", "wait_ms": 8000}));
        (v, std::time::Instant::now(), door)
    });
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert!(!second.is_finished(), "the first surface still holds it");
    // the first closes its door about a second later, and its process lives on: the second is given the question
    // then, not when (or if) that process ends
    let closed = std::time::Instant::now();
    let (v, got, mut door) = second.join().unwrap();
    assert_eq!(v["prompt"]["id"], id, "{v}");
    assert!(
        got.duration_since(closed).as_millis() < 2500 * load_scale() as u128,
        "{:?}",
        got.duration_since(closed)
    );
    let r = door
        .call(json!({"method": "answer", "id": id, "nonce": v["prompt"]["nonce"], "allow": true}));
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(asker.join().unwrap()["state"], "allowed");
    let _ = first.kill();
    let _ = first.wait();
}
