//! Fixture metadata through real install controls, modal pixels and backend actions.
use super::*;
use crate::state::{ClickAction, InstallState, Tab, TxOp, WorkerEvent};
use crate::store_core::{
    appstream::parse_appstream_xml,
    catalog::Catalog,
    packagekit::{FakePackageKit, PackageKitBackend},
};

fn fixture() -> StoreState {
    let apps =
        parse_appstream_xml(include_str!("../tests/fixtures/bl570-permissions.xml")).unwrap();
    let mut state = StoreState::new_for_test();
    state.catalog = Catalog::new(apps);
    state.selected_app = state.catalog.find_by_package("permission-fixture").cloned();
    state.active_tab = Tab::AppPage;
    state
        .odrs_cache
        .seed_offline("org.sankasi.PermissionFixture", "fixture");
    state
}
fn mid(r: (i32, i32, i32, i32)) -> (i32, i32) {
    (r.0 + r.2 / 2, r.1 + r.3 / 2)
}
fn click(s: &mut StoreState, r: (i32, i32, i32, i32)) -> ClickAction {
    let (x, y) = mid(r);
    s.handle_click(x, y, 1200)
}
fn begin(s: &mut StoreState) {
    assert_eq!(
        click(s, browse_model::page_button_rect(1200)),
        ClickAction::Redraw
    );
    assert!(s.permissions_active());
    assert!(s.installing.is_none());
}

#[tokio::test]
async fn bl570_fixture_review_cancel_and_confirm_control_the_real_install_action() {
    let mut s = fixture();
    let pk = FakePackageKit::new();
    pk.add_available("permission-fixture", "1.0");
    begin(&mut s);
    let InstallState::PermissionsReview {
        app_id,
        permissions,
    } = &s.install_state
    else {
        panic!()
    };
    assert_eq!(app_id, "permission-fixture");
    assert_eq!(permissions, &["network", "camera", "filesystem"]);
    assert!(pk.polkit_prompts().is_empty());
    let g = permissions::geometry(1200, 720, 3);
    // Background controls/text cannot change tabs, replace the package or start work.
    assert_eq!(s.handle_click(40, 140, 1200), ClickAction::Redraw);
    assert!(!s.handle_text("another package"));
    assert_eq!(s.active_tab, Tab::AppPage);
    assert_eq!(click(&mut s, g.cancel), ClickAction::Redraw);
    assert!(!s.permissions_active());
    assert!(s.installing.is_none());
    assert!(pk.polkit_prompts().is_empty());
    assert!(pk.installed_packages().is_empty());
    assert_eq!(s.permissions_accept(), ClickAction::None);
    begin(&mut s);
    s.handle_key(1);
    assert!(!s.permissions_active(), "Escape cancels");
    begin(&mut s);
    // A catalog/page change cannot retarget an already displayed review.
    s.selected_app = None;
    let action = click(&mut s, g.install);
    assert_eq!(action, ClickAction::Install("permission-fixture".into()));
    if let ClickAction::Install(pkg) = action {
        pk.install(&pkg, |_| {}).await.unwrap();
    }
    assert_eq!(pk.polkit_prompts().len(), 1);
    assert!(pk.installed_packages().contains_key("permission-fixture"));
    assert_eq!(
        s.permissions_accept(),
        ClickAction::None,
        "one acceptance produces one action"
    );
    s.apply_worker_event(WorkerEvent::Done {
        op: TxOp::Install,
        pkg: "permission-fixture".into(),
        result: Ok(()),
    });
    assert!(s.installing.is_none());
}

#[test]
fn bl570_all_catalog_entry_points_require_the_same_review() {
    for entry in ["page", "featured", "grid", "search", "command"] {
        let mut s = fixture();
        if entry == "command" {
            assert_eq!(
                s.request_install_package("permission-fixture"),
                ClickAction::Redraw
            );
            assert!(s.permissions_active());
            continue;
        }
        let r = match entry {
            "page" => browse_model::page_button_rect(1200),
            "featured" => {
                s.active_tab = Tab::Browse;
                browse_model::featured_button_rect_w(1200)
            }
            "grid" => {
                s.active_tab = Tab::Browse;
                s.discover_all = true;
                browse_model::button_rect_t(0, 1200, s.grid_top())
            }
            _ => {
                s.active_tab = Tab::Browse;
                s.search_query = "Permission Fixture".into();
                assert_eq!(s.search_rows()[0].package_name, "permission-fixture");
                let mw = 1200 - installed_apps::SIDEBAR_W - 60;
                (
                    installed_apps::SIDEBAR_W + 30 + mw - 96,
                    installed_apps::RES_START_Y + 14,
                    80,
                    28,
                )
            }
        };
        assert_eq!(click(&mut s, r), ClickAction::Redraw, "{entry}");
        assert!(s.permissions_active(), "{entry} bypassed the review");
        assert!(s.installing.is_none());
    }
}

#[test]
fn bl570_modal_pixels_show_each_permission_and_focus_excludes_background() {
    let mut s = fixture();
    begin(&mut s);
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1.0, 1.25, 2.0] {
            let mut frame = Renderer::new_scaled_f(1200, 720, scale);
            let mut font = FontCache::new(13.0);
            draw_frame(&mut frame, &theme, &mut font, &s);
            let g = permissions::geometry(1200, 720, 3);
            for (i, line) in [
                "Network - access the internet",
                "Camera - capture photos or video",
                "Filesystem - read or write files",
            ]
            .iter()
            .enumerate()
            {
                let y = g.card.1 + 104 + i as i32 * 26;
                let mut expected = Renderer::new_scaled_f(1200, 720, scale);
                expected.clear(sankasi_toolkit::controls::raised(&theme));
                let baseline = y + font.ascent().round() as i32;
                sankasi_toolkit::text::draw_text_baseline(
                    &mut expected,
                    &mut font,
                    g.card.0 + 24,
                    baseline,
                    line,
                    theme.fg,
                );
                let stride = frame.size_px().0 as usize;
                let mut ink = 0;
                for py in frame.px(y)..frame.px(y + 20) {
                    for px in frame.px(g.card.0 + 24)..frame.px(g.card.0 + g.card.2 - 24) {
                        let p = py as usize * stride + px as usize;
                        assert_eq!(frame.pixels()[p], expected.pixels()[p], "{line}, {scale}x");
                        ink += usize::from(
                            expected.pixels()[p]
                                != sankasi_toolkit::render::rgb_to_u32(
                                    sankasi_toolkit::controls::raised(&theme),
                                ),
                        );
                    }
                }
                assert!(ink > 50, "must compare actual glyphs");
            }
            if scale == 1.0 {
                let dir = std::path::PathBuf::from(format!("/tmp/bl570-{}", std::process::id()));
                std::fs::create_dir_all(&dir).unwrap();
                let name = if theme.bg == Theme::dark().bg {
                    "dark"
                } else {
                    "light"
                };
                let mut encoder = png::Encoder::new(
                    std::fs::File::create(dir.join(format!("permissions-{name}.png"))).unwrap(),
                    1200,
                    720,
                );
                encoder.set_color(png::ColorType::Rgb);
                encoder.set_depth(png::BitDepth::Eight);
                let rgb: Vec<u8> = frame
                    .pixels()
                    .iter()
                    .flat_map(|p| {
                        [
                            ((p >> 16) & 255) as u8,
                            ((p >> 8) & 255) as u8,
                            (p & 255) as u8,
                        ]
                    })
                    .collect();
                encoder
                    .write_header()
                    .unwrap()
                    .write_image_data(&rgb)
                    .unwrap();
                println!("BL570 evidence: {}", dir.display());
            }
        }
    }
    let items = focusnav::items(&s, 1200);
    assert!(items.iter().all(|i| i.key.starts_with("permission")));
    assert_eq!(items.iter().filter(|i| i.enabled).count(), 2);
    assert!(items
        .iter()
        .any(|i| i.name == "Camera - capture photos or video"));
}

#[test]
fn bl570_flatpak_waits_for_metadata_and_cancel_ignores_late_replies() {
    let mut s = fixture();
    let mut app = s.selected_app.clone().unwrap();
    app.source = store_core::AppSource::Flatpak;
    app.permissions.clear();
    s.catalog = Catalog::new(vec![app.clone()]);
    assert_eq!(s.request_install(&app), ClickAction::Redraw);
    assert!(s.permissions_loading);
    assert_eq!(s.take_permissions_request(), Some(app.package_name.clone()));
    assert!(s.take_permissions_request().is_none());
    assert_eq!(s.permissions_accept(), ClickAction::None);
    assert_eq!(
        focusnav::items(&s, 1200)
            .iter()
            .filter(|i| i.enabled)
            .count(),
        1
    );
    s.apply_worker_event(WorkerEvent::Permissions {
        pkg: "other-app".into(),
        lines: vec!["Camera".into()],
    });
    assert!(s.permissions_loading);
    s.apply_worker_event(WorkerEvent::Permissions {
        pkg: app.package_name.clone(),
        lines: vec!["Network access".into(), "Filesystem: home".into()],
    });
    assert!(!s.permissions_loading);
    assert_eq!(s.permissions_review.as_ref().unwrap().len(), 2);
    s.permissions_cancel();
    s.apply_worker_event(WorkerEvent::Permissions {
        pkg: app.package_name,
        lines: vec!["Camera".into()],
    });
    assert!(!s.permissions_active());
    assert!(s.installing.is_none());
}

#[test]
fn bl570_long_metadata_pages_and_remains_cancellable_in_small_windows() {
    let mut s = fixture();
    let mut app = s.selected_app.clone().unwrap();
    app.permissions = (0..30).map(|i| format!("custom-access-{i}")).collect();
    s.request_install(&app);
    let mut frame = Renderer::new(640, 420);
    permissions::draw(&mut frame, &Theme::light(), &mut FontCache::new(13.0), &s);
    let g = permissions::geometry(640, 420, 30);
    assert!(g.card.0 >= 0 && g.card.1 >= 0);
    assert!(g.install.1 + g.install.3 <= 420);
    let (x, y) = mid(g.next);
    s.handle_click(x, y, 640);
    assert_eq!(s.permissions_scroll, g.rows);
    for _ in 0..50 {
        s.handle_key(108);
    }
    assert_eq!(s.permissions_scroll, 29);
    let (x, y) = mid(g.cancel);
    s.handle_click(x, y, 640);
    assert!(!s.permissions_active());
    assert!(s.installing.is_none());
}

#[test]
fn bl570_keyboard_focus_cancel_and_install_match_the_painted_buttons() {
    let mut s = fixture();
    begin(&mut s);
    let mut focus = focusnav::StoreFocus::new();
    focus.sync(&s, 1200);
    let mods = sankasi_toolkit::window::Modifiers::default();
    focus.key(sankasi_toolkit::focus::KEY_TAB, &mods);
    let focusnav::Outcome::Click(x, y) = focus.key(sankasi_toolkit::focus::KEY_ENTER, &mods) else {
        panic!("Tab/Enter must activate Cancel");
    };
    assert_eq!(s.handle_click(x, y, 1200), ClickAction::Redraw);
    assert!(!s.permissions_active());
    assert!(s.installing.is_none());
    begin(&mut s);
    // Match a resized renderer before rebuilding its focus map (as the loop does).
    s.permissions_height.set(420);
    focus.sync(&s, 1200);
    assert!(focus.fm.focus_key("permissions-install"));
    let focusnav::Outcome::Click(x, y) = focus.key(sankasi_toolkit::focus::KEY_SPACE, &mods) else {
        panic!()
    };
    assert_eq!(
        s.handle_click(x, y, 1200),
        ClickAction::Install("permission-fixture".into())
    );
}

#[tokio::test]
async fn bl570_approved_flatpak_keeps_its_backend_when_catalog_changes() {
    use crate::store_core::flatpak::{FakeFlatpak, FlatpakBackend};
    let mut s = fixture();
    let mut app = s.selected_app.clone().unwrap();
    app.source = store_core::AppSource::Flatpak;
    s.catalog = Catalog::new(vec![app.clone()]);
    s.flatpak_perms
        .insert(app.package_name.clone(), vec!["Network access".into()]);
    let fp = FakeFlatpak::new();
    fp.add_available(&app.package_name, "1.0");
    assert_eq!(s.request_install(&app), ClickAction::Redraw);
    assert!(!s.permissions_loading);
    assert!(fp.operations().is_empty());
    s.catalog = Catalog::new(vec![]);
    let ClickAction::Install(pkg) = s.permissions_accept() else {
        panic!()
    };
    assert_eq!(pkg, app.package_name);
    assert!(
        s.is_flatpak_id(&pkg),
        "approval retains the reviewed backend"
    );
    fp.install(&pkg, |_| {}).await.unwrap();
    assert!(fp.installed_apps().contains_key(&pkg));
}
