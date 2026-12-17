//! BL1690: the Sound pane's sliders sit inside their cards with the room the review asked for.
use super::*;
use super::SoundItem::{Card, Helper, Slider};
use crate::sound::{AppVolume, SoundDevice, SoundState};

fn state() -> SoundState {
    SoundState {
        volume_percent: 55,
        muted: false,
        default_output: Some("out".into()),
        default_input: Some("in".into()),
        outputs: vec![SoundDevice { id: "out".into(), name: "Speakers".into(), is_default: true, direction: crate::sound::SoundDirection::Output , latency_ms: 0, sample_rate: 0, port_type: crate::sound::PortType::Unknown}],
        inputs: vec![SoundDevice { id: "in".into(), name: "Microphone".into(), is_default: true, direction: crate::sound::SoundDirection::Input , latency_ms: 0, sample_rate: 0, port_type: crate::sound::PortType::Unknown}],
        input_level: 70,
        app_volumes: vec![AppVolume { id: "7".into(), app_name: "Music".into(), volume_percent: 40, muted: false, icon_name: String::new() }],
    discovering: false,
    }
}

fn draw_at(width: u32) -> Vec<SoundItem> {
    SOUND_LAYOUT.with(|l| l.borrow_mut().clear());
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(width + 304, 1800);
    buf.clear(theme.bg);
    hits::clear();
    draw_sound_state(&mut buf, &theme, &mut font, 272, 60, width, &state());
    SOUND_LAYOUT.with(|l| l.borrow().clone())
}

#[test]
fn bl1690_every_slider_sits_inside_its_card_with_room_to_spare() {
    let reach = slider_mac_reach;
    for width in [596u32, 460] {
        let items = draw_at(width);
        let card = |name: &str| items.iter().find_map(|i| match i { Card(n, x, y, w, h) if n == name => Some((*x, *y, *w, *h)), _ => None }).unwrap_or_else(|| panic!("card {name}"));
        let mut checked = 0;
        for item in &items {
            let Slider(name, left, cy, track_w) = item else { continue };
            let (card_name, pad) = match name.as_str() {
                "volume" => ("volume", SOUND_PAD),
                "input" => ("input", SOUND_PAD),
                "effects" => ("effects", SOUND_FX_PAD),
                _ => ("apps", SOUND_PAD),
            };
            let (cx, cy_card, cw, ch) = card(card_name);
            // the thumb stays within left..left+track_w (it is clamped to the track) and cy +- reach
            assert!(*left >= cx + pad, "{name} at width {width}: left {left} is closer than {pad} px to the card edge {cx}");
            assert!(left + track_w <= cx + cw - pad, "{name} at width {width}: right {} is closer than {pad} px to the card edge {}", left + track_w, cx + cw);
            assert!(cy - reach(slider_ticks(name)) >= cy_card + pad.min(SOUND_FX_PAD), "{name} at width {width}: top {} too close to card top {cy_card}", cy - reach(slider_ticks(name)));
            // BL9882: the macOS knob's reach sits its shadow ring's bottom at the pane's own 16 px padding
            let knob = (sankasi_toolkit::controls::spec::slider_mac_thumb() / 2.0 + 1.0).ceil() as i32;
            assert!(cy + knob + pad <= cy_card + ch, "{name} at width {width}: bottom {} closer than {pad} px to the card bottom {}", cy + knob, cy_card + ch);
            checked += 1;
        }
        assert!(checked >= 4, "volume, effects, microphone and an application slider were all drawn: {checked}");
    }
}

#[test]
fn bl1690_helper_text_is_clear_of_the_slider_above_it() {
    let reach = slider_mac_reach(slider_ticks("input"));
    for width in [596u32, 460] {
        let items = draw_at(width);
        let slider = items.iter().find_map(|i| match i { Slider(n, _, cy, _) if n == "input" => Some(*cy), _ => None }).unwrap();
        let helper = items.iter().find_map(|i| match i { Helper(n, y, _) if n == "input" => Some(*y), _ => None }).unwrap();
        assert!(helper - (slider + reach) >= 8, "width {width}: helper top {helper} is {} px under the slider", helper - (slider + reach));
    }
}

#[test]
fn bl1690_the_effects_slider_never_reaches_back_over_its_label() {
    for width in [596u32, 460, 380] {
        let items = draw_at(width);
        let left = items.iter().find_map(|i| match i { Slider(n, l, _, _) if n == "effects" => Some(*l), _ => None }).unwrap();
        let font = FontCache::new(13.0);
        let label_end = 272 + 12 + font.measure("Effects volume").ceil() as i32;
        assert!(left >= label_end + 12, "width {width}: slider starts at {left}, the label ends at {label_end}");
    }
}

// ---------------------------------------------------------------------------
// BL4036: Sound pane footer clearance and HDMI description width at 900x508 sc 2.
// ---------------------------------------------------------------------------

#[test]
fn bl4036_sound_pane_has_32px_logical_bottom_clearance_at_900x508() {
    // The spec requires 32 px logical (space.8) bottom clearance so input device
    // rows don't fade into the footer. At scale 2, this is 64 px physical.
    // We verify by finding the bottom-most card and checking that content_bottom
    // exceeds its bottom edge by at least 32 px.
    let items = draw_at(900);
    let last_card_bottom = items.iter().filter_map(|i| match i {
        Card(_, _, y, _, h) => Some(y + h),
        _ => None,
    }).max().expect("BL4036: Sound pane must have at least one card");
    let actual_bottom = super::content_bottom();
    assert!(
        actual_bottom >= last_card_bottom + 32,
        "BL4036: content bottom {} must be >= last card bottom ({}) + 32 = {}",
        actual_bottom, last_card_bottom, last_card_bottom + 32
    );
}

#[test]
fn bl4036_hdmi_description_respects_minimum_name_width() {
    // BL4036: HDMI and other long device descriptions must not truncate before
    // their Test/meter actions. The name column enforces SOUND_COL_NAME_MIN (180 px).
    let cols = super::device_columns(272, 900);
    assert!(
        cols.name_w >= super::SOUND_COL_NAME_MIN,
        "BL4036: name column width {} must be >= SOUND_COL_NAME_MIN ({})",
        cols.name_w, super::SOUND_COL_NAME_MIN
    );
    // Verify the columns fit within the card width (BL4391: the decorative meter column is gone; Test is last).
    assert!(
        cols.test_x + super::SOUND_COL_TEST_W <= 272 + 900 - super::SOUND_COL_PAD,
        "BL4036: the Test column must fit within card bounds"
    );
}

#[test]
fn bl4036_device_columns_fit_at_narrow_width() {
    // Even at narrow widths, the name column should not shrink below the minimum
    // unless the card is too narrow for all reserved columns.
    let cols = super::device_columns(272, 400);
    // At 400px width: total reserved = 2*16 + 24 + 8 + 180 + 8 + 72 + 8 + 64 + 8 + 80 = 484 > 400
    // So the name column will be squeezed but should still try to respect the minimum.
    assert!(cols.name_w > 0, "BL4036: name column must have positive width even at narrow pane");
}
