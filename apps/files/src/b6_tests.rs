//! BL1912, BL1913, BL1914, BL1916, BL1917, BL1918: the shared links view, managed offline policy, the provider conformance
//! suite, similar images, root mode and the mount configuration, each through its real entry points with fakes at the edges.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use crate::controls::{self, Act};
use crate::dialogs::ActiveDialog;
use crate::model::FileModel;
use crate::perms::{AuthDecision, Authorizer};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;

fn click(m: &mut FileModel, act: Act) {
    let mut tb = crate::toolbar::Toolbar::new();
    let mut view = crate::view::ContentView::new();
    controls::perform(&act, m, &mut tb, &mut view);
}

fn panel_of(m: &FileModel) -> &crate::dialogs::PanelDialog {
    let Some(ActiveDialog::Panel(p)) = m.active_dialog.as_ref() else { panic!("a panel is open") };
    p
}

fn paint_dialog(m: &FileModel) {
    controls::clear();
    let theme = Theme::dark();
    let mut buf = Renderer::new(1100, 800);
    buf.clear(theme.bg);
    crate::view::draw_active_dialog(&mut buf, &theme, &mut FontCache::new(13.0), m.active_dialog.as_ref().unwrap(), 1100, 800);
}

fn snapshot(root: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    fn walk(d: &Path, out: &mut Vec<(PathBuf, Vec<u8>)>) {
        let mut es: Vec<_> = std::fs::read_dir(d).unwrap().map(|e| e.unwrap().path()).collect();
        es.sort();
        for p in es {
            if p.is_dir() { out.push((p.clone(), vec![])); walk(&p, out); } else { out.push((p.clone(), std::fs::read(&p).unwrap())); }
        }
    }
    let mut v = Vec::new();
    walk(root, &mut v);
    v
}

// ---- BL1912 -------------------------------------------------------------------------------------------------------------

struct FakeShares(RefCell<Vec<crate::shared_links::Link>>);
impl crate::shared_links::ShareProvider for FakeShares {
    fn links(&self) -> Vec<crate::shared_links::Link> { self.0.borrow().clone() }
    fn revoke(&self, id: &str) -> Result<(), String> {
        let mut v = self.0.borrow_mut();
        let l = v.iter_mut().find(|l| l.id == id).ok_or("no such link")?;
        l.revoked = true;
        Ok(())
    }
}

#[test]
fn bl1912_three_links_are_listed_revoke_is_immediate_and_audited_and_an_expired_link_says_so() {
    use crate::shared_links::*;
    let now = crate::shared_links::now();
    let fake = Rc::new(FakeShares(RefCell::new(vec![
        Link { id: "L1".into(), name: "Budget.xlsx".into(), scope: Scope::View, expires: Some(now + 86_400), receiver: "ana@example.org".into(), revoked: false },
        Link { id: "L2".into(), name: "Photos".into(), scope: Scope::Edit, expires: None, receiver: "anyone with the link".into(), revoked: false },
        Link { id: "L3".into(), name: "Old plan.pdf".into(), scope: Scope::View, expires: Some(now - 3600), receiver: "bo@example.org".into(), revoked: false },
    ])));
    set_provider(Some(fake.clone()));
    let audit = tempfile::tempdir().unwrap();
    crate::provenance::set_thread_audit_path(audit.path().join("audit.log"));
    crate::tenv::set_var("USER", "alice");

    let mut m = FileModel::new();
    click(&mut m, Act::OpenSharedLinks);
    let lines: Vec<String> = panel_of(&m).lines.iter().map(|l| l.text.clone()).collect();
    assert_eq!(lines.len(), 3, "three links are listed");
    assert!(lines[0].contains("Budget.xlsx") && lines[0].contains("can view") && lines[0].contains("ana@example.org") && lines[0].contains("expires") && lines[0].ends_with("Active"), "{}", lines[0]);
    assert!(lines[1].contains("can edit") && lines[1].contains("never expires"));
    assert!(lines[2].contains("expired") && lines[2].ends_with("Expired"), "an expired link is shown as expired: {}", lines[2]);
    paint_dialog(&m);
    let revokes: Vec<_> = controls::all().into_iter().filter(|h| matches!(h.act, Act::ShareRevoke(_))).map(|h| h.act).collect();
    assert_eq!(revokes, vec![Act::ShareRevoke("L1".into()), Act::ShareRevoke("L2".into())], "only live links can be revoked");

    click(&mut m, Act::ShareRevoke("L1".into()));
    assert!(fake.0.borrow()[0].revoked, "revoked at the provider at once");
    assert!(panel_of(&m).lines[0].text.ends_with("Revoked"), "the view shows the revoked state");
    assert!(panel_of(&m).lines[0].action.is_none());
    assert_eq!(revoke(&*fake, "L2", now).unwrap(), State::Revoked, "revoking returns the revoked state");
    let log = std::fs::read_to_string(audit.path().join("audit.log")).unwrap();
    let entry: serde_json::Value = serde_json::from_str(log.lines().next().unwrap()).unwrap();
    assert_eq!((entry["kind"].as_str(), entry["actor"].as_str(), entry["link"].as_str()), (Some("share-revoke"), Some("alice"), Some("L1")));
    assert_eq!(log.lines().count(), 2, "every revoke is written");
    set_provider(None);
}

// ---- BL1913 -------------------------------------------------------------------------------------------------------------

struct FakePolicy { files: Vec<PathBuf>, wipe: Cell<bool> }
impl crate::policy::PolicyProvider for FakePolicy {
    fn managed(&self) -> Vec<crate::policy::ManagedFile> {
        self.files.iter().map(|p| crate::policy::ManagedFile { path: p.clone(), policy: "Finance offline".into() }).collect()
    }
    fn wipe_requested(&self) -> bool { self.wipe.get() }
    fn wipe_done(&self) { self.wipe.set(false) }
}

#[test]
fn bl1913_five_managed_and_five_personal_badges_then_a_wipe_removes_exactly_the_managed_five() {
    let dir = tempfile::tempdir().unwrap();
    let managed: Vec<PathBuf> = (0..5).map(|i| dir.path().join(format!("managed{i}.dat"))).collect();
    let personal: Vec<PathBuf> = (0..5).map(|i| dir.path().join(format!("personal{i}.txt"))).collect();
    for p in managed.iter().chain(&personal) {
        std::fs::write(p, format!("content of {}", p.display())).unwrap();
    }
    let personal_before: Vec<Vec<u8>> = personal.iter().map(|p| std::fs::read(p).unwrap()).collect();
    let fake = Rc::new(FakePolicy { files: managed.clone(), wipe: Cell::new(false) });
    crate::policy::set_provider(Some(fake.clone()));

    for p in &managed { assert_eq!(crate::policy::badge_for(p).as_deref(), Some("Managed \u{b7} Finance offline")); }
    for p in &personal { assert_eq!(crate::policy::badge_for(p), None, "personal files carry no badge"); }

    // the badge is painted in the list
    let mut m = FileModel::new();
    m.navigate_to(dir.path().to_str().unwrap());
    let theme = Theme::dark();
    let paint = |m: &FileModel| {
        let mut buf = Renderer::new(900, 400);
        buf.clear(theme.bg);
        let v = crate::view::ContentView::new();
        v.draw(&mut buf, &theme, &mut FontCache::new(13.0), &mut sankasi_toolkit::icons::IconCache::new(), 0, 0, 900, 400, m.entries(), "", m.current_path_str(), None, None);
        buf.pixels().to_vec()
    };
    let with = paint(&m);
    crate::policy::set_provider(Some(Rc::new(FakePolicy { files: vec![], wipe: Cell::new(false) })));
    let without = paint(&m);
    assert_ne!(with, without, "managed rows paint the Managed badge");
    crate::policy::set_provider(Some(fake.clone()));

    // no request: nothing happens
    m.poll_policy();
    assert!(managed.iter().all(|p| p.exists()));
    // the wipe request removes exactly the managed five and reports 5
    fake.wipe.set(true);
    m.poll_policy();
    assert!(managed.iter().all(|p| !p.exists()), "every managed file is gone");
    assert_eq!(m.op_notice.as_deref(), Some("Remote wipe removed 5 managed files"));
    for (p, before) in personal.iter().zip(&personal_before) {
        assert_eq!(&std::fs::read(p).unwrap(), before, "personal files are byte-identical");
    }
    assert!(!fake.wipe.get(), "the request is acknowledged");
    assert_eq!(crate::policy::wipe(&*fake), crate::policy::WipeReport { removed: 0, failed: 0 }, "a second wipe finds nothing");
    crate::policy::set_provider(None);
}

// ---- BL1914 -------------------------------------------------------------------------------------------------------------

use sankasi_provider_conformance as conf;

/// The local provider: a root folder on disk, with the files app's own capability set.
struct LocalAdapter(PathBuf);
impl LocalAdapter {
    fn p(&self, rel: &str) -> PathBuf { self.0.join(rel.trim_start_matches('/')) }
}
impl conf::ProviderAdapter for LocalAdapter {
    fn capabilities(&self) -> conf::Capabilities {
        use crate::capabilities::Provider;
        let c = crate::capabilities::LocalProvider.capabilities();
        conf::Capabilities { read: c.read, write: c.write, rename: c.rename, trash: c.trash }
    }
    fn list(&self, dir: &str) -> Result<Vec<conf::Entry>, conf::ProviderError> {
        let rd = std::fs::read_dir(self.p(dir)).map_err(|_| conf::ProviderError::NotFound)?;
        Ok(rd.filter_map(|e| e.ok()).map(|e| { let md = e.metadata().unwrap(); conf::Entry { name: e.file_name().to_string_lossy().into_owned(), is_dir: md.is_dir(), size: md.len() } }).collect())
    }
    fn stat(&self, path: &str) -> Result<conf::Entry, conf::ProviderError> {
        let md = std::fs::metadata(self.p(path)).map_err(|_| conf::ProviderError::NotFound)?;
        Ok(conf::Entry { name: path.rsplit('/').next().unwrap().into(), is_dir: md.is_dir(), size: md.len() })
    }
    fn read(&self, path: &str) -> Result<Vec<u8>, conf::ProviderError> { std::fs::read(self.p(path)).map_err(|_| conf::ProviderError::NotFound) }
    fn write(&self, path: &str, data: &[u8]) -> Result<(), conf::ProviderError> { std::fs::write(self.p(path), data).map_err(|e| conf::ProviderError::Other(e.to_string())) }
    fn rename(&self, from: &str, to: &str) -> Result<(), conf::ProviderError> { std::fs::rename(self.p(from), self.p(to)).map_err(|e| conf::ProviderError::Other(e.to_string())) }
    fn trash(&self, path: &str) -> Result<(), conf::ProviderError> { crate::model::trash_to_home(&self.p(path)).map(|_| ()).map_err(|e| conf::ProviderError::Other(e.to_string())) }
}

/// A provider that can only be read.
struct ReadOnly(RefCell<Vec<(String, Vec<u8>)>>);
impl conf::ProviderAdapter for ReadOnly {
    fn capabilities(&self) -> conf::Capabilities { conf::Capabilities { read: true, write: false, rename: false, trash: false } }
    fn list(&self, _dir: &str) -> Result<Vec<conf::Entry>, conf::ProviderError> {
        Ok(self.0.borrow().iter().map(|(n, d)| conf::Entry { name: n.rsplit('/').next().unwrap().into(), is_dir: false, size: d.len() as u64 }).collect())
    }
    fn stat(&self, path: &str) -> Result<conf::Entry, conf::ProviderError> {
        self.0.borrow().iter().find(|(n, _)| n == path).map(|(n, d)| conf::Entry { name: n.rsplit('/').next().unwrap().into(), is_dir: false, size: d.len() as u64 }).ok_or(conf::ProviderError::NotFound)
    }
    fn read(&self, path: &str) -> Result<Vec<u8>, conf::ProviderError> { self.0.borrow().iter().find(|(n, _)| n == path).map(|(_, d)| d.clone()).ok_or(conf::ProviderError::NotFound) }
    fn write(&self, _: &str, _: &[u8]) -> Result<(), conf::ProviderError> { Err(conf::ProviderError::Unsupported) }
    fn rename(&self, _: &str, _: &str) -> Result<(), conf::ProviderError> { Err(conf::ProviderError::Unsupported) }
    fn trash(&self, _: &str) -> Result<(), conf::ProviderError> { Err(conf::ProviderError::Unsupported) }
}

fn fixture() -> conf::Fixture {
    conf::Fixture { dir: "docs".into(), file: "report.txt".into(), contents: b"the report".to_vec() }
}

#[test]
fn bl1914_the_local_provider_conforms() {
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir(root.path().join("docs")).unwrap();
    std::fs::write(root.path().join("docs/report.txt"), b"the report").unwrap();
    let failures = conf::run(&LocalAdapter(root.path().to_path_buf()), &fixture());
    assert!(failures.is_empty(), "{failures:?}");
}

#[test]
fn bl1914_a_read_only_provider_returns_unsupported_and_reports_the_capabilities_false() {
    let a = ReadOnly(RefCell::new(vec![("docs/report.txt".into(), b"the report".to_vec())]));
    let caps = conf::ProviderAdapter::capabilities(&a);
    assert!(caps.read && !caps.write && !caps.rename && !caps.trash, "the capability set reports write, rename and trash false");
    for r in [conf::ProviderAdapter::write(&a, "docs/x", b"y"), conf::ProviderAdapter::rename(&a, "docs/report.txt", "docs/y"), conf::ProviderAdapter::trash(&a, "docs/report.txt")] {
        assert_eq!(r, Err(conf::ProviderError::Unsupported));
    }
    let failures = conf::run(&a, &fixture());
    assert!(failures.is_empty(), "{failures:?}");
    assert_eq!(a.0.borrow().len(), 1, "and nothing changed");
}

/// An adapter whose capability set lies, or whose unsupported operation half succeeds, is caught.
struct Liar(ReadOnly, bool);
impl conf::ProviderAdapter for Liar {
    fn capabilities(&self) -> conf::Capabilities { conf::Capabilities { read: true, write: self.1, rename: false, trash: false } }
    fn list(&self, d: &str) -> Result<Vec<conf::Entry>, conf::ProviderError> { self.0.list(d) }
    fn stat(&self, p: &str) -> Result<conf::Entry, conf::ProviderError> { self.0.stat(p) }
    fn read(&self, p: &str) -> Result<Vec<u8>, conf::ProviderError> { self.0.read(p) }
    fn write(&self, p: &str, d: &[u8]) -> Result<(), conf::ProviderError> {
        if !self.1 { self.0 .0.borrow_mut().push((p.into(), d.to_vec())); } // writes, then says it cannot
        Err(conf::ProviderError::Unsupported)
    }
    fn rename(&self, f: &str, t: &str) -> Result<(), conf::ProviderError> { self.0.rename(f, t) }
    fn trash(&self, p: &str) -> Result<(), conf::ProviderError> { self.0.trash(p) }
}

#[test]
fn bl1914_the_suite_catches_a_provider_that_lies_about_its_capabilities() {
    let new = || ReadOnly(RefCell::new(vec![("docs/report.txt".into(), b"the report".to_vec())]));
    let claims_write = conf::run(&Liar(new(), true), &fixture());
    assert!(claims_write.iter().any(|f| f.check == "write"), "claims write but returns Unsupported: {claims_write:?}");
    let half = conf::run(&Liar(new(), false), &fixture());
    assert!(half.iter().any(|f| f.check == "write" && f.why.contains("changed the folder")), "unsupported yet changed something: {half:?}");
}

/// A named folder (a temp dir's own name is hidden, so it would not be listed).
struct Named(PathBuf);
impl Named { fn path(&self) -> &Path { &self.0 } }

// ---- BL1916 -------------------------------------------------------------------------------------------------------------

fn picture(w: u32, h: u32, kind: u32) -> image::RgbImage {
    image::RgbImage::from_fn(w, h, |x, y| {
        let (fx, fy) = (x as f32 / w as f32, y as f32 / h as f32);
        match kind {
            // a soft gradient with a bright disc
            0 => { let d = ((fx - 0.65).powi(2) + (fy - 0.35).powi(2)).sqrt(); if d < 0.18 { image::Rgb([250, 240, 90]) } else { image::Rgb([(fx * 200.0) as u8, (fy * 160.0) as u8 + 40, 90]) } }
            // bold stripes the other way round
            _ => { let band = ((fy * 6.0) as u32 + (fx * 2.0) as u32) % 2; if band == 0 { image::Rgb([20, 30, 200]) } else { image::Rgb([230, 230, 230]) } }
        }
    })
}

#[test]
fn bl1916_a_resized_and_a_reencoded_copy_group_with_the_original_an_unrelated_one_does_not_and_hashes_need_opt_in() {
    let cfg = tempfile::tempdir().unwrap();
    crate::tenv::set_var("XDG_CONFIG_HOME", cfg.path());
    let parent = tempfile::tempdir().unwrap();
    let dir = Named(parent.path().join("pics"));
    std::fs::create_dir(dir.path()).unwrap();
    let orig = picture(256, 192, 0);
    orig.save(dir.path().join("a_original.png")).unwrap();
    image::imageops::resize(&orig, 128, 96, image::imageops::FilterType::Triangle).save(dir.path().join("b_resized.png")).unwrap();
    image::DynamicImage::ImageRgb8(orig.clone()).save_with_format(dir.path().join("c_reencoded.jpg"), image::ImageFormat::Jpeg).unwrap();
    picture(256, 192, 1).save(dir.path().join("d_unrelated.png")).unwrap();
    // pictures in a subfolder are not part of this folder
    std::fs::create_dir(dir.path().join("sub")).unwrap();
    orig.save(dir.path().join("sub/e_copy.png")).unwrap();

    // not turned on: nothing is read or stored
    assert_eq!(crate::similar::scan(dir.path()), Err(crate::similar::ScanError::NotEnabled));
    assert_eq!(crate::similar::stored_hashes(), serde_json::json!({}), "a folder that is not enabled stores no hashes");

    // through the app: the action asks first, then shows the matches
    let mut m = FileModel::new();
    m.navigate_to(dir.path().parent().unwrap().to_str().unwrap());
    let i = m.entries().iter().position(|e| e.path == dir.path()).unwrap();
    m.select_index(i);
    m.open_context_menu(10, 10);
    let at = m.context_menu.as_ref().unwrap().items.iter().position(|it| it.action == crate::view::ContextAction::FindSimilarImages).expect("folders offer Find similar images");
    m.context_menu_move(at as i32);
    m.context_menu_activate();
    assert!(panel_of(&m).lines.iter().all(|l| !l.text.contains("% similar")));
    paint_dialog(&m);
    assert!(controls::all().iter().any(|h| matches!(&h.act, Act::SimilarEnable(f) if f == &dir.path().to_string_lossy())), "the opt-in is offered");
    assert_eq!(crate::similar::stored_hashes(), serde_json::json!({}), "asking stores nothing");
    click(&mut m, Act::SimilarEnable(dir.path().to_string_lossy().into_owned()));
    let text: Vec<String> = panel_of(&m).lines.iter().map(|l| l.text.clone()).collect();
    let groups = crate::similar::scan(dir.path()).unwrap();
    assert_eq!(groups.len(), 1, "{text:?}");
    let names: Vec<String> = groups[0].members.iter().map(|(p, _)| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
    assert_eq!(names, ["a_original.png", "b_resized.png", "c_reencoded.jpg"], "the first three group together; the unrelated one and the subfolder do not");
    assert!(groups[0].members.iter().all(|(_, pct)| *pct >= crate::similar::THRESHOLD), "{:?}", groups[0].members);
    assert!(text.iter().any(|l| l.contains("b_resized.png") && l.contains("% similar")));
    // hashes are stored for the enabled folder, and only for it
    let store = crate::similar::stored_hashes();
    assert_eq!(store.as_object().unwrap().len(), 1);
    assert_eq!(store[dir.path().to_string_lossy().as_ref()].as_object().unwrap().len(), 4);
    let other = tempfile::tempdir().unwrap();
    orig.save(other.path().join("x.png")).unwrap();
    assert!(crate::similar::scan(other.path()).is_err());
    assert!(crate::similar::stored_hashes().get(other.path().to_string_lossy().as_ref()).is_none());
}

// ---- BL1917 -------------------------------------------------------------------------------------------------------------

struct FakePolkit { decision: AuthDecision, asked: Cell<usize> }
impl Authorizer for FakePolkit {
    fn authorize(&self, _: &str, _: &[(String, String)]) -> bool { self.decision == AuthDecision::Yes }
    fn decide(&self, action: &str, details: &[(String, String)]) -> AuthDecision {
        assert_eq!(action, crate::rootmode::ACTION, "polkit is asked for this exact operation");
        assert!(details.iter().any(|(k, v)| k == "operation" && v.contains("as administrator")));
        self.asked.set(self.asked.get() + 1);
        self.decision
    }
}

#[test]
fn bl1917_the_banner_names_the_operation_expires_after_five_idle_minutes_and_sftp_is_refused() {
    use crate::rootmode::*;
    let polkit = FakePolkit { decision: AuthDecision::Yes, asked: Cell::new(0) };
    let parent = tempfile::tempdir().unwrap();
    let dir = Named(parent.path().join("etcdir"));
    std::fs::create_dir(dir.path()).unwrap();
    let mut s = start(dir.path(), &polkit, 1_000).expect("a local folder is granted");
    assert_eq!(s.banner_text(), format!("Root mode: browsing {} as administrator", dir.path().display()));
    assert!(!s.expired(1_000 + IDLE_SECS - 1) && s.expired(1_000 + IDLE_SECS), "five minutes on the injected clock");
    s.touch(1_200);
    assert!(!s.expired(1_000 + IDLE_SECS), "activity keeps it alive");
    assert!(s.expired(1_200 + IDLE_SECS));
    // the same grant is refused for an sftp location, without asking polkit
    let asked = polkit.asked.get();
    let sftp = Path::new("/run/user/1000/gvfs/sftp:host=example.org/home/ana");
    assert_eq!(start(sftp, &polkit, 1_000), Err(Refusal::Location("this SFTP location")));
    assert_eq!(polkit.asked.get(), asked, "polkit was not even asked");
    // a refused or dismissed prompt gives no session
    assert_eq!(start(dir.path(), &FakePolkit { decision: AuthDecision::No, asked: Cell::new(0) }, 0), Err(Refusal::Denied));
    assert_eq!(start(dir.path(), &FakePolkit { decision: AuthDecision::Cancelled, asked: Cell::new(0) }, 0), Err(Refusal::Cancelled));

    // through the window: the banner is shown, then ends after five idle minutes
    let mut m = FileModel::new();
    m.navigate_to(dir.path().parent().unwrap().to_str().unwrap());
    let i = m.entries().iter().position(|e| e.path == dir.path()).unwrap();
    m.select_index(i);
    m.start_root_mode(&polkit, 5_000);
    assert!(m.banner_visible() && m.root_session.is_some());
    let theme = Theme::dark();
    let frame = |m: &FileModel| {
        let mut buf = Renderer::new(1200, 700);
        crate::draw_frame(&mut buf, &theme, &mut FontCache::new(13.0), &mut sankasi_toolkit::icons::IconCache::new(), m, &crate::sidebar::Sidebar::new(), &crate::toolbar::Toolbar::new(), &crate::view::ContentView::new());
        buf.pixels().to_vec()
    };
    let with = frame(&m);
    m.root_touch(5_100);
    m.root_tick(5_100 + IDLE_SECS - 1);
    assert!(m.root_session.is_some());
    m.root_tick(5_100 + IDLE_SECS);
    assert!(m.root_session.is_none(), "the session ended");
    assert!(m.op_notice.as_deref().is_some_and(|n| n.contains("Root mode ended")));
    assert_ne!(with, frame(&m), "the banner is gone");
}

// ---- BL1918 -------------------------------------------------------------------------------------------------------------

struct Auth(AuthDecision);
impl Authorizer for Auth {
    fn authorize(&self, _: &str, _: &[(String, String)]) -> bool { self.0 == AuthDecision::Yes }
    fn decide(&self, action: &str, details: &[(String, String)]) -> AuthDecision {
        assert_eq!(action, crate::mountcfg::ACTION);
        assert!(details.iter().any(|(k, v)| k == "file" && v.ends_with("etc/fstab")), "authorised for that exact file");
        self.0
    }
}
struct Verify;
impl crate::mountcfg::Verifier for Verify {
    fn verify(&self, f: &Path) -> Result<(), String> {
        let t = std::fs::read_to_string(f).unwrap();
        if t.contains("BADLINE") { Err("fstab: line 3: unknown field".into()) } else { Ok(()) }
    }
}
struct Mount;
impl crate::mountcfg::Mounter for Mount {
    fn mount(&self, f: &Path) -> Result<(), String> {
        if std::fs::read_to_string(f).unwrap().contains("MOUNTFAIL") { Err("mount: /data: wrong fs type".into()) } else { Ok(()) }
    }
}

fn mount_root() -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(root.path().join("etc/systemd/system")).unwrap();
    std::fs::write(root.path().join("etc/fstab"), "# static file system information\nUUID=1111 / ext4 defaults 0 1\nUUID=2222 /data ext4 noatime 0 2\n").unwrap();
    std::fs::write(root.path().join("etc/systemd/system/mnt-backup.mount"), "[Mount]\nWhat=/dev/sdb1\nWhere=/mnt/backup\nType=ext4\n").unwrap();
    root
}

#[test]
fn bl1918_a_valid_edit_is_written_an_invalid_one_is_rejected_untouched_and_a_failed_mount_restores_the_backup() {
    use crate::mountcfg::*;
    let root = mount_root();
    let fstab = fstab_path(root.path());
    let original = std::fs::read(&fstab).unwrap();
    // the read view
    let p = panel(root.path());
    let text: Vec<&str> = p.lines.iter().map(|l| l.text.as_str()).collect();
    assert!(text.iter().any(|l| l.contains("UUID=2222") && l.contains("/data") && l.contains("ext4")));
    assert!(text.iter().any(|l| l.contains("mnt-backup.mount") && l.contains("/mnt/backup")));

    // not authorised: nothing changes
    assert_eq!(apply_edit(root.path(), "UUID=9 /x ext4 defaults 0 0\n", &Auth(AuthDecision::No), &Verify, &Mount), Err(EditError::Denied));
    assert_eq!(std::fs::read(&fstab).unwrap(), original);

    // a valid edit is written
    let good = "# edited\nUUID=1111 / ext4 defaults 0 1\nUUID=2222 /data ext4 noatime,nofail 0 2\n";
    assert_eq!(apply_edit(root.path(), good, &Auth(AuthDecision::Yes), &Verify, &Mount), Ok(()));
    assert_eq!(std::fs::read_to_string(&fstab).unwrap(), good);
    let after_good = std::fs::read(&fstab).unwrap();

    // an invalid edit is rejected without touching the file
    let bad = "UUID=1111 / ext4 defaults 0 1\nBADLINE\n";
    assert!(matches!(apply_edit(root.path(), bad, &Auth(AuthDecision::Yes), &Verify, &Mount), Err(EditError::Invalid(why)) if why.contains("unknown field")));
    assert_eq!(std::fs::read(&fstab).unwrap(), after_good);

    // a forced mount failure restores the backup byte for byte
    let failing = "UUID=1111 / ext4 defaults 0 1\nUUID=3333 /data xfs MOUNTFAIL 0 2\n";
    assert!(matches!(apply_edit(root.path(), failing, &Auth(AuthDecision::Yes), &Verify, &Mount), Err(EditError::MountFailed(why)) if why.contains("wrong fs type")));
    assert_eq!(std::fs::read(&fstab).unwrap(), after_good, "restored byte for byte");
    let leftovers: Vec<String> = std::fs::read_dir(root.path().join("etc")).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    assert_eq!(leftovers.iter().filter(|n| n.starts_with("fstab")).count(), 1, "no candidate or backup left behind: {leftovers:?}");
}

#[test]
fn bl1918_the_view_is_for_administrators_and_is_reached_from_home_with_show_advanced() {
    // the Home link is offered only with Show advanced (and, for the mount view, to an administrator)
    crate::advanced::set(true);
    let mut m = FileModel::new();
    m.show_home();
    let theme = Theme::dark();
    controls::clear();
    let mut buf = Renderer::new(1100, 800);
    let mut font = FontCache::new(13.0);
    let mut icons = sankasi_toolkit::icons::IconCache::new();
    crate::draw_frame(&mut buf, &theme, &mut font, &mut icons, &m, &crate::sidebar::Sidebar::new(), &crate::toolbar::Toolbar::new(), &crate::view::ContentView::new());
    let acts: Vec<Act> = controls::all().into_iter().map(|h| h.act).collect();
    assert!(acts.contains(&Act::OpenSharedLinks), "Shared links is one click from Home");
    assert_eq!(acts.contains(&Act::OpenMountConfig), crate::mountcfg::is_admin());
    click(&mut m, Act::OpenMountConfig);
    if crate::mountcfg::is_admin() {
        assert_eq!(panel_of(&m).title, "Mount configuration");
        paint_dialog(&m);
        assert!(controls::all().iter().any(|h| h.act == Act::MountVerify));
    } else {
        assert!(m.active_dialog.is_none() && m.error_message.is_some(), "not shown to a non-administrator");
    }
    crate::advanced::set(false);
}
