//! The Maps window loop: events in, a frame out when something changed (while the camera, a sheet, the pin, a download or a fade moves: every
//! 16 ms).
use crate::model::*;
use crate::ui::{MapsUi, DEFAULT_SIZE, MIN_SIZE};
use sankasi_appui::Fonts;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::window::{Window, WindowConfig, WindowEvent};
use std::time::Instant;

fn cache_dir() -> std::path::PathBuf {
    let base = std::env::var_os("XDG_CACHE_HOME").filter(|s| !s.is_empty()).map(std::path::PathBuf::from).unwrap_or_else(|| std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".cache"));
    base.join("sankasi").join("maps")
}

pub fn run() {
    let mut window = match Window::new_with_size_limits(WindowConfig { title: "Maps \u{2014} Sankasi OS".into(), width: DEFAULT_SIZE.0, height: DEFAULT_SIZE.1, app_id: "sankasi-maps".into() }, MIN_SIZE, (0, 0)) {
        Ok(w) => w,
        Err(e) => {
            eprintln!("sankasi-maps: no window: {e}");
            std::process::exit(1);
        }
    };
    let tiles = TileProvider::new(Box::new(FixtureSource::default()), Box::new(DiskCache::open(cache_dir().join("tiles"))), Box::new(SystemNetwork));
    let mut ui = MapsUi::new(tiles, Box::new(FixtureSearch::default()), Box::new(FixtureRouter), Box::new(XdgOpen));
    // BL3501: the tile source chosen before, kept on disk
    ui.persist = true;
    // BL4440: no invented map: without a map service the window says so, with a retry and the map source
    ui.honest = true;
    ui.load_provider(crate::provider::load_config(&crate::provider::config_path()));
    let mut theme = sankasi_ui::theme::current_theme();
    let mut scale = window.scale_f();
    let (mut lw, mut lh) = DEFAULT_SIZE;
    let mut renderer = Renderer::new_scaled_f(lw, lh, scale);
    let mut glass_white = Renderer::new(1, 1);
    let mut fonts = Fonts::new();
    let mut pointer = (0i32, 0i32);
    let mut a11y = sankasi_a11y::provider::Lazy::new("sankasi-maps");
    let start = Instant::now();
    ui.tick(0.0);
    // BL4416: the window is glass: the one toolkit helper draws it twice (root black, white) and presents the alpha frame
    if !sankasi_toolkit::vibrancy::present_glass(&mut window, &mut renderer, &mut glass_white, &theme, |b, t| ui.draw(b, t, &mut fonts, (lw, lh))) {
        ui.draw(&mut renderer, &theme, &mut fonts, (lw, lh));
        window.present(renderer.pixels());
    }
    while !window.is_closed() {
        let busy = ui.animating() || ui.offline.regions.iter().any(|r| matches!(r.state, RegionState::Downloading { .. }));
        let events = window.wait_events_or_fds(&[a11y.wake_fd()], if busy { 16 } else if !ui.online() { 2000 } else { 10_000 });
        let mut redraw = busy || events.is_empty();
        ui.tick(start.elapsed().as_secs_f64() * 1000.0);
        ui.reduced_motion = theme.reduce_motion;
        if ui.step_offline(8) {
            redraw = true;
        }
        for req in a11y.take_requests() {
            if let sankasi_a11y::provider::Request::Activate(k) = req {
                redraw |= ui.activate(&k);
            }
        }
        for ev in &events {
            match ev {
                WindowEvent::RedrawNeeded => redraw = true,
                WindowEvent::Resized { width, height } => {
                    lw = (*width).max(1);
                    lh = (*height).max(1);
                    scale = window.scale_f();
                    renderer.rescale_f(lw, lh, scale);
                    redraw = true;
                }
                WindowEvent::Closed => return,
                WindowEvent::PointerMotion { x, y } => {
                    pointer = (*x as i32, *y as i32);
                    redraw |= ui.hover_at(pointer.0, pointer.1);
                }
                WindowEvent::PointerLeave => redraw |= ui.hover_at(-1, -1),
                WindowEvent::PointerButton { button: 272, pressed: true } => redraw |= ui.press(pointer.0, pointer.1),
                WindowEvent::PointerButton { button: 272, pressed: false } => redraw |= ui.release(pointer.0, pointer.1),
                WindowEvent::Scroll { dy, .. } => redraw |= ui.scroll_at(pointer.0, pointer.1, *dy),
                WindowEvent::TextInput { text } => redraw |= ui.text_input(text),
                WindowEvent::Key { keycode, pressed: true, modifiers } => redraw |= ui.key(*keycode, modifiers),
                _ => {}
            }
        }
        if redraw || ui.loading {
            theme = sankasi_ui::theme::current_theme();
            // BL4416: the window is glass: the one toolkit helper draws it twice (root black, white) and presents the alpha frame
            if !sankasi_toolkit::vibrancy::present_glass(&mut window, &mut renderer, &mut glass_white, &theme, |b, t| ui.draw(b, t, &mut fonts, (lw, lh))) {
                ui.draw(&mut renderer, &theme, &mut fonts, (lw, lh));
                window.present(renderer.pixels());
            }
            a11y.publish(&ui.tree());
        }
    }
}
