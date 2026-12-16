//! BL2090: the Sound pane's microphone group against a real PipeWire graph (a private daemon with null sources): no
//! sources shows no rows and the recovery line; sources without a default offer "Choose input device" and no slider or
//! meter; selecting a source enables the slider and the meter; unplugging the source returns to the zero state within 2 s.
use super::*;
use crate::sound::{InputAvailability, SoundState};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

struct Graph {
    dir: std::path::PathBuf,
    daemons: Vec<Child>,
}

impl Graph {
    fn start() -> Option<Graph> {
        for bin in ["pipewire", "wireplumber", "wpctl", "pw-cli"] {
            if Command::new(bin).arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_err() {
                eprintln!("bl2090: {bin} is not installed, the real-graph test is skipped");
                return None;
            }
        }
        let dir = std::env::temp_dir().join(format!("bl2090-pw-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // wpctl as the pane runs it, pointed at the private graph
        let wrapper = dir.join("wpctl");
        std::fs::write(&wrapper, format!("#!/bin/sh\nexport PIPEWIRE_RUNTIME_DIR={d} XDG_RUNTIME_DIR={d}\nexec wpctl \"$@\"\n", d = dir.display())).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let conf = dir.join(".config/wireplumber/wireplumber.conf.d");
        std::fs::create_dir_all(&conf).unwrap();
        std::fs::write(conf.join("90-hermetic.conf"), crate::pipewire_harness::NO_HARDWARE).unwrap();
        let mut g = Graph { dir, daemons: Vec::new() };
        g.daemons.push(g.spawn("pipewire"));
        let deadline = Instant::now() + sankasi_test_timing::scaled(Duration::from_secs(10));
        while !g.dir.join("pipewire-0").exists() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(g.dir.join("pipewire-0").exists(), "the private PipeWire daemon came up");
        crate::tenv::set_var("SANKASI_TEST_SERVICE_WPCTL", wrapper.to_string_lossy().to_string());
        Some(g)
    }

    /// BL9942: a home of its own, no hardware and no session bus. WirePlumber on the person's own bus took their sound card
    /// from the running one for as long as this test ran, and their saved routes were written again.
    fn spawn(&self, bin: &str) -> Child {
        Command::new(bin)
            .env("PIPEWIRE_RUNTIME_DIR", &self.dir)
            .env("XDG_RUNTIME_DIR", &self.dir)
            .env("HOME", &self.dir)
            .env("DBUS_SESSION_BUS_ADDRESS", format!("unix:path={}/no-bus", self.dir.display()))
            .env_remove("XDG_CONFIG_HOME")
            .env_remove("XDG_STATE_HOME")
            .env_remove("XDG_DATA_HOME")
            .env_remove("XDG_CACHE_HOME")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap_or_else(|e| panic!("{bin}: {e}"))
    }

    fn pw_cli(&self, args: &[&str]) {
        let st = Command::new("pw-cli").args(args).env("PIPEWIRE_RUNTIME_DIR", &self.dir).env("XDG_RUNTIME_DIR", &self.dir).stdout(Stdio::null()).status().unwrap();
        assert!(st.success(), "pw-cli {args:?}");
    }

    /// A null audio source (what pw-loopback style capture-only nodes look like to the pane).
    fn plug_source(&self, name: &str, description: &str) {
        let props = format!("{{ factory.name=support.null-audio-sink node.name={name} node.description=\"{description}\" media.class=Audio/Source object.linger=1 audio.position=[FL FR] }}");
        self.pw_cli(&["create-node", "adapter", &props]);
    }
}

impl Drop for Graph {
    fn drop(&mut self) {
        // our own children, by handle
        for c in &mut self.daemons {
            let _ = c.kill();
            let _ = c.wait();
        }
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

struct Frame {
    items: Vec<SoundItem>,
}

fn render(state: &SoundState) -> Frame {
    SOUND_LAYOUT.with(|l| l.borrow_mut().clear());
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut px = Renderer::new(900, 1500);
    px.clear(theme.bg);
    hits::clear();
    draw_sound_state(&mut px, &theme, &mut font, 272, 60, 596, state);
    Frame { items: SOUND_LAYOUT.with(|l| l.borrow().clone()) }
}

fn wait_for(what: &str, within: Duration, mut ok: impl FnMut(&SoundState) -> bool) -> (SoundState, Duration) {
    let t0 = Instant::now();
    loop {
        let s = crate::sound::get_state();
        if ok(&s) {
            return (s, t0.elapsed());
        }
        assert!(t0.elapsed() < within, "{what}: not reached within {within:?}; inputs {:?}, default {:?}", s.inputs.iter().map(|d| d.name.clone()).collect::<Vec<_>>(), s.default_input);
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn bl2090_real_pipewire_graph_zero_sources_none_selected_selected_and_unplugged() {
    let Some(g) = Graph::start() else { return };
    // 1: zero sources: no input rows, the recovery line, no action, no slider or meter
    let (zero, _) = wait_for("zero sources", sankasi_test_timing::scaled(Duration::from_secs(10)), |s| s.capture_sources().is_empty());
    assert_eq!(zero.input_availability(), InputAvailability::None);
    let f = render(&zero);
    assert!(f.items.iter().any(|i| matches!(i, SoundItem::Helper(n, _, t) if n == "input" && t == "No input device detected")), "the recovery line");
    assert!(!f.items.iter().any(|i| matches!(i, SoundItem::Action(l, ..) if l == "Choose input device") || matches!(i, SoundItem::MeterBar(..))), "nothing to choose, no meter"); // BL9005: output rows keep their own Test actions
    assert!(!hits::all().iter().any(|h| matches!(h.act, Act::ChooseInputDevice(_) | Act::InputVolume { .. })));

    // 2: a source exists but none is the default (no session manager has chosen one): Choose input device, no slider or meter
    g.plug_source("bl2090_mic", "BL2090 Test Microphone");
    let (listed, _) = wait_for("a source appears", sankasi_test_timing::scaled(Duration::from_secs(10)), |s| !s.capture_sources().is_empty());
    assert_eq!(listed.input_availability(), InputAvailability::NoneSelected, "no default yet: {:?}", listed.default_input);
    let f = render(&listed);
    assert!(f.items.iter().any(|i| matches!(i, SoundItem::Action(l, ..) if l == "Choose input device")), "the action is offered");
    assert!(!f.items.iter().any(|i| matches!(i, SoundItem::MeterBar(..))), "no meter before a selection");
    assert!(!hits::all().iter().any(|h| matches!(h.act, Act::InputVolume { .. })), "no slider before a selection");
    assert!(f.items.iter().any(|i| matches!(i, SoundItem::Helper(n, _, t) if n == "input" && t == "No input device selected")));
    let id = listed.capture_sources()[0].id.clone();

    // 3: the session manager is up and the person picks the source through the pane's action: slider and meter appear
    let mut wp = g.spawn("wireplumber");
    let (_, _) = wait_for("the session manager serves defaults", sankasi_test_timing::scaled(Duration::from_secs(15)), |s| s.default_input.is_some() || crate::sound::set_default_device(&id).is_ok());
    hits::perform(&Act::ChooseInputDevice(id.clone())).expect("Choose input device");
    let (ready, _) = wait_for("the source is the default", sankasi_test_timing::scaled(Duration::from_secs(10)), |s| s.input_availability() == InputAvailability::Ready);
    let f = render(&ready);
    assert!(f.items.iter().any(|i| matches!(i, SoundItem::MeterBar(..))), "the meter is drawn once a source is selected");
    assert!(f.items.iter().any(|i| matches!(i, SoundItem::Slider(n, ..) if n == "input")), "and the slider");
    assert!(!f.items.iter().any(|i| matches!(i, SoundItem::Action(l, ..) if l == "Choose input device")), "no recovery action while selected (Test Mic, BL3092, is not a recovery action)");

    // 4: unplug: back to the zero state within 2 s
    g.pw_cli(&["destroy", &id]);
    let (gone, took) = wait_for("unplug", sankasi_test_timing::scaled(Duration::from_secs(2)), |s| s.input_availability() == InputAvailability::None);
    assert!(took <= Duration::from_secs(2), "the zero state came back in {took:?}");
    let f = render(&gone);
    assert!(f.items.iter().any(|i| matches!(i, SoundItem::Helper(n, _, t) if n == "input" && t == "No input device detected")));
    assert!(!f.items.iter().any(|i| matches!(i, SoundItem::MeterBar(..))));
    let _ = wp.kill();
    let _ = wp.wait();
}
