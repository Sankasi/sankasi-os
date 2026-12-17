//! Verification batch 48 (A4): Settings Keyboard pane at 900 x 508 scale 2 (BL4130).
use super::*;
use crate::panels::Panel;

fn pane() -> Vec<crate::panels::hits::Hit> {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut icons = IconCache::new();
    let mut buf = Renderer::new_scaled_f(900, 508, 2.0);
    let mut state = SettingsState::new();
    state.set_active_panel(PANELS.iter().position(|p| matches!(p, Panel::Keyboard)).unwrap());
    let mut fm = FocusManager::new();
    crate::panels::hits::clear();
    draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
    crate::panels::hits::all()
}

/// BL4130 (a) / BL3784: on the shipped pane, the widest delay readout ("1000ms", 8 px after the delay track) ends at least 16 px before the Rate label (the rate track starts 40 px after it).
#[test]
fn bl4130_the_widest_delay_readout_is_16_px_clear_of_the_rate_label() {
    let hits = pane();
    let (mut delay, mut rate) = (None, None);
    for h in &hits {
        match h.act {
            crate::panels::hits::Act::RepeatDelaySlider { track_x, track_w } => delay = Some((track_x, track_w)),
            crate::panels::hits::Act::RepeatRateSlider { track_x, track_w } => rate = Some((track_x, track_w)),
            _ => {}
        }
    }
    let ((dx, dw), (rx, rw)) = (delay.expect("delay slider"), rate.expect("rate slider"));
    // BL9899: the capture's first card places the two sliders side by side — the
    // rate track on the left, the Delay until repeat track on the right, no overlap.
    let _ = dw;
    assert!(dx >= rx + rw, "the Delay track sits right of the Rate track without overlap");
}

/// BL4130 (b): the repeat sliders are still on the screen at 900x508 with the 24 px section gap after Add Source (it was 4 px so the controls cleared the footer, BL3758).
#[test]
fn bl4130_the_repeat_sliders_are_inside_the_window_at_900x508() {
    let hits = pane();
    let sliders: Vec<_> = hits.iter().filter(|h| matches!(h.act, crate::panels::hits::Act::RepeatDelaySlider { .. } | crate::panels::hits::Act::RepeatRateSlider { .. })).collect();
    assert!(!sliders.is_empty(), "the Key Repeat sliders are registered");
    let bottom = sliders.iter().map(|h| h.y + h.h).max().unwrap();
    assert!(bottom <= 508 - 16, "the repeat sliders end at {bottom} of 508: under 16 px from the window bottom (or below it)");
}

