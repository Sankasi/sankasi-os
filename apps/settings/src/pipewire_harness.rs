//! A private PipeWire for tests: the real `pipewire` and `wireplumber` daemons (and `pipewire-pulse` where it is installed) under
//! their own D-Bus session bus and runtime folder, with null sinks and sources made through `pw-cli`. Settings' own `wpctl`,
//! `paplay`/`pw-play` and `parec`/`pw-record` calls reach it through the `service_cli` test environment, so a test drives the real
//! Settings code against a real PipeWire graph that nothing else on the machine shares. (BL2117, BL2132; reusable for any row that
//! needs sound.) The daemons are stopped by process id when the harness is dropped, never by name.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// WirePlumber settings that leave the host's sound cards, Bluetooth and cameras alone.
pub const NO_HARDWARE: &str = "wireplumber.profiles = {\n  main = {\n    monitor.alsa = disabled\n    monitor.alsa-midi = disabled\n    monitor.bluez = disabled\n    monitor.v4l2 = disabled\n    monitor.libcamera = disabled\n  }\n}\n";

/// One private PipeWire at a time: the service environment hook is process-wide.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

pub struct PrivatePipeWire {
    _guard: MutexGuard<'static, ()>,
    dir: PathBuf,
    children: Vec<Child>,
}

impl PrivatePipeWire {
    /// Start the daemons with the given null sinks and sources (node names; the description is the same text).
    pub fn start(sinks: &[&str], sources: &[&str]) -> PrivatePipeWire {
        let guard = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        // a short path: a unix socket path is at most 108 bytes
        let dir = std::env::temp_dir().join(format!("skpw-{}-{}", std::process::id(), Instant::now().elapsed().subsec_nanos() ^ rand_tag()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::set_permissions(&dir, std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
        let mut me = PrivatePipeWire { _guard: guard, dir, children: Vec::new() };
        let env = me.env();
        crate::service_cli::set_test_env(Some(env.clone()));
        let spawn = |program: &str, args: &[&str], log: &str| -> Child {
            let mut c = Command::new(program);
            c.args(args).env_clear().envs(env.iter().cloned()).env("PATH", std::env::var_os("PATH").unwrap_or_default()).env("HOME", &me.dir);
            let out = std::fs::File::create(me.dir.join(log)).unwrap();
            c.stdin(Stdio::null()).stdout(Stdio::from(out.try_clone().unwrap())).stderr(Stdio::from(out));
            c.spawn().unwrap_or_else(|e| panic!("cannot start {program}: {e}"))
        };
        let bus = format!("--address=unix:path={}/bus", me.dir.display());
        let b = spawn("dbus-daemon", &["--session", "--nofork", &bus], "bus.log");
        me.children.push(b);
        me.wait_for(|| me.dir.join("bus").exists(), "the private D-Bus session");
        let pw = spawn("pipewire", &[], "pipewire.log");
        me.children.push(pw);
        me.wait_for(|| me.dir.join("pipewire-0").exists(), "the private pipewire socket");
        // BL4299: no hardware: WirePlumber enumerates the host's ALSA cards, Bluetooth and cameras (HOME is this directory, so its config is read from here), and a
        // build host with a sound card then had a third capture device and a default source of its own: tests of "two sources and none chosen" found that one too.
        // The graph is only the nodes the test adds.
        let conf = me.dir.join(".config/wireplumber/wireplumber.conf.d");
        std::fs::create_dir_all(&conf).unwrap();
        std::fs::write(conf.join("90-hermetic.conf"), NO_HARDWARE).unwrap();
        let wp = spawn("wireplumber", &[], "wireplumber.log");
        me.children.push(wp);
        if crate::service_cli::available("pipewire-pulse") {
            let pp = spawn("pipewire-pulse", &[], "pipewire-pulse.log");
            me.children.push(pp);
            me.wait_for(|| me.dir.join("pulse/native").exists(), "pipewire-pulse");
        }
        for s in sinks {
            me.add_node(s, "Audio/Sink");
        }
        for s in sources {
            me.add_node(s, "Audio/Source");
        }
        // WirePlumber picks defaults and publishes the graph asynchronously
        me.wait_for(|| sinks.is_empty() || me.status().contains("Sinks:") && sinks.iter().all(|s| me.status().contains(&description(s))), "the sinks in wpctl status");
        me
    }

    /// The environment of a client of this PipeWire (what Settings' commands and the test's own tools run with).
    pub fn env(&self) -> Vec<(String, String)> {
        let d = self.dir.display().to_string();
        vec![
            ("XDG_RUNTIME_DIR".into(), d.clone()),
            ("PIPEWIRE_RUNTIME_DIR".into(), d.clone()),
            ("PULSE_RUNTIME_PATH".into(), format!("{d}/pulse")),
            ("PULSE_SERVER".into(), format!("unix:{d}/pulse/native")),
            ("DBUS_SESSION_BUS_ADDRESS".into(), format!("unix:path={d}/bus")),
            ("LC_ALL".into(), "C".into()),
        ]
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn wait_for(&self, mut ready: impl FnMut() -> bool, what: &str) {
        let t = Instant::now();
        while !ready() {
            assert!(t.elapsed() < Duration::from_secs(15), "timed out waiting for {what}");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// A command that runs in this PipeWire's environment.
    pub fn tool(&self, program: &str) -> Command {
        let mut c = Command::new(program);
        c.env_clear().envs(self.env()).env("PATH", std::env::var_os("PATH").unwrap_or_default());
        c
    }

    pub fn status(&self) -> String {
        self.tool("wpctl").arg("status").output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default()
    }

    /// Add a null sink (`Audio/Sink`) or a virtual source (`Audio/Source`); it stays until `remove_node`.
    pub fn add_node(&self, name: &str, class: &str) {
        self.add_node_with(name, class, "");
    }

    /// `add_node` with extra creation properties, e.g. `node.param.Props={ channelVolumes=[0.125 0.125] }` (a node that starts
    /// at volume 0.50 as `wpctl` reports it: PipeWire's channel volumes are the cube of that).
    pub fn add_node_with(&self, name: &str, class: &str, extra: &str) {
        let props = format!(
            "{{ factory.name=support.null-audio-sink node.name={name} node.description=\"{}\" media.class={class} object.linger=true audio.position=[FL FR] {extra} }}",
            description(name)
        );
        let o = self.tool("pw-cli").args(["create-node", "adapter", &props]).output().expect("pw-cli");
        assert!(o.status.success(), "pw-cli create-node {name}: {}", String::from_utf8_lossy(&o.stderr));
    }

    /// The global id of the node called `name`, if the graph has it.
    pub fn node_id(&self, name: &str) -> Option<u32> {
        let dump = self.tool("pw-dump").output().ok()?;
        let v: serde_json::Value = serde_json::from_slice(&dump.stdout).ok()?;
        v.as_array()?.iter().find(|o| o["type"] == "PipeWire:Interface:Node" && o["info"]["props"]["node.name"] == name).and_then(|o| o["id"].as_u64()).map(|i| i as u32)
    }

    /// The `Props` of a node as `pw-dump` reports them (volume, mute, channelVolumes).
 #[allow(dead_code)]
    pub fn node_props(&self, name: &str) -> Option<serde_json::Value> {
        let dump = self.tool("pw-dump").output().ok()?;
        let v: serde_json::Value = serde_json::from_slice(&dump.stdout).ok()?;
        let node = v.as_array()?.iter().find(|o| o["type"] == "PipeWire:Interface:Node" && o["info"]["props"]["node.name"] == name)?;
        node["info"]["params"]["Props"].as_array()?.iter().find(|p| p.get("mute").is_some() || p.get("channelVolumes").is_some()).cloned()
    }

    pub fn remove_node(&self, name: &str) {
        let id = self.node_id(name).unwrap_or_else(|| panic!("no node {name}"));
        let o = self.tool("pw-cli").args(["destroy", &id.to_string()]).output().expect("pw-cli");
        assert!(o.status.success(), "pw-cli destroy {name}: {}", String::from_utf8_lossy(&o.stderr));
    }

    /// Make `name` the default sink or source (what choosing it in Settings does through wpctl).
 #[allow(dead_code)]
    pub fn set_default(&self, name: &str) {
        let id = self.node_id(name).unwrap_or_else(|| panic!("no node {name}"));
        let o = self.tool("wpctl").args(["set-default", &id.to_string()]).output().expect("wpctl");
        assert!(o.status.success(), "wpctl set-default {name}: {}", String::from_utf8_lossy(&o.stderr));
    }

    /// Record the monitor of sink `sink` (or the source `sink`) into a raw f32 mono 16 kHz file until the returned child is killed.
    pub fn record(&self, target: &str, monitor: bool, file: &Path) -> Child {
        let mut c = self.tool("pw-record");
        c.args(["--target", target, "--raw", "--format", "f32", "--rate", "16000", "--channels", "1", "--latency", "50ms"]);
        if monitor {
            c.args(["-P", "stream.capture.sink=true"]);
        }
        c.arg("-").stdin(Stdio::null()).stdout(Stdio::from(std::fs::File::create(file).unwrap())).stderr(Stdio::null());
        c.spawn().expect("pw-record")
    }
}

/// The peak sample magnitude of a raw f32le file.
pub fn peak_of(file: &Path) -> f32 {
    let bytes = std::fs::read(file).unwrap_or_default();
    bytes.chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap()).abs()).filter(|v| v.is_finite()).fold(0.0, f32::max)
}

fn description(name: &str) -> String {
    name.to_string()
}

fn rand_tag() -> u32 {
    let mut b = [0u8; 4];
    if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
        use std::io::Read;
        let _ = f.read_exact(&mut b);
    }
    u32::from_le_bytes(b)
}

impl Drop for PrivatePipeWire {
    fn drop(&mut self) {
        crate::service_cli::set_test_env(None);
        // stop them by process id, newest first (pipewire-pulse, wireplumber, pipewire, the bus)
        for c in self.children.iter_mut().rev() {
            let _ = c.kill();
            let _ = c.wait();
        }
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}
