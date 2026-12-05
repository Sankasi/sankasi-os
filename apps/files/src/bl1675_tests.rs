//! BL1675: extension capability manifests: only declared capabilities are granted (a denied write is logged), an execution
//! quota terminates an extension that overruns, and revoking one removes its context-menu action in the live window.
use crate::batch2_harness::*;
use crate::extensions::*;
use crate::view::ContextAction;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

struct Fixture;
impl Extension for Fixture {
    fn run(&self, action: &str, paths: &[PathBuf], api: &HostApi) -> Result<String, ApiError> {
        match action {
            "Count bytes" => Ok(format!("{} bytes", api.read(&paths[0])?.len())),
            "Write a note" => {
                api.write(&paths[0].with_file_name("note.txt"), b"hello")?;
                Ok("written".into())
            }
            "Spin forever" => {
                while api.alive() {
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(ApiError::Quota)
            }
            _ => Ok(String::new()),
        }
    }
}

const MANIFEST: &str = r#"{
  "id": "example.reader", "name": "Example Reader",
  "capabilities": ["read", "actions"],
  "slots": ["context_action", "preview"],
  "actions": ["Count bytes", "Write a note", "Spin forever"],
  "quota_ms": 150
}"#;

fn host_with_fixture() -> (Host, tempfile::TempDir) {
    let t = tempfile::tempdir().unwrap();
    let mut h = Host::new().with_log_file(t.path().join("state/files-extensions.log"));
    h.register(Manifest::parse(MANIFEST).unwrap(), Arc::new(Fixture)).unwrap();
    (h, t)
}

#[test]
fn a_manifest_is_parsed_and_checked() {
    let m = Manifest::parse(MANIFEST).unwrap();
    assert_eq!(m.capabilities, [Capability::Read, Capability::Actions]);
    assert_eq!(m.slots, [Slot::ContextAction, Slot::Preview]);
    assert!(Manifest::parse("{").unwrap_err().contains("not a valid extension manifest"));
    let no_actions = r#"{"id":"x","name":"X","capabilities":["read"],"slots":["context_action"],"actions":["Go"]}"#;
    assert!(Manifest::parse(no_actions).unwrap_err().contains("actions capability"));
    assert!(Manifest::parse(r#"{"id":"x","name":"X","quota_ms":0}"#).is_err());
}

#[test]
fn an_extension_that_asked_for_read_only_is_denied_and_logged_when_it_writes() {
    let (mut h, t) = host_with_fixture();
    let f = t.path().join("data.txt");
    fs::write(&f, "twelve bytes").unwrap();
    assert_eq!(h.run_action("example.reader", "Count bytes", &[f.clone()]).unwrap(), "12 bytes");
    let err = h.run_action("example.reader", "Write a note", &[f.clone()]).unwrap_err();
    assert!(err.contains("Example Reader") && err.contains("not allowed to change files"), "{err}");
    assert!(!t.path().join("note.txt").exists(), "nothing was written");
    let log = h.log_lines();
    assert!(log.iter().any(|l| l.starts_with("denied: example.reader tried to write") && l.contains("Write")), "{log:?}");
    let on_disk = fs::read_to_string(t.path().join("state/files-extensions.log")).unwrap();
    assert!(on_disk.contains("denied: example.reader"), "{on_disk}");
    assert_eq!(h.state("example.reader"), Some(State::Enabled), "a denial does not end the extension");
}

#[test]
fn a_quota_overrun_is_terminated_and_the_extension_leaves_its_slots() {
    let (mut h, t) = host_with_fixture();
    let f = t.path().join("x.txt");
    fs::write(&f, "x").unwrap();
    assert_eq!(h.in_slot(Slot::ContextAction).len(), 1);
    let started = std::time::Instant::now();
    let err = h.run_action("example.reader", "Spin forever", &[f]).unwrap_err();
    assert!(started.elapsed() < Duration::from_secs(2), "stopped at its quota, not later");
    assert!(err.contains("time limit"), "{err}");
    assert_eq!(h.state("example.reader"), Some(State::Terminated));
    assert!(h.in_slot(Slot::ContextAction).is_empty() && h.context_actions().is_empty());
    assert!(h.log_lines().iter().any(|l| l.starts_with("terminated: example.reader") && l.contains("150 ms")));
    assert!(h.run_action("example.reader", "Count bytes", &[]).is_err(), "a terminated extension does not run again");
}

#[test]
fn revoking_removes_the_context_menu_action_in_the_live_window() {
    let t = tempfile::tempdir().unwrap();
    let docs = t.path().join("docs");
    fs::create_dir(&docs).unwrap();
    fs::write(docs.join("a.txt"), "hello").unwrap();
    let mut w = Win::new(&docs);
    w.model.extensions.register(Manifest::parse(MANIFEST).unwrap(), Arc::new(Fixture)).unwrap();
    w.select("a.txt");
    assert!(w.model.open_context_menu(300, 300));
    let labels = |w: &Win| w.model.context_menu.as_ref().map(|m| m.items.iter().map(|i| i.label.clone()).collect::<Vec<_>>()).unwrap_or_default();
    assert!(labels(&w).contains(&"Count bytes".to_string()), "{:?}", labels(&w));
    // run it from the menu
    let i = w.model.context_menu.as_ref().unwrap().items.iter().position(|i| matches!(i.action, ContextAction::Extension(_)) && i.label == "Count bytes").unwrap();
    w.model.context_menu.as_mut().unwrap().selected = i;
    w.model.context_menu_activate();
    assert_eq!(w.model.op_notice.as_deref(), Some("5 bytes"));
    // the write attempt is refused in the window, by name, and nothing is created
    w.select("a.txt");
    assert!(w.model.open_context_menu(300, 300));
    let i = w.model.context_menu.as_ref().unwrap().items.iter().position(|i| i.label == "Write a note").unwrap();
    w.model.context_menu.as_mut().unwrap().selected = i;
    w.model.context_menu_activate();
    assert!(w.model.error_message.as_deref().unwrap().contains("not allowed to change files"), "{:?}", w.model.error_message);
    assert!(!docs.join("note.txt").exists());
    // revoke while the menu is open: it closes at once and the action is gone when it opens again
    w.select("a.txt");
    assert!(w.model.open_context_menu(300, 300));
    assert!(w.model.revoke_extension("example.reader"));
    assert!(w.model.context_menu.is_none(), "the open menu closed");
    assert!(w.model.open_context_menu(300, 300));
    assert!(!labels(&w).iter().any(|l| l == "Count bytes" || l == "Write a note"), "{:?}", labels(&w));
    assert!(w.model.extensions.in_slot(Slot::Preview).is_empty(), "and every other slot");
    assert_eq!(w.model.extensions.state("example.reader"), Some(State::Revoked));
}
