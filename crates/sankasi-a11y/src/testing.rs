//! Headless AT-SPI test support for any app crate: a private session bus, the accessibility bus (`at-spi-bus-launcher`), the app's own
//! tree served by its test binary, and a python3-gi Atspi client that reads it like Orca and presses a control.
//!
//! An app's test has two halves: an `#[ignore]` test that calls [`serve`] with the tree the app builds (it is the "app"), and a driver test
//! that calls [`run_headless`] with the test binary and that test's name.

use crate::provider::{Provider, Request};
use crate::Tree;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

pub enum Outcome {
    /// the tools are not installed: why
    Skipped(String),
    /// the client's report
    Passed(String),
    Failed(String),
}

fn have(cmd: &str) -> bool {
    Command::new("sh").arg("-c").arg(format!("command -v {cmd}")).output().map(|o| o.status.success()).unwrap_or(false)
}

/// The app side: serve `tree` as application `app` for `secs` seconds, printing `READY`, and `REQUEST Activate <key>` / `REQUEST Focus <key>`
/// for what assistive technology asks.
pub fn serve(app: &str, tree: &Tree, secs: u64) {
    let mut p = match Provider::start(app) {
        Ok(p) => p,
        Err(e) => {
            println!("NOPROVIDER {e}");
            return;
        }
    };
    p.publish(tree);
    println!("READY {}", p.bus_name());
    let end = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < end {
        for r in p.take_requests() {
            match r {
                Request::Activate(k) => println!("REQUEST Activate {k}"),
                Request::Focus(k) => println!("REQUEST Focus {k}"),
                Request::SetValue(k, v) => println!("REQUEST SetValue {k} {v}"),
                Request::SetCaret(k, c) => println!("REQUEST SetCaret {k} {c}"),
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The driver side: run `exe args...` (the serving test) under a private bus and query it. `expect`: (role name, accessible name) pairs that must
/// be in the tree; `press`: the accessible name of a control to press and the request line the app must then print (`Activate app:app1`).
pub fn run_headless(app: &str, exe: &Path, args: &[&str], expect: &[(&str, &str)], press: Option<(&str, &str)>) -> Outcome {
    let gi_ok = Command::new("python3")
        .args(["-c", "import gi; gi.require_version('Atspi','2.0'); from gi.repository import Atspi"])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    if !have("dbus-run-session") || !have("gdbus") || !Path::new("/usr/libexec/at-spi-bus-launcher").exists() || !gi_ok {
        return Outcome::Skipped("needs dbus-run-session, gdbus, at-spi-bus-launcher and python3-gi with Atspi 2.0".into());
    }
    let dir = std::env::temp_dir().join(format!("sankasi-atspi-{}-{}", app, std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let (sh, py) = (dir.join("run.sh"), dir.join("query.py"));
    std::fs::write(&sh, include_str!("headless_app.sh")).unwrap();
    std::fs::write(&py, include_str!("headless_app.py")).unwrap();
    let expect_json = serde_json::to_string(&expect.iter().map(|(r, n)| vec![*r, *n]).collect::<Vec<_>>()).unwrap();
    let out = Command::new("dbus-run-session")
        .arg("--")
        .arg("bash")
        .arg(&sh)
        .arg(exe)
        .args(args)
        .env("APP", app)
        .env("EXPECT", expect_json)
        .env("PRESS", press.map(|p| p.0).unwrap_or(""))
        .env("WANT_REQUEST", press.map(|p| format!("REQUEST {}", p.1)).unwrap_or_default())
        .env("QUERY", &py)
        .output();
    let _ = std::fs::remove_dir_all(&dir);
    match out {
        Ok(o) => {
            let text = format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
            if o.status.success() && text.contains("OK ") { Outcome::Passed(text) } else { Outcome::Failed(text) }
        }
        Err(e) => Outcome::Failed(format!("dbus-run-session: {e}")),
    }
}

/// Like [`run_headless`] with a client of the caller's own: `query_py` (python3, gi) runs once the app prints `READY` and must print a line
/// starting `OK ` and exit 0; `want_lines` are lines the app must have printed by then; `envs` are set for the app and the client.
pub fn run_script(app: &str, exe: &Path, args: &[&str], query_py: &str, want_lines: &[&str], envs: &[(&str, &str)]) -> Outcome {
    let gi_ok = Command::new("python3")
        .args(["-c", "import gi; from gi.repository import Gio, GLib"])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    if !have("dbus-run-session") || !have("gdbus") || !Path::new("/usr/libexec/at-spi-bus-launcher").exists() || !gi_ok {
        return Outcome::Skipped("needs dbus-run-session, gdbus, at-spi-bus-launcher and python3-gi".into());
    }
    let dir = std::env::temp_dir().join(format!("sankasi-script-{}-{}", app, std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let (sh, py) = (dir.join("run.sh"), dir.join("query.py"));
    std::fs::write(&sh, include_str!("headless_app.sh")).unwrap();
    std::fs::write(&py, query_py).unwrap();
    let mut cmd = Command::new("dbus-run-session");
    cmd.arg("--").arg("bash").arg(&sh).arg(exe).args(args).env("APP", app).env("QUERY", &py).env("WANT_LINES", want_lines.join("\n"));
    for (k, v) in envs {
        cmd.env(k, v);
    }
    let out = cmd.output();
    let _ = std::fs::remove_dir_all(&dir);
    match out {
        Ok(o) => {
            let text = format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
            if o.status.success() && text.contains("OK ") { Outcome::Passed(text) } else { Outcome::Failed(text) }
        }
        Err(e) => Outcome::Failed(format!("dbus-run-session: {e}")),
    }
}
