//! BL4884 (macos/files): adjustable density — the pill's fourth segment cycles
//! Compact / Standard / Spacious; the list, the column browser and the details
//! table all follow, and the tier persists in state.json.

use crate::controls::{self, Act};
use crate::view::{self, ViewMode};
use sankasi_toolkit::icons::IconCache;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

fn reset_density() {
    view::set_text_scale(1.0);
    view::set_density(1);
}

/// The cycle steps through all three tiers and wraps back to Standard.
#[test]
fn bl4884_density_cycle_steps_three_tiers() {
    reset_density();
    assert_eq!(view::density(), 1);
    view::density_cycle();
    assert_eq!(view::density(), 2);
    assert_eq!(view::list_row_h(), 32, "Spacious list row");
    view::density_cycle();
    assert_eq!(view::density(), 0);
    assert_eq!(view::list_row_h(), 22, "Compact list row");
    view::density_cycle();
    assert_eq!(view::density(), 1);
    assert_eq!(view::list_row_h(), 28, "Standard list row (BL5285: 28 px)");
    reset_density();
}

/// The set_compact compatibility shim still lands on tier 0 / Standard.
#[test]
fn bl4884_compact_shim_maps_to_density_tiers() {
    reset_density();
    view::set_compact(true);
    assert_eq!(view::density(), 0);
    assert!(view::compact());
    view::set_compact(false);
    assert_eq!(view::density(), 1);
    reset_density();
}

/// The column browser's row pitch follows the density (26/30/36 px at 100 %).
#[test]
fn bl4884_columns_row_pitch_follows_density() {
    reset_density();
    assert_eq!(view::columns_row_h(), 30);
    view::set_density(0);
    assert_eq!(view::columns_row_h(), 26);
    view::set_density(2);
    assert_eq!(view::columns_row_h(), 36);
    view::set_text_scale(1.5);
    assert_eq!(view::columns_row_h(), 54, "the pitch composes with the text scale");
    reset_density();
}

/// The column browser paints and hit-tests at the density pitch: they cannot drift.
#[test]
fn bl4884_column_browser_paint_and_hits_follow_density() {
    reset_density();
    let d = tempfile::tempdir().unwrap();
    for i in 0..6 {
        std::fs::write(d.path().join(format!("f{i}.txt")), "x").unwrap();
    }
    let mut b = crate::columns::ColumnBrowser::new();
    b.reset(d.path(), false, None);
    view::set_density(2);
    let rh = crate::columns::row_h();
    assert_eq!(rh, 36);
    assert_eq!(b.hit(10, rh + 1, 900, 400), Some((0, 1)), "row 1 sits at the Spacious pitch");
    view::set_density(0);
    let rh = crate::columns::row_h();
    assert_eq!(rh, 26);
    assert_eq!(b.hit(10, rh + 1, 900, 400), Some((0, 1)), "row 1 sits at the Compact pitch");
    reset_density();
}

/// The details table's density follows the pill's cycle so every surface steps together.
#[test]
fn bl4884_pill_cycle_drives_details_density() {
    reset_density();
    let mut model = crate::model::FileModel::new();
    let mut tb = crate::toolbar::Toolbar::new();
    let mut content = crate::view::ContentView::new();
    controls::perform(&Act::ToggleCompact, &mut model, &mut tb, &mut content);
    assert_eq!(view::density(), 2);
    assert_eq!(content.details.density, crate::details::Density::Normal);
    controls::perform(&Act::ToggleCompact, &mut model, &mut tb, &mut content);
    assert_eq!(content.details.density, crate::details::Density::Compact);
    controls::perform(&Act::ToggleCompact, &mut model, &mut tb, &mut content);
    assert_eq!(content.details.density, crate::details::Density::Detailed);
    reset_density();
}

/// The persisted density round-trips through state.json with the other state.
#[test]
fn bl4884_density_persists_in_state() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("state.json");
    let mut st = crate::state::AppState::default();
    st.density = crate::state::PersistedDensity::Spacious;
    crate::state::save_to(&st, &path);
    let loaded = crate::state::load_from(&path);
    assert_eq!(loaded.density, crate::state::PersistedDensity::Spacious);
    assert_eq!(loaded.density.tier(), 2);
    // An older state.json without the field restores as Standard.
    std::fs::write(&path, r#"{"view_mode":"list"}"#).unwrap();
    let old = crate::state::load_from(&path);
    assert_eq!(old.density, crate::state::PersistedDensity::Standard);
    assert_eq!(old.density.tier(), 1);
}

/// A wide toolbar renders the pill's fourth segment and it cycles the density on click.
#[test]
fn bl4884_pill_fourth_segment_click_cycles_density() {
    reset_density();
    let theme = Theme::dark();
    let mut buf = Renderer::new(1920, 60);
    buf.clear(theme.bg);
    controls::clear();
    crate::toolbar::Toolbar::new().draw(&mut buf, &theme, &mut FontCache::new(13.0), 0, 0, 1920, "/home/user", "");
    let hit = controls::all().into_iter().find(|h| h.act == Act::ToggleCompact).expect("pill's fourth segment registered");
    assert_eq!(controls::at(hit.x + hit.w / 2, hit.y + hit.h / 2), Some(Act::ToggleCompact));
    let mut model = crate::model::FileModel::new();
    let mut tb = crate::toolbar::Toolbar::new();
    let mut content = crate::view::ContentView::new();
    content.mode = ViewMode::List;
    let before = view::density();
    controls::perform(&Act::ToggleCompact, &mut model, &mut tb, &mut content);
    assert_eq!(view::density(), (before + 1) % 3, "a click steps the density");
    reset_density();
}

#[test]
fn bl4884_unused_icon_cache_is_constructible() {
    let _ = IconCache::new();
}
