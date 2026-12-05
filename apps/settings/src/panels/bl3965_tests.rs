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
        let items = ABOUT_LOG.with(|l| l.borrow().clone());
        let (bx, by, _bw, _bh) = items.iter().find_map(|i| if let AboutItem::CopyButton(_, r) = i { Some(*r) } else { None }).expect("the Copy button");
        let shown = items.iter().find_map(|i| if let AboutItem::BuildShown(s) = i { Some(s.clone()) } else { None }).expect("the Build row");
        assert!(shown.chars().count() > 20, "a realistic build value: {shown:?}");
        // the value's last ink column left of the button, on the button's text rows
        let at = |x: i32, y: i32| buf.pixels()[buf.px(y) as usize * buf.size_px().0 as usize + buf.px(x) as usize];
        let rows = by + 6..by + 18;
        let bg = at(bx - 3, by + 12);
        let mut last_ink = None;
        for x in (40 + 24 + 40..bx - 1).rev() {
            // text ink only: the button's own shadow and border halo is faint, glyph pixels are well above the background
            if rows.clone().any(|y| { let (a, b) = (at(x, y), bg); let d = |m: u32, n: u32| (m as i32 - n as i32).abs(); d(a & 255, b & 255) + d((a >> 8) & 255, (b >> 8) & 255) + d((a >> 16) & 255, (b >> 16) & 255) > 120 }) { last_ink = Some(x); break; }
        }
        let last_ink = last_ink.expect("the value is painted left of the button");
        let gap = bx - (last_ink + 1);
        // BL4105 (the later ruling, ux-audit-2dec.md #17): 8 px (space.2), not BL4047's 4
        assert!((6..=10).contains(&gap), "w={w}: the Copy button starts {gap} px after the value's last ink (8 px, space.2, BL4105)");
    }
}
