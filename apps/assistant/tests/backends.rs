//! BL1986-BL1989 and BL2041: backend manifests, selection, no network, the off switch, limits and the audit log, with fixture
//! backends (small python programs) started for real.
use sankasi_assistant::backends::*;
use sankasi_assistant::*;
use std::net::TcpListener;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;

const PLAN: &str = r#"{"kind":"move","sources":["/tmp/t/a.pdf"],"target":"/tmp/t/Archive","overwrite":"skip","explanation":"fixture plan"}"#;

fn backend_file(dir: &Path, name: &str, body: &str, extra: &str) {
    let exe = dir.join(format!("{name}-backend"));
    std::fs::write(&exe, format!("#!/usr/bin/env python3\n{body}")).unwrap();
    std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::write(dir.join(format!("{name}.json")), format!(r#"{{"name":"{name}","executable":"{name}-backend","protocol":1{extra}}}"#)).unwrap();
}

fn echo_body() -> String {
    format!("import sys, json\njson.load(sys.stdin)\nprint('{}')\n", PLAN)
}

struct Toggle(AtomicBool);
impl Settings for Toggle {
    fn enabled(&self) -> bool { self.0.load(Ordering::SeqCst) }
    fn set_enabled(&self, on: bool) -> Result<(), String> { self.0.store(on, Ordering::SeqCst); Ok(()) }
}

fn on() -> Arc<dyn Settings> { Arc::new(Toggle(AtomicBool::new(true))) }

fn process(dir: &Path, name: &str, settings: Arc<dyn Settings>, allow_net: bool) -> ProcessBackend {
    let (found, _) = discover(dir);
    let m = found.into_iter().find(|m| m.name == name).unwrap_or_else(|| panic!("no backend {name}"));
    let mut b = ProcessBackend::new(m, settings, Arc::new(move || allow_net));
    b.audit = Some(dir.join("audit.jsonl"));
    b
}

fn input(request: &str) -> BackendInput {
    BackendInput { request: request.into(), location: "/tmp/t".into(), selection: vec!["/tmp/t/a.pdf".into()], snippets: vec![] }
}

fn alive(pid: i32) -> bool {
    unsafe { libc::kill(pid, 0) == 0 }
}

#[test]
fn bl1986_a_fixture_backend_is_discovered_selected_by_name_and_answers_through_propose_and_a_bad_protocol_is_named() {
    let d = tempfile::tempdir().unwrap();
    backend_file(d.path(), "echo", &echo_body(), "");
    backend_file(d.path(), "other", &echo_body(), r#","description":"a second one""#);
    // an unknown protocol version, and an executable that is not there
    std::fs::write(d.path().join("future.json"), r#"{"name":"future","executable":"echo-backend","protocol":2}"#).unwrap();
    std::fs::write(d.path().join("ghost.json"), r#"{"name":"ghost","executable":"nothing-here","protocol":1}"#).unwrap();
    let (found, bad) = discover(d.path());
    assert_eq!(found.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(), ["echo", "other"], "the others still load");
    let bad: Vec<(String, &'static str)> = bad.iter().map(|(p, e)| (p.file_name().unwrap().to_string_lossy().into_owned(), e.name())).collect();
    assert_eq!(bad, [("future.json".to_string(), "UnknownProtocol"), ("ghost.json".to_string(), "MissingExecutable")]);
    assert!(parse_manifest(&d.path().join("future.json")).unwrap_err().message().contains("protocol 2"));

    // selected by name through the settings file, and answering through Propose
    let tmp = tempfile::tempdir().unwrap();
    let settings_file = tmp.path().join("desktop.json");
    std::fs::write(&settings_file, r#"{"ask_sankasi_backend":"echo"}"#).unwrap();
    let mut sel = SelectedBackend::new(d.path().to_path_buf(), settings_file.clone(), on());
    sel.audit = Some(tmp.path().join("audit.jsonl"));
    let svc = Service::new(Arc::new(sel), on(), Scope::new(vec![PathBuf::from("/tmp")]));
    let plan = svc.propose_plan("anything", &serde_json::to_string(&Context { location: "/tmp/t".into(), selection: vec!["/tmp/t/a.pdf".into()], snippets: vec![] }).unwrap()).unwrap();
    assert_eq!((plan.kind, plan.explanation.as_str(), plan.id.as_str()), (Kind::Move, "fixture plan", "plan-1"));
    // the choice applies on the next request: back to the built-in planner
    std::fs::write(&settings_file, r#"{"ask_sankasi_backend":"rule"}"#).unwrap();
    let e = svc.propose_plan("write a poem", "{\"location\":\"/tmp/t\",\"selection\":[]}");
    assert!(matches!(e, Err(AssistantError::NoPlan(_))), "{e:?}");
    // a name that is not installed is named, not guessed
    std::fs::write(&settings_file, r#"{"ask_sankasi_backend":"nope"}"#).unwrap();
    let e = svc.propose_plan("x", "{\"location\":\"/tmp\",\"selection\":[]}");
    assert!(matches!(&e, Err(AssistantError::BackendFailed(m)) if m.contains("UnknownBackend")), "{e:?}");
}

#[test]
fn bl1987_no_network_unless_the_person_allows_it_and_the_manifest_declares_it() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let accepted = Arc::new(AtomicUsize::new(0));
    let a2 = accepted.clone();
    std::thread::spawn(move || {
        for c in listener.incoming().flatten() {
            a2.fetch_add(1, Ordering::SeqCst);
            drop(c);
        }
    });
    let body = format!("import sys, json, socket\nr = json.load(sys.stdin)\ntry:\n    socket.create_connection(('127.0.0.1', int(r['request'].split()[-1])), timeout=2).close()\nexcept OSError as e:\n    sys.stderr.write('network: %s\\n' % e)\n    sys.exit(1)\nprint('{}')\n", PLAN);
    let d = tempfile::tempdir().unwrap();
    backend_file(d.path(), "plain", &body, "");
    backend_file(d.path(), "netty", &body, r#","network":true"#);
    let req = format!("connect {port}");
    // setting off: the backend cannot connect, whatever its manifest says
    for name in ["plain", "netty"] {
        let e = process(d.path(), name, on(), false).propose(&input(&req)).unwrap_err();
        assert_eq!(e.name, "NetworkDenied", "{name}: {e:?}");
    }
    std::thread::sleep(std::time::Duration::from_millis(200));
    assert_eq!(accepted.load(Ordering::SeqCst), 0, "the listener saw no connection in the default case");
    // setting on, but the manifest does not declare network: still none
    let e = process(d.path(), "plain", on(), true).propose(&input(&req)).unwrap_err();
    assert_eq!(e.name, "NetworkDenied");
    std::thread::sleep(std::time::Duration::from_millis(200));
    assert_eq!(accepted.load(Ordering::SeqCst), 0);
    // both: it connects
    let reply = process(d.path(), "netty", on(), true).propose(&input(&req)).unwrap();
    assert!(reply.contains("fixture plan"));
    std::thread::sleep(std::time::Duration::from_millis(200));
    assert_eq!(accepted.load(Ordering::SeqCst), 1);
    // the chosen backend through the service path: a network backend needs the setting
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("desktop.json");
    std::fs::write(&file, r#"{"ask_sankasi_backend":"netty"}"#).unwrap();
    let mut sel = SelectedBackend::new(d.path().to_path_buf(), file.clone(), on());
    sel.audit = Some(tmp.path().join("a.jsonl"));
    assert_eq!(sel.propose(&input(&req)).unwrap_err().name, "NetworkNotAllowed");
    std::fs::write(&file, r#"{"ask_sankasi_backend":"netty","ask_sankasi_allow_network":true}"#).unwrap();
    assert!(sel.propose(&input(&req)).is_ok());
}

#[test]
fn bl1988_the_off_switch_stops_a_running_backend_within_a_second_and_the_next_call_spawns_nothing() {
    let d = tempfile::tempdir().unwrap();
    backend_file(d.path(), "slow", "import sys, time\nsys.stdin.read()\ntime.sleep(60)\n", "");
    let clock = Arc::new(ManualClock::default());
    // Ask Sankasi is on until 100 ms on the injected clock, then Settings turns it off
    struct FlipAt(Arc<ManualClock>, u64);
    impl Settings for FlipAt {
        fn enabled(&self) -> bool { self.0.now_ms() < self.1 }
        fn set_enabled(&self, _: bool) -> Result<(), String> { Ok(()) }
    }
    let mut b = process(d.path(), "slow", Arc::new(FlipAt(clock.clone(), 100)), false);
    b.clock = clock.clone();
    let e = b.propose(&input("anything")).unwrap_err();
    assert_eq!(e.name, "Disabled", "{e:?}");
    let pid = b.last_pid().expect("it was started");
    assert!(!alive(pid), "the backend process is gone");
    let ended = clock.now_ms();
    assert!(ended >= 100 && ended <= 100 + 1000, "stopped within a second of the switch: {ended} ms");
    assert_eq!(b.spawn_count(), 1);
    // the next call is refused before anything starts
    let e = b.propose(&input("again")).unwrap_err();
    assert_eq!(e.name, "Disabled");
    assert_eq!(b.spawn_count(), 1, "nothing was spawned for it");
    // through the service the error is the named Disabled one
    let svc = Service::new(Arc::new(b), Arc::new(Toggle(AtomicBool::new(true))), Scope::new(vec![PathBuf::from("/tmp")]));
    let e = svc.propose_plan("x", "{\"location\":\"/tmp\",\"selection\":[]}");
    assert!(matches!(e, Err(AssistantError::Disabled(_))), "{e:?}");
}

#[test]
fn bl1989_time_memory_reply_size_and_garbage_each_have_a_named_error_and_the_service_carries_on() {
    let d = tempfile::tempdir().unwrap();
    backend_file(d.path(), "sleepy", "import sys, time\nsys.stdin.read()\ntime.sleep(60)\n", "");
    backend_file(d.path(), "hog", "import sys\nsys.stdin.read()\nx = bytearray(512 * 1024 * 1024)\nprint('{}')\n", "");
    backend_file(d.path(), "loud", "import sys\nsys.stdin.read()\nsys.stdout.write('x' * (2 * 1024 * 1024))\n", "");
    backend_file(d.path(), "garbage", "import sys\nsys.stdin.read()\nprint('this is not a plan')\n", "");
    backend_file(d.path(), "forker", "import sys, os\nsys.stdin.read()\ntry:\n    os.fork()\nexcept OSError as e:\n    sys.stderr.write('fork refused: %s\\n' % e)\n    sys.exit(3)\nprint('{}')\n", "");
    backend_file(d.path(), "good", &echo_body(), "");
    let run = |name: &str| {
        let mut b = process(d.path(), name, on(), false);
        let c = Arc::new(ManualClock::default());
        b.clock = c;
        let r = b.propose(&input("x"));
        (r, b.last_pid())
    };
    let (r, pid) = run("sleepy");
    assert_eq!(r.unwrap_err().name, "Timeout");
    assert!(!alive(pid.unwrap()), "a timed-out backend is killed");
    assert_eq!(run("hog").0.unwrap_err().name, "OutOfMemory");
    assert_eq!(run("loud").0.unwrap_err().name, "ReplyTooLarge");
    assert_eq!(run("garbage").0.unwrap_err().name, "InvalidReply");
    let e = run("forker").0.unwrap_err();
    assert!(e.message.contains("fork refused"), "a backend cannot start another process: {e:?}");
    // the service keeps answering the next request
    assert!(run("good").0.is_ok());
    // and the service maps each to its named error on the bus
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("desktop.json");
    let mut sel = SelectedBackend::new(d.path().to_path_buf(), file.clone(), on());
    sel.audit = Some(tmp.path().join("a.jsonl"));
    let svc = Service::new(Arc::new(sel), on(), Scope::new(vec![PathBuf::from("/tmp")]));
    let ctx = serde_json::to_string(&Context { location: "/tmp/t".into(), selection: vec!["/tmp/t/a.pdf".into()], snippets: vec![] }).unwrap();
    std::fs::write(&file, r#"{"ask_sankasi_backend":"garbage"}"#).unwrap();
    assert!(matches!(svc.propose_plan("x", &ctx), Err(AssistantError::InvalidPlan(_))));
    std::fs::write(&file, r#"{"ask_sankasi_backend":"loud"}"#).unwrap();
    assert!(matches!(svc.propose_plan("x", &ctx), Err(AssistantError::BackendLimit(m)) if m.contains("ReplyTooLarge")));
    std::fs::write(&file, r#"{"ask_sankasi_backend":"good"}"#).unwrap();
    assert!(svc.propose_plan("x", &ctx).is_ok(), "the next request is answered");
}

#[test]
fn bl2041_each_run_is_audited_with_the_name_id_duration_status_and_reply_size_and_never_the_request() {
    let d = tempfile::tempdir().unwrap();
    backend_file(d.path(), "echo", &echo_body(), "");
    backend_file(d.path(), "garbage", "import sys\nsys.stdin.read()\nprint('nope')\n", "");
    let b = process(d.path(), "echo", on(), false);
    let audit = d.path().join("audit.jsonl");
    let mut req = input("tidy up ZEBRA-7731 please");
    req.snippets = vec![Snippet { path: "/tmp/t/a.txt".into(), text: "the secret snippet MARKER-SNIPPET-42".into() }];
    b.propose(&req).unwrap();
    let text = std::fs::read_to_string(&audit).unwrap();
    let lines: Vec<serde_json::Value> = text.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    assert_eq!(lines.len(), 1, "one entry for the run");
    let e = &lines[0];
    assert_eq!(e["backend"], "echo");
    assert_eq!(e["request_id"], "req-1");
    assert_eq!(e["exit_status"], "exit 0");
    assert_eq!(e["reply_bytes"], PLAN.len() + 1);
    assert!(e["duration_ms"].is_u64());
    assert!(!text.contains("ZEBRA-7731") && !text.contains("MARKER-SNIPPET-42") && !text.contains("a.pdf"), "no request text, snippet or path: {text}");
    // a failure is audited too
    let g = process(d.path(), "garbage", on(), false);
    assert!(g.propose(&req).is_err());
    let text = std::fs::read_to_string(&audit).unwrap();
    assert_eq!(text.lines().count(), 2);
    assert!(text.lines().nth(1).unwrap().contains("garbage") && !text.contains("ZEBRA-7731"));
}
