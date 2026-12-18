//! BL10070 (astra1217/store-removal-impact, P1): removing an app opens a 520 px solid sheet that lists the app and every package removed
//! with it in 28 px rows (13 px names, 11 px reasons, 20 px padding), says the person's own data stays (or is deleted, when chosen), and
//! will not remove a protected OS component. What is removed is exactly what the sheet listed.

use crate::confirm::{self, RowKind, View};
use crate::state::{ClickAction, StoreState, WorkerEvent};
use crate::store_core::packagekit::{FakePackageKit, PackageKitBackend, RemoveOptions};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;
use std::collections::BTreeSet;

fn gitg() -> FakePackageKit {
    let pk = FakePackageKit::new();
    pk.set_installed("gitg", "44-2");
    pk.set_removal("gitg", 2_000_000, &[("libgitg-2.0-0", 800_000), ("gitg-common", 200_000), ("libgitg-ext", 50_000)], &["libgtk-3-0"]);
    pk
}

async fn opened(pk: &FakePackageKit, pkg: &str) -> StoreState {
    let mut s = StoreState::new_for_test();
    s.open_confirm(pkg.into());
    assert_eq!(s.take_preview_request().as_deref(), Some(pkg));
    let preview = pk.simulate_remove(pkg).await.map_err(|e| e.user_message());
    s.apply_worker_event(WorkerEvent::RemovePreview { pkg: pkg.into(), result: preview });
    s
}

fn view(s: &StoreState) -> View<'_> {
    View { preview: s.remove_preview.as_ref(), preview_error: s.remove_preview_error.as_deref(), purge: s.remove_purge }
}

#[tokio::test]
async fn removing_an_app_with_dependents_cancel_then_confirm_removes_exactly_the_previewed_set() {
    let pk = gitg();
    let before: BTreeSet<String> = pk.installed_packages().keys().cloned().collect();
    // the sheet lists the app first, then each dependency with why it goes
    let mut s = opened(&pk, "gitg").await;
    let rows = confirm::rows("gitg", &view(&s));
    assert_eq!(rows.iter().map(|r| (r.name.as_str(), r.kind)).collect::<Vec<_>>(), vec![
        ("gitg", RowKind::App), ("libgitg-2.0-0", RowKind::Dependency), ("gitg-common", RowKind::Dependency), ("libgitg-ext", RowKind::Dependency),
    ]);
    assert!(rows.iter().all(|r| !r.why.is_empty()));
    assert!(confirm::blocked("gitg", &view(&s)).is_none());
    let previewed: BTreeSet<String> = rows.iter().map(|r| r.name.clone()).collect();
    // Cancel: nothing happens
    s.confirm_remove_cancel();
    assert!(s.confirm_remove.is_none() && s.removing.is_none());
    assert!(pk.operations().is_empty());
    assert_eq!(pk.installed_packages().keys().cloned().collect::<BTreeSet<_>>(), before);
    // again, and confirm
    let mut s = opened(&pk, "gitg").await;
    let shown: BTreeSet<String> = confirm::rows("gitg", &view(&s)).into_iter().map(|r| r.name).collect();
    assert_eq!(shown, previewed, "the same preview the second time");
    let ClickAction::RemoveWith { pkg, options } = s.confirm_remove_accept() else { panic!("a removal with the dependencies") };
    assert_eq!(options, RemoveOptions { autoremove: true, purge: false });
    pk.remove_with(&pkg, options, |_| {}).await.unwrap();
    let after: BTreeSet<String> = pk.installed_packages().keys().cloned().collect();
    let gone: BTreeSet<String> = before.difference(&after).cloned().collect();
    assert_eq!(gone, previewed, "what went is exactly what the sheet listed");
    assert!(after.contains("libgtk-3-0"), "the shared library stays");
}

#[tokio::test]
async fn a_removal_that_would_take_an_os_component_is_blocked() {
    let pk = FakePackageKit::new();
    pk.set_installed("oddapp", "1.0");
    pk.set_removal("oddapp", 1_000_000, &[("sankasi-session", 400_000), ("libodd1", 10_000)], &[]);
    let mut s = opened(&pk, "oddapp").await;
    let rows = confirm::rows("oddapp", &view(&s));
    assert_eq!(rows.iter().find(|r| r.name == "sankasi-session").map(|r| r.kind), Some(RowKind::Protected));
    let why = confirm::blocked("oddapp", &view(&s)).expect("blocked");
    assert!(why.contains("sankasi-session") && why.contains("part of the system"), "{why}");
    assert_eq!(s.confirm_remove_accept(), ClickAction::None, "Uninstall does nothing");
    assert_eq!(s.confirm_remove.as_deref(), Some("oddapp"), "the sheet stays open, saying why");
    assert!(s.removing.is_none() && pk.operations().is_empty());
    // a protected package asked for directly is blocked too, even before the preview
    let mut s = StoreState::new_for_test();
    s.open_confirm("systemd".into());
    assert_eq!(s.confirm_remove_accept(), ClickAction::None);
    for p in ["libc6", "linux-image-amd64", "sankasi-files", "apt"] {
        assert!(confirm::protected(p), "{p}");
    }
    assert!(!confirm::protected("gimp") && !confirm::protected("libgitg-2.0-0"));
}

#[tokio::test]
async fn the_sheet_is_520_solid_with_28_px_rows_and_says_whether_personal_data_stays() {
    let pk = gitg();
    let mut s = opened(&pk, "gitg").await;
    let g = confirm::geometry(1200, 800);
    assert_eq!(g.card.2, 520);
    assert_eq!(confirm::ROW_H, 28);
    for theme in [Theme::dark(), Theme::light()] {
        let mut buf = Renderer::new(1200, 800);
        buf.clear([255, 0, 255]);
        confirm::draw(&mut buf, &theme, &mut FontCache::new(13.0), "gitg", &view(&s));
        let px = |x: i32, y: i32| sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(y * 1200 + x) as usize]);
        let solid = if theme.dark { [0x28, 0x28, 0x2A] } else { [0xF5, 0xF5, 0xF7] };
        assert_eq!(px(g.card.0 + 8, g.card.1 + g.card.3 / 2), solid, "dark {}: a solid sheet", theme.dark);
        assert_eq!(px(g.card.0 + g.card.2 - 8, g.card.1 + 30), solid);
    }
    // kept data is said; choosing to delete it changes the line and the button
    let mut buf = Renderer::new(1200, 800);
    confirm::draw(&mut buf, &Theme::dark(), &mut FontCache::new(13.0), "gitg", &view(&s));
    s.toggle_remove_purge();
    assert!(s.remove_purge);
    let mut buf2 = Renderer::new(1200, 800);
    confirm::draw(&mut buf2, &Theme::dark(), &mut FontCache::new(13.0), "gitg", &view(&s));
    assert_ne!(buf.pixels(), buf2.pixels(), "the data line and the button change with the choice");
    let ClickAction::RemoveWith { options, .. } = s.confirm_remove_accept() else { panic!() };
    assert!(options.purge && options.autoremove);
}
