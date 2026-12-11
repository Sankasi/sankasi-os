//! BL5217 (astra27/wifi-popover-missing): the Wi-Fi popover opens as a populated
//! network list in liquid glass, anchored 8 px below the bar, not as a bare tooltip.

/// BL5217: the popup margin uses BAR_HEIGHT + 8 (not +4) so the popover sits
/// 8 px below the bar, matching the review's anchor-to-trigger spec.
#[test]
fn bl5217_wifi_popover_anchors_8px_below_the_bar() {
    let src = include_str!("popup.rs");
    // The set_margin call must carry BAR_HEIGHT + 8, not +4.
    assert!(
        src.contains("BAR_HEIGHT as i32 + 8"),
        "BL5217: the popup top margin must be BAR_HEIGHT + 8 px"
    );
    // The old 4 px gap must be gone from the margin line (it may still appear
    // in comments elsewhere, so check specifically the set_margin context).
    let margin_ctx = src.find("set_margin").expect("set_margin must exist");
    let line_start = src[..margin_ctx].rfind('\n').unwrap_or(0);
    let line_end = src[margin_ctx..].find('\n').map(|i| margin_ctx + i).unwrap_or(src.len());
    let margin_line = &src[line_start..line_end];
    assert!(
        !margin_line.contains("+ 4"),
        "BL5217: the margin line must not contain the old +4 gap: {}",
        margin_line
    );
}

/// BL5217: the Wi-Fi popover draw arm produces connection rows, signal bars,
/// and the airplane toggle — not an empty or tooltip-only surface.
#[test]
fn bl5217_wifi_popover_draws_connection_list_and_toggles() {
    let src = include_str!("draw.rs");
    let wifi_arm = src.find("PopupKind::WifiMenu =>").expect("WifiMenu arm must exist");
    // The WifiMenu arm is large (~5000+ chars); search a generous window.
    let body = &src[wifi_arm..wifi_arm.min(src.len()).saturating_add(12000).min(src.len())];
    // Connection list: SSID text is drawn per row.
    assert!(
        body.contains("ssid"),
        "BL5217: the WifiMenu arm must draw SSID labels for each network row"
    );
    // Signal bars: four bars per row.
    assert!(
        body.contains("signal") && body.contains("lit"),
        "BL5217: the WifiMenu arm must draw signal strength bars"
    );
    // Airplane mode toggle row: the arm calls draw_airplane_row.
    assert!(
        body.contains("draw_airplane_row"),
        "BL5217: the WifiMenu arm must call draw_airplane_row for the airplane toggle"
    );
    // Network settings link at the bottom.
    assert!(
        body.contains("Network settings") || body.contains("lay.link"),
        "BL5217: the WifiMenu arm must draw the Network settings action link"
    );
}

/// BL5217: the Wi-Fi popover uses the control_centre liquid glass material
/// (blur 40-60, sat 1.4-1.8, tint 0.25-0.40, rim light), not the generic popover.
#[test]
fn bl5217_wifi_popover_uses_control_centre_glass_material() {
    let src = include_str!("draw.rs");
    // The material selection for WifiMenu must map to "control_centre".
    let mat_line = src.find("\"control_centre\"").expect("control_centre material must be referenced");
    // Find the surrounding context to confirm WifiMenu is included.
    let ctx_start = mat_line.saturating_sub(300);
    let ctx = &src[ctx_start..mat_line + 50];
    assert!(
        ctx.contains("WifiMenu"),
        "BL5217: WifiMenu must be mapped to the control_centre glass material"
    );
}