//! Production bar + real Wayland input, with an isolated wpctl/PipeWire sink fixture.
use sankasi_compositor::{
    inspect::A11y,
    state::{CompositorState, OutputConfig, ShellKind, ShellSurfaceId},
    wayland_socket::WaylandSocket,
};
use sankasi_top_bar_native::volume_slider::volume_track;
use serde_json::Value;
use std::{
    os::unix::fs::PermissionsExt,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};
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
            [
                "HOME",
                "XDG_RUNTIME_DIR",
                "XDG_CONFIG_HOME",
                "SANKASI_NO_XWAYLAND",
            ]
            .into_iter()
            .map(|key| (key, sankasi_env::var_os(key)))
            .collect(),
        );
        std::env::set_var("HOME", root.path());
        std::env::set_var("XDG_RUNTIME_DIR", &runtime);
        std::env::set_var("XDG_CONFIG_HOME", root.path().join("config"));
        std::env::set_var("SANKASI_NO_XWAYLAND", "1");
        std::fs::create_dir_all(root.path().join("config/sankasi")).unwrap();
        std::fs::write(
            root.path().join("config/sankasi/desktop.json"),
            r#"{"theme_mode":"dark","theme":{"reduce_motion":true}}"#,
        )
        .unwrap();
        std::fs::create_dir(root.path().join("bin")).unwrap();
        let command = root.path().join("bin/wpctl");
        std::fs::write(
            &command,
            r#"#!/usr/bin/python3
import fcntl,json,os,sys
from pathlib import Path
path=Path(os.environ['BL1141_AUDIO_STATE'])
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
            .env("PATH", path)
            .env("BL1141_AUDIO_STATE", root.path().join("audio.json"))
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
    fn pointer(&mut self, id: ShellSurfaceId, x: f64, y: f64, button: Option<(u32, bool)>) {
        let rect = self.state.shell_surfaces[&id].geometry;
        self.socket.send_pointer_to_layer(
            id,
            (rect.x, rect.y),
            rect.x as f64 + x,
            rect.y as f64 + y,
            button,
        );
    }
    fn level(&mut self, bar: ShellSurfaceId, popup: ShellSurfaceId, level: u8) {
        self.wait(|s| {
            if s.audio()["level"] != level || s.audio()["muted"] != false {
                return false;
            }
            if s.volume_node(bar)
                .is_none_or(|n| n["name"] != format!("Volume: {level}%"))
            {
                return false;
            }
            let Some(cb) = s
                .state
                .shell_surfaces
                .get(&popup)
                .and_then(|p| p.client_pixels.as_ref())
            else {
                return false;
            };
            let track = volume_track(s.state.shell_surfaces[&popup].geometry.width as f32);
            // Toolkit keeps the whole thumb inside the track at 0% and 100%.
            let radius = sankasi_toolkit::controls::spec::slider_thumb() / 2.0;
            let (x, y) = (
                track
                    .thumb_x(level)
                    .clamp(track.x + radius, track.x + track.w - radius)
                    .round() as u32,
                (track.row_top + track.row_h / 2.0).round() as u32,
            );
            let at = ((y * cb.width + x) * 4) as usize;
            cb.pixels[at..at + 3].iter().all(|c| *c >= 220) && cb.pixels[at + 3] == 255
        });
    }
}
#[test]
fn bl1141_real_popup_drag_updates_sink_unmutes_and_stays_captured_until_release() {
    let mut live = Live::new();
    let mut bar = None;
    live.wait(|s| {
        bar = s
            .state
            .shell_surfaces
            .values()
            .find(|s| s.kind == ShellKind::TopBar && s.client_pixels.is_some())
            .map(|s| s.id);
        bar.is_some()
            && s.volume_node(bar.unwrap())
                .is_some_and(|n| n["name"] == "Volume: muted")
    });
    let bar = bar.unwrap();
    let node = live.volume_node(bar).unwrap();
    let x = node["x"].as_f64().unwrap() + node["w"].as_f64().unwrap() / 2.0;
    live.pointer(bar, x, 14.0, Some((0x110, true)));
    live.pointer(bar, x, 14.0, Some((0x110, false)));
    let mut popup = None;
    live.wait(|s| {
        popup = s
            .state
            .shell_surfaces
            .values()
            .find(|s| s.namespace == "sankasi-volume-menu" && s.client_pixels.is_some())
            .map(|s| s.id);
        popup.is_some()
    });
    let popup = popup.unwrap();
    let track = volume_track(live.state.shell_surfaces[&popup].geometry.width as f32);
    let y = (track.row_top + track.row_h / 2.0) as f64;
    live.pointer(popup, track.thumb_x(25) as f64, y, Some((0x110, true)));
    live.level(bar, popup, 25);
    assert_eq!(
        live.audio()["calls"],
        serde_json::json!([
            ["set-volume", "@DEFAULT_AUDIO_SINK@", "25%"],
            ["set-mute", "@DEFAULT_AUDIO_SINK@", "0"]
        ])
    );
    // The pointer may stray far vertically while its original slider owns the grab.
    live.pointer(popup, track.thumb_x(75) as f64, y + 200.0, None);
    live.level(bar, popup, 75);
    live.pointer(popup, -50.0, y + 200.0, None);
    live.level(bar, popup, 0);
    live.pointer(popup, 400.0, y + 200.0, None);
    live.level(bar, popup, 100);
    live.pointer(
        popup,
        track.thumb_x(75) as f64,
        y + 200.0,
        Some((0x110, false)),
    );
    live.level(bar, popup, 75);
    let calls = live.calls();
    live.pointer(popup, track.thumb_x(10) as f64, y, None);
    live.settle();
    assert_eq!(
        live.calls(),
        calls,
        "released pointer must not write volume"
    );
    // Holding another part of the popup must not start a slider drag later.
    live.pointer(popup, 30.0, 20.0, Some((0x110, true)));
    live.pointer(popup, track.thumb_x(10) as f64, y, None);
    live.pointer(popup, track.thumb_x(10) as f64, y, Some((0x110, false)));
    live.settle();
    assert_eq!(
        live.calls(),
        calls,
        "a press outside the slider must not capture it"
    );
    live.pointer(popup, track.thumb_x(10) as f64, y, Some((0x111, true)));
    live.pointer(popup, track.thumb_x(10) as f64, y, Some((0x111, false)));
    live.settle();
    assert_eq!(live.calls(), calls, "right clicks must not change volume");
    // The UI cannot claim a value the PipeWire command rejected.
    std::fs::write(live.root.path().join("audio.fail"), b"reject").unwrap();
    live.pointer(popup, track.thumb_x(40) as f64, y, Some((0x110, true)));
    live.wait(|s| s.calls() > calls);
    live.pointer(popup, track.thumb_x(40) as f64, y, Some((0x110, false)));
    live.settle();
    live.level(bar, popup, 75);
    assert!(
        live.state.shell_surfaces.contains_key(&popup),
        "volume changes keep the popover open"
    );
}
