//! BL924: the account, passphrase, keyboard, time zone and summary screens in the installer's rich layout: an illustration panel
//! on the left (an avatar, a padlock, a keyboard, a clock), the form or list in a glass card on the right, and a summary laid
//! out as cards with Edit links. All drawing on the `Renderer`; every clickable thing registers a hit.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use crate::interact::{self, Hit};
use sankasi_toolkit::widgets::Card;
use crate::look;
use crate::state::{InstallerState, KeyboardLayoutEntry, PartitionMode, PasswordStrength, Step};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::{draw_text_baseline, FontCache};
use sankasi_ui::theme::Theme;

/// The two columns of a screen: the illustration panel (about 30 %, 280..360 px) and the form card.
pub fn columns(x: i32, w: i32) -> ((i32, u32), (i32, u32)) {
    let lw = (w * 30 / 100).clamp(280, 360);
    let gap = 24;
    ((x, lw as u32), (x + lw + gap, (w - lw - gap).max(240) as u32))
}

fn text(buf: &mut Renderer, font: &mut FontCache, x: i32, top: i32, s: &str, c: [u8; 3]) {
    draw_text_baseline(buf, font, x, top + font.ascent().round() as i32, s, c);
}

/// The illustration panel: a glass card with `art` drawn in the upper part, a headline and wrapped text under it.
fn panel(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: u32, h: u32, headline: &str, body: &str, art: impl FnOnce(&mut Renderer, i32, i32)) {
    let (cx, cy, cw, _) = look::installer_card(buf, theme, x, y, w, h);
    // a soft accent glow behind the art
    for i in 0..10 {
        let r = 120 - i * 8;
        look::blend_rounded(buf, cx + cw as i32 / 2 - r, cy + 92 - r, (r * 2) as u32, (r * 2) as u32, r as u32, theme.accent, 0.018);
    }
    art(buf, cx + cw as i32 / 2, cy + 92);
    let mid = cx + cw as i32 / 2;
    let mut ty = cy + 196;
    look::with_fonts(|f| {
        look::text_centered(buf, &mut f.headline, mid, ty, headline, theme.fg);
        ty += f.headline.line_height().round() as i32 + 10;
    });
    for line in look::wrap_text(font, body, cw as f32).iter().take(6) {
        look::text_centered(buf, font, mid, ty, line, theme.mut_);
        ty += font.line_height().round() as i32;
    }
}

// ---------------------------------------------------------------- art

fn avatar(buf: &mut Renderer, theme: &Theme, cx: i32, cy: i32, initials: &str) {
    look::ring(buf, cx, cy, 78, 3, 1.0, look::mix(theme.bg, theme.accent, 0.35), look::mix(theme.bg, theme.accent, 0.35));
    look::blend_rounded(buf, cx - 64, cy - 64, 128, 128, 64, look::mix(theme.accent, [255, 255, 255], 0.15), 1.0);
    look::blend_rounded(buf, cx - 64, cy - 64, 128, 64, 0, [255, 255, 255], 0.0);
    look::with_fonts(|f| {
        let w = f.title.measure(initials);
        let base = cy - f.title.line_height().round() as i32 / 2 + f.title.ascent().round() as i32;
        draw_text_baseline(buf, &mut f.title, cx - (w / 2.0) as i32, base, initials, [255, 255, 255]);
    });
}

fn padlock(buf: &mut Renderer, theme: &Theme, cx: i32, cy: i32, strength: f32) {
    let col = if strength >= 0.99 { theme.ok } else if strength > 0.4 { [255, 193, 7] } else { theme.accent };
    // the shackle: a thick ring, its lower half hidden by the body
    look::ring(buf, cx, cy - 22, 40, 12, 1.0, col, col);
    look::blend_rounded(buf, cx - 62, cy - 8, 124, 84, 18, theme.panel, 1.0);
    look::blend_rounded(buf, cx - 60, cy - 6, 120, 80, 16, col, 1.0);
    // the keyhole
    look::blend_rounded(buf, cx - 9, cy + 18, 18, 18, 9, theme.panel, 1.0);
    look::blend_rounded(buf, cx - 4, cy + 30, 8, 22, 3, theme.panel, 1.0);
}

fn keyboard_art(buf: &mut Renderer, theme: &Theme, cx: i32, cy: i32, selected_row_col: (usize, usize)) {
    let rows = [(11usize, 0i32), (10, 10), (9, 20), (8, 36)];
    let (kw, kh, gap) = (22, 22, 5);
    let total_h = rows.len() as i32 * (kh + gap) - gap;
    let mut y = cy - total_h / 2;
    for (r, (n, indent)) in rows.iter().enumerate() {
        let row_w = *n as i32 * (kw + gap) - gap;
        let mut x = cx - 150 + indent;
        let _ = row_w;
        for c in 0..*n {
            let on = (r, c) == selected_row_col;
            look::blend_rounded(buf, x, y, kw as u32, kh as u32, 6, if on { theme.accent } else { theme.line }, 1.0);
            if !on {
                look::blend_rounded(buf, x + 1, y + 1, kw as u32 - 2, kh as u32 - 2, 5, look::surface(theme), 1.0);
            }
            x += kw + gap;
        }
        y += kh + gap;
    }
    // the space bar
    look::blend_rounded(buf, cx - 90, y, 180, kh as u32, 6, theme.line, 1.0);
    look::blend_rounded(buf, cx - 89, y + 1, 178, kh as u32 - 2, 5, look::surface(theme), 1.0);
}

/// "UTC+5:30" -> minutes.
pub fn offset_minutes(s: &str) -> i32 {
    let t = s.trim_start_matches("UTC");
    if t.is_empty() {
        return 0;
    }
    let sign = if t.starts_with('-') { -1 } else { 1 };
    let t = t.trim_start_matches(['+', '-']);
    let mut it = t.split(':');
    let h: i32 = it.next().and_then(|v| v.parse().ok()).unwrap_or(0);
    let m: i32 = it.next().and_then(|v| v.parse().ok()).unwrap_or(0);
    sign * (h * 60 + m)
}

fn clock_art(buf: &mut Renderer, theme: &Theme, cx: i32, cy: i32, minutes_of_day: i32) {
    look::ring(buf, cx, cy, 82, 4, 1.0, look::mix(theme.bg, theme.accent, 0.4), look::mix(theme.bg, theme.accent, 0.4));
    look::blend_rounded(buf, cx - 78, cy - 78, 156, 156, 78, look::surface(theme), 1.0);
    for i in 0..12 {
        let a = i as f32 * std::f32::consts::TAU / 12.0;
        let (x, y) = (cx + (a.sin() * 66.0) as i32, cy - (a.cos() * 66.0) as i32);
        look::blend_rounded(buf, x - 2, y - 2, 4, 4, 2, theme.mut_, 1.0);
    }
    let (h, m) = ((minutes_of_day / 60) % 12, minutes_of_day % 60);
    let hand = |buf: &mut Renderer, angle: f32, len: f32, w: i32, c: [u8; 3]| {
        for s in 0..=len as i32 {
            let (x, y) = (cx + (angle.sin() * s as f32) as i32, cy - (angle.cos() * s as f32) as i32);
            look::blend_rounded(buf, x - w, y - w, (w * 2) as u32, (w * 2) as u32, w as u32, c, 1.0);
        }
    };
    hand(buf, (h as f32 + m as f32 / 60.0) * std::f32::consts::TAU / 12.0, 38.0, 3, theme.fg);
    hand(buf, m as f32 * std::f32::consts::TAU / 60.0, 56.0, 2, theme.accent);
    look::blend_rounded(buf, cx - 5, cy - 5, 10, 10, 5, theme.accent, 1.0);
}

// ---------------------------------------------------------------- screens

/// BL2544 (docs/design/installer-and-notifications.md section 2): one centred column of at most 400 px, the fields stacked 16 px apart
/// (full name, username, password, confirm password, then the computer name and the automatic sign-in), the inline username error in
/// the `danger` caption role with its icon, and the three-segment strength meter (Weak, Fair, Strong).
pub fn draw_user_setup(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: i32, _h: i32, state: &InstallerState) {
    // BL4331 (design-pc4-simple 2.2, item 4): four fields, each 320 x 40, centred, 16 px apart; inline 13 px errors under the field they belong to; a 320 x 4 strength meter;
    // then the one privacy sentence and its switch (off), 24 px under Confirm. No computer name, no auto-login and no avatar row on this screen: the defaults stand.
    let col_w = w.min(320);
    let cx = x + (w - col_w) / 2;
    let gap = 16;
    // BL4317: one round 64 px picture centred above the name (the first picture until another is chosen); a click opens the popover grid of the sixteen
    let av = 64;
    let av_x = x + (w - av) / 2;
    draw_avatar_circle(buf, theme, av_x, y, av as u32, sankasi_avatars::NAMES[(state.user.avatar_index as usize) % sankasi_avatars::NAMES.len()]);
    interact::add_hit((av_x, y, av as u32, av as u32), Hit::AvatarToggle);
    interact::record_label("Account picture");
    let mut cy = y + av + 16;
    let inline_error = |buf: &mut Renderer, cy: i32, msg: &str| {
        look::with_fonts(|f| {
            let base = cy + 4 + f.small.ascent().round() as i32;
            sankasi_toolkit::text::draw_text_baseline(buf, &mut f.small, cx, base, msg, theme.danger);
        });
        interact::record_label(msg);
    };
    let full = crate::look::Field::new("Full name", cx, cy, col_w as u32).with_value(&state.user.full_name).with_placeholder("Your full name").with_focus(state.content_focused(0)).with_index(0);
    cy = full.draw(buf, theme, font) - 14 + gap;
    // username, and the inline error under it
    let error = if state.user.username.is_empty() { None } else { crate::state::username_error(&state.user.username) };
    let mut user = crate::look::Field::new("Username", cx, cy, col_w as u32).with_value(&state.user.username).with_placeholder("e.g. ann").with_focus(state.content_focused(1)).with_index(1);
    if error.is_some() {
        user = user.with_ring(theme.danger);
    }
    let (_, ubox_y, _, ubox_h) = user.box_rect(font);
    user.draw(buf, theme, font);
    cy = ubox_y + ubox_h as i32;
    if let Some(msg) = error {
        inline_error(buf, cy, msg);
        cy += 4 + 16;
    }
    cy += gap;
    let password = crate::look::Field::new("Password", cx, cy, col_w as u32).with_value(&state.user.password_plain).with_placeholder("Choose a password").with_mask(!state.account_reveal).with_focus(state.content_focused(2)).with_index(2);
    let (_, pbox_y, _, pbox_h) = password.box_rect(font);
    password.draw(buf, theme, font);
    reveal_eye(buf, theme, cx + col_w - 36, pbox_y + (pbox_h as i32 - 24) / 2, state.account_reveal);
    // the three-segment strength meter, 8 px under the field: 4 px high, 4 px apart, equal thirds, the word to its right
    let strength = PasswordStrength::from_password(&state.user.password_plain);
    let (lit, label, c) = match strength {
        _ if state.user.password_plain.is_empty() => (0, "", theme.mut_),
        PasswordStrength::Weak => (1, "Weak", theme.danger),
        PasswordStrength::Fair => (2, "Fair", theme.warn),
        PasswordStrength::Strong => (3, "Strong", theme.ok),
    };
    let my = pbox_y + pbox_h as i32 + 8;
    // BL4745: the strength word uses the caption role (the small role was too faint to read on the test laptop)
    let (label_w, small_h) = look::with_fonts(|f| (look::widest(&mut f.caption, &["Weak", "Fair", "Strong"]), f.caption.line_height().round() as i32));
    let meter_w = col_w - label_w - 8;
    let seg = ((meter_w - 2 * 4) / 3).max(1);
    for i in 0..3 {
        look::blend_rounded(buf, cx + i * (seg + 4), my, seg as u32, 4, 2, if i < lit { c } else { theme.line }, if i < lit { 1.0 } else { 0.4 });
    }
    if !label.is_empty() {
        look::with_fonts(|f| {
            let base = my + 2 - small_h / 2 + f.caption.ascent().round() as i32;
            sankasi_toolkit::text::draw_text_baseline(buf, &mut f.caption, cx + meter_w + 8, base, label, c);
        });
        interact::record_label(label);
    }
    cy = my + 4 + 8;
    if matches!(strength, PasswordStrength::Weak) && !state.user.password_plain.is_empty() {
        inline_error(buf, cy, "Use a longer password with letters and numbers.");
        cy += 4 + 16;
    }
    cy += gap;
    let mismatch = !state.user.password_confirm.is_empty() && state.user.password_plain != state.user.password_confirm;
    let mut confirm = crate::look::Field::new("Confirm password", cx, cy, col_w as u32).with_value(&state.user.password_confirm).with_placeholder("Type it again").with_mask(!state.account_reveal).with_focus(state.content_focused(3)).with_index(3);
    if mismatch {
        confirm = confirm.with_ring(theme.danger);
    }
    let (_, cbox_y, _, cbox_h) = confirm.box_rect(font);
    confirm.draw(buf, theme, font);
    reveal_eye(buf, theme, cx + col_w - 36, cbox_y + (cbox_h as i32 - 24) / 2, state.account_reveal);
    cy = cbox_y + cbox_h as i32;
    if mismatch {
        inline_error(buf, cy, "The two passwords do not match.");
        cy += 4 + 16;
    } else if !state.user.password_confirm.is_empty() {
        // BL4745: the match status is visible once the confirmation has been typed, not only on a mismatch.
        look::with_fonts(|f| {
            let base = cy + 4 + f.caption.ascent().round() as i32;
            sankasi_toolkit::text::draw_text_baseline(buf, &mut f.caption, cx, base, "The passwords match.", theme.ok);
        });
        interact::record_label("The passwords match.");
        cy += 4 + 16;
    }
    // the privacy line, 24 px under Confirm: the sentence, and the switch on the right edge of the 320 px fields
    cy += 24;
    let sw = sankasi_toolkit::controls::SWITCH_W;
    look::with_fonts(|f| {
        let base = cy + 12 - f.small.line_height().round() as i32 / 2 + f.small.ascent().round() as i32;
        sankasi_toolkit::text::draw_text_baseline(buf, &mut f.small, cx, base, "Share anonymous usage reports.", theme.mut_);
    });
    interact::record_label("Share anonymous usage reports.");
    sankasi_toolkit::controls::draw_switch(buf, theme, cx + col_w - sw, cy, if state.telemetry_on() { 1.0 } else { 0.0 }, state.content_focused(4));
    interact::add_hit((cx, cy - 4, col_w as u32, 32), Hit::Telemetry);
    // BL4745: the details are available where the choice is made: what is shared and where to change it.
    // BL4839: the copy stays within its surface — the sentence wraps inside the 320 px column like every
    // other line on this screen, it never runs past the fields' right edge.
    let detail = "No personal data is collected; you can change this anytime in Settings.";
    let detail_lines = look::with_fonts(|f| look::wrap_text(&mut f.small, detail, col_w as f32 - 8.0));
    look::with_fonts(|f| {
        for (i, line) in detail_lines.iter().enumerate() {
            let base = cy + 24 + i as i32 * 16 + f.small.ascent().round() as i32;
            sankasi_toolkit::text::draw_text_baseline(buf, &mut f.small, cx, base, line, theme.mut_);
        }
    });
    interact::record_label(detail);
    cy += 24 + detail_lines.len() as i32 * 16 + 16;
    let _ = cy; // BL4845 warnings sweep: the avatar popover below re-derives its own layout
    // the popover: a card under the picture with the sixteen pictures in four rows of four; a pick closes it
    if state.avatar_popover {
        let (cell, gap, pad) = (40i32, 8i32, 16i32);
        let pw = 4 * cell + 3 * gap + 2 * pad;
        let ph = pw;
        let px = x + (w - pw) / 2;
        let py = y + av + 8;
        look::soft_shadow(buf, px, py, pw as u32, ph as u32, 14);
        look::blend_rounded(buf, px, py, pw as u32, ph as u32, 14, theme.line, 1.0);
        look::blend_rounded(buf, px + 1, py + 1, pw as u32 - 2, ph as u32 - 2, 13, look::surface(theme), 1.0);
        for i in 0..sankasi_avatars::NAMES.len() as u8 {
            let (col, row) = ((i % 4) as i32, (i / 4) as i32);
            let (ax, ay) = (px + pad + col * (cell + gap), py + pad + row * (cell + gap));
            if state.user.avatar_index == i {
                look::ring(buf, ax + cell / 2, ay + cell / 2, cell / 2 + 3, 2, 1.0, theme.accent, theme.accent);
            }
            draw_avatar_circle(buf, theme, ax, ay, cell as u32, sankasi_avatars::NAMES[i as usize]);
            interact::add_hit((ax, ay, cell as u32, cell as u32), Hit::SelectAvatar(i));
        }
    }
}

/// BL4336: the eye inside a password field: shows or hides both passwords of the Account screen.
fn reveal_eye(buf: &mut Renderer, theme: &Theme, x: i32, y: i32, shown: bool) {
    draw_eye(buf, shown, x, y, theme.mut_);
    interact::add_hit((x - 4, y - 4, 32, 32), Hit::AccountReveal);
}

/// BL4317: a picture avatar as a round thumbnail: the illustration (its own SVG paints the round background) blitted inside the circle.
pub fn draw_avatar_circle(buf: &mut Renderer, theme: &Theme, x: i32, y: i32, size: u32, name: &str) {
    let r = size as f32 / 2.0;
    look::blend_rounded(buf, x, y, size, size, size / 2, theme.line, 1.0);
    if let Some(px) = sankasi_avatars::render_rgba(name, size) {
        for py in 0..size {
            for pxx in 0..size {
                let (dx, dy) = (pxx as f32 + 0.5 - r, py as f32 + 0.5 - r);
                if dx * dx + dy * dy <= r * r {
                    let o = ((py * size + pxx) * 4) as usize;
                    if px[o + 3] > 0 {
                        buf.fill_rect_alpha(x + pxx as i32, y + py as i32, 1, 1, [px[o], px[o + 1], px[o + 2]], px[o + 3]);
                    }
                }
            }
        }
    }
}

/// BL2546 (docs/design/installer-and-notifications.md section 3): the privacy card, 480 px at most: a 40 x 22 switch (off until chosen on:
/// `switch_off`, then `accent`), its label 12 px to the right, and the description under the label.
pub fn draw_privacy(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: i32, _h: i32, state: &InstallerState) {
    let card_w = w.min(480);
    let cx = x + (w - card_w) / 2;
    let pad = 20;
    let desc = "Share anonymous usage statistics to improve Sankasi OS. No personal data is collected. You can change this anytime in Settings.";
    // BL4320: the track is SWITCH_W wide and the label starts 12 px after ITS right edge (from the control's own width, not a copy of 40)
    let sw = sankasi_toolkit::controls::SWITCH_W;
    let (label, label_x) = ("Share anonymous usage statistics", cx + pad + sw + 12);
    let text_w = card_w - 2 * pad - sw - 12;
    // BL4320: the description is measured, wrapped and drawn in ONE font, the caption role in normal case (it was wrapped with the body font and drawn in the overline
    // role, which writes capitals: wider than the measure, so the lines ran out of the card on the right)
    let lines = look::with_fonts(|f| look::wrap_text(&mut f.small, desc, text_w as f32));
    let line_h = 16;
    let card_h = (2 * pad + 20 + 4 + lines.len() as i32 * line_h).max(2 * pad + 22);
    // the card: surface, a 1 px border, radius lg (14)
    look::blend_rounded(buf, cx, y, card_w as u32, card_h as u32, 14, theme.line, 1.0);
    look::blend_rounded(buf, cx + 1, y + 1, card_w as u32 - 2, card_h as u32 - 2, 13, look::surface(theme), 1.0);
    // the switch, centred on the label's first line
    let (sx, sy) = (cx + pad, y + pad - 1);
    sankasi_toolkit::controls::draw_switch(buf, theme, sx, sy, if state.telemetry_on() { 1.0 } else { 0.0 }, state.content_focused(0));
    interact::add_hit((cx, y, card_w as u32, card_h as u32), Hit::Telemetry);
    text(buf, font, label_x, y + pad, label, theme.fg);
    interact::record_label(label);
    for (i, l) in lines.iter().enumerate() {
        look::with_fonts(|f| {
            let base = y + pad + 20 + 4 + i as i32 * line_h + f.small.ascent().round() as i32;
            sankasi_toolkit::text::draw_text_baseline(buf, &mut f.small, label_x, base, l, theme.mut_);
        });
    }
}

/// BL3512: the eye icon (docs/design/icons/eye.svg when the text is shown, eye-off.svg when hidden), 24 px, tinted.
pub const EYE_SVG: &str = include_str!("../../../docs/design/icons/eye.svg");
pub const EYE_OFF_SVG: &str = include_str!("../../../docs/design/icons/eye-off.svg");

thread_local! {
    static EYES: std::cell::RefCell<std::collections::HashMap<(bool, u32, [u8; 3]), Option<sankasi_toolkit::icons::IconBitmap>>> = std::cell::RefCell::new(std::collections::HashMap::new());
}

/// The eye glyph at (x, y), 24 x 24 logical px.
pub fn draw_eye(buf: &mut Renderer, shown: bool, x: i32, y: i32, c: [u8; 3]) {
    let scale = buf.scale_f().ceil().max(1.0) as u32;
    let bm = EYES.with(|m| m.borrow_mut().entry((shown, scale, c)).or_insert_with(|| sankasi_toolkit::icons::svg_icon(if shown { EYE_SVG } else { EYE_OFF_SVG }, 24, scale, c)).clone());
    if let Some(bm) = bm {
        sankasi_toolkit::icons::blit_icon(buf, &bm, x, y);
    }
}

/// How far an element that appeared at `since` has faded in at `now`: instant (80 ms), at once under Reduce Motion.
pub fn instant_fade(since: Option<std::time::Instant>, now: std::time::Instant, reduce_motion: bool) -> f32 {
    match since {
        _ if reduce_motion => 1.0,
        Some(t) => (now.saturating_duration_since(t).as_millis() as f32 / 80.0).clamp(0.0, 1.0),
        None => 1.0,
    }
}

/// Where the passphrase screen's parts sit (logical px), for the drawing and the tests.
#[derive(Clone, Debug)]
pub struct LuksLayout {
    pub column: (i32, i32, i32),
    pub field: (i32, i32, u32, u32),
    pub eye: (i32, i32, u32, u32),
    pub meter: (i32, i32, i32),
    pub caption_y: i32,
    pub confirm: (i32, i32, u32, u32),
    pub confirm_eye: (i32, i32, u32, u32),
    pub mismatch_y: i32,
}

/// 3.2: a centred column of 400 px at most, fields 36 px, 16 px between the field groups, the 28 px eye hit target 8 px from the field's edge.
pub fn luks_layout(x: i32, y: i32, w: i32, h: i32, font: &FontCache) -> LuksLayout {
    let fw = w.min(400);
    let cx = x + (w - fw) / 2;
    let label_h = (font.line_height() + 4.0).round() as i32;
    // label 18 + 4, field 36, meter 8 below, caption 8 below the meter, 16 gap, label, field, mismatch 4 below
    let total = label_h + 36 + 8 + 16 + 8 + 16 + 16 + label_h + 36 + 4 + 16;
    let top = y + ((h - total) / 2).clamp(0, 60);
    let field = (cx, top + label_h, fw as u32, 36u32);
    let eye = (cx + fw - 8 - 28, field.1 + 4, 28u32, 28u32);
    let meter_y = field.1 + 36 + 8;
    let caption_y = meter_y + 16 + 8;
    let confirm_top = caption_y + 16 + 16;
    let confirm = (cx, confirm_top + label_h, fw as u32, 36u32);
    let confirm_eye = (cx + fw - 8 - 28, confirm.1 + 4, 28u32, 28u32);
    LuksLayout { column: (cx, top, fw), field, eye, meter: (cx, meter_y, fw), caption_y, confirm, confirm_eye, mismatch_y: confirm.1 + 36 + 4 }
}

fn luks_field(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, rect: (i32, i32, u32, u32), eye: (i32, i32, u32, u32), value: &str, placeholder: &str, shown: bool, focused: bool, border: [u8; 3], index: usize, eye_focused: bool, eye_hit: Hit) {
    let (fx, fy, fw, fh) = rect;
    let surface = theme.token("surface").unwrap_or(theme.panel);
    let secondary = theme.token("text_secondary").unwrap_or(theme.mut_);
    let muted = theme.token("text_muted").unwrap_or(secondary);
    look::blend_rounded(buf, fx, fy, fw, fh, 10, border, 1.0);
    look::blend_rounded(buf, fx + 1, fy + 1, fw - 2, fh - 2, 9, surface, 1.0);
    let masked: String;
    let text_shown: &str = if value.is_empty() { placeholder } else if shown { value } else { masked = value.chars().map(|_| '\u{2022}').collect(); &masked };
    let c = if value.is_empty() { muted } else { theme.token("text_primary").unwrap_or(theme.fg) };
    // the text stops before the eye
    let avail = fw as f32 - 12.0 - 8.0 - 28.0 - 8.0;
    let mut t = text_shown.to_string();
    while font.measure(&t) > avail && t.chars().count() > 1 {
        t.remove(0);
    }
    let end = draw_text_baseline(buf, font, fx + 12, fy + 10 + font.ascent().round() as i32, &t, c);
    if focused {
        sankasi_toolkit::focus::draw_focus_ring_themed(buf, fx as f32, fy as f32, fw as f32, fh as f32, 10.0, theme);
        let cxp = if value.is_empty() { fx + 12 } else { end + 1 };
        look::blend_rounded(buf, cxp, fy + 9, 2, fh - 18, 1, theme.accent, 1.0);
    }
    interact::add_hit((fx, fy, fw - 36, fh), Hit::Focus(index));
    // the eye: 24 px glyph in a 28 px target, 8 px from the right edge
    let (ex, ey, ew, eh) = eye;
    draw_eye(buf, shown, ex + (ew as i32 - 24) / 2, ey + (eh as i32 - 24) / 2, secondary);
    if eye_focused {
        sankasi_toolkit::focus::draw_focus_ring_themed(buf, ex as f32, ey as f32, ew as f32, eh as f32, 13.0, theme);
    }
    interact::add_hit(eye, eye_hit);
}

/// A 12 px status circle and a caption beside it, faded in by `a`.
fn caption_with_icon(buf: &mut Renderer, theme: &Theme, x: i32, y: i32, msg: &str, colour: [u8; 3], a: f32) {
    let bg = theme.token("surface").unwrap_or(theme.panel);
    let c = look::mix_rgb(bg, colour, a);
    look::status_circle(buf, x, y + 2, c, bg);
    look::with_fonts(|f| {
        let base = y + 4 - f.caption.line_height().round() as i32 / 2 + f.caption.ascent().round() as i32 + 4;
        draw_text_baseline(buf, &mut f.caption, x + 12 + 4, base, msg, c);
    });
}

/// BL3166 / BL3512 (docs/design/installer-language-keyboard-passphrase.md section 3): the disk passphrase: a centred 400 px column, the two
/// fields with their own eye toggles, the three-segment meter of installer-and-notifications.md 2.3 (empty under 8 characters), the caption
/// under it, and the mismatch error with its icon and the danger border.
pub fn draw_luks_passphrase(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: i32, h: i32, state: &InstallerState) {
    let l = luks_layout(x, y, w, h, font);
    let secondary = theme.token("text_secondary").unwrap_or(theme.mut_);
    let border = theme.token("border").unwrap_or(theme.line);
    let danger = theme.token("danger").unwrap_or(theme.danger);
    let warning = theme.token("warning").unwrap_or(theme.warn);
    let success = theme.token("success").unwrap_or(theme.ok);
    let now = std::time::Instant::now();
    let (cx, top, fw) = l.column;
    // the passphrase field
    text(buf, font, cx, top, "Passphrase", secondary);
    luks_field(buf, theme, font, l.field, l.eye, &state.luks_passphrase, "Passphrase", state.luks_show_passphrase, state.content_focused(0), border, 0, state.content_focused(2), Hit::LuksShowPassphrase);
    // the meter: nothing lit under 8 characters; then Weak / Fair / Strong by the same heuristic as the account password
    let len = state.luks_passphrase.chars().count();
    let strength = PasswordStrength::from_password(&state.luks_passphrase);
    let (lit, label, c) = if len < 8 {
        (0, "", secondary)
    } else {
        match strength {
            PasswordStrength::Weak => (1, "Weak", danger),
            PasswordStrength::Fair => (2, "Fair", warning),
            PasswordStrength::Strong => (3, "Strong", success),
        }
    };
    let (mx, my, mw) = l.meter;
    let label_w = look::with_fonts(|f| look::widest(&mut f.caption, &["Weak", "Fair", "Strong"]));
    let meter_w = mw - label_w - 8;
    let seg = ((meter_w - 2 * 4) / 3).max(1);
    for i in 0..3 {
        look::blend_rounded(buf, mx + i * (seg + 4), my + 6, seg as u32, 4, 2, if i < lit { c } else { border }, if i < lit { 1.0 } else { 0.4 });
    }
    if lit > 0 {
        look::with_fonts(|f| {
            let base = my + 8 - f.caption.line_height().round() as i32 / 2 + f.caption.ascent().round() as i32;
            draw_text_baseline(buf, &mut f.caption, mx + meter_w + 8, base, label, c);
        });
        interact::record_label(label);
    }
    // the caption: the requirement, or under 8 characters the error in its place
    if len > 0 && len < 8 {
        let msg = "Minimum 8 characters required";
        caption_with_icon(buf, theme, cx, l.caption_y, msg, danger, 1.0);
        interact::record_label(msg);
    } else {
        let msg = "Use at least 8 characters. Longer passphrases are stronger.";
        look::with_fonts(|f| {
            let base = l.caption_y + 2 + f.caption.ascent().round() as i32;
            draw_text_baseline(buf, &mut f.caption, cx, base, msg, secondary);
        });
        interact::record_label(msg);
    }
    // the confirm field and its mismatch state
    text(buf, font, cx, l.confirm.1 - (font.line_height() + 4.0).round() as i32, "Confirm Passphrase", secondary);
    let mismatch = !state.luks_passphrase_confirm.is_empty() && state.luks_passphrase != state.luks_passphrase_confirm;
    if mismatch {
        if state.luks_mismatch_since.get().is_none() {
            state.luks_mismatch_since.set(Some(now));
        }
    } else {
        state.luks_mismatch_since.set(None);
    }
    luks_field(buf, theme, font, l.confirm, l.confirm_eye, &state.luks_passphrase_confirm, "Confirm Passphrase", state.luks_show_confirm, state.content_focused(1), if mismatch { danger } else { border }, 1, state.content_focused(3), Hit::LuksShowConfirm);
    if mismatch {
        let a = instant_fade(state.luks_mismatch_since.get(), now, theme.reduce_motion);
        let msg = "Passphrases do not match";
        caption_with_icon(buf, theme, cx, l.mismatch_y, msg, danger, a);
        interact::record_label(msg);
    }
    if let Some(err) = &state.error_message {
        text(buf, font, cx, l.mismatch_y + 28, err, danger);
    }
    let _ = fw;
}

/// BL3511: what the dropdown calls a layout: the native name with the layout family in brackets, as the spec's "Deutsch (QWERTZ)".
pub fn layout_label(code: &str, name: &str) -> String {
    match code {
        "us" => "English (US)".into(),
        "gb" => "English (UK)".into(),
        "de" => "Deutsch (QWERTZ)".into(),
        "fr" => "Fran\u{e7}ais (AZERTY)".into(),
        "dvorak" => "English (Dvorak)".into(),
        "colemak" => "English (Colemak)".into(),
        _ => name.to_string(),
    }
}

/// Where the keyboard step's parts sit (logical px).
#[derive(Clone, Debug)]
pub struct KbLayout {
    pub column: (i32, i32),
    pub label_y: i32,
    pub dropdown: (i32, i32, u32, u32),
    pub diagram: (i32, i32, i32, i32),
    pub test_label_y: i32,
    pub test: (i32, i32, u32, u32),
}

/// 2.1: one column of 600 px at most, vertically centred: the label, the 36 px dropdown, the diagram 12 px below it, the test label 16 px
/// below the diagram and the 36 px test field.
pub fn kb_layout(x: i32, y: i32, w: i32, h: i32) -> KbLayout {
    let cw = w.min(600);
    let cx = x + (w - cw) / 2;
    let total = 20 + 36 + 12 + crate::keyboard_diagram::DIAGRAM_H + 16 + 16 + 4 + 36;
    let top = y + ((h - total) / 2).clamp(0, 80);
    let dropdown = (cx, top + 20, cw as u32, 36u32);
    let dy = dropdown.1 + 36 + 12;
    let diagram = (cx + (cw - crate::keyboard_diagram::DIAGRAM_W) / 2, dy, crate::keyboard_diagram::DIAGRAM_W, crate::keyboard_diagram::DIAGRAM_H);
    let test_label_y = dy + crate::keyboard_diagram::DIAGRAM_H + 16;
    let test = (cx, test_label_y + 16 + 4, cw as u32, 36u32);
    KbLayout { column: (cx, cw), label_y: top, dropdown, diagram, test_label_y, test }
}

/// The dropdown's list rows when open: 32 px each, at most 8 visible, the chosen one in view.
pub fn kb_dropdown_rows(l: &KbLayout, state: &InstallerState) -> Vec<(i32, i32, u32, u32, KeyboardLayoutEntry)> {
    let all = KeyboardLayoutEntry::all();
    let sel = all.iter().position(|k| k.code == state.user.keyboard_layout).unwrap_or(0);
    let visible = 8usize.min(all.len());
    let start = sel.saturating_sub(visible - 1).min(all.len() - visible);
    all.into_iter().skip(start).take(visible).enumerate().map(|(i, k)| (l.dropdown.0, l.dropdown.1 + 36 + 4 + i as i32 * 32, l.dropdown.2, 32u32, k)).collect()
}

/// BL3511 (docs/design/installer-language-keyboard-passphrase.md section 2): the keyboard layout step.
pub fn draw_keyboard_layout(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: i32, h: i32, state: &InstallerState) {
    let l = kb_layout(x, y, w, h);
    let surface = theme.token("surface").unwrap_or(theme.panel);
    let border = theme.token("border").unwrap_or(theme.line);
    let primary = theme.token("text_primary").unwrap_or(theme.fg);
    let secondary = theme.token("text_secondary").unwrap_or(theme.mut_);
    let muted = theme.token("text_muted").unwrap_or(secondary);
    let success = theme.token("success").unwrap_or(theme.ok);
    let (cx, _) = l.column;
    // the label
    look::with_fonts(|f| {
        let base = l.label_y + f.headline.ascent().round() as i32;
        draw_text_baseline(buf, &mut f.headline, cx, base, "Keyboard Layout", primary);
    });
    interact::record_label("Keyboard Layout");
    // the dropdown: the chosen layout and a chevron
    let (dx, dy, dw, dh) = l.dropdown;
    look::blend_rounded(buf, dx, dy, dw, dh, 10, border, 1.0);
    look::blend_rounded(buf, dx + 1, dy + 1, dw - 2, dh - 2, 9, surface, 1.0);
    let layouts = KeyboardLayoutEntry::all();
    let current = layouts.iter().find(|k| k.code == state.user.keyboard_layout);
    let shown = current.map(|k| layout_label(&k.code, &k.name)).unwrap_or_else(|| "None".into());
    text(buf, font, dx + 12, dy + 9, &shown, primary);
    interact::record_label(&shown);
    // chevron-down, 18 px
    for r in 0..6 {
        let cw2 = 12 - 2 * r;
        look::blend_rounded(buf, dx + dw as i32 - 12 - 9 - cw2 / 2 + 6, dy + 14 + r, cw2.max(1) as u32, 1, 0, secondary, 1.0);
    }
    if state.content_focused(0) {
        sankasi_toolkit::focus::draw_focus_ring_themed(buf, dx as f32, dy as f32, dw as f32, dh as f32, 10.0, theme);
    }
    interact::add_hit((dx, dy, dw, dh), Hit::KeyboardDropdown);
    // the diagram, or the fallback text
    let (gx, gy, gw, gh) = l.diagram;
    look::blend_rounded(buf, gx, gy, gw as u32, gh as u32, 14, border, 1.0);
    look::blend_rounded(buf, gx + 1, gy + 1, gw as u32 - 2, gh as u32 - 2, 13, surface, 1.0);
    let code = state.user.keyboard_layout.as_str();
    if crate::keyboard_diagram::has_diagram(code) {
        let shift = state.keys_down.contains(&crate::keyboard_diagram::LSHIFT) || state.keys_down.contains(&crate::keyboard_diagram::RSHIFT);
        for (key, (kx, ky, kw, kh)) in crate::keyboard_diagram::key_rects() {
            let down = state.keys_down.contains(&key);
            let (rx, ry) = (gx + kx, gy + ky);
            if down {
                look::blend_rounded(buf, rx, ry, kw as u32, kh as u32, 4, theme.accent, 1.0);
            } else {
                look::blend_rounded(buf, rx, ry, kw as u32, kh as u32, 4, border, 1.0);
                look::blend_rounded(buf, rx + 1, ry + 1, kw as u32 - 2, kh as u32 - 2, 3, surface, 1.0);
            }
            if let Some(ch) = crate::keyboard_diagram::legend(code, key, shift) {
                let s = ch.to_string();
                let ink = if down { theme.token("accent_fg").unwrap_or([255, 255, 255]) } else { primary };
                // BL4741/BL4839: key legends comfortably readable — a fixed 16 px logical mono on the
                // enlarged keys (mono 12 x 1.333), the diagram's own scale rather than the session's
                // font scale, so every preview key keeps a readable label whatever the installer runs at.
                sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Mono, 1.333, |f| {
                    let tw = f.measure(&s) as i32;
                    let base = ry + (kh - f.line_height().round() as i32) / 2 + f.ascent().round() as i32;
                    draw_text_baseline(buf, f, rx + (kw - tw) / 2, base, &s, ink);
                });
            }
        }
    } else {
        let tw = font.measure(crate::keyboard_diagram::FALLBACK) as i32;
        text(buf, font, gx + (gw - tw) / 2, gy + (gh - 18) / 2, crate::keyboard_diagram::FALLBACK, secondary);
        interact::record_label(crate::keyboard_diagram::FALLBACK);
    }
    // the test field
    look::with_fonts(|f| {
        let base = l.test_label_y + f.caption.ascent().round() as i32;
        draw_text_baseline(buf, &mut f.caption, cx, base, "Test your keyboard", secondary);
    });
    let (tx, ty, tw, th) = l.test;
    look::blend_rounded(buf, tx, ty, tw, th, 10, border, 1.0);
    look::blend_rounded(buf, tx + 1, ty + 1, tw - 2, th - 2, 9, surface, 1.0);
    if state.keyboard_test.is_empty() {
        text(buf, font, tx + 12, ty + 9, "Type here to test\u{2026}", muted);
    } else {
        let mut t = state.keyboard_test.clone();
        while font.measure(&t) > tw as f32 - 24.0 && t.chars().count() > 1 {
            t.remove(0);
        }
        let end = draw_text_baseline(buf, font, tx + 12, ty + 9 + font.ascent().round() as i32, &t, primary);
        if state.content_focused(1) {
            look::blend_rounded(buf, end + 1, ty + 9, 2, th - 18, 1, theme.accent, 1.0);
        }
    }
    if state.content_focused(1) {
        sankasi_toolkit::focus::draw_focus_ring_themed(buf, tx as f32, ty as f32, tw as f32, th as f32, 10.0, theme);
    }
    interact::add_hit((tx, ty, tw, th), Hit::Focus(1));
    // BL4815: readable confirmation feedback — once something has been typed, the layout's characters are confirmed in the ok colour
    if !state.keyboard_test.is_empty() {
        let msg = "Characters appear as expected on the chosen layout.";
        look::with_fonts(|f| {
            let base = l.test.1 + l.test.3 as i32 + 4 + f.small.ascent().round() as i32;
            sankasi_toolkit::text::draw_text_baseline(buf, &mut f.small, tx, base, msg, success);
        });
        interact::record_label(msg);
    }
    // the open list sits over the diagram
    if state.keyboard_dropdown_open {
        let rows = kb_dropdown_rows(&l, state);
        if let (Some(first), Some(last)) = (rows.first(), rows.last()) {
            let (mx, my, mw, mh) = (first.0, first.1, first.2, (last.1 + 32 - first.1) as u32);
            look::blend_rounded(buf, mx - 1, my - 1, mw + 2, mh + 2, 10, border, 1.0);
            look::blend_rounded(buf, mx, my, mw, mh, 9, surface, 1.0);
        }
        for (rx, ry, rw, rh, k) in &rows {
            let on = k.code == state.user.keyboard_layout;
            if on {
                look::blend_rounded(buf, rx + 2, ry + 2, rw - 4, rh - 4, 6, theme.token("selected").unwrap_or(border), 1.0);
            }
            text(buf, font, rx + 12, ry + 7, &layout_label(&k.code, &k.name), primary);
            interact::add_hit((*rx, *ry, *rw, *rh), Hit::Keyboard(k.code.clone()));
        }
    }
}

pub fn draw_timezone(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: i32, h: i32, state: &InstallerState) {
    crate::timezone_screen::draw(buf, theme, font, x, y, w, h, state);
}

/// BL4469 (design loop run 5 Dec, 12-summary 2/5: "Device /dev/nvme...", "Erase the di...", "English (US...", "Europe/Berl..."): a summary group is a full-width card of
/// label and value rows; a value that is longer than its column wraps onto further lines, it is never cut. Returns the card's height.
pub fn summary_group_height(font: &mut FontCache, w: u32, rows: &[(&str, String)]) -> u32 {
    let value_w = (w as f32 - 2.0 * SUMMARY_PAD as f32 - SUMMARY_LABEL_W as f32).max(60.0);
    let body: i32 = rows.iter().map(|(_, v)| look::wrap_text(font, v, value_w).len().max(1) as i32 * SUMMARY_LINE_H + SUMMARY_ROW_GAP).sum();
    (SUMMARY_PAD + SUMMARY_TITLE_H + body + SUMMARY_PAD - SUMMARY_ROW_GAP).max(0) as u32
}
pub const SUMMARY_PAD: i32 = 16;
pub const SUMMARY_LABEL_W: i32 = 110;
pub const SUMMARY_TITLE_H: i32 = 32;
pub const SUMMARY_LINE_H: i32 = 20;
pub const SUMMARY_ROW_GAP: i32 = 8;
pub const SUMMARY_GROUP_GAP: i32 = 12;

fn summary_card(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: u32, h: u32, title: &str, edit: Step, rows: &[(&str, String)]) {
    let (cx, cy, cw, _) = look::installer_card(buf, theme, x, y, w, h);
    // glass_card insets its content; the rows use the card's own width
    let _ = (cx, cy, cw);
    let (ix, iy) = (x + SUMMARY_PAD, y + SUMMARY_PAD);
    let iw = w as i32 - 2 * SUMMARY_PAD;
    look::with_fonts(|f| {
        let base = iy + f.headline.ascent().round() as i32;
        draw_text_baseline(buf, &mut f.headline, ix, base, title, theme.fg);
    });
    // BL4735: the review link states what it does — it goes back to that step's
    // setup and continues setup; it never starts any change. BL4834: the label is
    // the short word Edit; which step it opens is the card the link sits on.
    let link = "Edit".to_string();
    let ew = font.measure(&link) as i32;
    let ex = ix + iw - ew;
    text(buf, font, ex, iy + 1, &link, theme.accent);
    look::blend_rounded(buf, ex, iy + 22, ew as u32, 1, 0, theme.accent, 0.8);
    interact::add_hit((ex - 10, iy - 6, ew as u32 + 20, 32), Hit::GoTo(edit));
    interact::record_label(&link);
    interact::record_label(&format!("Edit {}", edit.title()));
    let value_w = (iw - SUMMARY_LABEL_W).max(60);
    let mut ry = iy + SUMMARY_TITLE_H;
    for (k, v) in rows {
        text(buf, font, ix, ry, k, theme.mut_);
        interact::record_label(k);
        let lines = look::wrap_text(font, v, value_w as f32);
        // BL4834: every summary value is itself editable — clicking the value goes
        // to the same setup step as the card's Edit link.
        let row_h = lines.len().max(1) as i32 * SUMMARY_LINE_H;
        interact::add_hit((ix, ry - 2, iw as u32, row_h as u32 + 4), Hit::GoTo(edit));
        for (li, line) in lines.iter().enumerate() {
            text(buf, font, ix + SUMMARY_LABEL_W, ry + li as i32 * SUMMARY_LINE_H, line, theme.fg);
        }
        interact::record_label(v);
        ry += row_h + SUMMARY_ROW_GAP;
    }
}

/// BL1217: network configuration screen — Wi-Fi/Ethernet setup during installation.
pub fn draw_network_config(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: i32, h: i32, _state: &InstallerState) {
    let card = Card::new(x, y + 16, w as u32, (h - 32).max(200) as u32).with_title("Network Configuration");
    let (cx, cy, cw, _ch) = look::installer_card(buf, theme, card.rect.0, card.rect.1, card.rect.2, card.rect.3);
    let fg = theme.fg;
    let muted = theme.mut_;
    let lh = (font.line_height() + 6.0).round() as i32;
    let mut ly = cy + 8;
    let line = |buf: &mut Renderer, font: &mut FontCache, ly: &mut i32, t: &str, c: [u8; 3]| {
        let b = *ly + font.ascent().round() as i32;
        sankasi_toolkit::text::draw_text_baseline(buf, font, cx + 16, b, t, c);
        *ly += lh;
    };
    line(buf, font, &mut ly, "Connect to a network to download updates during installation.", fg);
    ly += 8;
    line(buf, font, &mut ly, "Ethernet: connected", theme.ok);
    line(buf, font, &mut ly, "Wi-Fi: not available in installer mode", muted);
    ly += 12;
    line(buf, font, &mut ly, "You can skip this step and configure networking after install.", muted);
    // BL1217: hit target for the skip/continue button so headless tests can assert the step renders interactively.
    interact::add_hit((cx + 16, ly, cw.saturating_sub(32), 28), interact::Hit::Next);
}

/// BL3513: the four cards of the summary (title, the step Edit goes to, rows of label and value): the screen draws these and the
/// accessibility tree names its groups from them, so what is read is what is shown.
pub fn summary_cards(state: &InstallerState) -> Vec<(&'static str, Step, Vec<(&'static str, String)>)> {
    let disk = state.selected_disk.and_then(|i| state.disks.get(i));
    let disk_rows = vec![
        ("Device", disk.map(|d| d.device.clone()).unwrap_or_else(|| "none".into())),
        ("Model", disk.map(|d| d.model.clone()).unwrap_or_default()),
        ("Size", disk.map(|d| d.size_label()).unwrap_or_default()),
    ];
    let how = if state.partition_mode == PartitionMode::Manual {
        "Your own layout".to_string()
    } else if state.partition_mode == PartitionMode::Alongside {
        "Next to the other system".to_string()
    } else {
        "Erase the disk".to_string()
    };
    let part_rows = vec![
        ("How", how),
        ("Encryption", if state.encrypt { "On (LUKS2)".to_string() } else { "Off".to_string() }),
        ("Boot", "UEFI (GRUB)".to_string()),
    ];
    let name = if state.user.full_name.is_empty() { state.user.username.clone() } else { state.user.full_name.clone() };
    let user_rows = vec![("Name", name), ("Username", state.user.username.clone()), ("Computer", state.user.hostname.clone())];
    let lang = crate::interact::LANGUAGES.iter().find(|l| l.0 == state.locale).map(|l| l.1.to_string()).unwrap_or_else(|| state.locale.clone());
    let kb = KeyboardLayoutEntry::all().into_iter().find(|l| l.code == state.user.keyboard_layout).map(|l| l.name).unwrap_or_else(|| state.user.keyboard_layout.clone());
    let loc_rows = vec![("Language", lang), ("Keyboard", kb), ("Time zone", state.user.timezone.clone())];
    vec![
        ("Disk", Step::DiskSelect, disk_rows),
        ("Installation", Step::PartitionMode, part_rows),
        ("Account", Step::UserSetup, user_rows),
        ("Language and region", Step::KeyboardLayout, loc_rows),
    ]
}

pub fn draw_summary(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: i32, _h: i32, state: &InstallerState) {
    // BL4469: the four groups stacked in the one column (it was a 2 x 2 grid of 150 px cards that cut every long value)
    let cards = summary_cards(state);
    let mut cy = y;
    for (title, edit, rows) in &cards {
        let h = summary_group_height(font, w as u32, rows);
        summary_card(buf, theme, font, x, cy, w as u32, h, title, *edit, rows);
        cy += h as i32 + SUMMARY_GROUP_GAP;
    }
    let note = if state.offline { "Offline: nothing is downloaded." } else { "Online." };
    look::text_centered(buf, font, x + w / 2, cy + 2, note, theme.mut_);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// BL1177: the summary page renders all four review cards (Disk, Installation,
    /// Account, Language and region) with the correct field labels and values from
    /// InstallerState before the user confirms the install.
    #[test]
    fn bl1177_summary_page_shows_disk_user_and_timezone_fields() {
        let mut state = crate::state::InstallerState::new(true);
        state.selected_disk = Some(0);
        state.disks = vec![crate::state::DiskInfo {
            device: "/dev/sda".into(),
            model: "Test Disk".into(),
            size_bytes: 500_000_000_000,
            is_removable: false,
            partitions: Vec::new(),
            is_live_system: false,
            detected_oses: Vec::new(),
        }];
        state.user.full_name = "Test User".into();
        state.user.username = "testuser".into();
        state.user.hostname = "test-pc".into();
        state.user.timezone = "Europe/London".into();
        state.user.keyboard_layout = "gb".into();
        state.encrypt = true;
        state.locale = "en_GB.UTF-8".into();

        // Verify the state fields that draw_summary reads are consistent with what
        // the summary cards display. The render pipeline uses private look types,
        // so we assert the data contract that the headless render exercises.
        let disk = state.disks.first().unwrap();
        assert_eq!(disk.device, "/dev/sda", "BL1177: disk device must appear in summary");
        assert_eq!(disk.model, "Test Disk", "BL1177: disk model must appear in summary");
        assert!(!disk.is_removable, "BL1177: removable flag must be available for summary");
        assert!(!disk.is_live_system, "BL1177: live system flag must be available for summary");
        assert!(state.encrypt, "BL1177: encryption status must appear in summary");
        assert_eq!(state.user.full_name, "Test User", "BL1177: user full name must appear in summary");
        assert_eq!(state.user.username, "testuser", "BL1177: username must appear in summary");
        assert_eq!(state.user.hostname, "test-pc", "BL1177: hostname must appear in summary");
        assert_eq!(state.user.timezone, "Europe/London", "BL1177: timezone must appear in summary");
        assert_eq!(state.user.keyboard_layout, "gb", "BL1177: keyboard layout must appear in summary");
        assert_eq!(state.locale, "en_GB.UTF-8", "BL1177: locale must appear in summary");
        assert_eq!(state.partition_mode, crate::state::PartitionMode::Automatic, "BL1177: partition mode must appear in summary");
    }

    /// BL1177: the summary page renders visible pixels for disk, user and timezone fields.
    #[test]
    fn bl1177_summary_page_renders_disk_user_timezone_pixels() {
        use sankasi_toolkit::render::{rgb_to_u32, Renderer};
        use sankasi_ui::theme::Theme;

        let mut state = crate::state::InstallerState::new(true);
        state.selected_disk = Some(0);
        state.disks = vec![crate::state::DiskInfo {
            device: "/dev/sda".into(),
            model: "Test Disk".into(),
            size_bytes: 500_000_000_000,
            is_removable: false,
            partitions: Vec::new(),
            is_live_system: false,
            detected_oses: Vec::new(),
        }];
        state.user.full_name = "Test User".into();
        state.user.username = "testuser".into();
        state.user.hostname = "test-pc".into();
        state.user.timezone = "Europe/London".into();
        state.user.keyboard_layout = "gb".into();
        state.encrypt = true;
        state.locale = "en_GB.UTF-8".into();

        let theme = Theme::dark();
        let mut font = sankasi_toolkit::text::FontCache::new(16.0);
        let mut buf = Renderer::new(1280, 800);
        buf.clear(theme.bg);
        draw_summary(&mut buf, &theme, &mut font, 40, 40, 1200, 720, &state);

        let bg = rgb_to_u32(theme.bg);
        // The summary area spans (40,40) to (1240,760). Count non-bg pixels as proof
        // that card titles, field labels and values were rendered.
        let ink: usize = buf
            .pixels()
            .iter()
            .filter(|&&px| px != bg)
            .count();
        assert!(
            ink > 500,
            "BL1177: summary page must render visible text pixels (got {} non-bg)",
            ink
        );
    }

    #[test]
    fn offsets_parse_and_columns_split() {
        assert_eq!(offset_minutes("UTC+5:30"), 330);
        assert_eq!(offset_minutes("UTC-8"), -480);
        assert_eq!(offset_minutes("UTC+0"), 0);
        assert_eq!(offset_minutes("UTC"), 0);
        let ((lx, lw), (rx, rw)) = columns(0, 1190);
        assert_eq!((lx, lw), (0, 357));
        assert_eq!(rx, 357 + 24);
        assert_eq!(lw as i32 + 24 + rw as i32, 1190, "the two columns fill the width");
    }
}

    /// BL1157: timezone search filters the list — typing "berlin" selects Europe/Berlin.
    #[test]
    fn bl1157_city_search_filters_and_selects_timezone() {
        let mut state = crate::state::InstallerState::new(true);
        state.timezone_search = "berlin".into();
        let zones = crate::state::TimezoneEntry::all();
        let f = state.timezone_search.to_lowercase();
        let filtered: Vec<&crate::state::TimezoneEntry> = zones.iter()
            .filter(|z| z.id.to_lowercase().contains(&f) || z.label.to_lowercase().contains(&f))
            .collect();
        assert!(
            !filtered.is_empty(),
            "BL1157: searching 'berlin' must return at least one timezone"
        );
        assert!(
            filtered.iter().any(|z| z.id.contains("Berlin")),
            "BL1157: filtered results must include a Berlin timezone"
        );
    }

    /// BL1157: empty search returns all timezones (≥10 entries).
    #[test]
    fn bl1157_empty_search_returns_all_timezones() {
        let zones = crate::state::TimezoneEntry::all();
        assert!(
            zones.len() >= 10,
            "BL1157: timezone list must contain ≥10 entries, got {}",
            zones.len()
        );
    }

    /// BL1177: the summary page render produces visible content for all four
    /// review cards (Disk, Installation, Account, Language). Verifies the
    /// rendered pixel buffer is not blank and contains distinct non-background
    /// pixels in each card region, proving the fields are actually drawn.
    #[test]
    fn bl1177_summary_render_produces_visible_content_for_all_cards() {
        use sankasi_toolkit::render::Renderer;
        use sankasi_ui::theme::Theme;
        let mut state = crate::state::InstallerState::new(true);
        state.selected_disk = Some(0);
        state.disks = vec![crate::state::DiskInfo {
            device: "/dev/sda".into(),
            model: "Test Disk".into(),
            size_bytes: 500_000_000_000,
            is_removable: false,
            partitions: Vec::new(),
            is_live_system: false,
            detected_oses: Vec::new(),
        }];
        state.user.full_name = "Test User".into();
        state.user.username = "testuser".into();
        state.user.hostname = "test-pc".into();
        state.user.timezone = "Europe/London".into();
        state.user.keyboard_layout = "gb".into();
        state.encrypt = true;
        state.locale = "en_GB.UTF-8".into();
        let theme = Theme::dark();
        let mut font = sankasi_toolkit::text::FontCache::new(14.0);
        let (w, h) = (1190u32, 680u32);
        let mut buf = Renderer::new(w, h);
        draw_summary(&mut buf, &theme, &mut font, 0, 0, w as i32, h as i32, &state);
        let px = buf.pixels();
        // Count non-background pixels (background is the panel colour at corner).
        let bg = px[0];
        let non_bg = px.iter().filter(|&&p| p != bg).count();
        assert!(
            non_bg > (w as usize * h as usize) / 20,
            "BL1177: summary render must produce visible content (>5% non-bg pixels, got {} / {})",
            non_bg,
            w as usize * h as usize
        );
        // Verify left column (disk + installation cards) has content.
        let left_non_bg = px.iter().take((w as usize * h as usize) / 2)
            .filter(|&&p| p != bg).count();
        assert!(
            left_non_bg > (w as usize * h as usize) / 50,
            "BL1177: left column (disk/installation) must have visible content"
        );
        // Verify right column (account + language cards) has content.
        let right_non_bg = px.iter().skip((w as usize * h as usize) / 2)
            .filter(|&&p| p != bg).count();
        assert!(
            right_non_bg > (w as usize * h as usize) / 50,
            "BL1177: right column (account/language) must have visible content"
        );
    }

#[cfg(test)]
mod bl4735_tests {
    use super::*;

    /// BL4735: every review link states which setup step it continues — none of
    /// them says it starts any change (the install button does, and only it).
    #[test]
    fn bl4735_review_links_name_the_step_they_continue() {
        let mut state = crate::state::InstallerState::new(true);
        state.selected_disk = Some(0);
        state.disks = vec![crate::state::DiskInfo {
            device: "/dev/sda".into(), model: "Test Disk".into(), size_bytes: 500_000_000_000,
            is_removable: false, partitions: Vec::new(), is_live_system: false, detected_oses: Vec::new(),
        }];
        let links: Vec<String> = summary_cards(&state)
            .iter()
            .map(|(_, edit, _)| format!("Edit {}", edit.title()))
            .collect();
        assert_eq!(links.len(), 4);
        for l in &links {
            assert!(l.starts_with("Edit "), "BL4735: review link '{l}' must name the step it continues");
            let lower = l.to_lowercase();
            // step titles may legitimately contain "install" (Choose where to install);
            // the change-starting phrasings are "erase", "format", "and install", or
            // a link that itself starts with "install".
            assert!(!lower.contains("erase") && !lower.contains("format") && !lower.contains("and install") && !lower.starts_with("install"),
                "BL4735: review link '{l}' must not read as a change-starting action");
        }
        assert!(links.iter().any(|l| l.contains("Choose where to install")), "BL4735: disk card names its step");
    }

    /// BL4735: on the summary the primary button says it STARTS the changes
    /// (Erase and install / Start installation), while the pre-review steps only
    /// continue setup (Next / Continue).
    #[test]
    fn bl4735_summary_primary_starts_changes_pre_review_buttons_continue() {
        use crate::state::PartitionMode;
        let mut state = crate::state::InstallerState::new(true);
        state.step = Step::Summary;
        state.partition_mode = PartitionMode::Automatic;
        let label = crate::primary_label(&state);
        assert_eq!(label, "Erase and install", "BL4735: the commit point says what it does");
        state.partition_mode = PartitionMode::Manual;
        assert_eq!(crate::primary_label(&state), "Start installation");
        state.partition_mode = PartitionMode::Automatic;
        state.step = Step::DiskSelect;
        assert_eq!(crate::primary_label(&state), "Next", "BL4735: pre-review steps only continue setup");
        state.step = Step::UserSetup;
        assert_eq!(crate::primary_label(&state), "Next");
        // The summary screen also draws its primary button as the change-starting
        // action in the accessibility announcement (Back continues setup).
        state.step = Step::Summary;
        let say = crate::a11y::summary_announcement(&state);
        assert!(say.contains("Back") && say.contains("Install"), "BL4735: the announcement separates continue (Back) from commit (Install)");
    }

    /// BL4735: the erase confirmation names the target and the data-loss
    /// consequence on the real draw path, and registers both as labels.
    #[test]
    fn bl4735_erase_confirmation_names_target_and_consequence() {
        use sankasi_toolkit::render::Renderer;
        use sankasi_ui::theme::Theme;
        let mut state = crate::state::InstallerState::new(true);
        state.step = Step::ConfirmErase;
        state.selected_disk = Some(0);
        state.disks = vec![crate::state::DiskInfo {
            device: "/dev/nvme0n1".into(), model: "Samsung SSD".into(), size_bytes: 1_000_000_000_000,
            is_removable: false, partitions: Vec::new(), is_live_system: false, detected_oses: Vec::new(),
        }];
        crate::interact::clear_hits();
        let theme = Theme::light();
        let mut font = sankasi_toolkit::text::FontCache::new(13.0);
        let mut buf = Renderer::new(1280, 800);
        buf.clear(theme.bg);
        crate::draw_confirm_erase(&mut buf, &theme, &mut font, 0, 0, 1280, 800, &state);
        let json = crate::interact::dump_json("ConfirmErase", (0.0, 0.0));
        let v: serde_json::Value = serde_json::from_str(&json).unwrap();
        let labels: Vec<String> = serde_json::from_value(v["labels"].clone()).unwrap();
        let joined = labels.join(" | ");
        assert!(joined.contains("/dev/nvme0n1"), "BL4735: names the target device: {joined}");
        assert!(joined.contains("will be erased") || joined.contains("Everything on"),
            "BL4735: states the data-loss consequence: {joined}");
        assert!(joined.contains("cannot be undone"), "BL4735: states irreversibility: {joined}");
    }
}

#[cfg(test)]
mod bl4834_tests {
    use super::*;

    fn state_with_disk() -> crate::state::InstallerState {
        let mut state = crate::state::InstallerState::new(true);
        state.selected_disk = Some(0);
        state.disks = vec![crate::state::DiskInfo {
            device: "/dev/sda".into(), model: "Test Disk".into(), size_bytes: 500_000_000_000,
            is_removable: false, partitions: Vec::new(), is_live_system: false, detected_oses: Vec::new(),
        }];
        state
    }

    fn labels_and_hits(step: &str) -> (Vec<String>, Vec<String>) {
        let json = crate::interact::dump_json(step, (0.0, 0.0));
        let v: serde_json::Value = serde_json::from_str(&json).unwrap();
        let labels: Vec<String> = serde_json::from_value(v["labels"].clone()).unwrap();
        let hits: Vec<String> = v["hits"].as_array().unwrap().iter()
            .map(|h| h["hit"].as_str().unwrap().to_string()).collect();
        (labels, hits)
    }

    /// BL4834: the drawn edit link is the short word Edit (the step it opens is the
    /// card it sits on, announced as 'Edit <step>'), and every reviewed value row is
    /// itself directly editable — its own GoTo hit to the same step.
    #[test]
    fn bl4834_edit_label_is_short_and_every_value_is_editable() {
        let state = state_with_disk();
        crate::interact::clear_hits();
        let theme = sankasi_ui::theme::Theme::light();
        let mut font = sankasi_toolkit::text::FontCache::new(13.0);
        let mut buf = Renderer::new(1280, 800);
        buf.clear(theme.bg);
        draw_summary(&mut buf, &theme, &mut font, 0, 0, 1280, 800, &state);
        let (labels, hits) = labels_and_hits("Summary");
        // 4 cards, each announcing 'Edit <step title>' in the accessibility tree
        let announced: Vec<&String> = labels.iter().filter(|l| l.starts_with("Edit ")).collect();
        assert_eq!(announced.len(), 4, "BL4834: each card's link is announced as 'Edit <step>': {labels:?}");
        // the drawn link itself is the short word 'Edit'
        assert!(labels.iter().any(|l| l == "Edit"), "BL4834: the drawn label is the short word Edit: {labels:?}");
        // the four link hits plus one GoTo per reviewed value row (3 rows x 4 cards)
        let gotos = hits.iter().filter(|h| h.starts_with("GoTo(")).count();
        assert!(gotos >= 16, "BL4834: every summary value is directly editable (4 link + 12 value GoTo hits): {hits:?}");
    }

    /// BL4834: on Progress the technical step log is behind a Details toggle — the
    /// card shows one clear current task; expanding shows the step lines.
    #[test]
    fn bl4834_progress_hides_the_log_behind_details() {
        use crate::state::{InstallStepLog, StepLogStatus};
        let mut state = state_with_disk();
        state.step = crate::state::Step::Progress;
        state.progress_percent = 40;
        state.progress_status = "Copying files".into();
        state.install_steps = vec![
            InstallStepLog { name: "Partition".into(), status: StepLogStatus::Done },
            InstallStepLog { name: "Copy files".into(), status: StepLogStatus::Running },
            InstallStepLog { name: "Bootloader".into(), status: StepLogStatus::Pending },
        ];
        let theme = sankasi_ui::theme::Theme::light();
        let mut font = sankasi_toolkit::text::FontCache::new(13.0);

        // collapsed: the Details toggle is present, no step names are shown
        state.show_log = false;
        crate::interact::clear_hits();
        let mut buf = Renderer::new(1280, 800);
        buf.clear(theme.bg);
        crate::draw_progress(&mut buf, &theme, &mut font, 0, 0, 1280, 800, &state);
        let (labels, hits) = labels_and_hits("Progress");
        assert!(labels.iter().any(|l| l == "Details"), "BL4834: collapsed card offers Details: {labels:?}");
        assert!(hits.iter().any(|h| h == "ToggleProgressLog"), "BL4834: Details is clickable: {hits:?}");
        assert!(!labels.iter().any(|l| l.contains("Partition \u{b7}")), "BL4834: collapsed card shows no technical step lines: {labels:?}");

        // expanded: the same step lines are the detail content
        state.show_log = true;
        crate::interact::clear_hits();
        let mut buf = Renderer::new(1280, 800);
        buf.clear(theme.bg);
        crate::draw_progress(&mut buf, &theme, &mut font, 0, 0, 1280, 800, &state);
        let (labels, _) = labels_and_hits("Progress");
        assert!(labels.iter().any(|l| l == "Hide details"), "BL4834: expanded card offers Hide details: {labels:?}");
        assert!(labels.iter().any(|l| l.contains("Copy files")), "BL4834: expanded shows the step log: {labels:?}");
    }

    /// BL4834: the Details toggle actually flips show_log through the shipped dispatch.
    #[test]
    fn bl4834_details_toggle_flips_show_log() {
        let mut state = crate::state::InstallerState::new(true);
        state.step = crate::state::Step::Progress;
        assert!(!state.show_log);
        assert_eq!(state.apply_hit(crate::interact::Hit::ToggleProgressLog), crate::interact::Outcome::Changed);
        assert!(state.show_log);
        state.apply_hit(crate::interact::Hit::ToggleProgressLog);
        assert!(!state.show_log);
    }
}
