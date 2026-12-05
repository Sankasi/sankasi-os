//! BL2398: the About Build row shows the whole build timestamp (never cut, whatever the width: only the revision after it gives way) and
//! the Copy button says what it copies ("Copy full version": release, base, build and revision, which is what lands on the clipboard).
use super::*;

/// A fake `dpkg-query` that reports the installed package version, as the other About tests do.
fn fake_package(version: &str) -> tempfile::TempDir {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("dpkg-query");
    std::fs::write(&script, format!("#!/bin/sh\nprintf '%s' '{version}'\n")).unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    crate::tenv::set_var("SANKASI_TEST_SERVICE_DPKG_QUERY", &script);
    dir
}

fn log() -> Vec<AboutItem> {
    ABOUT_LOG.with(|l| l.borrow().clone())
}

fn render(w: u32) {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(w + 80, 700);
    buf.clear(theme.token("bg").unwrap_or(theme.bg));
    hits::clear();
    ABOUT_LOG.with(|l| l.borrow_mut().clear());
    draw_about_at(&mut buf, &theme, &mut font, 40, 20, w, &crate::about_updates::UpdateFlow::new(), std::time::Instant::now());
}

#[test]
fn bl2398_about_shows_the_full_timestamp_and_the_copy_button_names_what_it_copies() {
    let _pkg = fake_package("1:0.1.0+202611290423.gdf3a1bc2e91f0a77");
    // wide (a 1920 x 1080 Settings window gives the pane more than this) and narrow
    for w in [1400u32, 900, 640, 360] {
        render(w);
        let items = log();
        let shown = items.iter().find_map(|i| if let AboutItem::BuildShown(s) = i { Some(s.clone()) } else { None }).expect("the Build row");
        assert!(shown.starts_with(if w >= 640 { "202611290423" } else { "2026" }), "w={w}: the timestamp leads: {shown:?}");
        if w >= 640 {
            let stamp_end = shown.find(" \u{b7} ").unwrap_or(shown.len());
            assert_eq!(&shown[..stamp_end], "202611290423", "w={w}: the timestamp is whole: {shown:?}");
        }
        if w >= 900 {
            assert_eq!(shown, "202611290423 \u{b7} gdf3a1bc2e91f0a77", "w={w}: room for everything: no ellipsis, no clipping");
        }
        let (label, (bx, by, bw, bh)) = items.iter().find_map(|i| if let AboutItem::CopyButton(l, r) = i { Some((l.clone(), *r)) } else { None }).expect("the Copy button");
        // the whole scope in the label when the row holds the timestamp and the button; a pane too narrow for both keeps the timestamp and
        // says the scope in the tooltip
        if w >= 640 {
            assert_eq!(label, "Copy full version", "w={w}");
        } else {
            assert_eq!(label, "Copy", "w={w}");
            let b = hits::all().into_iter().find(|h| h.act == Act::CopyBuildId).unwrap();
            assert_eq!(hits::tooltip_at(b.x + 4, b.y + 4).as_deref(), Some("Copy full version"), "w={w}: the tooltip names the scope");
        }
        assert!(bx + bw <= 40 + w as i32, "w={w}: the button ({bx}+{bw}) stays inside the pane");
        assert_eq!(bh, 24);
        let _ = by;
    }
    // what it copies is the full version line: release, base, build and revision
    render(900);
    let text = crate::system_info::copy_text();
    assert!(text.contains("0.1.0") && text.contains("202611290423") && text.contains("df3a1bc2e91f0a77"), "{text}");
}
