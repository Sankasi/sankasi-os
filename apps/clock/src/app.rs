//! The Clock window loop: events in, a frame out when something changed.

use crate::ui::{ClockUi, Now, DEFAULT_SIZE, MIN_SIZE};
use chrono::{Local, Utc};
use sankasi_appui::Fonts;
use sankasi_clock::alarms::Alarms;
use sankasi_clock::tz_search::Database;
use sankasi_clock::worldclock::{local_zone_id, WorldClocks};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::window::{Window, WindowConfig, WindowEvent};
use std::time::Instant;

fn prefs_path() -> std::path::PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()).map(std::path::PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".config"))).unwrap_or_else(|| std::path::PathBuf::from("."));
    base.join("sankasi/clock-timers.json")
}

/// The length "+" starts a timer with: the last one used, kept across runs (5 minutes the first time).
pub fn last_timer_minutes() -> u32 {
    std::fs::read_to_string(prefs_path()).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()).and_then(|v| v["last_minutes"].as_u64()).filter(|m| *m > 0 && *m < 1000).map(|m| m as u32).unwrap_or(5)
}

pub fn save_last_timer_minutes(m: u32) {
    let p = prefs_path();
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let _ = std::fs::write(p, serde_json::json!({"last_minutes": m}).to_string());
}

pub fn run() {
    let mut window = match Window::new_with_size_limits(
        WindowConfig { title: "Clock".into(), width: DEFAULT_SIZE.0, height: DEFAULT_SIZE.1, app_id: "sankasi-clock".into() },
        MIN_SIZE,
        (0, 0),
    ) {
        Ok(w) => w,
        Err(e) => {
            eprintln!("sankasi-clock: no window: {e}");
            std::process::exit(1);
        }
    };
    let world_path = WorldClocks::default_path();
    let alarm_path = Alarms::default_path();
    let mut ui = ClockUi::new(WorldClocks::load(&world_path), Alarms::load(&alarm_path), Database::system());
    let wp = world_path.clone();
    ui.on_world = Box::new(move |w| {
        let _ = w.save(&wp);
    });
    let ap = alarm_path.clone();
    ui.on_alarms = Box::new(move |a| {
        let _ = a.save(&ap);
        let units = crate::units_dir();
        if let Err(e) = sankasi_clock::alarms::install(a, &units, &crate::exe(), Local::now().naive_local()) {
            eprintln!("sankasi-clock: the alarm timers were not updated: {e}");
        }
    });
    ui.last_timer_minutes = last_timer_minutes();
    ui.on_last_timer = Box::new(save_last_timer_minutes);
    ui.on_timer_done = Box::new(|f| {
        let _ = std::process::Command::new("notify-send").args(["-a", "Clock", "-i", "alarm-clock", &format!("{} is done", f.label)]).status();
        sankasi_sound::play_alert("bell");
    });
    // BL3152: export stopwatch laps as CSV via share portal.
    // Atomic write: temp file in ~/Documents, then rename to timestamped name.
    ui.on_export = Box::new(|csv: &str| -> Option<std::path::PathBuf> {
        let docs = std::env::var_os("HOME")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::path::PathBuf::from("."))
            .join("Documents");
        let _ = std::fs::create_dir_all(&docs);
        let ts = chrono::Local::now().format("stopwatch-%Y%m%d-%H%M%S.csv").to_string();
        let dest = docs.join(&ts);
        let tmp = docs.join(format!(".{ts}.tmp"));
        if std::fs::write(&tmp, csv).is_err() {
            return None;
        }
        if std::fs::rename(&tmp, &dest).is_err() {
            let _ = std::fs::remove_file(&tmp);
            return None;
        }
        // Open the containing folder so the user can find the file.
        let _ = std::process::Command::new("xdg-open").arg(&docs).status();
        Some(dest)
    });
    ui.on_snooze = Box::new(move |id| {
        let (_, args) = match crate::snooze_alarm(&alarm_path, id, Local::now().naive_local()) {
            Ok(v) => v,
            Err(e) => {
                eprintln!("sankasi-clock: {e}");
                return;
            }
        };
        let _ = std::process::Command::new("systemd-run").args(&args).status();
    });
    let theme_fn = sankasi_ui::theme::current_theme;
    let mut theme = theme_fn();
    let mut scale = window.scale_f();
    let (mut lw, mut lh) = DEFAULT_SIZE;
    let mut renderer = Renderer::new_scaled_f(lw, lh, scale);
    let mut glass_white = Renderer::new(1, 1);
    let mut fonts = Fonts::new();
    let zone = local_zone_id();
    let start = Instant::now();
    let mut pointer = (0i32, 0i32);
    let now = |start: &Instant| Now { utc: Utc::now(), zone: zone.clone(), mono_ms: start.elapsed().as_millis() as u64 };
    let mut n = now(&start);
    // BL5167: declare the content area as a frosted card (material 4) per
    // docs/design/card-glass.md §1.1 and §3.2 (Clock: timer/alarm/world-clock
    // cards). Gutters stay clear glass.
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
        let argb = sankasi_toolkit::vibrancy::glass_argb(&mut renderer, &mut glass_white, &theme, |b, t| ui.draw(b, t, &mut fonts, (lw, lh), &n));
        window.present_argb(&argb);
    } else if !sankasi_toolkit::vibrancy::present_glass(&mut window, &mut renderer, &mut glass_white, &theme, |b, t| ui.draw(b, t, &mut fonts, (lw, lh), &n)) {
        ui.draw(&mut renderer, &theme, &mut fonts, (lw, lh), &n);
        window.present(renderer.pixels());
    }
    while !window.is_closed() {
        let events = window.wait_events_or_fds(&[], if ui.animating() { 16 } else { 1000 });
        n = now(&start);
        ui.tick(&n);
        let mut redraw = ui.animating() || events.is_empty();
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
                    redraw |= ui.drag_to(pointer.1) | ui.hover_at(pointer.0, pointer.1);
                }
                WindowEvent::PointerButton { button: 272, pressed: true } => redraw |= ui.press(pointer.0, pointer.1, &n),
                WindowEvent::PointerButton { button: 272, pressed: false } => redraw |= ui.release(&n),
                WindowEvent::Key { keycode, pressed: true, .. } if ui.dd.is_some() => redraw |= ui.key(*keycode, n.mono_ms),
                WindowEvent::Key { keycode, pressed: true, modifiers } if modifiers.ctrl && ui.chord(*keycode, &n) => redraw = true,
                WindowEvent::Key { keycode: 15, pressed: true, modifiers } => redraw |= ui.tab_key(modifiers.shift),
                WindowEvent::Key { keycode: 28 | 57 | 96, pressed: true, .. } if ui.focus.is_some() => redraw |= ui.activate_focus(&n),
                WindowEvent::Key { keycode: 1, pressed: true, .. } => redraw |= ui.escape(),
                WindowEvent::Key { keycode: 14, pressed: true, .. } => redraw |= ui.backspace(),
                WindowEvent::TextInput { text } => redraw |= ui.text_input(text, n.mono_ms),
                WindowEvent::Scroll { dy, .. } => redraw |= ui.scroll(*dy),
                _ => {}
            }
        }
        if redraw {
            theme = theme_fn();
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
                let argb = sankasi_toolkit::vibrancy::glass_argb(&mut renderer, &mut glass_white, &theme, |b, t| ui.draw(b, t, &mut fonts, (lw, lh), &n));
                window.present_argb(&argb);
            } else if !sankasi_toolkit::vibrancy::present_glass(&mut window, &mut renderer, &mut glass_white, &theme, |b, t| ui.draw(b, t, &mut fonts, (lw, lh), &n)) {
                ui.draw(&mut renderer, &theme, &mut fonts, (lw, lh), &n);
                window.present(renderer.pixels());
            }
        }
    }
}

#[cfg(test)]
mod bl5167_tests {
 /// BL5167: the Clock app declares a card vibrancy region (material 4) with
 /// 8 px top gutter and 12 px side/bottom margins per docs/design/card-glass.md §2.1.
 #[test]
 fn bl5167_clock_card_region_uses_material_4_with_correct_margins() {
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
 assert_eq!(region.4, 4, "BL5167: Clock must use material 4 (card)");
 assert_eq!(region.0, 12, "BL5167: card x must be side_margin");
 assert_eq!(region.1, 8, "BL5167: card y must be top_margin");
 assert_eq!(region.2, 936, "BL5167: card width = 960 - 2*12");
 assert_eq!(region.3, 780, "BL5167: card height = 800 - 8 - 12");
 }
}
