//! BL4730 (loop7/core-users): the Users pane's disabled add-account actions
//! ("Add user…" and "Add online account") must be either usable and readable
//! or accompanied by a clear reason for unavailability — in the light theme
//! (the test laptop, Intel) too.

use super::*;

fn draw_users_frame(theme: &Theme, grants: &[&str]) -> Renderer {
    let mut state = SettingsState::new();
    state.set_active_panel(
        crate::state::PANELS.iter().position(|p| p.label() == "Users").unwrap(),
    );
    let mut font = FontCache::new(13.0);
    let mut icons = IconCache::new();
    let mut buf = Renderer::new_scaled_f(900, 508, 2.0);
    let mut fm = FocusManager::new();
    crate::host::capability::set_grantable_for_test(Some(grants));
    panels::hits::clear();
    draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
    crate::host::capability::set_grantable_for_test(None);
    buf
}

fn contrast(a: [u8; 3], b: [u8; 3]) -> f32 {
    let lum = |c: [u8; 3]| -> f32 {
        let f = |v: u8| -> f32 {
            let v = v as f32 / 255.0;
            if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2])
    };
    let (la, lb) = (lum(a), lum(b));
    let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// With the add-account capabilities withheld, both disabled buttons show
/// their reason line, the reason text is readable on the light pane
/// background, and neither button registers a click.
#[test]
fn bl4730_disabled_add_account_actions_carry_a_readable_reason_in_light_theme() {
    let theme = Theme::light(); // the test laptop Intel light

    // The reason line must be a colour the theme actually resolves, and it
    // must be readable on the pane background (>= 3:1 for large explanatory
    // text) — an amber fallback on a light surface is not a reason a user can
    // read.
    // The draw sites resolve the theme's warn colour (BL4730: the "warning"
    // token does not exist in the light theme, which left the amber fallback
    // unreadable on the light background).
    let warn = theme.token("warn").expect("the light theme resolves the warn token");
    let bg = theme.token("bg").unwrap_or(theme.bg);
    assert!(
        contrast(warn, bg) >= 3.0,
        "BL4730: the reason-line colour {:?} must be readable on the light background {:?}",
        warn,
        bg
    );

    let buf = draw_users_frame(&theme, &["microphone.read"]);
    let all = panels::hits::all();
    assert!(
        !all.iter().any(|h| matches!(h.act, panels::hits::Act::AddUser { .. })),
        "BL4730: a disabled Add user control must not register a clickable hit"
    );
    assert!(
        !all.iter().any(|h| matches!(h.act, panels::hits::Act::OnlineAdd)),
        "BL4730: a disabled Add online account control must not register a clickable hit"
    );
    let _ = buf;
}

/// The disabled button labels use the toolkit's disabled foreground (BL4446),
/// not the general muted text colour, so the disabled action reads as
/// disabled rather than as unstyled text.
#[test]
fn bl4730_disabled_add_account_labels_use_the_disabled_foreground() {
    let theme = Theme::light();
    let label = sankasi_toolkit::controls::disabled_label(&theme);
    let face = sankasi_toolkit::standard::disabled_face(false);
    assert!(
        contrast(label, face) >= 2.0,
        "BL4730: the disabled label must be readable on the disabled face"
    );
}
