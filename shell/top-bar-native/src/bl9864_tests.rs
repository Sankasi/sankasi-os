//! BL9864: the location indicator follows GeoClue's signals, against a fake GeoClue on a private bus that refuses what the real one
//! refuses. Skips cleanly where dbus-daemon or python3's dbus/gi is missing.
use super::*;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::time::Duration;

struct Kill(Child);
impl Drop for Kill {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

struct Geo(#[allow(dead_code)] Kill, ChildStdin, BufReader<ChildStdout>);
impl Geo {
    fn start(addr: &str, how: &str) -> Geo {
        let mut c = Command::new("python3")
            .args([concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fake_geoclue.py"), addr, how])
            .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
        let (i, o) = (c.stdin.take().unwrap(), BufReader::new(c.stdout.take().unwrap()));
        let mut g = Geo(Kill(c), i, o);
        g.line("ready");
        g
    }
    fn line(&mut self, want: &str) {
        let mut l = String::new();
        self.2.read_line(&mut l).unwrap();
        assert_eq!(l.trim(), want);
    }
    fn say(&mut self, what: &str) {
        writeln!(self.1, "{what}").unwrap();
        self.line("done");
    }
}

fn bus() -> Option<(Kill, String)> {
    if !Command::new("python3").args(["-c", "import dbus, gi"]).status().is_ok_and(|s| s.success()) {
        eprintln!("skipped: no python3 dbus/gi");
        return None;
    }
    let mut d = Command::new("dbus-daemon").args(["--session", "--nofork", "--print-address=1"]).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let mut line = String::new();
    BufReader::new(d.stdout.take().unwrap()).read_line(&mut line).unwrap();
    Some((Kill(d), line.trim().to_string()))
}

type Seen = std::sync::mpsc::Receiver<Option<Vec<String>>>;
fn watch(addr: &str) -> Seen {
    let (tx, rx) = std::sync::mpsc::channel();
    let addr = addr.to_string();
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let _ = rt.block_on(follow(Some(&addr), |u| { let _ = tx.send(u.map(|u| u.apps)); }));
    });
    rx
}
fn next(rx: &Seen) -> Option<Vec<String>> {
    rx.recv_timeout(Duration::from_secs(10)).expect("a change reached the bar")
}
fn quiet(rx: &Seen) {
    assert_eq!(rx.recv_timeout(Duration::from_millis(400)), Err(std::sync::mpsc::RecvTimeoutError::Timeout), "nothing more to say");
}
fn apps(a: &[&str]) -> Option<Vec<String>> {
    Some(a.iter().map(|s| s.to_string()).collect())
}

#[test]
fn bl9864_the_indicator_follows_geoclues_signals() {
    let Some((_bus, addr)) = bus() else { return };
    let rx = watch(&addr);
    assert_eq!(next(&rx), None, "no GeoClue on the bus");
    let mut geo = Geo::start(&addr, "");
    quiet(&rx);
    geo.say("start 1 org.gnome.Maps");
    assert_eq!(next(&rx), apps(&["org.gnome.Maps"]));
    geo.say("start 2 firefox");
    assert_eq!(next(&rx), apps(&["firefox", "org.gnome.Maps"]));
    geo.say("stop 1");
    assert_eq!(next(&rx), apps(&["firefox"]));
    geo.say("crash 2"); // it never says that it stopped; the manager does
    assert_eq!(next(&rx), None);
    geo.say("start 3 weather");
    assert_eq!(next(&rx), apps(&["weather"]), "the crashed app is not named again");
    geo.say("quit");
    assert_eq!(next(&rx), None, "GeoClue left the bus");
    // it comes back
    let mut geo = Geo::start(&addr, "");
    geo.say("start 1 weather");
    assert_eq!(next(&rx), apps(&["weather"]));
    quiet(&rx);
}

#[test]
fn bl9864_an_app_already_reading_at_the_start_shows_without_its_name() {
    let Some((_bus, addr)) = bus() else { return };
    let _geo = Geo::start(&addr, "in-use");
    assert_eq!(next(&watch(&addr)), apps(&["An app"]));
}

#[test]
fn bl9864_nobody_else_can_turn_the_indicator_off() {
    let Some((_bus, addr)) = bus() else { return };
    let mut geo = Geo::start(&addr, "");
    let rx = watch(&addr);
    assert_eq!(next(&rx), None);
    geo.say("start 1 org.gnome.Maps");
    assert_eq!(next(&rx), apps(&["org.gnome.Maps"]));
    // a signal sent to every connection directly, past the bus's match rules
    let forge = r#"
import sys, dbus, dbus.lowlevel
bus = dbus.bus.BusConnection(sys.argv[1])
for name in bus.list_names():
    if not name.startswith(':'): continue
    m = dbus.lowlevel.SignalMessage('/org/freedesktop/GeoClue2/Manager', 'org.freedesktop.DBus.Properties', 'PropertiesChanged')
    m.set_destination(name)
    m.append('org.freedesktop.GeoClue2.Manager', {'InUse': dbus.Boolean(False)}, dbus.Array([], signature='s'), signature='sa{sv}as')
    bus.send_message(m)
bus.flush()
"#;
    assert!(Command::new("python3").args(["-c", forge, &addr]).status().unwrap().success());
    quiet(&rx);
    geo.say("stop 1");
    assert_eq!(next(&rx), None, "GeoClue itself can");
}
