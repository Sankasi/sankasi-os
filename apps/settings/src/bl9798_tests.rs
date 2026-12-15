//! BL9798 (owner/macos-touchpad-gestures): Settings > Mouse & Touchpad > Trackpad gestures: one row per macOS gesture with
//! its preview, its description and its switch.
use super::*;
use crate::panels::{GestureMotion, MouseControl, GESTURES};

/// The pane, drawn whole on a tall frame, lists every gesture once, top to bottom in GESTURES' order, each row a full-width
/// switch target named for the screen reader, and the rows never overlap.
#[test]
fn bl9798_h_the_pane_has_one_switch_row_per_gesture() {
    for theme in [Theme::dark(), Theme::light()] {
        let mut frame = Renderer::new_scaled_f(900, 4000, 1.);
        frame.clear(theme.bg);
        panels::Panel::MouseTouchpad.draw_with_focus(&mut frame, &theme, &mut FontCache::new(13.), 272, 16, 596, 0);
        let mut rows: Vec<(usize, i32, i32)> = Vec::new(); // (gesture, top, bottom)
        let cx = 272 + 596 / 2;
        for y in 0..4000 {
            if let Some(MouseControl::Gesture(g)) = panels::mouse_control_at(cx, y) {
                match rows.last_mut() {
                    Some(r) if r.0 == g as usize => r.2 = y,
                    _ => rows.push((g as usize, y, y)),
                }
            }
        }
        assert_eq!(rows.iter().map(|r| r.0).collect::<Vec<_>>(), (0..GESTURES.len()).collect::<Vec<_>>(), "rows {rows:?}");
        for (g, top, bottom) in &rows {
            assert!(bottom - top + 1 >= 44, "{}: a {}-px row", GESTURES[*g].1, bottom - top + 1);
            // the whole row's width toggles it, the switch included
            for x in [280, cx, 272 + 596 - 20] {
                assert_eq!(panels::mouse_control_at(x, (top + bottom) / 2), Some(MouseControl::Gesture(*g as u8)), "{} at x={x}", GESTURES[*g].1);
            }
        }
        let names: Vec<String> = panels::extra_focus_items(panels::Panel::MouseTouchpad).into_iter().map(|i| i.name).collect();
        for (_, name, ..) in GESTURES.iter() {
            assert!(names.iter().any(|n| n == name), "no accessible switch named {name}: {names:?}");
        }
    }
}

/// Each preview stays inside its 52x36 trackpad and shows its fingers (accent dots): a trail never spills onto the row.
#[test]
fn bl9798_i_previews_stay_on_their_pad_and_show_the_fingers() {
    let theme = Theme::dark();
    for (key, _, _, fingers, motion) in GESTURES.iter() {
        let mut frame = Renderer::new_scaled_f(120, 100, 1.);
        frame.clear(theme.bg);
        panels::draw_gesture_preview(&mut frame, &theme, 30, 30, *fingers, *motion);
        let px = frame.pixels_mut().to_vec();
        let bg = u32::from_be_bytes([0, theme.bg[0], theme.bg[1], theme.bg[2]]) & 0xffffff;
        let accent = theme.token("accent").unwrap_or(theme.accent);
        let acc = u32::from_be_bytes([0, accent[0], accent[1], accent[2]]);
        let mut outside = 0;
        let mut accent_px = 0;
        for y in 0..100i32 {
            for x in 0..120i32 {
                let p = px[(y * 120 + x) as usize] & 0xffffff;
                let on_pad = (30..82).contains(&x) && (30..66).contains(&y);
                if !on_pad && p != bg { outside += 1; }
                if p == acc { accent_px += 1; }
            }
        }
        assert_eq!(outside, 0, "{key}: {outside} px outside the pad");
        let min = if matches!(motion, GestureMotion::Tap | GestureMotion::DoubleTap) { 1 } else { *fingers as i32 };
        assert!(accent_px >= min * 9, "{key}: {accent_px} accent px for {fingers} fingers");
    }
}

/// Search and links reach the section: a gesture's name finds Mouse & Touchpad > Trackpad gestures (it found nothing),
/// the settings link names the section, and the pane's drawing records the section's heading for the link to scroll to.
#[test]
fn bl9798_j_search_and_links_reach_the_trackpad_gestures_section() {
    let mouse = crate::state::PANELS.iter().position(|p| matches!(p, Panel::MouseTouchpad)).unwrap();
    for term in ["mission control", "swipe", "launchpad", "smart zoom", "gestures"] {
        let hits = crate::state::SettingsState::search_panels(term);
        assert!(
            hits.iter().any(|r| r.panel_index == mouse && r.option_match == Some("Trackpad gestures")),
            "{term:?} lands on Mouse & Touchpad > Trackpad gestures, got {hits:?}"
        );
    }
    let t = crate::host::link::open(crate::host::sidebar::runtime_set(), "sankasi-settings://mouse-touchpad/trackpad-gestures").expect("the link opens");
    assert_eq!(t.section.as_deref(), Some("Trackpad gestures"));
    let index: Vec<serde_json::Value> = serde_json::from_str(&crate::index::index_json()).unwrap();
    assert!(index.iter().any(|e| e["label"] == "Trackpad gestures" && e["link"] == "sankasi-settings://mouse-touchpad/trackpad-gestures"));
    let theme = Theme::dark();
    let mut frame = Renderer::new_scaled_f(900, 4000, 1.);
    panels::Panel::MouseTouchpad.draw_with_focus(&mut frame, &theme, &mut FontCache::new(13.), 272, 16, 596, 0);
    assert!(panels::section_top("Trackpad gestures").is_some(), "the heading a link scrolls to is drawn and recorded");
}
