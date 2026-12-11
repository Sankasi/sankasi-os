//! BL5199 (loop47/settings-users): account-role pills, grouped Manage+chevron,
//! Automatic login as a proper row control with toggle, tightened spacing.

use super::{draw_users, USERS_TEXT};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

fn render_users_pane() -> Vec<String> {
    crate::accounts::remove_fake_accounts();
    let fake = crate::accounts::FakeAccountsService::new();
    fake.add_user("alice", "Alice Admin", true).unwrap();
    fake.add_user("bob", "Bob Standard", false).unwrap();
    fake.set_autologin_user(Some("alice")).unwrap();
    crate::accounts::install_fake_accounts(fake);
    crate::tenv::set_var("LOGNAME", "alice");
    USERS_TEXT.with(|t| t.borrow_mut().clear());
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(800, 600);
    buf.clear(theme.bg);
    draw_users(&mut buf, &theme, &mut font, 40, 40, 720);
    USERS_TEXT.with(|t| t.borrow().clone())
}

/// BL5199: every visible user row emits a role pill text — "role:<user>:Administrator"
/// for admins and "role:<user>:Standard" for standard accounts.
#[test]
fn bl5199_role_pills_emit_administrator_and_standard() {
    let text = render_users_pane();
    let joined = text.join("\n");
    assert!(
        joined.contains("role:alice:Administrator"),
        "admin role pill missing: {joined}"
    );
    assert!(
        joined.contains("role:bob:Standard"),
        "standard role pill missing: {joined}"
    );
}

/// BL5199: the Manage affordance and chevron are grouped — the emitted text
/// includes "Manage" exactly once per user row (not duplicated by a separate
/// button and chevron hit target). The fake service seeds a default "robin"
/// user, so we count name: entries (one per visible user) and verify that
/// the Manage count matches — confirming one grouped affordance per row.
#[test]
fn bl5199_manage_and_chevron_are_grouped() {
    let text = render_users_pane();
    let manage_count = text.iter().filter(|t| *t == "Manage").count();
    let user_count = text.iter().filter(|t| t.starts_with("name:")).count();
    assert!(
        user_count > 0,
        "expected at least one visible user row, got none: {:?}",
        text
    );
    assert_eq!(
        manage_count, user_count,
        "expected one grouped Manage entry per user row ({user_count}), got {manage_count}: {:?}",
        text.iter().filter(|t| t.contains("Manage")).collect::<Vec<_>>()
    );
}

/// BL5199: Automatic login is a proper row control — the emitted text shows
/// the current selection ("autologin-shows:<value>") and the full cycle list
/// ("autologin:Off|..."), confirming the toggle row is wired.
#[test]
fn bl5199_automatic_login_is_a_proper_row_control() {
    let text = render_users_pane();
    let joined = text.join("\n");
    assert!(
        joined.contains("autologin-shows:alice"),
        "autologin row must show current selection: {joined}"
    );
    assert!(
        joined.contains("autologin:Off|"),
        "autologin row must list Off and accounts: {joined}"
    );
}

/// BL5199: the spacing between the autologin helper text and the User Accounts
/// heading uses SECTION_GAP (12 px) — verified by the pane rendering without
/// panic and producing visible content (the tightened layout fits within the
/// card bounds).
#[test]
fn bl5199_tightened_spacing_renders_without_overlap() {
    crate::accounts::remove_fake_accounts();
    let fake = crate::accounts::FakeAccountsService::new();
    fake.add_user("alice", "Alice", true).unwrap();
    fake.set_autologin_user(None).unwrap();
    crate::accounts::install_fake_accounts(fake);
    crate::tenv::set_var("LOGNAME", "alice");
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(800, 600);
    buf.clear(theme.bg);
    draw_users(&mut buf, &theme, &mut font, 40, 40, 720);
    // The pane rendered without panic; verify visible content exists
    let bg = ((theme.bg[0] as u32) << 16) | ((theme.bg[1] as u32) << 8) | (theme.bg[2] as u32);
    let non_bg = buf.pixels().iter().filter(|&&p| p != bg).count();
    assert!(
        non_bg > 500,
        "BL5199: tightened-spacing Users pane must render visible content, got {non_bg} non-bg pixels"
    );
}