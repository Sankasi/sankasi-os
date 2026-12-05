//! Read-only the test machine review scene: the real Store progress painter and toolkit selection motion.
//! No PackageKit, catalog download, installation, or system setting writes.
use sankasi_store::design::{progress_bar, ProgressAnim};
use sankasi_toolkit::{
    anim::{mix, HoverAnim},
    render::Renderer,
    text::{draw_text_top, FontCache},
    window::{Window, WindowConfig, WindowEvent},
};
use std::time::{Duration, Instant};

fn main() {
    let id = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "sankasi-motion-scene-a".into());
    let mut window = Window::new(WindowConfig {
        title: format!("Motion review — {id}"),
        app_id: id,
        width: 680,
        height: 360,
    })
    .expect("Wayland window");
    let (mut w, mut h) = (680, 360);
    let mut renderer = Renderer::new_scaled_f(w, h, window.scale_f());
    let mut render_size = (w, h, window.scale_f());
    let mut font = FontCache::new(15.0);
    let mut progress = ProgressAnim::default();
    let mut selection = HoverAnim::new();
    let start = Instant::now();
    while !window.is_closed() && start.elapsed() < Duration::from_secs(180) {
        for event in window.wait_events_or_fds(&[], 16) {
            match event {
                WindowEvent::Resized { width, height } => {
                    w = width.max(1);
                    h = height.max(1);
                }
                _ => {}
            }
        }
        let now = Instant::now();
        let theme = sankasi_ui::theme::current_theme();
        // Rapid retargets, then enough quiet time to inspect the exact endpoints.
        let phase = ((start.elapsed().as_millis() % 1600) / 65).min(5) as usize;
        let percent = [20, 85, 35, 95, 50, 100][phase];
        selection.set_reduce_motion(theme.reduce_motion);
        selection.set(Some([0, 1, 2, 0, 2, 1][phase]), now);
        progress.set(Some(percent), now, theme.reduce_motion);
        let size = (w, h, window.scale_f());
        if size != render_size {
            renderer.rescale_f(w, h, window.scale_f());
            render_size = size;
        }
        renderer.clear(theme.panel);
        draw_text_top(
            &mut renderer,
            &mut font,
            24,
            24,
            "Motion review: real progress and row painters",
            theme.fg,
        );
        draw_text_top(
            &mut renderer,
            &mut font,
            24,
            55,
            if theme.reduce_motion {
                "Reduced motion: on"
            } else {
                "Reduced motion: off"
            },
            theme.fg,
        );
        for i in 0..3 {
            let y = 92 + i as i32 * 42;
            let alpha = selection.level(i, now);
            renderer.fill_rect(
                24,
                y,
                w.saturating_sub(48),
                36,
                mix(theme.panel, theme.accent, alpha * 0.25),
            );
            draw_text_top(
                &mut renderer,
                &mut font,
                36,
                y + 8,
                &format!("Selection {}", i + 1),
                theme.fg,
            );
        }
        draw_text_top(
            &mut renderer,
            &mut font,
            24,
            235,
            &format!("Progress target: {percent}%"),
            theme.fg,
        );
        progress_bar(
            &mut renderer,
            &theme,
            24,
            270,
            w.saturating_sub(48) as i32,
            16,
            progress.value(now),
            start.elapsed().as_secs_f64() * 1000.,
            theme.reduce_motion,
        );
        draw_text_top(
            &mut renderer,
            &mut font,
            24,
            310,
            "Review fixture only — no packages are changed",
            theme.mut_,
        );
        window.present(renderer.pixels());
    }
}
