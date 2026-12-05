//! Execute only the PID-owned virtual tablet in a private libinput path context.
use super::*;
use std::io::BufRead;
struct Pen {
    child: std::process::Child,
    input: Option<std::process::ChildStdin>,
    output: mpsc::Receiver<String>,
}
impl Pen {
    fn new() -> (Self, std::path::PathBuf) {
        let mut child = std::process::Command::new("python3")
            .args(["-u", "-c", include_str!("input/bl553_private_uinput.py")])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::inherit())
            .spawn()
            .unwrap();
        let input = child.stdin.take();
        let stdout = child.stdout.take().unwrap();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            for line in std::io::BufReader::new(stdout).lines() {
                if tx.send(line.unwrap()).is_err() {
                    break;
                }
            }
        });
        let pen = Self {
            child,
            input,
            output: rx,
        };
        let path = pen
            .output
            .recv_timeout(sankasi_test_timing::scaled(Duration::from_secs(10)))
            .expect("PID-owned uinput tablet must produce its node");
        assert!(
            path.starts_with("/dev/input/event"),
            "unexpected tablet node: {path}"
        );
        (pen, path.into())
    }
    fn run(&mut self, command: &str, fixture: &mut Fixture) {
        writeln!(self.input.as_mut().unwrap(), "{command}").unwrap();
        self.input.as_mut().unwrap().flush().unwrap();
        let until = Instant::now() + sankasi_test_timing::scaled(Duration::from_secs(10));
        loop {
            fixture.tick();
            if let Ok(line) = self.output.try_recv() {
                assert_eq!(line, format!("done {command}"));
                break;
            }
            assert!(Instant::now() < until, "tablet {command} timed out");
            std::thread::sleep(Duration::from_millis(2));
        }
        for _ in 0..15 {
            fixture.tick();
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    fn close(&mut self, fixture: &mut Fixture) {
        writeln!(self.input.as_mut().unwrap(), "close").unwrap();
        self.input.take();
        let until = Instant::now() + sankasi_test_timing::scaled(Duration::from_secs(10));
        loop {
            fixture.tick();
            if let Some(status) = self.child.try_wait().unwrap() {
                assert!(status.success());
                break;
            }
            assert!(Instant::now() < until, "tablet destroy timed out");
            std::thread::sleep(Duration::from_millis(2));
        }
        for _ in 0..15 {
            fixture.tick();
            std::thread::sleep(Duration::from_millis(2));
        }
    }
}
impl Drop for Pen {
    fn drop(&mut self) {
        self.input.take();
        let until = Instant::now() + sankasi_test_timing::scaled(Duration::from_secs(6));
        while self.child.try_wait().ok().flatten().is_none() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
        // Only this producer's own rule may survive a forcibly stopped child.
        if std::fs::remove_file(format!(
            "/run/udev/rules.d/99-sankasi-bl553-{}.rules",
            self.child.id()
        ))
        .is_ok()
        {
            let _ = std::process::Command::new("udevadm")
                .args(["control", "--reload-rules"])
                .status();
        }
    }
}
#[test]
fn bl553_real_uinput_tablet_delivers_pressure_and_tilt_to_drawing_app() {
    if unsafe { libc::geteuid() } != 0 {
        let output = std::process::Command::new("sudo").arg("-n").arg(std::env::current_exe().unwrap())
            .args(["--exact", "wayland_socket::bl553_tests::uinput::bl553_real_uinput_tablet_delivers_pressure_and_tilt_to_drawing_app", "--nocapture", "--test-threads=1"])
            .output().expect("isolated uinput fixture needs noninteractive sudo on the build host");
        assert!(
            output.status.success(),
            "real uinput tablet child failed:\n{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        eprintln!("{}", String::from_utf8_lossy(&output.stdout));
        return;
    }
    let _cursor = crate::seat::themed::test_guard();
    let (mut pen, path) = Pen::new();
    let mut f = Fixture::new();
    f.input = InputSeat::new_for_test_devices(&[path], 640, 480).unwrap();
    for _ in 0..10 {
        f.tick();
    }
    pen.run("hover", &mut f);
    pen.run("low", &mut f);
    let low = f.seen(0);
    assert!(
        low.has(Wire::Down),
        "real libinput tip event reaches a real drawing app: {low:?}"
    );
    assert!(
        low.events()
            .iter()
            .any(|event| matches!(event, Wire::Pressure(value) if (11000..22000).contains(value))),
        "quarter pressure survives uinput/libinput normalization: {low:?}"
    );
    assert!(
        low.has(Wire::Tilt(30.0, -20.0)),
        "real tilt axes reach the drawing app: {low:?}"
    );
    assert_eq!(
        f.state.focused_window,
        Some(f.ids[0]),
        "pen contact focuses its drawing app"
    );
    pen.run("high", &mut f);
    let high = f.seen(0);
    assert!(
        high.events()
            .iter()
            .any(|event| matches!(event, Wire::Pressure(value) if (43000..57000).contains(value))),
        "three-quarter pressure is distinct from the earlier low sample: {high:?}"
    );
    assert!(
        !f.seen(1).has(Wire::Down),
        "the other real app must not receive pen contact"
    );
    let tool = high.tools.values().next().unwrap();
    assert!(
        tool.caps.contains(&(tool::Capability::Pressure as u32))
            && tool.caps.contains(&(tool::Capability::Tilt as u32))
    );
    pen.run("release", &mut f);
    let released = f.seen(0);
    assert!(released.has(Wire::Up) && released.has(Wire::Out));
    pen.close(&mut f);
    let removed = f.seen(0);
    assert_eq!(removed.removed_tablets, 1);
    assert!(removed.has(Wire::Removed));
    assert!(f.state.pending_tablet_events.is_empty());
    println!("BL553 real uinput -> libinput -> compositor -> two actual tablet-v2 clients: pressure, tilt, contact/focus, release and hot-unplug verified");
}
