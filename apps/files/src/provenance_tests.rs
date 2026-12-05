//! BL1609 through the live window: a mock download client receives a file, the inspector shows its origin
//! and quarantine, opening it shows the release sheet instead of launching, and releasing writes an audit entry.
use crate::controls::{self, Act};
use crate::dialogs::ActiveDialog;
use crate::model::{Entry, FileModel};
use crate::provenance::{self, Signature, LAUNCHES};
use crate::sidebar::Sidebar;
use crate::toolbar::Toolbar;
use crate::view::ContentView;
use sankasi_toolkit::icons::IconCache;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;
use serial_test::serial;
use std::os::unix::fs::PermissionsExt;
use std::sync::atomic::Ordering;
use std::time::SystemTime;

const W: u32 = 1100;
const H: u32 = 720;

/// A directory on a filesystem with user xattrs (the source tree, not a tmpfs /tmp).
fn dir() -> tempfile::TempDir {
    tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR")).unwrap()
}

/// The mock download client: writes the bytes, then reports where they came from.
fn download(dir: &std::path::Path, name: &str, body: &[u8], mode: u32) -> std::path::PathBuf {
    let p = dir.join(name);
    std::fs::write(&p, body).unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(mode)).unwrap();
    provenance::receive_download(&p, "MockBrowser", Some("https://example.com/files/")).unwrap();
    p
}

#[test]
#[serial]
fn downloaded_executable_is_quarantined_shown_in_the_inspector_and_released_with_confirmation() {
    let d = dir();
    let log = d.path().join("audit.log");
    crate::tenv::set_var("SANKASI_FILES_AUDIT_LOG", &log);
    let exe = download(d.path(), "installer.sh", b"#!/bin/sh\necho hi\n", 0o755);
    let doc = download(d.path(), "notes.txt", b"plain text", 0o644);

    // Origin xattr and quarantine state.
    let p = provenance::read(&exe);
    let o = p.origin.expect("origin recorded");
    assert_eq!((o.app.as_str(), o.url.as_deref()), ("MockBrowser", Some("https://example.com/files/")));
    assert!(o.time > 1_700_000_000);
    assert!(p.quarantined && p.signature == Signature::Unsigned);
    let q = provenance::read(&doc);
    assert!(q.origin.is_some() && !q.quarantined, "a text file keeps its origin but is not quarantined");

    // The inspector rows come from the same builder the preview pane draws.
    let entry = Entry { name: "installer.sh".into(), path: exe.clone(), is_dir: false, size: 18, modified: SystemTime::now(), mime: "application/x-sh".into() };
    let rows = crate::preview::build(&entry).rows;
    let row = |k: &str| rows.iter().find(|(l, _)| l == k).map(|(_, v)| v.clone()).unwrap_or_default();
    assert!(row("Origin").contains("MockBrowser") && row("Origin").contains("https://example.com/files/"), "{rows:?}");
    assert_eq!(row("Signature"), "Not signed");
    assert!(row("Quarantine").starts_with("Quarantined"), "{rows:?}");

    // Double-click / Enter on the quarantined file shows the release sheet and does not launch.
    let mut model = FileModel::new();
    model.navigate_to(d.path().to_str().unwrap());
    let idx = model.entries().iter().position(|e| e.name == "installer.sh").unwrap();
    model.select_index(idx);
    let before = LAUNCHES.load(Ordering::Relaxed);
    model.open_selected();
    assert!(matches!(model.active_dialog, Some(ActiveDialog::ReleaseQuarantine { .. })), "release sheet instead of launching");
    assert_eq!(LAUNCHES.load(Ordering::Relaxed), before, "nothing was launched");

    // Cancel keeps it quarantined.
    let (mut sidebar, mut toolbar, mut content) = (Sidebar::new(), Toolbar::new(), ContentView::new());
    let (mut buf, theme, mut font, mut icons) = (Renderer::new(W, H), Theme::dark(), FontCache::new(13.0), IconCache::new());
    crate::draw_frame(&mut buf, &theme, &mut font, &mut icons, &model, &sidebar, &toolbar, &content);
    let (x, y) = controls::centre_of(&Act::QuarantineReleaseCancel).expect("Cancel is drawn");
    crate::dispatch_click(&mut model, &mut sidebar, &mut toolbar, &mut content, x, y, (W, H), false);
    assert!(model.active_dialog.is_none() && provenance::is_quarantined(&exe));

    // Release: explicit confirmation, then the quarantine is gone and the audit log says who did what.
    model.open_selected();
    crate::draw_frame(&mut buf, &theme, &mut font, &mut icons, &model, &sidebar, &toolbar, &content);
    let (x, y) = controls::centre_of(&Act::QuarantineReleaseConfirm).expect("Release is drawn");
    crate::dispatch_click(&mut model, &mut sidebar, &mut toolbar, &mut content, x, y, (W, H), false);
    assert!(!provenance::is_quarantined(&exe));
    assert_eq!(LAUNCHES.load(Ordering::Relaxed), before, "releasing does not itself launch");
    let audit = std::fs::read_to_string(&log).unwrap();
    let exe_s = exe.to_string_lossy();
    assert!(audit.lines().any(|l| l.contains("\"app\":\"MockBrowser\"") && l.contains("received+quarantined") && l.contains(&*exe_s)), "{audit}");
    assert!(audit.lines().any(|l| l.contains("\"app\":\"sankasi-files\"") && l.contains("open-blocked-quarantined") && l.contains(&*exe_s)), "{audit}");
    assert!(audit.lines().any(|l| l.contains("\"app\":\"sankasi-files\"") && l.contains("release-quarantine") && l.contains(&*exe_s)), "{audit}");

    // Now it opens.
    model.open_selected();
    assert_eq!(LAUNCHES.load(Ordering::Relaxed), before + 1);
    crate::tenv::remove_var("SANKASI_FILES_AUDIT_LOG");
}
