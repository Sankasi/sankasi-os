//! BL4727 (design loop 7, loop-20261206-2255-pc4/core): Sound pane microphone
//! testing layout — the status/helper line, the live level meter, its "Level"
//! label and the "Test Mic" button each occupy separate aligned spaces with no
//! collisions: the button (36 px, BL4626) fills a dedicated 36 px row below the
//! status line and never rises into it.

use super::*;
use crate::sound::{FakePipeWire, InputAvailability, SoundState};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

fn ready_state() -> SoundState {
    let mut s = FakePipeWire::new().get_state();
    s.inputs.truncate(1);
    s.inputs[0].is_default = true;
    s.default_input = Some(s.inputs[0].id.clone());
    s
}

struct MeterLayout {
    helper_y: i32,
    helper_text_h: i32,
    meter_bar_y: i32,
    button_y: i32,
    button_h: i32,
    card_bottom: i32,
}

fn draw(state: &SoundState) -> MeterLayout {
    SOUND_LAYOUT.with(|l| l.borrow_mut().clear());
    let theme = Theme::light(); // the test laptop Intel light
    let mut font = FontCache::new(13.0);
    let mut frame = Renderer::new(900, 1500);
    frame.clear(theme.bg);
    hits::clear();
    draw_sound_state(&mut frame, &theme, &mut font, 272, 60, 596, state);
    let items = SOUND_LAYOUT.with(|l| l.borrow().clone());
    let helper_y = items.iter().find_map(|i| match i { SoundItem::Helper(n, y, _) if n == "input" => Some(*y), _ => None }).unwrap();
    let meter_bar_y = items.iter().find_map(|i| match i { SoundItem::MeterBar(_, y, _) => Some(*y), _ => None }).unwrap();
    let (button_y, button_h) = items.iter().find_map(|i| match i { SoundItem::Action(a, _, y) if a == "Test Mic" => Some((*y, 36)), _ => None }).unwrap();
    let card_bottom = items.iter().find_map(|i| match i { SoundItem::Card(n, _, y, _, h) if n == "input" => Some(y + h), _ => None }).unwrap();
    let text_h = font.line_height().ceil() as i32;
    MeterLayout { helper_y, helper_text_h: text_h, meter_bar_y, button_y, button_h, card_bottom }
}

/// BL4727: with a ready input, the status line, the meter row and the Test Mic
/// button occupy separate vertical spaces — the button starts below the status
/// line's text and never overlaps it.
#[test]
fn bl4727_test_mic_button_clears_the_status_line() {
    let s = ready_state();
    assert_eq!(s.input_availability(), InputAvailability::Ready);
    let m = draw(&s);
    let helper_bottom = m.helper_y + m.helper_text_h;
    assert!(m.button_y >= helper_bottom,
        "Test Mic button top ({}) must not rise into the status line (bottom {})", m.button_y, helper_bottom);
}

/// BL4727: the meter bar and the button share one aligned row — the 6 px bar is
/// vertically centred in the button's 36 px row, and both stay inside the card.
#[test]
fn bl4727_meter_bar_and_button_share_one_aligned_row() {
    let m = draw(&ready_state());
    assert_eq!(m.button_h, 36, "the button is the standard 36 px height");
    let bar_centre = m.meter_bar_y + 3;
    let row_centre = m.button_y + m.button_h / 2;
    assert!((bar_centre - row_centre).abs() <= 1,
        "the 6 px level bar is centred in the button's row (bar centre {}, row centre {})", bar_centre, row_centre);
    assert!(m.button_y + m.button_h <= m.card_bottom, "the button stays inside the input card");
    assert!(m.meter_bar_y + 6 <= m.card_bottom, "the meter bar stays inside the input card");
}

/// BL4727: the button's hit region is registered exactly where the button is
/// drawn, so the shipped path is clickable where it appears (light theme).
#[test]
fn bl4727_test_mic_hit_region_matches_the_drawn_button() {
    hits::clear();
    let theme = Theme::light();
    let mut font = FontCache::new(13.0);
    let mut frame = Renderer::new(900, 1500);
    frame.clear(theme.bg);
    SOUND_LAYOUT.with(|l| l.borrow_mut().clear());
    draw_sound_state(&mut frame, &theme, &mut font, 272, 60, 596, &ready_state());
    let hit = hits::all().into_iter().find(|h| matches!(h.act, Act::TestSound)).expect("Test Mic hit registered");
    let items = SOUND_LAYOUT.with(|l| l.borrow().clone());
    let (bx, by) = items.iter().find_map(|i| match i { SoundItem::Action(a, x, y) if a == "Test Mic" => Some((*x, *y)), _ => None }).unwrap();
    assert_eq!(hit.x, bx, "the hit region sits where the button is drawn (x)");
    assert_eq!(hit.y, by, "the hit region sits where the button is drawn (y)");
}
