//! BL1702: About shows product release, base version and build as three labelled rows read from the installed package, and the
//! processor card keeps its text inside at larger text sizes.
use crate::panels::{toggle_build_identifier, build_identifier_open, AboutItem, ABOUT_LOG};
use sankasi_toolkit::{render::Renderer, text::FontCache};
use sankasi_ui::theme::Theme;
use std::os::unix::fs::PermissionsExt;

fn draw(text_scale: f32, width: u32) -> Vec<AboutItem> {
    ABOUT_LOG.with(|l| l.borrow_mut().clear());
    crate::panels::hits::clear();
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0 * text_scale);
    let mut buf = Renderer::new(width + 304, 1100);
    buf.clear(theme.bg);
    crate::panels::draw_about_at(&mut buf, &theme, &mut font, 272, 40, width, &crate::about_updates::UpdateFlow::new(), std::time::Instant::now());
    ABOUT_LOG.with(|l| l.borrow().clone())
}

/// A dpkg-query that answers `version` (or fails when None) through the service CLI seam.
fn fake_dpkg(dir: &std::path::Path, version: Option<&str>) {
    let body = match version {
        Some(v) => format!("#!/bin/sh\nprintf '%s' '{v}'\n"),
        None => "#!/bin/sh\nexit 1\n".to_string(),
    };
    let p = dir.join("dpkg-query");
    std::fs::write(&p, body).unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    crate::tenv::set_var("SANKASI_TEST_SERVICE_DPKG_QUERY", p.to_str().unwrap());
}

/// BL4423 (design bl4423-sizes): the product release is the version beside "Sankasi OS" (the duplicate Release row is gone).
fn release(items: &[AboutItem]) -> Option<String> {
    items.iter().find_map(|i| match i { AboutItem::VersionLink(v) => Some(v.clone()), _ => None })
}

fn rows(items: &[AboutItem]) -> Vec<(String, String)> {
    rows_of(items)
}

fn rows_of(items: &[AboutItem]) -> Vec<(String, String)> {
    items.iter().filter_map(|i| match i { AboutItem::VersionRow(l, v) => Some((l.clone(), v.clone())), _ => None }).collect()
}

#[test]
fn a_package_version_splits_into_base_and_build() {
    assert_eq!(crate::system_info::split_package_version("0.1.0+202611280303"), ("0.1.0".into(), Some("202611280303".into())));
    assert_eq!(crate::system_info::split_package_version("0.1.0+202611280303.g84fad94"), ("0.1.0".into(), Some("202611280303".into())), "the git hash is not the build");
    assert_eq!(crate::system_info::split_package_version("0.2.1"), ("0.2.1".into(), None));
    assert_eq!(crate::system_info::split_package_version("+5"), ("+5".into(), None), "no release, no split");
}

/// BL4394 (desktop-review-4dec): one "Version" row visible by default; Base and Build live
/// behind the collapsed "Technical details" disclosure. The release beside the name is still
/// the copyable version link.
#[test]
fn bl1702_about_shows_one_version_row_with_technical_details_collapsed() {
    let dir = tempfile::tempdir().unwrap();
    fake_dpkg(dir.path(), Some("0.1.0+202611280303"));
    let items = draw(1.0, 640);
    let rows = rows(&items);
    // BL4733 (design loop 7): the release beside the name is the one version shown —
    // no extra "Version <release>" row repeats it underneath (BL4394's row is gone).
    assert!(rows.iter().all(|(l, _)| l != "Version"), "no duplicated Version row: {:?}", rows);
    let release = release(&items).expect("the release beside the name");
    // BL5304 (newer than BL4733): the identity line is the build summary "Sankasi OS <release> (base ..., build ...)"
    assert!(release.starts_with("Sankasi OS 0.1.0 (") && release.ends_with(')') && !release.ends_with("))"), "the product release is the installed package's: {release}");
    assert!(!release.starts_with("Sankasi OS 13 "), "not the bare distro number");
    // Technical details disclosure exists (collapsed by default)
    let build_shown = items.iter().find_map(|i| match i {
        crate::panels::AboutItem::BuildShown(s) => Some(s.clone()), _ => None,
    }).expect("the Technical details disclosure label");
    assert!(build_shown.contains("Technical details"), "disclosure label present: {}", build_shown);
    // BL5527 (newer than BL4733): the disclosure opens above the action buttons; either chevron is a disclosure
    // BL5304 (loop #73): collapsed by default again — the summary line above already carries the full identity.
    assert!(build_shown.starts_with('\u{25B8}'), "disclosure is collapsed: {}", build_shown);
    // Opening it shows the base and the build, each once; the release is not a row.
    assert!(!rows.iter().any(|(l, _)| l == "Product release"), "the release is the summary's own, not a row: {:?}", rows);
    {
        let before = build_identifier_open();
        if !before { toggle_build_identifier(); }
        let opened = draw(1.0, 640);
        let open_rows = rows_of(&opened);
        assert_eq!(open_rows.iter().map(|(l, _)| l.as_str()).collect::<Vec<_>>(), ["Base version", "Build"], "the details hold base and build: {:?}", open_rows);
        assert!(open_rows.iter().all(|(v, _)| !v.contains("0.1.0")), "the release is not repeated: {:?}", open_rows);
        let label = opened.iter().find_map(|i| match i { crate::panels::AboutItem::BuildShown(s) => Some(s.clone()), _ => None }).expect("disclosure");
        assert!(label.starts_with('\u{25BE}'), "open chevron: {}", label);
        if !before { toggle_build_identifier(); }
    }
    crate::tenv::remove_var("SANKASI_TEST_SERVICE_DPKG_QUERY");
}

/// BL4394: without a package, one "Version" row shows the OS version; build details remain
/// behind the collapsed Technical details disclosure.
#[test]
fn bl1702_without_an_installed_package_the_version_row_shows_the_os_version() {
    let dir = tempfile::tempdir().unwrap();
    fake_dpkg(dir.path(), None);
    let items = draw(1.0, 640);
    let rows = rows(&items);
    assert!(rows.iter().all(|(l, _)| l != "Version"), "BL4733: no duplicated Version row: {:?}", rows);
    let release = release(&items).expect("the release beside the name");
    // BL5304: the build summary names the image version
    assert!(release.starts_with(&format!("Sankasi OS {} (", crate::system_info::os_version())) && !release.ends_with("))"), "falls back to the image version: {release}");
    crate::tenv::remove_var("SANKASI_TEST_SERVICE_DPKG_QUERY");
}

#[test]
fn bl1702_the_processor_text_stays_12_px_inside_its_card_at_larger_text_sizes() {
    crate::system_info::set_fake_cpu_for_tests(Some(
        "Intel(R) Xeon(R) Platinum 8480+ 56-Core Processor Extended Validation Engineering Sample Edition 4.20GHz Turbo Boost Enabled",
    ));
    for (scale, width) in [(1.25f32, 640u32), (1.5, 640), (1.5, 520)] {
        let items = draw(scale, width);
        let (card, text) = items.iter().find_map(|i| match i { AboutItem::Card(c, card, text) if c == "Processor" => Some((*card, *text)), _ => None }).expect("the processor card");
        let (cx, cy, cw, ch) = card;
        let (tx, ty, tw, th) = text;
        assert!(tx >= cx + 12 && ty >= cy + 12, "scale {scale} width {width}: text starts inside the card: {text:?} in {card:?}");
        assert!(tx + tw <= cx + cw - 12, "scale {scale} width {width}: text right edge {} within {} of the card edge {}", tx + tw, 12, cx + cw);
        assert!(ty + th <= cy + ch - 12, "scale {scale} width {width}: text bottom {} within 12 px of the card bottom {}", ty + th, cy + ch);
        assert!(th > 0 && tw > 0);
    }
    crate::system_info::set_fake_cpu_for_tests(None);
}
