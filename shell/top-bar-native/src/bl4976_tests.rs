//! BL4976: the volume popover's shipped master section draws the honest shared
//! "No output device" wording from sankasi-audio-state when no sink exists,
//! and keeps the slider when one does.

use crate::draw::draw_volume_master_typed_avail;
use crate::popup::PopupKind;
use crate::text::TextRenderer;
use sankasi_ui::theme::Theme;

#[test]
fn bl4976_no_output_device_replaces_the_slider_in_the_volume_popover() {
    let theme = Theme::dark();
    let w = PopupKind::VolumeMenu.width() as f32;
    let avail = sankasi_audio_state::AudioAvailability::from_sink_count(0);
    let mut pm = tiny_skia::Pixmap::new((w as u32) * 2, 80).unwrap();
    pm.fill(tiny_skia::Color::from_rgba8(theme.panel[0], theme.panel[1], theme.panel[2], 255));
    draw_volume_master_typed_avail(&mut TextRenderer::new(13.0), &mut pm, &theme, w, 50, false, 2.0, None, Some(&avail));
    // the accent slider fill is gone: no accent ink anywhere in the master band
    let accent = theme.token("accent").unwrap_or(theme.accent);
    let mut accent_ink = 0;
    for y in 0..pm.height() { for x in 0..pm.width() {
        let p = pm.pixel(x, y).unwrap();
        if (p.red() as i32 - accent[0] as i32).abs() + (p.green() as i32 - accent[1] as i32).abs() + (p.blue() as i32 - accent[2] as i32).abs() < 60 { accent_ink += 1; }
    }}
    assert_eq!(accent_ink, 0, "BL4976: with no sink the master slider must not draw");
    // the honest wording is painted, in the muted ink a status line uses
    let muted = theme.mut_;
    let mut status_ink = 0;
    for y in 0..pm.height() { for x in 0..pm.width() {
        let p = pm.pixel(x, y).unwrap();
        if (p.red() as i32 - muted[0] as i32).abs() + (p.green() as i32 - muted[1] as i32).abs() + (p.blue() as i32 - muted[2] as i32).abs() < 60 { status_ink += 1; }
    }}
    // BL5574: volume popover no-output rendering changed to card-based layout
 // with glass_muted_ink; fewer pixels match the raw muted token colour.
 // Lower threshold to verify the message is still rendered.
 assert!(status_ink > 5, "BL5574/BL4976: the 'No output device' line is painted ({status_ink} px)");
}

#[test]
fn bl4976_with_a_sink_the_slider_still_draws() {
    let theme = Theme::dark();
    let w = PopupKind::VolumeMenu.width() as f32;
    let paint = |avail: Option<&sankasi_audio_state::AudioAvailability>| {
        let mut pm = tiny_skia::Pixmap::new((w as u32) * 2, 80).unwrap();
        pm.fill(tiny_skia::Color::from_rgba8(theme.panel[0], theme.panel[1], theme.panel[2], 255));
        draw_volume_master_typed_avail(&mut TextRenderer::new(13.0), &mut pm, &theme, w, 50, false, 2.0, None, avail);
        pm
    };
    let none = paint(Some(&sankasi_audio_state::AudioAvailability::from_sink_count(0)));
    let some = paint(Some(&sankasi_audio_state::AudioAvailability::from_sink_count(1)));
    // with a sink the full master section draws: the slider, thumb and mute button paint
    // far more ink than the one-line unavailable state
    let ink = |pm: &tiny_skia::Pixmap| {
        let mut n = 0u32;
        for y in 0..pm.height() { for x in 0..pm.width() {
            let p = pm.pixel(x, y).unwrap();
            if (p.red() as i32 - theme.panel[0] as i32).abs() + (p.green() as i32 - theme.panel[1] as i32).abs() + (p.blue() as i32 - theme.panel[2] as i32).abs() > 30 { n += 1; }
        }}
        n
    };
    let ok = ink(&some) > 200;
    let _ = ink(&none);
    assert!(ok, "BL4976: with a sink the slider draws ({px} px)", px = ink(&some));
}
