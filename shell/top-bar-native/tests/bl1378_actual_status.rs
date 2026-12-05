//! Production bar + real Wayland input, with an isolated wpctl/PipeWire sink fixture.
use sankasi_compositor::{
    inspect::A11y,
    state::{CompositorState, OutputConfig, ShellKind, ShellSurfaceId},
    wayland_socket::WaylandSocket,
};
use sankasi_top_bar_native::text::TextRenderer;
use serde_json::Value;
use std::{
    os::unix::fs::PermissionsExt,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};
use tiny_skia::Pixmap;
struct Process(Child);
impl Drop for Process {
fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
struct Environment(Vec<(&'static str, Option<std::ffi::OsString>)>);
impl Drop for Environment {
    fn drop(&mut self) {
        for (key, value) in &self.0 {
            if let Some(value) = value {
                std::env::set_var(key, value);
            } else {
                std::env::remove_var(key);
            }
        }
    }
}
struct Live {
    child: Process,
    socket: WaylandSocket,
    state: CompositorState,
    root: tempfile::TempDir,
    _env: Environment,
}
impl Live {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let runtime = root.path().join("runtime");
        std::fs::create_dir(&runtime).unwrap();
        let env = Environment(
            ["XDG_RUNTIME_DIR", "XDG_CONFIG_HOME", "HOME", "SANKASI_NO_XWAYLAND"]
                .into_iter()
                .map(|key| (key, sankasi_env::var_os(key)))
                .collect(),
        );
        std::env::set_var("XDG_RUNTIME_DIR", &runtime);
        std::env::set_var("XDG_CONFIG_HOME", root.path().join("config"));
        // BL2442: the theme is read from $HOME/.config/sankasi/desktop.json, and this test never set HOME: the bar wore whatever the
        // build host's real user last chose (a settings test run by another builder left "light" there at 05:19, so the dark-ink
        // glyph mask below could not match). The test has its own home, like the other real-bar tests.
        std::env::set_var("HOME", root.path());
        std::env::set_var("SANKASI_NO_XWAYLAND", "1");
        std::fs::create_dir_all(root.path().join("config/sankasi")).unwrap();
        std::fs::create_dir_all(root.path().join(".config/sankasi")).unwrap();
        for dir in ["config/sankasi", ".config/sankasi"] {
            std::fs::write(
                root.path().join(dir).join("desktop.json"),
                r#"{"theme_mode":"dark","theme":{"reduce_motion":true}}"#,
            )
            .unwrap();
        }
        std::fs::create_dir(root.path().join("bin")).unwrap();
        let command = root.path().join("bin/wpctl");
        std::fs::write(
            &command,
            r#"#!/usr/bin/python3
import fcntl,json,os,sys
from pathlib import Path
path=Path(os.environ['BL1378_AUDIO_STATE'])
args=sys.argv[1:]
with path.with_suffix('.lock').open('a') as lock:
 fcntl.flock(lock,fcntl.LOCK_EX)
 state=json.loads(path.read_text())
 rejected=False
 if args[:1]==['get-volume']:
  assert args==['get-volume','@DEFAULT_AUDIO_SINK@']
  print('Volume: %.2f%s'%(state['level']/100,' [MUTED]' if state['muted'] else ''))
 elif args[:1] in (['set-volume'],['set-mute']):
  assert args[1]=='@DEFAULT_AUDIO_SINK@',args
  state['calls'].append(args)
  if args[0]=='set-volume':
   rejected=path.with_suffix('.fail').exists()
   if not rejected: state['level']=int(args[2].rstrip('%'))
  else:
   assert args[2]=='0',args
   state['muted']=False
  temporary=path.with_suffix('.new')
  temporary.write_text(json.dumps(state));os.replace(temporary,path)
 if rejected:
  print('fixture sink rejected volume',file=sys.stderr);sys.exit(1)
"#,
        )
        .unwrap();
        std::fs::set_permissions(&command, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::write(
            root.path().join("audio.json"),
            r#"{"level":35,"muted":true,"calls":[]}"#,
        )
        .unwrap();
        std::fs::write(
            root.path().join("battery.info"),
            "  battery\n    present: yes\n    state: discharging\n    percentage: 63%\n",
        )
        .unwrap();
        let upower = root.path().join("bin/upower");
        std::fs::write(&upower, "#!/bin/sh\ncat \"$BL1378_BATTERY_INFO\"\n").unwrap();
        std::fs::set_permissions(&upower, std::fs::Permissions::from_mode(0o755)).unwrap();
        let output = OutputConfig {
            physical_size: (1280, 720),
            scale: 1.0,
            ..Default::default()
        };
        let state = CompositorState::new(output.clone());
        let mut socket = WaylandSocket::bind_with_output(&output).unwrap();
        socket.shell_filter_off_for_tests();
        let path = std::env::join_paths(
            std::iter::once(root.path().join("bin"))
                .chain(std::env::split_paths(&std::env::var_os("PATH").unwrap())),
        )
        .unwrap();
        let child = Command::new(env!("CARGO_BIN_EXE_sankasi-top-bar"))
            .env("WAYLAND_DISPLAY", socket.socket_path())
            .env("HOME", root.path())
            .env("PATH", path)
            .env("BL1378_BATTERY_INFO", root.path().join("battery.info"))
            .env("BL1378_AUDIO_STATE", root.path().join("audio.json"))
            .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(root.path().join("bar.log")).unwrap())
            .spawn()
            .unwrap();
        Self {
            child: Process(child),
            socket,
            state,
            root,
            _env: env,
        }
    }
    fn pump(&mut self) {
        self.socket.poll_clients(&mut self.state).unwrap();
        self.socket.sync_window_list(&self.state);
        self.socket.send_configures(&mut self.state);
        self.socket
            .send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &[]);
        assert!(
            self.child.0.try_wait().unwrap().is_none(),
            "bar exited: {}",
            std::fs::read_to_string(self.root.path().join("bar.log")).unwrap()
        );
    }
    #[track_caller]
    fn wait(&mut self, mut ready: impl FnMut(&mut Self) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            self.pump();
            if ready(self) {
                return;
            }
            assert!(
                Instant::now() < deadline,
                "bar/sink never reached expected state: {}\ntrees: {:?}\n{}",
                self.audio(),
                self.socket.inspect_surfaces(),
                std::fs::read_to_string(self.root.path().join("bar.log")).unwrap()
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    fn settle(&mut self) {
        let until = Instant::now() + Duration::from_millis(150);
        while Instant::now() < until {
            self.pump();
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    fn audio(&self) -> Value {
        serde_json::from_slice(&std::fs::read(self.root.path().join("audio.json")).unwrap())
            .unwrap()
    }
    fn calls(&self) -> usize {
        self.audio()["calls"].as_array().unwrap().len()
    }
    fn volume_node(&mut self, bar: ShellSurfaceId) -> Option<Value> {
        let trees = self.socket.inspect_surfaces();
        let A11y::Tree(tree) = trees.bands.get(&bar)? else {
            return None;
        };
        tree["children"]
            .as_array()?
            .iter()
            .find(|n| {
                n["key"].as_str().is_some_and(|k| k.starts_with("bar-"))
                    && n["name"].as_str().is_some_and(|n| n.starts_with("Volume"))
            })
            .cloned()
    }
}

fn layout(live: &Live) -> Option<Value> {
    serde_json::from_slice(
        &std::fs::read(live.root.path().join("runtime/sankasi/top-bar-layout.json")).ok()?,
    )
    .ok()
}
fn item(live: &Live, kind: &str) -> Option<Value> {
    layout(live)?
        .as_array()?
        .iter()
        .find(|v| v["kind"] == kind)
        .cloned()
}
fn wheel(live: &mut Live, bar: ShellSurfaceId, x: f64, v: Option<f64>, h: Option<f64>) {
    let r = live.state.shell_surfaces[&bar].geometry;
    live.socket.send_axis_to_layer(
        bar,
        (r.x, r.y),
        r.x as f64 + x,
        r.y as f64 + 14.0,
        &sankasi_compositor::state::ScrollEvent {
            source: sankasi_compositor::state::ScrollSource::Wheel,
            v,
            h,
            v120: None,
            h120: None,
        },
    );
}
fn assert_no_popup(live: &Live) {
    assert!(
        live.state
            .shell_surfaces
            .values()
            .all(|s| !s.namespace.contains("volume-menu")),
        "wheel must not open a volume popup"
    );
}
#[test]
fn bl1378_real_bar_battery_labels_and_wheel_adjustment_without_opening() {
    let mut live = Live::new();
    let mut bar = None;
    live.wait(|s| {
        bar = s
            .state
            .shell_surfaces
            .values()
            .find(|p| p.kind == ShellKind::TopBar && p.client_pixels.is_some())
            .map(|p| p.id);
        bar.is_some()
            && s.volume_node(bar.unwrap())
                .is_some_and(|n| n["name"] == "Volume: muted")
            && item(s, "power").is_some()
    });
    let bar = bar.unwrap();
    let x = item(&live, "volume").unwrap()["x"].as_f64().unwrap() + 14.0;
    // BL3575: use value 1.0 (one discrete notch) so the compositor delivers
    // exactly one axis event per call; larger values (10.0) can produce
    // multiple events that apply_wheel interprets as separate 5% steps.
    wheel(&mut live, bar, x, Some(-1.0), None);
    live.wait(|s| {
        s.audio()["level"] == 40
            && s.audio()["muted"] == false
            && s.volume_node(bar)
                .is_some_and(|n| n["name"] == "Volume: 40%")
    });
    assert_no_popup(&live);
    wheel(&mut live, bar, x, Some(1.0), None);
    live.wait(|s| {
        s.audio()["level"] == 35
            && s.volume_node(bar)
                .is_some_and(|n| n["name"] == "Volume: 35%")
    });
    assert_no_popup(&live);
    for _ in 0..20 {
        wheel(&mut live, bar, x, Some(-1.0), None);
        live.pump();
    }
    live.wait(|s| {
        s.audio()["level"] == 100
            && s.volume_node(bar)
                .is_some_and(|n| n["name"] == "Volume: 100%")
    });
    for _ in 0..25 {
        wheel(&mut live, bar, x, Some(1.0), None);
        live.pump();
    }
    live.wait(|s| {
        s.audio()["level"] == 0
            && s.volume_node(bar)
                .is_some_and(|n| n["name"] == "Volume: 0%")
    });
    for _ in 0..7 {
        wheel(&mut live, bar, x, Some(-1.0), None);
        live.pump();
    }
    // BL3575: settle after the final wheel batch to drain any pending axis
    // events from the bar's Wayland client queue before asserting the level.
    live.settle();
    live.wait(|s| {
        s.audio()["level"] == 35
            && s.volume_node(bar)
                .is_some_and(|n| n["name"] == "Volume: 35%")
    });
    assert_no_popup(&live);
    let calls = live.calls();
    wheel(&mut live, bar, x, None, Some(10.0));
    live.settle();
    assert_eq!(
        live.calls(),
        calls,
        "horizontal scrolling must not adjust volume"
    );
    wheel(&mut live, bar, 8.0, Some(-10.0), None);
    live.settle();
    assert_eq!(
        live.calls(),
        calls,
        "wheel away from volume must not adjust it"
    );
    std::fs::write(live.root.path().join("audio.fail"), b"reject").unwrap();
    wheel(&mut live, bar, x, Some(-10.0), None);
    live.wait(|s| s.calls() > calls);
    live.settle();
    assert_eq!(live.audio()["level"], 35);
    assert_no_popup(&live);
    assert!(
        live.volume_node(bar)
            .is_some_and(|n| n["name"] == "Volume: 35%"),
        "failed writes cannot change the acknowledged UI"
    );
    let mut measurements = Vec::new();
    for (percent, charging, present, visible) in [
        (20, false, true, false),
        (19, false, true, true),
        (63, false, true, false),
        (100, true, true, true),
        (0, false, false, false),
    ] {
        std::fs::write(
            live.root.path().join("battery.info"),
            format!(
                "  battery\n    present: {}\n    state: {}\n    percentage: {percent}%\n",
                if present { "yes" } else { "no" },
                if charging { "charging" } else { "discharging" }
            ),
        )
        .unwrap();
        live.wait(|s| {
            let trees = s.socket.inspect_surfaces();
            let Some(A11y::Tree(tree)) = trees.bands.get(&bar) else {
                return false;
            };
            tree["children"].as_array().unwrap().iter().any(|n| {
                n["name"].as_str().is_some_and(|n| {
                    if !present {
                        n == "Power"
                    } else {
                        // BL3323 (later than BL2420) names the battery button "<N>% battery[, <time> estimated]": the charging state is
                        // announced on change through an assertive live region, not in the name, so the name carries the percentage only
                        let _ = charging;
                        n.starts_with(&format!("{percent}% battery"))
                    }
                })
            })
        });
        live.settle();
        let p = item(&live, "power").unwrap();
        let w = p["w"].as_f64().unwrap();
        let x = p["x"].as_f64().unwrap();
        assert_eq!(
            w > 28.0,
            visible,
            "only <20% or charging reserves visible label width"
        );
        let cb = live.state.shell_surfaces[&bar]
            .client_pixels
            .as_ref()
            .unwrap();
        let mut matched = 0;
        if visible {
            let label = format!("{percent}%");
            let mut text = TextRenderer::new(13.0);
            let buffer = text.shape_line(&label);
            let tw = text.measure_width(&label);
            let mut mask = Pixmap::new(cb.width, cb.height).unwrap();
            // the production painter (draw_text_centred) starts the label at x + 32; the item is sized for the label, so that is its centre
            let _ = tw;
            let ox = (x as f32 + 32.0).round() as i32;
            // draw_text_centred uses a baseline based on the same 13px ascent.
            let oy = ((28.0 - 13.0) / 2.0 + 13.0 * 0.8_f32).round() as i32;
            text.draw_buffer(&mut mask, &buffer, ox, oy, [255; 3]);
            let fg = sankasi_ui::theme::Theme::dark().fg;
            let mut cores = 0;
            for (i, p) in mask.pixels().iter().enumerate() {
                if p.alpha() >= 240 {
                    cores += 1;
                    let actual = &cb.pixels[i * 4..i * 4 + 4];
                    matched += usize::from(
                        actual[3] >= 240 && (0..3).all(|c| actual[c].abs_diff(fg[c]) <= 16),
                    );
                }
            }
            assert!(
                cores > 3 && matched == cores,
                "real percentage glyph cores must match {label}: {matched}/{cores}"
            );
        }
        measurements.push(serde_json::json!({"percent":percent,"charging":charging,"present":present,"visible":visible,"width":w,"matched_cores":matched}));
        let out = std::env::temp_dir().join(format!("sankasi-bl1378-{}", std::process::id()));
        std::fs::create_dir_all(&out).unwrap();
        let mut png = Pixmap::new(cb.width, cb.height).unwrap();
        png.data_mut().copy_from_slice(&cb.pixels);
        png.save_png(out.join(format!("battery-{percent}-{charging}-{present}.png")))
            .unwrap();
        std::fs::write(
            out.join("measurements.json"),
            serde_json::to_vec_pretty(&measurements).unwrap(),
        )
        .unwrap();
        std::fs::write(
            out.join("audio-calls.json"),
            serde_json::to_vec_pretty(&live.audio()).unwrap(),
        )
        .unwrap();
        eprintln!("BL1378 evidence {}", out.display());
    }
}
