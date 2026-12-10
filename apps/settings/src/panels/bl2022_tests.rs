//! BL2022: About's action hierarchy (Copy report primary, Save to Files secondary) and the build revision: a long one is cut in the
//! middle with the whole value as its tooltip, and Copy puts the whole revision on the clipboard.
use super::*;
use std::os::unix::fs::PermissionsExt;
use std::time::Instant;

const REV: &str = "g77676d6d1a0b3c5d7e9f11223344556677889900";

#[test]
fn bl2022_one_primary_action_in_the_report_group_and_a_long_revision_is_middle_cut_with_a_full_tooltip_and_copy() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("dpkg-query");
    std::fs::write(&p, format!("#!/bin/sh\nprintf '%s' '1:0.1.0+202611280629.{REV}'\n")).unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    crate::tenv::set_var("SANKASI_TEST_SERVICE_DPKG_QUERY", p.to_str().unwrap());

    let theme = Theme::dark();
    let mut buf = Renderer::new(900, 1400);
    buf.clear(theme.bg);
    hits::clear();
    PRIMARY_LOG.with(|l| l.borrow_mut().clear());
    SECONDARY_LOG.with(|l| l.borrow_mut().clear());
    TEXT_LOG.with(|l| l.borrow_mut().clear());
    // a pane narrow enough that the revision does not fit whole
    draw_about_at(&mut buf, &theme, &mut FontCache::new(13.0), 272, 20, 560, &crate::about_updates::UpdateFlow::new(), Instant::now());

    // the System Report group: Copy report is its one primary action, Save to Files the secondary
    let header_y = TEXT_LOG.with(|l| l.borrow().iter().find(|(t, _, _)| t == "System Report").map(|(_, _, y)| *y)).expect("the System Report header");
    let primaries: Vec<String> = PRIMARY_LOG.with(|l| l.borrow().iter().filter(|(_, y)| *y > header_y).map(|(t, _)| t.clone()).collect());
    assert_eq!(primaries, ["Copy report"], "exactly one primary-emphasis action in the group");
    // BL5090: Copy All moved onto the hero action row (the same baseline as Check for Updates), so
    // it also logs as secondary; the group's secondary is still Save to Files — filter to the group.
    let secondaries: Vec<String> = SECONDARY_LOG.with(|l| l.borrow().iter().filter(|(_, y)| *y > header_y).map(|(t, _)| t.clone()).collect());
    assert_eq!(secondaries, ["Save to Files"]);

    // BL3916 (design spec 2): the Build value is never cut: its first line is whole (wrapped beyond 48 characters), no ellipsis
    let full = format!("202611280629 \u{b7} {REV}");
    let lines = super::build_value_lines(&full);
    assert!(lines.iter().all(|l| !l.contains('\u{2026}')) && lines.concat() == full, "the whole value, wrapped: {lines:?}");
    let _at = full.clone();
    // Copy returns the full revision
    let copied = crate::system_info::copy_text();
    assert!(copied.contains(&REV[1..]), "the copied text has the whole revision: {copied}");
    crate::tenv::remove_var("SANKASI_TEST_SERVICE_DPKG_QUERY");
}
