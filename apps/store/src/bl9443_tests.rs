//! BL9443 (astra53/store-open-state-foreground): Open button foreground resolution.
//!
//! Tests that:
//! 1. Open button uses accent_fg for label colour in all states.
//! 2. Open button enforces 32 px minimum height.
//! 3. Open button uses 13 px text size.
//! 4. Pressed state resolves fill from accent (not hover variant).

/// BL9443: Open button must use accent_fg token for label foreground,
/// ensuring ≥4.5:1 contrast against accent fill in rest, hover and pressed.
#[test]
fn bl9443_open_button_uses_accent_fg() {
    let src = include_str!("design.rs");
    let marker = src.find("BL9443 (astra53/store-open-state-foreground)")
        .expect("BL9443: comment marker must exist in button_outlined");
    let block = &src[marker..(marker + 800).min(src.len())];
    assert!(block.contains("accent_fg"),
        "BL9443: Open button must resolve foreground from accent_fg token");
    assert!(block.contains("theme.token(\"accent_fg\")"),
        "BL9443: must look up accent_fg via theme.token()");
}

/// BL9443: Open button must enforce 32 px minimum height so the capsule
/// has adequate vertical space for 13 px text plus padding.
#[test]
fn bl9443_open_button_minimum_height_32px() {
    let src = include_str!("design.rs");
    let marker = src.find("BL9443: enforce 32 px minimum height")
        .expect("BL9443: minimum height comment must exist");
    let block = &src[marker.saturating_sub(50)..(marker + 200).min(src.len())];
    assert!(block.contains(".max(32)"),
        "BL9443: Open button height must enforce .max(32)");
}

/// BL9443: Open button must use 13 px text size via FontCache::new(13.0),
/// not the headline role which could render at wrong size/weight.
#[test]
fn bl9443_open_button_uses_13px_text() {
    let src = include_str!("design.rs");
    let marker = src.find("BL9443: 13 px text for Open label")
        .expect("BL9443: 13 px text comment must exist");
    let block = &src[marker..(marker + 400).min(src.len())];
    assert!(block.contains("FontCache::new(13.0)"),
        "BL9443: Open button must create FontCache at 13.0 px");
    // Must NOT use the headline role typography for Open label.
    assert!(!block.contains("Role::Headline"),
        "BL9443: Open button must not use headline role (wrong size/weight)");
}

/// BL9443: pressed state must resolve fill from accent (not accent_hover),
/// ensuring the label stays visible against the darker pressed fill.
#[test]
fn bl9443_pressed_state_uses_accent_not_hover() {
    let src = include_str!("design.rs");
    let marker = src.find("BL9443 (astra53/store-open-state-foreground)")
        .expect("BL9443: comment marker must exist");
    let block = &src[marker..(marker + 600).min(src.len())];
    assert!(block.contains("buf.press.state(rect).pressed"),
        "BL9443: must check pressed state for fill resolution");
    // The pressed branch must use `accent`, not `accent_hover`.
    assert!(block.contains("if pressed { accent }"),
        "BL9443: pressed state must use accent fill (not accent_hover)");
}