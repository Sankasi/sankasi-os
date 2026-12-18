//! BL5296 (defect/20-settings-focus-ring, review 2026-12-17-1401 loop #110): "the blue focus ring is visible and distinct
//! from selection, but sits outside the row rather than following the specified inset treatment. Its radius and prominence
//! overpower adjacent rows." The row's keyboard focus rim is now flush INSIDE the selection pill: a 2 px `focus_ring_color`
//! stroke whose outer edge is the pill's edge and whose corner is the pill's corner (focus-ring-and-rulings.md §2.2: offset
//! 0 px, ring inset flush to the element boundary, radius concentric with the element). These tests drive the shipped
//! focusnav::sync geometry and the shipped draw_frame in Dark and Light and pin the inset placement: nothing is painted in
//! the sidebar margin around the row or on the rows next to it, the row's contents are never painted by the ring, and
//! moving focus shifts nothing.

#![cfg(test)]

use crate::layout;
use crate::state::SettingsState;
use sankasi_toolkit::focus::FocusManager;
use sankasi_toolkit::icons::IconCache;
use sankasi_toolkit::render::{rgb_to_u32, Renderer};
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

const W: u32 = 1040;
const H: u32 = 900;
/// The shipped row geometry: one constant the paint, the hit-test and the synced rect share (BL10003).
const ROW_H: i32 = layout::SB_ROW_H;
/// The shipped selection pill of a row (main.rs draw_sidebar_layer): x 8, row_y+1, w sidebar_w-16, h SB_ROW_H-2.
const PILL_X: i32 = 8;
const PILL_W: i32 = 224;
const PILL_PAD_Y: i32 = 1;
const PILL_H: i32 = layout::SB_ROW_H - 2;
/// The flush rim (focusnav set_tab_ring_flush(2)): a 2 px stroke on the pill's own edge, 0 px gap.
const BAND: i32 = 2;
/// The sidebar column's right edge: the pill is x 8..232, the margin x 0..8 and x 232..240.
const SIDEBAR_RIGHT: i32 = 240;

/// A rendered pixel as its packed u32, so every probe compares against the same packed colour constants.
fn px(buf: &Renderer, x: i32, y: i32) -> u32 {
    buf.pixels()[(y as u32 * W + x as u32) as usize]
}

fn row_y(i: usize) -> i32 {
    layout::sidebar_top() + i as i32 * ROW_H - layout::sidebar_scroll()
}

fn near(a: u32, b: u32) -> bool {
    (0..3).all(|k| (((a >> (16 - 8 * k)) & 255) as i32 - ((b >> (16 - 8 * k)) & 255) as i32).abs() <= 24)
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

/// BL5296 (review 2026-12-17-1401): the synced row rect IS the selection pill, and the flush rim is 0 px from its edge:
/// the stroke's outer edge is the rect itself, so the band occupies the rect's outermost BAND px (focus-ring-and-rulings.md
/// §2.2 "Offset / gap: 0 px - ring is inset flush to the element boundary").
#[test]
fn bl5296_ring_rect_is_the_pill_and_the_band_sits_flush_on_its_edge() {
    let state = SettingsState::new();
    let mut fm = FocusManager::new();
    let n = state.panel_labels().len();
    for i in 0..n {
        crate::focusnav::sync(&mut fm, &state, (W, H));
        let label = state.panel_labels()[i].to_string();
        let r = fm.accessible_nodes().iter().find(|(_, _, name, ..)| *name == label).expect("row is a focus target").3;
        let top = row_y(i) as f32;
        assert_eq!((r.x, r.y, r.w, r.h), (8.0, top + 1.0, 224.0, (ROW_H - 2) as f32), "row {i}: the rect is the selection pill as painted: {r:?}");
        // a flush band of BAND px on a rect of h 32 leaves 28 px of interior: the band does not eat the row
        assert!(BAND as f32 * 2.0 < r.h, "row {i}: the {BAND} px band leaves the row's interior clear");
        // the ring corner is the element radius itself (concentric with the pill, never the pill radius plus a reach)
        let radius = sankasi_toolkit::controls::spec::radius("control");
        assert_eq!(radius, sankasi_toolkit::controls::spec::radius("selection"),
            "row {i}: the ring corner follows the row's rounded geometry (the pill's own radius)");
    }
}

/// BL5296 (review 2026-12-17-1401), on the SHIPPED frame of the selected-and-focused row in Dark and Light: the crisp ring
/// band is the pill's outer 2 px (x 8-9 / 230-231 at mid-height, the pill's first and last rows at the centre), no ring
/// pixel is painted outside the pill (the sidebar margins), the selection fill is still visible inside the band, and the
/// ring, the fill and the leading marker are three distinct colours.
#[test]
fn bl5296_shipped_frame_puts_the_ring_flush_inside_the_row() {
    for theme in [Theme::dark(), Theme::light()] {
        let mut state = SettingsState::new();
        let ring = rgb_to_u32(sankasi_toolkit::controls::focus_ring_color(&theme));
        let marker_u32 = rgb_to_u32(sankasi_toolkit::controls::selection_indicator_color(&theme));
        let fill = rgb_to_u32(sankasi_toolkit::controls::selected_row_solid_bg(&theme));
        let buf = frame(&state, &theme, Some(state.active_panel_index()));
        let i = state.active_panel_index();
        let top = row_y(i);
        let mid = top + PILL_PAD_Y + PILL_H / 2;
        let dark = theme.dark;
        // the 2 px stroke, flush on the pill's left edge (x 8) and right edge (x 232)
        assert_eq!(px(&buf, PILL_X, mid), ring, "dark={dark}: the ring band starts at the pill's left edge x 8");
        assert_eq!(px(&buf, PILL_X + BAND - 1, mid), ring, "dark={dark}: the ring band is {BAND} px: x 8-9");
        assert_ne!(px(&buf, PILL_X + BAND, mid), ring, "dark={dark}: x 10 is the row inside the band, not ring");
        assert_eq!(px(&buf, PILL_X + PILL_W - BAND, mid), ring, "dark={dark}: the right band is x 230-231");
        assert_eq!(px(&buf, PILL_X + PILL_W - 1, mid), ring, "dark={dark}: the right band is 2 px");
        // the ring closes top and bottom ON the pill (pill rows top+2..top+33), not outside it
        let cx = PILL_X + PILL_W / 2;
        assert_eq!(px(&buf, cx, top + PILL_PAD_Y), ring, "dark={dark}: the ring's top band is the pill's first row");
        assert_eq!(px(&buf, cx, top + PILL_PAD_Y + BAND - 1), ring, "dark={dark}: the ring's top band is 2 px");
        assert_ne!(px(&buf, cx, top + PILL_PAD_Y + BAND), ring, "dark={dark}: the row below the top band is not ring");
        assert_eq!(px(&buf, cx, top + PILL_PAD_Y + PILL_H - BAND), ring, "dark={dark}: the ring's bottom band");
        assert_eq!(px(&buf, cx, top + PILL_PAD_Y + PILL_H - 1), ring, "dark={dark}: the ring's bottom band is 2 px");
        // nothing ring-coloured anywhere outside the pill: the sidebar margins, and the rows above and below
        for y in (top - ROW_H)..(top + 2 * ROW_H) {
            for x in 0..SIDEBAR_RIGHT {
                let inside = x >= PILL_X && x < PILL_X + PILL_W && y >= top + PILL_PAD_Y && y < top + PILL_PAD_Y + PILL_H;
                if !inside {
                    assert_ne!(px(&buf, x, y), ring, "dark={dark}: ring pixel ({x},{y}) is outside the focused row's pill");
                }
            }
        }
        // the selection fill is still visible inside the band (the ring never repaints the row's interior): the
        // row the keyboard selected shows the same fill inside the band as the row selected by the pointer alone
        let pointer_only = frame(&state, &theme, None);
        let inside = (PILL_X + BAND..PILL_X + PILL_W - BAND).step_by(7)
            .filter(|&x| near(px(&buf, x, mid), fill)).count();
        assert!(inside >= 3, "dark={dark}: the selection fill sits inside the band ({} px of fill on the mid row)", inside);
        for x in (PILL_X + BAND..PILL_X + PILL_W - BAND).step_by(7) {
            assert!(near(px(&buf, x, mid), px(&pointer_only, x, mid)),
                "dark={dark}: the ring repaints the selected row's fill at x {x}");
        }
        // the ring, the fill and the marker are three distinct colours
        assert_ne!(marker_u32, ring, "dark={dark}: the leading marker is its own colour");
        assert_ne!(fill, ring, "dark={dark}: the selection fill is its own colour");
        assert_ne!(marker_u32, fill, "dark={dark}: the marker differs from the fill");
    }
}

/// BL5296 (review 2026-12-17-1401): the ring's corner is the pill's corner, concentric: at the pill's top-left corner the
/// ring covers the arc at the element radius and stops there - the pixel one step further out along the diagonal (in the
/// margin outside the pill) is not ring, and the ring's outer edge on the straight sides is the pill's edge.
#[test]
fn bl5296_ring_corner_is_concentric_with_the_pill_corner() {
    for theme in [Theme::dark(), Theme::light()] {
        let dark = theme.dark;
        let mut state = SettingsState::new();
        let ring = rgb_to_u32(sankasi_toolkit::controls::focus_ring_color(&theme));
        let buf = frame(&state, &theme, Some(state.active_panel_index()));
        let i = state.active_panel_index();
        let radius = sankasi_toolkit::controls::spec::radius("control");
        // the pill's top-left corner arc centre: (PILL_X + radius, pill_top + radius)
        let (ccx, ccy) = ((PILL_X + radius as i32) as f32, (row_y(i) + PILL_PAD_Y + radius as i32) as f32);
        let on_arc = |d: f32| {
            // the point on the 45-degree diagonal at distance `d` from the corner centre, toward the outside
            let (x, y) = (ccx - d / std::f32::consts::SQRT_2, ccy - d / std::f32::consts::SQRT_2);
            px(&buf, x as i32, y as i32) == ring
        };
        assert!(on_arc(radius - 0.5), "dark={dark}: the ring covers the pill's corner arc at its own radius");
        assert!(!on_arc(radius + 2.5), "dark={dark}: nothing is painted 2 px beyond the pill's corner");
    }
}

/// BL5296 (review 2026-12-17-1401): the leading marker still reads on the selected-and-focused row - the accent marker is
/// the brightest column left of the icon (x 12-14), it is not the ring's blue, and the ring stays on the pill's edge
/// (x 8-9), two clear columns away from the marker.
#[test]
fn bl5296_leading_marker_stays_clear_of_the_ring() {
    for theme in [Theme::dark(), Theme::light()] {
        let dark = theme.dark;
        let mut state = SettingsState::new();
        let i = state.active_panel_index();
        let marker = rgb_to_u32(sankasi_toolkit::controls::selection_indicator_color(&theme));
        let ring = rgb_to_u32(sankasi_toolkit::controls::focus_ring_color(&theme));
        let buf = frame(&state, &theme, Some(i));
        let bright = |x: i32| (row_y(i) + PILL_PAD_Y + 3..row_y(i) + PILL_PAD_Y + PILL_H - 3).filter(|&y| px(&buf, x, y) == marker).count();
        let at_marker = bright(12) + bright(13) + bright(14);
        assert!(at_marker >= 8, "dark={dark}: the accent marker reads at x 12-14 ({at_marker} px of marker)");
        assert_ne!(marker, ring, "dark={dark}: the marker is not the focus blue");
        // the row's interior (icon and label zone, x 10..230) carries no ring pixel at the row's mid-height
        for x in (PILL_X + BAND)..(PILL_X + PILL_W - BAND) {
            assert_ne!(px(&buf, x, row_y(i) + 18), ring, "dark={dark}: no ring pixel on the row at x {x}");
        }
    }
}

/// BL5296 (review 2026-12-17-1401, the review's motion note - "Focus should appear immediately without shifting the row
/// or card"): focusing another row leaves the previously selected row pixel-for-pixel identical to its unfocused frame
/// (the ring lives entirely inside the focused row), and the newly focused row changes only inside its own pill - the
/// rows above and below it, and the sidebar margins, are untouched.
#[test]
fn bl5296_focus_moves_without_touching_the_rows() {
    for theme in [Theme::dark(), Theme::light()] {
        let dark = theme.dark;
        let mut state = SettingsState::new();
        let a = state.active_panel_index();
        let n = state.panel_labels().len();
        let b = (a + 1) % n;
        let after = frame(&state, &theme, Some(b));
        let plain = frame(&state, &theme, None);
        let ring = rgb_to_u32(sankasi_toolkit::controls::focus_ring_color(&theme));
        // the row the focus left is identical to the unfocused frame, everywhere in the sidebar column except the
        // pill of the row that took the focus (whose ring is the only thing that may appear)
        let outside_b = |x: i32, y: i32| !(x >= PILL_X && x < PILL_X + PILL_W && y >= row_y(b) + PILL_PAD_Y && y < row_y(b) + PILL_PAD_Y + PILL_H);
        assert!((0..SIDEBAR_RIGHT).all(|x| (0..H as i32).all(|y| !outside_b(x, y) || px(&after, x, y) == px(&plain, x, y))),
            "dark={dark}: the row the focus left keeps its unfocused pixels when the focus moves");
        // the newly focused row: every changed pixel is inside its pill, and the band on its edge is the ring
        let top = row_y(b);
        let mid = top + PILL_PAD_Y + PILL_H / 2;
        assert_eq!(px(&after, PILL_X, mid), ring, "dark={dark}: the new row carries the ring flush at x 8-9");
        assert_eq!(px(&after, PILL_X + PILL_W - 1, mid), ring, "dark={dark}: the new row carries the ring flush at x 231");
        for y in (top - ROW_H)..(top + 2 * ROW_H) {
            for x in 0..SIDEBAR_RIGHT {
                let inside = x >= PILL_X && x < PILL_X + PILL_W && y >= top + PILL_PAD_Y && y < top + PILL_PAD_Y + PILL_H;
                if !inside && px(&plain, x, y) != px(&after, x, y) {
                    panic!("dark={dark}: focus moved a pixel ({x},{y}) outside the focused row's pill");
                }
            }
        }
        // the rows next to the focused one keep their unfocused pixels (the focused row's own pill excepted)
        let neighbour = if b + 1 < n { b + 1 } else { b - 1 };
        let ntop = row_y(neighbour);
        assert!((0..SIDEBAR_RIGHT).all(|x| (ntop - ROW_H..ntop + 2 * ROW_H).all(|y| !outside_b(x, y)
            || px(&after, x, y) == px(&plain, x, y))),
            "dark={dark}: the row next to the focused one is untouched");
        // with no focus at all, neither row shows any ring pixel
        for x in [PILL_X, PILL_X + PILL_W - 1] {
            assert_ne!(px(&plain, x, row_y(a) + 18), ring, "dark={dark}: unfocused row shows no ring at x {x}");
            assert_ne!(px(&plain, x, row_y(b) + 18), ring, "dark={dark}: unfocused row shows no ring at x {x}");
        }
    }
}

/// BL5296 (review 2026-12-17-1401 loop #110: "No Settings control or focus ring is visible"): on the shipped frame every
/// sidebar row of the shipped order is a visible control - its icon tile is drawn - and taking keyboard focus on it puts
/// the flush ring on its pill's edge, so Tabbing through the whole sidebar shows a ring on every row.
#[test]
fn bl5296_every_sidebar_row_is_a_visible_control_that_takes_the_ring() {
    for theme in [Theme::dark(), Theme::light()] {
        let dark = theme.dark;
        let mut state = SettingsState::new();
        let ring = rgb_to_u32(sankasi_toolkit::controls::focus_ring_color(&theme));
        let labels: Vec<String> = state.panel_labels().iter().map(|s| s.to_string()).collect();
        assert!(labels.len() >= 20, "dark={dark}: the shipped sidebar lists its panes ({} rows)", labels.len());
        for i in 0..labels.len() {
            let buf = frame(&state, &theme, Some(i));
            let top = row_y(i);
            let mid = top + PILL_PAD_Y + PILL_H / 2;
            assert_eq!(px(&buf, PILL_X, mid), ring, "dark={dark}: row {i} ({}) carries the flush ring at x 8", labels[i]);
            assert_eq!(px(&buf, PILL_X + PILL_W - 1, mid), ring, "dark={dark}: row {i} ({}) carries the flush ring at x 231", labels[i]);
            // the row is a drawn control, not blank sidebar: its band (icon tile, label) carries far more pixels than
            // the bare sidebar surface beside it
            let plain = frame(&state, &theme, None);
            // rows below the sidebar's visible band are not drawn (BL9028/BL5301 clip at the footer), so only a row
            // inside the band must show its content
            let visible = top >= 0 && top + ROW_H <= H as i32 - crate::panels::links_ui::FOOTER_H;
            let bare = px(&plain, 3, mid);
            let drawn = (PILL_X + 2..PILL_X + PILL_W - 2)
                .filter(|&x| (top + PILL_PAD_Y..top + PILL_PAD_Y + PILL_H).any(|y| px(&plain, x, y) != bare)).count();
            assert!(!visible || drawn >= 20, "dark={dark}: row {i} ({}) is a drawn control ({drawn} columns of content)", labels[i]);
        }
    }
}
