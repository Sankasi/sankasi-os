//! BL153: VLC (Qt) plays a test video; frames change across captures.
//!
//! Launches vlc with a short test video against the headless compositor
//! via WAYLAND_DISPLAY and verifies:
//! 1. The window maps and receives a configure with pixel data
//! 2. Pixel content changes between two captures taken ~500ms apart,
//!    proving VLC is actively rendering new video frames
//!
//! When SANKASI_REAL_APPS=1 and vlc is missing, the test FAILS (not skips).
//! Install with: sudo apt-get install vlc
//!
//! Test video is expected at /tmp/bl153_test_video.mp4.
//! Generate with: ffmpeg -y -f lavfi -i "testsrc=duration=3:size=320x240:rate=10"
//!                -c:v libx264 -pix_fmt yuv420p /tmp/bl153_test_video.mp4

#![cfg(feature = "wayland")]

use sankasi_compositor::state::{CompositorState, OutputConfig};
use sankasi_compositor::wayland_socket::WaylandSocket;
use serial_test::serial;
use std::process::{Child, Command};
use std::time::{Duration, Instant};

/// Pump the compositor until `done` returns true or timeout elapses.
fn pump(
    sock: &mut WaylandSocket,
    state: &mut CompositorState,
    timeout: Duration,
    done: impl Fn(&CompositorState) -> bool,
) -> bool {
    let t0 = Instant::now();
    while t0.elapsed() < timeout {
        sock.poll_clients(state).unwrap();
        if done(state) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    false
}

const VLC_BIN: &str = "/usr/bin/vlc";
const TEST_VIDEO: &str = "/tmp/bl153_test_video.mp4";

fn require_real_apps() -> bool {
    std::env::var("SANKASI_REAL_APPS")
        .map(|v| v == "1" || v == "true")
        .unwrap_or(false)
}

fn setup_headless(tag: &str) -> (String, CompositorState, WaylandSocket, std::path::PathBuf) {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let seq = COUNTER.fetch_add(1, Ordering::SeqCst);
    let rt = std::env::temp_dir().join(format!(
        "sankasi-bl153-{}-{}-{}",
        tag,
        std::process::id(),
        seq
    ));
    let _ = std::fs::remove_dir_all(&rt);
    std::fs::create_dir_all(&rt).unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", &rt);

    let out = OutputConfig {
        name: "HEADLESS-1".into(),
        physical_size: (1280, 800),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    let state = CompositorState::new(out.clone());
    let sock = WaylandSocket::bind_with_output(&out).unwrap();
    let socket_name = sock
        .socket_path()
        .file_name()
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();

    (socket_name, state, sock, rt)
}

/// Compute the number of pixels that differ between two RGBA buffers.
/// Returns (changed_pixels, total_pixels, change_fraction).
fn pixel_diff(a: &[u8], b: &[u8]) -> (usize, usize, f64) {
    assert_eq!(a.len(), b.len(), "pixel buffers must be same size");
    let total = a.len() / 4;
    let mut changed = 0usize;
    for i in (0..a.len()).step_by(4) {
        if a[i] != b[i] || a[i + 1] != b[i + 1] || a[i + 2] != b[i + 2] {
            changed += 1;
        }
    }
    let fraction = if total > 0 {
        changed as f64 / total as f64
    } else {
        0.0
    };
    (changed, total, fraction)
}

#[test]
#[serial]
fn bl153_vlc_video_renders_and_updates_frames() {
    // Fail (not skip) when SANKASI_REAL_APPS=1 and vlc is missing.
    if !std::path::Path::new(VLC_BIN).exists() {
        if require_real_apps() {
            panic!(
                "SANKASI_REAL_APPS=1 but {} not found.\n\
                 Install with: sudo apt-get install vlc",
                VLC_BIN
            );
        }
        eprintln!("SKIP: {} not found", VLC_BIN);
        return;
    }
    if !std::path::Path::new(TEST_VIDEO).exists() {
        if require_real_apps() {
            panic!(
                "SANKASI_REAL_APPS=1 but {} not found.\n\
                 Generate with: ffmpeg -y -f lavfi -i \
                 \"testsrc=duration=3:size=320x240:rate=10\" \
                 -c:v libx264 -pix_fmt yuv420p {}",
                TEST_VIDEO, TEST_VIDEO
            );
        }
        eprintln!("SKIP: {} not found", TEST_VIDEO);
        return;
    }

    let (socket_name, mut state, mut sock, rt) = setup_headless("vlc-video");

    // VLC flags:
    //   --no-video-title-show   suppress title overlay on video start
    //   --no-osd                disable on-screen display
    //   --no-audio              no audio output needed for headless test
    //   --loop                  loop the video so we can capture two distinct frames
    //   --play-and-exit         quit after playback (combined with --loop this keeps playing)
    //   --intf dummy            no GUI interface; pure video output
    //   --vout wl_shm           force Wayland SHM output for headless compatibility
    let mut child: Child = Command::new(VLC_BIN)
        .args([
            "--no-video-title-show",
            "--no-osd",
            "--no-audio",
            "--loop",
            "--intf", "dummy",
            "--vout", "wl_shm",
            "--no-stats",
            "--no-snapshot-preview",
            TEST_VIDEO,
        ])
        .env("WAYLAND_DISPLAY", &socket_name)
        .env("XDG_RUNTIME_DIR", &rt)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("failed to spawn vlc");

    // Phase 1: wait for VLC to map a window with pixel data.
    let has_pixels = pump(&mut sock, &mut state, Duration::from_secs(20), |s| {
        s.windows.values().any(|w| {
            w.client_pixels
                .as_ref()
                .map(|p| !p.pixels.is_empty())
                .unwrap_or(false)
        })
    });

    let window_info: Vec<(String, String, bool, Option<(u32, u32, usize)>)> = state
        .windows
        .values()
        .map(|w| {
            let px = w
                .client_pixels
                .as_ref()
                .map(|p| (p.width, p.height, p.pixels.len()));
            (w.app_id.clone(), w.title.clone(), w.client_pixels.is_some(), px)
        })
        .collect();

    if !has_pixels {
        let _ = child.kill();
        let _ = child.wait();
        panic!(
            "VLC did not commit a non-empty buffer within 20s.\nWindows seen: {:?}\n\
             VLC cannot render video on Sankasi.",
            window_info
        );
    }

    // Capture frame 1.
    let frame1_window = state
        .windows
        .values()
        .find(|w| {
            w.client_pixels
                .as_ref()
                .map(|p| !p.pixels.is_empty())
                .unwrap_or(false)
        })
        .expect("window disappeared after mapping");

    let frame1_pixels = frame1_window
        .client_pixels
        .as_ref()
        .expect("pixels disappeared")
        .pixels
        .clone();
    let frame1_size = (
        frame1_window.client_pixels.as_ref().unwrap().width,
        frame1_window.client_pixels.as_ref().unwrap().height,
    );

    // Wait for VLC to advance at least one video frame.
    // VLC at default settings plays at the video's native framerate;
    // give 500ms to account for compositor buffering and VLC startup delay.
    std::thread::sleep(Duration::from_millis(500));

    // Pump to pick up the new buffer commit.
    pump(&mut sock, &mut state, Duration::from_secs(5), |_s| false);

    // Capture frame 2.
    let frame2_window = state
        .windows
        .values()
        .find(|w| {
            w.client_pixels
                .as_ref()
                .map(|p| !p.pixels.is_empty())
                .unwrap_or(false)
        })
        .expect("window disappeared before frame 2");

    let frame2_pixels = frame2_window
        .client_pixels
        .as_ref()
        .expect("pixels disappeared before frame 2")
        .pixels
        .clone();
    let frame2_size = (
        frame2_window.client_pixels.as_ref().unwrap().width,
        frame2_window.client_pixels.as_ref().unwrap().height,
    );

    let _ = child.kill();
    let _ = child.wait();

    // Verify both frames are valid.
    assert!(!frame1_pixels.is_empty(), "Frame 1 has no pixel data");
    assert!(!frame2_pixels.is_empty(), "Frame 2 has no pixel data");
    assert_eq!(
        frame1_size, frame2_size,
        "Window resized between frames: {:?} vs {:?}",
        frame1_size, frame2_size
    );
    assert_eq!(
        frame1_pixels.len(),
        frame2_pixels.len(),
        "Pixel buffer sizes differ between frames"
    );

    // Core assertion: pixels must have changed between the two captures.
    // The test video uses testsrc which generates moving colour bars,
    // so every frame should differ from the previous one.
    let (changed, total, fraction) = pixel_diff(&frame1_pixels, &frame2_pixels);

    assert!(
        changed > 0,
        "VLC video playback produced identical frames: 0 of {} pixels changed.\n\
         VLC mapped and drew content but did not update across frames.\n\
         Frame size: {}x{}, buffer: {} bytes.\n\
         This means VLC shows a frozen image on Sankasi.",
        total,
        frame1_size.0,
        frame1_size.1,
        frame1_pixels.len()
    );

    // At least 1% of pixels should differ for an actively playing video.
    assert!(
        fraction >= 0.01,
        "VLC video playback produced nearly identical frames: only {:.2}% of {} pixels changed \
         ({} pixels).\n\
         Expected >= 1% change for an actively playing video.\n\
         Frame size: {}x{}.\n\
         VLC may be paused, buffered incorrectly, or the compositor \
         is not delivering new frames.",
        fraction * 100.0,
        total,
        changed,
        frame1_size.0,
        frame1_size.1
    );

    let _ = std::fs::remove_dir_all(&rt);
}

#[test]
#[serial]
fn bl153_vlc_maps_with_nonzero_geometry() {
    if !std::path::Path::new(VLC_BIN).exists() {
        if require_real_apps() {
            panic!(
                "SANKASI_REAL_APPS=1 but {} not found.\n\
                 Install with: sudo apt-get install vlc",
                VLC_BIN
            );
        }
        eprintln!("SKIP: {} not found", VLC_BIN);
        return;
    }
    if !std::path::Path::new(TEST_VIDEO).exists() {
        if require_real_apps() {
            panic!(
                "SANKASI_REAL_APPS=1 but {} not found.\n\
                 Generate with: ffmpeg",
                TEST_VIDEO
            );
        }
        eprintln!("SKIP: {} not found", TEST_VIDEO);
        return;
    }

    let (socket_name, mut state, mut sock, rt) = setup_headless("vlc-geom");

    let mut child = Command::new(VLC_BIN)
        .args([
            "--no-video-title-show",
            "--no-osd",
            "--no-audio",
            "--loop",
            "--intf", "dummy",
            "--vout", "wl_shm",
            "--no-stats",
            TEST_VIDEO,
        ])
        .env("WAYLAND_DISPLAY", &socket_name)
        .env("XDG_RUNTIME_DIR", &rt)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("failed to spawn vlc");

    let mapped = pump(&mut sock, &mut state, Duration::from_secs(20), |s| {
        s.windows.values().any(|w| {
            w.geometry.width > 0
                && w.geometry.height > 0
                && w.client_pixels.is_some()
        })
    });

    let _ = child.kill();
    let _ = child.wait();

    assert!(
        mapped,
        "VLC did not map with non-zero geometry and a buffer within 20s.\n\
         VLC cannot create windows on Sankasi."
    );

    let _ = std::fs::remove_dir_all(&rt);
}