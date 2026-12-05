//! BL1828: the Do Not Disturb schedule of the Notifications pane: a switch, From and To times, and the weekdays a window
//! starts on. Stored as `dnd_schedule` in desktop.json, which sankasi-notifications reads (apps/notifications/src/prefs.rs).

use crate::desktop_config as dc;

/// One step of the From and To pickers, in minutes.
pub const TIME_STEP_MIN: i32 = 15;

/// Weekday chip labels, Monday first.
pub const DAYS: [&str; 7] = ["M", "T", "W", "T", "F", "S", "S"];

/// The from and to times as minutes, falling back to 22:00 and 07:00 for unreadable text.
pub fn window_of(s: &dc::DndScheduleCfg) -> (i32, i32) {
    (crate::night_light_ui::parse_hhmm(&s.from).unwrap_or(22 * 60), crate::night_light_ui::parse_hhmm(&s.to).unwrap_or(7 * 60))
}

pub fn shift_time_in(s: &mut dc::DndScheduleCfg, end: bool, delta: i32) {
    let (from, to) = window_of(s);
    s.from = crate::night_light_ui::fmt_hhmm(from + if end { 0 } else { delta });
    s.to = crate::night_light_ui::fmt_hhmm(to + if end { delta } else { 0 });
}

pub fn toggle_enabled() -> Result<(), String> {
    dc::update(|c| c.dnd_schedule.enabled = !c.dnd_schedule.enabled)
}

pub fn shift_time(end: bool, delta: i32) -> Result<(), String> {
    dc::update(|c| shift_time_in(&mut c.dnd_schedule, end, delta))
}

pub fn toggle_day(i: usize) -> Result<(), String> {
    dc::update(|c| {
        let d = &mut c.dnd_schedule.days;
        d.resize(7, true);
        if let Some(v) = d.get_mut(i) {
            *v = !*v;
        }
    })
}
