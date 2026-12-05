//! BL73: real GTK3 and Firefox custom cursor bitmaps must reach the compositor's
//! pointer renderer, with the requested hotspot at integer and fractional scales.
#![cfg(feature = "wayland")]

use sankasi_compositor::{
    seat::themed,
    state::{CompositorState, OutputConfig},
    wayland_socket::WaylandSocket,
};
use std::{
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

const COLOUR: [u8; 4] = [20, 180, 220, 255];
const GTK: &str = r#"
import gi
gi.require_version('Gtk', '3.0')
from gi.repository import Gtk, Gdk, GdkPixbuf
win = Gtk.Window(title='BL73 GTK3 cursor')
win.set_default_size(600, 450)
win.connect('destroy', Gtk.main_quit)
win.show_all()
pix = GdkPixbuf.Pixbuf.new(GdkPixbuf.Colorspace.RGB, True, 8, 16, 12)
pix.fill(0x14b4dcff)
win.get_window().set_cursor(Gdk.Cursor.new_from_pixbuf(Gdk.Display.get_default(), pix, 3, 5))
Gtk.main()
"#;

struct ChildGuard(Child);
impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn bl73_gtk3_and_firefox_cursor_pixels_and_hotspots_at_three_output_scales() {
    // Required in the real-app lane; ordinary development hosts may lack clients.
    let gtk = Command::new("/usr/bin/python3")
        .args([
            "-c",
            "import gi; gi.require_version('Gtk', '3.0'); from gi.repository import Gtk",
        ])
        .status()
        .is_ok_and(|s| s.success());
    let firefox = Command::new("firefox-esr")
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    if !gtk || !firefox {
        assert_ne!(
            std::env::var("SANKASI_REAL_APPS").as_deref(),
            Ok("1"),
            "BL73 requires python3-gi/GTK3 and firefox-esr"
        );
        eprintln!("SKIP BL73: install python3-gi, gir1.2-gtk-3.0 and firefox-esr (SANKASI_REAL_APPS=1 forbids skipping)");
        return;
    }
    themed::set_enabled(true);
    for app in ["gtk3", "firefox"] {
        for scale in [1.0_f64, 1.25, 2.0] {
            themed::set_client_shape(themed::Shape::Default);
            let tmp = tempfile::tempdir().unwrap();
            std::env::set_var("XDG_RUNTIME_DIR", tmp.path());
            std::env::set_var("SANKASI_WAYLAND_SOCKET", "wayland-bl73");
            let out = OutputConfig {
                name: "BL73".into(),
                physical_size: (1000, 800),
                scale,
                refresh_hz: 60,
                transform: sankasi_compositor::output::Transform::Normal,
            };
            let mut state = CompositorState::new(out.clone());
            let mut sock = WaylandSocket::bind_with_output(&out).unwrap();
            sock.shell_filter_off_for_tests();
            let mut cmd;
            if app == "gtk3" {
                cmd = Command::new("/usr/bin/python3");
                cmd.args(["-c", GTK]);
            } else {
                let png = tmp.path().join("cursor.png");
                image::save_buffer(
                    &png,
                    &COLOUR.repeat(16 * 12),
                    16,
                    12,
                    image::ColorType::Rgba8,
                )
                .unwrap();
                let html = tmp.path().join("cursor.html");
                std::fs::write(&html, format!("<style>html,body{{margin:0;width:100%;height:100%;background:rgb(20,180,220);cursor:url(file://{}) 3 5,default}}</style>", png.display())).unwrap();
                cmd = Command::new("firefox-esr");
                cmd.args([
                    "--no-remote",
                    "--no-first-run",
                    "--no-default-browser-check",
                    "--profile",
                ])
                .arg(tmp.path().join("profile"))
                .arg(format!("file://{}", html.display()));
                std::fs::create_dir(tmp.path().join("profile")).unwrap();
                std::fs::write(tmp.path().join("profile/user.js"), "user_pref(\"browser.shell.checkDefaultBrowser\", false);\nuser_pref(\"browser.aboutwelcome.enabled\", false);\nuser_pref(\"browser.startup.homepage_override.mstone\", \"ignore\");\nuser_pref(\"datareporting.policy.dataSubmissionPolicyBypassNotification\", true);\n").unwrap();
            }
            let log = tmp.path().join("client.log");
            let mut child = ChildGuard(
                cmd.env("WAYLAND_DISPLAY", sock.socket_path())
                    .env("GDK_BACKEND", "wayland")
                    .env("MOZ_ENABLE_WAYLAND", "1")
                    .env("MOZ_DISABLE_CONTENT_SANDBOX", "1")
                    .env("MOZ_DISABLE_GPU_SANDBOX", "1")
                    .env_remove("DISPLAY")
                    .stdout(Stdio::null())
                    .stderr(std::fs::File::create(&log).unwrap())
                    .spawn()
                    .unwrap(),
            );
            let start = Instant::now();
            let mut seen = None;
            let mut matched = false;
            while start.elapsed() < Duration::from_secs(45) {
                sock.poll_clients(&mut state).unwrap();
                sock.drain_pending_buffers(&mut state);
                sock.send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &[]);
                if let Some(w) = state.windows.values().find(|w| w.client_pixels.is_some()) {
                    let (id, g) = (w.id, w.geometry);
                    sock.send_pointer_motion(
                        (g.x + g.width as i32 / 2) as f64,
                        (g.y + g.height as i32 * 3 / 4) as f64,
                        Some(id),
                        &state,
                    );
                }
                if let Some((at, px, w, h)) =
                    themed::image_at(200.0, 180.0, scale as f32, 24, false)
                {
                    seen = Some((at, w, h));
                    if (w, h) == ((16.0 * scale).round() as u32, (12.0 * scale).round() as u32)
                        && px
                            .chunks_exact(4)
                            .filter(|p| p.iter().zip(COLOUR).all(|(&a, b)| a.abs_diff(b) <= 2))
                            .count()
                            * 100
                            >= (w * h) as usize * 80
                    {
                        assert_eq!(
                            at,
                            (
                                200 - (3.0 * scale).round() as i32,
                                180 - (5.0 * scale).round() as i32
                            ),
                            "{app}@{scale}: hotspot"
                        );
                        // Exercise the same premultiplied blit used by the CPU composition path.
                        let mut frame = vec![0; 400 * 300 * 4];
                        themed::blit_over(&mut frame, 400, 300, at, &px, w, h);
                        assert_eq!(
                            &frame[(180 * 400 + 200) * 4..(180 * 400 + 200) * 4 + 4],
                            &COLOUR,
                            "{app}@{scale}: actual pointer pixel"
                        );
                        matched = true;
                        break;
                    }
                }
                assert!(
                    child.0.try_wait().unwrap().is_none(),
                    "{app} exited: {}",
                    std::fs::read_to_string(&log).unwrap()
                );
                std::thread::sleep(Duration::from_millis(10));
            }
            assert!(
                matched,
                "{app}@{scale}: custom cursor never reached renderer; last image {seen:?}; log: {}",
                std::fs::read_to_string(&log).unwrap()
            );
            eprintln!("PASS BL73 {app}@{scale}: bitmap pixels and hotspot");
        }
    }
    themed::set_client_shape(themed::Shape::Default);
}
