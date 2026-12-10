//! BL2571: the failed-update item of the notification centre, to docs/design/system-errors.md section 3. One persistent card pinned above the
//! notification list: a 4 px `danger` stripe on its left edge, "Update Failed", the version and the specific error, the attempt count from
//! the second failure on, and the "Retry Update" button in its idle, in-progress and disabled states. It has no close button and no swipe: it
//! clears only when an update installs or Settings > Updates resets it. The record is `sankasi-system-errors`'s; this file draws it and finds
//! what a press is on.

use crate::draw::{draw_spinner, fill_rounded_rect, ring_rounded_rect};
use crate::text::TextRenderer;
use crate::today_draw::{put, width};
use cosmic_text::Weight;
use sankasi_system_errors::failed_update::{ButtonState, Failure, TITLE};
use sankasi_ui::theme::Rgb;
use tiny_skia::Pixmap;

pub const STRIPE_W: f32 = 4.0;
pub const RADIUS: f32 = 14.0;
pub const PAD_V: f32 = 12.0;
pub const CONTENT_GAP: f32 = 12.0;
pub const TITLE_H: f32 = 20.0;
pub const BODY_LINE_H: f32 = 18.0;
pub const TITLE_BODY_GAP: f32 = 4.0;
pub const BODY_BUTTON_GAP: f32 = 12.0;
pub const BUTTON_H: f32 = 28.0;
pub const BUTTON_PAD_X: f32 = 12.0;
pub const MIN_H: f32 = 72.0;
/// The space between the pinned card and the list under it.
pub const LIST_GAP: f32 = 8.0;

/// The colours the card is drawn from.
#[derive(Clone, Copy, Debug)]
pub struct Colours {
    pub fg: Rgb,
    pub secondary: Rgb,
    pub muted: Rgb,
    pub danger: Rgb,
    pub accent: Rgb,
    pub accent_fg: Rgb,
    pub accent_hover: Rgb,
    pub accent_press: Rgb,
    pub card: Rgb,
    pub border: Rgb,
}

/// Where everything of the card is, popup-local logical px.
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub x: f32,
    pub top: f32,
    pub w: f32,
    pub h: f32,
    pub body: Vec<String>,
    /// BL2600: per body line, the byte ranges drawn in the `mono` role (the errno name), the rest is `body`.
    pub body_mono: Vec<Vec<(usize, usize)>>,
    pub content_x: f32,
    pub title_y: f32,
    pub body_y: f32,
    /// The attempt count is drawn after the last body line (or on a line of its own when it does not fit).
    pub attempts: Option<(String, bool)>,
    pub button: (f32, f32, f32, f32),
}

/// The errno name in the body ("ENOSPC", or "errno 99" for a number with no name): the part of "Error: ..." set in the `mono` role.
pub fn code_text(f: &Failure) -> String {
    let t = sankasi_system_errors::failed_update::errno_text(f.errno);
    t.split(" (").next().unwrap_or(&t).to_string()
}

/// Where the errno name is in `body` (byte range), after "Error: ".
fn code_span(body: &str, code: &str) -> Option<(usize, usize)> {
    let at = body.find(&format!("Error: {code}"))? + "Error: ".len();
    Some((at, at + code.len()))
}

/// The ranges of `text` (byte offsets from `base`) that fall in `span`, clipped to `lo..hi`.
fn mono_in(span: Option<(usize, usize)>, lo: usize, hi: usize) -> Option<(usize, usize)> {
    let (a, b) = span?;
    let (a, b) = (a.max(lo), b.min(hi));
    (a < b).then_some((a, b))
}

/// The advance of `line` with `mono` ranges in the mono role and the rest in the body role (13 px Regular).
pub fn line_width(t: &mut TextRenderer, line: &str, mono: &[(usize, usize)]) -> f32 {
    let mut x = 0.0;
    let mut at = 0;
    for &(a, b) in mono {
        x += width(t, &line[at..a], 13.0, Weight::NORMAL) + t.measure_mono(&line[a..b]);
        at = b;
    }
    x + width(t, &line[at..], 13.0, Weight::NORMAL)
}

/// Word wrap of `text` to `max` px with the span in the mono role: the lines and, per line, its mono ranges (byte offsets in the line).
fn wrap_mixed(t: &mut TextRenderer, text: &str, span: Option<(usize, usize)>, max: f32) -> (Vec<String>, Vec<Vec<(usize, usize)>>) {
    let mut lines: Vec<String> = Vec::new();
    let mut ranges: Vec<Vec<(usize, usize)>> = Vec::new();
    let (mut cur, mut cur_start) = (String::new(), 0usize);
    let mut pos = 0usize;
    #[allow(unused_mut)] // BL4845 warnings sweep
    let mut flush = |cur: &mut String, start: usize, lines: &mut Vec<String>, ranges: &mut Vec<Vec<(usize, usize)>>| {
        let hi = start + cur.len();
        ranges.push(mono_in(span, start, hi).map(|(a, b)| vec![(a - start, b - start)]).unwrap_or_default());
        lines.push(std::mem::take(cur));
    };
    for word in text.split(' ').filter(|w| !w.is_empty()) {
        let off = text[pos..].find(word).map_or(pos, |i| pos + i);
        pos = off + word.len();
        let cand_start = if cur.is_empty() { off } else { cur_start };
        let cand = if cur.is_empty() { word.to_string() } else { format!("{cur} {word}") };
        let mono = mono_in(span, cand_start, cand_start + cand.len()).map(|(a, b)| vec![(a - cand_start, b - cand_start)]).unwrap_or_default();
        if cur.is_empty() || line_width(t, &cand, &mono) <= max {
            cur = cand;
            cur_start = cand_start;
        } else {
            flush(&mut cur, cur_start, &mut lines, &mut ranges);
            cur = word.to_string();
            cur_start = off;
        }
    }
    if !cur.is_empty() {
        flush(&mut cur, cur_start, &mut lines, &mut ranges);
    }
    (lines, ranges)
}

/// The card for `f` at popup-local `top` in a popover `pw` wide. Its height fits its content, at least 72 px.
pub fn layout(t: &mut TextRenderer, f: &Failure, pw: f32, top: f32) -> Layout {
    let pad = crate::status_menu::PAD;
    let (x, w) = (pad, pw - pad * 2.0);
    let content_x = x + STRIPE_W + CONTENT_GAP;
    let max = x + w - CONTENT_GAP - content_x;
    let full = f.body();
    let (body, body_mono) = wrap_mixed(t, &full, code_span(&full, &code_text(f)), max);
    let attempts = (f.attempts > 1).then(|| {
        let s = format!("(attempt {})", f.attempts);
        let last = body.last().map_or(0.0, |l| line_width(t, l, body_mono.last().map_or(&[], |m| m.as_slice())));
        let fits = last + 4.0 + width(t, &s, 12.0, Weight::NORMAL) <= max;
        (s, fits)
    });
    let lines = body.len() + attempts.as_ref().is_some_and(|(_, fits)| !fits) as usize;
    let title_y = top + PAD_V;
    let body_y = title_y + TITLE_H + TITLE_BODY_GAP;
    let button_y = body_y + lines as f32 * BODY_LINE_H + BODY_BUTTON_GAP;
    let label = f.button_label();
    let lw = width(t, label, 13.0, Weight::SEMIBOLD);
    let spin = if f.button_state() == ButtonState::InProgress { 12.0 + 6.0 } else { 0.0 };
    let bw = lw + spin + 2.0 * BUTTON_PAD_X;
    let h = (button_y + BUTTON_H + PAD_V - top).max(MIN_H);
    Layout { x, top, w, h, body, body_mono, content_x, title_y, body_y, attempts, button: (content_x, button_y, bw, BUTTON_H) }
}

/// Whether popup-local (x, y) is on the button (a press there retries when the button is idle).
pub fn button_hit(l: &Layout, x: f32, y: f32) -> bool {
    let (bx, by, bw, bh) = l.button;
    x >= bx && x < bx + bw && y >= by && y < by + bh
}

/// Whether (x, y) is anywhere on the card (it takes the press: nothing under it is dismissed).
pub fn contains(l: &Layout, x: f32, y: f32) -> bool {
    x >= l.x && x < l.x + l.w && y >= l.top && y < l.top + l.h
}

/// Draw the card. `hover` and `pressed` are for the button; `spin` is the spinner's angle in degrees (1 turn per second).
#[allow(clippy::too_many_arguments)]
pub fn draw(pm: &mut Pixmap, t: &mut TextRenderer, c: &Colours, f: &Failure, l: &Layout, hover: bool, pressed: bool, spin: f32, scale: f32) {
    // the card: the danger stripe takes the left 4 px with the card's own rounded corners; the body is square against it
    fill_rounded_rect(pm, l.x, l.top, l.w, l.h, RADIUS, c.danger, 1.0, scale);
    fill_rounded_rect(pm, l.x + STRIPE_W, l.top, l.w - STRIPE_W, l.h, RADIUS, c.card, 1.0, scale);
    fill_rounded_rect(pm, l.x + STRIPE_W, l.top, RADIUS, l.h, 0.0, c.card, 1.0, scale);
    put(t, pm, l.content_x, l.title_y, TITLE_H, TITLE, c.fg, 13.0, Weight::SEMIBOLD, scale);
    for (i, line) in l.body.iter().enumerate() {
        let y = l.body_y + i as f32 * BODY_LINE_H;
        // the errno name is set in the mono role, the rest of the line in body
        let (mut x, mut at) = (l.content_x, 0);
        for &(a, b) in &l.body_mono[i] {
            put(t, pm, x, y, BODY_LINE_H, &line[at..a], c.secondary, 13.0, Weight::NORMAL, scale);
            x += width(t, &line[at..a], 13.0, Weight::NORMAL);
            t.draw_mono(pm, x, y, BODY_LINE_H, &line[a..b], c.secondary, scale);
            x += t.measure_mono(&line[a..b]);
            at = b;
        }
        put(t, pm, x, y, BODY_LINE_H, &line[at..], c.secondary, 13.0, Weight::NORMAL, scale);
    }
    if let Some((s, fits)) = &l.attempts {
        let (x, line) = if *fits {
            let last = l.body.last().map_or(0.0, |b| line_width(t, b, l.body_mono.last().map_or(&[], |m| m.as_slice())));
            (l.content_x + last + 4.0, l.body.len() - 1)
        } else {
            (l.content_x, l.body.len())
        };
        put(t, pm, x, l.body_y + line as f32 * BODY_LINE_H, 16.0, s, c.muted, 12.0, Weight::NORMAL, scale);
    }
    let (bx, by, bw, bh) = l.button;
    let label = f.button_label();
    let lw = width(t, label, 13.0, Weight::SEMIBOLD);
    match f.button_state() {
        ButtonState::Idle => {
            let fill = if pressed { c.accent_press } else if hover { c.accent_hover } else { c.accent };
            fill_rounded_rect(pm, bx, by, bw, bh, 6.0, fill, 1.0, scale);
            put(t, pm, bx + (bw - lw) / 2.0, by + (bh - 18.0) / 2.0, 18.0, label, c.accent_fg, 13.0, Weight::SEMIBOLD, scale);
        }
        ButtonState::InProgress => {
            fill_rounded_rect(pm, bx, by, bw, bh, 6.0, c.border, 1.0, scale);
            draw_spinner(pm, bx + BUTTON_PAD_X + 6.0, by + bh / 2.0, 5.0, c.muted, spin, scale);
            put(t, pm, bx + BUTTON_PAD_X + 18.0, by + (bh - 18.0) / 2.0, 18.0, label, c.muted, 13.0, Weight::SEMIBOLD, scale);
        }
        ButtonState::Disabled => {
            ring_rounded_rect(pm, bx, by, bw, bh, 6.0, 1.0, c.border, 1.0, scale);
            put(t, pm, bx + (bw - lw) / 2.0, by + (bh - 18.0) / 2.0, 18.0, label, c.muted, 13.0, Weight::SEMIBOLD, scale);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sankasi_system_errors::failed_update::State;

    const C: Colours = Colours {
        fg: [241, 243, 244],
        secondary: [168, 173, 181],
        muted: [139, 145, 155],
        danger: [217, 79, 79],
        accent: [53, 105, 189],
        accent_fg: [255, 255, 255],
        accent_hover: [70, 122, 206],
        accent_press: [40, 90, 170],
        card: [37, 42, 50],
        border: [41, 46, 54],
    };

    fn failure(attempts: u32, retrying: bool) -> Failure {
        let mut s = State::new();
        for i in 0..attempts {
            s.record_failure("24.12.1", 28, i as u64);
        }
        if retrying {
            s.begin_retry();
        }
        s.item().unwrap().clone()
    }

    fn render(f: &Failure, hover: bool, pressed: bool) -> (Pixmap, Layout) {
        let mut t = TextRenderer::new(13.0);
        let l = layout(&mut t, f, 360.0, 20.0);
        let mut pm = Pixmap::new(360 * 2, 260 * 2).unwrap();
        pm.fill(tiny_skia::Color::from_rgba8(24, 26, 32, 255));
        draw(&mut pm, &mut t, &C, f, &l, hover, pressed, 0.0, 2.0);
        (pm, l)
    }

    fn px(pm: &Pixmap, x: f32, y: f32) -> [u8; 3] {
        let p = pm.pixel((x * 2.0) as u32, (y * 2.0) as u32).unwrap();
        [p.red(), p.green(), p.blue()]
    }

    fn near(a: [u8; 3], b: [u8; 3], tol: i32) -> bool {
        (0..3).all(|i| (a[i] as i32 - b[i] as i32).abs() <= tol)
    }

    fn count(pm: &Pixmap, r: (f32, f32, f32, f32), c: [u8; 3], tol: i32) -> usize {
        let mut n = 0;
        for y in (r.1 * 2.0) as u32..((r.1 + r.3) * 2.0) as u32 {
            for x in (r.0 * 2.0) as u32..((r.0 + r.2) * 2.0) as u32 {
                let p = pm.pixel(x, y).unwrap();
                if near([p.red(), p.green(), p.blue()], c, tol) {
                    n += 1;
                }
            }
        }
        n
    }

    #[test]
    fn bl2571_the_card_has_a_4_px_danger_stripe_at_least_72_px_and_the_spec_spacing() {
        let (pm, l) = render(&failure(1, false), false, false);
        assert!(l.h >= 72.0);
        assert_eq!((l.content_x - l.x - STRIPE_W, l.title_y - l.top), (12.0, 12.0), "content 12 px right of the stripe, 12 px down");
        assert_eq!(l.body_y - (l.title_y + 20.0), 4.0, "4 px between the title and the body");
        let (_, by, _, bh) = l.button;
        assert_eq!(by - (l.body_y + l.body.len() as f32 * 18.0), 12.0, "12 px between the body and the button");
        assert_eq!(bh, 28.0);
        // the stripe: danger across its 4 px at mid height, the card colour right of it
        for dx in [0.5, 1.5, 2.5, 3.5] {
            assert!(near(px(&pm, l.x + dx, l.top + l.h / 2.0), C.danger, 6), "stripe at +{dx}: {:?}", px(&pm, l.x + dx, l.top + l.h / 2.0));
        }
        assert!(near(px(&pm, l.x + 6.0, l.top + l.h / 2.0), C.card, 6), "the card starts after the stripe");
        // the stripe follows the card's rounded left corners
        assert!(near(px(&pm, l.x + 0.5, l.top + 0.5), [24, 26, 32], 6), "the top-left corner is rounded away");
        // the words: the title and the body are drawn
        assert!(count(&pm, (l.content_x, l.title_y, 200.0, 20.0), C.fg, 40) >= 60, "the title");
        assert_eq!(l.body.concat().replace(' ', ""), "Version24.12.1couldnotbeinstalled.Error:ENOSPC(nospaceleftondevice).Tryagainorcheckstorage.");
        assert!(count(&pm, (l.content_x, l.body_y, 300.0, 18.0 * l.body.len() as f32), C.secondary, 40) >= 100, "the body");
        assert!(l.attempts.is_none(), "no attempt count on the first failure");
    }

    #[test]
    fn bl2571_the_attempt_count_appears_from_the_second_failure_in_the_caption_style() {
        let (pm, l) = render(&failure(3, false), false, false);
        let (s, _) = l.attempts.clone().unwrap();
        assert_eq!(s, "(attempt 3)");
        assert!(count(&pm, (l.content_x, l.body_y, 300.0, 18.0 * (l.body.len() + 1) as f32), C.muted, 30) >= 20, "the count is drawn in text_muted");
    }

    #[test]
    fn bl2571_the_button_states_render_distinctly() {
        let sample = |pm: &Pixmap, l: &Layout| px(pm, l.button.0 + 3.0, l.button.1 + 3.0);
        let (idle, li) = render(&failure(1, false), false, false);
        let (hover, _) = render(&failure(1, false), true, false);
        let (press, _) = render(&failure(1, false), false, true);
        let (busy, lb) = render(&failure(2, true), false, false);
        let (off, lo) = render(&failure(5, false), false, false);
        assert!(near(sample(&idle, &li), C.accent, 4), "idle is the accent");
        assert!(near(sample(&hover, &li), C.accent_hover, 4) && near(sample(&press, &li), C.accent_press, 4));
        assert!(near(sample(&busy, &lb), C.border, 4), "in progress is the muted track");
        assert!(near(sample(&off, &lo), C.card, 6), "disabled has no fill");
        assert!(count(&off, (lo.button.0, lo.button.1, lo.button.2, 1.5), C.border, 6) > 20, "but its 1 px border");
        assert!(count(&idle, li.button, [255, 255, 255], 30) >= 40, "the idle label is accent_fg");
        assert!(count(&busy, (lb.button.0, lb.button.1, 20.0, lb.button.3), C.muted, 30) >= 8, "the spinner is drawn at the left of the label");
        assert_eq!(failure(2, true).button_label(), "Retrying\u{2026}");
        assert!(lb.button.2 > li.button.2 - 20.0);
    }

    #[test]
    fn bl2571_a_press_on_the_button_is_found_and_the_card_takes_every_press() {
        let (_, l) = render(&failure(1, false), false, false);
        let (bx, by, bw, bh) = l.button;
        assert!(button_hit(&l, bx + bw / 2.0, by + bh / 2.0));
        assert!(!button_hit(&l, bx - 1.0, by + 1.0));
        assert!(contains(&l, l.x + 5.0, l.top + 5.0) && !contains(&l, l.x - 1.0, l.top + 5.0));
    }

    #[test]
    fn bl2571_the_pinned_card_moves_the_list_down_and_nothing_else_does() {
        let base = crate::popover_data::notif_pinned_top();
        crate::popover_data::set_pinned_h(0.0);
        assert_eq!(crate::popover_data::notif_list_top(), base, "no card: the list starts where it always did");
        let (_, l) = render(&failure(1, false), false, false);
        crate::popover_data::set_pinned_h(l.h);
        assert_eq!(crate::popover_data::notif_list_top(), base + l.h + LIST_GAP);
        let lay = crate::popover_data::notif_layout(&["Mail".to_string()]);
        assert_eq!(lay.list_top, base + l.h + LIST_GAP, "the notification layout starts under the card");
        crate::popover_data::set_pinned_h(0.0);
    }

    #[test]
    fn bl2571_the_card_is_not_in_the_notification_rows_so_clear_all_and_dismiss_cannot_reach_it() {
        let lay = crate::popover_data::notif_layout(&["Mail".to_string()]);
        assert!(lay.rows.iter().all(|r| !matches!(r, crate::popover_data::NotifRow::Item { index, .. } if *index > 0)));
        let (_, l) = render(&failure(1, false), false, false);
        assert!(!crate::popover_data::notif_dismiss_hit(360.0, 330.0, l.top + 10.0, 400.0), "no dismiss button on the card");
    }

    /// BL2600: the errno name is set in the `mono` role (12/18, the theme's mono face), on the rendered card: the pixels of "ENOSPC" are the
    /// mono face's, not Inter's, the rest of the body is still body, and the face is the one the theme names.
    #[test]
    fn bl2600_the_errno_is_drawn_in_the_mono_role() {
        let f = failure(1, false);
        assert_eq!(code_text(&f), "ENOSPC");
        let (pm, l) = render(&f, false, false);
        let (line, span) = l.body.iter().enumerate().find_map(|(i, s)| l.body_mono[i].first().map(|r| (i, *r)).filter(|_| s.contains("ENOSPC"))).expect("the code is on a line");
        assert_eq!(&l.body[line][span.0..span.1], "ENOSPC", "the mono range is exactly the errno name");
        let mut t = TextRenderer::new(13.0);
        // the face: the theme's mono family, resolved from the bundled DejaVu Sans Mono, not a fallback
        let buf = t.shape_mono("ENOSPC");
        let fam: Vec<Vec<String>> = buf.layout_runs().flat_map(|r| r.glyphs.iter().map(|g| t.glyph_family(g.font_id)).collect::<Vec<_>>()).collect();
        assert_eq!(fam.len(), 6);
        assert!(fam.iter().all(|f| f.iter().any(|n| n == "DejaVu Sans Mono")), "{fam:?}");
        // the role: 12 px / 18 px, every glyph the same advance (a monospaced face), 6 x 7.22 px
        let adv: Vec<f32> = buf.layout_runs().flat_map(|r| r.glyphs.iter().map(|g| g.w).collect::<Vec<_>>()).collect();
        assert!(adv.iter().all(|a| (a - adv[0]).abs() < 0.01) && (adv[0] - 12.0 * 0.602).abs() < 0.2, "advance {adv:?}");
        assert_eq!(t.measure_mono("ENOSPC"), adv.iter().sum::<f32>());
        // the rendered card: the code's rectangle is the mono render, pixel for pixel, and it is not what Inter would draw there
        let before = width(&mut t, &l.body[line][..span.0], 13.0, Weight::NORMAL);
        let x = l.content_x + before;
        let y = l.body_y + line as f32 * BODY_LINE_H;
        let region = |pm: &Pixmap| -> Vec<u8> {
            let (x0, y0) = ((x * 2.0) as u32, (y * 2.0) as u32);
            let mut v = Vec::new();
            for yy in y0..y0 + 36 {
                for xx in x0..x0 + (t_w(&mut TextRenderer::new(13.0)) * 2.0) as u32 {
                    let p = pm.pixel(xx, yy).unwrap();
                    v.extend([p.red(), p.green(), p.blue()]);
                }
            }
            v
        };
        fn t_w(t: &mut TextRenderer) -> f32 { t.measure_mono("ENOSPC") }
        let mut reference = Pixmap::new(360 * 2, 260 * 2).unwrap();
        reference.fill(tiny_skia::Color::from_rgba8(37, 42, 50, 255));
        t.draw_mono(&mut reference, x, y, BODY_LINE_H, "ENOSPC", C.secondary, 2.0);
        let (mut mine, mut inter) = (0usize, 0usize);
        let drawn = region(&pm);
        let want = region(&reference);
        for (a, b) in drawn.iter().zip(&want) {
            if (*a as i32 - *b as i32).abs() <= 24 { mine += 1 }
        }
        let mut inter_pm = Pixmap::new(360 * 2, 260 * 2).unwrap();
        inter_pm.fill(tiny_skia::Color::from_rgba8(37, 42, 50, 255));
        put(&mut t, &mut inter_pm, x, y, BODY_LINE_H, "ENOSPC", C.secondary, 13.0, Weight::NORMAL, 2.0);
        let inter_region = region(&inter_pm);
        for (a, b) in drawn.iter().zip(&inter_region) {
            if (*a as i32 - *b as i32).abs() <= 24 { inter += 1 }
        }
        assert!(mine > inter + 200, "the drawn code matches the mono render ({mine}) far better than an Inter one ({inter})");
        assert!(mine * 100 >= drawn.len() * 97, "the code's rectangle is the mono render: {mine} of {}", drawn.len());
        // the sentence around it is still body: it wraps inside the card whatever the width of the mono word
        assert!(l.body.iter().all(|s| !s.is_empty()) && l.body.concat().contains("ENOSPC (no space left on device)"));
    }
}
