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
    let mut window = match Window::new_with_size_limits(WindowConfig { title: "Maps - Sankasi OS".into(), width: DEFAULT_SIZE.0, height: DEFAULT_SIZE.1, app_id: "sankasi-maps".into() }, MIN_SIZE, (0, 0)) {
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
    // BL9329 (pc5/maps-sidebar-glass): declare left sidebar rail as MATERIAL_SIDEBAR
    // so the compositor applies sidebar glass tokens (blur 30, sat 1.8, tint 0.40 dark,
    // rim_light 0.45) per depth-text-glass §4.5. The rail spans the search bar area
    // on the left side of the window. Also declare the sheet panel as MATERIAL_CARD.
    {
        let sh = crate::ui::sheet_height(lh as i32) as u32;
        // Left sidebar rail: search bar area (FIELD width + margins, top of window)
        let sidebar_w: u32 = 240 + 32; // FIELD.2 + 2*MARGIN
        let sidebar_h: u32 = 36 + 32;  // FIELD.3 + 2*MARGIN
        let mut regions: Vec<(i32, i32, u32, u32, u32)> = vec![
            (0, 0, sidebar_w, sidebar_h, sankasi_toolkit::vibrancy::MATERIAL_SIDEBAR),
        ];
        if sh > 0 && lw > 0 {
            regions.push((0, lh as i32 - sh as i32, lw, sh, sankasi_toolkit::vibrancy::MATERIAL_CARD));
        }
        window.set_vibrancy(&regions);
    }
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
            // BL5170: re-declare card region on every redraw (sheet height may change).
            {
                let sh = crate::ui::sheet_height(lh as i32) as u32;
                if sh > 0 && lw > 0 {
                    // BL9329: include sidebar rail region alongside sheet panel
                    let sidebar_w2: u32 = 240 + 32;
                    let sidebar_h2: u32 = 36 + 32;
                    let mut regions2: Vec<(i32, i32, u32, u32, u32)> = vec![
                        (0, 0, sidebar_w2, sidebar_h2, sankasi_toolkit::vibrancy::MATERIAL_SIDEBAR),
                    ];
                    regions2.push((0, lh as i32 - sh as i32, lw, sh, sankasi_toolkit::vibrancy::MATERIAL_CARD));
                    window.set_vibrancy(&regions2);
                } else {
                    window.set_vibrancy(&[]);
                }
            }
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
mod bl5170_tests {
    /// BL5170 (owner/card-glass-adopt-viewers): the Maps sheet panel declares a
    /// frosted card region (material 4) via set_vibrancy BEFORE present_glass in
    /// the shipped event loop, so the compositor applies card glass tokens on
    /// every frame — not just as a constant assertion.
    #[test]
    fn bl5170_maps_sheet_panel_declares_card_before_present_glass() {
        let src = include_str!("app.rs");
        // The event loop calls set_vibrancy with MATERIAL_CARD before present_glass.
        let set_vib_pos = src.find("set_vibrancy(&[")
            .or_else(|| src.find("set_vibrancy(&["))
            .expect("BL5170: set_vibrancy call must exist in app.rs");
        let present_pos = src.find("present_glass(")
            .expect("BL5170: present_glass call must exist in app.rs");
        assert!(set_vib_pos < present_pos,
            "BL5170: set_vibrancy must appear before present_glass in the shipped path");
        // Verify the set_vibrancy call uses MATERIAL_CARD, not another material.
        let vib_line_end = src[set_vib_pos..].find(')').map(|i| set_vib_pos + i).unwrap_or(src.len());
        let vib_call = &src[set_vib_pos..vib_line_end];
        assert!(vib_call.contains("MATERIAL_CARD"),
            "BL5170: set_vibrancy must declare MATERIAL_CARD, got: {}", vib_call);
    }
}
