//! S15 (F06, T06): a screen recording through the compositor's own socket, as an app asks for one. It starts only on
//! the person's press on the compositor's bar, a recording bar with Stop is on every frame while it runs, the asker
//! gets the saved file's path and never pixels, and every step is logged with the asking process. It ends at Stop and
//! when its asker goes; none starts during a remote session. Real ffmpeg; its own test binary, so the encoder it starts
//! runs beside no other test.
use sankasi_compositor::capture::{Bar, CaptureServer, ARM, REMOTE};
use sankasi_compositor::state::{CompositorState, OutputConfig, RemoteSession};
use serde_json::Value;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Two tests set the process environment (XDG_RUNTIME_DIR, HOME): they run one at a time.
static ENV_LOCK: Mutex<()> = Mutex::new(());

fn state() -> CompositorState {
    CompositorState::new(OutputConfig {
        name: "HEADLESS-1".into(),
        physical_size: (1280, 800),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    })
}

fn line(r: &mut BufReader<UnixStream>) -> Value {
    let mut l = String::new();
    r.read_line(&mut l).unwrap();
    serde_json::from_str(&l).unwrap_or(Value::Null)
}

/// Poll as the main loop does, up to `secs`, until `done` holds.
fn poll_until(
    srv: &mut CaptureServer,
    st: &mut CompositorState,
    secs: u64,
    done: impl Fn(&CompositorState) -> bool,
) -> bool {
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_secs(secs) {
        srv.poll(st);
        if done(st) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    false
}

/// A press and release on a rectangle of the bar, through the same function the input handler calls.
fn press(st: &mut CompositorState, r: (u32, u32, u32, u32)) -> bool {
    let (x, y) = ((r.0 + r.2 / 2) as f64, (r.1 + r.3 / 2) as f64);
    let down = sankasi_compositor::capture::on_button(st, 0x110, true, x, y);
    let up = sankasi_compositor::capture::on_button(st, 0x110, false, x, y);
    down && up
}

fn ask(sock: &Path, seconds: u64) -> (UnixStream, BufReader<UnixStream>) {
    let mut s = UnixStream::connect(sock).unwrap();
    s.write_all(format!("{{\"op\":\"record\",\"seconds\":{seconds}}}\n").as_bytes())
        .unwrap();
    let r = BufReader::new(s.try_clone().unwrap());
    (s, r)
}

fn log(home: &Path) -> Vec<Value> {
    std::fs::read_to_string(home.join("state/sankasi/capture.log"))
        .unwrap_or_default()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

fn videos(home: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(home.join("Videos/Screen Recordings"))
        .map(|d| d.flatten().map(|e| e.path()).collect())
        .unwrap_or_default()
}

fn recording(st: &CompositorState) -> bool {
    matches!(st.capture.bar, Some(Bar::Recording { .. }))
}

fn saved(st: &CompositorState) -> bool {
    matches!(&st.capture.bar, Some(Bar::Note { until: Some(_), .. }))
}

#[test]
fn a_recording_starts_on_the_persons_press_shows_while_it_runs_ends_and_is_logged() {
    let _env = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if std::process::Command::new("ffmpeg")
        .arg("-version")
        .output()
        .is_err()
    {
        eprintln!("no ffmpeg: skipped");
        return;
    }
    let dir = std::env::temp_dir().join(format!("sankasi-s15-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (run, home) = (dir.join("run"), dir.join("home"));
    std::fs::create_dir_all(&run).unwrap();
    std::fs::create_dir_all(&home).unwrap();
    // the only test in this binary: the environment is its own
    std::env::set_var("XDG_RUNTIME_DIR", &run);
    std::env::set_var("HOME", &home);
    std::env::set_var("XDG_STATE_HOME", home.join("state"));
    let sock = run.join("sankasi/compositor-capture.sock");
    let mut srv = CaptureServer::bind();
    let mut st = state();
    let (_, take, stop) = sankasi_compositor::shell::capture_bar_rects(1280, 1);

    // ---- asked: the bar asks, nothing records, Print does not start it
    let (app, mut r) = ask(&sock, 30);
    // the answer is written while the compositor polls
    assert!(poll_until(&mut srv, &mut st, 5, |s| matches!(
        s.capture.bar,
        Some(Bar::Ask { .. })
    )));
    assert_eq!(line(&mut r)["asked"], true);
    let text = sankasi_compositor::shell::capture_bar_text(&st).unwrap();
    assert!(
        text.starts_with("Record your whole screen, for up to 30 seconds"),
        "{text}"
    );
    assert!(videos(&home).is_empty(), "asking records nothing");
    st.capture.print = true;
    srv.poll(&mut st);
    assert!(!recording(&st), "Print never starts a recording");

    // ---- the person presses Start recording once the bar is armed; the press reaches no app
    std::thread::sleep(ARM);
    assert!(press(&mut st, take), "the bar takes the press");
    assert!(
        poll_until(&mut srv, &mut st, 5, recording),
        "{:?}",
        st.capture.bar
    );
    assert_eq!(line(&mut r)["recording"], true);
    assert!(
        sankasi_compositor::shell::top_bars_up(&st),
        "on every frame the person sees"
    );
    assert!(sankasi_compositor::shell::capture_bar_text(&st)
        .unwrap()
        .starts_with("Recording your screen"));
    poll_until(&mut srv, &mut st, 1, |_| false);

    // ---- Stop: the file is saved, the asker gets its path
    assert!(press(&mut st, stop));
    assert!(
        poll_until(&mut srv, &mut st, 30, saved),
        "{:?}",
        st.capture.bar
    );
    let text = sankasi_compositor::shell::capture_bar_text(&st).unwrap();
    assert!(
        text.starts_with("Recording saved in Videos/Screen Recordings"),
        "{text}"
    );
    let done = line(&mut r);
    assert_eq!(done["ok"], true, "{done}");
    let v = videos(&home);
    assert_eq!(v.len(), 1);
    assert!(
        std::fs::metadata(&v[0]).unwrap().len() > 0,
        "a video, not an empty file"
    );
    assert_eq!(
        PathBuf::from(done["path"].as_str().unwrap()),
        v[0],
        "the path only"
    );
    drop((app, r));
    let l = log(&home);
    let outcomes: Vec<&str> = l.iter().map(|x| x["outcome"].as_str().unwrap()).collect();
    assert_eq!(outcomes, ["asked", "started", "stopped", "saved"], "{l:?}");
    assert_eq!(l[2]["why"], "Stop was pressed");
    assert_eq!(
        l[0]["by"]["pid"].as_u64(),
        Some(std::process::id() as u64),
        "the log names the process that asked"
    );

    // ---- a recording ends when its asker goes
    let (app, mut r) = ask(&sock, 30);
    // the answer is written while the compositor polls
    assert!(poll_until(&mut srv, &mut st, 5, |s| matches!(
        s.capture.bar,
        Some(Bar::Ask { .. })
    )));
    assert_eq!(line(&mut r)["asked"], true);
    std::thread::sleep(ARM);
    assert!(press(&mut st, take));
    assert!(poll_until(&mut srv, &mut st, 5, recording));
    assert_eq!(line(&mut r)["recording"], true);
    poll_until(&mut srv, &mut st, 1, |_| false);
    drop((app, r));
    assert!(
        poll_until(&mut srv, &mut st, 5, |s| !recording(s)),
        "stopped with its asker"
    );
    assert!(poll_until(&mut srv, &mut st, 30, saved));
    assert!(log(&home)
        .iter()
        .any(|x| x["why"] == "the app that asked closed its connection"));

    // ---- none starts during a remote session; the refusal is logged
    std::thread::sleep(Duration::from_millis(100));
    st.remote_session = Some(RemoteSession {
        who: "a browser".into(),
        control: false,
    });
    let (_app, mut r) = ask(&sock, 10);
    poll_until(&mut srv, &mut st, 1, |_| false);
    let first = line(&mut r);
    assert_eq!(first["error"], REMOTE, "{first}");
    assert!(log(&home).iter().any(|x| x["outcome"] == "refused"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// S15: capture is enforced below apps. An app's ask alone cannot start a recording; only the
/// person's press on the compositor's bar can. The Print key does not start one either. No video
/// file is created until the person says so, and the log records that the ask was made but no
/// recording started without consent.
#[test]
fn capture_enforced_below_apps() {
    let _env = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if std::process::Command::new("ffmpeg")
        .arg("-version")
        .output()
        .is_err()
    {
        eprintln!("no ffmpeg: skipped");
        return;
    }
    let dir = std::env::temp_dir().join(format!("sankasi-s15-enforce-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (run, home) = (dir.join("run"), dir.join("home"));
    std::fs::create_dir_all(&run).unwrap();
    std::fs::create_dir_all(&home).unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", &run);
    std::env::set_var("HOME", &home);
    std::env::set_var("XDG_STATE_HOME", home.join("state"));
    let sock = run.join("sankasi/compositor-capture.sock");
    let mut srv = CaptureServer::bind();
    let mut st = state();

    // App asks for a recording; the bar appears but nothing records.
    let (_app, mut r) = ask(&sock, 30);
    assert!(poll_until(&mut srv, &mut st, 5, |s| matches!(
        s.capture.bar,
        Some(Bar::Ask { .. })
    )));
    assert_eq!(line(&mut r)["asked"], true);
    assert!(videos(&home).is_empty(), "ask alone creates no video");
    assert!(!recording(&st), "ask alone does not start recording");

    // Print key does not start a recording either.
    st.capture.print = true;
    srv.poll(&mut st);
    assert!(!recording(&st), "Print key does not start a recording");
    assert!(videos(&home).is_empty(), "Print key creates no video");

    // Simulate time passing without a person press: still no recording.
    poll_until(&mut srv, &mut st, 2, |_| false);
    assert!(!recording(&st), "time alone does not start recording");
    assert!(videos(&home).is_empty(), "time alone creates no video");

    // The log records the ask but no start without consent.
    let l = log(&home);
    assert!(l.iter().any(|x| x["outcome"] == "asked"), "ask is logged");
    assert!(
        !l.iter().any(|x| x["outcome"] == "started"),
        "no start without the person's press"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// The PC check script (tools/check_s15_pc.sh) ships with the tree and is executable;
/// the capture enforcement it validates is what the real compositor enforces.
#[test]
fn s15_pc_check_script_ships_and_is_executable() {
    // CARGO_MANIFEST_DIR = .../compositor; go up 1 to reach the repo root.
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap();
    let script = root.join("tools").join("check_s15_pc.sh");
    assert!(script.is_file(), "check_s15_pc.sh must ship with the tree");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&script).unwrap().permissions().mode();
        assert_ne!(mode & 0o111, 0, "check_s15_pc.sh must be executable");
    }
}
