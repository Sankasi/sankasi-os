//! BL2044: Ask Sankasi end to end on a temp tree. The Files window, the real `sankasi-assistant` service on a private session bus with
//! the rule planner behind it, the approval sheet and the tracked executor: a move request is approved and lands, the audit record
//! says it came from Ask Sankasi, and Ctrl+Z takes it back; denying the sheet leaves the tree exactly as it was.
use crate::ask;
use crate::askcall::{TEST_BUS, TEST_ENABLED};
use crate::batch2_harness::*;
use crate::controls::Act;
use crate::dialogs::ActiveDialog;
use sankasi_assistant::planner::RulePlanner;
use sankasi_assistant::{Scope, Service, Settings};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

struct On;
impl Settings for On {
    fn enabled(&self) -> bool { true }
    fn set_enabled(&self, _: bool) -> Result<(), String> { Ok(()) }
}

struct Bus {
    daemon: Child,
    _conn: zbus::blocking::Connection,
}
impl Drop for Bus {
    fn drop(&mut self) {
        TEST_BUS.with(|b| *b.borrow_mut() = None);
        TEST_ENABLED.with(|e| e.set(None));
        let _ = self.daemon.kill();
        let _ = self.daemon.wait();
    }
}

fn start_service(roots: Vec<PathBuf>, home: PathBuf) -> Bus {
    let mut daemon = Command::new("dbus-daemon").args(["--session", "--nofork", "--print-address=1"]).stdout(Stdio::piped()).spawn().expect("dbus-daemon");
    let mut address = String::new();
    BufReader::new(daemon.stdout.take().unwrap()).read_line(&mut address).unwrap();
    let address = address.trim().to_string();
    TEST_BUS.with(|b| *b.borrow_mut() = Some(address.clone()));
    TEST_ENABLED.with(|e| e.set(Some(true)));
    // the real service object with the rule planner behind it: no fake of the plan
    let service = Service::new(Arc::new(RulePlanner::new(home)), Arc::new(On), Scope::new(roots));
    let conn = zbus::blocking::connection::Builder::address(address.as_str()).unwrap().serve_at(sankasi_assistant::OBJECT_PATH, service).unwrap().name(sankasi_assistant::BUS_NAME).unwrap().build().unwrap();
    Bus { daemon, _conn: conn }
}

fn snapshot(root: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut out = Vec::new();
    let mut st = vec![root.to_path_buf()];
    while let Some(d) = st.pop() {
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            if e.path().is_dir() { st.push(e.path()); } else { out.push((e.path(), std::fs::read(e.path()).unwrap())); }
        }
    }
    out.sort();
    out
}

fn request(w: &mut Win, text: &str) {
    // the real key: Ctrl+Alt+A opens the prompt; the text goes in, Enter sends it
    w.key(30, true, true, false);
    assert!(matches!(w.model.active_dialog, Some(ActiveDialog::AskPrompt(_))), "{:?}", w.model.error_message);
    assert!(crate::handle_text(&mut w.model, text));
    assert!(crate::askcall::key(&mut w.model, 28));
    let deadline = Instant::now() + sankasi_test_timing::scaled(Duration::from_secs(20));
    while w.model.ask_pending() && Instant::now() < deadline {
        w.model.poll_ask(Instant::now());
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!w.model.ask_pending(), "the service answered");
}

#[test]
fn bl2044_a_move_request_goes_through_files_the_service_the_rule_planner_the_sheet_and_the_executor_and_ctrl_z_takes_it_back() {
    let t = tempfile::tempdir().unwrap();
    let home = t.path().join("home");
    let work = home.join("work");
    std::fs::create_dir_all(&work).unwrap();
    std::fs::write(work.join("report.txt"), "quarterly report").unwrap();
    std::fs::write(work.join("notes.txt"), "meeting notes").unwrap();
    crate::tenv::set_var("HOME", &home);
    crate::model::set_test_trash_base(t.path().join("Trash"));
    let _bus = start_service(vec![home.clone()], home.clone());
    let mut w = Win::new(&work);
    w.select("report.txt");
    let before = snapshot(&work);

    // denying the sheet leaves the tree unchanged
    request(&mut w, "move this to Archive");
    let Some(ActiveDialog::Ask(sheet)) = &w.model.active_dialog else { panic!("the sheet is up: {:?}", w.model.active_dialog) };
    assert_eq!(sheet.proposal.ops, vec![ask::Op::Move { from: work.join("report.txt"), to_dir: work.join("Archive") }], "the rule planner's plan, exactly");
    assert_eq!(snapshot(&work), before, "nothing moves before Confirm");
    assert!(w.click(&Act::AskCancel));
    assert_eq!(snapshot(&work), before, "denying leaves the tree unchanged");
    assert!(!work.join("Archive").exists());
    let denied = ask::audit_entries();
    assert!(denied.iter().any(|e| e["decision"] == "denied" && e["origin"] == "assistant"), "the denial is audited: {denied:?}");

    // approving moves it
    w.select("report.txt");
    request(&mut w, "move this to Archive");
    assert!(w.click(&Act::AskConfirm));
    assert!(!work.join("report.txt").exists(), "gone from where it was");
    assert_eq!(std::fs::read(work.join("Archive/report.txt")).unwrap(), b"quarterly report", "and in its new place, intact");
    assert_eq!(std::fs::read(work.join("notes.txt")).unwrap(), b"meeting notes", "nothing else was touched");
    // the audit record: origin assistant, an approval, the request hash and never the request text
    let entries = ask::audit_entries();
    let approved = entries.iter().find(|e| e["decision"] == "approved").expect("an approval entry");
    assert_eq!(approved["origin"], "assistant");
    assert_eq!(approved["request_hash"], ask::hash_text("move this to Archive").as_str());
    assert!(approved["plan_id"].as_str().is_some_and(|p| p.starts_with("plan-")));
    assert!(!serde_json::to_string(&entries).unwrap().contains("move this to Archive"), "the request text is not in the log");
    assert!(approved["detail"].as_str().is_some_and(|d| d.contains("executed")), "{approved:?}");

    // Ctrl+Z puts it back
    assert!(w.model.undo_label().is_some_and(|l| l.contains("report.txt")), "{:?}", w.model.undo_label());
    w.key(44, false, true, false);
    assert_eq!(std::fs::read(work.join("report.txt")).unwrap(), b"quarterly report", "Ctrl+Z restored it");
    assert!(!work.join("Archive/report.txt").exists());
    assert!(w.model.undo_label().is_none() || !w.model.undo_label().unwrap().contains("report.txt"), "the step is spent");
}
