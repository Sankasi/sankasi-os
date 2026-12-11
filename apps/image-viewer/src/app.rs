//! The Image Viewer window loop: events in, a frame out when something changed; pictures are decoded on a thread, and the neighbours of the
//! shown one are decoded ahead so a swipe or an arrow shows the next picture at once.

use crate::ui::{decode, Decoded, Load, ViewerUi, DEFAULT_SIZE};
use sankasi_appui::{Fonts, Rect};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::window::{Window, WindowConfig, WindowEvent};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc;
use std::sync::Arc;
use std::time::Instant;

type Answer = (PathBuf, Result<Arc<Decoded>, String>);

/// `file`: the picture to open; `origin`: the thumbnail's rectangle it was opened from (the zoom animation starts there).
/// BL3012: `parent_handle`: xdg-foreign handle of the launching app; when set, closing the viewer
/// returns focus to that app with the same thumbnail selected.
pub fn run(file: Option<PathBuf>, origin: Option<Rect>, parent_handle: Option<String>) {
    let mut window = match Window::new_with_size_limits(WindowConfig { title: "Image Viewer - Sankasi OS".into(), width: DEFAULT_SIZE.0, height: DEFAULT_SIZE.1, app_id: "sankasi-image-viewer".into() }, (480, 360), (0, 0)) {
        Ok(w) => w,
        Err(e) => {
            eprintln!("sankasi-image-viewer: no window: {e}");
            std::process::exit(1);
        }
    };
    // BL3012: set parent for focus return on close.
    if let Some(ref handle) = parent_handle {
        window.set_parent(handle);
    }
    let mut theme = sankasi_ui::theme::current_theme();
    let mut ui = ViewerUi::new(window.scale_f() as f64);
    ui.reduce_motion = theme.reduce_motion;
    // the decoder thread
    let (req_tx, req_rx) = mpsc::channel::<PathBuf>();
    let (ans_tx, ans_rx) = mpsc::channel::<Answer>();
    std::thread::spawn(move || {
        while let Ok(p) = req_rx.recv() {
            let r = decode(&p);
            if ans_tx.send((p, r)).is_err() {
                break;
            }
        }
    });
    let (open_tx, open_rx) = mpsc::channel::<Option<PathBuf>>();
    // BL3013: import progress updates from the background import thread.
    let (import_tx, import_rx) = mpsc::channel::<sankasi_image_viewer::ImportProgress>();
    let mut chooser_open = false;
    // BL3018: print portal channel — runs off the window thread like the file chooser.
    let (print_tx, print_rx) = mpsc::channel::<()>();
    let mut printing = false;
    let mut import_running = false;
    let mut cache: HashMap<PathBuf, Result<Arc<Decoded>, String>> = HashMap::new();
    let mut asked: std::collections::HashSet<PathBuf> = std::collections::HashSet::new();
    let start = Instant::now();
    let mut a11y = sankasi_a11y::provider::Lazy::new("sankasi-image-viewer");
    let now = |s: &Instant| s.elapsed().as_millis() as u64;
    if let Some(f) = file {
        ui.open(&f, origin, now(&start));
    }
    let mut scale = window.scale_f();
    let (mut lw, mut lh) = DEFAULT_SIZE;
    let mut renderer = Renderer::new_scaled_f(lw, lh, scale);
    let mut glass_white = Renderer::new(1, 1);
    let mut fonts = Fonts::new();
    let mut pointer = (0i32, 0i32);
    // BL3187: drag-arm state — press position and serial for initiating a file drag from the canvas.
    let mut drag_arm: Option<((i32, i32), u32)> = None;
    let mut was_waiting = true;
    loop {
        // what ui asked for: pictures to decode (from the cache at once when they are there), and the file chooser
        for p in std::mem::take(&mut ui.requests) {
            match cache.get(&p) {
                Some(r) => ui.loaded(&p, r.clone()),
                None => {
                    if asked.insert(p.clone()) {
                        let _ = req_tx.send(p);
                    }
                }
            }
        }
        if std::mem::take(&mut ui.want_open) && !chooser_open {
            chooser_open = true;
            let tx = open_tx.clone();
            std::thread::spawn(move || {
                let _ = tx.send(crate::portal::choose_image().unwrap_or_else(|e| {
                    eprintln!("sankasi-image-viewer: {e}");
                    None
                }));
            });
        }
        // BL3017: copy current image to clipboard as image/png at native resolution.
        if std::mem::take(&mut ui.want_copy) {
            if let Some(img) = &ui.image {
                if let Ok(png) = crate::ui::encode_png_native(img) {
                    window.set_clipboard_image(&png);
                }
            }
        }
        // BL3018: spawn the print portal call when Ctrl+P was pressed and an image is loaded.
        if std::mem::take(&mut ui.want_print) && !printing {
            if let Some(img) = &ui.image {
                printing = true;
                let path = img.path.clone();
                let title = img.name.clone();
                let tx = print_tx.clone();
                std::thread::spawn(move || {
                    match crate::portal::print_image(&path, &title) {
                        Ok(_) => {}
                        Err(e) => eprintln!("sankasi-image-viewer: print: {e}"),
                    }
                    let _ = tx.send(());
                });
            }
        }
        // BL3013: import button opens the multi-file portal and runs deduped import off-thread.
        if std::mem::take(&mut ui.want_import) && !import_running {
            import_running = true;
            let tx = import_tx.clone();
            std::thread::spawn(move || {
                match crate::portal::choose_images_multiple() {
                    Ok(files) if !files.is_empty() => {
                        let progress = sankasi_image_viewer::import_files_with_dedup(&files);
                        let _ = tx.send(progress);
                    }
                    Ok(_) => {} // cancelled
                    Err(e) => eprintln!("sankasi-image-viewer import: {e}"),
                }
            });
        }
        while let Ok(progress) = import_rx.try_recv() {
            if progress.is_complete() {
                import_running = false;
            }
            ui.import_progress = Some(progress);
        }
        while let Ok((p, r)) = ans_rx.try_recv() {
            asked.remove(&p);
            if cache.len() > 6 {
                cache.clear();
            }
            cache.insert(p.clone(), r.clone());
            ui.loaded(&p, r);
            // the neighbours of what is shown are decoded ahead
            if ui.load == Load::Ready {
                let i = ui.photo.current_index;
                for j in [i.wrapping_sub(1), i + 1] {
                    if let Some(n) = ui.files.get(j) {
                        if !cache.contains_key(n) && asked.insert(n.clone()) {
                            let _ = req_tx.send(n.clone());
                        }
                    }
                }
            }
        }
        if let Ok(choice) = open_rx.try_recv() {
            chooser_open = false;
            if let Some(f) = choice {
                ui.open(&f, None, now(&start));
            }
        }
        // BL3018: the print portal call finished.
        if print_rx.try_recv().is_ok() {
            printing = false;
        }
        theme = sankasi_ui::theme::current_theme();
        ui.reduce_motion = theme.reduce_motion;
        let n = now(&start);
        if !was_waiting {
            // asleep until now: what moved is not animation time
            ui.sync_clock(n);
        }
        ui.tick(n);
        // BL3015: update the window title when the unsaved indicator changes.
        if ui.title_dirty {
            window.set_title(&ui.window_title());
            ui.title_dirty = false;
        }
        ui.dpi = window.scale_f() as f64;
        // BL5170: per docs/design/card-glass.md §3.2, the Image Viewer's image
        // viewport is window_canvas (not a card). Only the info panel (when
        // visible) is a frosted card. The info panel slides in from the right
        // edge with width INFO_PANEL_WIDTH_PX (240 px). When hidden, no card
        // regions are declared and the window uses plain glass presentation.
        let pw = ui.panel_w();
        let card_regions = if pw > 0 && sankasi_toolkit::vibrancy::glass_wanted(window.vibrancy_supported(), &theme) {
            // Info panel card: right-aligned, full height minus margins.
            let top_margin = 8i32;
            let bottom_margin = 12u32;
            let cx = lw as i32 - pw;
            let cy = top_margin;
            let cw = pw as u32;
            let ch = lh.saturating_sub(top_margin as u32 + bottom_margin);
            if cw > 0 && ch > 0 {
                vec![(cx, cy, cw, ch, sankasi_toolkit::vibrancy::MATERIAL_CARD)]
            } else {
                vec![]
            }
        } else {
            vec![]
        };
        if !card_regions.is_empty() {
            window.set_vibrancy(&card_regions);
            let argb = sankasi_toolkit::vibrancy::glass_argb(&mut renderer, &mut glass_white, &theme, |b, t| ui.draw(b, t, &mut fonts, (lw, lh)));
            window.present_argb(&argb);
        } else if !sankasi_toolkit::vibrancy::present_glass(&mut window, &mut renderer, &mut glass_white, &theme, |b, t| ui.draw(b, t, &mut fonts, (lw, lh))) {
            ui.draw(&mut renderer, &theme, &mut fonts, (lw, lh));
            window.present(renderer.pixels());
        }
        let waiting = ui.animating() || ui.load == Load::Loading || chooser_open || printing || !asked.is_empty();
        was_waiting = waiting;
        // BL3282: the controls for assistive technology
        a11y.publish(&ui.a11y_tree());
        let wait_fds: Vec<std::os::fd::RawFd> = vec![a11y.wake_fd()].into_iter().filter(|fd| *fd >= 0).collect();
        let events = window.wait_events_or_fds(&wait_fds, if waiting { 16 } else { 60_000 });
        for req in a11y.take_requests() {
            ui.a11y_request(req, start.elapsed().as_millis() as u64);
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
                    // BL3187: if a drag is armed and the pointer moved beyond threshold on the canvas,
                    // initiate a Wayland file drag with text/uri-list for the current image.
                    if let Some((from, serial)) = drag_arm.take() {
                        let dx = (pointer.0 - from.0).abs();
                        let dy = (pointer.1 - from.1).abs();
                        if dx > 8 || dy > 8 {
                            if let Some(path) = ui.files.get(ui.photo.current_index) {
                                if let Ok(uri) = url::Url::from_file_path(path) {
                                    let mut payload = uri.to_string();
                                    payload.push_str("\r\n");
                                    let _ = window.start_drag(&["text/uri-list"], serial, payload.as_bytes());
                                }
                            }
                        } else {
                            drag_arm = Some((from, serial));
                        }
                    }
                }
                WindowEvent::PointerLeave => {
                    ui.leave();
                    drag_arm = None;
                }
                WindowEvent::PointerButton { button: 272, pressed: true } => {
                    ui.press(pointer.0, pointer.1);
                    // BL3187: arm a potential file drag when pressing on the canvas (not a control).
                    if ui.hits.at(pointer.0, pointer.1).is_none() && ui.files.get(ui.photo.current_index).is_some() {
                        drag_arm = Some((pointer, window.last_button_serial()));
                    }
                }
                WindowEvent::PointerButton { button: 272, pressed: false } => {
                    ui.release(pointer.0, pointer.1, now(&start));
                }
                WindowEvent::Scroll { dx, dy } => {
                    ui.scroll(*dx, *dy);
                }
                WindowEvent::Key { keycode, pressed: true, modifiers } => {
                    ui.key(*keycode, modifiers.ctrl, modifiers.shift, now(&start));
                }
                WindowEvent::FileDrop { paths } => {
                    if let Some(p) = paths.first() {
                        ui.open(std::path::Path::new(p), None, now(&start));
                    }
                }
                _ => {}
            }
        }
        if window.is_closed() {
            return;
        }
    }
}

#[cfg(test)]
mod bl5170_tests {
    /// BL5170: per docs/design/card-glass.md §3.2, the Image Viewer's viewport
    /// is window_canvas (not a card). Only the info panel (240 px, right-aligned)
    /// is a frosted card. The card_regions construction must contain MATERIAL_CARD
    /// and set_vibrancy must be called with those regions before glass_argb/
    /// present_glass in the shipped event loop.
    #[test]
    fn bl5170_info_panel_declares_card_material_in_event_loop() {
        let src = include_str!("app.rs");
        // Scope to the event loop body where card_regions is built and
        // set_vibrancy is called. The card region tuple must contain MATERIAL_CARD.
        let card_regions_pos = src.find("let card_regions = if pw > 0")
            .expect("BL5170: card_regions construction must exist in app.rs");
        let set_vib_pos = src[card_regions_pos..].find("set_vibrancy(&card_regions)")
            .map(|i| card_regions_pos + i)
            .expect("BL5170: set_vibrancy(&card_regions) must follow card_regions construction");
        // Verify MATERIAL_CARD appears in the card_regions construction block
        // (between card_regions assignment and set_vibrancy call).
        let block = &src[card_regions_pos..set_vib_pos];
        assert!(block.contains("MATERIAL_CARD"),
            "BL5170: card_regions must contain MATERIAL_CARD for info panel");
        // Verify glass_argb or present_glass follows set_vibrancy in the same branch.
        let after_vib = &src[set_vib_pos..];
        let glass_after = after_vib.find("glass_argb(")
            .or_else(|| after_vib.find("present_glass("));
        assert!(glass_after.is_some(),
            "BL5170: glass_argb or present_glass must follow set_vibrancy in shipped path");
    }
}
