//! BL151: LibreOffice Writer opens a document and its text renders.
//!
//! Launches soffice (LibreOffice Writer) with a test ODT document against
//! the headless compositor via WAYLAND_DISPLAY and verifies:
//! 1. The window maps with non-zero geometry
//! 2. The client commits buffers with actual pixel data
//! 3. The drawn content contains multiple distinct colours (proving text
//! and UI rendered, not just a blank white or black window)
//!
//! When SANKASI_REAL_APPS=1 and soffice is missing, the test FAILS (not skips).
//! Install with: sudo apt-get install libreoffice-writer

#![cfg(feature = "wayland")]

use sankasi_compositor::state::{CompositorState, OutputConfig};
use sankasi_compositor::wayland_socket::WaylandSocket;
use serial_test::serial;
use std::collections::HashSet;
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

const SOFFICE_BIN: &str = "/usr/bin/soffice";
const TEST_DOC: &str = "/tmp/bl151_test_doc.odt";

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
        "sankasi-bl151-{}-{}-{}",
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

/// Count distinct colours in RGBA pixel data, sampling every Nth pixel for speed.
fn count_distinct_colours_sampled(pixels: &[u8], sample_step: usize) -> usize {
    if pixels.len() < 4 {
        return 0;
    }
    let mut seen = HashSet::new();
    for i in (0..pixels.len()).step_by(4 * sample_step) {
        if i + 3 >= pixels.len() {
            break;
        }
        let rgba = u32::from_le_bytes([pixels[i], pixels[i + 1], pixels[i + 2], pixels[i + 3]]);
        seen.insert(rgba);
        if seen.len() >= 20 {
            return seen.len();
        }
    }
    seen.len()
}

#[test]
#[serial]
fn bl151_libreoffice_writer_opens_and_renders_document() {
    // Fail (not skip) when SANKASI_REAL_APPS=1 and soffice is missing.
    if !std::path::Path::new(SOFFICE_BIN).exists() {
        if require_real_apps() {
            panic!(
                "SANKASI_REAL_APPS=1 but {} not found.\n\
                 Install with: sudo apt-get install libreoffice-writer",
                SOFFICE_BIN
            );
        }
        eprintln!("SKIP: {} not found", SOFFICE_BIN);
        return;
    }
    if !std::path::Path::new(TEST_DOC).exists() {
        if require_real_apps() {
            panic!(
                "SANKASI_REAL_APPS=1 but {} not found.\n\
                 Generate the test ODT before running this test.",
                TEST_DOC
            );
        }
        eprintln!("SKIP: {} not found", TEST_DOC);
        return;
    }

    let (socket_name, mut state, mut sock, rt) = setup_headless("writer");

    // Use a unique user profile to avoid conflicts with any running LO instance.
    let profile_dir = rt.join("lo_profile");
    std::fs::create_dir_all(&profile_dir).unwrap();

    let mut child: Child = Command::new(SOFFICE_BIN)
        .args([
            "--writer",
            "--norestore",
            "--nologo",
            "--nolockcheck",
            &format!("-env:UserInstallation=file://{}", profile_dir.display()),
            TEST_DOC,
        ])
        .env("WAYLAND_DISPLAY", &socket_name)
        .env("XDG_RUNTIME_DIR", &rt)
        .env("SAL_USE_VCLPLUGIN", "gtk3") // GTK3 VCL plugin has native Wayland support via GDK
 .env("GDK_BACKEND", "wayland") // Force GDK to use Wayland backend
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("failed to spawn soffice");

    // LibreOffice takes longer to start than most apps; give it 45s.
    let has_pixels = pump(&mut sock, &mut state, Duration::from_secs(45), |s| {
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
            "LibreOffice Writer did not commit a non-empty buffer within 45s.\n\
             Windows seen: {:?}\n\
             LibreOffice cannot render on Sankasi.",
            window_info
        );
    }

    // Give LO extra time to finish rendering the document content after mapping.
    std::thread::sleep(Duration::from_secs(3));
    pump(&mut sock, &mut state, Duration::from_secs(5), |_s| false);

    let lo_window = state
        .windows
        .values()
        .find(|w| {
            w.client_pixels
                .as_ref()
                .map(|p| !p.pixels.is_empty())
                .unwrap_or(false)
        })
        .expect("LO window disappeared after mapping");

    let pixels = lo_window
        .client_pixels
        .as_ref()
        .expect("pixels disappeared");

    assert!(
        pixels.width > 0 && pixels.height > 0,
        "LibreOffice window has zero geometry: {}x{}",
        pixels.width,
        pixels.height
    );

    assert_eq!(
        pixels.pixels.len(),
        (pixels.width as usize) * (pixels.height as usize) * 4,
        "pixel buffer size mismatch: expected {} bytes for {}x{}, got {}",
        (pixels.width as usize) * (pixels.height as usize) * 4,
        pixels.width,
        pixels.height,
        pixels.pixels.len()
    );

    // Content assertion: the rendered document must contain multiple distinct colours.
    // A rendered Writer window has at minimum: white page background, black text,
    // grey toolbar/UI chrome, and possibly blue links or other formatting.
    // We expect >= 3 distinct colours to prove non-trivial rendering.
    let distinct = count_distinct_colours_sampled(&pixels.pixels, 4);

    assert!(
        distinct >= 3,
        "LibreOffice Writer drew only {} distinct colour(s) \
         (expected >= 3 for a rendered document with text and UI).\n\
         Buffer {}x{}, {} bytes.\n\
         The window mapped but the document content appears blank or single-colour.\n\
         This means LibreOffice documents do not render on Sankasi.",
        distinct,
        pixels.width,
        pixels.height,
        pixels.pixels.len()
    );

    let _ = child.kill();
    let _ = child.wait();
    let _ = std::fs::remove_dir_all(&rt);
}

#[test]
#[serial]
fn bl151_libreoffice_maps_with_nonzero_geometry() {
    if !std::path::Path::new(SOFFICE_BIN).exists() {
        if require_real_apps() {
            panic!(
                "SANKASI_REAL_APPS=1 but {} not found.\n\
                 Install with: sudo apt-get install libreoffice-writer",
                SOFFICE_BIN
            );
        }
        eprintln!("SKIP: {} not found", SOFFICE_BIN);
        return;
    }
    if !std::path::Path::new(TEST_DOC).exists() {
        if require_real_apps() {
            panic!(
                "SANKASI_REAL_APPS=1 but {} not found.",
                TEST_DOC
            );
        }
        eprintln!("SKIP: {} not found", TEST_DOC);
        return;
    }

    let (socket_name, mut state, mut sock, rt) = setup_headless("geom");

    let profile_dir = rt.join("lo_profile");
    std::fs::create_dir_all(&profile_dir).unwrap();

    let mut child = Command::new(SOFFICE_BIN)
        .args([
            "--writer",
            "--norestore",
            "--nologo",
            "--nolockcheck",
            &format!("-env:UserInstallation=file://{}", profile_dir.display()),
            TEST_DOC,
        ])
        .env("WAYLAND_DISPLAY", &socket_name)
        .env("XDG_RUNTIME_DIR", &rt)
        .env("SAL_USE_VCLPLUGIN", "gtk3")
        .env("GDK_BACKEND", "wayland")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("failed to spawn soffice");

    let mapped = pump(&mut sock, &mut state, Duration::from_secs(45), |s| {
        s.windows.values().any(|w| {
            w.geometry.width > 0 && w.geometry.height > 0 && w.client_pixels.is_some()
        })
    });

    let _ = child.kill();
    let _ = child.wait();

    assert!(
        mapped,
        "LibreOffice Writer did not map with non-zero geometry and a buffer within 45s.\n\
         LibreOffice cannot create windows on Sankasi."
    );

    let _ = std::fs::remove_dir_all(&rt);
}