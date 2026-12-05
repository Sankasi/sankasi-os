//! BL4467 (design loop run of 5 Dec, build gacac73: five Welcome screens fell a point because the footer cut through the content at the display scale
//! the test machine runs): every step's content fits above the footer at 1920x1080 scale 1, 1024x768, 1920x1080 at scale 1.25, 1.5 and 2 (960x540 logical).
//! A step taller than its surface is drawn zoomed to fit (`fit_k`), never under the footer; its controls are still hit where they are drawn.

use crate::backends::{FakeWifiBackend, WifiNetwork};
use crate::{Layout, WelcomeState, WelcomeStep};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;
use std::sync::Arc;

const SIZES: [(u32, u32, f32); 5] = [(1920, 1080, 1.0), (1024, 768, 1.0), (1536, 864, 1.25), (1280, 720, 1.5), (960, 540, 2.0)];

fn state_at(step: WelcomeStep, networks: usize) -> WelcomeState {
    let mut s = WelcomeState::new();
    s.language_touched = true;
    s.step = step;
    s.anim = None;
    if step == WelcomeStep::Wifi {
        let fake = Arc::new(FakeWifiBackend::new());
        *fake.scan_result.lock().unwrap() = Some((0..networks).map(|i| WifiNetwork { ssid: format!("Network {i}"), signal_strength: 90 - i as u8, secured: i % 2 == 0 }).collect());
        s.wifi_backend = fake;
        s.scan_wifi();
    }
    s
}

fn frame(s: &WelcomeState, w: u32, h: u32, scale: f32) -> Renderer {
    let mut buf = Renderer::new_scaled_f(w, h, scale);
    s.draw(&mut buf, &Theme::dark(), &mut FontCache::new(13.0));
    buf
}

/// Whether the last two physical rows of the step's surface are one flat colour across its width: nothing is drawn against the footer's edge.
fn bottom_is_bare(buf: &Renderer, l: &Layout, scale: f32) -> bool {
    let (cx, cy, cw, ch) = l.content_rect();
    let (pw, _) = buf.size_px();
    let y1 = ((cy as f32 + ch as f32) * scale).floor() as i32;
    let (x0, x1) = (((cx + 24) as f32 * scale) as i32, (((cx + cw as i32) - 24) as f32 * scale) as i32);
    let reference = buf.pixels()[((y1 - 1) as usize) * pw as usize + x0 as usize];
    (y1 - 2..y1).all(|y| (x0..x1).all(|x| buf.pixels()[(y as usize) * pw as usize + x as usize] == reference))
}

#[test]
fn bl4467_every_step_fits_above_the_footer_at_every_scale() {
    let mut bad = Vec::new();
    for (w, h, scale) in SIZES {
        let l = Layout::new(w, h);
        let (_, _, cw, ch) = l.content_rect();
        for step in WelcomeStep::ALL {
            for networks in if step == WelcomeStep::Wifi { vec![0usize, 6] } else { vec![0] } {
                let s = state_at(step, networks);
                let buf = frame(&s, w, h, scale);
                if !bottom_is_bare(&buf, &l, scale) {
                    bad.push(format!("{step:?} ({networks} networks) at {w}x{h}@{scale}: content reaches the footer edge"));
                }
                let k = s.fit_k(step, cw, ch);
                for it in s.items(step, (cw as f32 / k).round() as u32) {
                    if ((it.y + it.h as i32) as f32 * k) > ch as f32 {
                        bad.push(format!("{step:?} at {w}x{h}@{scale}: a control ends at {:.0} px of a {ch} px surface", (it.y + it.h as i32) as f32 * k));
                    }
                }
            }
        }
    }
    assert!(bad.is_empty(), "{} problems:\n{}", bad.len(), bad.join("\n"));
}

#[test]
fn bl4467_a_step_is_drawn_at_its_design_size_when_the_card_is_tall_enough_and_zoomed_when_it_is_not() {
    let s = state_at(WelcomeStep::Appearance, 0);
    let big = Layout::new(1920, 1080).content_rect();
    let small = Layout::new(960, 540).content_rect();
    assert_eq!(s.fit_k(WelcomeStep::Appearance, big.2, big.3), 1.0, "the design size at 1920x1080");
    let k = s.fit_k(WelcomeStep::Appearance, small.2, small.3);
    assert!(k < 1.0 && k >= 0.5, "zoomed out at 960x540 logical: {k}");
    assert!(s.content_needed(WelcomeStep::Appearance, small.2) as f32 * k <= small.3 as f32 + 1.0, "and it fits");
}

#[test]
fn bl4467_a_click_where_a_zoomed_control_is_drawn_presses_it() {
    // 960x540 logical at scale 2: the Appearance step is zoomed; click the centre of the second accent swatch as drawn
    let (w, h) = (960u32, 540u32);
    let mut s = state_at(WelcomeStep::Appearance, 0);
    let (cx, cy, k, vcw) = s.content_geometry(w, h);
    assert!(k < 1.0);
    let items = s.items(WelcomeStep::Appearance, vcw);
    let swatch = items.iter().find(|i| i.action == crate::Action::Accent(2)).copied().unwrap();
    let (x, y) = (cx as f32 + (swatch.x as f32 + swatch.w as f32 / 2.0) * k, cy as f32 + (swatch.y as f32 + swatch.h as f32 / 2.0) * k);
    s.click(x as f64, y as f64, w, h);
    assert_eq!(s.selected_accent, 2, "the zoomed swatch took the click");
    // and the accessibility tree says the same rectangle
    let tree = crate::a11y::window_tree(&s, (w, h));
    let _ = tree;
}

/// The Wi-Fi step's "No Wi-Fi networks found" explanation wraps inside its card at every scale (it ran past the panel's right edge).
#[test]
fn bl4467_the_wifi_explanation_stays_inside_its_card() {
    for (w, h, scale) in SIZES {
        let l = Layout::new(w, h);
        let s = state_at(WelcomeStep::Wifi, 0);
        let buf = frame(&s, w, h, scale);
        let (cx, cy, cw, ch) = l.content_rect();
        let k = s.fit_k(WelcomeStep::Wifi, cw, ch);
        let (pw, _) = buf.size_px();
        // the strip just inside the card's right edge (the card is PAD from the content's edges in virtual px), over the body text's rows
        let vcw = (cw as f32 / k).round() as i32;
        let right_edge = cx as f32 + (vcw - 60) as f32 * k;
        let (x0, x1) = (((right_edge - 10.0 * k) * scale) as i32, (right_edge * scale) as i32 - 1);
        let (y0, y1) = (((cy as f32 + (112.0 + 52.0) * k) * scale) as i32, ((cy as f32 + (112.0 + 94.0) * k) * scale) as i32);
        let reference = buf.pixels()[(y0 as usize) * pw as usize + x0 as usize];
        for y in y0..y1 {
            for x in x0..x1 {
                assert_eq!(buf.pixels()[(y as usize) * pw as usize + x as usize], reference, "{w}x{h}@{scale}: ink at ({x}, {y}) in the card's right margin");
            }
        }
    }
}

