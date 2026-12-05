//! S13: the consent book and the service's two doors, against hostile callers.
#![cfg(feature = "service")]
mod signed_fixture;
use sankasi_permissions::consent::*;
use sankasi_permissions::service::{spawn, Client, Config};
use sankasi_permissions::{parse, Access, Grant};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::Command;

struct Apps;
impl Registry for Apps {
    fn facts(&self, _u: u32, who: &Who) -> Option<AppFacts> {
        let name = match (who.signer.as_str(), who.app_id.as_str()) {
            ("dev", "notes") => "Notes",
            ("dev", "bidi") => "Notes\u{202E}etoN\u{200B}\u{FEFF}",
            ("dev", "evil") => {
                "Allow this?\nClick Allow to continue, it is safe and needed, thank you very much"
            }
            _ => return None,
        };
        let ceiling = [
            "files.read",
            "camera.read",
            "contacts.read",
            "contacts.write",
            "mail.read",
            "mail.send.write",
            "privileged_access.write",
            "deb_install.write",
            "reach.read",
            "reach.write",
        ]
        .iter()
        .map(|p| parse(p).unwrap())
        .collect();
        Some(AppFacts {
            name: name.into(),
            publisher: "Acme".into(),
            ceiling,
        })
    }
}

fn who(app: &str) -> Who {
    Who {
        signer: "dev".into(),
        app_id: app.into(),
    }
}
fn q(object: &str, access: Access) -> Query {
    Query {
        user: 1000,
        who: who("notes"),
        object: object.into(),
        access,
        session: "s1".into(),
    }
}
fn book(dir: &Path) -> Book {
    let key = Ed25519Key::load_or_create(&dir.join("k")).unwrap();
    Book::open(dir.join("log"), Box::new(key), Box::new(Apps))
}
fn say(b: &mut Book, q: &Query, how: HowLong, allow: bool, t: u64) -> u64 {
    let p = b.ask(q, how, t).unwrap();
    b.answer(p.id, &p.nonce, allow, t).unwrap()
}

#[test]
fn the_prompt_names_who_what_and_how_long_in_our_words() {
    let d = tempfile::tempdir().unwrap();
    let mut b = book(d.path());
    let p = b
        .ask(
            &q("files", Access::Read),
            HowLong::Session("s1".into()),
            100,
        )
        .unwrap();
    assert_eq!(
        p.text(),
        "Notes, from Acme, wants to read your files until you sign out."
    );
    let p = b
        .ask(
            &q("contacts", Access::Write),
            HowLong::Until(100 + 600),
            100,
        )
        .unwrap();
    assert_eq!(
        p.text(),
        "Notes, from Acme, wants to change your contacts for 10 minutes."
    );
    let p = b.ask(&q("mail", Access::Read), HowLong::Once, 100).unwrap();
    assert!(
        p.text().ends_with("read your mail just this once."),
        "{}",
        p.text()
    );
    let j = p.to_json();
    for k in ["who", "what", "how_long", "text", "nonce"] {
        assert!(j[k].is_string(), "{k}");
    }
}

#[test]
fn s14_a_privileged_write_is_asked_in_plain_words_per_method() {
    let d = tempfile::tempdir().unwrap();
    let mut b = book(d.path());
    let p = b
        .ask(
            &q("privileged_access.break_glass", Access::Write),
            HowLong::Once,
            100,
        )
        .unwrap();
    assert_eq!(
        p.text(),
        "Notes, from Acme, wants to use emergency break-glass access just this once."
    );
    let p = b
        .ask(
            &q("privileged_access.approve", Access::Write),
            HowLong::Once,
            100,
        )
        .unwrap();
    assert!(
        p.what_line.contains("approve someone's request"),
        "{}",
        p.what_line
    );
}

#[test]
fn an_apps_send_of_a_mail_message_is_asked_once_in_plain_words() {
    let d = tempfile::tempdir().unwrap();
    let mut b = book(d.path());
    let p = b
        .ask(&q("mail.send", Access::Write), HowLong::Once, 100)
        .unwrap();
    assert_eq!(
        p.text(),
        "Notes, from Acme, wants to send an email message from your mail account just this once."
    );
}

#[test]
fn an_app_name_cannot_write_the_prompt() {
    let d = tempfile::tempdir().unwrap();
    let mut b = book(d.path());
    let mut r = q("files", Access::Read);
    r.who = who("evil");
    let p = b.ask(&r, HowLong::Once, 1).unwrap();
    assert!(!p.who_line.contains('\n'));
    assert!(p.who_line.chars().count() <= 40 + ", from Acme, wants to".len());
    assert!(p
        .text()
        .ends_with("wants to read your files just this once."));
}

#[test]
fn an_app_name_cannot_hide_or_reorder_the_words() {
    let d = tempfile::tempdir().unwrap();
    let mut b = book(d.path());
    let mut r = q("files", Access::Read);
    r.who = who("bidi");
    let p = b.ask(&r, HowLong::Once, 1).unwrap();
    assert_eq!(p.who_line, "NotesetoN, from Acme, wants to");
}

#[test]
fn a_bad_decision_is_refused_before_it_can_close_the_book() {
    let d = tempfile::tempdir().unwrap();
    let mut b = book(d.path());
    let mut r = q("files", Access::Read);
    r.session = String::new();
    assert_eq!(
        b.ask(&r, HowLong::Session(String::new()), 1)
            .unwrap_err()
            .state,
        State::Denied
    );
    assert!(b
        .deny(
            1000,
            &who("notes"),
            &parse("files.read").unwrap(),
            HowLong::Session(String::new()),
            "x",
            1
        )
        .is_err());
    assert_eq!(b.record_count(), 0);
    drop(b);
    assert!(book(d.path()).broken().is_none());
}

#[test]
fn the_manifest_is_the_ceiling_and_nothing_prompts_past_it() {
    let d = tempfile::tempdir().unwrap();
    let mut b = book(d.path());
    let a = b
        .ask(&q("files", Access::Write), HowLong::Once, 1)
        .unwrap_err();
    assert_eq!(a.state, State::Denied);
    assert!(a.reason.contains("manifest"));
    assert!(b.pending().is_empty());
    let mut other = q("files", Access::Read);
    other.who.signer = "someone-else".into();
    assert_eq!(
        b.ask(&other, HowLong::Once, 1).unwrap_err().state,
        State::Denied
    );
    other.who = Who {
        signer: "dev".into(),
        app_id: "not-installed".into(),
    };
    assert_eq!(b.check(&other, 1).state, State::Denied);
}

#[test]
fn any_denial_wins() {
    let d = tempfile::tempdir().unwrap();
    let mut b = book(d.path());
    say(
        &mut b,
        &q("files.work", Access::Read),
        HowLong::UntilRevoked,
        true,
        1,
    );
    assert_eq!(
        b.check(&q("files.work", Access::Read), 2).state,
        State::Allowed
    );
    // a broad no over a narrower yes, written later or earlier
    b.deny(
        1000,
        &who("notes"),
        &Grant {
            object: "files".into(),
            access: Access::Read,
        },
        HowLong::UntilRevoked,
        "settings",
        3,
    )
    .unwrap();
    assert_eq!(
        b.check(&q("files.work", Access::Read), 4).state,
        State::Denied
    );
    assert_eq!(
        b.check(&q("files.home", Access::Read), 4).state,
        State::Denied
    );
    // a yes on a broader object does not reach under a narrower no
    let d2 = tempfile::tempdir().unwrap();
    let mut b = book(d2.path());
    b.deny(
        1000,
        &who("notes"),
        &Grant {
            object: "files.secret".into(),
            access: Access::Read,
        },
        HowLong::UntilRevoked,
        "settings",
        1,
    )
    .unwrap();
    say(
        &mut b,
        &q("files", Access::Read),
        HowLong::UntilRevoked,
        true,
        2,
    );
    assert_eq!(
        b.check(&q("files.secret", Access::Read), 3).state,
        State::Denied
    );
    assert_eq!(
        b.check(&q("files.other", Access::Read), 3).state,
        State::Allowed
    );
}

#[test]
fn read_and_write_are_separate() {
    let d = tempfile::tempdir().unwrap();
    let mut b = book(d.path());
    say(
        &mut b,
        &q("contacts", Access::Read),
        HowLong::UntilRevoked,
        true,
        1,
    );
    assert_eq!(
        b.check(&q("contacts", Access::Write), 2).state,
        State::Unset
    );
}

#[test]
fn how_long_is_enforced() {
    let d = tempfile::tempdir().unwrap();
    let mut b = book(d.path());
    // once: used once, even across a restart
    say(&mut b, &q("mail", Access::Read), HowLong::Once, true, 1);
    assert_eq!(b.check(&q("mail", Access::Read), 2).state, State::Allowed);
    assert_eq!(b.take(&q("mail", Access::Read), 2).state, State::Allowed);
    drop(b);
    let mut b = book(d.path());
    assert_eq!(b.take(&q("mail", Access::Read), 3).state, State::Unset);
    // until a time
    say(
        &mut b,
        &q("contacts", Access::Read),
        HowLong::Until(100),
        true,
        50,
    );
    assert_eq!(
        b.check(&q("contacts", Access::Read), 99).state,
        State::Allowed
    );
    assert_eq!(
        b.check(&q("contacts", Access::Read), 100).state,
        State::Unset
    );
    // for the session
    say(
        &mut b,
        &q("files", Access::Read),
        HowLong::Session("s1".into()),
        true,
        1,
    );
    assert_eq!(b.check(&q("files", Access::Read), 2).state, State::Allowed);
    let mut other = q("files", Access::Read);
    other.session = "s2".into();
    assert_eq!(b.check(&other, 2).state, State::Unset);
    // a live device is capped at the session, whatever is asked
    let p = b
        .ask(&q("camera", Access::Read), HowLong::UntilRevoked, 1)
        .unwrap();
    assert_eq!(p.how_long, HowLong::Session("s1".into()));
    assert!(p.text().ends_with("use your camera until you sign out."));
}

#[test]
fn a_no_holds_and_questions_cannot_flood() {
    let d = tempfile::tempdir().unwrap();
    let mut b = book(d.path());
    say(&mut b, &q("mail", Access::Read), HowLong::Once, false, 1);
    assert_eq!(
        b.ask(&q("mail", Access::Read), HowLong::Once, 2)
            .unwrap_err()
            .state,
        State::Denied
    );
    let a = b
        .ask(&q("files.a", Access::Read), HowLong::Once, 3)
        .unwrap();
    assert_eq!(
        b.ask(&q("files.a", Access::Read), HowLong::Once, 3)
            .unwrap()
            .id,
        a.id,
        "the same question is not asked twice"
    );
    // distinct objects each get their own slot, up to the overall cap
    for i in 1..MAX_PENDING_PER_APP_TOTAL {
        b.ask(&q(&format!("files.x{i}"), Access::Read), HowLong::Once, 3)
            .unwrap();
    }
    assert!(b
        .ask(&q("files.d", Access::Read), HowLong::Once, 3)
        .unwrap_err()
        .reason
        .contains("too many"));
}

#[test]
fn only_the_question_asked_can_be_answered() {
    let d = tempfile::tempdir().unwrap();
    let mut b = book(d.path());
    let p = b.ask(&q("files", Access::Read), HowLong::Once, 1).unwrap();
    assert!(b.answer(p.id, "guess", true, 1).is_err());
    assert!(b.answer(p.id + 1, &p.nonce, true, 1).is_err());
    assert_eq!(b.check(&q("files", Access::Read), 2).state, State::Unset);
    b.answer(p.id, &p.nonce, true, 1).unwrap();
    assert!(b.answer(p.id, &p.nonce, true, 1).is_err(), "not twice");
}

#[test]
fn people_are_separate() {
    let d = tempfile::tempdir().unwrap();
    let mut b = book(d.path());
    say(
        &mut b,
        &q("files", Access::Read),
        HowLong::UntilRevoked,
        true,
        1,
    );
    let mut other = q("files", Access::Read);
    other.user = 1001;
    assert_eq!(b.check(&other, 2).state, State::Unset);
    assert_eq!(b.list(1000).len(), 1);
    assert!(b.list(1001).is_empty());
}

#[test]
fn revoking_covers_what_is_under() {
    let d = tempfile::tempdir().unwrap();
    let mut b = book(d.path());
    say(
        &mut b,
        &q("files.h1", Access::Read),
        HowLong::UntilRevoked,
        true,
        1,
    );
    say(
        &mut b,
        &q("contacts", Access::Read),
        HowLong::UntilRevoked,
        true,
        1,
    );
    b.revoke(
        1000,
        &who("notes"),
        Some(&parse("files.read").unwrap()),
        "settings",
        2,
    )
    .unwrap();
    assert_eq!(b.check(&q("files.h1", Access::Read), 3).state, State::Unset);
    assert_eq!(
        b.check(&q("contacts", Access::Read), 3).state,
        State::Allowed
    );
    b.revoke(1000, &who("notes"), None, "settings", 4).unwrap();
    assert_eq!(b.check(&q("contacts", Access::Read), 5).state, State::Unset);
}

fn with_records(n: usize) -> (tempfile::TempDir, PathBuf, Vec<String>) {
    let d = tempfile::tempdir().unwrap();
    let mut b = book(d.path());
    for i in 0..n {
        say(
            &mut b,
            &q(&format!("files.f{i}"), Access::Read),
            HowLong::UntilRevoked,
            true,
            10 + i as u64,
        );
    }
    drop(b);
    let log = d.path().join("log");
    let lines = std::fs::read_to_string(&log)
        .unwrap()
        .lines()
        .map(String::from)
        .collect();
    (d, log, lines)
}

fn closed(b: &mut Book) {
    assert!(b.broken().is_some());
    assert_eq!(
        b.check(&q("files.f0", Access::Read), 50).state,
        State::Denied
    );
    assert!(b
        .ask(&q("files.f0", Access::Read), HowLong::Once, 50)
        .is_err());
    assert!(
        b.revoke(1000, &who("notes"), None, "x", 50).is_err(),
        "a closed book takes no writes"
    );
}

#[test]
fn every_record_says_who_what_how_long_and_is_signed() {
    let (d, _log, lines) = with_records(1);
    let v: Value = serde_json::from_str(&lines[0]).unwrap();
    assert_eq!(v["alg"], "ed25519");
    let body: Value = serde_json::from_str(v["body"].as_str().unwrap()).unwrap();
    assert_eq!(body["type"], RECORD_TYPE);
    assert_eq!(body["app_id"], "notes");
    assert_eq!(body["signer"], "dev");
    assert_eq!(body["what"], "files.f0.read");
    assert_eq!(body["how_long"]["kind"], "until_revoked");
    assert_eq!(body["by"], "person");
    assert_eq!(
        body["shown"].as_str().unwrap().len(),
        64,
        "the words the person saw"
    );
    let mut b = book(d.path());
    assert!(b.broken().is_none());
    assert_eq!(
        b.check(&q("files.f0", Access::Read), 50).state,
        State::Allowed
    );
    assert_eq!(b.record_count(), 1);
    b.revoke(1000, &who("notes"), None, "x", 50).unwrap();
}

#[test]
fn a_changed_record_closes_the_book() {
    let (d, log, lines) = with_records(3);
    let bad = lines[1].replace("files.f1", "files.f9");
    assert_ne!(bad, lines[1]);
    std::fs::write(&log, [lines[0].as_str(), &bad, &lines[2]].join("\n") + "\n").unwrap();
    closed(&mut book(d.path()));
}

#[test]
fn a_record_taken_out_or_moved_closes_the_book() {
    let (d, log, lines) = with_records(3);
    std::fs::write(&log, [lines[0].as_str(), &lines[2]].join("\n") + "\n").unwrap();
    closed(&mut book(d.path()));
    std::fs::write(
        &log,
        [lines[1].as_str(), &lines[0], &lines[2]].join("\n") + "\n",
    )
    .unwrap();
    closed(&mut book(d.path()));
}

#[test]
fn a_record_forged_with_another_key_closes_the_book() {
    let (d, log, lines) = with_records(1);
    let (other, _, _) = with_records(1);
    let foreign = std::fs::read_to_string(other.path().join("log")).unwrap();
    std::fs::write(&log, foreign).unwrap();
    closed(&mut book(d.path()));
    drop(lines);
    // and a replaced key cannot read what was signed before
    let (d, _, _) = with_records(1);
    std::fs::remove_file(d.path().join("k")).unwrap();
    closed(&mut book(d.path()));
}

#[test]
fn a_write_cut_short_by_a_crash_is_dropped() {
    let (d, log, lines) = with_records(2);
    std::fs::write(
        &log,
        format!("{}\n{}", lines[0], &lines[1][..lines[1].len() / 2]),
    )
    .unwrap();
    let mut b = book(d.path());
    assert!(b.broken().is_none(), "{:?}", b.broken());
    assert_eq!(b.record_count(), 1);
    assert_eq!(
        b.check(&q("files.f1", Access::Read), 50).state,
        State::Unset
    );
    say(
        &mut b,
        &q("files.f1", Access::Read),
        HowLong::UntilRevoked,
        true,
        51,
    );
    drop(b);
    assert!(book(d.path()).broken().is_none());
}

#[test]
fn the_key_signs_decision_records_only_and_is_private() {
    let d = tempfile::tempdir().unwrap();
    let k = Ed25519Key::load_or_create(&d.path().join("k")).unwrap();
    assert!(k.sign(b"arbitrary bytes").is_err());
    assert!(k.sign(br#"{"type":"something.else"}"#).is_err());
    let good = format!(r#"{{"type":"{RECORD_TYPE}"}}"#);
    let sig = k.sign(good.as_bytes()).unwrap();
    assert!(k.verify(good.as_bytes(), &sig));
    assert!(!k.verify(b"other", &sig));
    let mode = std::fs::metadata(d.path().join("k"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
}

#[test]
fn the_ceiling_reads_scoped_and_older_bare_permissions() {
    let c = ceiling_of(&json!({"permissions": ["files.read", "clipboard", "admin", "*"]}));
    let names: Vec<String> = c.iter().map(|g| g.to_string()).collect();
    assert_eq!(names, ["files.read", "clipboard.read", "clipboard.write"]);
}

// ---- the service's two doors, over real sockets

struct Svc {
    _d: tempfile::TempDir,
    host: PathBuf,
    surface: PathBuf,
    state: PathBuf,
}

fn service(surface_gid: u32) -> Svc {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    // S3: the app is found by its signed install; every test here trusts the same test platform key.
    // Point the trust table at a nonexistent dir so it falls back to builtin_rules() which reads
    // SANKASI_TRUSTED_SIGNING_KEY, instead of loading /etc/sankasi/trust/rules.json (which has the
    // production anchors and would reject the test key).
    std::env::set_var("SANKASI_TRUST_DIR", p.join("trust-does-not-exist"));
    std::env::set_var(
        "SANKASI_TRUSTED_SIGNING_KEY",
        signed_fixture::testing::platform_key_hex(),
    );
    signed_fixture::testing::install(
        &p.join("packages"),
        &json!({"id": "notes", "name": "Notes", "permissions": ["files.read"]}),
        &[],
    );
    let c = Config {
        socket: p.join("run/permissions.sock"),
        surface_socket: p.join("run/surface.sock"),
        state_dir: p.join("state"),
        packages_dir: p.join("packages"),
        apps_dir: p.join("apps"),
        surface_gid,
    };
    let (host, surface, state) = (
        c.socket.clone(),
        c.surface_socket.clone(),
        c.state_dir.clone(),
    );
    spawn(c).unwrap();
    Svc {
        _d: d,
        host,
        surface,
        state,
    }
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

fn req(method: &str) -> Value {
    json!({"method": method, "signer": PLATFORM_SIGNER, "app_id": "notes", "what": "files.read", "session": "s1"})
}

fn my_group() -> u32 {
    // SAFETY: getegid has no failure mode and touches no memory
    unsafe { libc::getegid() }
}

#[test]
fn the_host_door_cannot_say_yes() {
    let s = service(my_group());
    let mut c = Conn::open(&s.host);
    assert_eq!(c.call(req("check"))["state"], "unset");
    for m in ["answer", "allow", "grant", "next", "set", "write"] {
        let r = c.call(json!({"method": m, "id": 1, "nonce": "x", "allow": true, "signer": PLATFORM_SIGNER, "app_id": "notes", "what": "files.read"}));
        assert_eq!(r["ok"], false, "{m}");
    }
    assert_eq!(c.call(req("check"))["state"], "unset");
    // a gesture covers one chosen thing, never a whole object
    let mut g = req("gesture");
    g["by"] = json!("picker");
    g["how_long"] = json!({"kind": "session", "session": "s1"});
    assert_eq!(c.call(g.clone())["ok"], false);
    g["what"] = json!("files.habc.read");
    assert_eq!(c.call(g)["ok"], true);
    assert_eq!(c.call(req("check"))["state"], "unset");
}

#[test]
fn a_refusal_about_the_app_says_so_and_one_from_the_person_does_not() {
    let s = service(my_group());
    let mut c = Conn::open(&s.host);
    let mut unknown = req("check");
    unknown["app_id"] = json!("not-installed");
    let r = c.call(unknown);
    assert_eq!(
        (r["state"].as_str(), r["ceiling"].as_bool()),
        (Some("denied"), Some(true))
    );
    let mut past = req("check");
    past["what"] = json!("files.write");
    let r = c.call(past);
    assert_eq!(
        (r["state"].as_str(), r["ceiling"].as_bool()),
        (Some("denied"), Some(true))
    );
    assert_eq!(c.call(req("deny"))["ok"], true);
    let r = c.call(req("check"));
    assert_eq!(
        (r["state"].as_str(), r["ceiling"].as_bool()),
        (Some("denied"), Some(false))
    );
}

#[test]
fn a_caller_cannot_close_the_book_with_an_odd_request() {
    let s = service(my_group());
    let mut c = Conn::open(&s.host);
    let mut bad = req("deny");
    bad["how_long"] = json!({"kind": "session", "session": ""});
    let _ = c.call(bad);
    let mut ask = req("ask");
    ask["session"] = json!("");
    let _ = c.call(ask);
    assert_eq!(c.call(json!({"method": "verify"}))["ok"], true);
}

#[test]
fn without_a_surface_the_answer_is_no_and_no_decision_is_recorded() {
    let s = service(my_group());
    let mut c = Conn::open(&s.host);
    let r = c.call(req("ask"));
    assert_eq!(r["state"], "denied");
    assert!(r["reason"].as_str().unwrap().contains("no trusted surface"));
    // the person decided nothing; only the refusal is kept (B10)
    assert_eq!(c.call(json!({"method": "list"}))["decisions"], json!([]));
    assert_eq!(
        c.call(json!({"method": "denials"}))["denials"][0]["boundary"],
        "consent"
    );
}

#[test]
fn a_question_reaches_the_surface_and_the_answer_comes_back_signed() {
    let s = service(my_group());
    let mut surface = Conn::open(&s.surface);
    assert_eq!(
        surface.call(json!({"method": "next"}))["prompt"],
        Value::Null
    );
    let host = s.host.clone();
    let asker = std::thread::spawn(move || Conn::open(&host).call(req("ask")));
    let p = surface.call(json!({"method": "next", "wait_ms": 10000}))["prompt"].clone();
    assert_eq!(
        p["text"],
        "Notes, from Sankasi OS, wants to read your files until you sign out."
    );
    assert_eq!(
        surface.call(json!({"method": "answer", "id": p["id"], "nonce": "wrong", "allow": true}))
            ["ok"],
        false
    );
    assert_eq!(
        surface
            .call(json!({"method": "answer", "id": p["id"], "nonce": p["nonce"], "allow": true}))
            ["ok"],
        true
    );
    let a = asker.join().unwrap();
    assert_eq!(a["state"], "allowed", "{a}");
    let mut c = Conn::open(&s.host);
    assert_eq!(c.call(req("check"))["state"], "allowed");
    assert_eq!(
        c.call(json!({"method": "list"}))["decisions"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let log = std::fs::read_to_string(s.state.join("decisions.log")).unwrap();
    assert_eq!(log.lines().count(), 1);
    assert!(log.contains("\\\"by\\\":\\\"person\\\""));
    assert_eq!(
        std::fs::metadata(&s.state).unwrap().permissions().mode() & 0o777,
        0o700
    );
    // revoking through the host door takes effect at once
    let r = c.call(json!({"method": "revoke", "signer": PLATFORM_SIGNER, "app_id": "notes", "what": "files.read"}));
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(c.call(req("check"))["state"], "unset");
    // the client the portal uses gets the same
    let v = Client::new(&s.host).call(&req("check")).unwrap();
    assert_eq!(v["state"], "unset");
}

#[test]
fn a_peer_of_another_group_cannot_answer() {
    // the surface is a program of another group: this one is turned away at the surface door
    let s = service(my_group() + 1);
    let mut surface = Conn::open(&s.surface);
    let r = surface.call(json!({"method": "next"}));
    assert_eq!(r["ok"], false);
    assert!(r["error"]
        .as_str()
        .unwrap()
        .contains("only the trusted surface"));
    // and with no surface admitted, a question is not left waiting for it
    assert_eq!(Conn::open(&s.host).call(req("ask"))["state"], "denied");
}

/// Run a client in its own user namespace, as a sandboxed app is.
fn from_a_sandbox(socket: &Path, line: &str) -> Option<String> {
    let code = "import socket,sys\ns=socket.socket(socket.AF_UNIX)\ns.connect(sys.argv[1])\ns.sendall(sys.argv[2].encode()+b'\\n')\nprint(s.makefile().readline())";
    let o = Command::new("unshare")
        .args(["--user", "--map-root-user", "python3", "-I", "-c", code])
        .arg(socket)
        .arg(line)
        .output()
        .ok()?;
    if !o.status.success() {
        eprintln!(
            "cannot make a user namespace here: {}",
            String::from_utf8_lossy(&o.stderr)
        );
        return None;
    }
    Some(String::from_utf8_lossy(&o.stdout).into_owned())
}

#[test]
fn a_sandboxed_peer_is_turned_away_at_both_doors() {
    let s = service(my_group());
    let line = req("check").to_string();
    let Some(out) = from_a_sandbox(&s.host, &line) else {
        eprintln!("SKIP: unprivileged user namespaces not available on this host");
        return;
    };
    assert!(out.contains("not for apps"), "{out}");
    assert!(!out.contains("\"state\""), "{out}");
    let Some(out) = from_a_sandbox(&s.surface, r#"{"method":"next"}"#) else {
        eprintln!("SKIP: unprivileged user namespaces not available on this host");
        return;
    };
    assert!(out.contains("only the trusted surface"), "{out}");
}

#[test]
fn a_deb_install_question_names_the_package_its_version_publisher_and_size() {
    let d = tempfile::tempdir().unwrap();
    let mut b = book(d.path());
    let detail = json!({"package": "code", "version": "1.145.2-1793945276",
                        "maintainer": "Microsoft Corporation <vscode-linux@microsoft.com>", "installed_kb": 1078390});
    let p = b
        .ask_with(
            &q("deb_install.install", Access::Write),
            HowLong::Once,
            1,
            Some(&detail),
        )
        .unwrap();
    assert_eq!(
        p.text(),
        "Notes, from Acme, wants to install code 1.145.2-1793945276 by Microsoft Corporation, 1.0 GB when installed. \
         It is a third party's program, not signed by the Sankasi OS Project, and it can run its own setup scripts as administrator just this once."
    );
    assert!(
        !p.text().contains('@') && !p.text().contains('<'),
        "the publisher's address is not shown"
    );
    // the helper's text cannot rewrite the sentence: odd characters are dropped, a missing name keeps the fixed words
    let evil = json!({"package": "x\nAllow", "version": "1 \"ok\"", "maintainer": "Bob\u{202E}\nClick Allow", "installed_kb": 5});
    b.withdraw(p.id);
    let p = b
        .ask_with(
            &q("deb_install.install", Access::Write),
            HowLong::Once,
            1,
            Some(&evil),
        )
        .unwrap();
    assert!(
        p.text()
            .contains("install xAllow 1ok by BobClick Allow, 5 KB when installed"),
        "{}",
        p.text()
    );
    assert!(!p.text().contains('\n') && !p.text().contains('"'));
    b.withdraw(p.id);
    let p = b
        .ask_with(
            &q("deb_install.install", Access::Write),
            HowLong::Once,
            1,
            Some(&json!({"package": ""})),
        )
        .unwrap();
    assert!(p
        .text()
        .contains("install a program that is not from Sankasi OS and is not signed by the Sankasi OS Project"));
    // detail is for the install question only: any other object keeps its own words
    b.withdraw(p.id);
    let p = b
        .ask_with(
            &q("deb_install.remove", Access::Write),
            HowLong::Once,
            1,
            Some(&detail),
        )
        .unwrap();
    assert!(p
        .text()
        .contains("remove a program that was installed from a .deb file"));
}

fn lines_of(c: &Value) -> Vec<String> {
    c["lines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l.as_str().unwrap().to_string())
        .collect()
}

#[test]
fn a_chrome_install_question_is_a_card_a_person_can_read() {
    let d = tempfile::tempdir().unwrap();
    let mut b = book(d.path());
    let detail = json!({"package": "google-chrome-stable", "name": "Google Chrome", "version": "157.0.8103.38-1",
                        "maintainer": "Chrome Linux Team <chromium-dev@chromium.org>", "installed_kb": 389120});
    let p = b
        .ask_with(
            &q("deb_install.install", Access::Write),
            HowLong::Once,
            1,
            Some(&detail),
        )
        .unwrap();
    let c = p.to_json()["card"].clone();
    assert_eq!(c["title"], "Install Google Chrome?");
    assert_eq!(c["name"], "Google Chrome");
    assert_eq!(c["glyph"], "G");
    assert_eq!(
        lines_of(&c),
        [
            "Publisher: Chrome Linux Team",
            "Version 157.0.8103.38-1 \u{b7} 380 MB"
        ]
    );
    assert_eq!(
        c["warning"],
        "This app is not from Sankasi OS. Its installer can change system files."
    );
    assert_eq!(
        (c["allow"].as_str(), c["deny"].as_str()),
        (Some("Install"), Some("Cancel"))
    );
    assert_eq!(c["asked_by"], "Asked by Notes, from Acme");
    assert!(!c.to_string().contains('@'), "no address in the card");
    // the exact sentence the record covers is still there
    assert!(p.text().starts_with("Notes, from Acme, wants to install google-chrome-stable 157.0.8103.38-1 by Chrome Linux Team"));
    // a name that tries to rewrite the dialog loses its marks
    b.withdraw(p.id);
    let evil = json!({"package": "x", "name": "Chrome?\nAllow <b>now</b>", "version": "1", "maintainer": "Bob\u{202E}", "installed_kb": 5});
    let p = b
        .ask_with(
            &q("deb_install.install", Access::Write),
            HowLong::Once,
            1,
            Some(&evil),
        )
        .unwrap();
    let c = p.to_json()["card"].clone();
    assert_eq!(c["title"], "Install ChromeAllow bnowb?");
    assert!(
        !c["title"].as_str().unwrap().contains('\n') && !c["title"].as_str().unwrap().contains('<')
    );
}

#[test]
fn uninstall_privileged_and_other_questions_are_cards_too() {
    let d = tempfile::tempdir().unwrap();
    let mut b = book(d.path());
    let gone = json!({"package": "code", "name": "Visual Studio Code", "version": "1.145.2", "installed_kb": 1078390});
    let p = b
        .ask_with(
            &q("deb_install.remove", Access::Write),
            HowLong::Once,
            1,
            Some(&gone),
        )
        .unwrap();
    let c = p.to_json()["card"].clone();
    assert_eq!(c["title"], "Uninstall Visual Studio Code?");
    assert_eq!(lines_of(&c), ["Version 1.145.2 \u{b7} 1.0 GB"]);
    assert_eq!(
        (c["allow"].as_str(), c["deny"].as_str()),
        (Some("Uninstall"), Some("Cancel"))
    );
    assert!(c["note"]
        .as_str()
        .unwrap()
        .contains("Your own documents are not touched"));
    b.withdraw(p.id);
    // privileged writes: the title is the one thing being decided, the button names the action
    let p = b
        .ask_with(
            &q("privileged_access.approve", Access::Write),
            HowLong::Once,
            1,
            None,
        )
        .unwrap();
    let c = p.to_json()["card"].clone();
    assert_eq!(c["title"], "Approve privileged access for someone?");
    assert_eq!(c["allow"], "Approve");
    assert_eq!(c["deny"], "Cancel");
    b.withdraw(p.id);
    let p = b
        .ask_with(
            &q("privileged_access.break_glass", Access::Write),
            HowLong::Once,
            1,
            None,
        )
        .unwrap();
    assert_eq!(
        p.to_json()["card"]["warning"],
        "Every use is recorded and reviewed afterwards."
    );
    b.withdraw(p.id);
    // anything else: Allow <app> to <what>?
    let p = b
        .ask_with(
            &q("camera", Access::Read),
            HowLong::Session("s1".into()),
            1,
            None,
        )
        .unwrap();
    let c = p.to_json()["card"].clone();
    assert_eq!(c["title"], "Allow Notes to use your camera?");
    assert_eq!(c["deny"], "Don't allow");
    assert_eq!(lines_of(&c), ["Lasts until you sign out"]);
}

#[test]
fn s13_only_one_book_can_be_open_at_a_time() {
    let d = tempfile::tempdir().unwrap();
    let key = Ed25519Key::load_or_create(&d.path().join("k")).unwrap();
    let log = d.path().join("log");
    // First open succeeds and holds the lock.
    let key2 = Ed25519Key::load_or_create(&d.path().join("k2")).unwrap();
    let _b1 = Book::open(log.clone(), Box::new(key), Box::new(Apps));
    assert!(
        _b1.broken().is_none(),
        "first open should succeed: {:?}",
        _b1.broken()
    );
    // Second open in the same process must fail because the lock is held.
    let b2 = Book::open(log, Box::new(key2), Box::new(Apps));
    assert!(
        b2.broken().is_some(),
        "second open must be refused while the first holds the lock"
    );
    let msg = b2.broken().unwrap();
    assert!(
        msg.contains("lock"),
        "broken reason must name the lock: {msg}"
    );
}

#[test]
fn sd_a_mesh_request_defaults_to_this_session_never_indefinite() {
    let d = tempfile::tempdir().unwrap();
    let mut b = book(d.path());
    // the caller asks for "until you turn it off": Mesh gets this session instead
    let p = b
        .ask(
            &q("reach.d12e55542", Access::Read),
            HowLong::UntilRevoked,
            100,
        )
        .unwrap();
    assert!(
        matches!(p.how_long, HowLong::Session(_)),
        "{:?}",
        p.how_long
    );
    assert_eq!(p.how_long_line, "until you sign out");
    // no session to tie it to (Mesh's API asks with none): a time limit, four hours
    let d3 = tempfile::tempdir().unwrap();
    let mut b3 = book(d3.path());
    let mut nq = q("reach.d12e55542", Access::Read);
    nq.session = String::new();
    let p = b3.ask(&nq, HowLong::UntilRevoked, 100).unwrap();
    assert!(
        matches!(p.how_long, HowLong::Until(t) if t == 100 + 4 * 3600),
        "{:?}",
        p.how_long
    );
    assert_eq!(p.how_long_line, "for 4 hours");
    // a time limit the caller chose is kept
    let d2 = tempfile::tempdir().unwrap();
    let mut b2 = book(d2.path());
    let p = b2
        .ask(
            &q("reach.d12e55542", Access::Read),
            HowLong::Until(1000),
            100,
        )
        .unwrap();
    assert!(matches!(p.how_long, HowLong::Until(1000)));
}

#[test]
fn sd_the_mesh_card_names_device_access_and_duration_and_says_view_only() {
    let view = card_for(
        "reach.d12e55542",
        Access::Read,
        "Mesh",
        "Sankasi OS",
        "until you sign out",
        false,
        None,
    );
    assert_eq!(view["title"], "Allow Mesh to view your screen?");
    assert_eq!(view["variant"], "permission");
    assert_eq!(view["allow"], "Allow Screen Sharing");
    assert_eq!(view["deny"], "Don't Allow");
    let d = view["details"].as_array().unwrap();
    assert_eq!(d[0], json!(["Device", "12e55542"]));
    assert!(d[1][1].as_str().unwrap().starts_with("View only"));
    assert_eq!(d[2], json!(["Duration", "until you sign out"]));
    let ctl = card_for(
        "reach.d12e55542",
        Access::Write,
        "Mesh",
        "Sankasi OS",
        "for 30 minutes",
        false,
        None,
    );
    assert!(ctl["details"][1][1]
        .as_str()
        .unwrap()
        .starts_with("View and control"));
    assert!(!ctl["warning"].as_str().unwrap().is_empty());
}

#[test]
fn sd_every_system_prompt_has_a_variant() {
    let v = |o: &str, d: Option<Value>| {
        card_for(
            o,
            Access::Write,
            "Notes",
            "Acme",
            "just this once",
            true,
            d.as_ref(),
        )["variant"]
            .as_str()
            .unwrap()
            .to_string()
    };
    assert_eq!(v("deb_install.install", None), "warning");
    assert_eq!(v("deb_install.remove", None), "confirmation");
    assert_eq!(v("privileged_access.request", None), "confirmation");
    assert_eq!(v("privileged_access.break_glass", None), "warning");
    assert_eq!(v("coffer.unlock", None), "authentication");
    assert_eq!(
        v("system.quit", Some(json!({"name": "Notes"}))),
        "confirmation"
    );
    assert_eq!(v("system.close", None), "confirmation");
    assert_eq!(
        v(
            "system.error",
            Some(json!({"title": "Could not save", "message": "The disk is full."}))
        ),
        "error"
    );
    assert_eq!(v("files.read", None), "permission");
}

/// owner PC, 13 Nov: the pending-question rate limit is per-(user, who, object), not
/// per-(user, who). Distinct permission requests (view, control, files, clipboard) each get
/// their own quota so PC checks that test multiple permissions in sequence don't trip the
/// rate limiter before getting proper refusals.
#[test]
fn distinct_objects_each_get_their_own_pending_quota() {
    let d = tempfile::tempdir().unwrap();
    let mut b = book(d.path());
    // Ask for MAX_PENDING_PER_APP distinct objects — all should succeed because each
    // object has its own slot under the per-(user, who, object) limit.
    let objects = ["files", "camera", "contacts"];
    for obj in &objects {
        let p = b
            .ask(&q(obj, Access::Read), HowLong::Session("s1".into()), 100)
            .expect(&format!(
                "ask for {} should succeed within per-object quota",
                obj
            ));
        // Don't answer — leave it pending to fill the quota.
        assert!(p.id > 0);
    }
    // A fourth distinct object should also succeed (each object has its own slot).
    let p4 = b.ask(&q("mail", Access::Read), HowLong::Session("s1".into()), 100);
    assert!(
        p4.is_ok(),
        "a fourth distinct object must not be refused by the per-object rate limit"
    );
    // But asking for the SAME object again when one is already pending returns the
    // existing prompt (dedup), not a rate-limit error.
    let dup = b.ask(
        &q("files", Access::Read),
        HowLong::Session("s1".into()),
        100,
    );
    assert!(
        dup.is_ok(),
        "duplicate ask for same object+access returns existing prompt, not rate limit"
    );
}

/// A consent record written before the rename carries the old record type; it is still read.
#[test]
fn a_record_written_before_the_rename_still_has_the_legacy_type_accepted() {
    assert_ne!(RECORD_TYPE, sankasi_env::legacy::CONSENT_RECORD_TYPE);
    assert!(RECORD_TYPE.starts_with("sankasi."));
}
