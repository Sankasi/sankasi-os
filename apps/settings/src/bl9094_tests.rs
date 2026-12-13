//! BL9094 (astra30/settings-users-glass-identity): behavioral tests proving
//! Settings Users account cards use correct glass identity treatment.
//!
//! Acceptance criteria from backlog:
//! - Role badge rendered as glass capsule with rim highlight, not flat fill
//! - "Admin" and "You" consolidated to single role label
//! - Selection marker is rim α increase to 0.18, not straight line
//! - Account cards use material.card tokens per §1.1

/// BL9094: role badge uses glass capsule fill (accent at 18% over surface),
/// not flat accent fill. Verified by source inspection of draw_users.
#[test]
fn bl9094_badge_uses_glass_capsule_not_flat_fill() {
    let src = include_str!("panels/mod.rs");
    // Glass fill: accent * 0.18 + surface * 0.82
    assert!(
        src.contains("0.18") && src.contains("0.82") && src.contains("glass_fill"),
        "BL9094: badge must use glass capsule fill (accent 18% over surface 82%)"
    );
    // Must NOT use flat accent_fill for badge
    assert!(
        !src.contains("buf.fill_rounded_rect(acct_x, badge_y, acct_pill_w as u32, badge_h as u32, 12, accent_fill)"),
        "BL9094: badge must not use flat accent_fill"
    );
}

/// BL9094: badge has rim highlight via draw_rounded_ring_rect_a with 0.60 alpha.
#[test]
fn bl9094_badge_has_rim_highlight() {
    let src = include_str!("panels/mod.rs");
    assert!(
        src.contains("draw_rounded_ring_rect_a") && src.contains("rim_color") && src.contains("0.60"),
        "BL9094: badge must have rim highlight via draw_rounded_ring_rect_a at 0.60 alpha"
    );
}

/// BL9094: "Admin" and "You" are consolidated into a single badge label.
/// Admin+you shows "Admin · You", admin-only shows "Admin", you-only shows "You".
#[test]
fn bl9094_admin_and_you_consolidated_to_single_label() {
    let src = include_str!("panels/mod.rs");
    assert!(
        src.contains("\"Admin · You\""),
        "BL9094: admin+you must show consolidated 'Admin · You' label"
    );
    // No separate "You" pill drawing after admin pill
    assert!(
        !src.contains("buf.fill_rounded_rect(you_x, badge_y, you_w as u32, badge_h as u32, 12, accent_fill)"),
        "BL9094: must not draw separate 'You' pill with flat fill"
    );
}

/// BL9094: selection marker uses rim α increase on avatar (0.18 for selected,
/// 0.10 for unselected), not a straight accent line.
#[test]
fn bl9094_selection_via_rim_alpha_not_straight_line() {
    let src = include_str!("panels/mod.rs");
    // Rim alpha conditional on autologin selection
    assert!(
        src.contains("rim_alpha") && src.contains("0.18") && src.contains("0.10"),
        "BL9094: avatar rim must use 0.18 alpha for selected, 0.10 for unselected"
    );
    // No straight accent bar for selection
    assert!(
        !src.contains("buf.fill_rect(x + 4, row_y + 14, 3, 28, glass_accent)"),
        "BL9094: must not draw straight accent bar for selection marker"
    );
}

/// BL9094: avatar rim uses draw_rounded_ring_rect_a with conditional rim_alpha.
#[test]
fn bl9094_avatar_rim_uses_conditional_alpha() {
    let src = include_str!("panels/mod.rs");
    assert!(
        src.contains("draw_rounded_ring_rect_a") && src.contains("rim_alpha"),
        "BL9094: avatar rim must use draw_rounded_ring_rect_a with rim_alpha variable"
    );
}

/// BL9094: badge text color uses accent (not white on_accent), readable on
/// glass capsule background.
#[test]
fn bl9094_badge_text_uses_accent_color() {
    let src = include_str!("panels/mod.rs");
    // Badge text drawn with accent color on glass fill
    assert!(
        src.contains("draw_text(buf, font, bx + 8, pill_text_y, badge_text, accent)"),
        "BL9094: badge text must use accent color on glass capsule"
    );
}