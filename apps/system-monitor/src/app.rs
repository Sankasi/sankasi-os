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
    let mut window = match Window::new_with_size_limits(WindowConfig { title: "System Monitor \u{2014} Sankasi OS".into(), width: SIZE.0, height: SIZE.1, app_id: "sankasi-system-monitor".into() }, (640, 420), (0, 0)) {
        Ok(w) => w,
        Err(e) => {
            eprintln!("sankasi-system-monitor: no window: {e}");
            std::process::exit(1);
        }
    };
    let mon = Monitor::new(Box::new(ProcReader::new("/proc")), Box::new(SysfsBattery::system()));
    let mut ui = MonitorUi::new(mon);
    let start = Instant::now();
    let mut theme = sankasi_ui::theme::current_theme();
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
