//! BL1910: availability states of provider files: Online only, Available offline, Syncing as text plus a symbol; the two
//! actions change the state; a place without the capability is refused with a named reason.
use crate::availability::*;
use crate::batch2_harness::*;
use crate::capabilities::{set_override, CapabilitySet, ProviderKind};
use crate::view::ContextAction;
use std::cell::RefCell;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

struct Fake {
    root: PathBuf,
    states: RefCell<HashMap<PathBuf, Availability>>,
}

impl AvailabilityProvider for Fake {
    fn name(&self) -> String {
        "Fake Cloud".into()
    }
    fn covers(&self, p: &Path) -> bool {
        p.starts_with(&self.root)
    }
    fn state(&self, p: &Path) -> Availability {
        self.states.borrow().get(p).copied().unwrap_or(Availability::OnlineOnly)
    }
    fn make_offline(&self, p: &Path) -> Result<(), String> {
        self.states.borrow_mut().insert(p.to_path_buf(), Availability::AvailableOffline);
        Ok(())
    }
    fn free_up(&self, p: &Path) -> Result<(), String> {
        self.states.borrow_mut().insert(p.to_path_buf(), Availability::OnlineOnly);
        Ok(())
    }
}

/// Two provider folders: `cloud` can keep files offline, `plain` cannot.
fn setup() -> (tempfile::TempDir, PathBuf, PathBuf, Rc<Fake>, Rc<Fake>) {
    let t = tempfile::tempdir().unwrap();
    let (cloud, plain) = (t.path().join("cloud"), t.path().join("plain"));
    for d in [&cloud, &plain] {
        fs::create_dir(d).unwrap();
        fs::write(d.join("a.txt"), "a").unwrap();
        fs::write(d.join("b.txt"), "b").unwrap();
    }
    let (c, p) = (cloud.clone(), plain.clone());
    set_override(Some(Box::new(move |x: &Path| {
        if x.starts_with(&c) {
            Some(CapabilitySet { offline: true, ..ProviderKind::Local.capabilities() })
        } else if x.starts_with(&p) {
            Some(CapabilitySet { offline: false, ..ProviderKind::Sftp.capabilities() })
        } else {
            None
        }
    })));
    clear();
    let fc = Rc::new(Fake { root: cloud.clone(), states: Default::default() });
    let fp = Rc::new(Fake { root: plain.clone(), states: Default::default() });
    register(fc.clone());
    register(fp.clone());
    (t, cloud, plain, fc, fp)
}

#[test]
fn each_state_is_a_symbol_and_words() {
    for (s, text) in [(Availability::OnlineOnly, "Online only"), (Availability::AvailableOffline, "Available offline"), (Availability::Syncing, "Syncing")] {
        let l = s.label();
        assert!(l.ends_with(text), "{l}");
        assert!(!l.chars().next().unwrap().is_ascii(), "a symbol comes first, so the state is never colour alone: {l}");
    }
}

#[test]
fn make_available_offline_and_free_up_space_change_the_state_through_the_context_menu() {
    let (_t, cloud, _plain, fake, _) = setup();
    let mut w = Win::new(&cloud);
    let a = cloud.join("a.txt");
    assert_eq!(row_label(&a), Some("\u{2601} Online only"));
    w.select("a.txt");
    assert!(w.model.open_context_menu(300, 300));
    let menu = w.model.context_menu.as_ref().unwrap();
    let make = menu.items.iter().position(|i| i.action == ContextAction::MakeAvailableOffline).expect("the provider adds the action");
    assert!(menu.items.iter().any(|i| i.action == ContextAction::FreeUpSpace));
    assert!(w.model.context_disabled[make].is_none(), "the cloud can keep files offline");
    w.model.context_menu.as_mut().unwrap().selected = make;
    w.model.context_menu_activate();
    assert_eq!(fake.state(&a), Availability::AvailableOffline);
    assert_eq!(row_label(&a), Some("\u{2713} Available offline"));
    assert!(w.model.op_notice.as_deref().unwrap().contains("available offline"), "{:?}", w.model.op_notice);
    // and back
    w.model.select_index(w.model.entries().iter().position(|e| e.name == "a.txt").unwrap());
    w.model.offline_selected(false);
    assert_eq!(fake.state(&a), Availability::OnlineOnly);
    assert!(w.model.op_notice.as_deref().unwrap().contains("online only"));
    set_override(None);
    clear();
}

#[test]
fn a_provider_without_the_offline_capability_is_refused_with_a_named_reason() {
    let (_t, _cloud, plain, fake, _fp) = setup();
    let mut w = Win::new(&plain);
    w.select("b.txt");
    assert!(w.model.open_context_menu(300, 300));
    let make = w.model.context_menu.as_ref().unwrap().items.iter().position(|i| i.action == ContextAction::MakeAvailableOffline).unwrap();
    let why = w.model.context_disabled[make].clone().expect("greyed out with its reason");
    assert!(why.contains("not supported") && why.contains("offline"), "{why}");
    // a direct attempt is refused too, by name, and nothing changes
    w.model.select_index(w.model.entries().iter().position(|e| e.name == "b.txt").unwrap());
    w.model.offline_selected(true);
    let msg = w.model.error_message.clone().unwrap();
    assert!(msg.contains("Fake Cloud") && msg.contains("not supported"), "{msg}");
    assert_eq!(row_label(&plain.join("b.txt")), Some("\u{2601} Online only"));
    assert!(make_available_offline(&plain.join("b.txt")).is_err());
    let _ = fake;
    set_override(None);
    clear();
}

#[test]
fn the_list_paints_the_state_next_to_the_name_and_a_plain_folder_paints_nothing_extra() {
    let (_t, cloud, _plain, fake, _) = setup();
    let mut w = Win::new(&cloud);
    w.draw();
    let with: Vec<u32> = w.pixels().to_vec();
    fake.make_offline(&cloud.join("a.txt")).unwrap();
    w.draw();
    let after: Vec<u32> = w.pixels().to_vec();
    assert_ne!(with, after, "the label changed with the state");
    clear();
    w.draw();
    assert_ne!(after, w.pixels().to_vec(), "no provider, no label");
    let plain_dir = tempfile::tempdir().unwrap();
    fs::write(plain_dir.path().join("a.txt"), "a").unwrap();
    let mut w2 = Win::new(plain_dir.path());
    w2.select("a.txt");
    assert!(w2.model.open_context_menu(100, 100));
    assert!(!w2.model.context_menu.as_ref().unwrap().items.iter().any(|i| i.action == ContextAction::MakeAvailableOffline), "no offline actions for an ordinary folder");
    set_override(None);
}
