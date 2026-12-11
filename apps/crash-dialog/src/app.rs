//! The crash dialog window loop. The window is 400 x 520 and transparent; the dialog is drawn centred in it at its own height.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use crate::model::{Dialog, Services};
use crate::ui::{CrashUi, WIN};
use sankasi_appui::Fonts;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::window::{Window, WindowConfig, WindowEvent};
use std::time::Instant;

pub struct Args {
    pub app: String,
    pub version: String,
    pub report: String,
    pub icon: Option<String>,
    /// the crash was in a background app: the dialog waits to be focused instead of taking focus
    pub background: bool,
    /// the crashed app's process id, to notice a restart is not tracked here; the launcher passes `--restarted-file`
    pub restarted_file: Option<String>,
}

pub fn parse(args: &[String]) -> Option<Args> {
    let get = |n: &str| args.iter().position(|a| a == n).and_then(|i| args.get(i + 1)).cloned();
    Some(Args { app: get("--app")?, version: get("--version").unwrap_or_default(), report: get("--report")?, icon: get("--icon"), background: args.iter().any(|a| a == "--background"), restarted_file: get("--restarted-file") })
}

pub fn run(a: Args) {
    let raw = std::fs::read_to_string(&a.report).unwrap_or_else(|e| {
        eprintln!("sankasi-crash-dialog: {}: {e}", a.report);
        std::process::exit(1)
    });
    let dlg = Dialog::new(&a.app, &a.version, raw, sankasi_crash_report::redact::Context::from_env(), Services::system());
    // BL2835: 480×320 px popover per depth-text-glass-rev1.md §2.1.
    let mut window = match Window::new_with_size_limits(WindowConfig { title: sankasi_crash_dialog::format_title(&a.app), width: WIN.0, height: WIN.1, app_id: "sankasi-crash-dialog".into() }, (WIN.0, WIN.1), (WIN.0, WIN.1)) {
        Ok(w) => w,
        Err(e) => {
            eprintln!("sankasi-crash-dialog: no window: {e}");
            std::process::exit(1);
        }
    };
    let start = Instant::now();
    let now = |s: &Instant| s.elapsed().as_millis() as u64 + 1;
    let mut ui = CrashUi::new(dlg, now(&start));
    ui.icon = a.icon.clone();
    let mut fonts = Fonts::new();
    let mut a11y = sankasi_a11y::provider::Lazy::new("sankasi-crash-dialog");
    let mut pointer = (0i32, 0i32);
    loop {
        let theme = sankasi_ui::theme::current_theme();
        ui.reduce_motion = theme.reduce_motion;
        ui.scale = window.scale_f();
        ui.tick(now(&start));
        let mut src = Renderer::new_scaled_f(crate::ui::WIDTH as u32, crate::ui::MAX_H as u32, ui.scale);
        // BL4410: the window's pointer reaches the renderer, so its toolkit controls hover
        window.lend_pointer(&mut src);
        ui.draw(&mut src, &theme, &mut fonts);
        // BL5172 (owner/card-glass-adopt-system-dialogs): declare the dialog body as a frosted
        // card region (material 4) per docs/design/card-glass.md §3.2 (Dialogs: dialog body card).
        {
            let margin_x = 12u32;
            let margin_top = 8u32;
            let margin_bottom = 12u32;
            let cw = (crate::ui::WIDTH as u32).saturating_sub(margin_x * 2);
            let ch = (crate::ui::MAX_H as u32).saturating_sub(margin_top + margin_bottom);
            // BL5172: declare card region only when dimensions are valid; do NOT
            // clear regions in the else branch — present_glass saves/restores
            // declared regions, and clearing here would wipe them on resize frames.
            if cw > 0 && ch > 0 {
                window.set_vibrancy(&[(margin_x as i32, margin_top as i32, cw, ch, sankasi_toolkit::vibrancy::MATERIAL_CARD)]);
            }
        }
        let argb = ui.compose(&src, &theme, &fonts);
        window.present_argb(&argb);
        if let Some(url) = ui.want_open.take() {
            let _ = std::process::Command::new("xdg-open").arg(url).stdin(std::process::Stdio::null()).spawn();
        }
        if let Some(text) = ui.want_copy.take() {
            window.set_clipboard_text(&text);
        }
        if ui.finished() {
            return;
        }
        a11y.publish(&ui.a11y_tree(ui.height(&fonts)));
        let wait_fds: Vec<std::os::fd::RawFd> = vec![a11y.wake_fd()].into_iter().filter(|fd| *fd >= 0).collect();
        let timeout = if ui.animating() { 16 } else { 500 };
        let events = window.wait_events_or_fds(&wait_fds, timeout);
        ui.tick(now(&start));
        for req in a11y.take_requests() {
            ui.a11y_request(req);
        }
        // the crashed app came back: the launcher drops this file
        if a.restarted_file.as_deref().is_some_and(|f| std::path::Path::new(f).exists()) {
            ui.app_restarted();
        }
        for ev in &events {
            match ev {
                WindowEvent::Closed => {
                    ui.dlg.dismiss();
                    ui.begin_close();
                }
                WindowEvent::PointerMotion { x, y } => {
                    pointer = (*x as i32, *y as i32);
                    ui.hover_at(&fonts, pointer.0, pointer.1);
                }
                WindowEvent::PointerLeave => ui.leave(),
                WindowEvent::PointerButton { button: 272, pressed: true } => ui.press(&fonts, pointer.0, pointer.1),
                WindowEvent::PointerButton { button: 272, pressed: false } => {
                    ui.release(&fonts, pointer.0, pointer.1);
                }
                WindowEvent::Scroll { dy, .. } => ui.scroll_by((*dy / 18.0).round() as i32),
                WindowEvent::Key { keycode, pressed: true, modifiers } => {
                    ui.key(*keycode, modifiers.ctrl, modifiers.shift);
                }
                _ => {}
            }
        }
        if window.is_closed() && !ui.finished() {
            ui.begin_close();
        }
    }
}
