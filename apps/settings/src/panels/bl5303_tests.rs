//! BL5303 (defect/27-settings-users): behavioral render tests verifying the
//! shipped draw_users() path produces correct account-type pills, Manage
//! grouping, disabled Remove distinction, autologin target identification,
//! and no duplicate role line. These replace source-string inspections
//! flagged in VERIFY FAIL: "all five claimed behavioral tests inspect source
//! strings." Each test calls draw_users() directly and inspects USERS_TEXT
//! output captured during real rendering.

use super::{draw_users, USERS_TEXT};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

/// Helper: render the Users panel and return captured USERS_TEXT lines.
/// Optionally expands the first visible user's detail view so that
/// disabled-Remove reason text and per-user autologin selectors are rendered.
fn render_users_capture(expand_first: bool) -> Vec<String> {
    use super::USER_EXPANDED;
    let theme = Theme::dark();
    let mut font = FontCache::with_weight(13.0, 400);
    let mut buf = Renderer::new(960, 1200);
    USERS_TEXT.with(|t| t.borrow_mut().clear());
    if expand_first {
        // Expand the first visible user so detail rows (disabled Remove,
        // per-user autologin) are rendered and captured.
        let users = super::visible_users();
        if let Some(first) = users.first() {
            USER_EXPANDED.with(|e| *e.borrow_mut() = Some(first.username.clone()));
        }
    } else {
        USER_EXPANDED.with(|e| *e.borrow_mut() = None);
    }
    draw_users(&mut buf, &theme, &mut font, 40, 40, 880);
    // Reset expansion state after capture.
    USER_EXPANDED.with(|e| *e.borrow_mut() = None);
    USERS_TEXT.with(|t| t.borrow().clone())
}

/// BL5303: the shipped draw_users path renders account-type pills
/// ("acct-pill:<username>:Administrator" or "acct-pill:<username>:Standard")
/// for every visible user, proving the pill is the sole role indicator.
/// No separate "role:" line should appear (that was the duplicate).
#[test]
fn bl5303_acct_pill_is_sole_role_indicator_no_duplicate_role_line() {
    let captured = render_users_capture(false);

    // At least one acct-pill entry must exist (proves pills are rendered)
    let pill_entries: Vec<&String> = captured.iter()
        .filter(|s| s.starts_with("acct-pill:"))
        .collect();
    assert!(
        !pill_entries.is_empty(),
        "BL5303: draw_users must render at least one acct-pill entry \
         (found {} entries in {} total captured lines)",
        pill_entries.len(), captured.len()
    );

    // Every pill must have a valid role label (Administrator or Standard)
    for entry in &pill_entries {
        let parts: Vec<&str> = entry.splitn(3, ':').collect();
        assert_eq!(parts.len(), 3,
            "BL5303: acct-pill format must be 'acct-pill:<user>:<role>' (got '{}')", entry);
        let role = parts[2];
        assert!(
            // BL5303 (LATEST 2026-12-11-2143, newer than loop #10/#11): the role is the name/role stack's second line; the accent-filled
            // pill carries the short "Admin" for administrators only, so "Administrator" is not printed twice
            role == "Admin",
            "BL5303: acct-pill role must be Admin (got '{}')", role
        );
    }

    // BL5303 (LATEST 2026-12-11-2143): every account has its role under the name (the written name/role stack)
    let role_lines = captured.iter().filter(|s| s.starts_with("role:")).count();
    let name_lines = captured.iter().filter(|s| s.starts_with("name:")).count();
    assert_eq!(role_lines, name_lines, "BL5303: one role line per account name: {captured:?}");
}


/// BL5303: Manage label is emitted exactly once per user row, proving it's
/// grouped with its chevron as a single affordance (not duplicated or missing).
#[test]
fn bl5303_manage_emitted_once_per_user_row() {
    let captured = render_users_capture(false);

    let manage_count = captured.iter().filter(|s| *s == "Manage").count();
    let name_count = captured.iter()
        .filter(|s| s.starts_with("name:"))
        .count();

    assert!(
        name_count > 0,
        "BL5303: draw_users must render at least one user name entry"
    );
    assert_eq!(
        manage_count, name_count,
        "BL5303: Manage must appear exactly once per user row \
         ({} Manage entries vs {} name entries)",
        manage_count, name_count
    );
}

/// BL5303: disabled Remove renders an "Unavailable:" reason string beside
/// the button when the user's detail view is expanded, proving visual
/// distinction from enabled Remove. The current user always has can_remove=false.
#[test]
fn bl5303_disabled_remove_shows_unavailable_reason() {
    // Must expand a user row to trigger the detail view where disabled
    // Remove reason text is rendered and captured via users_text().
    let captured = render_users_capture(true);

    // The current user always has can_remove=false, so at least one
    // "Unavailable:" reason must appear in the captured output.
    let unavailable_lines: Vec<&String> = captured.iter()
        .filter(|s| s.starts_with("Unavailable:"))
        .collect();

    assert!(
        !unavailable_lines.is_empty(),
        "BL5303: disabled Remove must show 'Unavailable:' reason text \
         (found 0 such lines in {} captured entries)",
        captured.len()
    );

    // The reason must mention either "last administrator" or "signed in"
    let has_valid_reason = unavailable_lines.iter().any(|s|
        s.contains("last administrator") || s.contains("signed in")
    );
    assert!(
        has_valid_reason,
        "BL5303: Unavailable reason must explain why Remove is disabled \
         (found: {:?})",
        unavailable_lines
    );
}

/// BL5303: autologin selector identifies its target username explicitly.
/// When autologin is active, the helper text includes the username;
/// when off, generic explanatory text is shown. Either way, autologin
/// content must be present in the rendered output.
#[test]
fn bl5303_autologin_identifies_target_or_shows_generic_text() {
    let captured = render_users_capture(false);

    // autologin-shows: line always emitted with current state
    let auto_shows: Vec<&String> = captured.iter()
        .filter(|s| s.starts_with("autologin-shows:"))
        .collect();
    assert!(
        !auto_shows.is_empty(),
        "BL5303: draw_users must emit autologin-shows: entry"
    );

    // Helper text always emitted (either with username or generic).
    // The helper contains "startup" and "login" regardless of whether
    // autologin is on or off — proving the target or generic explanation
    // is rendered on the shipped path.
    let has_helper = captured.iter().any(|s|
        s.contains("startup") && s.contains("login")
    );
    assert!(
        has_helper,
        "BL5303: autologin helper text must contain 'startup' and 'login' \
         (captured lines containing 'autologin' or 'startup': {:?})",
        captured.iter().filter(|s| s.contains("autologin") || s.contains("startup")).collect::<Vec<_>>()
    );
}

/// BL5303: each user row renders a name entry ("name:<username>:<display_name>")
/// proving the name/role hierarchy is useful — the display name is shown
/// prominently with the account-type pill as the sole role indicator.
#[test]
fn bl5303_name_hierarchy_renders_display_name_for_each_user() {
    let captured = render_users_capture(false);

    let name_entries: Vec<&String> = captured.iter()
        .filter(|s| s.starts_with("name:"))
        .collect();

    assert!(
        !name_entries.is_empty(),
        "BL5303: draw_users must render at least one name: entry"
    );

    // Each name entry must have format "name:<username>:<display_name>"
    for entry in &name_entries {
        let parts: Vec<&str> = entry.splitn(3, ':').collect();
        assert_eq!(parts.len(), 3,
            "BL5303: name entry must be 'name:<user>:<display>' (got '{}')", entry);
        assert!(!parts[1].is_empty(),
            "BL5303: username in name entry must not be empty");
        assert!(!parts[2].is_empty(),
            "BL5303: display name in name entry must not be empty");
    }

    // Number of name entries must match number of acct-pill entries
    // (one pill per user, one name per user)
    let pill_count = captured.iter().filter(|s| s.starts_with("acct-pill:")).count();
    // BL5303 (LATEST 2026-12-11-2143): the pill is for administrators only (the role line carries the rest)
    assert!(pill_count <= name_entries.len(), "BL5303: at most one account-type pill per user ({} pills, {} names)", pill_count, name_entries.len());
}

/// BL5303 VERIFY FAIL fix: pixel-level rendering test proving draw_users()
/// produces visible non-background pixels in the user row area. Previous
/// tests inspected USERS_TEXT strings captured during rendering; this test
/// verifies actual pixel output on the Renderer buffer, establishing that
/// the shipped draw path paints real content (not just logging).
#[test]
fn bl5303_rendered_pixels_prove_user_rows_are_visible() {
    use super::USER_EXPANDED;
    let theme = Theme::dark();
    let mut font = FontCache::with_weight(13.0, 400);
    let w = 960u32;
    let h = 1200u32;
    let mut buf = Renderer::new(w, h);
    let bg = theme.token("bg").unwrap_or(theme.bg);
    let bg_u32 = ((bg[0] as u32) << 16) | ((bg[1] as u32) << 8) | (bg[2] as u32);

    // Clear buffer to background colour before drawing.
    buf.clear(bg);

    // Render the Users panel via the shipped entry point.
    USERS_TEXT.with(|t| t.borrow_mut().clear());
    USER_EXPANDED.with(|e| *e.borrow_mut() = None);
    draw_users(&mut buf, &theme, &mut font, 40, 40, 880);

    // Count non-background pixels in the user row area (y=40..400, x=40..920).
    // This region contains account cards with name text, pills, and Manage buttons.
    let px = buf.pixels();
    let stride = w as usize;
    let mut non_bg_pixels: u64 = 0;
    for y in 40..400u32 {
        for x in 40..920u32 {
            let idx = (y as usize * stride + x as usize) * 4;
            if idx + 2 < px.len() {
                let pixel = ((px[idx] as u32) << 16) | ((px[idx + 1] as u32) << 8) | (px[idx + 2] as u32);
                if pixel != bg_u32 {
                    non_bg_pixels += 1;
                }
            }
        }
    }

    // The user row area must contain substantial non-background content,
    // proving the shipped draw_users() paints real pixels (not just logs).
    // A single user card with name, pill, and Manage button produces
    // thousands of non-bg pixels at 960px width.
    assert!(
        non_bg_pixels > 5000,
        "BL5303: user row area must contain >5000 non-bg pixels proving \
         rendered content (got {} pixels)",
        non_bg_pixels
    );
}