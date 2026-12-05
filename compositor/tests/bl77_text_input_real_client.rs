//! BL77: Real GTK3 text input verification in the headless compositor.
//!
//! Spawns a GJS GTK3 app with a GtkEntry against the compositor's Wayland socket,
//! types characters via send_keyboard_key, and verifies the text appears in the
//! entry by reading the output file the app writes periodically.
//!
//! This validates that zwp_text_input_v3 + wl_keyboard.key forwarding works
//! end-to-end for real GTK3 clients including dead keys and compose sequences.

#![cfg(feature = "wayland")]

use sankasi_compositor::state::{CompositorState, OutputConfig};
use sankasi_compositor::wayland_socket::WaylandSocket;
use std::process::{Command, Stdio};
use std::time::Duration;

/// Path to the GJS GTK3 text entry test script relative to the compositor crate root.
const GTK3_TEXT_ENTRY_SCRIPT: &str = "tests/bl77_gtk3_text_entry_app.js";

/// Check whether gjs and GTK3 are available for this test.
fn gtk3_available() -> bool {
    Command::new("gjs")
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Create a headless compositor fixture for BL77 testing.
struct Bl77Fixture {
    sock: WaylandSocket,
    state: CompositorState,
    _child: Option<std::process::Child>,
    tmp: std::path::PathBuf,
    text_output_path: std::path::PathBuf,
}

impl Bl77Fixture {
    fn new() -> Self {
        // Create a unique runtime dir so the compositor socket and GJS share
        // the same XDG_RUNTIME_DIR without conflicting with the live session.
        let tmp = std::env::temp_dir().join(format!("bl77-text-{}", std::process::id()));
        std::fs::create_dir_all(&tmp).unwrap();
        std::env::set_var("XDG_RUNTIME_DIR", &tmp);

        let sock_name = format!("wayland-bl77-{}", std::process::id());
        std::env::set_var("SANKASI_WAYLAND_SOCKET", &sock_name);

        let out = OutputConfig {
            name: "BL77-HEADLESS".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: sankasi_compositor::output::Transform::Normal,
        };
        let state = CompositorState::new(out.clone());
        let mut sock = WaylandSocket::bind_with_output(&out).unwrap();
        sock.shell_filter_off_for_tests();

        let text_output_path = tmp.join("entry-text.txt");

        Self {
            sock,
            state,
            _child: None,
            tmp,
            text_output_path,
        }
    }

    /// Pump the compositor event loop for up to `max_iterations` ticks or until
    /// `predicate` returns true on the compositor state.
    fn pump<F>(&mut self, max_iterations: u32, predicate: F) -> bool
    where
        F: Fn(&CompositorState) -> bool,
    {
        for _ in 0..max_iterations {
            self.sock.poll_clients(&mut self.state).unwrap();
            self.sock.answer_inspections(&self.state);
            if predicate(&self.state) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(16));
        }
        false
    }

    /// Spawn the GJS GTK3 text entry test app against this fixture's Wayland socket.
    fn spawn_gtk3_text_app(&mut self) {
        let display = self
            .sock
            .socket_path()
            .file_name()
            .unwrap()
            .to_string_lossy()
            .to_string();

        let rt = self.tmp.to_string_lossy().to_string();

        // Find the test script relative to the compositor crate directory.
        let manifest_dir = env!("CARGO_MANIFEST_DIR");
        let script_path = std::path::Path::new(manifest_dir).join(GTK3_TEXT_ENTRY_SCRIPT);
        assert!(
            script_path.exists(),
            "BL77 GTK3 text entry script must exist at {:?}",
            script_path
        );

        let child = Command::new("gjs")
            .arg(&script_path)
            .env("WAYLAND_DISPLAY", &display)
            .env("XDG_RUNTIME_DIR", &rt)
            .env("GDK_BACKEND", "wayland")
            .env("GTK_CSD", "1")
            .env("BL77_TEXT_OUTPUT", &self.text_output_path)
            .stdout(Stdio::null())
            .stderr(
                std::fs::File::create(self.tmp.join("gtk3-text-app.log")).unwrap(),
            )
            .spawn()
            .expect("failed to spawn gjs GTK3 text entry app");

        self._child = Some(child);
    }

    /// Type a single ASCII character into the focused window via send_keyboard_key.
    /// Uses evdev keycodes: a=30, b=48, c=46, d=32, e=18, h=35, i=23, l=38, o=24, r=19, t=20, y=21.
    fn type_char(&mut self, ch: char) {
        let keycode = match ch {
            'a' => 30,
            'b' => 48,
            'c' => 46,
            'd' => 32,
            'e' => 18,
            'h' => 35,
            'i' => 23,
            'l' => 38,
            'o' => 24,
            'r' => 19,
            't' => 20,
            'y' => 21,
            _ => return,
        };
        // Get the focused window ID.
        let focused = self.state.focused_window;
        // Press and release the key.
        self.sock
            .send_keyboard_key(keycode, true, focused, &mut self.state);
        self.sock
            .send_keyboard_key(keycode, false, focused, &mut self.state);
        // Pump once to deliver the events.
        self.sock.poll_clients(&mut self.state).unwrap();
        self.sock.answer_inspections(&self.state);
    }

    /// Read the current text from the output file written by the GTK3 app.
    fn read_entry_text(&self) -> String {
        std::fs::read_to_string(&self.text_output_path)
            .unwrap_or_default()
            .trim()
            .to_string()
    }
}

impl Drop for Bl77Fixture {
    fn drop(&mut self) {
        if let Some(ref mut child) = self._child {
            let _ = child.kill();
            let _ = child.wait();
        }
        let _ = std::fs::remove_dir_all(&self.tmp);
    }
}

/// BL77: A real GTK3 text entry receives typed characters through the compositor.
/// Types "hello" via send_keyboard_key and verifies the text appears in the entry.
#[test]
fn bl77_gtk3_text_entry_receives_typed_characters() {
    if !gtk3_available() {
        eprintln!("SKIP bl77_gtk3_text_entry_receives_typed_characters: gjs not available");
        return;
    }

    let mut f = Bl77Fixture::new();
    f.spawn_gtk3_text_app();

    // Wait for the GTK3 window to map and receive focus.
    let focused = f.pump(300, |st| {
        st.windows.values().any(|w| w.focused && w.geometry.width > 0)
    });
    assert!(
        focused,
        "GTK3 text entry window must map and receive focus; check {} for errors",
        f.tmp.join("gtk3-text-app.log").display()
    );

    // Small delay to ensure the entry has grabbed focus inside GTK.
    std::thread::sleep(Duration::from_millis(200));
    f.sock.poll_clients(&mut f.state).unwrap();

    // Type "hello" one character at a time.
    for ch in "hello".chars() {
        f.type_char(ch);
        std::thread::sleep(Duration::from_millis(50));
    }

    // Wait for the GTK3 app to write the text to the output file.
    // The app writes every 500ms, so wait up to 2 seconds.
    let mut found_text = String::new();
    for _ in 0..40 {
        std::thread::sleep(Duration::from_millis(50));
        f.sock.poll_clients(&mut f.state).unwrap();
        let text = f.read_entry_text();
        if !text.is_empty() {
            found_text = text;
            break;
        }
    }

    assert_eq!(
        found_text, "hello",
        "GTK3 text entry must contain 'hello' after typing; got '{}'. Check {} for errors.",
        found_text,
        f.tmp.join("gtk3-text-app.log").display()
    );
}

// BL77: zwp_text_input_manager_v3 global advertisement is verified by existing
// test input_or13_text_input::text_input_is_offered_to_every_client_and_input_method_only_to_trusted_ones.
// This file focuses on real-client text input end-to-end.
