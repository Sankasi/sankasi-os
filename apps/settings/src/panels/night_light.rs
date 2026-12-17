//! The Night Light block of the Display pane: the switch (Manual), the schedule, the custom window, strength, temperature
//! and a preview of the warmth. The values are `crate::night_light_ui`; the compositor's engine applies them live.

use super::*;
use crate::night_light_ui as nl;
use sankasi_toolkit::controls;

/// BL2399: what the collapsed block says, and its action.
pub const SUMMARY_OFF: &str = "Night Light is off";
pub const ENABLE_LABEL: &str = "Enable";

/// Draw the block at `(x, cy)` across `card_w`; returns the y below it.
pub fn draw(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, mut cy: i32, card_w: u32) -> i32 {
    let muted = theme.token("text_secondary").unwrap_or([146, 156, 168]);
    let cfg = crate::desktop_config::load();
    let schedule = nl::schedule_of(&cfg);
    let strength = nl::strength_of(&cfg);
    let kelvin = nl::temperature_of(&cfg);
    let w = card_w as i32;
    // BL1893: one decision for every dependent control
    let view = nl::view(&cfg);

    // BL2399: Night Light in Manual and off has nothing to set (schedule, window, strength, temperature all depend on it being on): one
    // summary row, "Night Light is off", with an Enable action in the action-text role, instead of a group of veiled controls
    if schedule.is_empty() && !cfg.night_light {
        draw_text(buf, font, x, cy, "Night Light", theme.fg);
        draw_text(buf, font, x, cy + 20, SUMMARY_OFF, muted);
        let ew = font.measure(ENABLE_LABEL).ceil() as i32;
        let action = if hits::interaction(x + w - ew - 24, cy - 4, ew as u32 + 24, 36).hovered { theme.text_action_hover() } else { theme.text_action() };
        draw_text(buf, font, x + w - ew - 12, cy + 2, ENABLE_LABEL, action);
        hits::add_keyed(x + w - ew - 24, cy - 4, ew as u32 + 24, 36, Act::NightLight, "NlEnable".into());
        return cy + 44;
    }

    // the title row: the switch in Manual, a note when a schedule decides
    draw_text(buf, font, x, cy, "Night Light", theme.fg);
    draw_text(buf, font, x, cy + 20, "Warm the display colours to reduce blue light", muted);
    if schedule.is_empty() {
        // BL9882: the macOS 38 x 22 switch in the title row's toggle_slot (12 px inset, 40 px row)
        let (tx, ty) = crate::panels::toggle_slot(x, w as u32, cy, 40);
        draw_toggle(buf, tx, ty + 2, cfg.night_light, theme);
        hits::add(x, cy - 4, card_w, 40, Act::NightLight);
    } else {
        let note = if schedule == "custom" { "On a schedule" } else { "From sunset to sunrise" };
        let nw = font.measure(note) as i32;
        draw_text(buf, font, x + w - nw, cy + 2, note, muted);
        // BL1835: Now flips Night Light until the schedule's next boundary (in the title row: no extra height)
        let (doy, off) = nl::today_local();
        let minutes = {
            let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as libc::time_t).unwrap_or(0);
            let mut tm: libc::tm = unsafe { std::mem::zeroed() };
            unsafe { libc::localtime_r(&secs, &mut tm) };
            tm.tm_hour as f32 * 60.0 + tm.tm_min as f32
        };
        let place = nl::location_of(&cfg, sankasi_solar::local_zone_name(), sankasi_solar::zone_location()).map(|(_, la, lo)| (la, lo));
        let bx = x + w - nw - 16 - 160;
        draw_button(buf, font, bx, cy - 4, 160, nl::now_label(&cfg, minutes, doy, off, place), theme);
        hits::add_keyed(bx, cy - 4, 160, 36, Act::NlNow, "NlNow".into());
    }
    cy += 52;

    // schedule
    draw_text(buf, font, x, cy, "Schedule", muted);
    let seg_w = 440.min(w);
    let labels: Vec<&str> = nl::SCHEDULES.iter().map(|(_, l)| *l).collect();
    let sel = nl::SCHEDULES.iter().position(|(v, _)| *v == schedule).unwrap_or(0);
    if view.schedule_enabled {
        let pos = animated_position(x, cy + 20, sel as f32, theme);
        controls::draw_segmented(buf, theme, font, x, cy + 20, seg_w, &labels, pos, false);
        for (i, (sx, sy, sw, sh)) in controls::segment_rects(x, cy + 20, seg_w, nl::SCHEDULES.len()).into_iter().enumerate() {
            hits::add(sx, sy, sw as u32, sh as u32, Act::NlSchedule(nl::SCHEDULES[i].0));
        }
    } else {
        // off: the choice is veiled and dead with no segment emphasised (Manual is not "selected" while nothing is on)
        buf.paint_disabled((x - 1, cy + 19, seg_w + 2, 32), |b| controls::draw_segmented(b, theme, font, x, cy + 20, seg_w, &labels, -1.0, false));
    }
    cy += 64;

    // the window: steppers that work in Custom and are veiled (and register nothing) otherwise
    let custom = view.time_enabled;
    display_motion::fade(buf, "custom-time", custom, theme.reduce_motion, cy, 44, |buf, custom| {
        let (start, end) = nl::window_of(&cfg);
        let field = theme.token("input").or_else(|| theme.token("border")).unwrap_or([33, 38, 46]);
        let button = |buf: &mut Renderer, font: &mut FontCache, bx: i32, by: i32, glyph: &str, act: Act| {
            let mut paint = |buf: &mut Renderer| {
                controls::aa_round_rect(buf, bx as f32, by as f32, 28.0, 28.0, 8.0, field);
                draw_text(buf, font, bx + 9, by + 6, glyph, theme.fg);
            };
            if custom {
                paint(buf);
                hits::add(bx, by, 28, 28, act);
            } else {
                buf.paint_disabled((bx-1,by-1,30,30), paint);
            }
        };
        let mut bx = x;
        for (label, time, is_end) in [("From", start.as_str(), false), ("To", end.as_str(), true)] {
            draw_text(buf, font, bx, cy + 6, label, if custom { theme.fg } else { muted });
            let lw = font.measure(label) as i32 + 10;
            button(buf, font, bx + lw, cy, "\u{2212}", Act::NlTime { end: is_end, delta: -nl::TIME_STEP_MIN });
            sankasi_toolkit::typography::with_role(sankasi_toolkit::typography::Role::Callout, |f| draw_text(buf, f, bx + lw + 38, cy + 5, time, if custom { theme.fg } else { muted }));
            button(buf, font, bx + lw + 102, cy, "+", Act::NlTime { end: is_end, delta: nl::TIME_STEP_MIN });
            bx += 270;
        }
    });
    cy += 44;
    if schedule == "sunset-to-sunrise" {
        // the Location row: where the sun is taken from (the time zone's place, no network) and today's times there
        draw_text(buf, font, x, cy + 6, "Location", muted);
        draw_text(buf, font, x + 96, cy + 6, &nl::location_note(&cfg), theme.fg);
        cy += 36;
    }

    // strength and temperature depend on Night Light being on (the switch in Manual, or a schedule): veiled and dead when it is not
    let active = view.strength_enabled;
    display_motion::fade(buf, "night-light-values", active, theme.reduce_motion, cy, 76, |buf, active| {
        let mut cy = cy;
        let track_w: u32 = 200;
        let track_x = x + w - 270;
        let value_colour = if active { theme.fg } else { muted };
        draw_text(buf, font, x, cy + 8, "Strength", if active { theme.fg } else { muted });
        let spct = (strength * 100.0).round() as u32;
        if active {
            draw_slider(buf, track_x, cy + 12, track_w, 6, spct, theme);
            hits::add(track_x, cy + 3, track_w, 24, Act::NlStrength { track_x, track_w: track_w as i32 });
        } else {
            controls::draw_slider_disabled(buf, theme, track_x, cy + 12, track_w as i32, strength);
        }
        draw_text(buf, font, track_x + track_w as i32 + 12, cy + 8, &format!("{spct}%"), value_colour);
        cy += 36;
        draw_text(buf, font, x, cy + 8, "Colour temperature", if active { theme.fg } else { muted });
        draw_text(buf, font, track_x - 62, cy + 8, "Warmer", muted);
        if active {
            draw_slider(buf, track_x, cy + 12, track_w, 6, (nl::fraction_of(kelvin) * 100.0).round() as u32, theme);
            hits::add(track_x, cy + 3, track_w, 24, Act::NlTemperature { track_x, track_w: track_w as i32 });
        } else {
            controls::draw_slider_disabled(buf, theme, track_x, cy + 12, track_w as i32, nl::fraction_of(kelvin));
        }
        draw_text(buf, font, track_x + track_w as i32 + 12, cy + 8, &format!("{} K", kelvin as u32), value_colour);
        // BL3381: Reset button restores default temperature (4000 K) with instant (80 ms) swatch transition.
        if active {
            let reset_label = "Reset";
            let rw = font.measure(reset_label).ceil() as i32 + 24;
            let rx = x + w - rw;
            draw_button(buf, font, rx, cy - 2, rw as u32, reset_label, theme);
            hits::add_keyed(rx, cy - 2, rw as u32, 32, Act::NlReset, "NlReset".into());
        }

    });
    cy += 76;

    // preview: the same colours without and with Night Light at these settings
    draw_text(buf, font, x, cy + 16, "Preview", theme.fg);
    let (pw, ph) = (120i32, 44i32);
    let samples: [[u8; 3]; 4] = [[255, 255, 255], [200, 220, 255], [53, 105, 189], [120, 200, 150]];
    for (side, label) in [(0i32, "Normal"), (1, "Night Light")] {
        let px = x + w - 24 - (2 - side) * pw - (1 - side) * 16;
        for (i, c) in samples.iter().enumerate() {
            let col = if side == 1 { nl::warmed(*c, kelvin, strength) } else { *c };
            buf.fill_rect(px + i as i32 * (pw / 4), cy, (pw / 4) as u32, ph as u32, col);
        }
        draw_text(buf, font, px, cy + ph + 4, label, muted);
    }
    cy + ph + 34
}
