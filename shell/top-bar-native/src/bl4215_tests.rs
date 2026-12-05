//! BL4215 (notifications/tab-states, P3): notification centre tab selector has hover
//! and selected fills so both states are visible per design review §4. Source assertions
//! verify the shipped draw_tabs_on function in today_draw.rs and its wiring in draw.rs.

/// BL4215: draw_tabs_on accepts a hover_tab parameter for hover fill rendering.
#[test]
fn bl4215_draw_tabs_on_accepts_hover_tab_param() {
    let src = include_str!("today_draw.rs");
    let fn_sig = src.find("pub fn draw_tabs_on(")
        .expect("BL4215: draw_tabs_on must exist");
    let sig_end = src[fn_sig..].find(')')
        .map(|i| fn_sig + i)
        .expect("BL4215: draw_tabs_on signature must close");
    let sig = &src[fn_sig..sig_end];

    assert!(
        sig.contains("hover_tab: Option<usize>"),
        "BL4215: draw_tabs_on must accept hover_tab: Option<usize> parameter"
    );
}

/// BL4215: hover fill is drawn on non-selected tab using mix with 0.4 factor.
#[test]
fn bl4215_hover_fill_uses_mix_at_40_percent() {
    let src = include_str!("today_draw.rs");
    let fn_start = src.find("pub fn draw_tabs_on(")
        .expect("BL4215: draw_tabs_on must exist");
    // Find the next pub fn or end of function to bound the search.
    let fn_body_end = src[fn_start + 10..].find("\npub fn ")
        .map(|i| fn_start + 10 + i)
        .unwrap_or(src.len());
    let fn_body = &src[fn_start..fn_body_end];

    assert!(
        fn_body.contains("mix(trough, pal.hover, 0.4)"),
        "BL4215: hover fill must use mix(trough, pal.hover, 0.4) for 40% blend"
    );
}

/// BL4215: hover fill is only drawn when hovered tab differs from selected tab.
#[test]
fn bl4215_hover_fill_skips_selected_tab() {
    let src = include_str!("today_draw.rs");
    let fn_start = src.find("pub fn draw_tabs_on(")
        .expect("BL4215: draw_tabs_on must exist");
    let fn_body_end = src[fn_start + 10..].find("\npub fn ")
        .map(|i| fn_start + 10 + i)
        .unwrap_or(src.len());
    let fn_body = &src[fn_start..fn_body_end];

    assert!(
        fn_body.contains("hi != selected_idx"),
        "BL4215: hover fill must skip when hovered tab equals selected tab"
    );
}

/// BL4215: draw.rs computes hover_tab from pointer position via tab_hit.
#[test]
fn bl4215_draw_rs_computes_hover_tab_from_pointer() {
    let src = include_str!("draw.rs");
    assert!(
        src.contains("let hover_tab") && src.contains("tab_hit(pw, px, py)"),
        "BL4215: draw.rs must compute hover_tab from pointer via tab_hit"
    );
}

/// BL4215: draw.rs passes hover_tab to draw_tabs_on.
#[test]
fn bl4215_draw_rs_passes_hover_tab_to_draw_tabs_on() {
    let src = include_str!("draw.rs");
    assert!(
        src.contains("draw_tabs_on(&mut pixmap, &mut state.text, &pal, trough, pw, tab_pos, scale, hover_tab)"),
        "BL4215: draw.rs must pass hover_tab to draw_tabs_on"
    );
}

/// BL4215: comment references BL4215 and §4 tab states.
#[test]
fn bl4215_comment_references_spec() {
    let src = include_str!("today_draw.rs");
    assert!(
        src.contains("BL4215") && src.contains("§4"),
        "BL4215: code must have BL4215 comment referencing §4 tab states"
    );
}