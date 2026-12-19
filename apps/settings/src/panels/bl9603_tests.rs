//! BL9603 (astra57/appearance-divider-insets, P2): the separators of the Appearance pane's Fonts group and the
//! Accessibility pane's Slow keys / Bounce keys cards are one quiet rule - drawn once, one LOGICAL pixel tall, in
//! the divider token at 0.12 alpha over the card's own fill, inset 12 px from both card sides so it never joins
//! the card's perimeter, and never under a card's final row. The capture (23-settings-appearance.png) showed dark
//! rules that dominated the card: those were the raw `border` token at full strength.
//!
//! Every check reads the pixels of the pane the shipped `SettingsState::draw_active_panel` paints, in Light and
//! Dark and at 1x and 2x.

use super::*;
use crate::state::SettingsState;

/// The pane's content geometry: the frame draws a pane at x = 272 with this width (the numbers the shipped frame
/// and `pane_clicks::redraw` use).
const PANE_X: i32 = 272;
const PANE_W: u32 = 976;

/// Draw the pane `label` through the shipped pane path at `scale`, and return the buffer.
fn draw_pane(label: &str, theme: &Theme, scale: u32) -> Renderer {
    let _ = std::fs::remove_file(crate::accessibility::AccessibilityState::default_config_path());
    TEXT_LOG.with(|l| l.borrow_mut().clear());
    hits::clear();
    LINE_LOG.with(|l| l.borrow_mut().clear());
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new_scaled(1280, 2600, scale);
    buf.clear(theme.bg);
    let mut state = SettingsState::new();
    let i = crate::state::PANELS.iter().position(|p| p.label() == label).unwrap_or_else(|| panic!("no pane {label}"));
    state.set_active_panel(i);
    state.draw_active_panel(&mut buf, &theme, &mut font, PANE_X, 16, PANE_W);
    buf
}

/// The pixel at logical (x, y), and the physical row `r` at logical column `x`.
fn pixel(buf: &Renderer, x: i32, y: i32) -> [u8; 3] {
    let (bw, _) = buf.size_px();
    let i = (buf.px(y) as usize) * bw as usize + buf.px(x) as usize;
    sankasi_toolkit::render::u32_to_rgb(buf.pixels()[i])
}

fn row_pixel(buf: &Renderer, row: i32, x: i32) -> [u8; 3] {
    let (bw, _) = buf.size_px();
    sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(row as usize) * bw as usize + buf.px(x) as usize])
}

/// The greatest per-channel difference between two colours.
fn spread(a: [u8; 3], b: [u8; 3]) -> i32 {
    (0..3).map(|c| (a[c] as i32 - b[c] as i32).abs()).max().unwrap_or(0)
}

/// The physical rows one logical row covers at the buffer's scale.
fn rows_of(buf: &Renderer, y: i32) -> std::ops::Range<i32> {
    buf.px(y)..buf.px(y + 1)
}

/// One separator's checks against the pixels it painted: the divider token at SEPARATOR_ALPHA over the card's fill,
/// one logical pixel tall, inset CARD_PAD from both card sides.
fn check_separator(buf: &Renderer, theme: &Theme, line: &(i32, i32, u32), scale: u32, where_: &str) {
    let (sx, sy, sw) = *line;
    let ink = separator_ink(theme);
    let inset = sankasi_toolkit::spacing::CARD_PAD;
    // the inset: the rule starts CARD_PAD in from the card's left edge and stops CARD_PAD short of its right
    assert_eq!(sx, PANE_X + inset as i32, "{where_}: the rule starts {} px from the card's side, want {inset}", sx - PANE_X);
    assert_eq!(sx + sw as i32, PANE_X + PANE_W as i32 - inset as i32,
        "{where_}: the rule ends {} px short of the card's other side, want {inset}", PANE_X + PANE_W as i32 - (sx + sw as i32));
    // the fill the rule was composited over: the card's own pixels just above the rule, clear of the row's text
    let mid = sx + sw as i32 / 2;
    let fill = pixel(buf, mid, sy - 2);
    let want = sankasi_toolkit::anim::mix(fill, ink, SEPARATOR_ALPHA);
    // every physical row of the one logical row carries the rule, and the rows around it are the card's fill
    let band = rows_of(buf, sy);
    assert!(!band.is_empty(), "{where_}: the rule has no physical row at scale {scale}");
    for r in band.clone() {
        let got = row_pixel(buf, r, mid);
        assert!(spread(got, want) <= 2,
            "{where_} at scale {scale}: the rule is {got:?}, want the divider token {ink:?} at {} over the fill {fill:?} = {want:?}", SEPARATOR_ALPHA);
    }
    let above = band.start - 1;
    let below = band.end;
    let (pw, ph) = buf.size_px();
    if above >= 0 {
        let got = row_pixel(buf, above, mid);
        assert!(spread(got, fill) <= 2, "{where_} at scale {scale}: the row above the rule is already the rule - the rule is taller than one logical pixel");
    }
    if below < ph as i32 {
        let got = row_pixel(buf, below, mid);
        assert!(spread(got, fill) <= 2, "{where_} at scale {scale}: the rule runs past one logical pixel");
    }
    // the rule stays subordinate to the card: an absolute bound, not the constant it was drawn with - a rule that
    // moves the card's fill by more than 8 levels still reads as a rule drawn over the text
    let reach = spread(fill, want);
    assert!(reach >= 1, "{where_}: the rule {want:?} is indistinguishable from the fill {fill:?}");
    assert!(reach <= 8, "{where_} at scale {scale}: the rule moves the card's fill by {reach} levels, want at most 8 (subordinate to the text on it)");
    // and quieter than the raw border token it replaced
    let border = theme.token("border").unwrap_or(theme.line);
    assert!(spread(fill, border) > spread(fill, want),
        "{where_}: the rule {want:?} is not quieter than the border token {border:?} against the fill {fill:?}");
}

/// The Appearance pane's Fonts group: two rows, one rule between them and none under the group's last row.
#[test]
fn bl9603_the_fonts_group_draws_one_quiet_separator() {
    for (name, theme) in [("dark", Theme::dark()), ("light", Theme::light())] {
        for scale in [1u32, 2u32] {
            let buf = draw_pane("Appearance", &theme, scale);
            let lines = LINE_LOG.with(|l| l.borrow().clone());
            assert!(!lines.is_empty(), "{name} x{scale}: the Fonts group drew no separator");
            for line in &lines {
                check_separator(&buf, &theme, line, scale, "the Fonts separator");
            }
            // one rule for the group's two rows: exactly one, and never one under the group's last row
            assert_eq!(lines.len(), 1, "{name} x{scale}: the Fonts group drew {} separators, want 1: {lines:?}", lines.len());
            // the rule sits between the two rows
            let texts = drawn_texts();
            let ui = texts.iter().position(|t| t == "UI font").unwrap_or_else(|| panic!("UI font: {texts:?}"));
            let mono = texts.iter().position(|t| t == "Monospace font").unwrap_or_else(|| panic!("Monospace font: {texts:?}"));
            assert!(ui < mono, "the two font rows are in order");
        }
    }
}

/// The Accessibility pane: the rules of the Slow keys and Bounce keys cards are the one separator too.
#[test]
fn bl9603_the_accessibility_rules_are_the_one_separator() {
    for (name, theme) in [("dark", Theme::dark()), ("light", Theme::light())] {
        for scale in [1u32, 2u32] {
            let buf = draw_pane("Accessibility", &theme, scale);
            let lines = LINE_LOG.with(|l| l.borrow().clone());
            assert_eq!(lines.len(), 2, "{name} x{scale}: the Accessibility pane drew {} rules, want the Slow keys and Bounce keys ones: {lines:?}", lines.len());
            for line in &lines {
                check_separator(&buf, &theme, line, scale, "an Accessibility rule");
            }
            // each rule has its card's detail row below it, so no rule is the card's final row
            let texts = drawn_texts();
            assert!(texts.iter().any(|t| t.starts_with("Acceptance delay")), "the Slow keys card's delay row: {texts:?}");
            assert!(texts.iter().any(|t| t.starts_with("Minimum interval")), "the Bounce keys card's interval row: {texts:?}");
        }
    }
}

/// The separator's own constants: the divider token, the 0.12 alpha and the 12 px inset the shipped helper uses.
#[test]
fn bl9603_the_separator_constants_are_the_rows() {
    assert_eq!(SEPARATOR_ALPHA, 0.12);
    assert_eq!(sankasi_toolkit::spacing::CARD_PAD, 12);
    for theme in [Theme::dark(), Theme::light()] {
        assert_eq!(separator_ink(&theme), theme.token("divider").unwrap_or(theme.line), "the separator carries the divider token");
    }
}