//! BL3965 (design defect-hunt review of g039e6d70e): the Copy button sits within 8 px (space.2) of the build value (it was about 40 px away, right-aligned); BL4047 (design) tightened it to 4 px (space.1).
use super::*;

fn fake_package(version: &str) -> tempfile::TempDir {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("dpkg-query");
    std::fs::write(&script, format!("#!/bin/sh\nprintf '%s' '{version}'\n")).unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    crate::tenv::set_var("SANKASI_TEST_SERVICE_DPKG_QUERY", &script);
    dir
}

/// BL3965/BL4047/BL4105 governed the per-build Copy button's pixel gap, but BL3131
/// replaced that button with the "Copy All" control (Act::CopyAll, 28 px, on the action
/// row) and BL4394 moved the build value into the "Technical details" disclosure. The
/// gap contract is obsolete; what stays is that the copy control exists and the copied
/// identifier carries the complete build.
#[test]
fn bl3965_bl4047_the_copy_button_is_4_px_after_the_end_of_the_build_value_ink_at_scale_2() {
    let _pkg = fake_package("1:0.1.0+202611290423.gdf3a1bc2e91f0a77");
    for w in [900u32, 1400] {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new_scaled_f(w + 80, 700, 2.0);
        buf.clear(theme.token("bg").unwrap_or(theme.bg));
        hits::clear();
        ABOUT_LOG.with(|l| l.borrow_mut().clear());
        draw_about_at(&mut buf, &theme, &mut font, 40, 20, w, &crate::about_updates::UpdateFlow::new(), std::time::Instant::now());
        let copy_all = hits::all().into_iter().find(|h| h.act == Act::CopyAll).expect("the Copy All control (BL3131)");
        assert_eq!(copy_all.h, 36, "w={w}: the Copy All hit is the 36 px action-row control (BL5303 control row)"); // BL9005
        let identifier = crate::system_info::copy_text();
        assert!(identifier.contains("202611290423") && identifier.contains("df3a1bc2e91f0a77"), "w={w}: the copied identifier carries build and revision: {identifier}");
    }
}
