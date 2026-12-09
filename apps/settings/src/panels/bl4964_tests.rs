//! BL4964 (loop13/settings-sound): Settings > Sound device rows — the friendly
//! device name comes first and alone; the hardware details (raw description,
//! latency, sample rate) expand only behind the row's details chevron, and every
//! selectable output row offers a left/right channel test beside its Test button.

use super::*;
use crate::sound::{FakePipeWire, SoundState};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

fn state() -> SoundState {
    let fake = FakePipeWire::new();
    crate::sound::install_fake(fake.clone());
    fake.get_state()
}

fn draw(state: &SoundState) {
    SOUND_LAYOUT.with(|l| l.borrow_mut().clear());
    let theme = Theme::light();
    let mut font = FontCache::new(13.0);
    let mut frame = Renderer::new(900, 1500);
    frame.clear(theme.bg);
    hits::clear();
    draw_sound_state(&mut frame, &theme, &mut font, 272, 60, 596, state);
}

fn label_of(items: &[SoundItem], id: &str) -> (String, Option<String>) {
    items.iter().find_map(|i| match i {
        SoundItem::Label(dev, primary, secondary) if dev == id => Some((primary.clone(), secondary.clone())),
        _ => None,
    }).expect("device row label logged")
}

/// BL4964: folded by default — the friendly name is the row's first line and the
/// raw hardware description is not shown at all.
#[test]
fn bl4964_device_row_is_folded_by_default_and_shows_the_friendly_name_only() {
    let s = state();
    let id = s.outputs[0].id.clone();
    let raw = s.outputs[0].name.clone();
    draw(&s);
    let items = SOUND_LAYOUT.with(|l| l.borrow().clone());
    let (primary, secondary) = label_of(&items, &id);
    assert!(!primary.is_empty(), "the friendly name is drawn first");
    assert_ne!(primary, raw, "the primary line is the friendly name, not the raw description");
    assert!(secondary.is_none(), "the hardware details stay folded (got {secondary:?})");
}

/// BL4964: performing Act::SoundDeviceDetails expands the row's hardware details
/// (raw description and, when present, latency/sample rate); a second fold.
#[test]
fn bl4964_details_action_expands_then_folds_the_hardware_details() {
    let s = state();
    let id = s.outputs[0].id.clone();
    let raw = s.outputs[0].name.clone();
    draw(&s);

    hits::perform(&Act::SoundDeviceDetails(id.clone())).expect("details action dispatches");
    draw(&s);
    let items = SOUND_LAYOUT.with(|l| l.borrow().clone());
    let (_, secondary) = label_of(&items, &id);
    assert_eq!(secondary.as_deref(), Some(raw.as_str()), "expanded: the raw description shows");

    hits::perform(&Act::SoundDeviceDetails(id.clone())).expect("second click folds");
    draw(&s);
    let items = SOUND_LAYOUT.with(|l| l.borrow().clone());
    let (_, secondary) = label_of(&items, &id);
    assert!(secondary.is_none(), "folded again: the raw description is hidden");
}

/// BL4964: the details chevron is registered where it is drawn and sits above the
/// row-wide select target (later registrations win), so the chevron click does not
/// also switch the default device.
#[test]
fn bl4964_chevron_hit_is_registered_and_dispatches_the_details_action() {
    let s = state();
    draw(&s);
    let hit = hits::all().into_iter().find(|h| matches!(h.act, Act::SoundDeviceDetails(_))).expect("details chevron hit registered");
    assert!(hits::at(hit.x + 2, hit.y + 2) == Some(hit.act), "the chevron hit wins at its own position");
    let items = SOUND_LAYOUT.with(|l| l.borrow().clone());
    let id = s.outputs[0].id.clone();
    let (px, _) = items.iter().find_map(|i| match i { SoundItem::Label(dev, _, _) if *dev == id => Some((0, 0)), _ => None }).unwrap();
    let _ = px;
}

/// BL4964: every selectable output row registers the left and right channel test
/// beside its Test button, and TestChannel dispatches through the same tone
/// pipeline as TestSound.
#[test]
fn bl4964_output_rows_register_left_and_right_channel_tests() {
    let s = state();
    draw(&s);
    let hits = hits::all();
    let l = hits.iter().find(|h| matches!(h.act, Act::TestChannel(0))).expect("left channel test registered");
    let r = hits.iter().find(|h| matches!(h.act, Act::TestChannel(1))).expect("right channel test registered");
    assert_ne!((l.x, l.y), (r.x, r.y), "L and R are separate side-by-side targets");

    let fake = crate::sound::fake_backend().expect("fake backend in tests");
    assert!(!fake.test_sound_played(), "no tone before the test");
    hits::perform(&Act::TestChannel(0)).expect("left channel test dispatches");
    assert!(fake.test_sound_played(), "the left channel test plays through the same pipeline");
}
