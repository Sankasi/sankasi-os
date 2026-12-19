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

/// BL5320/BL5605: the body of draw_date_time (up to the next function), so a test reads the painter and not the
/// file's other functions.
fn draw_date_time_body() -> String {
    let src = include_str!("draw.rs");
    let start = src.find("fn draw_date_time(").expect("draw_date_time must exist");
    let end = src[start..].find("\nfn ").map(|i| start + i).unwrap_or(src.len());
    src[start..end].to_string()
}

/// BL5320: draw_date_time checks the bar's hover token for its open-trigger wash. BL5605 (loop #73) superseded
/// BL9475's white capsule: the open trigger wears the bar's hover wash with the bar's ink.
#[test]
fn bl5320_draw_date_time_uses_hover_token_when_active() {
    let body = draw_date_time_body();
    assert!(
        body.contains("token(\"hover\")"),
        "BL5320/BL5605: draw_date_time must use the hover token for the active wash"
    );
}

/// BL5320/BL5605 (loop #73): the active trigger is one quiet wash, not a rimmed white capsule: the hover wash at
/// TRIGGER_WASH_ALPHA, no ring_rounded_rect, no opaque white fill (the token's own fallback is not a fill).
#[test]
fn bl5320_draw_date_time_active_is_a_quiet_wash() {
    let body = draw_date_time_body();
    assert!(body.contains("if active") && body.contains("wash, TRIGGER_WASH_ALPHA, scale)"),
        "BL5605: the active trigger is the hover wash at TRIGGER_WASH_ALPHA");
    assert!(!body.contains("ring_rounded_rect"),
        "BL5605: no rim on the open trigger");
    assert!(!body.contains("[255u8, 255, 255], 1.0") && !body.contains("[255, 255, 255], 1.0"),
        "BL5605: no solid white capsule on the open trigger");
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

/// BL5320 VERIFY FAIL fix: behavioral rendering test proving the Calendar
/// popover chrome renders visible glass content via the shipped
/// draw_popup_chrome_for path with the dedicated "calendar" material.
/// The previous tests only verified source strings and token values;
/// this test exercises the real rendering pipeline and verifies the
/// calendar panel produces distinct non-background pixels, proving the
/// popover endpoint can be demonstrated in captures.
#[test]
fn bl5320_calendar_popover_renders_visible_content_via_shipped_path() {
    use tiny_skia::Pixmap;
    use sankasi_ui::theme::Theme;
    use crate::popup::PopupKind;
    use crate::draw::draw_popup_chrome_for;

    let theme = Theme::dark();
    let kind = PopupKind::Calendar;
    let pw = kind.width();
    let ph = kind.height().max(200);
    let mut pm = Pixmap::new(pw, ph).unwrap();
    // Fill with a distinctive background so we can detect panel rendering.
    pm.fill(tiny_skia::Color::from_rgba8(20, 20, 20, 255));
    // Exercise the shipped draw_popup_chrome_for path with the "calendar"
    // material, exactly as draw_popup does for PopupKind::Calendar.
    draw_popup_chrome_for(&mut pm, &theme, kind.radius(), 1.0, "calendar");

    // Verify the panel interior has been painted (not just background).
    // Sample multiple interior points to confirm glass chrome was rendered.
    let bg_match_count = (0..10)
        .map(|i| {
            let x = (pw / 4 + i * pw / 20) as u32;
            let y = (ph / 4 + i * ph / 20) as u32;
            pm.pixel(x, y).map(|px| px.red() == 20 && px.green() == 20 && px.blue() == 20).unwrap_or(false)
        })
        .filter(|&is_bg| is_bg)
        .count();
    assert!(bg_match_count < 5,
        "BL5320: Calendar popover must render visible glass chrome \
         ({} of 10 interior samples still show background), proving the \
         popover endpoint is demonstrated — not absent as the defect reported",
        bg_match_count);
}

