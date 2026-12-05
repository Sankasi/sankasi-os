//! Headless AT-SPI test: a private session bus (`dbus-run-session`), the accessibility bus (`at-spi-bus-launcher`), the demo
//! provider serving a Files-like tree, and an accerciser-style client (python3-gi, Atspi 2.0) that walks it, reads roles,
//! names, states and extents, presses a control through the Action interface and moves the focus. Skipped (with the reason
//! printed) when those tools are not installed: apt install dbus-daemon at-spi2-core gir1.2-atspi-2.0 python3-gi.

use std::path::PathBuf;
use std::process::Command;

fn have(cmd: &str) -> bool {
    Command::new("sh").arg("-c").arg(format!("command -v {cmd}")).output().map(|o| o.status.success()).unwrap_or(false)
}

fn demo_binary() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_a11y-demo-provider"))
}

#[test]
fn orca_style_client_reads_and_drives_the_provider() {
    let launcher = std::path::Path::new("/usr/libexec/at-spi-bus-launcher");
    let gi_ok = Command::new("python3")
        .args(["-c", "import gi; gi.require_version('Atspi','2.0'); from gi.repository import Atspi"])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    if !have("dbus-run-session") || !have("gdbus") || !launcher.exists() || !gi_ok {
        eprintln!("SKIP: needs dbus-run-session, gdbus, at-spi-bus-launcher and python3-gi with Atspi 2.0");
        return;
    }
    let demo = demo_binary();
    assert!(demo.exists(), "the demo provider is not built: {}", demo.display());
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests");
    let out = Command::new("dbus-run-session")
        .arg("--")
        .arg("bash")
        .arg(dir.join("atspi_headless.sh"))
        .arg(&demo)
        .arg(dir.join("atspi_query.py"))
        .output()
        .expect("dbus-run-session");
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(out.status.success(), "AT-SPI session failed:\n{text}");
    assert!(text.contains("OK controls=7"), "no OK line:\n{text}");
}
