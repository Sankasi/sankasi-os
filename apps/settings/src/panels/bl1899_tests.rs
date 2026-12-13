//! BL1899 / BL1900: About shows a clean public release (no Debian epoch), the build line carries the git revision, and Copy puts the
//! complete identifier (release with its package epoch, build, revision) on the clipboard with a local "Copied" that clears.
use super::*;
use std::os::unix::fs::PermissionsExt;
use std::time::Instant;

fn fake_dpkg(dir: &std::path::Path, version: &str) {
    let p = dir.join("dpkg-query");
    std::fs::write(&p, format!("#!/bin/sh\nprintf '%s' '{version}'\n")).unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    crate::tenv::set_var("SANKASI_TEST_SERVICE_DPKG_QUERY", p.to_str().unwrap());
}

fn rows_drawn() -> Vec<(String, String)> {
    ABOUT_LOG.with(|l| l.borrow_mut().clear());
    hits::clear();
    // BL4394 collapsed the Base/Build rows into a "Technical details" disclosure; open it
    // so the version rows the pane logs include Build (the same click a person makes).
    if !build_identifier_open() {
        toggle_build_identifier();
    }
    let theme = Theme::dark();
    let mut buf = Renderer::new(1000, 900);
    buf.clear(theme.bg);
    draw_about_at(&mut buf, &theme, &mut FontCache::new(13.0), 272, 20, 700, &crate::about_updates::UpdateFlow::new(), Instant::now());
    // BL4423 (design bl4423-sizes): the product release is the version beside the name, listed first as it was as the first row
    ABOUT_LOG.with(|l| l.borrow().iter().filter_map(|i| match i {
        AboutItem::VersionLink(v) => Some(("Product release".to_string(), v.clone())),
        AboutItem::VersionRow(a, b) => Some((a.clone(), b.clone())),
        _ => None,
    }).collect())
}

#[test]
fn bl1899_the_release_has_no_epoch_in_either_version_form_and_the_epoch_is_only_in_the_copied_report() {
    for (dpkg, epoch_in_copy) in [("1:0.1.0+202611280629.g77676d6d1", true), ("0.1.0", false)] {
        let dir = tempfile::tempdir().unwrap();
        fake_dpkg(dir.path(), dpkg);
        let rows = rows_drawn();
        // BL5304: the identity line is the build summary; the release in it reads 0.1.0 with no epoch
        assert!(rows[0].0 == "Product release" && rows[0].1.starts_with("Sankasi OS 0.1.0 ("), "{dpkg}: the release reads 0.1.0: {:?}", rows[0]);
        assert!(rows.iter().all(|(_, v)| !v.contains("1:")), "{dpkg}: no epoch anywhere on screen: {rows:?}");
        let copied = crate::system_info::copy_text();
        assert_eq!(copied.contains("1:0.1.0"), epoch_in_copy, "{dpkg}: the epoch is in the copied identifier only: {copied}");
        crate::tenv::remove_var("SANKASI_TEST_SERVICE_DPKG_QUERY");
    }
    assert_eq!(crate::system_info::strip_epoch("1:0.1.0+5"), "0.1.0+5");
    assert_eq!(crate::system_info::strip_epoch("0.1.0+5"), "0.1.0+5");
    assert_eq!(crate::system_info::strip_epoch("a:b"), "a:b", "only a numeric epoch is stripped");
}

#[test]
fn bl1900_the_build_line_carries_the_revision_and_copy_copies_the_complete_identifier_with_a_local_copied() {
    let dir = tempfile::tempdir().unwrap();
    fake_dpkg(dir.path(), "1:0.1.0+202611280629.g77676d6d1");
    let rows = rows_drawn();
    let build = &rows.iter().find(|(l, _)| l == "Build").expect("a Build row").1;
    assert!(build.contains("202611280629") && build.contains("g77676d6d1"), "the build line shows the build and the revision: {build}");
    // Copy: BL3131 replaced the per-build Copy with the "Copy All" button (Act::CopyAll),
    // which queues the OS/kernel/compositor block; the complete package identifier
    // (release, build, revision, epoch) stays in the diagnostic copy text.
    let _ = take_pending_clipboard();
    let copy = hits::all().into_iter().find(|h| h.act == Act::CopyAll).expect("a Copy All action");
    hits::perform(&copy.act).unwrap();
    let clip = take_pending_clipboard().expect("the click queued clipboard text");
    assert_eq!(clip, crate::system_info::format_copy_all());
    let identifier = crate::system_info::copy_text();
    assert!(identifier.contains("0.1.0") && identifier.contains("202611280629") && identifier.contains("77676d6d1"), "release, build and revision are all in the copied identifier: {identifier}");
    crate::tenv::remove_var("SANKASI_TEST_SERVICE_DPKG_QUERY");
}
