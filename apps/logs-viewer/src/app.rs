//! The Logs Viewer window loop: events in, a frame out; the journal is read on a thread and its answer taken here.

use crate::model::LogsModel;
use crate::ui::{LogsUi, MIN_SIZE, SIZE};
use sankasi_appui::Fonts;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::window::{Window, WindowConfig, WindowEvent};
use std::time::Instant;


/// BL9336 (pc5/logs-viewer-glass): compute vibrancy regions for the Logs Viewer.
/// Toolbar uses MATERIAL_CHROME (material 2) with tint 0.208 dark / saturation 1.8;
/// log stream area uses MATERIAL_BODY (window_canvas, material 3) per card-glass §3.2.
/// Gutters: 12 px sides/bottom, 8 px top between chrome and body per card-glass §2.1.
/// Pure function — no windowing side effects — so it can be unit-tested.
/// Returns an empty vec when the window is too small for any region.
pub fn card_regions(w: u32, h: u32) -> Vec<(i32, i32, u32, u32, u32)> {
    let toolbar_h = crate::ui::TOOLBAR_H;
    let gutter_top = 8i32; // card-glass §2.1: 8 px top gutter between chrome and body
    let gutter_side = 12i32; // card-glass §2.1: 12 px side gutters
    let gutter_bottom = 12i32; // card-glass §2.1: 12 px bottom gutter
    let mut regions = Vec::new();
    // Chrome region: full-width toolbar band at top
    if w > 0 && toolbar_h > 0 {
        regions.push((0, 0, w, toolbar_h as u32, sankasi_toolkit::vibrancy::MATERIAL_CHROME));
    }
    // Body region: log stream area below toolbar with gutters
    let body_y = toolbar_h + gutter_top;
    let body_w = (w as i32).saturating_sub(gutter_side * 2);
    let body_h = (h as i32).saturating_sub(body_y + gutter_bottom);
    if body_w > 0 && body_h > 0 {
        regions.push((gutter_side, body_y, body_w as u32, body_h as u32, sankasi_toolkit::vibrancy::MATERIAL_BODY));
    }
    regions
}

pub fn run() {
    let mut window = match Window::new_with_size_limits(WindowConfig { title: "Logs Viewer - Sankasi OS".into(), width: SIZE.0, height: SIZE.1, app_id: "sankasi-logs-viewer".into() }, MIN_SIZE, (0, 0)) {
        Ok(w) => w,
        Err(e) => {
            eprintln!("sankasi-logs-viewer: no window: {e}");
            std::process::exit(1);
        }
    };
    let mut ui = LogsUi::new(LogsModel::system());
    let start = Instant::now();
    let mut fonts = Fonts::new();
    let mut scale = window.scale_f();
    let (mut lw, mut lh) = SIZE;
    let mut renderer = Renderer::new_scaled_f(lw, lh, scale);
    let mut glass_white = Renderer::new(1, 1);
    let mut a11y = sankasi_a11y::provider::Lazy::new("sankasi-logs-viewer");
    let mut pointer = (0i32, 0i32);
    loop {
        let theme = sankasi_ui::theme::current_theme();
        ui.reduce_motion = theme.reduce_motion;
        ui.size = (lw, lh);
        // BL4416: the window is glass: the one toolkit helper draws it twice (root black, white) and presents the alpha frame
        if !sankasi_toolkit::vibrancy::present_glass(&mut window, &mut renderer, &mut glass_white, &theme, |b, t| ui.draw(b, t, &mut fonts)) {
            ui.draw(&mut renderer, &theme, &mut fonts);
            window.present(renderer.pixels());
        }
        // BL5171 (owner/card-glass-adopt-tools): declare the log entries container as a
        // frosted card region (material 4) AFTER present_glass. The pure function
        // card_regions() computes the geometry so it can be unit-tested.
        let regions = card_regions(lw, lh);
        if !regions.is_empty() && sankasi_toolkit::vibrancy::glass_wanted(window.vibrancy_supported(), &theme) {
            window.set_vibrancy(&regions);
        } else {
            window.set_vibrancy(&[]);
        }
        a11y.publish(&ui.a11y_tree());
        let wait_fds: Vec<std::os::fd::RawFd> = vec![a11y.wake_fd()].into_iter().filter(|fd| *fd >= 0).collect();
        // a read in flight or a motion running wakes every frame; an open list too
        let wake = if ui.dd.is_some() { 16 } else { ui.next_wake_ms().min(1000) as i32 };
        let events = window.wait_events_or_fds(&wait_fds, wake);
        ui.tick(start.elapsed().as_millis() as u64 + 1);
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
                WindowEvent::PointerButton { button, pressed: true } => ui.press(pointer.0, pointer.1, *button),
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
        // BL4448: Copy message and Ctrl+C put the text on the clipboard
        if let Some(text) = ui.want_copy.take() {
            window.set_clipboard_text(&text);
        }
        if window.is_closed() {
            return;
        }
    }
}
