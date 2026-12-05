//! BL2005 (Files follows the service files live), and the Files side of BL2042 (the managed.json schema version): the real
//! share and policy services write the files, Files notices through inotify.
use crate::dialogs::ActiveDialog;
use crate::model::FileModel;
use crate::policy;
use crate::shared_links::JsonShares;
use sankasi_files_helper::{Authority, Decision};
use sankasi_files_services::{Clock, PolicyService, ShareService};
use std::fs;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

struct Allow;
impl Authority for Allow {
    fn check(&self, _: &str, _: &str) -> Decision {
        Decision::Allowed
    }
}
struct Fake(AtomicU64);
impl Clock for Fake {
    fn now(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
}

struct Setup {
    _t: tempfile::TempDir,
    shares: ShareService,
    policy: PolicyService,
    clock: Arc<Fake>,
    model: FileModel,
    root: std::path::PathBuf,
}

fn setup() -> Setup {
    let t = tempfile::tempdir().unwrap();
    crate::tenv::set_var("HOME", t.path());
    crate::tenv::set_var("XDG_CONFIG_HOME", t.path().join("cfg"));
    crate::tenv::set_var("XDG_DATA_HOME", t.path().join("data"));
    crate::shared_links::set_provider(None);
    policy::set_provider(None);
    let dir = JsonShares::default_path().parent().unwrap().to_path_buf();
    let clock = Arc::new(Fake(AtomicU64::new(crate::shared_links::now())));
    let mut model = FileModel::new();
    model.start_following();
    assert!(model.follow_fd().is_some(), "the loop waits on the inotify descriptor: nothing polls");
    Setup { shares: ShareService::new(dir.join("shares.json"), clock.clone()), policy: PolicyService::new(dir.join("managed.json"), Arc::new(Allow)), clock, model, root: t.path().to_path_buf(), _t: t }
}

/// Wait up to a second for the files' change to reach the model.
fn follow(m: &mut FileModel) -> bool {
    let end = Instant::now() + Duration::from_secs(1);
    while Instant::now() < end {
        if m.poll_follow() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    false
}

fn lines(m: &FileModel) -> Vec<String> {
    match &m.active_dialog {
        Some(ActiveDialog::Panel(p)) => p.lines.iter().map(|l| l.text.clone()).collect(),
        _ => panic!("the Shared links panel is open"),
    }
}

#[test]
fn the_shared_links_panel_follows_shares_json_as_the_service_changes_it() {
    let mut s = setup();
    s.model.open_shared_links();
    assert_eq!(lines(&s.model), ["Nothing is shared by link."]);
    let id = s.shares.create(1000, "/home/me/report.pdf", "view", 3600).unwrap();
    assert!(follow(&mut s.model), "the change reached Files within a second");
    let l = lines(&s.model);
    assert_eq!(l.len(), 1);
    assert!(l[0].starts_with("report.pdf") && l[0].ends_with("Active"), "{l:?}");
    s.shares.revoke(1000, &id).unwrap();
    assert!(follow(&mut s.model));
    assert!(lines(&s.model)[0].ends_with("Revoked"));
    // an expiry the service's sweep marks shows as expired (the panel's own clock agrees)
    let id2 = s.shares.create(1000, "/home/me/old.txt", "edit", 10).unwrap();
    assert!(follow(&mut s.model));
    s.clock.0.fetch_add(3600, Ordering::SeqCst);
    assert_eq!(s.shares.sweep().unwrap(), 1, "the service's timer marks the link whose hour has passed");
    assert!(follow(&mut s.model));
    let l = lines(&s.model);
    assert_eq!(l.len(), 2, "never silently deleted: both links are still listed");
    assert!(l.iter().any(|x| x.starts_with("old.txt") && x.ends_with("Expired")), "{l:?}");
    let _ = id2;
    // a plain external write (not a rename) is noticed too
    let f = JsonShares::default_path();
    fs::write(&f, r#"{"links":[{"id":"x1","name":"written-by-hand.txt","scope":"view","expires":null,"receiver":"anyone with the link","revoked":false}]}"#).unwrap();
    assert!(follow(&mut s.model));
    assert!(lines(&s.model)[0].starts_with("written-by-hand.txt"));
    // a panel that is not open is left alone
    s.model.active_dialog = None;
    s.shares.create(1000, "/home/me/z.txt", "view", 0).unwrap();
    assert!(follow(&mut s.model));
    assert!(s.model.active_dialog.is_none());
}

#[test]
fn managed_badges_and_a_wipe_request_follow_managed_json() {
    let mut s = setup();
    let cache = s.root.join("cache");
    fs::create_dir_all(&cache).unwrap();
    let (managed, personal) = (cache.join("contract.pdf"), cache.join("holiday.jpg"));
    fs::write(&managed, "corporate").unwrap();
    fs::write(&personal, "mine").unwrap();
    assert_eq!(policy::badge_for(&managed), None);
    s.policy.set_policy(":1.1", "Corporate offline", &[managed.display().to_string()]).unwrap();
    assert!(follow(&mut s.model));
    assert_eq!(policy::badge_for(&managed).as_deref(), Some("Managed \u{b7} Corporate offline"));
    assert_eq!(policy::badge_for(&personal), None);
    // a wipe request written by the service is carried out when Files sees it
    s.policy.request_wipe(":1.1").unwrap();
    assert!(follow(&mut s.model));
    assert!(!managed.exists() && personal.exists(), "only the managed file went");
    assert!(s.model.op_notice.as_deref().unwrap().contains("removed 1 managed files"), "{:?}", s.model.op_notice);
    assert_eq!(serde_json::from_str::<serde_json::Value>(&fs::read_to_string(policy::JsonPolicy::default_path()).unwrap()).unwrap()["wipe_requested"], false);
}

#[test]
fn a_lost_event_queue_is_answered_with_one_rescan_and_the_right_final_state() {
    let mut s = setup();
    s.model.open_shared_links();
    s.shares.create(1000, "/home/me/a.txt", "view", 0).unwrap();
    s.shares.create(1000, "/home/me/b.txt", "view", 0).unwrap();
    let cache = s.root.join("c.pdf");
    fs::write(&cache, "x").unwrap();
    s.policy.set_policy(":1.1", "P", &[cache.display().to_string()]).unwrap();
    // the kernel says it dropped events
    s.model.follower.as_mut().unwrap().force_overflow();
    assert!(follow(&mut s.model));
    assert_eq!(s.model.follower.as_ref().unwrap().rescans, 1, "one rescan, not one per event");
    assert_eq!(lines(&s.model).len(), 2, "the panel shows both links");
    assert_eq!(policy::badge_for(&cache).as_deref(), Some("Managed \u{b7} P"));
    // and nothing happens when nothing changed
    assert!(!s.model.poll_follow());
    assert_eq!(s.model.follower.as_ref().unwrap().rescans, 1);
}

#[test]
fn managed_json_versions_one_loads_and_a_newer_one_is_refused_with_a_named_error_and_left_alone() {
    let mut s = setup();
    let cache = s.root.join("x.pdf");
    fs::write(&cache, "x").unwrap();
    // version 1, written by the service
    s.policy.set_policy(":1.1", "P1", &[cache.display().to_string()]).unwrap();
    assert!(follow(&mut s.model));
    assert_eq!(policy::status(), Ok(()));
    assert_eq!(policy::badge_for(&cache).as_deref(), Some("Managed \u{b7} P1"));
    // a newer version: refused by name, its policies ignored, the file as it was
    let f = policy::JsonPolicy::default_path();
    fs::write(&f, r#"{"version":99,"policies":[{"name":"Future","files":["/x"]}],"wipe_requested":true}"#).unwrap();
    let before = fs::read(&f).unwrap();
    assert!(follow(&mut s.model));
    assert_eq!(policy::status(), Err(policy::PolicyError::UnsupportedVersion(99)));
    let msg = s.model.error_message.clone().unwrap();
    assert!(msg.contains("version 99") && msg.contains("newer than this Files understands"), "{msg}");
    assert_eq!(policy::badge_for(&cache), None, "nothing is applied from it");
    assert!(cache.exists(), "and a wipe flag in it is not obeyed");
    assert_eq!(fs::read(&f).unwrap(), before, "untouched on disk");
    // the service refuses it too, and migrates a version-less file once
    assert_eq!(s.policy.request_wipe(":1.1"), Err(sankasi_files_services::PolicyError::UnsupportedVersion(99)));
    fs::write(&f, r#"{"policies":[{"name":"Old","files":[]}],"wipe_requested":false}"#).unwrap();
    assert_eq!(s.policy.migrate(), Ok(true));
    assert_eq!(policy::status(), Ok(()));
    assert_eq!(s.policy.migrate(), Ok(false));
}
