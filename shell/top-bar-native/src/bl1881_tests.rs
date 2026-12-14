//! BL1881: the power profile checkmark commits only on success. A choice marks its row pending ("Applying...") and the checkmark
//! stays where it was until power-profiles-daemon confirms; on an error the old checkmark stays and the row says why.
//! Runs `set_power_profile_on` through a real `busctl` against a fake `net.hadess.PowerProfiles` on a private bus: the first
//! change succeeds, the second is refused. Skips cleanly where dbus-daemon, busctl or python3-gi is missing.
use super::*;
use super::bl1708_tests::{has_check, panel, PAD, PW};
use crate::power_feedback::{commit_profile, reason_text, Feedback, Operation, PROFILES};
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

struct Kill(Child);
impl Drop for Kill {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The fake service: ActiveProfile accepts the first Set and refuses the next with a reason.
const FAKE: &str = r#"
import sys, dbus, dbus.service, dbus.mainloop.glib
from gi.repository import GLib
dbus.mainloop.glib.DBusGMainLoop(set_as_default=True)
bus = dbus.bus.BusConnection(sys.argv[1])
name = dbus.service.BusName('net.hadess.PowerProfiles', bus)
class Ppd(dbus.service.Object):
    n = 0
    @dbus.service.method('org.freedesktop.DBus.Properties', in_signature='ssv', out_signature='')
    def Set(self, iface, prop, val):
        Ppd.n += 1
        if Ppd.n > 1:
            raise dbus.exceptions.DBusException('Profile locked by thermal limit', name='net.hadess.PowerProfiles.Error')
Ppd(bus, '/net/hadess/PowerProfiles')
print('ready', flush=True)
GLib.MainLoop().run()
"#;

fn wait_done(feedback: &mut Feedback) -> crate::power_feedback::Completion {
    let t = Instant::now();
    loop {
        if let Some(done) = feedback.poll(Instant::now()) {
            return done;
        }
        assert!(t.elapsed() < Duration::from_secs(10), "the busctl call never finished");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn bl1881_the_check_moves_only_when_the_service_confirms_and_an_error_keeps_it_and_says_why() {
    let have = |c: &str, a: &[&str]| Command::new(c).args(a).output().map(|o| o.status.success()).unwrap_or(false);
    if !(have("python3", &["-c", "import dbus, gi"]) && have("busctl", &["--version"])) {
        eprintln!("skipped: no python3 dbus/gi or busctl");
        return;
    }
    let Ok(mut daemon) = Command::new("dbus-daemon").args(["--session", "--nofork", "--print-address=1"]).stdout(Stdio::piped()).stderr(Stdio::null()).spawn() else {
        eprintln!("skipped: no dbus-daemon");
        return;
    };
    let mut line = String::new();
    BufReader::new(daemon.stdout.take().unwrap()).read_line(&mut line).unwrap();
    let addr = line.trim().to_string();
    let _daemon = Kill(daemon);
    let script = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(script.path(), FAKE).unwrap();
    let mut ppd = Command::new("python3").arg(script.path()).arg(&addr).stdout(Stdio::piped()).spawn().unwrap();
    let mut ready = String::new();
    BufReader::new(ppd.stdout.take().unwrap()).read_line(&mut ready).unwrap();
    let _ppd = Kill(ppd);
    assert_eq!(ready.trim(), "ready", "the fake power-profiles-daemon is on the private bus");

    let theme = sankasi_ui::theme::Theme::dark();
    let lay = crate::popover_data::power_layout(true, false);
    let mut applied = "balanced".to_string();
    let mut feedback = Feedback::default();
    let paint = |applied: &str, feedback: &mut Feedback, scale: f32| {
        let now = Instant::now();
        let checks = feedback.checks(applied, now, true);
        let mut pm = panel(&theme, scale);
        let mut text = crate::text::TextRenderer::new(13.0);
        draw_power_profiles(&mut pm, &mut text, &theme, &lay, PAD, PW, checks, None, 0, false, &|i| feedback.row(i, now, true), None, scale, None, None);
        (0..3).map(|r| has_check(&pm, &lay, r, scale, theme.panel)).collect::<Vec<_>>()
    };

    for scale in [1.0_f32, 2.0] {
        assert_eq!(paint(&applied, &mut feedback, scale), [false, true, false], "Balanced is checked at {scale}x");
    }

    // 1. success: pending first, the check moves after the confirmation
    let a1 = addr.clone();
    assert!(feedback.begin(Operation::Profile(0), 0, "Applying…".into(), move || crate::dbus::set_power_profile_on(PROFILES[0], Some(&a1))));
    assert_eq!(feedback.row(0, Instant::now(), true).text.as_deref(), Some("Applying…"), "the row is pending");
    assert_eq!(paint(&applied, &mut feedback, 1.0), [false, true, false], "the check has not moved yet");
    let done = wait_done(&mut feedback);
    assert!(done.result.is_ok(), "{:?}", done.result);
    assert!(commit_profile(&mut applied, 0, &done.result));
    for scale in [1.0_f32, 2.0] {
        assert_eq!(paint(&applied, &mut feedback, scale), [true, false, false], "the check moved to Performance after success at {scale}x");
    }

    // 2. error: the old check stays and the row shows the reason
    let a2 = addr.clone();
    assert!(feedback.begin(Operation::Profile(2), 2, "Applying…".into(), move || crate::dbus::set_power_profile_on(PROFILES[2], Some(&a2))));
    assert_eq!(paint(&applied, &mut feedback, 1.0), [true, false, false], "still Performance while pending");
    let done = wait_done(&mut feedback);
    let err = done.result.clone().expect_err("the fake service refuses the second change");
    assert!(!commit_profile(&mut applied, 2, &done.result));
    assert_eq!(applied, "performance");
    for scale in [1.0_f32, 2.0] {
        // row 2 carries the reason text over its right end, so its check column is not judged by ink; the check VALUES are
        let marks = paint(&applied, &mut feedback, scale);
        assert!(marks[0] && !marks[1], "the old check stays on Performance at {scale}x: {marks:?}");
        assert_eq!(feedback.checks(&applied, Instant::now(), true), [1.0, 0.0, 0.0], "no check value reached Power Saver");
    }
    let row = feedback.row(2, Instant::now(), true);
    assert_eq!(row.text.as_deref(), Some("Profile locked by thermal limit"), "the row shows the reason (service said: {err:?})");
    assert_eq!(row.alpha, 1.0);
}

#[test]
fn bl1881_reason_text_is_one_short_line_after_the_program_name() {
    assert_eq!(reason_text("powerprofilesctl set power-saver failed: Error setting profile\nmore"), "Error setting profile");
    assert_eq!(reason_text("Profile locked by thermal limit"), "Profile locked by thermal limit");
    assert_eq!(reason_text("Failed to set property ActiveProfile on interface net.hadess.PowerProfiles: Profile locked"), "Profile locked");
    assert_eq!(reason_text(""), "Could not apply");
    assert!(reason_text(&"x".repeat(80)).chars().count() <= 38);
}
