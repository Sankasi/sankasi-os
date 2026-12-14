//! BL9039 (defect/settings-loop66-round2): rendering tests for the loop 66 Settings defects (design-review/2026-12-12-0545).
use super::*;

/// Display: "the information icon crowds the card edge". The Orientation row's info icon (and its tooltip rectangle) lie inside the settings card
/// with at least the 8 px of its padding, at every scale.
#[test]
fn bl9039_the_orientation_info_icon_stays_inside_its_card() {
    for scale in [1.0f32, 2.0] {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new_scaled_f(1000, 900, scale);
        buf.clear(theme.bg);
        hits::clear();
        TEXT_BOXES.with(|l| l.borrow_mut().clear());
        DISPLAY_LOG.with(|l| l.borrow_mut().clear());
        draw_display(&mut buf, &theme, &mut font, 40, 40, 720);
        let (gx, gy, gw, gh) = DISPLAY_LOG.with(|l| l.borrow().iter().find_map(|i| match i { DisplayItem::Group(x, y, w, h) => Some((*x, *y, *w, *h)), _ => None })).expect("the settings card");
        let icon = TEXT_BOXES.with(|l| l.borrow().iter().find(|b| b.0 == "\u{24d8}").cloned()).expect("the info icon is drawn");
        assert!(icon.1 + icon.3 <= gx + gw - 8, "scale {scale}: the icon (right edge {}) keeps 8 px from the card's right edge {}", icon.1 + icon.3, gx + gw);
        assert!(icon.2 >= gy && icon.2 + icon.4 <= gy + gh, "and sits inside the card vertically");
        let mut right = i32::MIN;
        for ly in gy..gy + gh {
            for lx in gx..gx + gw + 40 {
                if hits::tooltip_at(lx, ly).is_some_and(|t| t.to_lowercase().contains("rotation")) {
                    right = right.max(lx);
                }
            }
        }
        assert!(right > i32::MIN && right + 1 <= gx + gw - 8, "the tooltip rectangle ends inside the card: {right} vs {}", gx + gw);
    }
}

/// Sound: "endpoint icons crowd the track". The speaker icons stand in their own columns at the card padding, clear of the volume track's ends:
/// the 4 px beyond the 4 px end caps of the track of the track, over the icons' 16 px height, hold no ink.
#[test]
fn bl9039_the_volume_end_icons_stay_clear_of_the_track() {
    use crate::sound::{PortType, SoundDevice, SoundDirection, SoundState};
    for scale in [1.0f32, 2.0] {
        let theme = Theme::dark();
        let state = SoundState {
            volume_percent: 50, muted: false, default_output: Some("out".into()), default_input: None,
            outputs: vec![SoundDevice { id: "out".into(), name: "Speakers".into(), is_default: true, direction: SoundDirection::Output, latency_ms: 0, sample_rate: 0, port_type: PortType::Unknown }],
            inputs: vec![], input_level: 0, app_volumes: vec![], discovering: false,
        };
        SOUND_LAYOUT.with(|l| l.borrow_mut().clear());
        let mut buf = Renderer::new_scaled_f(900, 700, scale);
        buf.clear(theme.bg);
        hits::clear();
        let (x, w) = (100, 596u32);
        draw_sound_state(&mut buf, &theme, &mut FontCache::new(13.0), x, 10, w, &state);
        let (tx, cy, tw) = SOUND_LAYOUT.with(|l| l.borrow().iter().find_map(|i| match i { SoundItem::Slider(n, tx, cy, tw) if n == "volume" => Some((*tx, *cy, *tw)), _ => None })).expect("the volume slider");
        // the nested slider card's own fill, read in its 10 px padding beside each end (the icons start 16 px in)
        let at = |lx: i32, ly: i32| buf.pixels()[buf.px(ly) as usize * buf.size_px().0 as usize + buf.px(lx) as usize];
        let (bg_l, bg_r) = (at(x + 9, cy), at(x + w as i32 - 9, cy));
        let ink = |lx0: i32, lx1: i32| (cy - 8..cy + 8).any(|ly| (lx0..lx1).any(|lx| { let bg = if lx < x + w as i32 / 2 { bg_l } else { bg_r }; at(lx, ly) != bg }));
        // an icon exists in each end column ...
        assert!(ink(x + 16, x + 32), "scale {scale}: the left speaker icon is drawn at the card padding");
        assert!(ink(x + w as i32 - 32, x + w as i32 - 16), "scale {scale}: the right speaker icon is drawn at the card padding");
        // ... and neither reaches within 4 px of the track's ends
        let first = (tx - 4 - 4..tx - 4).find(|&lx| ink(lx, lx + 1));
        assert!(first.is_none(), "scale {scale}: nothing crowds the track's left end: ink at {first:?} (track x {tx}, cy {cy})");
        assert!(!ink(tx + tw + 4, tx + tw + 8), "scale {scale}: nothing crowds the track's right end (the icon overlapped it by 4 px)");
    }
}
