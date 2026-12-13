//! BL2118: the About build identifier: the line keeps its hash suffix when it is cut, activating it shows the whole identifier
//! (selected, so it can be read and copied), and Copy report carries it in full.
use super::*;
use std::os::unix::fs::PermissionsExt;
use std::time::Instant;

fn fake_dpkg(dir: &std::path::Path, version: &str) {
    let p = dir.join("dpkg-query");
    std::fs::write(&p, format!("#!/bin/sh\nprintf '%s' '{version}'\n")).unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    crate::tenv::set_var("SANKASI_TEST_SERVICE_DPKG_QUERY", p.to_str().unwrap());
}

fn draw(w: u32) -> Vec<AboutItem> {
    ABOUT_LOG.with(|l| l.borrow_mut().clear());
    hits::clear();
    let theme = Theme::dark();
    let mut buf = Renderer::new(1000, 1100);
    buf.clear(theme.bg);
    draw_about_at(&mut buf, &theme, &mut FontCache::new(13.0), 272, 20, w, &crate::about_updates::UpdateFlow::new(), Instant::now());
    ABOUT_LOG.with(|l| l.borrow().clone())
}

#[test]
fn bl2118_a_long_identifier_keeps_its_hash_suffix_expands_in_full_and_is_in_copy_report() {
    // a 60 character build line: the build number and revision of an identifier that does not fit the row
    let long = "0.1.0+20261128062900000000000000000000000000000.g77676d6d1c0ffee";
    let dir = tempfile::tempdir().unwrap();
    fake_dpkg(dir.path(), long);
    let _ = take_pending_clipboard();
    // BL4394 collapsed Base/Build into the "Technical details" disclosure (closed by
    // default), so the pane no longer logs a Build row while closed: the identifier the
    // disclosure holds comes from version_rows() itself.
    if build_identifier_open() { toggle_build_identifier(); }
    let value = crate::system_info::version_rows().iter().find(|(l, _)| *l == "Build").expect("a Build row").1.clone();
    assert!(value.chars().count() >= 60, "{value}");
    // BL3916 (design spec 2): never cut; the value wraps at 48 characters
    let lines = super::build_value_lines(&value);
    assert!(lines.iter().all(|l| l.chars().count() <= 48), "wrapped, not cut: {lines:?}");
    assert_eq!(lines.concat(), value, "every character of {value} is kept");
    let log = draw(640);
    assert!(!log.iter().any(|i| matches!(i, AboutItem::FullIdentifier(..))), "closed: no full identifier yet");

    // activate it: the whole identifier appears, selected from first to last character
    let target = hits::all().into_iter().find(|h| h.act == Act::BuildIdentifier).expect("the build value is activatable");
    assert!(target.h >= 18);
    hits::perform(&target.act).unwrap();
    assert!(build_identifier_open(), "activating opens the disclosure");
    let log = draw(640);
    // BL9005 (BL5304/BL5527, later than BL2118): the disclosure shows the version rows (the Build row carries the whole identifier, wrapped);
    // there is no separate full-identifier field any more
    let build = log.iter().find_map(|i| match i { AboutItem::VersionRow(l, v) if l == "Build" => Some(v.clone()), _ => None }).expect("the Technical details Build row is shown");
    let full = crate::system_info::copy_text();
    assert!(build.contains("g77676d6d1") || build.contains("77676d6d1c0ffee"), "the Build row keeps its hash suffix: {build}");
    assert!(full.contains("0.1.0") && (full.contains("g77676d6d1") || full.contains("77676d6d1c0ffee")), "release, build and revision: {full}");

    // Copy report puts the full identifier on the clipboard
    hits::perform(&Act::CopyReport).unwrap();
    let clip = take_pending_clipboard().expect("the report was queued");
    assert!(clip.contains(&format!("Identifier: {full}")), "the report carries the identifier in full: {clip}");
    // activating again collapses it
    hits::perform(&Act::BuildIdentifier).unwrap();
    assert!(!build_identifier_open());
    crate::tenv::remove_var("SANKASI_TEST_SERVICE_DPKG_QUERY");
}
