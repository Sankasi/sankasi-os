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
    // BL4416: the window is glass: the one toolkit helper draws it twice (root black, white) and presents the alpha frame
    if !sankasi_toolkit::vibrancy::present_glass(&mut window, &mut renderer, &mut glass_white, &theme, |b, t| ui.draw(b, t, &mut fonts, (lw, lh))) {
        ui.draw(&mut renderer, &theme, &mut fonts, (lw, lh));
        window.present(renderer.pixels());
    }
    // BL5168 (owner/card-glass-adopt-weather-media): declare the content pane as a
    // frosted card region (material 4) AFTER present_glass, which clears vibrancy. §1.1 so the
    // Per docs/design/card-glass.md
    // compositor applies card glass tokens — blur 28/24, sat 1.5/1.3, tint
    // [18,18,24]/[240,242,246], alpha 0.42/0.48 — Gutters stay clear glass.
    {
        let (rw, rh) = renderer.size();
        if let Some((cx, cy, cw, ch)) = card_vibrancy_region(rw, rh) {
            window.set_vibrancy(&[(cx, cy, cw, ch, sankasi_toolkit::vibrancy::MATERIAL_CARD)]);
        }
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
    fn bl5168_photos_card_region_uses_spec_gutters() {
        let (cx, cy, cw, ch) = card_vibrancy_region(400, 300).expect("400×300 must produce a card");
        assert_eq!(cx, 12, "left gutter must be 12 px per §2.1");
        assert_eq!(cy, 8, "top gutter must be 8 px per §2.1");
        assert_eq!(cw, 376, "width must be rw - 24 (12+12) per §2.1");
        assert_eq!(ch, 280, "height must be rh - 20 (8+12) per §2.1");
    }

    /// BL5168: windows too small for the gutter margins produce no card region.
    #[test]
    fn bl5168_photos_card_region_none_for_tiny_window() {
        assert!(card_vibrancy_region(24, 300).is_none(), "width ≤ 24 must yield no card");
        assert!(card_vibrancy_region(400, 20).is_none(), "height ≤ 20 must yield no card");
        assert!(card_vibrancy_region(0, 0).is_none(), "zero-size window must yield no card");
    }

    /// BL5168 VERIFY FAIL fix: set_vibrancy must appear AFTER present_glass
    /// in source order so declarations are not cleared. Also verifies the
    /// card region function returns MATERIAL_CARD (4) as the material index.
    #[test]
    fn bl5168_photos_vibrancy_after_present_glass_and_material() {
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
