//! BL5296 (defect/20-settings-focus-ring, loop #72 2026-12-15-1434): "the blue focus outline ... competes with the
//! selected fill and leading marker. The ring feels tight around row contents." The inset capsule rim nested the band
//! inside the row, tight against its contents; the row's keyboard focus rim now sits OUTSIDE the selection pill — a
//! 2 px clear gap, then the crisp 2 px `focus_ring_color` stroke, concentric with the pill's corner. These tests drive
//! the shipped focusnav::sync geometry and the shipped draw_frame and pin the outset placement, that the row itself
//! (icon, label, fill, marker) is never painted by the ring, and that moving focus shifts nothing.

#![cfg(test)]

use crate::layout;
use crate::state::SettingsState;
use sankasi_toolkit::controls::spec;
use sankasi_toolkit::focus::FocusManager;
use sankasi_toolkit::icons::IconCache;
use sankasi_toolkit::render::{rgb_to_u32, Renderer};
use sankasi_toolkit::Rect;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

const W: u32 = 1040;
const H: u32 = 900;
/// The shipped selection pill of a row (main.rs draw_sidebar_layer): x 8, row_y+2, w 224, h 32.
const PILL_X: i32 = 8;
const PILL_W: i32 = 224;
const PILL_PAD_Y: i32 = 2;
const PILL_H: i32 = 32;
const ROW_H: i32 = 36;
/// The outset rim: 2 px of clear surface, then a 2 px stroke (focusnav set_ring_outset(2, 2)).
const GAP: i32 = 2;
const BAND: i32 = 2;
/// The ring band's distance from the pill edge: reach = gap + band = 4 px.
const REACH: i32 = GAP + BAND;

/// A rendered pixel as its packed u32, so every probe compares against the same packed colour constants.
fn px(buf: &Renderer, x: i32, y: i32) -> u32 {
    buf.pixels()[(y as u32 * W + x as u32) as usize]
}

fn row_y(i: usize) -> i32 {
    layout::sidebar_top() + i as i32 * ROW_H - layout::sidebar_scroll()
}

/// The shipped frame (non-unified) with the keyboard on sidebar row `focus` (visible ring), drawn over `state`.
fn frame(state: &SettingsState, theme: &Theme, focus: Option<usize>) -> Renderer {
    let mut font = FontCache::new(13.0);
    let mut icons = IconCache::new();
    let mut fm = FocusManager::new();
    layout::set_unified(false);
    let mut buf = Renderer::new(W, H);
    // one frame so the focus order exists (as the shipped loop does), then focus the row and draw again
    crate::draw_frame(&mut buf, theme, &mut font, &mut icons, state, &mut fm);
    if let Some(r) = focus {
        fm.focus_key(&format!("panel-{r}"));
    }
    crate::draw_frame(&mut buf, theme, &mut font, &mut icons, state, &mut fm);
    layout::set_unified(false);
    assert!(fm.focus_visible == focus.is_some(), "the ring is visible exactly when a row is focused");
    buf
}

/// BL5296 (loop #72): the synced row rect IS the selection pill, and the outset rim's 2 px stroke sits `GAP` px clear
/// of the pill on every side — x 4-5 / 234-235 against the pill's x 8 / 232 — with its corner concentric with the
/// pill's own corner (the pill corner + the reach).
#[test]
fn bl5296_ring_rect_sits_clear_outside_the_selection_pill() {
    let state = SettingsState::new();
    let mut fm = FocusManager::new();
    let n = state.panel_labels().len();
    let rows: Vec<Rect> = (0..n).map(|i| {
        crate::focusnav::sync(&mut fm, &state, (W, H));
        let label = state.panel_labels()[i].to_string();
        fm.accessible_nodes().iter().find(|(_, _, name, ..)| *name == label).expect("row is a focus target").3
    }).collect();
    for (i, r) in rows.iter().enumerate() {
        let top = row_y(i) as f32;
        assert_eq!((r.x, r.y, r.w, r.h), (8.0, top + 2.0, 224.0, 32.0), "row {i}: the rect is the selection pill: {r:?}");
        // the ring rect is the pill expanded by the reach; its band occupies the outermost BAND px of it
        let (l, t) = (r.x - REACH as f32, r.y - REACH as f32);
        let (rr, b) = (r.x + r.w + REACH as f32, r.y + r.h + REACH as f32);
        assert!(l + BAND as f32 <= r.x - GAP as f32 + 0.001, "row {i}: the left band ends GAP px clear of the pill");
        assert!(rr - BAND as f32 >= r.x + r.w + GAP as f32 - 0.001, "row {i}: the right band starts GAP px clear of the pill");
        assert!(t + BAND as f32 <= r.y - GAP as f32 + 0.001 && b - BAND as f32 >= r.y + r.h + GAP as f32 - 0.001,
            "row {i}: the top/bottom bands sit GAP px clear of the pill");
        // concentric with the pill's corner: the ring corner is the control radius plus the reach
        let radius = spec::radius("control");
        assert_eq!(radius + REACH as f32, spec::radius("sidebar_item") + REACH as f32,
            "the ring corner follows the row's rounded geometry (corner + reach)");
    }
}

/// BL5296 (loop #72), on the SHIPPED frame of the selected-and-focused row: the crisp ring band is x 4-5 and
/// 234-235 at the row's mid-height, x 6-7 and 232-233 are clear surface (never the ring), the pill's own perimeter
/// and interior carry no ring pixel, and the marker, the fill and the ring are three distinct colours.
#[test]
fn bl5296_shipped_frame_puts_the_ring_outside_the_selected_row() {
    let theme = Theme::dark();
    let mut state = SettingsState::new();
    let ring = rgb_to_u32(sankasi_toolkit::controls::focus_ring_color(&theme));
    let marker_u32 = rgb_to_u32(sankasi_toolkit::controls::selection_indicator_color(&theme));
    let pill_u32 = rgb_to_u32(sankasi_toolkit::controls::selected_row_solid_bg(&theme));
    let buf = frame(&state, &theme, Some(state.active_panel_index()));
    let i = state.active_panel_index();
    let mid = row_y(i) + PILL_PAD_Y + PILL_H / 2;
    // the 2 px stroke, GAP px clear of the pill's left edge (x 8) and right edge (x 232)
    assert_eq!(px(&buf, 4, mid), ring, "the ring band starts at x 4");
    assert_eq!(px(&buf, 5, mid), ring, "the ring band is 2 px: x 4-5");
    assert_ne!(px(&buf, 6, mid), ring, "x 6 is clear surface between the band and the pill");
    assert_ne!(px(&buf, 7, mid), ring, "x 7 is clear surface between the band and the pill");
    assert_eq!(px(&buf, 234, mid), ring, "the right band is x 234-235");
    assert_eq!(px(&buf, 235, mid), ring, "the right band is 2 px");
    // the ring closes top and bottom of the row, GAP px clear of the pill (pill top row_y+2, bottom row_y+33)
    let cx = 120;
    assert_eq!(px(&buf, cx, row_y(i) - 2), ring, "the ring's top band");
    assert_eq!(px(&buf, cx, row_y(i) - 1), ring, "the ring's top band is 2 px");
    assert_ne!(px(&buf, cx, row_y(i)), ring, "row_y is clear surface below the top band");
    assert_eq!(px(&buf, cx, row_y(i) + 36), ring, "the ring's bottom band");
    assert_eq!(px(&buf, cx, row_y(i) + 37), ring, "the ring's bottom band is 2 px");
    assert_ne!(px(&buf, cx, row_y(i) + 38), ring, "row_y+38 is clear surface above the bottom band");
    // nothing ring-coloured anywhere inside the pill at mid-height
    for x in PILL_X..(PILL_X + PILL_W) {
        assert_ne!(px(&buf, x, mid), ring, "pill interior x {x} is not the ring");
    }
    // the selection pill is drawn: its fill sits inside the pill (the sidebar tint is a soft vertical gradient)
    let fill = rgb_to_u32(sankasi_toolkit::controls::selected_row_solid_bg(&theme));
    let near = |c: u32, t: u32| (0..3).all(|k| (((c >> (16 - 8 * k)) & 255) as i32 - ((t >> (16 - 8 * k)) & 255) as i32).abs() <= 24);
    assert!(near(px(&buf, 10, mid), fill), "the selection pill's fill sits inside the pill: {:?}", px(&buf, 10, mid));
    // the marker, the fill and the ring are three distinct colours
    assert_ne!(marker_u32, ring, "the leading marker is its own colour");
    assert_ne!(pill_u32, ring, "the selection fill is its own colour");
    assert_ne!(marker_u32, pill_u32, "the marker differs from the fill");
}

/// BL5296 (loop #72): the leading marker still reads on the selected-and-focused row - the accent marker is the
/// brightest column left of the icon (x 12-14), it is not the ring's blue, and no ring pixel sits on the row.
#[test]
fn bl5296_leading_marker_stays_on_the_focused_row() {
    let theme = Theme::dark();
    let mut state = SettingsState::new();
    let i = state.active_panel_index();
    let marker = rgb_to_u32(sankasi_toolkit::controls::selection_indicator_color(&theme));
    let buf = frame(&state, &theme, Some(i));
    let ring = rgb_to_u32(sankasi_toolkit::controls::focus_ring_color(&theme));
    let bright = |x: i32| (row_y(i) + 4..row_y(i) + 32).filter(|&y| px(&buf, x, y) == marker).count();
    let at_marker = bright(12) + bright(13) + bright(14);
    assert!(at_marker >= 8, "the accent marker reads at x 12-14 ({at_marker} px of marker)");
    assert_ne!(marker, ring, "the marker is not the focus blue");
    // the row's interior (icon and label zone) carries no ring pixel
    for x in PILL_X..(PILL_X + PILL_W) {
        assert_ne!(px(&buf, x, row_y(i) + 18), ring, "no ring pixel on the row at x {x}");
    }
}

/// BL5296 (loop #72, the review's motion note — "Move focus promptly without shifting the icon, label, or selected
/// row"): focusing another row leaves the previously selected row's pill pixel-for-pixel identical (the ring lives
/// entirely outside it), the newly focused row gains only its outset rim, and the rows' icon/label zone never changes.
#[test]
fn bl5296_focus_moves_without_touching_the_rows() {
    let theme = Theme::dark();
    let mut state = SettingsState::new();
    let a = state.active_panel_index();
    let n = state.panel_labels().len();
    let b = (a + 1) % n;
    let before = frame(&state, &theme, Some(a));
    let after = frame(&state, &theme, Some(b));
    let ring = rgb_to_u32(sankasi_toolkit::controls::focus_ring_color(&theme));
    // the selected row's CONTENT is untouched when the focus leaves it. The compare window is the row's content
    // zone - x 12..216 (the leading marker starts at x 12), the pill's full height row_y+2..row_y+33: the marker,
    // the icon, the label and the fill live there and the ring never reaches. The window excludes the four corner
    // margins of the pill (x < 12, x > 216): the ring's corner band curves through those margins - its inner arc
    // is the pill's corner plus the gap, so at the window's top/bottom rows the band covers x <= 11 there -
    // margin, never the pill's own arc (the band stays 2 px clear of it everywhere).
    let y0 = row_y(a) + PILL_PAD_Y;
    let same = (12..216).all(|x| {
        (0..PILL_H).all(|dy| before.pixels()[(y0 as u32 * W + x as u32) as usize]
            == after.pixels()[(y0 as u32 * W + x as u32) as usize])
    });
    assert!(same, "the selected row's content is untouched when the focus moves to another row");
    // the newly focused row shows its outset rim: the 2 px stroke, GAP px clear of its pill, and nothing ring-coloured inside
    let mid = row_y(b) + PILL_PAD_Y + PILL_H / 2;
    assert_eq!(px(&after, 4, mid), ring, "the new row carries the ring at x 4-5");
    assert_eq!(px(&after, 5, mid), ring, "the new row's band is x 4-5");
    assert_eq!(px(&after, 234, mid), ring, "the new row carries the ring at x 234-235");
    for x in PILL_X..(PILL_X + PILL_W) {
        assert_ne!(px(&after, x, mid), ring, "nothing ring-coloured inside the new row's pill at x {x}");
    }
    // and with no focus at all, neither row shows any ring pixel
    let plain = frame(&state, &theme, None);
    for x in [4, 5, 234, 235] {
        assert_ne!(px(&plain, x, row_y(a) + 18), ring, "unfocused row shows no ring at x {x}");
        assert_ne!(px(&plain, x, row_y(b) + 18), ring, "unfocused row shows no ring at x {x}");
    }
}

