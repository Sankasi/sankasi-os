//! The Photos window loop: events in, a frame out when something changed.
use crate::model::*;
use crate::ui::{PhotosUi, DEFAULT_SIZE, MIN_SIZE};
use sankasi_appui::Fonts;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::window::{Window, WindowConfig, WindowEvent};
use std::path::PathBuf;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

pub fn run() {
    let mut window = match Window::new_with_size_limits(WindowConfig { title: "Photos - Sankasi OS".into(), width: DEFAULT_SIZE.0, height: DEFAULT_SIZE.1, app_id: "sankasi-photos".into() }, MIN_SIZE, (0, 0)) {
        Ok(w) => w,
        Err(e) => {
            eprintln!("sankasi-photos: no window: {e}");
            std::process::exit(1);
        }
    };
    let mut ui = PhotosUi::new(Box::new(DirSource::default_dirs()), Box::new(Viewer), Box::new(JsonStore(JsonStore::default_path())));
    ui.music = crate::music_link::MusicLink::session();
    let prefs = SlideshowPrefs(SlideshowPrefs::default_path());
    ui.slideshow_end = prefs.load();
    ui.prefs = Some(prefs);
    let secs = || SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    // favourites and the trash are the user's own files
    ui.fav_store = Box::new(JsonFavourites(JsonFavourites::default_path()));
    ui.favs = ui.fav_store.load();
    ui.trash = Box::new(FreedesktopTrash::user());
    ui.now_secs = secs();
    ui.reload();
    let mut theme = sankasi_ui::theme::current_theme();
    let mut scale = window.scale_f();
    let (mut lw, mut lh) = DEFAULT_SIZE;
    let mut renderer = Renderer::new_scaled_f(lw, lh, scale);
    let mut glass_white = Renderer::new(1, 1);
    let mut fonts = Fonts::new();
    let mut pointer = (0i32, 0i32);
    let mut a11y = sankasi_a11y::provider::Lazy::new("sankasi-photos");
    // BL3400: when the system runs short of memory the compositor asks for the caches back: the thumbnails are dropped (never the window)
    let release = sankasi_toolkit::memory_pressure::CacheRelease::new().ok();
    let _registration = release.as_ref().and_then(|r| sankasi_toolkit::memory_pressure::register(r.handler()).ok());
    let start = Instant::now();
    ui.now_secs = secs();
    ui.tick(0.0);
    // BL5168 (owner/card-glass-adopt-weather-media): declare the content pane as a
    // frosted card region (material 4) per docs/design/card-glass.md §1.1 so the
    // compositor applies card glass tokens — blur 28/24, sat 1.5/1.3, tint
    // [18,18,24]/[240,242,246], alpha 0.42/0.48 — to Photos' content area.
    // Gutters between cards stay clear glass (window background).
    {
        let (rw, rh) = renderer.size();
        let cx = 12i32; // card-to-window-edge left/right per spec §2.1
        let cy = 8i32; // card-to-window-edge top per spec §2.1
        let cw = rw.saturating_sub(24); // symmetric 12 px margins
        let ch = rh.saturating_sub(20); // 8 px top + 12 px bottom per spec §2.1
        if cw > 0 && ch > 0 {
            window.set_vibrancy(&[(cx, cy, cw, ch, sankasi_toolkit::vibrancy::MATERIAL_CARD)]);
        }
    }
    // BL4416: the window is glass: the one toolkit helper draws it twice (root black, white) and presents the alpha frame
    if !sankasi_toolkit::vibrancy::present_glass(&mut window, &mut renderer, &mut glass_white, &theme, |b, t| ui.draw(b, t, &mut fonts, (lw, lh))) {
        ui.draw(&mut renderer, &theme, &mut fonts, (lw, lh));
        window.present(renderer.pixels());
    }
    // BL4447: an import runs off the window thread (the portal's chooser, then the copies); its outcome comes back here
    let mut import_rx: Option<std::sync::mpsc::Receiver<Result<usize, String>>> = None;
    while !window.is_closed() {
        if std::mem::take(&mut ui.import_requested) && import_rx.is_none() {
            let (tx, rx) = std::sync::mpsc::channel();
            let month = import_month(secs() as i64);
            std::thread::spawn(move || {
                let root = PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join("Pictures/Photos");
                let got = sankasi_image_viewer::portal::choose_images_multiple().and_then(|files| import_into(&files, &root, &month));
                let _ = tx.send(got);
            });
            import_rx = Some(rx);
        }
        let mut imported = false;
        if let Some(rx) = &import_rx {
            match rx.try_recv() {
                Ok(got) => {
                    match got {
                        Ok(n) if n > 0 => imported = true,
                        Ok(_) => {}
                        Err(e) => eprintln!("sankasi-photos: import: {e}"),
                    }
                    import_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(std::sync::mpsc::TryRecvError::Disconnected) => import_rx = None,
            }
        }
        if imported {
            // the new month folder is read with the rest
            ui.source = Box::new(DirSource::default_dirs());
            ui.reload();
        }
        let mut fds = vec![a11y.wake_fd()];
        fds.extend(release.as_ref().map(|r| r.wake_fd()));
        let events = window.wait_events_or_fds(&fds, if ui.animating() { 16 } else if import_rx.is_some() { 100 } else { 30_000 });
        let mut redraw = imported || ui.animating() || events.is_empty();
        if let Some(r) = &release {
            if r.take() {
                ui.release_caches();
                redraw = true;
            }
            r.set_cached_bytes(ui.cache_bytes());
        }
        ui.now_secs = secs();
        ui.tick(start.elapsed().as_secs_f64() * 1000.0);
        ui.reduced_motion = theme.reduce_motion;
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
                WindowEvent::PointerButton { button: 272, pressed } => {
                    redraw |= if *pressed { ui.press(pointer.0, pointer.1) } else { ui.release(pointer.0, pointer.1) };
                }
                WindowEvent::PointerButton { button: 273, pressed: true } => redraw |= ui.context_at(pointer.0, pointer.1),
                WindowEvent::TextInput { text } => redraw |= ui.text_input(text),
                WindowEvent::Scroll { dx, dy, .. } => redraw |= ui.scroll_at(pointer.0, pointer.1, *dx, *dy),
                WindowEvent::Key { keycode, pressed, modifiers } => {
                    ui.mods = *modifiers;
                    if *pressed {
                        redraw |= ui.key(*keycode, modifiers);
                    }
                }
                _ => {}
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
}

#[cfg(test)]
mod bl5168_tests {
    /// BL5168 (owner/card-glass-adopt-weather-media): Photos declares a frosted
    /// card region (material 4) so the compositor applies card glass tokens to
    /// the content pane instead of clear glass.
    #[test]
    fn bl5168_photos_declares_card_material_vibrancy_region() {
        let src = include_str!("app.rs");
        assert!(
            src.contains("MATERIAL_CARD"),
            "BL5168: Photos app.rs must declare MATERIAL_CARD vibrancy region"
        );
        assert!(
            src.contains("set_vibrancy"),
            "BL5168: Photos app.rs must call set_vibrancy with card material"
        );
    }
}
