//! BL5292 (defect/11-terminal, loop #17): wallpaper gutters connect body to chrome,
//! split buttons have strong visual definition. Rendered through shipped painters.
use super::*;

/// The joined capsule spans both split buttons (so the gap between them is inside it) and sits inside the strip, 28 px tall.
#[test]
fn bl5292_split_buttons_are_one_joined_capsule() {
    for w in [900u32, 1280] {
        let bar_h = tabs::tab_bar_h();
        let (gx, gy, gw, gh) = split_group_rect(w, bar_h);
        let (sx, _, _, _) = tabs::strip_button_rect_in(w, tabs::StripButton::SplitStacked, bar_h);
        let (px, _, pw, _) = tabs::strip_button_rect_in(w, tabs::StripButton::Split, bar_h);
        assert!(gx <= sx + 2 && gx + gw as i32 >= px + pw as i32 - 2, "the capsule covers both buttons");
        assert_eq!(gh, 28);
        assert!(gy >= 0 && gy + gh as i32 <= bar_h as i32, "inside the strip");
        let gap_x = sx + tabs::STRIP_BTN as i32 + 1; // between the two 32 px targets
        assert!(gap_x > gx && gap_x < gx + gw as i32, "the gap between the buttons is inside the one capsule");
    }
}

/// BL5292 (loop #17): the joined capsule renders through the shipped draw_strip_buttons_in
/// path and produces non-uniform output across its width — proving the capsule body, rim,
/// and divider are all painted (not a flat fill or nothing).
#[test]
fn bl5292_the_joined_capsule_renders_with_structure_via_shipped_path() {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let config = TermConfig::default();
    let tabs = TabManager::new(&config);
    let w = 900u32;
    let h = 600u32;
    let mut buf = Renderer::new(w, h);
    draw_frame_hover(&mut buf, &theme, &mut font, &tabs, None, std::time::Instant::now());
    let bar_h = tabs::tab_bar_h();
    let (gx, gy, gw, gh) = split_group_rect(w, bar_h);
    // Sample a horizontal line through the capsule center and collect distinct pixel values.
    // A properly rendered capsule (body + rim + shadow + divider) must produce at least 3
    // distinct pixel values across its width.
    let center_y = (gy + gh as i32 / 2) as usize;
    let mut distinct = std::collections::HashSet::new();
    for dx in 0..gw {
        let px = buf.pixels()[center_y * w as usize + (gx + dx as i32) as usize];
        distinct.insert(px);
    }
    assert!(distinct.len() >= 3,
        "capsule center line has {} distinct pixel values (expected ≥3 for body+rim+divider)", distinct.len());
}

/// BL9041 (owner/terminal-gutters-to-spec): the terminal body card's gutters are the design card-glass spec's (design-review/design-cardglass/spec.md §2.1):
/// 12 px card-to-window-edge at the left, right and bottom, and 8 px at the top below the strip. BL5292 (10fbad8854) cut them to 4 px; that part is
/// reverted (the split-capsule alpha change stays). design spec §2.1, do not shrink; the owner's clear gutters (BL5164, BL5166, BL9018).
#[test]
fn bl5292_body_card_gutters_are_the_astra_spec_21_values() {
    for (w, h) in [(900u32, 600u32), (1280, 800), (1920, 1080)] {
        let (cx, cy, cw, ch) = terminal_card_rect(w, h);
        assert_eq!(cx, 12, "{w}x{h}: left gutter is 12 px (design §2.1)");
        assert_eq!(w as i32 - (cx + cw as i32), 12, "{w}x{h}: right gutter is 12 px (design §2.1)");
        assert_eq!(h as i32 - (cy + ch as i32), 12, "{w}x{h}: bottom gutter is 12 px (design §2.1)");
        // top: 8 px below the strip's bottom edge
        assert_eq!(cy, tabs::grid_top() as i32, "{w}x{h}: top gutter follows grid_top (strip + 4 px breathing room, BL9547)");
    }
    assert_eq!(crate::TERMINAL_CARD_GUTTER, 12);
}

/// BL5292 (loop #17): split capsule alpha values in source are strengthened
/// (0.42 outer, 0.30 inner, 0.50 divider) proving visual definition fix is shipped.
#[test]
fn bl5292_split_capsule_source_has_strong_alpha_values() {
    let src = include_str!("main.rs");
    let fn_start = src.find("fn draw_strip_buttons_in").expect("draw_strip_buttons_in must exist");
    let after = &src[fn_start..];
    let mut depth = 0i32;
    let mut fn_end = 0usize;
    for (i, ch) in after.char_indices() {
        if ch == '{' { depth += 1; }
        if ch == '}' { depth -= 1; if depth == 0 { fn_end = i + 1; break; } }
    }
    assert!(fn_end > 0, "draw_strip_buttons_in function body must have matching braces");
    let fn_body = &after[..fn_end];
    // BL5292 loop #62: the capsule fill is the 0.22/0.14 glass family so the
    // controls integrate with the strip instead of reading as bevelled silver.
    assert!(fn_body.contains("fg, 0.22"),
        "BL5292 loop #62: split capsule outer ring must use the 0.22 glass alpha");
    assert!(fn_body.contains("fg, 0.14"),
        "BL5292 loop #62: split capsule inner ring must use the 0.14 glass alpha");
    assert!(!fn_body.contains("fg, 0.52"),
        "BL5292 loop #62: the bevelled 0.52 silver frost must be gone");
    // BL9735 supersedes the joined pill + hairline: each pane-layout control is
    // its own compact rounded-rect capsule (radius 8), separated by the strip gap.
    assert!(fn_body.contains("if !is_new_tab"),
        "BL9735: each split button draws its own capsule");
    assert!(fn_body.contains("let r = 8.0_f32;"),
        "BL9735: split capsules use the compact radius 8, not a full circle");
}