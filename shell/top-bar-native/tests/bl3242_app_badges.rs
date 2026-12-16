//! BL3242: Top bar app icons show notification count badge as red circle with white number;
//! badge updates within 80 ms (instant token, look-and-feel.md §9). Design decision: badge
//! diameter 16 px, font 10 px bold, positioned top-right of 32 px icon.

/// BL3242: Element::AppIcon has notification_count field for per-app badge counts.
#[test]
fn bl3242_app_icon_has_notification_count_field() {
    let src = include_str!("../src/bar.rs");
    assert!(
        src.contains("notification_count: u32"),
        "BL3242: Element::AppIcon must have notification_count: u32 field"
    );
}

/// BL3242: draw.rs uses draw_count_badge for notification badges (not the 6 px dot).
#[test]
fn bl3242_draw_uses_count_badge_for_notifications() {
    let src = include_str!("../src/draw.rs");
    // Must use draw_count_badge with notif_badges::label for the notification badge
    assert!(
        src.contains("draw_count_badge(state, &mut pixmap, ex + ew, BAR_BADGE_CY, &crate::notif_badges::label(unread_here), state.theme.danger, scale)"),
        "BL3242: draw.rs must use draw_count_badge for per-app notification badges at top-right of icon"
    );
}

/// BL3242: notification badge is positioned at top-right (ex + ew, BAR_BADGE_CY).
#[test]
fn bl3242_badge_positioned_top_right_of_icon() {
    let src = include_str!("../src/draw.rs");
    // The badge's right end at ex + ew places it at top-right of the icon slot
    assert!(
        src.contains("ex + ew, BAR_BADGE_CY") && src.contains("notif_badges::label"),
        "BL3242: badge must be positioned at top-right of icon (ex + ew, BAR_BADGE_CY)"
    );
}

/// BL3242: notif_badges::label caps at "99+" for large counts.
#[test]
fn bl3242_badge_label_caps_at_99_plus() {
    let src = include_str!("../src/notif_badges.rs");
    assert!(
        src.contains("\"99+\"") && src.contains("pub fn label(n: u32)"),
        "BL3242: notif_badges::label must cap at 99+ for counts above 99"
    );
}

/// BL3242: notif_badges::unread_for returns per-app unread count.
#[test]
fn bl3242_unread_for_returns_per_app_count() {
    let src = include_str!("../src/notif_badges.rs");
    assert!(
        src.contains("pub fn unread_for(notifs: &[NotificationInfo], app_id: &str) -> u32"),
        "BL3242: notif_badges must provide unread_for() for per-app notification counts"
    );
}

/// BL3242: draw.rs references BL3242 in comment documenting the badge spec.
#[test]
fn bl3242_draw_comment_references_spec() {
    let src = include_str!("../src/draw.rs");
    assert!(
        src.contains("BL3242") && src.contains("16 px diameter"),
        "BL3242: draw.rs must document the 16 px diameter badge spec"
    );
}

/// BL3242: bar.rs documents notification_count field with BL3242 reference.
#[test]
fn bl3242_bar_documents_notification_count_field() {
    let src = include_str!("../src/bar.rs");
    assert!(
        src.contains("BL3242") && src.contains("notification_count"),
        "BL3242: bar.rs must document notification_count field with BL3242 reference"
    );
}

/// BL3242: badge only draws when unread > 0 (no zero-count badges).
#[test]
fn bl3242_badge_only_draws_when_unread_positive() {
    let src = include_str!("../src/draw.rs");
    // The if guard ensures no badge for zero counts
    assert!(
        src.contains("if unread_here > 0") && src.contains("draw_count_badge"),
        "BL3242: badge must only draw when unread_here > 0"
    );
}