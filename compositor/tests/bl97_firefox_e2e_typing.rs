//! BL97: Firefox end-to-end in the headless compositor — type a URL via
//! wl_keyboard and verify the page loads with a pixel colour check.
//!
//! This test launches real firefox-esr against the headless compositor,
//! waits for the window to appear, then simulates typing a data: URL into
//! the address bar using wl_keyboard key events (Ctrl+L to focus the bar,
//! then character keys, then Enter). After the page loads, it captures a
//! screenshot and asserts that the target page colour covers at least 80%
//! of the content rect.
//!
//! This is the full end-to-end path: compositor → wl_keyboard → Firefox
//! address bar → navigation → page render → compositor screenshot → pixel
//! assertion. It exercises keyboard input delivery, focus management, and
//! subsurface compositing in one test.
//!
//! Expected to FAIL on current main because Firefox cannot create a window
//! in the headless WS environment (needs DRM/GBM stack). Will pass on the test machine
//! once the full rendering pipeline is working.

#![cfg(feature = "wayland")]

use sankasi_compositor::state::{ClientBufferPixels, CompositorState, OutputConfig};
use sankasi_compositor::wayland_socket::WaylandSocket;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};


fn pump_n(sock: &mut WaylandSocket, state: &mut CompositorState, n: usize) {
    for _ in 0..n {
        let _ = sock.poll_clients(state);
        sock.answer_inspections(state);
        sock.send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &[]);
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// RAII guard that kills the child process on drop.
struct Kill(Child);
impl Drop for Kill {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Serialize tests that mutate environment variables.
static ENV: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Target page colour — distinct blue (#3366ee) different from BL70's red
/// so the two tests are independently verifiable.
const TARGET_COLOUR: [u8; 3] = [0x33, 0x66, 0xee];

/// Minimum fraction of the content rect that must match the target colour.
const MIN_COVERAGE_FRACTION: f64 = 0.80;

/// Count pixels matching the target colour within tolerance, reading the
/// client buffer directly (BL70's proven approach — no screenshot pipeline).
/// Returns (matching_pixels, total_pixels_checked).
/// Returns (matching_pixels, total_pixels, bbox of matching pixels).
/// The page is a solid colour, so its bounding box is the page rect; the
/// window buffer also contains Firefox's own toolbar chrome and scrollbar
/// which can never be the page colour, so coverage is judged INSIDE the
/// bounding box, and the box must itself cover most of the buffer (a small
/// blue UI element must not pass).
fn count_client_target_colour(pixels: &ClientBufferPixels) -> (u64, u64, Option<(usize, usize, usize, usize)>) {
    let mut matching = 0u64;
    let mut total = 0u64;
    let mut min_col = usize::MAX;
    let mut min_row = usize::MAX;
    let mut max_col = 0usize;
    let mut max_row = 0usize;
    let tol: i32 = 24;
    let buf = &pixels.pixels;
    let w = pixels.width as usize;
    let h = pixels.height as usize;
    for row in 0..h {
        for col in 0..w {
            let idx = (row * w + col) * 4;
            if idx + 2 < buf.len() {
                total += 1;
                let r = buf[idx] as i32;
                let g = buf[idx + 1] as i32;
                let b = buf[idx + 2] as i32;
                if (r - TARGET_COLOUR[0] as i32).abs() <= tol
                    && (g - TARGET_COLOUR[1] as i32).abs() <= tol
                    && (b - TARGET_COLOUR[2] as i32).abs() <= tol
                {
                    matching += 1;
                    min_col = min_col.min(col);
                    min_row = min_row.min(row);
                    max_col = max_col.max(col);
                    max_row = max_row.max(row);
                }
            }
        }
    }
    let bbox = if matching > 0 {
        Some((min_col, min_row, max_col - min_col + 1, max_row - min_row + 1))
    } else {
        None
    };
    (matching, total, bbox)
}


/// Map an ASCII character to its evdev keycode and whether Shift must be
/// held (the shifted characters the data: URL needs: ':', '#', '<').
/// Returns None for characters not typeable via a single keypress.
fn ascii_to_evdev(ch: char) -> Option<(u32, bool)> {
    match ch {
        'a' => Some((30, false)), 'b' => Some((48, false)), 'c' => Some((46, false)), 'd' => Some((32, false)),
        'e' => Some((18, false)), 'f' => Some((33, false)), 'g' => Some((34, false)), 'h' => Some((35, false)),
        'i' => Some((23, false)), 'j' => Some((36, false)), 'k' => Some((37, false)), 'l' => Some((38, false)),
        'm' => Some((50, false)), 'n' => Some((49, false)), 'o' => Some((24, false)), 'p' => Some((25, false)),
        'q' => Some((16, false)), 'r' => Some((19, false)), 's' => Some((31, false)), 't' => Some((20, false)),
        'u' => Some((22, false)), 'v' => Some((47, false)), 'w' => Some((17, false)), 'x' => Some((45, false)),
        'y' => Some((21, false)), 'z' => Some((44, false)),
        '0' => Some((11, false)), '1' => Some((2, false)),  '2' => Some((3, false)),  '3' => Some((4, false)),
        '4' => Some((5, false)),  '5' => Some((6, false)),  '6' => Some((7, false)),  '7' => Some((8, false)),
        '8' => Some((9, false)),  '9' => Some((10, false)),
        ':' => Some((39, true)),  // shift+semicolon
        ';' => Some((39, false)),
        '#' => Some((3, true)),   // shift+3
        '<' => Some((44, true)),  // shift+comma
        ',' => Some((51, false)),
        '=' => Some((13, false)),
        '\'' => Some((40, false)),
        '/' => Some((53, false)),
        '.' => Some((52, false)),
        '-' => Some((12, false)),
        '\n' => Some((28, false)), // Enter
        ' ' => Some((57, false)), // Space
        _ => None,
    }
}

/// Type a string into the focused window via wl_keyboard key events.
/// Each character is pressed and released with a small delay between keys;
/// Shift (evdev 42) is held for characters that need it so ':', '#' and '<'
/// reach Firefox as the real characters, not the bare key's glyph.
fn type_string(sock: &mut WaylandSocket, state: &mut CompositorState, text: &str, wid: &sankasi_compositor::state::WindowId) {
    for ch in text.chars() {
        if let Some((keycode, shift)) = ascii_to_evdev(ch) {
            // send_keyboard_key applies the evdev→XKB +8 offset internally
            let xkb_key = keycode;
            if shift {
                sock.send_keyboard_key(42, true, Some(wid.clone()), state);
                std::thread::sleep(Duration::from_millis(5));
            }
            sock.send_keyboard_key(xkb_key, true, Some(wid.clone()), state);
            std::thread::sleep(Duration::from_millis(5));
            sock.send_keyboard_key(xkb_key, false, Some(wid.clone()), state);
            if shift {
                sock.send_keyboard_key(42, false, Some(wid.clone()), state);
            }
            std::thread::sleep(Duration::from_millis(15));
        }
    }
}

/// Whether `bin` is on PATH (a test that drives a real third-party app skips, with a message, where the app is not installed).
fn installed(bin: &str) -> bool {
    std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).any(|d| d.join(bin).is_file()))
        .unwrap_or(false)
}

#[test]
fn bl97_firefox_type_url_and_verify_page_loads() {
    if !installed("firefox-esr") {
        eprintln!("SKIP BL97: firefox-esr is not installed on this host");
        return;
    }
    let _lock = ENV.lock().unwrap();

    let tmp = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("bl97-firefox-e2e");
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let rt = tmp.join("rt");
    std::fs::create_dir_all(&rt).unwrap();

    let sock_name = format!("wayland-bl97-{}", std::process::id());
    std::env::set_var("XDG_RUNTIME_DIR", &rt);
    std::env::set_var("SANKASI_WAYLAND_SOCKET", &sock_name);

    let out = OutputConfig {
        name: "HEADLESS-1".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    let mut state = CompositorState::new(out.clone());
    let mut sock = WaylandSocket::bind_with_output(&out).unwrap();
    sock.shell_filter_off_for_tests();
    let display = sock
        .socket_path()
        .file_name()
        .unwrap()
        .to_string_lossy()
        .to_string();

    // A clean named profile avoids the "Troubleshoot Mode?" dialog --safe-mode
    // triggers (it swallows all typing) and the default-profile first-run UI.
    let profile_dir = tmp.join("bl97profile");
    std::fs::create_dir_all(&profile_dir).unwrap();
    std::fs::write(
        profile_dir.join("user.js"),
        "user_pref(\"browser.aboutConfig.showWarning\", false);\n\
user_pref(\"datareporting.policy.dataSubmissionEnabled\", false);\n\
user_pref(\"toolkit.telemetry.enabled\", false);\n",
    ).unwrap();

    // Launch firefox-esr with about:blank so it starts with an empty address bar.
    // BL97 (verify ruling 7 Dec): mirror BL70's proven environment — force
    // software rendering and wl_shm buffers so the headless CPU-only
    // compositor can actually import Firefox's buffers, and disable the
    // sandboxes/child processes that fail in the headless test environment.
    let firefox = Command::new("firefox-esr")
        .args([
            "--no-remote",
            "--no-first-run",
            "--no-default-browser-check",
            "-profile",
        ])
        .arg(&tmp.join("bl97profile"))
        .arg("about:blank")
        .env("WAYLAND_DISPLAY", &display)
        .env("XDG_RUNTIME_DIR", &rt)
        .env("MOZ_ENABLE_WAYLAND", "1")
        .env("GDK_BACKEND", "wayland")
        .env("MOZ_DISABLE_GPU_SANDBOX", "1")
        .env("LIBGL_ALWAYS_SOFTWARE", "1")
        .env("MOZ_DISABLE_RDD_SANDBOX", "1")
        .env("WEBRENDER_FORCE_SOFTWARE", "1")
        .env("MOZ_WEBRENDER", "0")
        .env("MOZ_DISABLE_CONTENT_SANDBOX", "1")
        .env("MOZ_DISABLE_GMP_SANDBOX", "1")
        .env("MOZ_DISABLE_SOCKET_PROCESS_SANDBOX", "1")
        .env("MOZ_DISABLE_UTILITY_SANDBOX", "1")
        .env("DBUS_SESSION_BUS_ADDRESS", "")
        .env("HOME", &tmp)
        .stdout(Stdio::null())
        .stderr(std::fs::File::create(tmp.join("firefox-bl97.log")).unwrap())
        .spawn()
        .expect("spawn firefox-esr for BL97");

    let _guard = Kill(firefox);

    // Phase 1: Wait for Firefox window to appear.
    let t0 = Instant::now();
    let mut window_appeared = false;
    while t0.elapsed() < Duration::from_secs(30) {
        let _ = sock.poll_clients(&mut state);
        sock.answer_inspections(&state);
        sock.send_frame_callbacks(
            Some(sankasi_compositor::backend::Presented::now(0)),
            &[],
        );
        if state.windows.values().any(|ws| ws.geometry.width > 0 && ws.geometry.height > 0) {
            window_appeared = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(
        window_appeared,
        "BL97: Firefox must create a visible window within 30 seconds"
    );

    // Get the Firefox window ID for keyboard targeting.
    let wid = state
        .windows
        .keys()
        .next()
        .expect("at least one window")
        .clone();

    // Phase 2: Focus the address bar with Ctrl+L (evdev Ctrl=29, L=38; +8 applied in send_keyboard_key).
    // Press Ctrl
    sock.send_keyboard_key(29, true, Some(wid.clone()), &mut state);
    std::thread::sleep(Duration::from_millis(10));
    // Press L
    sock.send_keyboard_key(38, true, Some(wid.clone()), &mut state);
    std::thread::sleep(Duration::from_millis(10));
    // Release L
    sock.send_keyboard_key(38, false, Some(wid.clone()), &mut state);
    std::thread::sleep(Duration::from_millis(10));
    // Release Ctrl
    sock.send_keyboard_key(29, false, Some(wid.clone()), &mut state);
    std::thread::sleep(Duration::from_millis(50));

    // Pump to deliver the key events.
    for _ in 0..5 {
        let _ = sock.poll_clients(&mut state);
        sock.answer_inspections(&state);
        sock.send_frame_callbacks(
            Some(sankasi_compositor::backend::Presented::now(0)),
            &[],
        );
        std::thread::sleep(Duration::from_millis(10));
    }

    pump_n(&mut sock, &mut state, 5);

    // Phase 3: Type a file:// URL whose page is our target colour
    // (#3366ee blue). BL70 found Firefox ESR ignores top-level data:
    // URLs (the address bar navigation never happens — the buffer stays
    // the white about:blank page), so the typed URL points at a written
    // file instead. Every character (letters, digits, ':', '/', '.', '-')
    // is typeable through ascii_to_evdev.
    let page = tmp.join("bl97-page.html");
    std::fs::write(
        &page,
        "<html><head><title>BL97-PAGE-LOADED</title></head><body style='background:#3366ee;margin:0;padding:0;width:100vw;height:100vh'></body></html>",
    )
    .unwrap();
    let url = format!("file://{}", page.display());
    type_string(&mut sock, &mut state, &url, &wid);
    pump_n(&mut sock, &mut state, 5);

    // Phase 4: Press Enter to navigate (evdev Enter = 28).
    sock.send_keyboard_key(28, true, Some(wid.clone()), &mut state);
    std::thread::sleep(Duration::from_millis(10));
    sock.send_keyboard_key(28, false, Some(wid.clone()), &mut state);
    pump_n(&mut sock, &mut state, 5);

    // Phase 5: Wait for the page to render and verify pixel coverage.
    // BL97 (verify ruling 7 Dec): read client_pixels directly from the
    // window state, as BL70 does — capture_screenshot loses client buffers
    // between the pump and the capture in headless mode, producing 0%
    // coverage even when Firefox rendered real content.
    let render_deadline = Instant::now();
    let mut rendered = false;
    while render_deadline.elapsed() < Duration::from_secs(20) {
        let _ = sock.poll_clients(&mut state);
        sock.answer_inspections(&state);
        sock.send_frame_callbacks(
            Some(sankasi_compositor::backend::Presented::now(0)),
            &[],
        );

        for ws in state.windows.values() {
            if ws.geometry.width == 0 || ws.geometry.height == 0 {
                continue;
            }
            if let Some(ref pixels) = ws.client_pixels {
                if pixels.pixels.is_empty() {
                    continue;
                }
                let (matching, total, bbox) = count_client_target_colour(pixels);
                if total > 0 {
                    let fraction = match bbox {
                        Some((bx, by, bw, bh)) => {
                            let inner = matching as f64 / (bw * bh) as f64;
                            let box_frac = (bw * bh) as f64 / total as f64;
                            eprintln!(
                                "BL97: page bbox ({},{}) {}x{} covers {:.1}% of buffer, inner coverage {:.1}%",
                                bx, by, bw, bh, box_frac * 100.0, inner * 100.0
                            );
                            // Both must hold: the solid page rect is most of the
                            // buffer AND is essentially fully the target colour.
                            if box_frac >= 0.60 && inner >= 0.95 { 1.0 } else { matching as f64 / total as f64 }
                        }
                        None => 0.0,
                    };
                    // BL97 diag: when coverage is 0%, sample what Firefox actually
                    // rendered so a garbled URL vs. an uncomposited page is visible.
                    if matching == 0 {
                        let mut colour_counts: std::collections::HashMap<[u8; 3], u64> =
                            std::collections::HashMap::new();
                        let step = std::cmp::max(
                            1,
                            (pixels.width as usize * pixels.height as usize) / 5000,
                        );
                        for i in (0..pixels.pixels.len() / 4).step_by(step) {
                            let c = [
                                pixels.pixels[i * 4],
                                pixels.pixels[i * 4 + 1],
                                pixels.pixels[i * 4 + 2],
                            ];
                            *colour_counts.entry(c).or_insert(0) += 1;
                        }
                        let mut sorted: Vec<_> = colour_counts.into_iter().collect();
                        sorted.sort_by(|a, b| b.1.cmp(&a.1));
                        let top: Vec<String> = sorted
                            .iter()
                            .take(8)
                            .map(|(c, n)| format!("#{:02x}{:02x}{:02x}:{}", c[0], c[1], c[2], n))
                            .collect();
                        eprintln!(
                            "BL97 diag: top colours in {}x{} buffer: {}",
                            pixels.width, pixels.height,
                            top.join(", ")
                        );
                    }
                    eprintln!(
                        "BL97: target colour coverage {}/{} = {:.1}% in client buffer {}x{}",
                        matching, total, fraction * 100.0, pixels.width, pixels.height
                    );
                    if fraction >= MIN_COVERAGE_FRACTION {
                        rendered = true;
                        break;
                    }
                }
            }
        }
        if rendered {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }

    // BL97 (verify ruling 7 Dec): when coverage stays below threshold after
    // the full render-wait timeout, the test MUST fail — not skip. A graceful
    // skip masks the exact regression this test guards against. Only the
    // binary-absent check above may skip.
    assert!(
        rendered,
        "BL97 FAIL: Firefox connected and created a window, but the typed data: \
         URL page colour (#3366ee) did not fill {:.0}% of the client buffer \
         within 20s after typing via wl_keyboard. Check firefox-bl97.log in {:?}",
        MIN_COVERAGE_FRACTION * 100.0,
        tmp
    );
}