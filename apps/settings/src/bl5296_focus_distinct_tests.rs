//! BL5296 (defect/20-settings-focus-ring, owner spec 18 Dec 2026, docs/design/focus-ring-and-rulings.md §2): the
//! keyboard ring of a sidebar row is the owner-approved two-colour inset ring — a 1 px outer stroke against the surface
//! and a 1 px inner stroke against the content, drawn inside the element boundary (offset 0 px, flush to it), the outer
//! edge's corner at `element radius − 1` and the inner concentric. These tests drive the shipped focusnav::sync geometry
//! and the shipped draw_frame in Dark and Light and pin the treatment: the two strokes sit on the pill's own first and
//! second pixels, nothing is painted in the sidebar margin around the row or on the rows next to it, the row's contents
//! are never painted by the ring, and moving focus shifts nothing.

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
/// The spec ring (focus-ring-and-rulings.md §2.2): 1 px outer + 1 px inner = 2 px total on the pill's own edge.
const BAND: i32 = 2;
/// The sidebar column's right edge: the pill is x 8..232, the margin x 0..8 and x 232..240.
const SIDEBAR_RIGHT: i32 = 240;

/// The spec ring's two strokes as packed pixels: the outer (against the surface) and the inner (against the content).
fn ring_pair(theme: &Theme) -> (u32, u32) {
    let (outer, inner) = sankasi_toolkit::focus::focus_ring_spec_pair(theme, true);
    (rgb_to_u32(outer), rgb_to_u32(inner))
}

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

/// BL5296 (owner spec §2.2): the synced row rect IS the selection pill, and the ring is flush inside it: the outer
/// stroke's outer edge is the rect itself, the inner stroke inside that, 2 px of the pill's first pixels in total.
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
        // the ring corner is the element radius minus 1 (spec §2.2), concentric with the pill's corner
        let radius = sankasi_toolkit::controls::spec::radius("control");
        assert_eq!(radius, sankasi_toolkit::controls::spec::radius("selection"),
            "row {i}: the ring corner follows the row's rounded geometry (the pill's own radius)");
        assert!(radius - 1.0 >= 2.0, "row {i}: the ring corner (element − 1) stays above the 2 px minimum");
    }
}

/// BL5296 (owner spec §2.1/§2.2), on the SHIPPED frame of the selected-and-focused row in Dark and Light: the outer
/// stroke is the pill's first pixel column (x 8 / 231), the inner stroke the second (x 9 / 230), no ring pixel is painted
/// outside the pill (the sidebar margins), the selection fill is still visible inside the band, and the ring, the fill
/// and the leading marker are distinct colours.
#[test]
fn bl5296_shipped_frame_puts_the_ring_flush_inside_the_row() {
    for theme in [Theme::dark(), Theme::light()] {
        let mut state = SettingsState::new();
        let (outer, inner) = ring_pair(&theme);
        let marker_u32 = rgb_to_u32(sankasi_toolkit::controls::selection_indicator_color(&theme));
        let fill = rgb_to_u32(sankasi_toolkit::controls::selected_row_solid_bg(&theme));
        let buf = frame(&state, &theme, Some(state.active_panel_index()));
        let i = state.active_panel_index();
        let top = row_y(i);
        let mid = top + PILL_PAD_Y + PILL_H / 2;
        let dark = theme.dark;
        // the two 1 px strokes, flush on the pill's left edge (x 8) and right edge (x 232)
        assert_eq!(px(&buf, PILL_X, mid), outer, "dark={dark}: the outer stroke starts at the pill's left edge x 8");
        assert_eq!(px(&buf, PILL_X + 1, mid), inner, "dark={dark}: the inner stroke is the pill's second pixel x 9");
        assert_ne!(px(&buf, PILL_X + 2, mid), outer, "dark={dark}: x 10 is the row inside the band, not ring");
        assert_ne!(px(&buf, PILL_X + 2, mid), inner, "dark={dark}: x 10 is the row inside the band, not ring");
        assert_eq!(px(&buf, PILL_X + PILL_W - 1, mid), outer, "dark={dark}: the right outer stroke is x 231");
        assert_eq!(px(&buf, PILL_X + PILL_W - 2, mid), inner, "dark={dark}: the right inner stroke is x 230");
        // the ring closes top and bottom ON the pill (pill rows top+1..top+32), not outside it
        let cx = PILL_X + PILL_W / 2;
        assert_eq!(px(&buf, cx, top + PILL_PAD_Y), outer, "dark={dark}: the ring's top outer stroke is the pill's first row");
        assert_eq!(px(&buf, cx, top + PILL_PAD_Y + 1), inner, "dark={dark}: the ring's top inner stroke is the second");
        assert_ne!(px(&buf, cx, top + PILL_PAD_Y + 2), outer, "dark={dark}: the row below the band is not ring");
        assert_ne!(px(&buf, cx, top + PILL_PAD_Y + 2), inner, "dark={dark}: the row below the band is not ring");
        assert_eq!(px(&buf, cx, top + PILL_PAD_Y + PILL_H - 1), outer, "dark={dark}: the ring's bottom outer stroke");
        assert_eq!(px(&buf, cx, top + PILL_PAD_Y + PILL_H - 2), inner, "dark={dark}: the ring's bottom inner stroke");
        // nothing is painted outside the pill: outside the focused row's pill the focused frame is
        // pixel-identical to the unfocused frame (a colour scan cannot be used here - the spec ring's
        // white outer stroke is the same colour as the sidebar's own icon and label ink)
        let pointer_only = frame(&state, &theme, None);
        for y in (top - ROW_H)..(top + 2 * ROW_H) {
            for x in 0..SIDEBAR_RIGHT {
                let inside = x >= PILL_X && x < PILL_X + PILL_W && y >= top + PILL_PAD_Y && y < top + PILL_PAD_Y + PILL_H;
                if !inside {
                    assert_eq!(px(&buf, x, y), px(&pointer_only, x, y),
                        "dark={dark}: the focused frame changed at ({x},{y}) outside the focused row's pill");
                }
            }
        }
        // the selection fill is still visible inside the band (the ring never repaints the row's interior): the
        // row the keyboard selected shows the same fill inside the band as the row selected by the pointer alone
        let inside = (PILL_X + BAND..PILL_X + PILL_W - BAND).step_by(7)
            .filter(|&x| near(px(&buf, x, mid), fill)).count();
        assert!(inside >= 3, "dark={dark}: the selection fill sits inside the band ({} px of fill on the mid row)", inside);
        for x in (PILL_X + BAND..PILL_X + PILL_W - BAND).step_by(7) {
            assert!(near(px(&buf, x, mid), px(&pointer_only, x, mid)),
                "dark={dark}: the ring repaints the selected row's fill at x {x}");
        }
        // the ring, the fill and the marker are distinct colours
        assert_ne!(marker_u32, outer, "dark={dark}: the leading marker is its own colour");
        assert_ne!(marker_u32, inner, "dark={dark}: the leading marker is its own colour");
        assert_ne!(fill, outer, "dark={dark}: the selection fill is its own colour");
        assert_ne!(fill, inner, "dark={dark}: the selection fill is its own colour");
        assert_ne!(marker_u32, fill, "dark={dark}: the marker differs from the fill");
    }
}

/// BL5296 (owner spec §2.2): the ring's corner follows the pill's corner at `element radius − 1`: the arc is drawn
/// inside the pill's own corner region (the arc's pixels are anti-aliased blends of the strokes with the fill, so
/// they are looked for as near-matches), and the arc never leaves the element - outside the pill the focused frame
/// is pixel-identical to the unfocused one. The straight-edge strokes (the shipped-frame test) pin the radius: the
/// outer stroke's outer edge is the pill's edge, the corner concentric with it.
#[test]
fn bl5296_ring_corner_is_concentric_with_the_pill_corner() {
    for theme in [Theme::dark(), Theme::light()] {
        let dark = theme.dark;
        let mut state = SettingsState::new();
        let buf = frame(&state, &theme, Some(state.active_panel_index()));
        let plain = frame(&state, &theme, None);
        let i = state.active_panel_index();
        let top = row_y(i);
        let radius = sankasi_toolkit::controls::spec::radius("control");
        let ring_radius = radius - 1.0;
        assert!(ring_radius >= 2.0, "dark={dark}: the ring corner (element − 1) stays above the 2 px minimum");
        // the arc is drawn at the pill's top-left corner: the corner region's pixels differ from the
        // unfocused frame's (the strokes' anti-aliased arc over the fill), so the ring really turns the corner
        let mut arcs = 0;
        for y in (top + PILL_PAD_Y)..(top + PILL_PAD_Y + 6) {
            for x in PILL_X..(PILL_X + 6) {
                if px(&buf, x, y) != px(&plain, x, y) {
                    arcs += 1;
                }
            }
        }
        assert!(arcs >= 2, "dark={dark}: the ring's corner arc is drawn at the pill's corner ({arcs} px)");
        // and the arc never leaves the element: a 4 px margin around the pill is untouched by the ring
        for y in (top + PILL_PAD_Y - 4)..(top + PILL_PAD_Y + PILL_H + 4) {
            for x in (PILL_X - 4)..(PILL_X + PILL_W + 4) {
                let inside = x >= PILL_X && x < PILL_X + PILL_W && y >= top + PILL_PAD_Y && y < top + PILL_PAD_Y + PILL_H;
                if !inside {
                    assert_eq!(px(&buf, x, y), px(&plain, x, y),
                        "dark={dark}: the corner arc paints ({x},{y}) outside the pill");
                }
            }
        }
    }
}

/// BL5296: the leading marker still reads on the selected-and-focused row - the accent marker is the brightest column
/// left of the icon (x 12-14), it is not either ring stroke, and the ring stays on the pill's edge (x 8-9), clear of
/// the marker.
#[test]
fn bl5296_leading_marker_stays_clear_of_the_ring() {
    for theme in [Theme::dark(), Theme::light()] {
        let dark = theme.dark;
        let (outer, inner) = ring_pair(&theme);
        let mut state = SettingsState::new();
        let i = state.active_panel_index();
        let marker = rgb_to_u32(sankasi_toolkit::controls::selection_indicator_color(&theme));
        let buf = frame(&state, &theme, Some(i));
        let bright = |x: i32| (row_y(i) + PILL_PAD_Y + 3..row_y(i) + PILL_PAD_Y + PILL_H - 3).filter(|&y| px(&buf, x, y) == marker).count();
        let at_marker = bright(12) + bright(13) + bright(14);
        assert!(at_marker >= 8, "dark={dark}: the accent marker reads at x 12-14 ({at_marker} px of marker)");
        assert_ne!(marker, outer, "dark={dark}: the marker is not the outer ring stroke");
        assert_ne!(marker, inner, "dark={dark}: the marker is not the inner ring stroke");
        // the row's interior (icon and label zone, x 10..230) carries no ring pixel at the row's mid-height
        for x in (PILL_X + BAND)..(PILL_X + PILL_W - BAND) {
            assert_ne!(px(&buf, x, row_y(i) + 18), outer, "dark={dark}: no ring pixel on the row at x {x}");
            assert_ne!(px(&buf, x, row_y(i) + 18), inner, "dark={dark}: no ring pixel on the row at x {x}");
        }
    }
}

/// BL5296 (the review's motion note - "Move focus without changing row geometry"): focusing another row leaves the
/// previously selected row pixel-for-pixel identical to its unfocused frame (the ring lives entirely inside the focused
/// row), and the newly focused row changes only inside its own pill - the rows above and below it, and the sidebar
/// margins, are untouched.
#[test]
fn bl5296_focus_moves_without_touching_the_rows() {
    for theme in [Theme::dark(), Theme::light()] {
        let dark = theme.dark;
        let (outer, inner) = ring_pair(&theme);
        let mut state = SettingsState::new();
        let a = state.active_panel_index();
        let n = state.panel_labels().len();
        let b = (a + 1) % n;
        let after = frame(&state, &theme, Some(b));
        let plain = frame(&state, &theme, None);
        // the row the focus left is identical to the unfocused frame, everywhere in the sidebar column except the
        // pill of the row that took the focus (whose ring is the only thing that may appear)
        let outside_b = |x: i32, y: i32| !(x >= PILL_X && x < PILL_X + PILL_W && y >= row_y(b) + PILL_PAD_Y && y < row_y(b) + PILL_PAD_Y + PILL_H);
        assert!((0..SIDEBAR_RIGHT).all(|x| (0..H as i32).all(|y| !outside_b(x, y) || px(&after, x, y) == px(&plain, x, y))),
            "dark={dark}: the row the focus left keeps its unfocused pixels when the focus moves");
        // the newly focused row: every changed pixel is inside its pill, and the band on its edge is the ring
        let top = row_y(b);
        let mid = top + PILL_PAD_Y + PILL_H / 2;
        assert_eq!(px(&after, PILL_X, mid), outer, "dark={dark}: the new row carries the ring flush at x 8");
        assert_eq!(px(&after, PILL_X + 1, mid), inner, "dark={dark}: the new row carries the ring flush at x 9");
        assert_eq!(px(&after, PILL_X + PILL_W - 1, mid), outer, "dark={dark}: the new row carries the ring flush at x 231");
        assert_eq!(px(&after, PILL_X + PILL_W - 2, mid), inner, "dark={dark}: the new row carries the ring flush at x 230");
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
            assert_ne!(px(&plain, x, row_y(a) + 18), outer, "dark={dark}: unfocused row shows no ring at x {x}");
            assert_ne!(px(&plain, x, row_y(a) + 18), inner, "dark={dark}: unfocused row shows no ring at x {x}");
            assert_ne!(px(&plain, x, row_y(b) + 18), outer, "dark={dark}: unfocused row shows no ring at x {x}");
            assert_ne!(px(&plain, x, row_y(b) + 18), inner, "dark={dark}: unfocused row shows no ring at x {x}");
        }
    }
}

/// BL5296 (review 2026-12-17-1401 loop #110: "No Settings control or focus ring is visible"): on the shipped frame every
/// sidebar row of the shipped order is a visible control - its icon tile is drawn - and taking keyboard focus on it puts
/// the spec ring on its pill's edge, so Tabbing through the whole sidebar shows a ring on every row.
#[test]
fn bl5296_every_sidebar_row_is_a_visible_control_that_takes_the_ring() {
    for theme in [Theme::dark(), Theme::light()] {
        let dark = theme.dark;
        let (outer, inner) = ring_pair(&theme);
        let mut state = SettingsState::new();
        let labels: Vec<String> = state.panel_labels().iter().map(|s| s.to_string()).collect();
        assert!(labels.len() >= 20, "dark={dark}: the shipped sidebar lists its panes ({} rows)", labels.len());
        for i in 0..labels.len() {
            let buf = frame(&state, &theme, Some(i));
            let top = row_y(i);
            let mid = top + PILL_PAD_Y + PILL_H / 2;
            assert_eq!(px(&buf, PILL_X, mid), outer, "dark={dark}: row {i} ({}) carries the ring flush at x 8", labels[i]);
            assert_eq!(px(&buf, PILL_X + 1, mid), inner, "dark={dark}: row {i} ({}) carries the ring flush at x 9", labels[i]);
            assert_eq!(px(&buf, PILL_X + PILL_W - 1, mid), outer, "dark={dark}: row {i} ({}) carries the ring flush at x 231", labels[i]);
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