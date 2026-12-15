//! BL1832: privacy indicators of the top bar (docs/design/shell-micro-visuals.md section 1). A microphone, camera, screen-sharing
//! and location glyph appears in the right cluster while that resource is in use, with the apps using it. The facts come from
//! PipeWire's registry (`pw-dump`: running capture streams) and GeoClue (clients of the location service); both are read
//! through [`Run`] so a test can put a fake registry behind the real poller.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use std::collections::BTreeMap;

/// One privacy-sensitive resource, in the order the bar shows them (left to right).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    Mic,
    Camera,
    Screen,
    Location,
}

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::Mic, Kind::Camera, Kind::Screen, Kind::Location];

    /// Line 1 of the tooltip, and the accessible name.
    pub fn title(self) -> &'static str {
        match self {
            Kind::Mic => "Microphone",
            Kind::Camera => "Camera",
            Kind::Screen => "Screen sharing",
            Kind::Location => "Location",
        }
    }

    /// The token name of the identity colour (`privacy.<name>` in design/tokens.json).
    pub fn token(self) -> &'static str {
        match self {
            Kind::Mic => "mic",
            Kind::Camera => "camera",
            Kind::Screen => "screen",
            Kind::Location => "location",
        }
    }

    /// The glyph, from the bar's own vector set (design/icons.json).
    pub fn glyph(self) -> &'static str {
        match self {
            Kind::Mic => "mic",
            Kind::Camera => "camera",
            Kind::Screen => "monitor",
            Kind::Location => "map-pin",
        }
    }

    /// The permission object the Permission Broker names it by.
    pub fn object(self) -> &'static str {
        match self {
            Kind::Mic => "microphone",
            Kind::Camera => "camera",
            Kind::Screen => "screen",
            Kind::Location => "location",
        }
    }
}

/// One resource in use: who uses it, and for each of them the PipeWire node ids that can be stopped (parallel to `apps`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Use {
    pub kind: Kind,
    pub apps: Vec<String>,
    pub nodes: Vec<Vec<u32>>,
}

impl Use {
    /// Line 2 of the tooltip: the app names, comma separated, cut at 24 characters with an ellipsis (spec 1.3).
    pub fn apps_line(&self) -> String {
        let line = self.apps.join(", ");
        if line.chars().count() <= 24 {
            line
        } else {
            let cut: String = line.chars().take(23).collect();
            format!("{cut}\u{2026}")
        }
    }

    /// The tooltip and the accessible name: resource, then the apps.
    pub fn label(&self) -> String {
        let apps = self.apps_line();
        if apps.is_empty() { self.kind.title().to_string() } else { format!("{}\n{}", self.kind.title(), apps) }
    }
}

/// Runs a program and returns its stdout; None when it is missing or fails.
pub trait Run {
    fn run(&mut self, program: &str, args: &[&str]) -> Option<String>;
}

/// The real thing: spawn the program.
/// BL9057: a long-running helper the bar starts (`pw-dump -m`, which streams for as long as it is read): null stdin and stderr, and
/// tied to the thread that started it with PR_SET_PDEATHSIG, so it is killed when the bar ends however it ends (a test kills the bar with
/// SIGKILL, which no destructor sees: the stream used to be left running, one more on the build host per test). Dropping the guard kills
/// and reaps it. (Not a process group of its own: a group kill of the bar must reach it too.)
pub struct Tied(pub std::process::Child);
impl Drop for Tied {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Spawn `cmd` as a [`Tied`] child of the calling thread.
pub fn spawn_tied(cmd: &mut std::process::Command) -> std::io::Result<Tied> {
    use std::os::unix::process::CommandExt;
    cmd.stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    unsafe {
        cmd.pre_exec(|| {
            if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL, 0, 0, 0) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    cmd.spawn().map(Tied)
}

pub struct Spawn;
impl Run for Spawn {
    fn run(&mut self, program: &str, args: &[&str]) -> Option<String> {
        let out = std::process::Command::new(program).args(args).stderr(std::process::Stdio::null()).output().ok()?;
        out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
    }
}

fn add(map: &mut BTreeMap<Kind, Use>, kind: Kind, app: &str, node: Option<u32>) {
    let u = map.entry(kind).or_insert_with(|| Use { kind, apps: vec![], nodes: vec![] });
    let app = if app.is_empty() { "An app" } else { app };
    let at = match u.apps.iter().position(|a| a == app) {
        Some(i) => i,
        None => {
            u.apps.push(app.to_string());
            u.nodes.push(vec![]);
            u.apps.len() - 1
        }
    };
    if let Some(n) = node {
        u.nodes[at].push(n);
    }
}

/// The capture streams `pw-dump` lists as running: an app reading the microphone (`Stream/Input/Audio`), a camera
/// (`Stream/Input/Video` whose role is Camera, or any video capture that is not a screen) or a screen (role Screen, or a
/// portal screen-cast). A stream that is idle or suspended is not in use.
pub fn parse_pw_dump(json: &str) -> Vec<Use> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(json) else { return vec![] };
    uses_of_nodes(v.as_array().into_iter().flatten())
}

/// The capture streams among PipeWire objects (as `pw-dump` prints them).
pub fn uses_of_nodes<'a>(objects: impl Iterator<Item = &'a serde_json::Value>) -> Vec<Use> {
    let mut found = BTreeMap::new();
    for o in objects {
        if o["type"] != "PipeWire:Interface:Node" {
            continue;
        }
        let props = &o["info"]["props"];
        if o["info"]["state"] != "running" {
            continue;
        }
        let app = props["application.name"].as_str().or_else(|| props["node.description"].as_str()).unwrap_or("");
        let id = o["id"].as_u64().map(|i| i as u32);
        match props["media.class"].as_str() {
            Some("Stream/Input/Audio") => add(&mut found, Kind::Mic, app, id),
            Some("Stream/Input/Video") => {
                let role = props["media.role"].as_str().unwrap_or("");
                let name = props["media.name"].as_str().unwrap_or("").to_lowercase();
                let node = props["node.name"].as_str().unwrap_or("").to_lowercase();
                if role == "Screen" || name.contains("screen") || node.contains("screencast") || node.contains("screenshare") {
                    add(&mut found, Kind::Screen, app, id)
                } else {
                    add(&mut found, Kind::Camera, app, id)
                }
            }
            _ => {}
        }
    }
    found.into_values().collect()
}

/// BL2576: PipeWire's registry kept from `pw-dump -m` (monitor mode): the first array is every object, each later array only
/// the objects that changed, with the changed `info` fields (a removed object has `"info": null`). The indicator is a pure function
/// of this, so a stream's close reaches the bar in the time of one JSON parse, with no process to start and no timer to wait for.
#[derive(Default, Debug)]
pub struct Registry {
    nodes: BTreeMap<u32, serde_json::Value>,
}

fn merge(into: &mut serde_json::Value, from: &serde_json::Value) {
    match (into.as_object_mut(), from.as_object()) {
        (Some(a), Some(b)) => {
            for (k, v) in b {
                if v.is_object() && a.get(k).is_some_and(|x| x.is_object()) {
                    merge(a.get_mut(k).unwrap(), v);
                } else {
                    a.insert(k.clone(), v.clone());
                }
            }
        }
        _ => *into = from.clone(),
    }
}

impl Registry {
    /// Take one array of the stream.
    pub fn apply(&mut self, update: &serde_json::Value) {
        for o in update.as_array().into_iter().flatten() {
            let Some(id) = o["id"].as_u64().map(|i| i as u32) else { continue };
            if o.get("info").is_some_and(|i| i.is_null()) {
                self.nodes.remove(&id);
            } else if let Some(have) = self.nodes.get_mut(&id) {
                merge(have, o);
            } else {
                self.nodes.insert(id, o.clone());
            }
        }
    }

    pub fn uses(&self) -> Vec<Use> {
        uses_of_nodes(self.nodes.values())
    }
}

/// Read the stream of `pw-dump -m` from `r` and call `on_change` with the capture streams in use, each time they differ from the last
/// call (and once for the first array). Returns when the stream ends.
pub fn stream_updates<R: std::io::Read>(r: R, mut on_change: impl FnMut(Vec<Use>)) {
    let mut reg = Registry::default();
    let mut last: Option<Vec<Use>> = None;
    for update in serde_json::Deserializer::from_reader(std::io::BufReader::new(r)).into_iter::<serde_json::Value>() {
        let Ok(update) = update else { break };
        // BL9778: any PipeWire change (a volume or mute among them) asks the bar to read the volume again
        crate::dbus::PW_CHANGED.store(true, std::sync::atomic::Ordering::Relaxed);
        reg.apply(&update);
        let now = reg.uses();
        if last.as_ref() != Some(&now) {
            last = Some(now.clone());
            on_change(now);
        }
    }
}

/// What the readers tell the bar.
#[derive(Debug, Clone, PartialEq)]
pub enum Msg {
    /// the microphone, camera and screen streams now in use
    Streams(Vec<Use>),
    /// the location clients now in use
    Location(Option<Use>),
}

/// The indicators after `msg`: the streams replace mic, camera and screen; the location replaces location.
pub fn merged(current: &[Use], msg: Msg) -> Vec<Use> {
    let mut all: Vec<Use> = match msg {
        Msg::Streams(s) => current.iter().filter(|u| u.kind == Kind::Location).cloned().chain(s).collect(),
        Msg::Location(l) => current.iter().filter(|u| u.kind != Kind::Location).cloned().chain(l).collect(),
    };
    all.sort_by_key(|u| u.kind);
    all
}

/// The GeoClue2 client object paths in `busctl tree` output.
pub fn parse_geoclue_tree(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|l| l.find("/org/freedesktop/GeoClue2/Client/").map(|i| l[i..].trim().to_string()))
        .filter(|p| p.rsplit('/').next().is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit())))
        .collect()
}

/// `s "firefox"` (busctl get-property output) as the string.
pub fn parse_busctl_string(text: &str) -> Option<String> {
    let t = text.trim();
    let rest = t.strip_prefix("s ")?.trim();
    Some(rest.trim_matches('"').to_string())
}

/// Apps with a live GeoClue client: each client path's `DesktopId`, when its `Active` property is true.
pub fn poll_geoclue(run: &mut dyn Run) -> Option<Use> {
    // Ask the bus whether GeoClue is running at all: naming the service in `tree` would START it (D-Bus activation) on every
    // desktop that has it installed, just to look for clients.
    let owned = run.run("busctl", &["--system", "--no-pager", "call", "org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "NameHasOwner", "s", "org.freedesktop.GeoClue2"])?;
    if owned.trim() != "b true" {
        return None;
    }
    let tree = run.run("busctl", &["--system", "--no-pager", "tree", "org.freedesktop.GeoClue2"])?;
    let mut apps = vec![];
    for path in parse_geoclue_tree(&tree) {
        let active = run
            .run("busctl", &["--system", "get-property", "org.freedesktop.GeoClue2", &path, "org.freedesktop.GeoClue2.Client", "Active"])
            .is_some_and(|t| t.trim() == "b true");
        if !active {
            continue;
        }
        let id = run
            .run("busctl", &["--system", "get-property", "org.freedesktop.GeoClue2", &path, "org.freedesktop.GeoClue2.Client", "DesktopId"])
            .and_then(|t| parse_busctl_string(&t))
            .unwrap_or_default();
        apps.push(if id.is_empty() { "An app".to_string() } else { id });
    }
    apps.sort();
    apps.dedup();
    let nodes = vec![vec![]; apps.len()];
    (!apps.is_empty()).then(|| Use { kind: Kind::Location, apps, nodes })
}

/// Everything in use now, in bar order (mic, camera, screen, location).
pub fn poll(run: &mut dyn Run, with_location: bool) -> Vec<Use> {
    let mut all = run.run("pw-dump", &[]).map(|j| parse_pw_dump(&j)).unwrap_or_default();
    if with_location {
        all.extend(poll_geoclue(run));
    }
    all.sort_by_key(|u| u.kind);
    all
}

/// Stop the `n`th app of `u`: its capture streams are destroyed in PipeWire. Location has no stream to destroy (the client
/// belongs to the service), so its Stop turns the app's location permission off in the Permission Broker (`deny`), which the
/// service refuses at the next request. Returns whether something was stopped.
pub fn stop_app(run: &mut dyn Run, u: &Use, n: usize, broker: &dyn Fn(&str, &str) -> bool) -> bool {
    let Some(app) = u.apps.get(n) else { return false };
    if u.kind == Kind::Location {
        return broker(app, "location.read");
    }
    u.nodes.get(n).into_iter().flatten().filter(|id| run.run("pw-cli", &["destroy", &id.to_string()]).is_some()).count() > 0
}

/// The Permission Broker's host door: turn `what` off for the app `app_id` (`deny`, as Settings does).
pub fn broker_deny(app_id: &str, what: &str) -> bool {
    use std::io::{BufRead, Write};
    let path = std::env::var("SANKASI_PERMISSIONS_SOCKET").unwrap_or_else(|_| "/run/sankasi/permissions.sock".into());
    let Ok(mut s) = std::os::unix::net::UnixStream::connect(path) else { return false };
    let _ = s.set_read_timeout(Some(std::time::Duration::from_secs(2)));
    let req = serde_json::json!({"method": "deny", "signer": "platform", "app_id": app_id, "what": what, "how_long": {"kind": "until_revoked"}});
    if writeln!(s, "{req}").is_err() {
        return false;
    }
    let mut line = String::new();
    std::io::BufReader::new(s).read_line(&mut line).is_ok()
        && serde_json::from_str::<serde_json::Value>(&line).is_ok_and(|v| v["ok"] == true)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DUMP: &str = r#"[
      {"id": 41, "type": "PipeWire:Interface:Node", "info": {"state": "running", "props": {"media.class": "Stream/Input/Audio", "application.name": "Zoom"}}},
      {"id": 42, "type": "PipeWire:Interface:Node", "info": {"state": "idle", "props": {"media.class": "Stream/Input/Audio", "application.name": "Idle app"}}},
      {"id": 43, "type": "PipeWire:Interface:Node", "info": {"state": "running", "props": {"media.class": "Stream/Input/Video", "media.role": "Camera", "application.name": "Cheese"}}},
      {"id": 44, "type": "PipeWire:Interface:Node", "info": {"state": "running", "props": {"media.class": "Stream/Input/Video", "media.name": "Screen share", "application.name": "OBS"}}},
      {"id": 45, "type": "PipeWire:Interface:Node", "info": {"state": "running", "props": {"media.class": "Audio/Source", "application.name": "hardware"}}},
      {"id": 46, "type": "PipeWire:Interface:Node", "info": {"state": "running", "props": {"media.class": "Stream/Input/Audio", "application.name": "Zoom"}}}
    ]"#;

    #[test]
    fn running_capture_streams_become_uses_in_bar_order_and_idle_ones_do_not() {
        let u = parse_pw_dump(DUMP);
        let kinds: Vec<Kind> = u.iter().map(|u| u.kind).collect();
        assert_eq!(kinds, [Kind::Mic, Kind::Camera, Kind::Screen]);
        assert_eq!(u[0].apps, ["Zoom"], "one app on two streams is named once");
        assert_eq!(u[0].nodes, [vec![41, 46]]);
        assert_eq!(u[1].apps, ["Cheese"]);
        assert_eq!(u[2].apps, ["OBS"]);
        assert!(parse_pw_dump("not json").is_empty());
    }

    #[test]
    fn the_tooltip_has_the_resource_then_the_apps_cut_at_24_characters() {
        let u = Use { kind: Kind::Mic, apps: vec!["Zoom".into(), "Firefox".into()], nodes: vec![vec![], vec![]] };
        assert_eq!(u.label(), "Microphone\nZoom, Firefox");
        let long = Use { kind: Kind::Camera, apps: vec!["A very long application name indeed".into()], nodes: vec![] };
        assert_eq!(long.apps_line().chars().count(), 24);
        assert!(long.apps_line().ends_with('\u{2026}'));
    }

    #[test]
    fn geoclue_clients_are_read_from_the_bus_tree_and_only_active_ones_count() {
        assert_eq!(
            parse_geoclue_tree("/org/freedesktop/GeoClue2\n  /org/freedesktop/GeoClue2/Client\n  /org/freedesktop/GeoClue2/Client/1\n  ├─/org/freedesktop/GeoClue2/Client/2"),
            ["/org/freedesktop/GeoClue2/Client/1", "/org/freedesktop/GeoClue2/Client/2"]
        );
        assert_eq!(parse_busctl_string("s \"org.gnome.Maps\"\n").as_deref(), Some("org.gnome.Maps"));
    }
}

#[cfg(test)]
mod bl9057_tests {
    fn alive(pid: u32) -> bool {
        std::fs::read_to_string(format!("/proc/{pid}/stat"))
            .map(|s| s.rsplit_once(')').is_some_and(|(_, r)| !r.trim_start().starts_with('Z')))
            .unwrap_or(false)
    }

    /// BL9057: a tied helper does not outlive the thread that started it (the bar's privacy thread: the bar), and dropping its guard ends
    /// it: the count of live helpers is back to 0 both ways.
    #[test]
    fn bl9057_a_tied_helper_ends_with_its_thread_and_with_its_guard() {
        // the thread that starts it ends: the helper goes with it, without anyone killing it
        let pid = std::thread::spawn(|| {
            let t = super::spawn_tied(std::process::Command::new("sleep").arg("60")).expect("sleep runs");
            let pid = t.0.id();
            std::mem::forget(t); // no guard: only the death signal can end it
            pid
        })
        .join()
        .unwrap();
        let t0 = std::time::Instant::now();
        while alive(pid) && t0.elapsed() < std::time::Duration::from_secs(5) {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        // a reparented child is reaped by init or the subreaper; a zombie of ours would still read as not alive
        assert!(!alive(pid), "the helper (pid {pid}) died with the thread that started it");
        // the guard
        let t = super::spawn_tied(std::process::Command::new("sleep").arg("60")).expect("sleep runs");
        let pid = t.0.id();
        assert!(alive(pid));
        drop(t);
        assert!(!alive(pid), "dropping the guard kills and reaps the helper");
    }
}
