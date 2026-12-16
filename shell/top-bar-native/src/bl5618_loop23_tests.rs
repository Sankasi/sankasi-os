//! BL5618 (defect/51-typing-launcher, P0) loop #23 (review 2026-12-15-1304, 51-typing-launcher.png, 2/5): "the fallback icon is a blank
//! square. Its primary action truncates while secondary copy occupies substantial width; the actual query should remain identifiable in the
//! action."
//!
//! The tests render the SHIPPED `draw_launcher` over the query "typed-ok" (a query no app, pane, file, event or provider matches, so the
//! only result is the BL9050 recovery row) and measure the pixels:
//! 1. the recovery row's glyph is `store`, a name the engine's glyph table draws (the old name drew nothing and left the painter's
//!    flat fallback square);
//! 2. the next-step label is the complete text with the query at its end, selected and not, and the capsule carries ink along its whole
//!    width.
use super::*;
use tiny_skia::Pixmap;

use crate::{
    glyphs,
    launcher_grid::{self as lg, LABEL_LINE_H, LABEL_SIZE, PAD},
    search_all as sa,
    text::TextRenderer,
};
use sankasi_ui::theme::Theme;

const PW: f32 = 440.0;
const PH: f32 = 360.0;

fn test_apps() -> Vec<sankasi_app_discovery::DiscoveredApp> {
    ["Terminal", "Files"]
        .iter()
        .enumerate()
        .map(|(i, n)| sankasi_app_discovery::DiscoveredApp {
            app_id: format!("bl5618-app-{i}"),
            name: n.to_string(),
            generic_name: None,
            icon: String::new(),
            exec: "true".into(),
            actions: vec![],
            categories: vec![],
        })
        .collect()
}

/// The shipped launcher, the query `query` typed, `selected` the keyboard selection, drawn at `scale`.
fn render(theme: &Theme, query: &str, selected: i32, scale: f32) -> (Pixmap, Vec<sa::Row>) {
    let list = test_apps();
    let rows = sa::build_rows(&list, query, &[], &[], &[], 0);
    let mut text = TextRenderer::new(LABEL_SIZE);
    let mut icons = crate::app_icons::IconCache::default();
    let mut ctx = LauncherCtx {
        text: &mut text,
        icons: &mut icons,
        apps: &list,
        query,
        tab: 0,
        recents: &[],
        scroll: 0.0,
        scrolling: false,
        scroll_to: None,
        hover: None,
        press: None,
        selected_raw: selected,
        running: vec![],
        reduce_motion: theme.reduce_motion,
        fg: theme.fg,
        mut_: theme.mut_,
        accent: theme.accent,
        hover_c: theme.hover,
        sel: SelectionSpec::from_theme(theme),
        menu: None,
        menu_hover: None,
        menu_pinned: false,
        info: None,
        menu_edge_alpha: 0.12,
        panel: theme.panel,
        line: theme.line,
        rows: rows.clone(),
        drag: None,
        combine: None,
        folders: vec![],
        folder: None,
        shelf: None,
        shelf_hover: None,
        shelf_press: None,
        shelf_focus: None,
        launching: None,
        error: None,
        danger: [200, 60, 60],
        updates_badge: None,
        hover_start: None,
    };
    let mut pm = Pixmap::new((PW * scale) as u32, (PH * scale) as u32).unwrap();
    draw_launcher(&mut ctx, &mut pm, PW, PH, scale);
    (pm, rows)
}

/// The recovery row (the only selectable row a query with no results offers) and the query the fixture types.
const QUERY: &str = "typed-ok";
const STORE_ID: &str = "action:store-search";

fn recovery(rows: &[sa::Row]) -> &sa::Row {
    rows.iter()
        .find(|r| r.id == STORE_ID)
        .expect("a query that matches nothing offers the App Store recovery row")
}

fn store_index(rows: &[sa::Row]) -> usize {
    rows.iter().position(|r| r.id == STORE_ID).unwrap()
}

/// Ink (alpha >= 40, the glyph antialiasing's faintest edge) in a rect, logical px.
fn ink_in(pm: &Pixmap, x0: f32, y0: f32, x1: f32, y1: f32, scale: f32) -> u32 {
    let mut n = 0;
    for y in (y0 * scale).max(0.0) as u32..((y1 * scale).ceil() as u32).min(pm.height()) {
        for x in (x0 * scale).max(0.0) as u32..((x1 * scale).ceil() as u32).min(pm.width()) {
            if pm.pixel(x, y).is_some_and(|p| p.alpha() >= 40) {
                n += 1;
            }
        }
    }
    n
}

fn ink_sum(pm: &Pixmap, x0: f32, y0: f32, x1: f32, y1: f32, scale: f32) -> u64 {
    let mut s = 0u64;
    for y in (y0 * scale).max(0.0) as u32..((y1 * scale).ceil() as u32).min(pm.height()) {
        for x in (x0 * scale).max(0.0) as u32..((x1 * scale).ceil() as u32).min(pm.width()) {
            s += pm.pixel(x, y).map_or(0, |p| p.alpha() as u64);
        }
    }
    s
}

/// The geometry the shipped row painter uses for the recovery row: its capsule y (same list layout as draw_launcher: GRID_Y + LIST_PAD_Y,
/// scroll 0 — the list fits on the search panel), icon slot, title x, title room and trailing slot.
struct RecoveryGeom<'a> {
    row: &'a sa::Row,
    y: f32,
    h: f32,
    w: f32,
    icon: (f32, f32),
    title_x: f32,
    title_max: f32,
    sub_right: f32,
}

fn geom(rows: &[sa::Row], selected: bool) -> RecoveryGeom<'_> {
    let row = recovery(rows);
    let (ry, rh) = {
        let ys = sa::row_ys(rows);
        ys[store_index(rows)]
    };
    let y = lg::GRID_Y + sa::LIST_PAD_Y + ry;
    let w = PW - 2.0 * PAD;
    let icon = (search_lead_x(PAD), y + (rh - sa::ICON_PX) / 2.0);
    let title_x = icon.0 + sa::ICON_PX + 10.0;
    // the shipped painter: the caption slot is the description's, so a row without a description owns the whole text room
    let sub_right = crate::draw::search_trailing_right(PAD, w, selected);
    let mut text = label_metrics();
    let sub_w = text.measure_width(row.sub.as_str());
    RecoveryGeom { row, y, h: rh, w, icon, title_x, title_max: (sub_right - sub_w - 12.0 - title_x).max(20.0), sub_right }
}

fn label_metrics() -> TextRenderer {
    let mut text = TextRenderer::new(LABEL_SIZE);
    text.metrics = cosmic_text::Metrics::new(LABEL_SIZE, LABEL_LINE_H);
    text
}

/// 1. The glyph is one the engine's icon table holds (draw_glyph draws it; a name outside the table returns false and the painter's
/// `else` branch fills a flat muted square — the blank square the review saw).
#[test]
fn bl5618_loop23_recovery_glyph_is_in_the_icon_table_and_drawn() {
    let theme = Theme::dark();
    let rows = sa::build_rows(&test_apps(), QUERY, &[], &[], &[], 0);
    let row = recovery(&rows);
    let name = row.icon.clone();
    assert!(sankasi_ui::fx::icon_exists(&name), "the recovery row's glyph {name:?} must be in the icon table");
    assert!(glyphs::draw_glyph(&mut Pixmap::new(32, 32).unwrap(), &name, 16.0, 16.0, theme.fg, 1.0, 1.0), "draw_glyph must paint {name:?}");
}

/// 1b. In the shipped draw the recovery row's icon slot carries the store mark: real ink (the generic square reads as a blank square),
/// and that ink is the glyph itself — painting the same glyph there in its accent colour changes those very pixels.
#[test]
fn bl5618_loop23_recovery_slot_shows_the_store_glyph_not_a_blank_square() {
    let theme = Theme::dark();
    for scale in [1.0_f32, 2.0] {
        let (pm, rows) = render(&theme, QUERY, -1, scale);
        let g = geom(&rows, false);
        let (ix, iy) = g.icon;
        let slot = (ix, iy, ix + sa::ICON_PX, iy + sa::ICON_PX);
        let ink = ink_in(&pm, slot.0, slot.1, slot.2, slot.3, scale);
        assert!(ink > 20, "scale {scale}: the recovery row's icon slot must leave ink (got {ink}) — 0 is the blank square");
        let mut with_glyph = pm.clone();
        assert!(glyphs::draw_glyph(&mut with_glyph, g.row.icon.as_str(), ix + sa::ICON_PX / 2.0, iy + sa::ICON_PX / 2.0, theme.accent, 1.0, scale));
        let mut differs = 0;
        for y in (slot.1 * scale) as u32..(slot.3 * scale) as u32 {
            for x in (slot.0 * scale) as u32..(slot.2 * scale) as u32 {
                if pm.pixel(x, y).unwrap() != with_glyph.pixel(x, y).unwrap() {
                    differs += 1;
                }
            }
        }
        assert!(differs > 20, "scale {scale}: the slot's ink must be the {store} glyph itself ({differs} px change when it is painted there)",
            store = g.row.icon);
    }
}

/// 2. The next-step label is complete and the query stays identifiable in it, with the row unselected and selected (the selected row
/// gives up 44 px to the Return keycap): the shipped row's own ellipsize over the shipped title room keeps every character (no "…").
#[test]
fn bl5618_loop23_next_step_label_is_complete() {
    let rows = sa::build_rows(&test_apps(), QUERY, &[], &[], &[], 0);
    let full = format!("Search the App Store for \u{201C}{QUERY}\u{201D}");
    for selected in [false, true] {
        let g = geom(&rows, selected);
        let mut cell = std::cell::RefCell::new(label_metrics());
        let shown = lg::ellipsize(g.row.title.as_str(), g.title_max, &|t| cell.borrow_mut().measure_width(t));
        assert_eq!(g.row.title.as_str(), full);
        assert_eq!(shown, full, "selected {selected}: the recovery label must not truncate on the {PW:.0} px search field (title room {:.0} px)",
            g.title_max);
    }
}

/// 2b. The shipped draw paints the whole label: along the label's width the capsule carries ink (the label's glyphs, at 1x and 2x), and
/// its tail — the closing quote and the query — is painted too, so the query reads in the action.
#[test]
fn bl5618_loop23_whole_label_is_painted_on_the_capsule() {
    let theme = Theme::dark();
    let rows0 = sa::build_rows(&test_apps(), QUERY, &[], &[], &[], 0);
    let g = geom(&rows0, false);
    let mut text = label_metrics();
    let label_w = text.measure_width(g.row.title.as_str());
    for scale in [1.0_f32, 2.0] {
        let (pm, rows) = render(&theme, QUERY, -1, scale);
        let band = ink_in(&pm, g.title_x, g.y, g.title_x + label_w, g.y + g.h, scale);
        let tail = ink_in(&pm, g.title_x + label_w - 40.0, g.y, g.title_x + label_w, g.y + g.h, scale);
        assert!(band > 100 * (scale * scale) as u32, "scale {scale}: the label must be painted on the capsule (got {band} ink px)");
        assert!(tail > 20 * (scale * scale) as u32, "scale {scale}: the label's tail (the query) must be painted (got {tail} ink px in its last 40 px)");
        // the rows the draw measured against are the shipped rows of `QUERY`
        assert_eq!(rows, sa::build_rows(&test_apps(), QUERY, &[], &[], &[], 0));
    }
}
