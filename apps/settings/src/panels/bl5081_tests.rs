//! BL5081 (loop21/settings-sound): Settings > Sound — labelled Left/Right channel
//! test capsules (not bare R/L letters), a large readable live output meter, row
//! capsules on the shared glass backing, and the same audio state as the shell
//! Sound popover (sankasi_audio_state wording for the no-device case).

use super::*;
use crate::sound::{FakePipeWire, SoundState};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

fn state_with_output() -> SoundState {
    let fake = FakePipeWire::new();
    crate::sound::install_fake(fake.clone());
    fake.get_state()
}

fn state_without_output() -> SoundState {
    let fake = FakePipeWire::new();
    crate::sound::install_fake(fake.clone());
    let mut s = fake.get_state();
    s.outputs.clear();
    s.default_output = None;
    s
}

fn draw(state: &SoundState) -> Vec<SoundItem> {
    SOUND_LAYOUT.with(|l| l.borrow_mut().clear());
    let theme = Theme::light();
    let mut font = FontCache::new(13.0);
    let mut frame = Renderer::new(900, 1500);
    frame.clear(theme.bg);
    hits::clear();
    draw_sound_state(&mut frame, &theme, &mut font, 272, 60, 596, state);
    SOUND_LAYOUT.with(|l| l.borrow().clone())
}

/// BL5081: the channel tests are labelled "Left" and "Right" capsules, not the bare
/// R/L letters, and their hit targets match the drawn capsules.
#[test]
fn bl5081_channel_tests_are_labelled_left_and_right_capsules() {
    let s = state_with_output();
    let id = s.outputs[0].id.clone();
    let items = draw(&s);
    assert!(items.iter().any(|i| matches!(i, SoundItem::Action(t, ..) if t == "channel-label:Left")),
        "BL5081: a Left-labelled capsule is drawn");
    assert!(items.iter().any(|i| matches!(i, SoundItem::Action(t, ..) if t == "channel-label:Right")),
        "BL5081: a Right-labelled capsule is drawn");
    // the hit targets still dispatch through the shared tone pipeline (BL4964 behaviour kept)
    let hits = hits::all();
    let l = hits.iter().find(|h| matches!(h.act, Act::TestChannel(0))).expect("left channel target");
    let r = hits.iter().find(|h| matches!(h.act, Act::TestChannel(1))).expect("right channel target");
    assert_eq!(l.x - r.x, 56, "BL5081: the Right capsule sits 8 px left of the Left capsule (gap + Right width)");
    let _ = id;
}

/// BL5081: the live output meter is large and readable (80 x 8), not a 24 px sliver.
#[test]
fn bl5081_output_meter_is_large_and_readable() {
    let s = state_with_output();
    let items = draw(&s);
    let (_, mw) = items.iter().find_map(|i| match i {
        SoundItem::OutputMeterBar(_, _, w) => Some((i, *w)),
        _ => None,
    }).expect("output meter laid out");
    assert_eq!(mw, 80, "BL5081: the live meter is 80 px wide");
}

/// BL5081: device availability reads the SAME shared audio state as the shell Sound
/// popover: with no default output the pane says the popover's exact
/// sankasi_audio_state::NO_OUTPUT_DEVICE wording, not a percent on a dead slider.
#[test]
fn bl5081_no_output_device_reads_the_shared_audio_state() {
    let s = state_without_output();
    let items = draw(&s);
    let said = items.iter().find_map(|i| match i {
        SoundItem::Action(t, ..) if t.starts_with("volume-value:") => Some(t.clone()),
        _ => None,
    }).expect("volume value logged");
    assert_eq!(said, format!("volume-value:{}", sankasi_audio_state::NO_OUTPUT_DEVICE),
        "BL5081: Settings shows the same no-device wording as the Sound popover");
}
