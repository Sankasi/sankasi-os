//! BL1006: load the real desktop preference, count real scheduler requests and paint endpoints.
use crate::{
    config::platform_files,
    state::{CompositorState, OutputConfig},
    windows::motion,
};
use std::ffi::OsString;
struct ConfigHome {
    _dir: tempfile::TempDir,
    old: Option<OsString>,
}
impl ConfigHome {
    fn new(reduced: bool) -> Self {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("sankasi")).unwrap();
        std::fs::write(
            dir.path().join("sankasi/desktop.json"),
            serde_json::json!({"reduce_motion":reduced,"reduce_transparency":true}).to_string(),
        )
        .unwrap();
        let old = std::env::var_os("XDG_CONFIG_HOME");
        std::env::set_var("XDG_CONFIG_HOME", dir.path());
        Self { _dir: dir, old }
    }
}
impl Drop for ConfigHome {
    fn drop(&mut self) {
        if let Some(old) = &self.old {
            std::env::set_var("XDG_CONFIG_HOME", old);
        } else {
            std::env::remove_var("XDG_CONFIG_HOME");
        }
    }
}
fn state() -> CompositorState {
    let cfg = platform_files::load_desktop_settings();
    let mut state = CompositorState::new(OutputConfig {
        physical_size: (640, 480),
        ..Default::default()
    });
    state.active_theme.motion.reduce_motion = false;
    platform_files::apply_live(&cfg, &mut state.display_modes, |slot, value| *slot = value);
    assert!(
        state.display_modes.reduced_motion,
        "the disk preference must reach the compositor"
    );
    state
}
#[test]
fn bl1006_desktop_json_unlock_requests_zero_animation_frames_and_paints_final_desktop() {
    let _guard = crate::home_guard();
    let _config = ConfigHome::new(true);
    let mut state = state();
    let clock = motion::freeze_clock();
    // Pin the first presentation ahead of wall time so slow initialization
    // cannot consume a broken 90ms fade before the assertion samples it.
    clock.advance(std::time::Duration::from_secs(60));
    state.lock_seen = true;
    let requests = (0..60).filter(|_| motion::tick(&mut state)).count();
    assert_eq!(
        requests, 0,
        "unlock must not request even one reduced-motion animation frame"
    );
    let expected = [71, 117, 163, 255].repeat(64 * 48);
    let mut frame = expected.clone();
    crate::shell::draw_session_fade(&mut frame, &state);
    assert_eq!(
        frame, expected,
        "the first unlock paint is the fully visible desktop"
    );
    save("unlock-endpoint", &frame, 64, 48);
    println!("BL1006 unlock: polls=60 animation_frames={requests} changed_channels=0");
}
fn save(name: &str, pixels: &[u8], w: u32, h: u32) {
    if let Some(dir) = std::env::var_os("SANKASI_BL1006_EVIDENCE") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        image::save_buffer(
            dir.join(format!("{name}.png")),
            pixels,
            w,
            h,
            image::ColorType::Rgba8,
        )
        .unwrap();
    }
}
fn window_frame(state: &CompositorState) -> Vec<u8> {
    let mut frame = [71, 117, 163, 255].repeat(640 * 480);
    motion::draw_windows(&mut frame, 640, 480, state, 1, true);
    frame
}
fn zero_frames(state: &mut CompositorState, label: &str) -> Vec<u8> {
    // BL1640 (fluid.md 15): under Reduce motion the action plays the 120 ms cross-fade; let it run out, then the final paint is static
    motion::tick(state); // a window with its first buffer starts its open here
    for m in state.motion.active.values_mut().chain(state.motion.ghosts.iter_mut()) {
        m.start = motion::now() - std::time::Duration::from_millis(500);
    }
    motion::tick(state);
    let first = window_frame(state);
    let mut requested = 0;
    for _ in 0..60 {
        requested += usize::from(motion::tick(state));
        assert_eq!(
            window_frame(state)
                .iter()
                .zip(&first)
                .filter(|(a, b)| a != b)
                .count(),
            0,
            "{label}: pixels changed after the required final paint"
        );
    }
    assert_eq!(requested, 0, "{label}: animation frame requests");
    println!("BL1006 {label}: polls=60 animation_frames={requested} changed_channels=0");
    save(label, &first, 640, 480);
    first
}
fn add_window(state: &mut CompositorState) -> crate::state::WindowId {
    use crate::state::{ClientBufferPixels, Rect, WindowId};
    let id = WindowId(1006);
    crate::windows::add_window(
        state,
        id,
        "BL1006".into(),
        Rect {
            x: 100,
            y: 100,
            width: 200,
            height: 140,
        },
        "bl1006.fixture".into(),
    );
    let ws = state.windows.get_mut(&id).unwrap();
    ws.chrome = false;
    ws.client_pixels = Some(ClientBufferPixels {
        width: 200,
        height: 140,
        scale: 1,
        pixels: [29, 191, 83, 255].repeat(200 * 140),
    });
    id
}
#[test]
fn bl1006_desktop_json_window_actions_have_final_pixels_and_zero_animation_frames() {
    let _guard = crate::home_guard();
    let _config = ConfigHome::new(true);
    let mut state = state();
    let _clock = motion::freeze_clock();
    let id = add_window(&mut state);
    // Compare two focused poses; new windows are not necessarily focused
    // until an activation request, whereas restore explicitly activates.
    crate::windows::activate(&mut state, id);
    let opened = zero_frames(&mut state, "open");
    assert!(
        opened.chunks_exact(4).any(|p| p[..3] == [29, 191, 83]),
        "open endpoint must contain actual client pixels"
    );
    crate::windows::minimize(&mut state, id);
    let minimized = zero_frames(&mut state, "minimize");
    assert!(!minimized.chunks_exact(4).any(|p| p[..3] == [29, 191, 83]));
    crate::windows::activate(&mut state, id);
    let restored = zero_frames(&mut state, "restore");
    assert_eq!(
        restored.iter().zip(&opened).filter(|(a, b)| a != b).count(),
        0,
        "restore reaches the original focused client pose immediately"
    );
    crate::windows::remove_window(&mut state, id);
    let closed = zero_frames(&mut state, "close");
    assert_eq!(
        closed
            .iter()
            .zip(&minimized)
            .filter(|(a, b)| a != b)
            .count(),
        0,
        "no closing ghost after removal"
    );
}
#[test]
fn bl1006_desktop_json_sleep_wake_endpoints_are_instant_and_static() {
    use crate::state::{Rect, SleepWakeState as W, WindowId};
    let _guard = crate::home_guard();
    let _config = ConfigHome::new(true);
    let mut state = state();
    crate::windows::add_window(
        &mut state,
        WindowId(1006),
        "trace".into(),
        Rect {
            x: 40,
            y: 40,
            width: 160,
            height: 100,
        },
        "bl1006.trace".into(),
    );
    // BL1640: the window's own open is a 120 ms cross-fade under Reduce motion; let it run out before the static endpoints
    for m in state.motion.active.values_mut().chain(state.motion.ghosts.iter_mut()) {
        m.start = motion::now() - std::time::Duration::from_millis(500);
    }
    motion::tick(&mut state);
    state.sleep_wake_state = W::FadingOut { start_ms: 1000 };
    assert!(state.advance_sleep_wake(1000));
    assert_eq!(state.sleep_wake_state, W::Suspended);
    let mut black = [71, 117, 163, 255].repeat(64 * 48);
    crate::shell::draw_session_fade(&mut black, &state);
    assert!(
        black.chunks_exact(4).all(|p| p == [0, 0, 0, 255]),
        "the protected endpoint must actually paint black"
    );
    let requests = (0..60).filter(|_| motion::tick(&mut state)).count();
    assert_eq!(requests, 0, "a protected static frame is not an animation");
    save("sleep-endpoint", &black, 64, 48);
    state.sleep_wake_state = W::WakingUp { start_ms: 2000 };
    assert!(state.advance_sleep_wake(2000));
    assert_eq!(state.sleep_wake_state, W::Awake);
    let expected = [71, 117, 163, 255].repeat(64 * 48);
    let mut frame = expected.clone();
    crate::shell::draw_session_fade(&mut frame, &state);
    assert_eq!(frame, expected);
    assert_eq!((0..60).filter(|_| motion::tick(&mut state)).count(), 0);
    assert!(
        state
            .animation_trace
            .iter()
            .all(|entry| entry.progress == 1.0 && entry.reduced_motion),
        "session trace contains no reduced intermediate pose"
    );
    save("wake-endpoint", &frame, 64, 48);
}
#[test]
fn bl1006_normal_motion_remains_animated_and_sleep_wake_keep_their_durations() {
    use crate::state::SleepWakeState as W;
    let _guard = crate::home_guard();
    let _config = ConfigHome::new(false);
    let cfg = platform_files::load_desktop_settings();
    assert!(!cfg.reduce_motion);
    let mut state = CompositorState::new(OutputConfig {
        physical_size: (640, 480),
        ..Default::default()
    });
    state.active_theme.motion.reduce_motion = false;
    platform_files::apply_live(&cfg, &mut state.display_modes, |slot, value| *slot = value);
    let clock = motion::freeze_clock();
    let _ = add_window(&mut state);
    assert!(
        motion::tick(&mut state),
        "positive control must schedule real normal-motion frames"
    );
    let first = window_frame(&state);
    save("normal-open-first", &first, 640, 480);
    clock.advance(std::time::Duration::from_millis(110));
    assert!(motion::tick(&mut state));
    let middle = window_frame(&state);
    assert!(
        middle != first,
        "positive control must actually animate pixels"
    );
    save("normal-open-mid", &middle, 640, 480);
    state.sleep_wake_state = W::FadingOut { start_ms: 1000 };
    assert!(!state.advance_sleep_wake(1149));
    assert!(state.advance_sleep_wake(1150));
    state.sleep_wake_state = W::WakingUp { start_ms: 2000 };
    assert!(!state.advance_sleep_wake(2199));
    assert!(state.advance_sleep_wake(2200));
}
#[test]
fn bl1006_live_desktop_preference_finishes_unlock_without_replaying_it() {
    let _guard = crate::home_guard();
    let config = ConfigHome::new(false);
    let mut state = CompositorState::new(OutputConfig {
        physical_size: (640, 480),
        ..Default::default()
    });
    state.active_theme.motion.reduce_motion = false;
    state.display_modes.reduced_motion = false;
    let clock = motion::freeze_clock();
    clock.advance(std::time::Duration::from_secs(60));
    state.lock_seen = true;
    assert!(motion::tick(&mut state));
    assert!(state.unlock_fade_at.is_some());
    for reduced in [true, false] {
        std::fs::write(
            config._dir.path().join("sankasi/desktop.json"),
            serde_json::json!({"reduce_motion":reduced}).to_string(),
        )
        .unwrap();
        let cfg = platform_files::load_desktop_settings();
        assert_eq!(cfg.reduce_motion, reduced);
        platform_files::apply_live(&cfg, &mut state.display_modes, |slot, value| *slot = value);
        assert_eq!(
            (0..60).filter(|_| motion::tick(&mut state)).count(),
            0,
            "live reduced change must settle; disabling it must not replay the retired fade"
        );
        assert!(state.unlock_fade_at.is_none());
    }
}
