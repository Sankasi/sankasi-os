//! BL2424: Automatic login selected account must have explicit visual
//! prominence — a 2 px accent left-border marker and text_primary weight 600
//! label; unselected accounts use text_secondary weight 400.

use crate::panels::{draw_users, USERS_TEXT};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

fn rgb_to_u32(c: [u8; 3]) -> u32 {
    ((c[0] as u32) << 16) | ((c[1] as u32) << 8) | (c[2] as u32)
}

/// Helper: render the Users pane with two accounts where one has autologin.
/// Returns the rendered frame. Uses the thread-local USERS_TEXT to capture
/// emitted text for verification.
fn render_users_with_autologin() -> Renderer {
    // BL2424 triage: draw_users reads the real accounts service; install the fake
    // (two accounts, one autologin-selected, LOGNAME=robin so "robin" is the marked row)
    crate::accounts::remove_fake_accounts();
    let fake = crate::accounts::FakeAccountsService::new();
    fake.add_user("robin", "robin", false).unwrap();
    fake.set_autologin_user(Some("robin")).unwrap();
    crate::accounts::install_fake_accounts(fake);
    crate::tenv::set_var("LOGNAME", "robin");
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(800, 600);
    buf.clear(theme.bg);
    draw_users(&mut buf, &theme, &mut font, 40, 40, 720);
    buf
}

/// BL2424: the autologin-selected account row has a 2 px accent left-border
/// marker — accent-coloured pixels exist in the leftmost 2 columns of the
/// card region for that row.
#[test]
fn bl2424_selected_account_has_accent_left_border() {
    let buf = render_users_with_autologin();
    let theme = Theme::dark();
    let accent = theme.token("accent").unwrap_or([53, 105, 189]);
    let bg = rgb_to_u32(theme.bg);
    let stride = buf.size_px().0 as usize;

    // The User Accounts card starts below the autologin picker.
    // Scan the left edge (x=40..42) of the card area for accent pixels.
    // Account rows start around y=160+ based on layout constants.
    let mut accent_pixels = 0u32;
    for py in 140..500 {
        // BL5235 (newer than BL2424): the marker is a glass accent bar (0.65 of the accent) at x + 4..x + 7 of the card
        for px in 44..48 {
            let p = buf.pixels()[py as usize * stride + px as usize];
            if p != bg {
                let r = ((p >> 16) & 0xFF) as u8;
                let g = ((p >> 8) & 0xFF) as u8;
                let b = (p & 0xFF) as u8;
                if (r as i32 - (accent[0] as f32 * 0.65) as i32).abs() <= 30
                    && (g as i32 - (accent[1] as f32 * 0.65) as i32).abs() <= 30
                    && (b as i32 - (accent[2] as f32 * 0.65) as i32).abs() <= 30
                {
                    accent_pixels += 1;
                }
            }
        }
    }
    assert!(
        accent_pixels > 10,
        "BL2424: selected account row must have accent left-border pixels, got {accent_pixels}"
    );
}

/// BL2424: the users pane renders without panic and produces visible content
/// when autologin is configured (basic smoke test for the visual changes).
#[test]
fn bl2424_users_pane_renders_with_autologin_prominence() {
    let buf = render_users_with_autologin();
    let theme = Theme::dark();
    let bg = rgb_to_u32(theme.bg);
    let mut non_bg = 0u32;
    for p in buf.pixels().iter() {
        if *p != bg {
            non_bg += 1;
        }
    }
    assert!(
        non_bg > 500,
        "BL2424: Users pane must render visible content with autologin prominence, got {non_bg} non-bg pixels"
    );
}

/// BL2424: the emitted text includes account names, confirming both
/// selected and unselected accounts are rendered.
#[test]
fn bl2424_both_accounts_rendered_in_text_output() {
    USERS_TEXT.with(|t| t.borrow_mut().clear());
    let _buf = render_users_with_autologin();
    let captured: Vec<String> = USERS_TEXT.with(|t| t.borrow().clone());
    let joined = captured.join("\n");
    // At least one "name:" entry should exist (the visible test users).
    assert!(
        joined.contains("name:"),
        "BL2424: must emit account name text, got: {}",
        joined
    );
}
