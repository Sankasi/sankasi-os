//! BL2544 (docs/design/installer-and-notifications.md section 2): the account form on rendered frames. The username is checked against the
//! portable POSIX set `[a-z_][a-z0-9_-]*` as it is typed (an inline error in the `danger` caption role, with its icon, in the same frame, gone
//! with valid input); the strength meter has three 4 px segments, 4 px apart, lit one, two or three (Weak `danger`, Fair `warning`, Strong
//! `success`) with its word to the right; the full name takes any script; a mismatched confirmation or an invalid username stops the step.
use super::*;
use crate::interact::{self, Hit};
use crate::state::{username_error, PasswordStrength, Step};

fn frame(state: &InstallerState) -> (Renderer, Theme) {
    let theme = Theme::dark();
    let mut font = FontCache::new(16.0);
    let mut buf = Renderer::new(1920, 1080);
    draw_frame(&mut buf, &theme, &mut font, state);
    (buf, theme)
}

fn px(buf: &Renderer, x: i32, y: i32) -> [u8; 3] {
    let p = buf.pixels()[(y as usize) * 1920 + x as usize];
    [(p >> 16) as u8, (p >> 8) as u8, p as u8]
}

fn near(a: [u8; 3], b: [u8; 3], tol: i32) -> bool {
    (0..3).all(|i| (a[i] as i32 - b[i] as i32).abs() <= tol)
}

/// The rectangle a hit answers on (found by scanning the hit map).
fn rect_of(hit: &Hit) -> (i32, i32, i32, i32) {
    let (mut x0, mut y0, mut x1, mut y1) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    for y in (0..1080).step_by(2) {
        for x in (0..1920).step_by(2) {
            if interact::hit_at(x, y).as_ref() == Some(hit) {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x);
                y1 = y1.max(y);
            }
        }
    }
    (x0, y0, x1 - x0 + 2, y1 - y0 + 2)
}

fn account_step() -> InstallerState {
    let mut s = InstallerState::new(true);
    s.step = Step::UserSetup;
    s.user.full_name = "Dev User".into();
    s
}

#[test]
fn bl2544_the_username_is_checked_against_the_portable_posix_set() {
    for ok in ["dev_user", "_x", "a-b9", "a", "_"] {
        assert_eq!(username_error(ok), None, "{ok}");
    }
    for bad in ["User Name", "Dev", "1abc", "a b", "-x", "\u{ef}x", "a.b", "a@b"] {
        assert!(username_error(bad).is_some(), "{bad}");
    }
    assert_eq!(username_error(""), None, "nothing typed yet is not an error (the step still asks for a name)");
}

#[test]
fn bl2544_an_invalid_username_shows_the_danger_caption_error_and_its_icon_in_the_same_frame_and_valid_input_clears_it() {
    let mut s = account_step();
    s.focus = 1;
    s.username_touched = true;
    s.type_text("User Name");
    assert_eq!(s.user.username, "User Name", "an invalid name is typed, not dropped: the error is how it is reported");
    let (buf, theme) = frame(&s);
    let (bx, by, bw, bh) = rect_of(&Hit::Focus(1));
    assert!(bw >= 300 && bw <= 402, "the 400 px column: {bw}");
    // the field's ring is the danger colour, and below the box (4 px) the icon (12 x 12) and the words
    assert!((bx..bx + bw).any(|x| { let p = px(&buf, x, by - 1); p[0] as i32 - p[1] as i32 > 15 }), "the field is ringed in danger");
    let mut danger_below = 0;
    for y in by + bh + 2..by + bh + 22 {
        for x in bx..bx + 420 {
            if near(px(&buf, x, y), theme.danger, 45) {
                danger_below += 1;
            }
        }
    }
    assert!(danger_below > 60, "the icon and the error words are drawn in the danger colour under the field: {danger_below} px");
    // BL4331 (design-pc4-simple): the error is one inline 13 px danger line under the field, with no icon
    assert!(
        interact::dump_json("UserSetup", (0.0, 0.0)).contains("Username must start with a"),
        "the error words were painted: {}",
        interact::dump_json("UserSetup", (0.0, 0.0))
    );
    // valid input: gone within the next frame
    s.user.username.clear();
    s.type_text("dev_user");
    let (buf2, _) = frame(&s);
    let (bx, by, _, bh) = rect_of(&Hit::Focus(1));
    let mut danger_after = 0;
    for y in by + bh + 2..by + bh + 22 {
        for x in bx..bx + 420 {
            if near(px(&buf2, x, y), theme.danger, 45) {
                danger_after += 1;
            }
        }
    }
    assert_eq!(danger_after, 0, "valid input clears the error in one frame");
}

#[test]
fn bl2544_the_strength_meter_has_three_segments_lit_by_the_three_levels_in_danger_warning_success() {
    let theme = Theme::dark();
    assert_eq!(PasswordStrength::from_password("abc"), PasswordStrength::Weak);
    assert_eq!(PasswordStrength::from_password("Abcdefg1"), PasswordStrength::Fair);
    assert_eq!(PasswordStrength::from_password("Abcdefgh1234!"), PasswordStrength::Strong);
    for (pw, lit, colour) in [("abc", 1usize, theme.danger), ("Abcdefg1", 2, theme.warn), ("Abcdefgh1234!", 3, theme.ok)] {
        let mut s = account_step();
        s.user.password_plain = pw.into();
        let (buf, _) = frame(&s);
        let (bx, by, bw, bh) = rect_of(&Hit::Focus(2));
        let my = by + bh + 8;
        // the segments: runs along the row 2 px into the meter that differ from the background just above them
        let bg = px(&buf, bx + 2, my - 3);
        let mut runs: Vec<(i32, i32)> = Vec::new();
        let mut start = None;
        for x in bx..bx + bw {
            let on = !near(px(&buf, x, my + 2), bg, 6);
            match (start, on) {
                (None, true) => start = Some(x),
                (Some(a), false) => { runs.push((a, x)); start = None; }
                _ => {}
            }
        }
        if let Some(a) = start { runs.push((a, bx + bw)); }
        // drop the word's glyph runs: the segments are the first three, the widest
        let segs: Vec<(i32, i32)> = runs.iter().copied().take(3).collect();
        assert_eq!(segs.len(), 3, "{pw}: three segments, got {runs:?}");
        let w0 = segs[0].1 - segs[0].0;
        for (a, b) in &segs {
            assert!(((b - a) - w0).abs() <= 1, "{pw}: equal thirds {segs:?}");
        }
        // the segments are 4 px apart: the measured runs lose the one anti-aliased pixel of each rounded end, so the pitch is the run
        // plus 2 (the ends) plus the 4 px gap
        for pair in segs.windows(2) {
            assert!((pair[1].0 - pair[0].0 - (w0 + 2 + 4)).abs() <= 1, "{pw}: 4 px between segments {segs:?}");
        }
        // 4 px tall: rows my..my+3 are in, the row above and the one below are not
        let mid = (segs[0].0 + segs[0].1) / 2;
        let seg_colour = px(&buf, mid, my + 2);
        let tall = (my - 6..my + 10).filter(|y| near(px(&buf, mid, *y), seg_colour, 6)).count();
        assert_eq!(tall, 4, "{pw}: 4 px high");
        for (i, (a, b)) in segs.iter().enumerate() {
            let c = px(&buf, (a + b) / 2, my + 2);
            if i < lit {
                assert!(near(c, colour, 6), "{pw}: segment {i} is lit in {colour:?}, got {c:?}");
            } else {
                assert!(!near(c, colour, 20), "{pw}: segment {i} is unlit, got {c:?}");
            }
        }
    }
}

#[test]
fn bl2544_the_full_name_takes_any_script_and_the_step_needs_a_valid_username_and_a_matching_confirmation() {
    let mut s = account_step();
    s.focus = 0;
    s.type_text("\u{bb0}\u{bbe}\u{bae}\u{bcd} \u{b95}\u{bc1}\u{bae}\u{bbe}\u{bb0}\u{bcd}");
    assert!(s.user.full_name.ends_with("\u{b95}\u{bc1}\u{bae}\u{bbe}\u{bb0}\u{bcd}"), "Indic text is kept whole: {}", s.user.full_name);
    // an invalid username stops the step, with the same words
    s.user.username = "User Name".into();
    s.user.password_plain = "Abcdefgh1234!".into();
    s.user.password_confirm = "Abcdefgh1234!".into();
    assert_eq!(s.try_advance(), interact::Outcome::Changed);
    assert_eq!(s.step, Step::UserSetup);
    assert_eq!(s.error_message.as_deref(), Some(crate::state::USERNAME_ERROR));
    // a valid one with a confirmation that differs also stops
    s.user.username = "dev_user".into();
    s.user.password_confirm = "Abcdefgh1234?".into();
    s.try_advance();
    assert_eq!(s.step, Step::UserSetup);
    assert!(s.error_message.as_deref().unwrap().contains("do not match"));
    // valid username, strong password, the same confirmation: on to the next step
    s.user.password_confirm = "Abcdefgh1234!".into();
    s.try_advance();
    assert_ne!(s.step, Step::UserSetup, "the account step proceeds");
}
