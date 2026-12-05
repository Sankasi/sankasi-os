//! BL1893: the Night Light block's dependent controls (the Manual / Schedule choice, strength, temperature, the time pickers) are
//! all disabled together while it is off, with no selected emphasis, and all enabled in the same update when it is switched on.
use super::*;
use crate::night_light_ui as nl;

fn cfg(on: bool) -> crate::desktop_config::DesktopConfig {
    crate::desktop_config::DesktopConfig { night_light: on, ..Default::default() }
}

#[test]
fn bl1893_the_view_model_disables_every_dependent_control_when_off_and_enables_them_all_together_when_on() {
    let off = nl::view(&cfg(false));
    assert!(!off.on);
    assert!(
        !off.schedule_enabled && !off.strength_enabled && !off.temperature_enabled && !off.time_enabled && !off.schedule_emphasis,
        "off: everything dependent is disabled and the Manual choice is not emphasised: {off:?}"
    );
    let on = nl::view(&cfg(true));
    assert!(on.on && on.schedule_enabled && on.strength_enabled && on.temperature_enabled && on.schedule_emphasis, "on: all enabled in the same view: {on:?}");
    assert!(!on.time_enabled, "the time pickers need the Custom schedule, not just the switch");
    // a schedule is on by itself, with the same controls enabled; Custom adds the time pickers in the same view
    let mut scheduled = cfg(false);
    scheduled.night_light_schedule = "sunset-to-sunrise".into();
    assert!(nl::view(&scheduled).schedule_enabled && nl::view(&scheduled).temperature_enabled && !nl::view(&scheduled).time_enabled);
    scheduled.night_light_schedule = "custom".into();
    let custom = nl::view(&scheduled);
    assert!(custom.on && custom.schedule_enabled && custom.strength_enabled && custom.temperature_enabled && custom.time_enabled && custom.schedule_emphasis, "Custom: every dependent control: {custom:?}");
}

fn registered_dependents() -> (usize, usize, usize, usize) {
    let theme = Theme::dark();
    let mut buf = Renderer::new(900, 700);
    buf.clear(theme.bg);
    hits::clear();
    night_light::draw(&mut buf, &theme, &mut FontCache::new(13.0), 272, 20, 600);
    let all = hits::all();
    let count = |f: fn(&Act) -> bool| all.iter().filter(|h| f(&h.act)).count();
    (
        count(|a| matches!(a, Act::NlSchedule(_))),
        count(|a| matches!(a, Act::NlStrength { .. })),
        count(|a| matches!(a, Act::NlTemperature { .. })),
        count(|a| matches!(a, Act::NlTime { .. })),
    )
}

#[test]
fn bl1893_the_drawn_block_registers_no_dependent_control_when_off_and_all_of_them_in_the_first_frame_after_switching_on() {
    let dir = tempfile::tempdir().unwrap();
    crate::tenv::set_var("XDG_CONFIG_HOME", dir.path());
    crate::desktop_config::update(|c| c.night_light = false).unwrap();
    assert_eq!(registered_dependents(), (0, 0, 0, 0), "off: nothing dependent is clickable");
    crate::desktop_config::update(|c| c.night_light = true).unwrap();
    let (schedule, strength, temperature, time) = registered_dependents();
    assert!(schedule == nl::SCHEDULES.len() && strength == 1 && temperature == 1 && time == 0, "on (Manual): the choice and the sliders are live in the first frame, the time pickers wait for Custom: {schedule} {strength} {temperature} {time}");
    crate::desktop_config::update(|c| c.night_light_schedule = "custom".into()).unwrap();
    let (schedule, strength, temperature, time) = registered_dependents();
    assert!(schedule == nl::SCHEDULES.len() && strength == 1 && temperature == 1 && time == 4, "Custom: every dependent control is live: {schedule} {strength} {temperature} {time}");
    crate::tenv::remove_var("XDG_CONFIG_HOME");
}
