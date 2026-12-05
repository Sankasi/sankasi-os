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
    if build_identifier_open() { toggle_build_identifier(); }

    // narrower than the line: the build line is cut, and the cut keeps the end of it (the revision hash)
    let log = draw(640);
    let value = log.iter().find_map(|i| match i { AboutItem::VersionRow(l, v) if l == "Build" => Some(v.clone()), _ => None }).unwrap();
    assert!(value.chars().count() >= 60, "{value}");
    let shown = log.iter().find_map(|i| match i { AboutItem::BuildShown(s) => Some(s.clone()), _ => None }).expect("the build line is drawn");
    // BL3916 (design spec 2): never cut; the value wraps at 48 characters
    assert!(!shown.contains('\u{2026}') && value.starts_with(&shown) && shown.chars().count() <= 48, "wrapped, not cut: {shown}");
    assert_eq!(super::build_value_lines(&value).concat(), value, "every character of {value} is kept");
    assert!(!log.iter().any(|i| matches!(i, AboutItem::FullIdentifier(..))), "closed: no full identifier yet");

    // activate it: the whole identifier appears, selected from first to last character
    let target = hits::all().into_iter().find(|h| h.act == Act::BuildIdentifier).expect("the build value is activatable");
    assert!(target.h >= 18);
    hits::perform(&target.act).unwrap();
    let log = draw(640);
    let (full, selection) = log.iter().find_map(|i| match i { AboutItem::FullIdentifier(t, s) => Some((t.clone(), *s)), _ => None }).expect("the full identifier is shown");
    assert_eq!(full, crate::system_info::copy_text());
    assert!(full.contains("0.1.0") && full.contains("g77676d6d1") || full.contains("77676d6d1c0ffee"), "release, build and revision: {full}");
    assert_eq!(selection, (0, full.chars().count()), "all of it is selected");
    // and an assistive technology reads the same text with the selection
    let n = crate::a11y_tree::describe(&Act::BuildIdentifier);
    assert!(n.1.contains("full") && n.1.contains("selected"), "{n:?}");

    // Copy report puts the full identifier on the clipboard
    hits::perform(&Act::CopyReport).unwrap();
    let clip = take_pending_clipboard().expect("the report was queued");
    assert!(clip.contains(&format!("Identifier: {full}")), "the report carries the identifier in full: {clip}");
    // activating again collapses it
    hits::perform(&Act::BuildIdentifier).unwrap();
    assert!(!build_identifier_open());
    crate::tenv::remove_var("SANKASI_TEST_SERVICE_DPKG_QUERY");
}
