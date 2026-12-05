//! BL2391 (files/search-scope, P2): Files Overview clarifies search scope.
//!
//! Replaces ambiguous "Current folder" with explicit scope label ("This folder",
//! "All files") and relocates "Show advanced" to a visible position beside the
//! search field per design review screen 10-files.
//!
//! Test: render capture shows scope selector adjacent to search input;
//! "Show advanced" is discoverable without scrolling.

use super::*;
use crate::home::{self, Layout, SCOPE_LABELS};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

/// BL2391: scope labels are explicit and unambiguous.
#[test]
fn bl2391_scope_labels_are_explicit() {
 assert_eq!(SCOPE_LABELS[0], "All files", "BL2391: global scope must read 'All files'");
 assert_eq!(SCOPE_LABELS[1], "This folder", "BL2391: local scope must read 'This folder'");
}

/// BL2391: scope pills sit on the same row as the search field (adjacent, not below).
#[test]
fn bl2391_scope_selector_adjacent_to_search_input() {
 let l = home::layout(800, 0);
 let (_sx, sy, _sw, sh) = l.search;
 let (px, py, _pw, ph) = l.scope[0];

 // Scope pills must be vertically aligned with the search field (same row).
 assert!(
 (py - sy).abs() <= sh as i32,
 "BL2391: scope pill y={} must be within search field row y={} h={}",
 py, sy, sh
 );

 // Scope pills must start after the search field ends (adjacent, not overlapping).
 let search_right = l.search.0 + l.search.2;
 assert!(
 px >= search_right,
 "BL2391: scope pill x={} must be at or after search field right edge {}",
 px, search_right
 );
}

/// BL2391: "Show advanced" is in the search row, discoverable without scrolling.
#[test]
fn bl2391_show_advanced_in_search_row_not_at_bottom() {
 let theme = Theme::dark();
 let mut font = FontCache::new(13.0);
 let mut icons = sankasi_toolkit::icons::IconCache::new();
 let mut buf = Renderer::new(800, 600);
 buf.clear(theme.bg);

 let st = home::HomeState::default();
 let recents = vec![];
 // Controls are registered during draw; clear any stale state first.
 crate::controls::clear();
 home::draw(&st, &recents, None, false, &|_| 0.0, &mut buf, &theme, &mut font, &mut icons, 0, 0, 800, 600);

 let l = home::layout(800, 0);
 let (_sx, sy, _sw, sh) = l.search;

 // The "Show advanced" control must be registered in the search row area,
 // not at the bottom of the page.
 let adv_controls: Vec<_> = crate::controls::all()
 .into_iter()
 .filter(|h| h.act == crate::controls::Act::ToggleAdvanced)
 .collect();

 // There should be exactly one ToggleAdvanced control (moved from bottom to search row).
 assert_eq!(
 adv_controls.len(), 1,
 "BL2391: exactly one Show advanced control must exist"
 );

 let adv = &adv_controls[0];
 // The control's y must be within the search row band (not at page bottom).
 assert!(
 (adv.y as i32 - sy).abs() <= sh as i32 + 10,
 "BL2391: Show advanced y={} must be in search row y={} h={}, not at page bottom",
 adv.y, sy, sh
 );
}

/// BL2391: render capture shows scope pills and Show advanced painted in the search band.
#[test]
fn bl2391_render_shows_scope_and_advanced_in_search_band() {
 let theme = Theme::dark();
 let mut font = FontCache::new(13.0);
 let mut icons = sankasi_toolkit::icons::IconCache::new();
 let mut buf = Renderer::new(800, 600);
 buf.clear(theme.bg);

 let st = home::HomeState::default();
 let recents = vec![];
 home::draw(&st, &recents, None, false, &|_| 0.0, &mut buf, &theme, &mut font, &mut icons, 0, 0, 800, 600);

 let l = home::layout(800, 0);
 let (_sx, sy, _sw, sh) = l.search;

 // Verify non-background pixels exist in the scope pill area (they are painted).
 let (px, py, pw, ph) = l.scope[0];
 let mut scope_pixels = 0;
 for dy in 0..ph {
 for dx in 0..pw {
 let x = (px + dx) as usize;
 let y = (py + dy) as usize;
 if x < 800 && y < 600 {
 let p = buf.pixels()[y * 800 + x];
 if p != sankasi_toolkit::render::rgb_to_u32(theme.bg) {
 scope_pixels += 1;
 }
 }
 }
 }
 assert!(
 scope_pixels > 50,
 "BL2391: scope pill must have visible pixels in the search band, got {}",
 scope_pixels
 );

 // Verify the search band contains painted content (scope pills are adjacent).
 let band_top = sy as usize;
 let band_bottom = (sy + sh) as usize;
 let mut band_pixels = 0;
 for y in band_top..band_bottom.min(600) {
 for x in 0..800usize {
 let p = buf.pixels()[y * 800 + x];
 if p != sankasi_toolkit::render::rgb_to_u32(theme.bg) {
 band_pixels += 1;
 }
 }
 }
 assert!(
 band_pixels > 200,
 "BL2391: search band must contain painted scope/advanced controls, got {} pixels",
 band_pixels
 );
}

/// BL2391: search_scope returns "All files" on Overview and "This folder" in a named folder.
#[test]
fn bl2391_search_scope_returns_explicit_labels() {
 use crate::batch4::ScopeLabel;
 use crate::model::FileModel;

 let tmp = tempfile::tempdir().unwrap();
 let docs = tmp.path().join("Documents");
 std::fs::create_dir_all(&docs).unwrap();

 // On the home path, scope is "All files".
 let mut model = FileModel::new();
 model.navigate_to(home::PATH);
 let scope = model.search_scope();
 assert_eq!(scope.label, "All files", "BL2391: home scope must be 'All files'");
 assert!(scope.tooltip.is_none(), "BL2391: home scope must have no tooltip");

 // In a named folder, scope is "This folder" with the folder name as tooltip.
 model.navigate_to(docs.to_str().unwrap());
 let scope = model.search_scope();
 assert_eq!(scope.label, "This folder", "BL2391: folder scope must be 'This folder'");
 assert_eq!(
 scope.tooltip.as_deref(),
 Some("Documents"),
 "BL2391: folder scope tooltip must carry the folder name"
 );
}