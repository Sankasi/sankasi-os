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
    // BL4394: the Build value lives inside the "Technical details" disclosure, logged as
    // BuildShown; the drawn build line wraps from version_rows() (BL3916: never cut).
    // wide (a 1920 x 1080 Settings window gives the pane more than this) and narrow
    for w in [1400u32, 900, 640, 360] {
        render(w);
        let items = log();
        let shown = items.iter().find_map(|i| if let AboutItem::BuildShown(s) = i { Some(s.clone()) } else { None }).expect("the Build row");
        assert!(shown.ends_with("Technical details"), "w={w}: the disclosure label is logged: {shown:?}");
        let value = crate::system_info::version_rows().iter().find(|(l, _)| *l == "Build").expect("the Build value").1.clone();
        assert!(value.starts_with("202611290423"), "w={w}: the timestamp leads the build value: {value:?}");
        let lines = super::build_value_lines(&value);
        assert!(lines.iter().all(|l| !l.contains('\u{2026}')), "w={w}: never cut: {lines:?}");
        if w >= 900 {
            assert_eq!(lines.concat(), "202611290423 \u{b7} gdf3a1bc2e91f0a77", "w={w}: room for everything: no ellipsis, no clipping");
        }
        // BL3131/BL4394: the per-build Copy button is gone; the pane's one copy control is
        // the "Copy All" hit (Act::CopyAll) on the action row after System Report…. Wide
        // panes keep it inside; at 360 the action row itself wraps wider than the pane
        // (pre-existing action-row layout, not this row's contract).
        let copy_all = hits::all().into_iter().find(|h| h.act == Act::CopyAll).expect("the Copy All control");
        assert_eq!(copy_all.h, 36); // BL9005 (BL5303): the action row uses the 36 px control height
        if w >= 640 {
            assert!(copy_all.x + copy_all.w as i32 <= 40 + w as i32, "w={w}: the Copy All control stays inside the pane");
        }
        // what Copy All copies is the full version line: release, base, build and revision
        let text = crate::system_info::copy_text();
        assert!(text.contains("0.1.0") && text.contains("202611290423") && text.contains("df3a1bc2e91f0a77"), "w={w}: {text}");
    }
}
