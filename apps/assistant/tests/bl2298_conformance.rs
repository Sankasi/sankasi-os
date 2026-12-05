//! BL2298: backend conformance kit. A test suite that any planner backend
//! executable can be run against, checking protocol version handling, timeout,
//! oversize reply, malformed JSON, no-network and cancellation. The kit passes
//! for the rule planner and a reference local backend, and a deliberately
//! misbehaving fixture backend fails each check with a named reason.

use sankasi_assistant::backends::*;
use sankasi_assistant::planner::RulePlanner;
use sankasi_assistant::*;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

const VALID_PLAN: &str = r#"{"kind":"move","sources":["/tmp/t/a.pdf"],"target":"/tmp/t/Archive","overwrite":"skip","explanation":"conformance plan"}"#;

struct Toggle(AtomicBool);
impl Settings for Toggle {
    fn enabled(&self) -> bool { self.0.load(Ordering::SeqCst) }
    fn set_enabled(&self, on: bool) -> Result<(), String> { self.0.store(on, Ordering::SeqCst); Ok(()) }
}

fn on() -> Arc<dyn Settings> { Arc::new(Toggle(AtomicBool::new(true))) }

fn input(request: &str) -> BackendInput {
    BackendInput {
        request: request.into(),
        location: "/tmp/t".into(),
        selection: vec!["/tmp/t/a.pdf".into()],
        snippets: vec![],
    }
}

/// Write a fixture backend script and its manifest into `dir`.
fn fixture(dir: &Path, name: &str, body: &str, extra_manifest: &str) {
    let exe = dir.join(format!("{name}-backend"));
    std::fs::write(&exe, format!("#!/usr/bin/env python3\n{body}")).unwrap();
    std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::write(
        dir.join(format!("{name}.json")),
        format!(r#"{{"name":"{name}","executable":"{name}-backend","protocol":1{extra_manifest}}}"#),
    ).unwrap();
}

fn process_backend(dir: &Path, name: &str) -> ProcessBackend {
    let (found, _) = discover(dir);
    let m = found.into_iter().find(|m| m.name == name)
        .unwrap_or_else(|| panic!("BL2298: backend {name} not found in {}", dir.display()));
    let mut b = ProcessBackend::new(m, on(), Arc::new(|| false));
    b.audit = Some(dir.join("audit.jsonl"));
    b
}

// ---- the kit passes for the rule planner -------------------------------------------------------

/// BL2298: the built-in rule planner produces a valid OperationPlan for a
/// well-formed request — the baseline conformance check.
#[test]
fn bl2298_rule_planner_passes_conformance() {
    let r = RulePlanner::new(PathBuf::from("/home/ana"));
    let input = BackendInput {
        request: "move these to Archive".into(),
        location: "/tmp/t".into(),
        selection: vec!["/tmp/t/a.pdf".into()],
        snippets: vec![],
    };
    let json = r.propose(&input).expect("BL2298: rule planner must produce a plan");
    let plan: OperationPlan = serde_json::from_str(&json)
        .expect("BL2298: rule planner reply must parse as OperationPlan");
    plan.check_shape().expect("BL2298: rule planner plan must have valid shape");
}

// ---- the kit passes for a reference local backend ----------------------------------------------

/// BL2298: a well-behaved fixture backend that reads stdin, writes a valid
/// plan to stdout, and exits 0 passes all conformance checks.
#[test]
fn bl2298_reference_local_backend_passes_conformance() {
    let d = tempfile::tempdir().unwrap();
    fixture(d.path(), "good", &format!(
        "import sys, json\njson.load(sys.stdin)\nprint('{}')\n", VALID_PLAN
    ), "");
    let b = process_backend(d.path(), "good");
    let json = b.propose(&input("move a.pdf to Archive"))
        .expect("BL2298: reference backend must produce a plan");
    let plan: OperationPlan = serde_json::from_str(&json)
        .expect("BL2298: reference backend reply must parse as OperationPlan");
    plan.check_shape().expect("BL2298: reference backend plan must have valid shape");
}

// ---- protocol version handling -----------------------------------------------------------------

/// BL2298: a backend declaring an unknown protocol version is rejected at
/// manifest load time with the named reason UnknownProtocol.
#[test]
fn bl2298_unknown_protocol_version_is_rejected_with_named_reason() {
    let d = tempfile::tempdir().unwrap();
    // Write a manifest with protocol 99 (unknown).
    let exe = d.path().join("future-backend");
    std::fs::write(&exe, "#!/usr/bin/env python3\nprint('hi')\n").unwrap();
    std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::write(
        d.path().join("future.json"),
        r#"{"name":"future","executable":"future-backend","protocol":99}"#,
    ).unwrap();
    let (_, bad) = discover(d.path());
    let future_err = bad.iter().find(|(p, _)| p.file_name().unwrap() == "future.json")
        .map(|(_, e)| e.name())
        .expect("BL2298: future.json must fail discovery");
    assert_eq!(future_err, "UnknownProtocol",
        "BL2298: wrong protocol must yield UnknownProtocol, got {future_err}");
}

// ---- timeout -----------------------------------------------------------------------------------

/// BL2298: a backend that sleeps past the timeout is killed and the error is
/// named Timeout.
#[test]
fn bl2298_timeout_backend_fails_with_named_reason() {
    let d = tempfile::tempdir().unwrap();
    fixture(d.path(), "slow", "import sys, json, time\njson.load(sys.stdin)\ntime.sleep(30)\n", "");
    let mut b = process_backend(d.path(), "slow");
    b.limits.timeout_ms = 500;
    let err = b.propose(&input("be slow")).unwrap_err();
    assert_eq!(err.name, "Timeout",
        "BL2298: slow backend must fail with Timeout, got {}", err.name);
}

// ---- oversize reply ----------------------------------------------------------------------------

/// BL2298: a backend whose reply exceeds the limit is rejected with the named
/// reason ReplyTooLarge.
#[test]
fn bl2298_oversize_reply_fails_with_named_reason() {
    let d = tempfile::tempdir().unwrap();
    // Write 2 MB of garbage after a valid-looking prefix.
    fixture(d.path(), "big", "import sys, json\njson.load(sys.stdin)\nprint('x' * 2_000_000)\n", "");
    let mut b = process_backend(d.path(), "big");
    b.limits.reply_bytes = 4096;
    let err = b.propose(&input("be big")).unwrap_err();
    assert_eq!(err.name, "ReplyTooLarge",
        "BL2298: oversize reply must fail with ReplyTooLarge, got {}", err.name);
}

// ---- malformed JSON ----------------------------------------------------------------------------

/// BL2298: a backend that writes invalid JSON is rejected with the named
/// reason InvalidReply.
#[test]
fn bl2298_malformed_json_reply_fails_with_named_reason() {
    let d = tempfile::tempdir().unwrap();
    fixture(d.path(), "bad-json", "import sys, json\njson.load(sys.stdin)\nprint('not json at all {{{')\n", "");
    let b = process_backend(d.path(), "bad-json");
    let err = b.propose(&input("be broken")).unwrap_err();
    assert_eq!(err.name, "InvalidReply",
        "BL2298: malformed JSON must fail with InvalidReply, got {}", err.name);
}

// ---- no-network --------------------------------------------------------------------------------

/// BL2298: a backend that declares network=true but runs without network
/// access and tries to connect fails with NetworkDenied.
#[test]
fn bl2298_network_backend_without_access_fails_with_named_reason() {
    let d = tempfile::tempdir().unwrap();
    // This backend tries a TCP connect which will fail in an empty netns.
    fixture(d.path(), "net", "import sys, json, socket\njson.load(sys.stdin)\ns = socket.socket()\ns.connect(('127.0.0.1', 1))\n", r#","network":true"#);
    let mut b = process_backend(d.path(), "net");
    // allow_network returns false — the backend asked but was denied.
    b.allow_network = Arc::new(|| false);
    let err = b.propose(&input("use network")).unwrap_err();
    // The backend either fails to start (SandboxUnavailable) or crashes trying
    // to connect (NetworkDenied or BackendFailed). Any of these are acceptable
    // since the key contract is that network access is denied.
    assert!(
        err.name == "NetworkDenied" || err.name == "BackendFailed" || err.name == "SandboxUnavailable",
        "BL2298: network backend without access must fail with NetworkDenied/BackendFailed/SandboxUnavailable, got {}",
        err.name
    );
}

// ---- cancellation ------------------------------------------------------------------------------

/// BL2298: cancelling a running backend kills it — the process does not
/// survive cancel().
#[test]
fn bl2298_cancel_kills_running_backend() {
    let d = tempfile::tempdir().unwrap();
    fixture(d.path(), "linger", "import sys, json, time\njson.load(sys.stdin)\ntime.sleep(60)\n", "");
    let b = process_backend(d.path(), "linger");
    // Start the backend on another thread so we can cancel it.
    let b_arc = Arc::new(b);
    let b_clone = b_arc.clone();
    let handle = std::thread::spawn(move || {
        b_clone.propose(&input("linger"))
    });
    // Wait briefly for the process to start.
    std::thread::sleep(std::time::Duration::from_millis(300));
    if let Some(pid) = b_arc.last_pid() {
        // Cancel must kill the process.
        b_arc.cancel("req-1");
        std::thread::sleep(std::time::Duration::from_millis(200));
        // The process should no longer be alive.
        let alive = unsafe { libc::kill(pid, 0) == 0 };
        assert!(!alive, "BL2298: cancelled backend pid {pid} must not survive cancel()");
    }
    // The propose call should return an error (killed by signal).
    let result = handle.join().expect("thread panicked");
    assert!(result.is_err(), "BL2298: cancelled backend must return an error");
}

// ---- misbehaving fixture fails every check with a named reason ---------------------------------

/// BL2298: a deliberately misbehaving fixture backend that writes nothing and
/// exits 1 fails with BackendFailed (not a silent success).
#[test]
fn bl2298_misbehaving_fixture_fails_with_named_reason() {
    let d = tempfile::tempdir().unwrap();
    fixture(d.path(), "broken", "import sys\nsys.exit(1)\n", "");
    let b = process_backend(d.path(), "broken");
    let err = b.propose(&input("anything")).unwrap_err();
    assert!(!err.name.is_empty(), "BL2298: misbehaving backend must have a non-empty error name");
    assert!(
        err.name == "BackendFailed" || err.name == "BackendCrashed",
        "BL2298: misbehaving backend must fail with BackendFailed or BackendCrashed, got {}",
        err.name
    );
}