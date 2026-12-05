//! BL1924 (Files calls the Ask Sankasi service and shows the plan on the approval sheet), BL1925 (the approval token guard),
//! BL1926 (drift invalidates an approval), BL1930 (the audit trail), BL1931 (the service is missing, slow or crashing) and
//! the Files side of BL1932 (the disclosure before the first send). The service is the real `sankasi-assistant` service on a
//! private bus with a deterministic fake planner; no model or network is involved.
use crate::ask::{self, GuardError, Op, Overwrite, Proposal};
use crate::askcall::{TEST_BUS, TEST_ENABLED};
use crate::batch2_harness::*;
use crate::controls::Act;
use crate::dialogs::ActiveDialog;
use crate::model::FileModel;
use sankasi_assistant::{Backend, BackendError, BackendInput, Scope, Service, Settings};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Default)]
struct Planner {
    reply: Mutex<String>,
    seen: Mutex<Vec<BackendInput>>,
    cancelled: Mutex<Vec<String>>,
    /// Never answers (until the test ends).
    hang: AtomicBool,
}
impl Backend for Planner {
    fn propose(&self, input: &BackendInput) -> Result<String, BackendError> {
        self.seen.lock().unwrap().push(input.clone());
        if self.hang.load(Ordering::SeqCst) {
            while self.hang.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        Ok(self.reply.lock().unwrap().clone())
    }
    fn cancel(&self, id: &str) {
        self.cancelled.lock().unwrap().push(id.to_string());
    }
}
struct On;
impl Settings for On {
    fn enabled(&self) -> bool {
        true
    }
    fn set_enabled(&self, _on: bool) -> Result<(), String> {
        Ok(())
    }
}

/// Lets a hanging planner go when the test ends, so the service shuts down at once.
struct Release(Arc<Planner>);
impl Drop for Release {
    fn drop(&mut self) {
        self.0.hang.store(false, Ordering::SeqCst);
    }
}

struct Bus {
    daemon: Child,
    address: String,
    conn: Option<zbus::blocking::Connection>,
}
impl Drop for Bus {
    fn drop(&mut self) {
        TEST_BUS.with(|b| *b.borrow_mut() = None);
        TEST_ENABLED.with(|e| e.set(None));
        self.conn = None;
        let _ = self.daemon.kill();
        let _ = self.daemon.wait();
    }
}

fn bus() -> Bus {
    let mut daemon = Command::new("dbus-daemon").args(["--session", "--nofork", "--print-address=1"]).stdout(Stdio::piped()).spawn().expect("dbus-daemon");
    let mut address = String::new();
    BufReader::new(daemon.stdout.take().unwrap()).read_line(&mut address).unwrap();
    let address = address.trim().to_string();
    TEST_BUS.with(|b| *b.borrow_mut() = Some(address.clone()));
    TEST_ENABLED.with(|e| e.set(Some(true)));
    Bus { daemon, address, conn: None }
}

fn serve(bus: &mut Bus, planner: Arc<Planner>, roots: Vec<PathBuf>) {
    let service = Service::new(planner, Arc::new(On), Scope::new(roots));
    bus.conn = Some(zbus::blocking::connection::Builder::address(bus.address.as_str()).unwrap().serve_at(sankasi_assistant::OBJECT_PATH, service).unwrap().name(sankasi_assistant::BUS_NAME).unwrap().build().unwrap());
}

fn world() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let t = tempfile::tempdir().unwrap();
    let (src, dest) = (t.path().join("src"), t.path().join("dest"));
    std::fs::create_dir_all(&src).unwrap();
    std::fs::create_dir_all(&dest).unwrap();
    std::fs::write(src.join("a.txt"), "A-original").unwrap();
    std::fs::write(src.join("b.txt"), "B-original").unwrap();
    crate::model::set_test_trash_base(t.path().join("Trash"));
    (t, src, dest)
}

fn plan(kind: &str, sources: &[PathBuf], target: Option<&Path>) -> String {
    serde_json::json!({"kind": kind, "sources": sources, "target": target, "overwrite": "keep_both", "required_rights": [], "explanation": "Moving the two files for you."}).to_string()
}

fn snapshot(root: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut out = Vec::new();
    let mut st = vec![root.to_path_buf()];
    while let Some(d) = st.pop() {
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            if e.path().is_dir() {
                st.push(e.path());
            } else {
                out.push((e.path(), std::fs::read(e.path()).unwrap()));
            }
        }
    }
    out.sort();
    out
}

/// Type a request and press Enter, then wait for the answer.
fn ask(w: &mut Win, text: &str) {
    w.model.open_ask_prompt();
    assert!(matches!(w.model.active_dialog, Some(ActiveDialog::AskPrompt(_))), "{:?}", w.model.error_message);
    assert!(crate::handle_text(&mut w.model, text));
    assert!(crate::askcall::key(&mut w.model, 28));
    assert!(w.model.ask_pending());
}

fn wait_answer(w: &mut Win) {
    let deadline = Instant::now() + sankasi_test_timing::scaled(Duration::from_secs(20));
    while w.model.ask_pending() && Instant::now() < deadline {
        w.model.poll_ask(Instant::now());
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!w.model.ask_pending(), "the service answered");
}

fn sheet_ops(m: &FileModel) -> Vec<Op> {
    let Some(ActiveDialog::Ask(s)) = &m.active_dialog else { panic!("the approval sheet is up, got {:?}", m.active_dialog) };
    s.proposal.ops.clone()
}

// ---- BL1924 ---------------------------------------------------------------------------------------------------------------

#[test]
fn a_plan_from_the_service_opens_the_sheet_with_exactly_that_plan_and_cancel_tells_the_service() {
    let (t, src, dest) = world();
    let planner = Arc::new(Planner::default());
    let mut b = bus();
    serve(&mut b, planner.clone(), vec![t.path().to_path_buf()]);
    *planner.reply.lock().unwrap() = plan("move", &[src.join("a.txt"), src.join("b.txt")], Some(&dest));
    let mut w = Win::new(&src);
    w.select("a.txt");
    let before = snapshot(t.path());
    // the real key: Ctrl+Alt+A (evdev 30)
    w.key(30, true, true, false);
    assert!(matches!(w.model.active_dialog, Some(ActiveDialog::AskPrompt(_))));
    assert!(crate::handle_text(&mut w.model, "Put these two files in dest"));
    assert!(crate::askcall::key(&mut w.model, 28));
    wait_answer(&mut w);
    assert_eq!(sheet_ops(&w.model), vec![Op::Move { from: src.join("a.txt"), to_dir: dest.clone() }, Op::Move { from: src.join("b.txt"), to_dir: dest.clone() }], "exactly the service's plan");
    let Some(ActiveDialog::Ask(s)) = &w.model.active_dialog else { unreachable!() };
    assert_eq!(s.proposal.summary, "Moving the two files for you.");
    assert_eq!(s.proposal.overwrite, Overwrite::KeepBoth);
    assert_eq!(s.origin.plan_id.as_deref(), Some("plan-1"));
    // the service was told the request, the selection and the location
    let seen = planner.seen.lock().unwrap().clone();
    assert_eq!(seen[0].request, "Put these two files in dest");
    assert_eq!(seen[0].selection, [src.join("a.txt")]);
    assert_eq!(seen[0].location, src);
    assert_eq!(snapshot(t.path()), before, "nothing is touched until Confirm");
    // Cancel: nothing changed, and Cancel(id) reaches the service
    assert!(w.click(&Act::AskCancel));
    assert_eq!(snapshot(t.path()), before);
    let deadline = Instant::now() + sankasi_test_timing::scaled(Duration::from_secs(20));
    while planner.cancelled.lock().unwrap().is_empty() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(*planner.cancelled.lock().unwrap(), ["plan-1"]);
}

#[test]
fn confirm_runs_the_plan_as_tracked_operations_once() {
    let (t, src, dest) = world();
    let planner = Arc::new(Planner::default());
    let mut b = bus();
    serve(&mut b, planner.clone(), vec![t.path().to_path_buf()]);
    *planner.reply.lock().unwrap() = plan("copy", &[src.join("a.txt")], Some(&dest));
    let mut w = Win::new(&src);
    ask(&mut w, "copy a");
    wait_answer(&mut w);
    assert!(w.click(&Act::AskConfirm));
    assert_eq!(std::fs::read(dest.join("a.txt")).unwrap(), b"A-original");
    assert!(src.join("a.txt").exists(), "a copy leaves the original");
    assert_eq!(w.model.op_notice.as_deref(), Some("Done: 1 changed"));
    assert_eq!(w.model.agent_ops_run.len(), 1);
}

// ---- BL1925 ---------------------------------------------------------------------------------------------------------------

fn copy_proposal(src: &Path, dest: &Path) -> Proposal {
    Proposal { summary: "copy".into(), ops: vec![Op::Copy { from: src.join("a.txt"), to_dir: dest.to_path_buf() }], overwrite: Overwrite::KeepBoth }
}

#[test]
fn an_agent_plan_runs_only_with_its_own_unspent_token() {
    let (_t, src, dest) = world();
    let mut m = FileModel::new();
    let p = copy_proposal(&src, &dest);
    // no token: refused, nothing copied
    assert_eq!(m.submit_agent_plan(&p, None), Err(GuardError::Missing));
    assert!(!dest.join("a.txt").exists());
    // the sheet's Confirm mints the token
    m.ask_propose(p.clone());
    let token = m.ask_approve().expect("a token");
    assert_eq!(m.submit_agent_plan(&p, Some(&token)).unwrap(), "Done: 1 changed");
    assert_eq!(std::fs::read(dest.join("a.txt")).unwrap(), b"A-original");
    // replay: refused, and nothing runs a second time
    std::fs::remove_file(dest.join("a.txt")).unwrap();
    assert_eq!(m.submit_agent_plan(&p, Some(&token)), Err(GuardError::Replayed));
    assert!(!dest.join("a.txt").exists());
    // alter one target path after approval: refused
    m.ask_propose(p.clone());
    let token = m.ask_approve().unwrap();
    let other = dest.join("elsewhere");
    std::fs::create_dir(&other).unwrap();
    let altered = copy_proposal(&src, &other);
    assert_eq!(m.submit_agent_plan(&altered, Some(&token)), Err(GuardError::Mismatch));
    assert!(!other.join("a.txt").exists() && !dest.join("a.txt").exists());
    // and the spent token cannot be used for the real plan afterwards
    assert_eq!(m.submit_agent_plan(&p, Some(&token)), Err(GuardError::Replayed));
}

// ---- BL1926 ---------------------------------------------------------------------------------------------------------------

#[test]
fn a_source_that_changed_after_approval_cancels_the_run_and_a_new_plan_can_be_approved() {
    let (_t, src, dest) = world();
    let mut m = FileModel::new();
    let p = copy_proposal(&src, &dest);
    m.ask_propose(p.clone());
    assert!(m.ask_approve().is_some());
    // modify the source on disk, then confirm through the real path
    std::fs::write(src.join("a.txt"), "A-changed-after-the-plan").unwrap();
    m.ask_confirm();
    assert!(!dest.join("a.txt").exists(), "nothing was copied");
    let notice = m.error_message.clone().expect("a notice");
    assert!(notice.contains("a.txt") && notice.contains("changed since the plan was made") && notice.contains("Nothing was changed"), "{notice}");
    // a re-proposed plan is made from what is there now, and can be approved
    m.error_message = None;
    m.ask_propose(p.clone());
    m.ask_confirm();
    assert_eq!(std::fs::read(dest.join("a.txt")).unwrap(), b"A-changed-after-the-plan");
}

#[test]
fn a_destination_that_appeared_after_the_plan_cancels_it_too() {
    let (_t, src, dest) = world();
    let mut m = FileModel::new();
    m.ask_propose(copy_proposal(&src, &dest));
    std::fs::write(dest.join("a.txt"), "someone else put this here").unwrap();
    m.ask_confirm();
    assert_eq!(std::fs::read(dest.join("a.txt")).unwrap(), b"someone else put this here", "not overwritten, not renamed around");
    assert!(m.error_message.as_deref().unwrap().contains("appeared at the destination"), "{:?}", m.error_message);
    assert!(!dest.join("a (2).txt").exists());
}

// ---- BL1930 ---------------------------------------------------------------------------------------------------------------

#[test]
fn an_approved_and_a_denied_plan_write_two_audit_entries_linked_to_the_operations_and_without_the_request_text() {
    let (_t, src, dest) = world();
    let mut m = FileModel::new();
    let secret_request = "please file my tax return notes";
    let origin = |id: &str| ask::Origin { plan_id: Some(id.into()), request_hash: ask::hash_text(secret_request) };
    // approved
    m.ask_propose_origin(copy_proposal(&src, &dest), origin("plan-1"));
    let approved_audit_id = match &m.active_dialog { Some(ActiveDialog::Ask(s)) => s.audit_id, _ => panic!() };
    m.ask_confirm();
    // denied
    let denied = Proposal { summary: "delete".into(), ops: vec![Op::Delete { path: src.join("b.txt") }], overwrite: Overwrite::Skip };
    m.ask_propose_origin(denied.clone(), origin("plan-2"));
    let denied_audit_id = match &m.active_dialog { Some(ActiveDialog::Ask(s)) => s.audit_id, _ => panic!() };
    m.close_dialog();
    assert!(src.join("b.txt").exists());
    let entries = ask::audit_entries();
    assert_eq!(entries.len(), 2, "{entries:?}");
    assert_eq!((entries[0]["decision"].as_str(), entries[1]["decision"].as_str()), (Some("approved"), Some("denied")));
    for e in &entries {
        assert_eq!(e["origin"], "assistant");
        assert_eq!(e["request_hash"], ask::hash_text(secret_request));
    }
    assert_eq!(entries[0]["audit_id"].as_u64(), Some(approved_audit_id));
    assert_eq!(entries[0]["plan_hash"].as_str(), Some(copy_proposal(&src, &dest).hash().as_str()));
    assert_eq!(entries[1]["plan_hash"].as_str(), Some(denied.hash().as_str()));
    assert_eq!(entries[1]["audit_id"].as_u64(), Some(denied_audit_id));
    assert_ne!(approved_audit_id, denied_audit_id);
    assert_eq!(m.agent_ops_run, [approved_audit_id], "the file operation carried the entry's audit id");
    let raw = std::fs::read_to_string(ask::audit_path()).unwrap();
    assert!(!raw.contains("tax return") && !raw.contains("notes"), "no request text in clear: {raw}");
}

#[test]
fn refused_and_drifted_runs_are_audited_too() {
    let (_t, src, dest) = world();
    let mut m = FileModel::new();
    let p = copy_proposal(&src, &dest);
    assert!(m.submit_agent_plan(&p, None).is_err());
    m.ask_propose(p.clone());
    let t = m.ask_approve().unwrap();
    std::fs::write(src.join("a.txt"), "changed").unwrap();
    assert!(matches!(m.submit_agent_plan(&p, Some(&t)), Err(GuardError::Drift(_))));
    let d: Vec<String> = ask::audit_entries().iter().map(|e| e["decision"].as_str().unwrap().to_string()).collect();
    assert_eq!(d, ["refused", "cancelled_drift"]);
}

// ---- BL1931 ---------------------------------------------------------------------------------------------------------------

fn failure(m: &FileModel) -> (String, String) {
    let Some(ActiveDialog::AskFailed(f)) = &m.active_dialog else { panic!("a named failure was expected, got {:?}", m.active_dialog.as_ref().map(|_| "another dialog")) };
    (f.title.clone(), f.message.clone())
}

#[test]
fn a_missing_service_is_a_named_failure_with_retry_and_retry_works_once_it_appears() {
    let (t, src, dest) = world();
    let mut b = bus(); // nobody owns org.sankasi.Assistant1
    let mut w = Win::new(&src);
    ask(&mut w, "copy a");
    wait_answer(&mut w);
    let (title, msg) = failure(&w.model);
    assert_eq!(title, "Ask Sankasi is not available");
    assert!(msg.contains("not running"), "{msg}");
    w.draw();
    assert!(w.registered(&Act::AskRetry), "Retry is offered");
    // the rest of Files carries on
    w.model.close_dialog();
    w.model.navigate_to(dest.to_str().unwrap());
    assert_eq!(w.model.current_path_str(), dest.to_str().unwrap());
    w.model.navigate_to(src.to_str().unwrap());
    // the service appears; Retry
    let planner = Arc::new(Planner::default());
    *planner.reply.lock().unwrap() = plan("copy", &[src.join("a.txt")], Some(&dest));
    ask(&mut w, "copy a");
    wait_answer(&mut w);
    assert!(matches!(w.model.active_dialog, Some(ActiveDialog::AskFailed(_))));
    serve(&mut b, planner, vec![t.path().to_path_buf()]);
    assert!(w.click(&Act::AskRetry));
    wait_answer(&mut w);
    assert_eq!(sheet_ops(&w.model), vec![Op::Copy { from: src.join("a.txt"), to_dir: dest.clone() }]);
}

#[test]
fn a_service_that_never_replies_times_out_at_ten_seconds_on_the_injected_clock_while_files_carries_on() {
    let (t, src, dest) = world();
    let planner = Arc::new(Planner::default());
    planner.hang.store(true, Ordering::SeqCst);
    let mut b = bus();
    serve(&mut b, planner.clone(), vec![t.path().to_path_buf()]);
    let _release = Release(planner);
    let mut w = Win::new(&src);
    w.model.enable_background_transfers();
    w.select("a.txt");
    w.key(46, false, true, false); // Ctrl+C
    let start = Instant::now();
    // the prompt is where the request is typed; copying is in the window behind it
    w.model.open_ask_prompt();
    crate::handle_text(&mut w.model, "sort");
    w.model.ask_send(start);
    assert!(w.model.ask_pending());
    assert!(!w.model.poll_ask(start + sankasi_test_timing::scaled(Duration::from_secs(9))), "nine seconds: still waiting");
    assert!(w.model.ask_pending());
    // browsing and a copy go on while it waits
    w.model.active_dialog = None;
    w.model.navigate_to(dest.to_str().unwrap());
    w.key(47, false, true, false); // Ctrl+V into dest
    let deadline = Instant::now() + sankasi_test_timing::scaled(Duration::from_secs(20));
    while !dest.join("a.txt").exists() && Instant::now() < deadline {
        w.model.poll_transfer();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(dest.join("a.txt").exists(), "a copy in progress continued");
    assert!(w.model.ask_pending());
    // ten seconds: the named failure
    assert!(w.model.poll_ask(start + Duration::from_secs(10)));
    assert!(!w.model.ask_pending());
    let (title, msg) = failure(&w.model);
    assert_eq!(title, "Ask Sankasi did not answer");
    assert!(msg.contains("10 seconds"), "{msg}");
}

#[test]
fn a_service_that_fails_mid_call_is_a_named_failure() {
    use zbus::interface;
    struct Crashing;
    #[interface(name = "org.sankasi.Assistant1")]
    impl Crashing {
        fn propose(&self, _request: String, _context: String) -> zbus::fdo::Result<String> {
            Err(zbus::fdo::Error::Failed("the process died".into()))
        }
        fn cancel(&self, _id: String) -> bool {
            false
        }
    }
    let (_t, src, _dest) = world();
    let mut b = bus();
    b.conn = Some(zbus::blocking::connection::Builder::address(b.address.as_str()).unwrap().serve_at(sankasi_assistant::OBJECT_PATH, Crashing).unwrap().name(sankasi_assistant::BUS_NAME).unwrap().build().unwrap());
    let mut w = Win::new(&src);
    ask(&mut w, "x");
    wait_answer(&mut w);
    assert_eq!(failure(&w.model).0, "Ask Sankasi stopped");
    // Close leaves Files as it was
    assert!(w.click(&Act::AskPromptCancel));
    assert!(w.model.active_dialog.is_none());
}

#[test]
fn cancelling_the_prompt_while_waiting_stops_the_pending_call() {
    let (t, src, _dest) = world();
    let planner = Arc::new(Planner::default());
    planner.hang.store(true, Ordering::SeqCst);
    let mut b = bus();
    serve(&mut b, planner.clone(), vec![t.path().to_path_buf()]);
    let _release = Release(planner);
    let mut w = Win::new(&src);
    ask(&mut w, "sort");
    assert!(crate::askcall::key(&mut w.model, 1)); // Escape
    assert!(!w.model.ask_pending() && w.model.active_dialog.is_none());
}

#[test]
fn a_plan_the_service_refuses_never_reaches_the_sheet() {
    let (t, src, _dest) = world();
    let planner = Arc::new(Planner::default());
    let mut b = bus();
    serve(&mut b, planner.clone(), vec![t.path().to_path_buf()]);
    *planner.reply.lock().unwrap() = plan("delete", &[PathBuf::from("/etc/passwd")], None);
    let mut w = Win::new(&src);
    ask(&mut w, "tidy up");
    wait_answer(&mut w);
    let (title, msg) = failure(&w.model);
    assert_eq!(title, "Ask Sankasi's plan was refused");
    assert!(msg.contains("protected system path"), "{msg}");
    assert!(!matches!(w.model.active_dialog, Some(ActiveDialog::Ask(_))), "no sheet was requested");
}

// ---- BL1932 (Files side) -----------------------------------------------------------------------------------------------

#[test]
fn the_prompt_says_which_files_and_how_many_bytes_before_the_first_send_and_it_matches_what_the_backend_got() {
    let (t, src, _dest) = world();
    let planner = Arc::new(Planner::default());
    let mut b = bus();
    serve(&mut b, planner.clone(), vec![t.path().to_path_buf()]);
    *planner.reply.lock().unwrap() = plan("copy", &[src.join("a.txt")], Some(&src));
    let mut w = Win::new(&src);
    w.model.select_indices(&[0, 1], false);
    w.model.open_ask_prompt();
    let Some(ActiveDialog::AskPrompt(p)) = &w.model.active_dialog else { panic!() };
    assert_eq!(p.disclosure, "2 files and 20 bytes of text will be sent: a.txt (10 bytes), b.txt (10 bytes).");
    assert!(planner.seen.lock().unwrap().is_empty(), "nothing was sent while the disclosure is on screen");
    crate::handle_text(&mut w.model, "go");
    crate::askcall::key(&mut w.model, 28);
    wait_answer(&mut w);
    let seen = planner.seen.lock().unwrap();
    let recorded: usize = seen[0].snippets.iter().map(|s| s.text.len()).sum();
    assert_eq!(recorded, 20);
    assert_eq!(seen[0].snippets.len(), 2);
}

#[test]
fn with_ask_sankasi_off_in_settings_the_command_only_says_so() {
    let (_t, src, _dest) = world();
    let _b = bus();
    TEST_ENABLED.with(|e| e.set(Some(false)));
    let mut w = Win::new(&src);
    w.key(30, true, true, false);
    assert!(w.model.active_dialog.is_none());
    assert!(w.model.error_message.as_deref().unwrap().contains("turned off"), "{:?}", w.model.error_message);
}
