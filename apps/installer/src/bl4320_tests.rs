//! BL4320 (owner on the test laptop, first real-hardware install): the Privacy step. Next works with sharing OFF (the default); the description is in normal case and inside its card;
//! the toggle does not touch its label; the step header names Privacy. Rendered at 1920 x 1080.
use super::*;
use crate::interact::{self, Hit};
use crate::state::Step;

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
fn privacy_step() -> InstallerState {
    let mut s = InstallerState::new(true);
    s.step = Step::Privacy;
    s.focus = 1; // no focus ring
    s
}
fn apart(a: [u8; 3], b: [u8; 3]) -> bool {
    (0..3).map(|i| (a[i] as i32 - b[i] as i32).abs()).sum::<i32>() > 40
}

/// Next works with sharing off, and nothing is written as ON.
#[test]
fn bl4320_next_works_with_sharing_off() {
    let mut s = privacy_step();
    assert!(!s.telemetry_on(), "sharing defaults to OFF");
    assert_eq!(s.try_advance(), interact::Outcome::Moved);
    assert_eq!(s.step, Step::KeyboardLayout);
    assert!(!s.telemetry_on());
}

/// The description is in NORMAL case (the overline role draws capitals) and every pixel of ink is inside the card with at least 16 px to its right edge; the switch's right edge is at
/// least 8 px from the label's first ink.
#[test]
fn bl4320_the_description_is_normal_case_inside_the_card_and_the_toggle_does_not_touch_the_label() {
    let s = privacy_step();
    let (buf, theme) = frame(&s);
    let card = rect_of(&Hit::Telemetry);
    let (cx, cy, cw, ch) = card;
    let fill = px(&buf, cx + cw / 2, cy + ch - 4); // the card's own fill, in a part with no text
    // ink rows of the card's text area, columns from just inside the left border to just past the right border
    let page = px(&buf, cx + cw + 12, cy + ch / 2); // the page beside the card
    let inside = |x: i32| x > cx + 1 && x < cx + cw - 2;
    // ink = a pixel that differs from what is there: the card's fill inside the card, the page outside it (the card's own 1 px border is skipped)
    let ink_cols = |y0: i32, y1: i32| -> Vec<i32> { (cx + 2..cx + cw + 30).filter(|&x| !(x >= cx + cw - 2 && x <= cx + cw + 1) && (y0..y1).any(|y| apart(px(&buf, x, y), if inside(x) { fill } else { page }))).collect() };
    let _ = theme;
    // label row (the label is the first 20 px of the text area, the switch in the same rows)
    let label_rows = ink_cols(cy + 18, cy + 40);
    // the switch: the first run of ink; the label: the ink after the 12 px gap
    let mut runs: Vec<(i32, i32)> = Vec::new();
    for &x in &label_rows {
        match runs.last_mut() {
            Some(r) if x <= r.1 + 4 => r.1 = x,
            _ => runs.push((x, x)),
        }
    }
    assert!(runs.len() >= 2, "the switch and the label are two separate inks: {runs:?}");
    let (switch, label) = (runs[0], runs[1]);
    assert!(label.0 - switch.1 >= 8, "the label starts {} px after the switch's right edge (needs 8): switch {switch:?} label {label:?}", label.0 - switch.1);
    // the description's lines: normal case: the first line's ink is as wide as the lowercase text measures, not as the capitals
    let (desc_lines, first) = crate::look::with_fonts(|f| {
        let w = (cw - 2 * 20 - sankasi_toolkit::controls::SWITCH_W - 12) as f32;
        let l = crate::look::wrap_text(&mut f.small, "Share anonymous usage statistics to improve Sankasi OS. No personal data is collected. You can change this anytime in Settings.", w);
        let m = f.small.measure(&l[0]);
        (l.len(), m)
    });
    let line_top = cy + 20 + 20 + 4;
    let cols = ink_cols(line_top, line_top + 16);
    assert!(!cols.is_empty(), "the description is painted");
    let ink_w = (cols[cols.len() - 1] - cols[0] + 1) as f32;
    assert!((ink_w - first).abs() <= 3.0, "the first line's ink is {ink_w} px wide, the lowercase line measures {first}: capitals would be wider");
    // inside the card, with room on the right
    for row in 0..desc_lines as i32 {
        let t = cy + 20 + 20 + 4 + row * 16;
        let c = ink_cols(t, t + 16);
        assert!(*c.last().unwrap() <= cx + cw - 16, "line {row} ends at x {} but the card's padded right edge is {}", c.last().unwrap(), cx + cw - 16);
    }
}
