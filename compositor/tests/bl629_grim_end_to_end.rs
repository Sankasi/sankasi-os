//! BL629: real grim, private Wayland display, real SHM client, decoded PNG pixels.
#![cfg(all(feature = "wayland", feature = "grim-tests"))]
#[path = "support/bl543_native.rs"]
mod native;
use sankasi_compositor::{output::Transform, screencopy_protocol, state::OutputConfig};
use image::{imageops, RgbaImage};
use native::Harness;
use std::{
    io::Read,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

struct CaptureOptIn(bool);
impl CaptureOptIn {
    fn set(on: bool) -> Self {
        let before = screencopy_protocol::user_screencopy();
        screencopy_protocol::set_user_screencopy(on);
        Self(before)
    }
}
impl Drop for CaptureOptIn {
    fn drop(&mut self) {
        screencopy_protocol::set_user_screencopy(self.0);
    }
}
struct RunningGrim(Child);
impl Drop for RunningGrim {
    fn drop(&mut self) {
        if matches!(self.0.try_wait(), Ok(None)) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

fn capture(h: &mut Harness, geometry: Option<&str>, allowed: bool) -> Option<RgbaImage> {
    let _permission = CaptureOptIn::set(allowed);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("capture.png");
    let binary = std::env::var_os("SANKASI_TEST_GRIM").unwrap_or_else(|| "grim".into());
    let mut command = Command::new(binary);
    command
        .env("WAYLAND_DISPLAY", h.socket.socket_path())
        .env_remove("WAYLAND_SOCKET")
        .args(["-l", "0"]);
    if let Some(geometry) = geometry {
        command.args(["-g", geometry]);
    } else {
        command.args(["-o", "sankasi-output-0"]);
    }
    let mut child = RunningGrim(command.arg(&path).stdout(Stdio::null()).stderr(Stdio::piped())
        .spawn().expect("real grim is required: install grim or set SANKASI_TEST_GRIM; see docs/tests/bl629-grim.md"));
    let until = Instant::now() + Duration::from_secs(20);
    let status = loop {
        h.tick();
        if let Some(status) = child.0.try_wait().unwrap() {
            break status;
        }
        assert!(
            Instant::now() < until,
            "grim did not finish its real screencopy request"
        );
        std::thread::sleep(Duration::from_millis(2));
    };
    let mut stderr = String::new();
    child
        .0
        .stderr
        .take()
        .unwrap()
        .read_to_string(&mut stderr)
        .unwrap();
    if !allowed {
        assert!(!status.success(), "grim must fail without capture opt-in");
        assert!(!path.exists(), "denied capture must not produce a PNG");
        return None;
    }
    assert!(status.success(), "grim failed: {stderr}");
    let png = std::fs::read(path).unwrap();
    assert!(
        png.starts_with(b"\x89PNG\r\n\x1a\n"),
        "grim must write an actual PNG"
    );
    Some(image::load_from_memory(&png).unwrap().to_rgba8())
}

fn check_captures(scale: u32) {
    let mut h = Harness::with_output(OutputConfig {
        name: "HEADLESS-1".into(),
        physical_size: (1280, 800),
        scale: scale as f64,
        refresh_hz: 60,
        transform: Transform::Normal,
    });
    h.state.display_modes.reduced_motion = true;
    // Capture comparisons use a stable scene, with the mapped window's focus
    // fade already at rest rather than sampling two different animation times.
    h.state.windows.get_mut(&h.window).unwrap().focus_t = None;
    let full = capture(&mut h, None, true).unwrap();
    assert_eq!(full.dimensions(), (1280, 800));
    assert!(
        full.pixels()
            .filter(|p| p.0[..3] == [255, 255, 255])
            .count()
            > 1000,
        "the mapped client's white square must reach the real PNG"
    );
    // Find a substantial white patch, so a crop samples client content rather
    // than passing on a uniform background (or the cursor's small white glyph).
    let (wx, wy) = (0..full.height() - 16)
        .find_map(|y| {
            (0..full.width() - 16).find_map(|x| {
                [0, 8, 15]
                    .into_iter()
                    .all(|dy| {
                        [0, 8, 15]
                            .into_iter()
                            .all(|dx| full.get_pixel(x + dx, y + dy).0[..3] == [255, 255, 255])
                    })
                    .then_some((x, y))
            })
        })
        .expect("client white patch");
    let x = (wx / scale).saturating_sub(8);
    let y = (wy / scale).saturating_sub(8);
    let (w, height) = (96, 96);
    let geometry = format!("{x},{y} {w}x{height}");
    let region = capture(&mut h, Some(&geometry), true).unwrap();
    assert_eq!(
        region.dimensions(),
        (w * scale, height * scale),
        "region dimensions at scale {scale}"
    );
    let expected =
        imageops::crop_imm(&full, x * scale, y * scale, w * scale, height * scale).to_image();
    assert!(region.as_raw() == expected.as_raw(), "grim's logical region must match the full PNG's physical pixels at scale {scale}; differing bytes={}", region.as_raw().iter().zip(expected.as_raw()).filter(|(a,b)| a != b).count());
    let window_state = &h.state.windows[&h.window];
    let g = window_state.geometry;
    let top = sankasi_compositor::ssd::titlebar_rect(window_state)
        .y
        .min(g.y);
    assert!(
        top >= 0 && g.x >= 0,
        "the mapped test window is fully on screen"
    );
    let window_height = (g.y - top) as u32 + g.height;
    let window = format!("{},{} {}x{}", g.x, top, g.width, window_height);
    let shot = capture(&mut h, Some(&window), true).unwrap();
    assert_eq!(shot.dimensions(), (g.width * scale, window_height * scale));
    let expected = imageops::crop_imm(
        &full,
        g.x as u32 * scale,
        top as u32 * scale,
        g.width * scale,
        window_height * scale,
    )
    .to_image();
    assert!(shot.as_raw() == expected.as_raw(), "window geometry capture must contain the window's actual composed pixels; differing bytes={}", shot.as_raw().iter().zip(expected.as_raw()).filter(|(a,b)| a != b).count());
    capture(&mut h, None, false);
}

#[test]
#[serial_test::serial]
fn bl629_grim_captures_output_region_and_window_at_scale_one() {
    check_captures(1);
}
#[test]
#[serial_test::serial]
fn bl629_grim_captures_output_region_and_window_at_scale_two() {
    check_captures(2);
}
