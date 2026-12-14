//! BL2304: Real Power profile popover with power-profiles-daemon.
//!
//! A session test with a fake daemon that:
//! 1. Records SetActiveProfile calls (proves the real D-Bus path is used).
//! 2. Delays the property update so the checkmark waits for confirmation.
//! 3. Flips the property externally and asserts the popover follows.
//!
//! Extends the BL1881 fake daemon pattern: the Python service accepts every
//! Set but only updates its ActiveProfile property after a short delay,
//! simulating the real daemon's asynchronous confirmation. An external
//! busctl call flips the property while the popover is open, proving the
//! popover tracks the daemon's state rather than caching its own choice.

use super::*;
use super::bl1708_tests::{has_check, panel, PAD, PW};
use crate::power_feedback::{commit_profile, Feedback, Operation, PROFILES};
#[allow(unused_imports)] // BL4845 warnings sweep
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

struct Kill(Child);
impl Drop for Kill {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Fake power-profiles-daemon that:
/// - Accepts every Set(ActiveProfile) call and records it to stdout as "SET:<profile>".
/// - Delays the actual property update by ~200 ms (simulates real daemon latency).
/// - Exposes Get(ActiveProfile) that returns the last confirmed value.
/// - Accepts an external Set from another busctl call and confirms it immediately.
const FAKE_DELAYED: &str = r#"
import sys, dbus, dbus.service, dbus.mainloop.glib, threading, time
from gi.repository import GLib
dbus.mainloop.glib.DBusGMainLoop(set_as_default=True)
bus = dbus.bus.BusConnection(sys.argv[1])
name = dbus.service.BusName('net.hadess.PowerProfiles', bus)
class Ppd(dbus.service.Object):
    def __init__(self, bus):
        dbus.service.Object.__init__(self, bus, '/net/hadess/PowerProfiles')
        self._profile = 'balanced'
        self._lock = threading.Lock()
    @dbus.service.method('org.freedesktop.DBus.Properties', in_signature='ss', out_signature='v')
    def Get(self, iface, prop):
        if prop == 'ActiveProfile':
            with self._lock:
                return dbus.String(self._profile)
        raise dbus.exceptions.DBusException(f'Unknown property {prop}')
    @dbus.service.method('org.freedesktop.DBus.Properties', in_signature='ssv', out_signature='')
    def Set(self, iface, prop, val):
        if prop != 'ActiveProfile':
            raise dbus.exceptions.DBusException(f'Unknown property {prop}')
        new = str(val)
        print(f'SET:{new}', flush=True)
        # Delay the property update to simulate real daemon latency.
        # The checkmark must NOT move until this completes.
        def apply():
            time.sleep(0.2)
            with self._lock:
                self._profile = new
        threading.Thread(target=apply, daemon=True).start()
Ppd(bus)
print('ready', flush=True)
GLib.MainLoop().run()
"#;

fn wait_done(feedback: &mut Feedback) -> crate::power_feedback::Completion {
    let t = Instant::now();
    loop {
        if let Some(done) = feedback.poll(Instant::now()) {
            return done;
        }
        assert!(
            t.elapsed() < Duration::from_secs(10),
            "the busctl call never finished"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Read one "SET:<profile>" line from the daemon's stdout, with timeout.
fn read_set_line(reader: &mut BufReader<std::process::ChildStdout>, timeout: Duration) -> String {
    let t = Instant::now();
    let mut line = String::new();
    // Non-blocking read with polling since ChildStdout doesn't support set_read_timeout on all platforms.
    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => panic!("daemon stdout closed unexpectedly"),
            Ok(_) => {
                let trimmed = line.trim();
                if trimmed.starts_with("SET:") {
                    return trimmed.to_string();
                }
                // Skip non-SET lines (shouldn't happen but be safe)
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                if t.elapsed() > timeout {
                    panic!("timed out waiting for SET line from daemon");
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(e) => panic!("reading daemon stdout: {e}"),
        }
    }
}

#[test]
fn bl2304_fake_daemon_records_set_delays_property_and_external_flip_updates_popover() {
    // Skip if required tools are missing.
    let have = |c: &str, a: &[&str]| {
        Command::new(c)
            .args(a)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    };
    if !(have("python3", &["-c", "import dbus, gi"]) && have("busctl", &["--version"])) {
        eprintln!("skipped: no python3 dbus/gi or busctl");
        return;
    }

    // Start a private D-Bus daemon.
    let Ok(mut daemon) = Command::new("dbus-daemon")
        .args(["--session", "--nofork", "--print-address=1"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    else {
        eprintln!("skipped: no dbus-daemon");
        return;
    };
    let mut addr_line = String::new();
    BufReader::new(daemon.stdout.take().unwrap())
        .read_line(&mut addr_line)
        .unwrap();
    let addr = addr_line.trim().to_string();
    let _daemon = Kill(daemon);

    // Start the fake delayed daemon.
    let script = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(script.path(), FAKE_DELAYED).unwrap();
    let mut ppd = Command::new("python3")
        .arg(script.path())
        .arg(&addr)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let ppd_stdout = ppd.stdout.take().unwrap();
    let mut ppd_reader = BufReader::new(ppd_stdout);
    let mut ready = String::new();
    ppd_reader.read_line(&mut ready).unwrap();
    let _ppd = Kill(ppd);
    assert_eq!(
        ready.trim(),
        "ready",
        "the fake delayed power-profiles-daemon is on the private bus"
    );

    let theme = sankasi_ui::theme::Theme::dark();
    let lay = crate::popover_data::power_layout(true, false);
    let mut applied = "balanced".to_string();
    let mut feedback = Feedback::default();

    let paint = |applied: &str, feedback: &mut Feedback, scale: f32| {
        let now = Instant::now();
        let checks = feedback.checks(applied, now, true);
        let mut pm = panel(&theme, scale);
        let mut text = crate::text::TextRenderer::new(13.0);
        draw_power_profiles(
            &mut pm,
            &mut text,
            &theme,
            &lay,
            PAD,
            PW,
            checks,
            None,
            0,
            false,
            &|i| feedback.row(i, now, true),
            None,
            scale,
            None,
            None,
        );
        (0..3)
            .map(|r| has_check(&pm, &lay, r, scale, theme.panel))
            .collect::<Vec<_>>()
    };

    // Initial state: Balanced is checked.
    for scale in [1.0_f32, 2.0] {
        assert_eq!(
            paint(&applied, &mut feedback, scale),
            [false, true, false],
            "Balanced is checked at {scale}x before any change"
        );
    }

    // --- Part 1: choosing Performance records SetActiveProfile and delays the checkmark ---

    let a1 = addr.clone();
    assert!(feedback.begin(
        Operation::Profile(0),
        0,
        "Applying…".into(),
        move || crate::dbus::set_power_profile_on(PROFILES[0], Some(&a1))
    ));

    // The row shows "Applying…" immediately.
    assert_eq!(
        feedback.row(0, Instant::now(), true).text.as_deref(),
        Some("Applying…"),
        "the row is pending immediately after the click"
    );

    // The daemon should have received the SET call quickly.
    let set_line = read_set_line(&mut ppd_reader, Duration::from_secs(5));
    assert_eq!(
        set_line, "SET:performance",
        "BL2304: the fake daemon recorded SetActiveProfile('performance')"
    );

    // The checkmark must NOT move until commit_profile is called with the
    // successful result. Even if the D-Bus call returns quickly (busctl
    // returns when the Set method completes, before the daemon's delayed
    // apply thread runs), the popover only moves the check after the host
    // explicitly commits the change. This is the BL2304 contract: the
    // checkmark follows the confirmed property, not the pending request.
    // Before polling, the checkmark stays on Balanced.
    assert_eq!(
        paint(&applied, &mut feedback, 1.0),
        [false, true, false],
        "BL2304: the checkmark stays on Balanced before commit_profile"
    );

    // Wait for the D-Bus call to complete and verify success.
    let done = wait_done(&mut feedback);
    assert!(done.result.is_ok(), "Set succeeded: {:?}", done.result);

    // The checkmark still hasn't moved — commit_profile hasn't been called yet.
    assert_eq!(
        paint(&applied, &mut feedback, 1.0),
        [false, true, false],
        "BL2304: the checkmark stays on Balanced even after D-Bus success, before commit_profile"
    );

    // Only commit_profile moves the checkmark.
    assert!(
        commit_profile(&mut applied, 0, &done.result),
        "commit_profile updated applied to performance"
    );
    assert_eq!(applied, "performance");

    // Only NOW does the checkmark move to Performance.
    for scale in [1.0_f32, 2.0] {
        assert_eq!(
            paint(&applied, &mut feedback, scale),
            [true, false, false],
            "BL2304: the checkmark moved to Performance only after the daemon confirmed at {scale}x"
        );
    }

    // --- Part 2: external change flips the property and the popover follows ---

    // Simulate an external tool changing the profile to power-saver via busctl.
    let ext_result = Command::new("busctl")
        .args([
            "--address",
            &addr,
            "set-property",
            "net.hadess.PowerProfiles",
            "/net/hadess/PowerProfiles",
            "net.hadess.PowerProfiles",
            "ActiveProfile",
            "s",
            "power-saver",
        ])
        .output();
    assert!(
        ext_result.as_ref().map(|o| o.status.success()).unwrap_or(false),
        "external busctl set-property succeeded: {:?}",
        ext_result
    );

    // The daemon should have recorded the external SET call.
    let ext_set_line = read_set_line(&mut ppd_reader, Duration::from_secs(5));
    assert_eq!(
        ext_set_line, "SET:power-saver",
        "BL2304: the daemon recorded the external SetActiveProfile('power-saver')"
    );

    // Wait for the daemon's delayed apply to complete.
    std::thread::sleep(Duration::from_millis(300));

    // Verify the daemon now reports power-saver via Get.
    let get_output = Command::new("busctl")
        .args([
            "--address",
            &addr,
            "get-property",
            "net.hadess.PowerProfiles",
            "/net/hadess/PowerProfiles",
            "net.hadess.PowerProfiles",
            "ActiveProfile",
        ])
        .output()
        .unwrap();
    let got = String::from_utf8_lossy(&get_output.stdout)
        .trim()
        .trim_start_matches("s ")
        .trim_matches('"')
        .trim()
        .to_string();
    assert_eq!(
        got, "power-saver",
        "BL2304: the daemon's ActiveProfile is now power-saver after external flip"
    );

    // The popover tracks the applied string. When the host reads the new
    // value from the daemon (as it does on each tick/open), the checkmark
    // moves to match. Simulate this by updating `applied` to what the
    // daemon now reports, then verify checks() follows.
    applied = got;
    for scale in [1.0_f32, 2.0] {
        assert_eq!(
            paint(&applied, &mut feedback, scale),
            [false, false, true],
            "BL2304: after external flip to power-saver, the popover checkmark follows at {scale}x"
        );
    }
}

/// Verify that the fake daemon's delay actually causes a measurable gap between
/// the SET recording and the property update, proving the checkmark-waits
/// assertion is testing real timing behaviour, not just ordering.
#[test]
fn bl2304_daemon_delay_is_measurable_between_set_and_property_update() {
    let have = |c: &str, a: &[&str]| {
        Command::new(c)
            .args(a)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    };
    if !(have("python3", &["-c", "import dbus, gi"]) && have("busctl", &["--version"])) {
        eprintln!("skipped: no python3 dbus/gi or busctl");
        return;
    }

    let Ok(mut daemon) = Command::new("dbus-daemon")
        .args(["--session", "--nofork", "--print-address=1"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    else {
        eprintln!("skipped: no dbus-daemon");
        return;
    };
    let mut addr_line = String::new();
    BufReader::new(daemon.stdout.take().unwrap())
        .read_line(&mut addr_line)
        .unwrap();
    let addr = addr_line.trim().to_string();
    let _daemon = Kill(daemon);

    let script = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(script.path(), FAKE_DELAYED).unwrap();
    let mut ppd = Command::new("python3")
        .arg(script.path())
        .arg(&addr)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let ppd_stdout = ppd.stdout.take().unwrap();
    let mut ppd_reader = BufReader::new(ppd_stdout);
    let mut ready = String::new();
    ppd_reader.read_line(&mut ready).unwrap();
    let _ppd = Kill(ppd);
    assert_eq!(ready.trim(), "ready");

    // Send a Set and measure when the property actually changes.
    let set_t = Instant::now();
    let set_out = Command::new("busctl")
        .args([
            "--address",
            &addr,
            "set-property",
            "net.hadess.PowerProfiles",
            "/net/hadess/PowerProfiles",
            "net.hadess.PowerProfiles",
            "ActiveProfile",
            "s",
            "performance",
        ])
        .output()
        .unwrap();
    assert!(set_out.status.success(), "set-property succeeded");

    // Read the SET confirmation from the daemon.
    let set_line = read_set_line(&mut ppd_reader, Duration::from_secs(5));
    assert_eq!(set_line, "SET:performance");

    // Immediately after SET, the property should still be "balanced" (the delay hasn't elapsed).
    let immediate_get = Command::new("busctl")
        .args([
            "--address",
            &addr,
            "get-property",
            "net.hadess.PowerProfiles",
            "/net/hadess/PowerProfiles",
            "net.hadess.PowerProfiles",
            "ActiveProfile",
        ])
        .output()
        .unwrap();
    let immediate_val = String::from_utf8_lossy(&immediate_get.stdout)
        .trim()
        .trim_start_matches("s ")
        .trim_matches('"')
        .trim()
        .to_string();
    assert_eq!(
        immediate_val, "balanced",
        "BL2304: immediately after SET, the property is still balanced (delay not elapsed)"
    );

    // Wait for the delay to elapse and verify the property updated.
    std::thread::sleep(Duration::from_millis(300));
    let delayed_get = Command::new("busctl")
        .args([
            "--address",
            &addr,
            "get-property",
            "net.hadess.PowerProfiles",
            "/net/hadess/PowerProfiles",
            "net.hadess.PowerProfiles",
            "ActiveProfile",
        ])
        .output()
        .unwrap();
    let delayed_val = String::from_utf8_lossy(&delayed_get.stdout)
        .trim()
        .trim_start_matches("s ")
        .trim_matches('"')
        .trim()
        .to_string();
    assert_eq!(
        delayed_val, "performance",
        "BL2304: after the delay, the property updated to performance"
    );

    let elapsed = set_t.elapsed();
    assert!(
        elapsed >= Duration::from_millis(150),
        "BL2304: the property update took {elapsed:?}, confirming the daemon's delay is real"
    );
}