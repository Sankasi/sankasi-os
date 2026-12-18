//! BL2630 through the live pane: Vision (screen reader, zoom 1.0 to 4.0 by 0.25, cursor size 24/32/48/64, high contrast), Hearing (visual
//! alerts, mono audio) and Motor (sticky keys, slow keys with a 100 to 2000 ms delay slider, bounce keys); what each writes for the
//! compositor, which reads accessibility.json within 250 ms.
use crate::accessibility::AccessibilityState;
use crate::pane_clicks::{click, open, redraw};
use crate::panels::hits::{self, Act};

fn state() -> AccessibilityState {
    AccessibilityState::load(&AccessibilityState::default_config_path())
}

fn slider(pred: impl Fn(&Act) -> bool) -> (Act, (i32, i32, i32, i32)) {
    let h = hits::all().into_iter().find(|h| pred(&h.act)).expect("the slider is on screen");
    let r = (h.x, h.y, h.w as i32, h.h as i32);
    (h.act, r)
}

/// Click the slider at `fraction` of its track.
fn drag(s: &mut crate::state::SettingsState, pred: impl Fn(&Act) -> bool, fraction: f64) {
    let (act, (_, y, w, h)) = slider(pred);
    let (Act::AccessZoom { track_x, .. } | Act::AccessSlowDelay { track_x, .. }) = act else { panic!("not a slider") };
    // a slider takes the pointer's press and drag, not a click
    // (the last pixel of the track: one pixel further is outside the control)
    let (px, py) = (track_x + ((fraction * w as f64).round() as i32).min(w - 1), y + h / 2);
    s.pointer_down(px, py);
    s.pointer_up();
}

#[test]
fn bl2630_the_pane_has_vision_hearing_and_motor_sections_of_36px_rows() {
    let _ = std::fs::remove_file(AccessibilityState::default_config_path());
    let s = open("Accessibility");
    let (_, tops) = crate::panels::a11y_order();
    for name in ["Vision", "Hearing", "Motor"] {
        assert!(tops.iter().any(|(l, _)| l == name), "{name} section: {tops:?}");
    }
    // BL9887: the landing page's three groups come first (Vision, Physical and Motor, Hearing), then the pane's own
    // Vision, Hearing and Motor sections in their macOS order.
    let order: Vec<&str> = tops.iter().map(|(l, _)| l.as_str()).collect();
    assert_eq!(&order[..3], ["Vision", "Physical and Motor", "Hearing"]);
    let ours: Vec<&str> = order[3..].iter().copied().filter(|l| ["Vision", "Hearing", "Motor"].contains(l)).collect();
    assert_eq!(ours, ["Vision", "Hearing", "Motor"]);
    // the toggle rows are 36 px high with their switch at the right
    let toggles: Vec<(Act, i32)> = hits::all().into_iter().filter(|h| matches!(h.act, Act::ScreenReader | Act::HighContrast | Act::AccessToggle(_))).map(|h| (h.act, h.h as i32)).collect();
    assert!(toggles.len() >= 7, "screen reader, high contrast, visual alerts, mono, sticky, slow, bounce: {toggles:?}");
    assert!(toggles.iter().all(|(_, h)| *h == 36), "{toggles:?}");
    let acts: Vec<Act> = hits::all().into_iter().map(|h| h.act).collect();
    assert!(acts.iter().any(|a| matches!(a, Act::AccessZoom { .. })), "the zoom slider");
    for px in [24, 32, 48, 64] {
        assert!(acts.contains(&Act::AccessCursor(px)), "a {px} px radio");
    }
    let _ = s;
}

#[test]
fn bl2630_zoom_runs_from_1_to_4_in_quarter_steps_and_is_written_for_the_compositor() {
    let _ = std::fs::remove_file(AccessibilityState::default_config_path());
    let mut s = open("Accessibility");
    assert_eq!(state().zoom_factor, 1.0);
    drag(&mut s, |a| matches!(a, Act::AccessZoom { .. }), 1.0 / 3.0);
    assert_eq!(state().zoom_factor, 2.0, "a third of the way is 2.0x");
    redraw(&s);
    drag(&mut s, |a| matches!(a, Act::AccessZoom { .. }), 1.0);
    assert_eq!(state().zoom_factor, 4.0, "the end is 4.0x");
    redraw(&s);
    drag(&mut s, |a| matches!(a, Act::AccessZoom { .. }), 0.0);
    assert_eq!(state().zoom_factor, 1.0, "the start is off");
    redraw(&s);
    drag(&mut s, |a| matches!(a, Act::AccessZoom { .. }), 0.4);
    assert_eq!(state().zoom_factor, 2.25, "it lands on the 0.25 grid: 1 + 3 x 0.4 = 2.2 rounds to 2.25");
    let json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(AccessibilityState::default_config_path()).unwrap()).unwrap();
    assert_eq!(json["zoom_factor"], 2.25, "the key the compositor reads");
}

#[test]
fn bl2630_the_cursor_radios_pick_24_32_48_or_64_px() {
    let _ = std::fs::remove_file(AccessibilityState::default_config_path());
    let mut s = open("Accessibility");
    assert_eq!(state().cursor_size_px, 24);
    for px in [48, 32, 64, 24] {
        assert!(click(&mut s, &Act::AccessCursor(px)));
        assert_eq!(state().cursor_size_px, px);
        redraw(&s);
    }
    let json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(AccessibilityState::default_config_path()).unwrap()).unwrap();
    assert_eq!(json["cursor_size_px"], 24);
}

#[test]
fn bl2630_hearing_toggles_and_the_motor_filters_write_their_keys_and_the_delay_slider_spans_100_to_2000() {
    let _ = std::fs::remove_file(AccessibilityState::default_config_path());
    let mut s = open("Accessibility");
    assert!(click(&mut s, &Act::AccessToggle("visual")));
    redraw(&s);
    assert!(click(&mut s, &Act::AccessToggle("mono")));
    redraw(&s);
    assert!(state().visual_alerts && state().mono_audio);
    assert!(click(&mut s, &Act::AccessToggle("slow")));
    redraw(&s);
    drag(&mut s, |a| matches!(a, Act::AccessSlowDelay { .. }), 0.0);
    assert_eq!(state().slow_keys_delay_ms, 100, "the left end is 100 ms");
    redraw(&s);
    drag(&mut s, |a| matches!(a, Act::AccessSlowDelay { .. }), 1.0);
    assert_eq!(state().slow_keys_delay_ms, 2000, "the right end is 2000 ms");
    redraw(&s);
    drag(&mut s, |a| matches!(a, Act::AccessSlowDelay { .. }), 0.5);
    assert_eq!(state().slow_keys_delay_ms, 1050, "50 ms steps: the middle is 1050");
    // off: the slider is not live
    redraw(&s);
    assert!(click(&mut s, &Act::AccessToggle("slow")));
    redraw(&s);
    assert!(!hits::all().iter().any(|h| matches!(h.act, Act::AccessSlowDelay { .. })), "no slider action while Slow keys is off");
    assert!(click(&mut s, &Act::ScreenReader));
    assert!(click(&mut s, &Act::HighContrast));
    assert!(crate::desktop_config::load().increased_contrast);
}
