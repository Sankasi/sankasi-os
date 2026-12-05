//! BL1892: greeter output hotplug. The greeter's login card (its fullscreen window) stays on the primary output when an output is added,
//! every output has a wallpaper surface, and when the output the card is on is unplugged the card moves to the remaining output,
//! resized to it, with the keyboard still the greeter's (no input lost; the greeter keeps its password because it is the same client,
//! see apps/greeter bl1892 tests). The production hotplug handler, a live headless backend and Wayland socket.
#![cfg(feature = "wayland")]
use sankasi_compositor::{
    backend::{self, HotplugEvent},
    output_hotplug,
    state::{CompositorState, OutputConfig, Rect, ShellKind, ShellSurfaceId, WindowId},
    wayland_socket::WaylandSocket,
    windows,
};

struct Environment(Vec<(&'static str, Option<std::ffi::OsString>)>);
impl Environment {
    fn set(runtime: &std::path::Path) -> Self {
        let keys = ["XDG_RUNTIME_DIR", "SANKASI_NO_XWAYLAND", "SANKASI_HEADLESS_COMPOSE", "SANKASI_GPU"];
        let saved = Self(keys.into_iter().map(|k| (k, sankasi_env::var_os(k))).collect());
        std::env::set_var("XDG_RUNTIME_DIR", runtime);
        std::env::set_var("SANKASI_NO_XWAYLAND", "1");
        std::env::set_var("SANKASI_HEADLESS_COMPOSE", "1");
        std::env::set_var("SANKASI_GPU", "0");
        saved
    }
}
impl Drop for Environment {
    fn drop(&mut self) {
        for (k, v) in &self.0 {
            match v {
                Some(v) => std::env::set_var(k, v),
                None => std::env::remove_var(k),
            }
        }
    }
}

fn connect(name: &str) -> HotplugEvent {
    HotplugEvent::Added { name: name.into(), size: (800, 600), refresh_hz: 60, scale: 1.0 }
}

#[test]
fn bl1892_the_card_stays_on_the_primary_output_every_output_has_a_wallpaper_and_the_card_moves_when_its_output_goes() {
    let runtime = tempfile::tempdir().unwrap();
    let _env = Environment::set(runtime.path());
    let config = OutputConfig { name: "eDP-1".into(), physical_size: (640, 480), scale: 1., ..Default::default() };
    let mut state = CompositorState::new(config.clone());
    state.display_modes.reduced_motion = true;
    state.active_theme.motion.reduce_motion = true;
    let mut backend = backend::init_headless(&mut state).unwrap();
    backend.present_frame(&mut state).unwrap();
    let mut socket = WaylandSocket::bind_with_output(&config).unwrap();
    socket.shell_filter_from_start();

    // the greeter on one output: a wallpaper surface and the card (the greeter's fullscreen window)
    sankasi_compositor::shell::add_shell_surface(&mut state, ShellSurfaceId(1), ShellKind::Wallpaper, Rect { x: 0, y: 0, width: 640, height: 480 }, 0);
    let card = WindowId(7);
    windows::add_window(&mut state, card, "Sankasi OS".into(), Rect { x: 0, y: 0, width: 640, height: 480 }, "sankasi-greeter".into());
    windows::set_focus(&mut state, Some(card));
    let card_before = state.windows[&card].geometry;
    assert_eq!(state.focused_window, Some(card));

    // a second output appears: a wallpaper surface on it, the card where it was, the keyboard still the card's
    output_hotplug::apply(&mut state, &mut socket, &mut backend, connect("DP-1")).unwrap();
    assert_eq!(state.outputs.len(), 2);
    let wallpaper = state.shell_surfaces.get(&ShellSurfaceId(1)).unwrap().clone();
    for idx in 0..2 {
        state.view_output = if idx == 0 { None } else { Some(idx) };
        assert!(state.surface_in_view(&wallpaper), "a wallpaper surface on output {idx}");
    }
    state.view_output = None;
    assert_eq!(state.windows[&card].geometry, card_before, "the card is unchanged when an output is added");
    assert_eq!(state.focused_window, Some(card));
    let card_output = windows::output_for_window(&state, card);
    assert_eq!(card_output, state.desktop_primary_index(), "the card is on the primary output");

    // the desktop's primary becomes the new output and the card goes with it ...
    state.desktop_primary = Some("DP-1".into());
    assert!(windows::move_window_to_output(&mut state, card, 1));
    assert_eq!(windows::output_for_window(&state, card), 1);
    let moved = state.windows[&card].geometry;
    assert!(moved.x >= 640, "the card is on the second output now: {moved:?}");
    // ... and when that output is unplugged the card moves to the remaining one, resized to it, still focused
    let removed = output_hotplug::apply(&mut state, &mut socket, &mut backend, HotplugEvent::Removed { name: "DP-1".into() }).unwrap();
    assert_eq!(removed.migrated_windows, 1);
    assert_eq!(state.outputs.len(), 1);
    assert_eq!(windows::output_for_window(&state, card), 0);
    let g = state.windows[&card].geometry;
    assert!(g.x >= 0 && g.x + g.width as i32 <= 640 && g.y >= 0 && g.y + g.height as i32 <= 480, "the card is inside the remaining output: {g:?}");
    assert_eq!(state.focused_window, Some(card), "no input lost: the greeter still has the keyboard");
    assert!(state.pending_configure.iter().any(|c| c.0 == card), "the greeter was told its new size");
    assert_eq!(state.desktop_primary_index(), 0, "the primary falls back to the remaining output");
}
