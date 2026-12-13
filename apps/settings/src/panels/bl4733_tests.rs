//! BL4733 (design loop 7, core-settings-clarity): each label describes its state or action.
//!
//! 1. Wallpaper: the placement control group is named "Placement" ("Fit" read as a mode
//!    while Fill was selected).
//! 2. Wallpaper: the highlighted collection tab, the grid and the section headings agree —
//!    without an explicit choice the grid follows the applied wallpaper's collection.
//! 3. Display: the rotation explanation sits directly under the Orientation row.
//! 4. Power: battery telemetry the firmware does not report reads "Not reported", not 0/Unknown.
//! 5. About: the version is shown once; the hero row has no second System Report button.
use super::*;
use crate::wallpaper_pane as wp;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

fn fixture() -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("bl4733-{}-{:?}", std::process::id(), std::thread::current().id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("backgrounds")).unwrap();
    crate::tenv::set_var("HOME", &dir);
    crate::tenv::set_var("XDG_CONFIG_HOME", dir.join("config"));
    crate::tenv::set_var("XDG_DATA_HOME", &dir);
    crate::tenv::set_var("SANKASI_WALLPAPER_DIR", &dir);
    for name in ["dynamic-dusk.png", "sk-dusk-dark.png", "backgrounds/photo-beach.png"] {
        image::RgbImage::from_fn(64, 36, |x, y| image::Rgb([40 + x as u8, 90 + y as u8, 160])).save(dir.join(name)).unwrap();
    }
    crate::system_info::set_wallpaper("sk-dusk-dark.png").unwrap();
    wp::set_page_override(None);
    dir
}

/// 1+2: the placement group is "Placement" and, with no explicit tab choice, the grid shows
/// the applied wallpaper's collection (tab, heading and tiles agree).
#[test]
fn bl4733_placement_label_and_grid_follow_the_applied_collection() {
    let dir = fixture();
    let entries = wp::entries_in(&[dir.clone()], None);
    let theme = Theme::dark();
    wp::set_selected_group(None);
    let mut buf = Renderer::new_scaled_f(900, 1000, 1.0);
    let mut font = FontCache::new(13.0);
    buf.clear(theme.bg);
    hits::clear();
    wallpaper::draw_content(&mut buf, &theme, &mut font, 272, 40, 596, 0, "", &entries);
    // 1: the group label above the Fill/Fit/Stretch/Centre options names placement
    let labels = crate::panels::TEXT_LOG.with(|l| l.borrow().clone());
    assert!(labels.iter().any(|(t, _, _)| t == "Placement"), "the placement group is labelled Placement: {:?}", labels.iter().map(|(t, _, _)| t).collect::<Vec<_>>());
    assert!(!labels.iter().any(|(t, _, _)| t == "Fit" && t.len() == 3), "no bare Fit group label");
    // 2: no explicit choice -> the grid follows the applied wallpaper (Sankasi), not Dynamic
    let tiles: Vec<_> = hits::all().into_iter().filter_map(|h| match h.act { Act::Wallpaper(f) => entries.iter().find(|e| e.file == f), _ => None }).collect();
    assert!(!tiles.is_empty() && tiles.iter().all(|e| wp::group_index(e.group) == wp::group_index(wp::Group::Sankasi)),
        "the grid follows the applied wallpaper's collection, got {:?}", tiles.iter().map(|e| e.group).collect::<Vec<_>>());
    wp::set_selected_group(None);
    std::fs::remove_dir_all(dir).unwrap();
}

/// 3: the rotation explanation lies inside the group, under the LAST row of the
/// card — never on the Refresh Rate row's slot (BL4788: with rates reported the
/// helper and the Refresh Rate row shared the same y and drew over each other).
#[test]
fn bl4733_the_rotation_explanation_sits_with_the_orientation_row() {
    crate::desktop_config::with_live_heads_for_test(vec![crate::wlr_outputs::WlrHead {
        name: "BL4733-DP".into(), width: 1920, height: 1080, refresh_hz: 60, scale: 1.0,
        enabled: true, position: (0, 0), transform: wayland_client::protocol::wl_output::Transform::Normal,
    }], || {
        DISPLAY_LOG.with(|l| l.borrow_mut().clear());
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(1280, 1600);
        buf.clear(theme.bg);
        hits::clear();
        draw_display(&mut buf, &theme, &mut font, 260, 20, 700);
        let items = DISPLAY_LOG.with(|l| l.borrow().clone());
        let group = items.iter().find_map(|i| match i { DisplayItem::Group(x, y, w, h) => Some((*x, *y, *w, *h)), _ => None }).expect("the settings group");
        let lines: Vec<_> = items.iter().filter_map(|i| match i { DisplayItem::HelperLine(x, y, _, _, t) => Some((*x, *y, t.clone())), _ => None }).collect();
        assert!(!lines.is_empty());
        // the row pitch is DISPLAY_ROW_H + DISPLAY_ROW_GAP; the last row of the card
        // (Refresh Rate when rates are reported) is the one the helper must clear.
        let pitch = DISPLAY_ROW_H + DISPLAY_ROW_GAP;
        let (gx, gy, _, gh) = group;
        let last_row_top = gy + DISPLAY_CARD_PAD + pitch; // BL9005 (BL5180): Orientation + Refresh Rate are the card's two rows
        for (x, y, t) in &lines {
            assert!(*y >= last_row_top + DISPLAY_ROW_H,
                "the explanation {:?} sits under the last row (y={y}, last row spans {}..{}), never on the Refresh Rate row", t, last_row_top, last_row_top + DISPLAY_ROW_H);
            assert!(*y + font.line_height().ceil() as i32 <= gy + gh, "the explanation stays inside the group card");
            assert!(*x >= gx);
        }
    });
}

/// 4: a firmware that reports no cycles and no last-full-charge shows "Not reported",
/// never a measured 0 or Unknown.
#[test]
fn bl4733_unreported_battery_telemetry_reads_not_reported() {
    let pm = crate::power::FakePowerManager::new().with_battery(crate::power::BatteryState {
        present: true, percent: 72, charging: false, time_remaining: Some("3h 10m".into()),
    });
    crate::power::install_fake_power(pm);
    crate::power::install_fake_battery_health(crate::power::BatteryHealth {
        present: true, design_capacity_uwh: 60_000_000, full_charge_capacity_uwh: 60_000_000,
        health_percent: 100, cycle_count: 0, last_full_charge_epoch: None,
    });
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(500, 1000);
    buf.clear(theme.bg);
    draw_power_for_test(&mut buf, &theme, &mut font, 20, 20, 460);
    let texts: Vec<String> = crate::panels::TEXT_LOG.with(|l| l.borrow().iter().map(|(t, _, _)| t.clone()).collect());
    assert!(texts.iter().any(|t| t == "Not reported"), "unreported telemetry says Not reported: {:?}", texts);
    assert!(texts.iter().filter(|t| t.as_str() == "0").count() == 0, "no bare 0 cycle count");
}

/// 5: the About pane shows the version exactly once (the release beside the name; no
/// extra Version row) and the hero row registers no second System Report hit.
#[test]
fn bl4733_about_shows_the_version_once_and_one_report_ui() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("dpkg-query");
    std::fs::write(&p, "#!/bin/sh
printf '%s' '0.1.0'
").unwrap();
    std::fs::set_permissions(&p, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    crate::tenv::set_var("SANKASI_TEST_SERVICE_DPKG_QUERY", p.to_str().unwrap());
    ABOUT_LOG.with(|l| l.borrow_mut().clear());
    hits::clear();
    let theme = Theme::dark();
    let mut buf = Renderer::new(1000, 900);
    buf.clear(theme.bg);
    draw_about_at(&mut buf, &theme, &mut FontCache::new(13.0), 272, 20, 700, &crate::about_updates::UpdateFlow::new(), std::time::Instant::now());
    let items = ABOUT_LOG.with(|l| l.borrow().clone());
    let version_rows = items.iter().filter(|i| matches!(i, AboutItem::VersionRow(l, _) if l == "Version")).count();
    assert_eq!(version_rows, 0, "BL4733: no duplicated Version row beside the title's release");
    assert!(items.iter().any(|i| matches!(i, AboutItem::VersionLink(_))), "the release beside the name is present");
    let acts: Vec<_> = hits::all().into_iter().map(|h| h.act).collect();
    assert!(!acts.iter().any(|a| matches!(a, Act::SystemReport)), "no second System Report button on the hero row");
    assert!(acts.iter().any(|a| matches!(a, Act::CopyAll)) && acts.iter().any(|a| matches!(a, Act::CopyReport)) && acts.iter().any(|a| matches!(a, Act::SaveReport)));
    crate::tenv::remove_var("SANKASI_TEST_SERVICE_DPKG_QUERY");
}
