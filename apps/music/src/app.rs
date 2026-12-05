//! The Music window loop: events in, a frame out when something changed. A thread scans the library and watches it; the window serves
//! the MPRIS2 object itself, so the media keys, `playerctl` and this window all drive the same player.

use crate::ui::{Lib, MusicUi, DEFAULT_SIZE, MIN_SIZE};
use sankasi_appui::Fonts;
use sankasi_music::bridge::Bridge;
use sankasi_music::engine::Engine;
use sankasi_music::keys::Player;
use sankasi_music::library::{Library, Progress, Watcher};
use sankasi_music::mpris::Mpris;
use sankasi_music::queue::{queue_path, Queue};
use sankasi_music::Track;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::window::{Window, WindowConfig, WindowEvent};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

enum Msg {
    Progress(Progress),
    Tracks(Vec<Track>),
}

/// Scan `dir`, then keep it current from inotify. Messages go to the window loop.
fn start_library(dir: std::path::PathBuf) -> Receiver<Msg> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let mut lib = Library::new(&dir);
        let t = tx.clone();
        lib.scan(move |p| {
            let _ = t.send(Msg::Progress(p));
        });
        let _ = tx.send(Msg::Tracks(lib.tracks().into_iter().cloned().collect()));
        let Ok(watcher) = Watcher::start(&dir) else { return };
        loop {
            std::thread::sleep(Duration::from_millis(500));
            if watcher.apply(&mut lib) > 0 && tx.send(Msg::Tracks(lib.tracks().into_iter().cloned().collect())).is_err() {
                return;
            }
        }
    });
    rx
}

pub fn run(dir: std::path::PathBuf, address: Option<String>) {
    let mut window = match Window::new_with_size_limits(WindowConfig { title: "Music".into(), width: DEFAULT_SIZE.0, height: DEFAULT_SIZE.1, app_id: "sankasi-music".into() }, MIN_SIZE, (0, 0)) {
        Ok(w) => w,
        Err(e) => {
            eprintln!("sankasi-music: no window: {e}");
            std::process::exit(1);
        }
    };
    let qpath = queue_path(&crate::service::state_home());
    let mpris = Arc::new(Mutex::new(Mpris::new(Player::new(Queue::load(&qpath)))));
    // the MPRIS object: when another instance (the --service one) owns the name the window still works, it just is not on the bus
    let _service = match sankasi_music::dbus::Service::start(mpris.clone(), address.as_deref()) {
        Ok(s) => Some(s),
        Err(e) => {
            eprintln!("sankasi-music: the media controls are not on the bus: {e}");
            None
        }
    };
    // the audio: what the model says (play, pause, seek, volume, the queue) reaches the engine here, and its position and the end of a track come back
    let mut bridge = Bridge::new(Engine::start_default());
    let mut ui = MusicUi::new(mpris.clone());
    ui.lib = Lib::Scanning(Progress { done: 0, total: 0, percent: 0, eta_secs: None });
    let mut rx = start_library(dir.clone());
    let mut theme = sankasi_ui::theme::current_theme();
    let mut scale = window.scale_f();
    let (mut lw, mut lh) = DEFAULT_SIZE;
    let mut renderer = Renderer::new_scaled_f(lw, lh, scale);
    let mut glass_white = Renderer::new(1, 1);
    let mut fonts = Fonts::new();
    let mut pointer = (0i32, 0i32);
    let (chosen_tx, chosen_rx) = channel::<Result<Option<std::path::PathBuf>, String>>();
    let mut chooser_open = false;
    let mut a11y = sankasi_a11y::provider::Lazy::new("sankasi-music");
    // BL3400: when the system runs short of memory the compositor asks for the caches back: the covers are dropped (the music plays on)
    let release = sankasi_toolkit::memory_pressure::CacheRelease::new().ok();
    let _registration = release.as_ref().and_then(|r| sankasi_toolkit::memory_pressure::register(r.handler()).ok());
    let start = Instant::now();
    // BL4416: the window is glass: the one toolkit helper draws it twice (root black, white) and presents the alpha frame
    if !sankasi_toolkit::vibrancy::present_glass(&mut window, &mut renderer, &mut glass_white, &theme, |b, t| ui.draw(b, t, &mut fonts, (lw, lh))) {
        ui.draw(&mut renderer, &theme, &mut fonts, (lw, lh));
        window.present(renderer.pixels());
    }
    while !window.is_closed() {
        let playing = ui.status() == sankasi_music::keys::Status::Playing;
        let scanning = matches!(ui.lib, Lib::Scanning(_));
        // a frame every 16 ms while something moves; once a second while a track plays (the clock); else until an event
        let timeout = if ui.animating() { 16 } else if scanning || chooser_open { 100 } else if playing { 100 } else { 5000 };
        let mut wait_fds = vec![a11y.wake_fd()];
        wait_fds.extend(release.as_ref().map(|r| r.wake_fd()));
        wait_fds.retain(|fd| *fd >= 0);
        let events = window.wait_events_or_fds(&wait_fds, timeout);
        let mut redraw = events.is_empty() || ui.animating();
        if let Some(r) = &release {
            if r.take() {
                ui.release_caches();
                redraw = true;
            }
            r.set_cached_bytes(ui.cache_bytes());
        }
        {
            let mut m = mpris.lock().unwrap_or_else(|e| e.into_inner());
            if m.raise_requested {
                m.raise_requested = false;
            }
            if m.quit_requested {
                let _ = m.player.queue.save(&qpath);
                return;
            }
        }
        ui.reduce_motion = theme.reduce_motion;
        ui.tick(start.elapsed().as_millis() as u64);
        while let Ok(msg) = rx.try_recv() {
            match msg {
                Msg::Progress(p) => ui.lib = Lib::Scanning(p),
                Msg::Tracks(t) => {
                    ui.lib = Lib::Ready;
                    ui.set_tracks(t);
                }
            }
            redraw = true;
        }
        if let Ok(answer) = chosen_rx.try_recv() {
            chooser_open = false;
            match answer {
                Ok(Some(p)) => {
                    ui.lib = Lib::Scanning(Progress { done: 0, total: 0, percent: 0, eta_secs: None });
                    rx = start_library(p);
                    redraw = true;
                }
                Ok(None) => {}
                Err(e) => eprintln!("sankasi-music: add folder: {e}"),
            }
        }
        if ui.add_folder_requested && !chooser_open {
            ui.add_folder_requested = false;
            chooser_open = true;
            let tx = chosen_tx.clone();
            std::thread::spawn(move || {
                let _ = tx.send(crate::portal::choose_folder());
            });
        }
        for req in a11y.take_requests() {
            redraw |= ui.a11y_request(req);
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
                WindowEvent::Closed => {
                    let m = mpris.lock().unwrap_or_else(|e| e.into_inner());
                    let _ = m.player.queue.save(&qpath);
                    return;
                }
                WindowEvent::PointerMotion { x, y } => {
                    pointer = (*x as i32, *y as i32);
                    redraw |= ui.hover_at(pointer.0, pointer.1);
                }
                WindowEvent::PointerLeave => {
                    redraw |= ui.hover_at(-1, -1);
                }
                WindowEvent::PointerButton { button: 272, pressed: true } => redraw |= ui.press(pointer.0, pointer.1),
                WindowEvent::PointerButton { button: 272, pressed: false } => redraw |= ui.release(pointer.0, pointer.1),
                WindowEvent::Scroll { dy, .. } => redraw |= ui.scroll_at(pointer.0, pointer.1, *dy),
                WindowEvent::Key { keycode, pressed: true, modifiers } => redraw |= ui.key(*keycode, modifiers),
                _ => {}
            }
        }
        // what the events changed in the model goes to the engine; the engine's position and track ends come back
        {
            let mut m = mpris.lock().unwrap_or_else(|e| e.into_inner());
            bridge.sync(&mut m);
            if m.player.status == sankasi_music::keys::Status::Playing {
                redraw = true;
            }
        }
        if redraw {
            theme = sankasi_ui::theme::current_theme();
            // BL4416: the window is glass: the one toolkit helper draws it twice (root black, white) and presents the alpha frame
            if !sankasi_toolkit::vibrancy::present_glass(&mut window, &mut renderer, &mut glass_white, &theme, |b, t| ui.draw(b, t, &mut fonts, (lw, lh))) {
                ui.draw(&mut renderer, &theme, &mut fonts, (lw, lh));
                window.present(renderer.pixels());
            }
            a11y.publish(&ui.tree());
        }
    }
    let m = mpris.lock().unwrap_or_else(|e| e.into_inner());
    let _ = m.player.queue.save(&qpath);
}
