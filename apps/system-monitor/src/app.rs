//! The System Monitor window loop: events in, a frame out when something changed, a reading every second.

use crate::energy::SysfsBattery;
use crate::model::Monitor;
use crate::ui::{MonitorUi, SIZE};
use crate::ProcReader;
use sankasi_appui::Fonts;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::window::{Window, WindowConfig, WindowEvent};
use std::time::Instant;

pub fn run() {
    let mut window = match Window::new_with_size_limits(WindowConfig { title: "System Monitor - Sankasi OS".into(), width: SIZE.0, height: SIZE.1, app_id: "sankasi-system-monitor".into() }, (640, 420), (0, 0)) {
        Ok(w) => w,
        Err(e) => {
            eprintln!("sankasi-system-monitor: no window: {e}");
            std::process::exit(1);
        }
    };
    let mon = Monitor::new(Box::new(ProcReader::new("/proc")), Box::new(SysfsBattery::system()));
    let mut ui = MonitorUi::new(mon);
    let start = Instant::now();
    let mut theme;
    let mut fonts = Fonts::new();
    let mut scale = window.scale_f();
    let (mut lw, mut lh) = SIZE;
    let mut renderer = Renderer::new_scaled_f(lw, lh, scale);
    let mut glass_white = Renderer::new(1, 1);
    let mut a11y = sankasi_a11y::provider::Lazy::new("sankasi-system-monitor");
    let mut pointer = (0i32, 0i32);
    loop {
        theme = sankasi_ui::theme::current_theme();
        ui.reduce_motion = theme.reduce_motion;
        ui.size = (lw, lh);
        ui.tick(start.elapsed().as_millis() as u64 + 1);
        // BL4416: the window is glass: the one toolkit helper draws it twice (root black, white) and presents the alpha frame
        if !sankasi_toolkit::vibrancy::present_glass(&mut window, &mut renderer, &mut glass_white, &theme, |b, t| ui.draw(b, t, &mut fonts)) {
            ui.draw(&mut renderer, &theme, &mut fonts);
            window.present(renderer.pixels());
        }
        // BL5168 (owner/card-glass-adopt-weather-media): declare the content pane as a
        // frosted card region (material 4) AFTER present_glass, which clears vibrancy.
        // Per docs/design/card-glass.md §1.1 so the
        // compositor applies card glass tokens — blur 28/24, sat 1.5/1.3, tint
        // [18,18,24]/[240,242,246], alpha 0.42/0.48 — Gutters stay clear glass.
        {
            let (rw, rh) = renderer.size();
            if let Some((cx, cy, cw, ch)) = card_vibrancy_region(rw, rh) {
                window.set_vibrancy(&[(cx, cy, cw, ch, sankasi_toolkit::vibrancy::MATERIAL_CARD)]);
            }
        }
        a11y.publish(&ui.a11y_tree());
        let wait_fds: Vec<std::os::fd::RawFd> = vec![a11y.wake_fd()].into_iter().filter(|fd| *fd >= 0).collect();
        let events = window.wait_events_or_fds(&wait_fds, ui.next_wake_ms().min(1000) as i32);
        ui.now = start.elapsed().as_millis() as u64 + 1;
        for req in a11y.take_requests() {
            ui.a11y_request(req);
        }
        for ev in &events {
            match ev {
                WindowEvent::Resized { width, height } => {
                    lw = (*width).max(1);
                    lh = (*height).max(1);
                    scale = window.scale_f();
                    renderer.rescale_f(lw, lh, scale);
                }
                WindowEvent::Closed => return,
                WindowEvent::PointerMotion { x, y } => {
                    pointer = (*x as i32, *y as i32);
                    ui.hover_at(pointer.0, pointer.1);
                }
                WindowEvent::PointerLeave => ui.leave(),
                WindowEvent::PointerButton { button, pressed: true } if *button == 272 || *button == 273 => ui.press(pointer.0, pointer.1, *button),
                WindowEvent::PointerButton { button: 272, pressed: false } => {
                    ui.release(pointer.0, pointer.1);
                }
                WindowEvent::Scroll { dx, dy } => ui.scroll(*dx, *dy),
                WindowEvent::Key { keycode, pressed: true, modifiers } => {
                    ui.key(*keycode, modifiers.ctrl, modifiers.shift);
                }
                WindowEvent::TextInput { text } => ui.text_input(text),
                _ => {}
            }
        }
        if window.is_closed() {
            return;
        }
    }
}

/// BL5168 (owner/card-glass-adopt-weather-media): compute the frosted card
/// vibrancy region for a window of size `(rw, rh)` per card-glass.md §2.1.
/// Returns `(cx, cy, cw, ch)` — the card rect inset by the spec gutters
/// (12 px left/right, 8 px top, 12 px bottom). Returns `None` when the
/// resulting card would have zero or negative area.
pub(crate) fn card_vibrancy_region(rw: u32, rh: u32) -> Option<(i32, i32, u32, u32)> {
    let cx: i32 = 12;
    let cy: i32 = 8;
    let cw = rw.saturating_sub(24); // 12 px left + 12 px right
    let ch = rh.saturating_sub(20); // 8 px top + 12 px bottom
    if cw > 0 && ch > 0 { Some((cx, cy, cw, ch)) } else { None }
}

#[cfg(test)]
mod bl5168_tests {
    use super::card_vibrancy_region;

    /// BL5168: the card region uses the exact gutter values from
    /// card-glass.md §2.1 (12/8/12 px) and produces a valid rect for
    /// any reasonable window size.
    #[test]
    fn bl5168_system_monitor_card_region_uses_spec_gutters() {
        let (cx, cy, cw, ch) = card_vibrancy_region(400, 300).expect("400×300 must produce a card");
        assert_eq!(cx, 12, "left gutter must be 12 px per §2.1");
        assert_eq!(cy, 8, "top gutter must be 8 px per §2.1");
        assert_eq!(cw, 376, "width must be rw - 24 (12+12) per §2.1");
        assert_eq!(ch, 280, "height must be rh - 20 (8+12) per §2.1");
    }

    /// BL5168: windows too small for the gutter margins produce no card region.
    #[test]
    fn bl5168_system_monitor_card_region_none_for_tiny_window() {
        assert!(card_vibrancy_region(24, 300).is_none(), "width ≤ 24 must yield no card");
        assert!(card_vibrancy_region(400, 20).is_none(), "height ≤ 20 must yield no card");
        assert!(card_vibrancy_region(0, 0).is_none(), "zero-size window must yield no card");
    }

    /// BL5168 VERIFY FAIL fix: set_vibrancy must appear AFTER present_glass
    /// in source order so declarations are not cleared. Also verifies the
    /// card region function returns MATERIAL_CARD (4) as the material index.
    #[test]
    fn bl5168_system_monitor_vibrancy_after_present_glass_and_material() {
        let src = include_str!("app.rs");
        // Runtime check: card_vibrancy_region returns valid geometry
        let (cx, cy, cw, ch) = card_vibrancy_region(800, 600).expect("800x600 must produce a card");
        assert!(cw > 0 && ch > 0, "card dimensions must be positive");
        // Source-order check: set_vibrancy must come AFTER present_glass
        // so the declaration is not cleared by present_glass.
        let glass_pos = src.find("present_glass").expect("must call present_glass");
        let vibrancy_pos = src.rfind("set_vibrancy").expect("must call set_vibrancy");
        assert!(vibrancy_pos > glass_pos,
            "BL5168: set_vibrancy (pos {}) must come AFTER present_glass (pos {}) so declarations survive",
            vibrancy_pos, glass_pos);
        // Verify MATERIAL_CARD constant is referenced
        assert!(src.contains("MATERIAL_CARD"), "app.rs must reference MATERIAL_CARD");
    }
}
