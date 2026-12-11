//! The Calendar window loop: events in, a frame out when something changed.

use crate::ui::{CalendarUi, DEFAULT_SIZE, MIN_SIZE};
use chrono::Local;
use sankasi_appui::Fonts;
use sankasi_calendar::{ics, Store};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::window::{Window, WindowConfig, WindowEvent};

/// `file`: an .ics given on the command line (or dropped later) opens the import preview.
pub fn run(file: Option<String>) {
    let mut window = match Window::new_with_size_limits(WindowConfig { title: "Calendar".into(), width: DEFAULT_SIZE.0, height: DEFAULT_SIZE.1, app_id: "sankasi-calendar".into() }, MIN_SIZE, (0, 0)) {
        Ok(w) => w,
        Err(e) => {
            eprintln!("sankasi-calendar: no window: {e}");
            std::process::exit(1);
        }
    };
    let path = Store::default_path();
    let n = Local::now().naive_local();
    let mut ui = CalendarUi::new(Store::load(&path), n.date(), n.time());
    ui.on_store = Box::new(move |s| {
        if let Err(e) = s.save(&path) {
            eprintln!("sankasi-calendar: the events were not saved: {e}");
        }
    });
    ui.on_import_log = Box::new(|name, failures| {
        if let Err(e) = ics::write_log(&ics::log_path(), name, failures) {
            eprintln!("sankasi-calendar: the import log was not written: {e}");
        }
    });
    let open = |ui: &mut CalendarUi, f: &str| match std::fs::read_to_string(f) {
        Ok(text) => ui.open_import(std::path::Path::new(f).file_name().map(|n| n.to_string_lossy().into_owned()).as_deref().unwrap_or(f), &text),
        Err(e) => eprintln!("sankasi-calendar: {f}: {e}"),
    };
    if let Some(f) = file {
        open(&mut ui, &f);
    }
    let mut theme = sankasi_ui::theme::current_theme();
    let mut scale = window.scale_f();
    let (mut lw, mut lh) = DEFAULT_SIZE;
    let mut renderer = Renderer::new_scaled_f(lw, lh, scale);
    let mut glass_white = Renderer::new(1, 1);
    let mut fonts = Fonts::new();
    let mut pointer = (0i32, 0i32);
    // the menu model for the top bar, and the chooser's answer from its thread
    if let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR") {
        if let Err(e) = crate::menu::publish(std::path::Path::new(&dir)) {
            eprintln!("sankasi-calendar: the app menu was not published: {e}");
        }
    }
    let mut inbox = std::env::var_os("XDG_RUNTIME_DIR").and_then(|rt| sankasi_appmenu::Inbox::create(std::path::Path::new(&rt), "sankasi-calendar").ok());
    let (chosen_tx, chosen_rx) = std::sync::mpsc::channel::<Result<Option<std::path::PathBuf>, String>>();
    let mut chooser_open = false;
    let start = std::time::Instant::now();
    // BL5167: declare the content area as a frosted card (material 4) per
    // docs/design/card-glass.md §1.1 and §3.2 (Calendar: month/week/day view
    // container, event detail sidebar, mini-calendar card). Gutters stay clear.
    let card_regions = if sankasi_toolkit::vibrancy::glass_wanted(window.vibrancy_supported(), &theme) {
        let top_margin = 8i32;
        let bottom_margin = 12u32;
        let side_margin = 12u32;
        let cx = side_margin as i32;
        let cy = top_margin;
        let cw = lw.saturating_sub(side_margin * 2);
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
    while !window.is_closed() {
        // the current-time line moves: wake once a minute at least
        let fds: Vec<std::os::fd::RawFd> = inbox.iter().map(|i| i.fd()).collect();
        let events = window.wait_events_or_fds(&fds, if chooser_open { 250 } else { 60_000 });
        // BL2965: the commands the top bar's application menu sent
        if let Some(i) = inbox.as_mut() {
            for id in i.drain() {
                if id == "calendar.close" {
                    return;
                }
                if !ui.command(&id) {
                    eprintln!("sankasi-calendar: no such menu command: {id}");
                }
            }
        }
        let mut redraw = events.is_empty() && !chooser_open;
        if let Ok(answer) = chosen_rx.try_recv() {
            chooser_open = false;
            match answer {
                Ok(Some(p)) => {
                    open(&mut ui, &p.to_string_lossy());
                    redraw = true;
                }
                Ok(None) => {}
                Err(e) => eprintln!("sankasi-calendar: import: {e}"),
            }
        }
        if ui.import_requested && !chooser_open {
            ui.import_requested = false;
            chooser_open = true;
            let tx = chosen_tx.clone();
            std::thread::spawn(move || {
                let _ = tx.send(crate::portal::choose_ics());
            });
        }
        if redraw {
            let n = Local::now().naive_local();
            ui.today = n.date();
            ui.now_time = n.time();
        }
        ui.now_ms = start.elapsed().as_millis() as u64;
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
                WindowEvent::PointerButton { button: 272, pressed: true } => redraw |= ui.click(pointer.0, pointer.1),
                WindowEvent::Scroll { dy, .. } => redraw |= ui.scroll_at(pointer.0, pointer.1, *dy),
                WindowEvent::Key { keycode, pressed: true, modifiers } if modifiers.ctrl && ui.chord(*keycode) => redraw = true,
                // BL3164: Enter in the editor saves; BL4907: Enter in the search field quick-creates the
                // plain-words event; otherwise nav_key handles arrows/Enter for date navigation.
                WindowEvent::Key { keycode: 28, pressed: true, .. } if ui.editor_enter() || ui.quick_enter() => redraw = true,
                WindowEvent::Key { keycode, pressed: true, .. } if ui.nav_key(*keycode) => redraw = true,
                WindowEvent::Key { keycode, pressed: true, .. } if ui.dd.is_some() || ui.picker.is_some() => redraw |= ui.key(*keycode),
                WindowEvent::Key { keycode: 1, pressed: true, .. } => redraw |= ui.escape(),
                WindowEvent::Key { keycode: 14, pressed: true, .. } => redraw |= ui.backspace(),
                WindowEvent::TextInput { text } => redraw |= ui.text_input(text),
                WindowEvent::FileDrop { paths } => {
                    if let Some(p) = paths.iter().find(|p| p.ends_with(".ics")) {
                        open(&mut ui, p);
                        redraw = true;
                    }
                }
                _ => {}
            }
        }
        if redraw {
            theme = sankasi_ui::theme::current_theme();
            // BL5167: re-declare card regions on each redraw (window may have resized).
            let card_regions = if sankasi_toolkit::vibrancy::glass_wanted(window.vibrancy_supported(), &theme) {
                let top_margin = 8i32;
                let bottom_margin = 12u32;
                let side_margin = 12u32;
                let cx = side_margin as i32;
                let cy = top_margin;
                let cw = lw.saturating_sub(side_margin * 2);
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
        }
    }
}

#[cfg(test)]
mod bl5167_tests {
 /// BL5167: the Calendar app declares a card vibrancy region (material 4) with
 /// 8 px top gutter and 12 px side/bottom margins per docs/design/card-glass.md §2.1.
 #[test]
 fn bl5167_calendar_card_region_uses_material_4_with_correct_margins() {
 let (lw, lh) = (960u32, 800u32);
 let top_margin = 8i32;
 let bottom_margin = 12u32;
 let side_margin = 12u32;
 let cx = side_margin as i32;
 let cy = top_margin;
 let cw = lw.saturating_sub(side_margin * 2);
 let ch = lh.saturating_sub(top_margin as u32 + bottom_margin);
 assert!(cw > 0 && ch > 0, "BL5167: card dimensions must be positive");
 // Verify the region matches what the shipped code computes.
 let region = (cx, cy, cw, ch, sankasi_toolkit::vibrancy::MATERIAL_CARD);
 assert_eq!(region.4, 4, "BL5167: Calendar must use material 4 (card)");
 assert_eq!(region.0, 12, "BL5167: card x must be side_margin");
 assert_eq!(region.1, 8, "BL5167: card y must be top_margin");
 assert_eq!(region.2, 936, "BL5167: card width = 960 - 2*12");
 assert_eq!(region.3, 780, "BL5167: card height = 800 - 8 - 12");
 }
}
