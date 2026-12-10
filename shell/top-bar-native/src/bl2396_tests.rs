//! BL2396 (power/profile-feedback, P2): Power popover profile changes show local pending/applied/failed
//! feedback within the row; checkmark moves only after daemon confirms per BL2304. Select Performance
//! profile: row shows "Applying…" during transition, checkmark appears on confirmation, failure shows
//! inline reason text; other rows remain stable (no text, no checkmark change).
#[allow(unused_imports)] // BL4845 warnings sweep
use super::*;
#[allow(unused_imports)] // BL4845 warnings sweep
use super::bl1708_tests::{has_check, panel, PAD, PW};
use crate::power_feedback::{commit_profile, Feedback, Operation, PROFILES};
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

/// Fake service: accepts first Set, refuses second with a reason.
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
            raise dbus.exceptions.DBusException('Thermal throttle active', name='net.hadess.PowerProfiles.Error')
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
fn bl2396_pending_applied_failed_feedback_with_stable_other_rows() {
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
    assert_eq!(ready.trim(), "ready");

    #[allow(unused_variables)] // BL4845 warnings sweep
    let theme = sankasi_ui::theme::Theme::dark();
    #[allow(unused_variables)] // BL4845 warnings sweep
    let lay = crate::popover_data::power_layout(true, false);
    let mut applied = "balanced".to_string();
    let mut feedback = Feedback::default();
    let now = Instant::now();

    // Baseline: Balanced is checked, others are not, no row has feedback text.
    let checks = feedback.checks(&applied, now, true);
    assert_eq!(checks, [0.0, 1.0, 0.0], "baseline: Balanced checked");
    for i in 0..3 {
        assert_eq!(feedback.row(i, now, true).text, None, "baseline: row {i} has no feedback text");
    }

    // Phase 1: select Performance — row 0 shows "Applying…", other rows stable (no text, no checkmark change).
    let a1 = addr.clone();
    assert!(feedback.begin(Operation::Profile(0), 0, "Applying…".into(), move || {
        crate::dbus::set_power_profile_on(PROFILES[0], Some(&a1))
    }));
    let pending_row = feedback.row(0, now, true);
    assert_eq!(pending_row.text.as_deref(), Some("Applying…"), "pending row shows Applying…");
    // Other rows must have no feedback text and no checkmark change while pending.
    for i in 1..3 {
        let r = feedback.row(i, now, true);
        assert_eq!(r.text, None, "row {i} must have no text while row 0 is pending");
    }
    let pending_checks = feedback.checks(&applied, now, true);
    assert_eq!(pending_checks, [0.0, 1.0, 0.0], "checkmarks unchanged while pending");

    // Wait for confirmation — checkmark moves to Performance.
    let done = wait_done(&mut feedback);
    assert!(done.result.is_ok(), "{:?}", done.result);
    assert!(commit_profile(&mut applied, 0, &done.result));
    let applied_checks = feedback.checks(&applied, now, true);
    assert_eq!(applied_checks, [1.0, 0.0, 0.0], "checkmark moved to Performance after confirmation");
    // Other rows still have no feedback text after success.
    for i in 1..3 {
        assert_eq!(feedback.row(i, now, true).text, None, "row {i} stable after success");
    }

    // Phase 2: select Power Saver — will fail. Row 2 shows "Applying…" while pending, others stable.
    let a2 = addr.clone();
    assert!(feedback.begin(Operation::Profile(2), 2, "Applying…".into(), move || {
        crate::dbus::set_power_profile_on(PROFILES[2], Some(&a2))
    }));
    assert_eq!(feedback.row(2, now, true).text.as_deref(), Some("Applying…"), "failed-target row shows Applying… while pending");
    for i in 0..2 {
        assert_eq!(feedback.row(i, now, true).text, None, "row {i} stable while row 2 is pending");
    }
    let fail_pending_checks = feedback.checks(&applied, now, true);
    assert_eq!(fail_pending_checks, [1.0, 0.0, 0.0], "checkmarks unchanged while failure is pending");

    // Failure arrives — reason text on row 2, checkmark stays on Performance, other rows stable.
    let done = wait_done(&mut feedback);
    assert!(done.result.is_err());
    assert!(!commit_profile(&mut applied, 2, &done.result));
    assert_eq!(applied, "performance", "applied profile unchanged after failure");
    let fail_checks = feedback.checks(&applied, now, true);
    assert_eq!(fail_checks, [1.0, 0.0, 0.0], "checkmark stays on Performance after failure");
    let fail_row = feedback.row(2, now, true);
    assert!(fail_row.text.is_some(), "failed row must show reason text");
    assert_eq!(fail_row.text.as_deref(), Some("Thermal throttle active"), "failed row shows inline reason");
    assert_eq!(fail_row.alpha, 1.0, "reason text fully visible");
    // Other rows remain stable after failure.
    for i in 0..2 {
        assert_eq!(feedback.row(i, now, true).text, None, "row {i} stable after failure");
    }
}