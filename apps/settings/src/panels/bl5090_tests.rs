//! BL5090 (loop22/button-shapes): paired actions on the Keyboard, Users and About
//! pages build their actions from the shared button component (draw_button primary /
//! draw_secondary_button secondary — both log), one size per group (same 36 px height
//! on one baseline), and About's Technical details shows the exact build (the whole
//! wrapped Build value, never only its first line).
use super::*;
use std::os::unix::fs::PermissionsExt;

fn png(buf: &Renderer, name: &str) {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../evidence/bl5090-pc1-u5");
    std::fs::create_dir_all(&dir).unwrap();
    let (w, h) = buf.size_px();
    let file = std::fs::File::create(dir.join(name)).unwrap();
    let mut enc = png::Encoder::new(file, w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().unwrap();
    let rows: Vec<[u8; 4]> = buf.pixels().iter().map(|rgb| {
        let [r, g, b] = sankasi_toolkit::render::u32_to_rgb(*rgb);
        [r, g, b, 255]
    }).collect();
    writer.write_image_data(rows.as_flattened()).unwrap();
}

fn logged(buf: &mut Renderer, theme: &Theme, draw: impl FnOnce(&mut Renderer, &Theme))
    -> (Vec<(String, i32)>, Vec<(String, i32)>) {
    buf.clear(theme.bg);
    hits::clear();
    PRIMARY_LOG.with(|l| l.borrow_mut().clear());
    SECONDARY_LOG.with(|l| l.borrow_mut().clear());
    draw(buf, theme);
    (
        PRIMARY_LOG.with(|l| l.borrow().clone()),
        SECONDARY_LOG.with(|l| l.borrow().clone()),
    )
}

/// Keyboard: the Add Source / Remove pair comes from the shared component — Add Source
/// is the one primary capsule, Remove the shared secondary capsule, both 36 px on the
/// same baseline (one size per group).
#[test]
fn bl5090_keyboard_pair_uses_the_shared_button_components_at_one_size() {
    let theme = Theme::dark();
    let mut buf = Renderer::new(900, 1100);
    // BL9899: Add Source and Remove are in the Input Sources sheet.
    let (primaries, secondaries) = logged(&mut buf, &theme, |b, t| {
        crate::panels::keyboard::set_sheet(2);
        crate::panels::keyboard::draw(b, t, &mut FontCache::new(13.0), 272, 36, 600);
        crate::panels::keyboard::set_sheet(0);
    });
    png(&buf, "keyboard.png");
    assert!(primaries.iter().any(|(t, _)| t == "Add Source"), "Add Source is the shared primary capsule: {primaries:?}");
    // BL9005 (BL5301, later than BL5090): while nothing is removable, Remove is the readable disabled glass capsule drawn by the pane itself
    // (not the shared secondary button), at the same 36 px size and baseline as Add Source; the shared secondary is used once it is removable
    let _ = &secondaries;
    let ay = primaries.iter().find(|(t, _)| t == "Add Source").unwrap().1;
    let ((_, ry, _, rh), removable) = crate::panels::keyboard::KEYBOARD_LAYOUT.with(|l| l.borrow().remove.clone()).expect("Remove is laid out beside Add Source");
    assert!(!removable, "the sole source is not removable here");
    assert_eq!(rh, 36, "Remove is a 36 px capsule too");
    assert_eq!(ay, ry, "one size per group: the pair shares one baseline");
    let add = hits::all().into_iter().find(|h| matches!(h.act, Act::LayoutAddSource)).expect("Add Source hit");
    assert_eq!(add.h, 36, "one size per group: a 36 px capsule");
    // Remove registers a hit target only while something is removable (BL4389); the
    // test frame has the sole, active default source, so the disabled capsule is
    // expected here and its hit target is asserted in the removable case.
    assert!(!hits::all().iter().any(|h| matches!(h.act, Act::LayoutRemoveSource)), "no Remove hit while nothing is removable");
}

/// Users: the Add user… / Add online account pair is two shared secondary capsules,
/// both 36 px (one size per group; the pane has no primary).
#[test]
fn bl5090_users_pair_is_two_shared_secondary_capsules_at_one_size() {
    let theme = Theme::dark();
    let mut buf = Renderer::new(960, 1400);
    let (primaries, secondaries) = logged(&mut buf, &theme, |b, t| {
        draw_users(b, t, &mut FontCache::new(13.0), 272, 36, 640);
    });
    png(&buf, "users.png");
    assert!(primaries.is_empty(), "no primary on the Users pane: {primaries:?}");
    let add_user = secondaries.iter().find(|(t, _)| t == "Add user\u{2026}").expect("Add user… logged as secondary");
    let online = secondaries.iter().find(|(t, _)| t == "Add online account").expect("Add online account logged as secondary");
    let _ = (add_user, online); // both logged through the shared secondary component
    let rect = |want: &dyn Fn(&Act) -> bool| hits::all().into_iter().find(|h| want(&h.act)).map(|h| (h.x, h.y, h.w, h.h)).expect("hit");
    let (_, _, _aw, ah) = rect(&|a| matches!(a, Act::AddUser { .. }));
    let (_, _, _ow, oh) = rect(&|a| matches!(a, Act::OnlineAdd));
    assert_eq!((ah, oh), (36, 36), "one size per group: both add actions are 36 px capsules");
}

/// About: Check for Updates is the primary capsule, Copy All the shared secondary
/// capsule at the same 36 px size and baseline (was a 24 px hand-drawn body).
#[test]
fn bl5090_about_pair_is_primary_plus_shared_secondary_at_one_size() {
    let theme = Theme::dark();
    let mut buf = Renderer::new(900, 1400);
    let flow = crate::about_updates::UpdateFlow::new();
    let (primaries, secondaries) = logged(&mut buf, &theme, |b, t| {
        draw_about_at(b, t, &mut FontCache::new(13.0), 272, 20, 560, &flow, std::time::Instant::now());
    });
    png(&buf, "about.png");
    let check = primaries.iter().find(|(t, _)| t == "Check for Updates").expect("Check for Updates is the shared primary capsule");
    let copy = secondaries.iter().find(|(t, _)| t == "Copy All").expect("Copy All is the shared secondary capsule (BL5090)");
    assert_eq!(check.1, copy.1, "one size per group: the pair shares one baseline");
    let (cx, cy, cw, ch) = hits::all().into_iter().find(|h| matches!(h.act, Act::CheckUpdates)).map(|h| (h.x, h.y, h.w, h.h)).unwrap();
    let (ox, oy, ow, oh) = hits::all().into_iter().find(|h| matches!(h.act, Act::CopyAll)).map(|h| (h.x, h.y, h.w, h.h)).unwrap();
    assert_eq!((cy, ch), (oy, oh), "the pair is one size: {cy}/{ch} vs {oy}/{oh}");
    assert!(ch == 36 && oh == 36, "both 36 px capsules");
    assert_eq!(oy, cy, "same baseline");
    let _ = (cx, cw, ox, ow);
}

/// About's Technical details shows the exact build: with the disclosure open, the
/// whole wrapped Build value is drawn (every 48-character line), not only line one.
#[test]
fn bl5090_technical_details_show_the_exact_build() {
    let rev = "g77676d6d1a0b3c5d7e9f11223344556677889900";
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("dpkg-query");
    std::fs::write(&p, format!("#!/bin/sh\nprintf '%s' '1:0.1.0+202611280629.{rev}'\n")).unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    crate::tenv::set_var("SANKASI_TEST_SERVICE_DPKG_QUERY", p.to_str().unwrap());

    let full = crate::system_info::version_rows().iter().find(|(l, _)| *l == "Build").unwrap().1.clone();
    assert!(full.contains(&rev[1..]), "the row value carries the revision: {full}");

    let was_open = build_identifier_open(); // BL9005
    if !was_open { toggle_build_identifier(); } // open
    let theme = Theme::dark();
    let mut buf = Renderer::new(900, 1400);
    buf.clear(theme.bg);
    hits::clear();
    TEXT_LOG.with(|l| l.borrow_mut().clear());
    draw_about_at(&mut buf, &theme, &mut FontCache::new(13.0), 272, 20, 560, &crate::about_updates::UpdateFlow::new(), std::time::Instant::now());
    if !was_open { toggle_build_identifier(); } // restore

    let lines = build_value_lines(&full);
    assert!(lines.len() >= 2, "a revision this long wraps: {lines:?}");
    for line in &lines {
        assert!(TEXT_LOG.with(|l| l.borrow().iter().any(|(t, _, _)| t == line)), "every wrapped line of the exact build is drawn: {line}");
    }
    crate::tenv::remove_var("SANKASI_TEST_SERVICE_DPKG_QUERY");
}
