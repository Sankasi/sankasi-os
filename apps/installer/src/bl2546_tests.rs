//! BL2546 (docs/design/installer-and-notifications.md section 3): the privacy step on rendered frames. The switch (40 x 22 px) is off at entry in
//! `switch_off` and Next works (BL4320: owner on the test laptop, Next was dead until the switch was ON: sharing is off by default and opting out never blocks setup), the first
//! flip turns it on (accent), turning it off again leaves Next as it was, and the choice (off when never touched) is written into the installed system's
//! privacy config (`diagnostic_data` of the skeleton's desktop.json, which Settings reads) before the account is created from it.
use super::*;
use crate::interact::{self, Hit, Outcome};
use crate::state::{InstallCommand, Step};

fn frame(state: &InstallerState) -> (Renderer, Theme) {
    let theme = Theme::dark();
    let mut font = FontCache::new(16.0);
    let mut buf = Renderer::new(1920, 1080);
    draw_frame(&mut buf, &theme, &mut font, state);
    (buf, theme)
}
fn px(buf: &Renderer, x: i32, y: i32) -> [u8; 3] {
    let p = buf.pixels()[(y as usize) * 1920 + x as usize];
    [(p >> 16) as u8, (p >> 8) as u8, p as u8]
}
fn near(a: [u8; 3], b: [u8; 3], tol: i32) -> bool {
    (0..3).all(|i| (a[i] as i32 - b[i] as i32).abs() <= tol)
}
fn rect_of(hit: &Hit) -> (i32, i32, i32, i32) {
    let (mut x0, mut y0, mut x1, mut y1) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    for y in (0..1080).step_by(2) {
        for x in (0..1920).step_by(2) {
            if interact::hit_at(x, y).as_ref() == Some(hit) {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x);
                y1 = y1.max(y);
            }
        }
    }
    (x0, y0, x1 - x0 + 2, y1 - y0 + 2)
}
fn privacy_step() -> InstallerState {
    let mut s = InstallerState::new(true);
    s.step = Step::Privacy;
    s
}

/// The switch's extent along the row through its middle and down a column through its right part, in px (from the card's own colour).
fn switch_extent(buf: &Renderer, card: (i32, i32, i32, i32)) -> (i32, i32) {
    let (tx0, ty0) = (card.0 + 20, card.1 + 19);
    let bg = px(buf, tx0 - 6, ty0 + 11);
    let wide = (tx0 - 5..tx0 + 46).filter(|&x| !near(px(buf, x, ty0 + 11), bg, 3)).count() as i32;
    let tall = (ty0 - 6..ty0 + 30).filter(|&y| !near(px(buf, tx0 + 30, y), bg, 3)).count() as i32;
    (wide, tall)
}

#[test]
fn bl2546_the_switch_is_off_in_switch_off_at_entry_forty_by_twenty_two_and_next_is_enabled() {
    let mut s = privacy_step();
    s.focus = 1; // no focus ring in the measurement
    assert_eq!(s.telemetry_choice, None);
    assert!(!s.telemetry_on(), "sharing is OFF by default");
    let (buf, theme) = frame(&s);
    let _off = theme.token("switch_off").unwrap();
    let card = rect_of(&Hit::Telemetry);
    assert!(card.2 <= 482 && card.2 >= 400, "a 480 px card at most: {}", card.2);
    let (tx0, ty0) = (card.0 + 20, card.1 + 19);
    let (wide, tall) = switch_extent(&buf, card);
    assert!((wide - 40).abs() <= 2, "the track is 40 px wide: {wide}");
    assert!((tall - 22).abs() <= 2, "and 22 px tall: {tall}");
    // BL5028: BL4726 (owner) made the off track the neutral standard grey, not the
    // blue-tinted switch_off token; the shipped draw_switch reads standard::switch_track.
    let off = sankasi_toolkit::standard::switch_track(false, true, theme.dark);
    assert!(near(px(&buf, tx0 + 32, ty0 + 11), off, 4), "off: the track is the neutral standard switch_track");
    assert!(near(px(&buf, tx0 + 11, ty0 + 11), sankasi_toolkit::standard::switch_knob(false, true, theme.dark), 4), "the 18 px knob is the standard knob colour, on the left when off");
    // BL4320: Next is the ordinary primary button with the switch off, and it goes on
    let (nx, ny, _, nh) = rect_of(&Hit::Next);
    assert!(near(px(&buf, nx + 8, ny + nh / 2), theme.accent, 12), "Next is the accent fill with sharing off");
    let mut t = privacy_step();
    assert_eq!(t.try_advance(), Outcome::Moved, "Next works without touching the switch");
    assert_eq!(t.step, Step::KeyboardLayout);
    assert!(!t.telemetry_on());
}

#[test]
fn bl2546_the_first_flip_turns_it_on_and_next_works_on_and_off() {
    let mut s = privacy_step();
    s.focus = 1;
    assert_eq!(s.apply_hit(Hit::Telemetry), Outcome::Changed);
    assert_eq!(s.telemetry_choice, Some(true));
    let (buf, theme) = frame(&s);
    let card = rect_of(&Hit::Telemetry);
    let (tx0, ty0) = (card.0 + 20, card.1 + 19);
    assert!(near(px(&buf, tx0 + 6, ty0 + 11), theme.accent, 6), "on: the track is accent at its left end");
    let (nx, ny, _, nh) = rect_of(&Hit::Next);
    assert!(near(px(&buf, nx + 8, ny + nh / 2), theme.accent, 12), "on: Next is the accent fill");
    let mut on = privacy_step();
    on.telemetry_choice = Some(true);
    assert_eq!(on.try_advance(), Outcome::Moved, "Next works with sharing on");
    // off after a choice: the track is the neutral standard grey again and Next still works
    assert_eq!(s.apply_hit(Hit::Telemetry), Outcome::Changed);
    assert_eq!(s.telemetry_choice, Some(false));
    let (buf, theme) = frame(&s);
    let off = sankasi_toolkit::standard::switch_track(false, true, theme.dark);
    assert!(near(px(&buf, tx0 + 32, ty0 + 11), off, 4), "off again: the neutral standard switch_track");
    let (nx, ny, _, nh) = rect_of(&Hit::Next);
    assert!(near(px(&buf, nx + 8, ny + nh / 2), theme.accent, 12), "off after a choice: Next is still the accent fill");
    let mut t = privacy_step();
    t.telemetry_choice = Some(false);
    assert_eq!(t.try_advance(), Outcome::Moved, "and it works");
    assert_eq!(t.step, Step::KeyboardLayout);
}

fn plan_with(choice: Option<bool>) -> Vec<String> {
    let mut s = InstallerState::new(true);
    s.disks = vec![crate::state::DiskInfo { device: "/dev/sda".into(), model: "Disk".into(), size_bytes: 500_000_000_000, is_removable: false, partitions: vec![], is_live_system: false, detected_oses: vec![] }];
    s.selected_disk = Some(0);
    s.user.username = "ann".into();
    s.user.full_name = "Ann".into();
    s.user.password_plain = "Abcdefgh1234!".into();
    s.telemetry_choice = choice;
    s.generate_install_plan();
    s.commands_log.clone()
}

#[test]
fn bl2546_the_choice_is_written_to_the_installed_systems_privacy_config_before_the_account_is_created() {
    for on in [true, false] {
        let plan = plan_with(Some(on));
        let write = plan.iter().position(|c| c.contains("etc/skel/.config/sankasi/desktop.json")).expect("the privacy config is written");
        assert!(plan[write].contains(&format!("\"diagnostic_data\": {on}")), "{}", plan[write]);
        let create = plan.iter().position(|c| c.starts_with("useradd")).expect("the account is created");
        assert!(write < create, "the skeleton holds it before the account is made from it");
    }
    // BL4320: nobody chose (the switch was never touched, or an unattended install): sharing is written as OFF, explicitly
    let plan = plan_with(None);
    let write = plan.iter().find(|c| c.contains("diagnostic_data")).expect("the privacy config is written even when nobody chose");
    assert!(write.contains("\"diagnostic_data\": false"), "{write}");
    let _ = InstallCommand::Reboot;
}
