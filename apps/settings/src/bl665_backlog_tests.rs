//! Real Settings painting with a saturated private compositor socket.
use crate::wlr_outputs::query_heads;
use std::{
    os::fd::AsRawFd,
    time::{Duration, Instant},
};

#[test]
fn bl665_backlogged_wayland_connection_still_renders_the_display_pane() {
    use crate::{
        panels::hits::{self, Act},
        state::SettingsState,
    };
    use sankasi_toolkit::{render::Renderer, text::FontCache};
    use sankasi_ui::theme::Theme;
    use std::{
        os::unix::net::{UnixListener, UnixStream},
        process::{Command, Stdio},
    };
    const CHILD: &str = "SANKASI_BL665_BACKLOG_TEST_CHILD";
    if let Some(root) = std::env::var_os(CHILD) {
        crate::tenv::set_var("XDG_RUNTIME_DIR", &root);
        let start = Instant::now();
        assert!(
            query_heads().is_none(),
            "a backlogged server must fall back"
        );
        assert!(
            start.elapsed() < sankasi_test_timing::scaled(Duration::from_secs(1)),
            "connect itself must be bounded"
        );
        let mut state = SettingsState::new();
        state.jump_to_panel(SettingsState::panel_from_env(Some("Display")).unwrap());
        let theme = Theme::dark();
        let mut frame = Renderer::new(1280, 1080);
        frame.clear(theme.bg);
        let mut font = FontCache::new(13.0);
        state.draw_active_panel(&mut frame, &theme, &mut font, 272, 16, 976);
        let controls = hits::all();
        let resolution = controls
            .iter()
            .find(|hit| hit.act == Act::Resolution)
            .expect("the real pane must paint its resolution control");
        assert!(controls
            .iter()
            .any(|hit| hit.act == Act::RefreshCycle("BL665-queue".into())));
        assert!(controls.iter().any(|hit| hit.act == Act::NightLight));
        let mut expected = Renderer::new(1280, 1080);
        expected.clear(theme.bg);
        let control_y =
            resolution.y + (resolution.h as i32 - sankasi_toolkit::controls::CONTROL_H) / 2;
        sankasi_toolkit::controls::draw_dropdown(
            &mut expected,
            &theme,
            &mut font,
            resolution.x,
            control_y,
            resolution.w,
            "1440\u{d7}900", // BL4390: the rate has its own row; the dropdown shows the bare resolution
            false,
            false,
        );
        let mut ink = 0;
        for y in control_y + 4..control_y + sankasi_toolkit::controls::CONTROL_H - 4 {
            for x in resolution.x + 8..resolution.x + resolution.w as i32 - 24 {
                let index = (y * 1280 + x) as usize;
                assert_eq!(frame.pixels()[index], expected.pixels()[index],
                        "the fallback must draw the actual published mode, not a blank or invented value");
                ink += usize::from(
                    expected.pixels()[index] != sankasi_toolkit::render::rgb_to_u32(theme.bg),
                );
            }
        }
        assert!(
            ink > 30,
            "the expected control must contain actual painted pixels"
        );
        std::fs::write(
            std::path::PathBuf::from(root).join("display-rendered"),
            "1440x900",
        )
        .unwrap();
        return;
    }

    let root = tempfile::tempdir().unwrap();
    let socket = root.path().join("backlogged-wayland");
    let listener = UnixListener::bind(&socket).unwrap();
    assert_eq!(unsafe { libc::listen(listener.as_raw_fd(), 0) }, 0);
    let _queued = UnixStream::connect(&socket).unwrap();
    std::fs::create_dir(root.path().join("sankasi")).unwrap();
    std::fs::write(
        root.path().join("sankasi/outputs.json"),
        r#"{"outputs":[{"name":"BL665-queue","physical_w":1440,"physical_h":900,
                "refresh_hz":120,"scale":1.25,"primary":true,
                "modes":[{"w":1440,"h":900,"hz":120}]}]}"#,
    )
    .unwrap();
    struct Child(std::process::Child);
    impl Drop for Child {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let errors = root.path().join("child-errors");
    let mut child = Child(Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "bl665_backlog_tests::bl665_backlogged_wayland_connection_still_renders_the_display_pane",
                   "--test-threads=1"])
            .env(CHILD, root.path()).env("WAYLAND_DISPLAY", &socket).env_remove("WAYLAND_SOCKET")
            .stdout(Stdio::null()).stderr(std::fs::File::create(&errors).unwrap())
            .spawn().unwrap());
    let deadline = Instant::now() + sankasi_test_timing::scaled(Duration::from_secs(5));
    loop {
        if let Some(status) = child.0.try_wait().unwrap() {
            assert!(
                status.success(),
                "{}",
                std::fs::read_to_string(&errors).unwrap()
            );
            assert_eq!(
                std::fs::read_to_string(root.path().join("display-rendered")).unwrap(),
                "1440x900",
                "a successful child exit alone must not count as a painted pane"
            );
            break;
        }
        assert!(
            Instant::now() < deadline,
            "the output query or Display painter exceeded the test deadline"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}
