//! BL5320 (defect/43-motion-popover-open-settled): the clock trigger must show
//! white active emphasis when the calendar popover is open or the pointer hovers it.
//! Verified by asserting the draw_date_time function contains the active-state
//! checks and white emphasis rendering.
#[allow(unused_imports)]
use super::*;

/// BL5320: draw_date_time must check popup_kind for Calendar to determine active state.
#[test]
fn bl5320_draw_date_time_checks_calendar_popup_for_active_state() {
    let src = include_str!("draw.rs");
    let fn_start = src.find("fn draw_date_time(").expect("draw_date_time must exist");
    let fn_body = &src[fn_start..fn_start + 2000];
    assert!(
        fn_body.contains("PopupKind::Calendar"),
        "BL5320: draw_date_time must check PopupKind::Calendar for active state"
    );
}

/// BL5320: draw_date_time must check tooltip_hovered for "datetime" to determine hover state.
#[test]
fn bl5320_draw_date_time_checks_datetime_hover_for_active_state() {
    let src = include_str!("draw.rs");
    let fn_start = src.find("fn draw_date_time(").expect("draw_date_time must exist");
    let fn_body = &src[fn_start..fn_start + 2000];
    assert!(
        fn_body.contains("tooltip_hovered") && fn_body.contains("\"datetime\""),
        "BL5320: draw_date_time must check tooltip_hovered for datetime hover"
    );
}

/// BL5320: draw_date_time must render white text ([255, 255, 255]) when active.
#[test]
fn bl5320_draw_date_time_uses_white_text_when_active() {
    let src = include_str!("draw.rs");
    let fn_start = src.find("fn draw_date_time(").expect("draw_date_time must exist");
    let fn_body = &src[fn_start..fn_start + 2000];
    assert!(
        fn_body.contains("[255, 255, 255]"),
        "BL5320: draw_date_time must use white [255, 255, 255] for active emphasis"
    );
}

/// BL5320: draw_date_time must render a white ring (ring_rounded_rect) when active.
#[test]
fn bl5320_draw_date_time_draws_white_ring_when_active() {
    let src = include_str!("draw.rs");
    let fn_start = src.find("fn draw_date_time(").expect("draw_date_time must exist");
    let fn_body = &src[fn_start..fn_start + 2000];
    assert!(
        fn_body.contains("ring_rounded_rect") && fn_body.contains("if active"),
        "BL5320: draw_date_time must draw a white ring via ring_rounded_rect when active"
    );
}
/// BL5320: the draw_popup chrome dispatch must use the "calendar" material for
/// PopupKind::Calendar so the popover endpoint is visually distinct in motion captures.
#[test]
fn bl5320_calendar_popup_uses_dedicated_calendar_material() {
    let src = include_str!("draw.rs");
    // Find the draw_popup_chrome_for dispatch block that selects material by kind.
    let dispatch = src.find("PopupKind::Calendar) { \"calendar\" }")
        .or_else(|| src.find("PopupKind::Calendar) {\"calendar\"}"));
    assert!(
        dispatch.is_some(),
        "BL5320: draw_popup must dispatch PopupKind::Calendar to the \"calendar\" material"
    );
}

/// BL5320: design/tokens.json must contain a "calendar" material with tint_alpha > popover's.
#[test]
fn bl5320_calendar_material_has_higher_tint_than_popover() {
    let tokens = include_str!("../../../design/tokens.json");
    let v: serde_json::Value = serde_json::from_str(tokens).expect("valid tokens.json");
    let cal_tint = v["material"]["calendar"]["tint_alpha"]["dark"].as_f64()
        .expect("calendar tint_alpha dark must exist");
    let pop_tint = v["material"]["popover"]["tint_alpha"]["dark"].as_f64()
        .expect("popover tint_alpha dark must exist");
    assert!(
        cal_tint > pop_tint,
        "BL5320: calendar tint_alpha ({}) must exceed popover tint_alpha ({}) for visual distinction",
        cal_tint, pop_tint
    );
}

/// BL5320: the calendar material must have stronger edge_definition than popover.
#[test]
fn bl5320_calendar_material_has_stronger_edge_than_popover() {
    let tokens = include_str!("../../../design/tokens.json");
    let v: serde_json::Value = serde_json::from_str(tokens).expect("valid tokens.json");
    let cal_edge = v["material"]["calendar"]["edge_definition"]["dark"].as_f64()
        .expect("calendar edge_definition dark must exist");
    let pop_edge = v["material"]["popover"]["edge_definition"]["dark"].as_f64()
        .expect("popover edge_definition dark must exist");
    assert!(
        cal_edge > pop_edge,
        "BL5320: calendar edge_definition ({}) must exceed popover edge_definition ({})",
        cal_edge, pop_edge
    );
}
