//! BL2990 (hot-plug), BL2993 (unplug restores windows to the primary, replug gives them back), BL2994 (the bar and the launcher belong to the
//! primary): through the production hot-plug handler (`output_hotplug::apply`) on headless outputs.
#![cfg(feature = "wayland")]
use sankasi_compositor::{
    backend::{self, HotplugEvent},
    config::platform_files::new_output_scale,
    output_hotplug,
    shell::add_shell_surface,
    state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, ShellKind, ShellSurfaceId, WindowId},
    wayland_socket::WaylandSocket,
    windows,
};
use std::sync::Mutex;
use std::time::{Duration, Instant};

static SERIAL: Mutex<()> = Mutex::new(());

struct Environment(Vec<(&'static str, Option<std::ffi::OsString>)>);
impl Environment {
    fn set() -> Self {
        let keys = ["SANKASI_NO_XWAYLAND", "SANKASI_HEADLESS_COMPOSE", "SANKASI_GPU"];
        let saved = Self(keys.into_iter().map(|key| (key, sankasi_env::var_os(key))).collect());
        std::env::set_var("SANKASI_NO_XWAYLAND", "1");
        std::env::set_var("SANKASI_HEADLESS_COMPOSE", "1");
        std::env::set_var("SANKASI_GPU", "0");
        saved
    }
}
impl Drop for Environment {
    fn drop(&mut self) {
        for (key, value) in &self.0 {
            match value {
                Some(value) => std::env::set_var(key, value),
                None => std::env::remove_var(key),
            }
        }
    }
}

fn desktop(primary: (u32, u32)) -> (CompositorState, backend::BackendHandle, WaylandSocket) {
    let config = OutputConfig { name: "eDP-1".into(), physical_size: primary, scale: 1., ..Default::default() };
    let mut state = CompositorState::new(config);
    state.display_modes.reduced_motion = true;
    state.active_theme.motion.reduce_motion = true;
    state.display_modes.reduced_transparency = true;
    let mut backend = backend::init_headless(&mut state).unwrap();
    backend.present_frame(&mut state).unwrap();
    (state, backend, WaylandSocket::bind_headless())
}

fn connect(name: &str, size: (u32, u32), scale: f64) -> HotplugEvent {
    HotplugEvent::Added { name: name.into(), size, refresh_hz: 60, scale }
}

fn plug(state: &mut CompositorState, backend: &mut backend::BackendHandle, socket: &mut WaylandSocket, name: &str, size: (u32, u32), scale: f64) -> output_hotplug::Applied {
    let applied = output_hotplug::apply(state, socket, backend, connect(name, size, scale)).expect("applied");
    state.arrangement.keep();
    applied
}

fn unplug(state: &mut CompositorState, backend: &mut backend::BackendHandle, socket: &mut WaylandSocket, name: &str) -> output_hotplug::Applied {
    output_hotplug::apply(state, socket, backend, HotplugEvent::Removed { name: name.into() }).expect("applied")
}

fn window(state: &mut CompositorState, id: u64, geometry: Rect) -> WindowId {
    let id = WindowId(id);
    windows::add_window(state, id, "multi-monitor client".into(), geometry, "bl2990".into());
    let w = state.windows.get_mut(&id).unwrap();
    w.geometry = geometry;
    w.chrome = false;
    w.maximized = false;
    w.ssd_radius = 0;
    w.focus_t = None;
    w.client_pixels = Some(ClientBufferPixels { width: geometry.width, height: geometry.height, scale: 1, pixels: [90u8, 90, 90, 255].repeat((geometry.width * geometry.height) as usize) });
    state.motion.active.clear();
    state.retained.entering.clear();
    id
}

fn within(r: Rect, x: i32, y: i32, w: u32, h: u32) -> bool {
    r.x >= x && r.y >= y && r.x + r.width as i32 <= x + w as i32 && r.y + r.height as i32 <= y + h as i32
}

#[test]
fn bl2990_a_hot_plugged_monitor_joins_the_layout_within_500_ms_and_the_primary_keeps_the_bar_and_the_launcher() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let _env = Environment::set();
    let (mut state, mut backend, mut socket) = desktop((1280, 800));
    add_shell_surface(&mut state, ShellSurfaceId(1), ShellKind::Wallpaper, Rect { x: 0, y: 0, width: 1280, height: 800 }, 0);
    add_shell_surface(&mut state, ShellSurfaceId(2), ShellKind::TopBar, Rect { x: 0, y: 0, width: 1280, height: 28 }, 10);
    add_shell_surface(&mut state, ShellSurfaceId(3), ShellKind::Launcher, Rect { x: 0, y: 28, width: 1280, height: 700 }, 20);
    let started = Instant::now();
    let applied = plug(&mut state, &mut backend, &mut socket, "HDMI-A-1", (1920, 1080), 1.0);
    assert!(started.elapsed() < Duration::from_millis(500), "in the layout within 500 ms, took {:?}", started.elapsed());
    assert!(applied.connected);
    assert_eq!(state.outputs.len(), 2);
    assert_eq!(state.outputs[1].position, (1280, 0));
    // the bar and the launcher are the primary's; the secondary shows the wallpaper (and windows)
    let surface = |state: &CompositorState, id: u64| state.shell_surfaces[&ShellSurfaceId(id)].clone();
    let (wall, bar, launcher) = (surface(&state, 1), surface(&state, 2), surface(&state, 3));
    assert!(state.surface_in_view(&wall) && state.surface_in_view(&bar) && state.surface_in_view(&launcher), "the primary has all three");
    let view = state.enter_output_view(1).unwrap();
    assert!(state.surface_in_view(&wall), "the wallpaper is on every monitor");
    assert!(!state.surface_in_view(&bar), "no top bar on the secondary");
    assert!(!state.surface_in_view(&launcher), "no launcher on the secondary");
    state.leave_output_view(view);
}

#[test]
fn bl2990_a_new_monitor_takes_the_scale_it_was_saved_with_else_its_neighbours_else_1() {
    // nothing saved: the neighbour's scale, fitted to the panel; none beside it: 1.0
    assert_eq!(new_output_scale(None, "HDMI-A-1", (3840, 2160), Some(1.5)), 1.5);
    assert_eq!(new_output_scale(None, "HDMI-A-1", (1920, 1080), None), 1.0);
    assert_eq!(new_output_scale(None, "HDMI-A-1", (3840, 2160), Some(1.0)), 1.0, "a 4K beside a 1.0 monitor is 1.0, as asked");
    // a scale the person saved for that connector wins over the neighbour
    let saved = r#"{"output_scales": {"HDMI-A-1": 2.0}}"#;
    assert_eq!(new_output_scale(Some(saved), "HDMI-A-1", (3840, 2160), Some(1.0)), 2.0);
    assert_eq!(new_output_scale(Some(saved), "DP-2", (3840, 2160), Some(1.25)), 1.25, "another connector is not that entry");
    // never so large that the desktop is under 960 x 540 logical
    assert!(new_output_scale(None, "HDMI-A-1", (1280, 720), Some(2.0)) <= 1.3333334);
    // garbage in the file is the same as nothing
    assert_eq!(new_output_scale(Some("{"), "HDMI-A-1", (1920, 1080), Some(1.5)), 1.5);
}

#[test]
fn bl2993_unplugging_a_monitor_moves_its_windows_to_the_primary_fitted_in_the_same_stacking_order_and_replugging_gives_them_back() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let _env = Environment::set();
    let (mut state, mut backend, mut socket) = desktop((1280, 800));
    // 1920x1080 at 1.5 = 1280 x 720 logical, to the right of the primary
    plug(&mut state, &mut backend, &mut socket, "HDMI-A-1", (1920, 1080), 1.5);
    assert_eq!(state.outputs[1].config.logical_size(), (1280, 720));
    let on_primary = window(&mut state, 1, Rect { x: 100, y: 100, width: 300, height: 200 });
    let small = window(&mut state, 2, Rect { x: 1280 + 100, y: 120, width: 400, height: 300 });
    let big = window(&mut state, 3, Rect { x: 1280 + 20, y: 40, width: 1400, height: 700 });
    let full = window(&mut state, 4, Rect { x: 1280, y: 0, width: 1280, height: 720 });
    state.windows.get_mut(&full).unwrap().maximized = true;
    windows::set_window_output(&mut state, small, Some(1));
    windows::set_window_output(&mut state, big, Some(1));
    windows::set_window_output(&mut state, full, Some(1));
    for id in [on_primary, small, big, full] {
        windows::set_focus(&mut state, Some(id));
    }
    let order_before: Vec<_> = state.focus_mru().collect();
    let originals: Vec<_> = [small, big].iter().map(|id| state.windows[id].geometry).collect();

    let applied = unplug(&mut state, &mut backend, &mut socket, "HDMI-A-1");
    assert_eq!(applied.migrated_windows, 3, "the three windows of the pulled monitor");
    assert_eq!(state.outputs.len(), 1);
    for id in [small, big, full] {
        assert_eq!(windows::output_for_window(&state, id), 0, "{id:?} is on the primary");
        let g = state.windows[&id].geometry;
        assert!(within(g, 0, 28, 1280, 800 - 28), "{id:?} usable inside the primary: {g:?}");
        assert!(g.width >= 320 && g.height >= 240 || g.width == 1280, "a window is never made smaller than 320 x 240 by the move: {g:?}");
    }
    assert!(state.windows[&big].geometry.width <= 1280, "the window wider than the primary is fitted to it");
    assert!(state.windows[&full].maximized, "maximized stays maximized");
    assert_eq!(state.focus_mru().collect::<Vec<_>>(), order_before, "the stacking order is the same");

    // the same monitor again (the event's scale is only the default: the monitor comes back as it was)
    let started = Instant::now();
    let applied = plug(&mut state, &mut backend, &mut socket, "HDMI-A-1", (1920, 1080), 1.0);
    assert!(started.elapsed() < Duration::from_millis(500), "restored within 500 ms, took {:?}", started.elapsed());
    assert_eq!(applied.migrated_windows, 3, "three windows went home");
    assert_eq!(state.outputs[1].position, (1280, 0), "in its old place");
    assert_eq!(state.outputs[1].config.scale, 1.5, "at its old scale");
    assert_eq!(state.windows[&small].geometry, originals[0], "the normal window is where and what size it was");
    assert_eq!(state.windows[&big].geometry, originals[1], "and the large one too");
    assert_eq!(windows::output_for_window(&state, small), 1);
    assert_eq!(windows::output_for_window(&state, full), 1);
    assert!(state.windows[&full].maximized, "still maximized");
    assert_eq!(state.windows[&full].geometry.width, 1280, "and filling the monitor it came back to");
    assert_eq!(windows::output_for_window(&state, on_primary), 0);
    assert_eq!(state.windows[&on_primary].geometry, Rect { x: 100, y: 100, width: 300, height: 200 }, "the primary's own window never moved");
    assert_eq!(state.focus_mru().collect::<Vec<_>>(), order_before, "stacking order after the return");
}

#[test]
fn bl2993_a_window_the_person_moved_after_the_unplug_is_left_where_they_put_it() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let _env = Environment::set();
    let (mut state, mut backend, mut socket) = desktop((1280, 800));
    plug(&mut state, &mut backend, &mut socket, "HDMI-A-1", (1280, 800), 1.0);
    let moved = window(&mut state, 1, Rect { x: 1280 + 100, y: 100, width: 400, height: 300 });
    let kept = window(&mut state, 2, Rect { x: 1280 + 500, y: 200, width: 400, height: 300 });
    windows::set_window_output(&mut state, moved, Some(1));
    windows::set_window_output(&mut state, kept, Some(1));
    unplug(&mut state, &mut backend, &mut socket, "HDMI-A-1");
    state.windows.get_mut(&moved).unwrap().geometry.x += 60;
    let moved_to = state.windows[&moved].geometry;
    let applied = plug(&mut state, &mut backend, &mut socket, "HDMI-A-1", (1280, 800), 1.0);
    assert_eq!(applied.migrated_windows, 1, "only the one that was not touched goes home");
    assert_eq!(state.windows[&moved].geometry, moved_to);
    assert_eq!(windows::output_for_window(&state, moved), 0);
    assert_eq!(windows::output_for_window(&state, kept), 1);
}

#[test]
fn bl2990_a_monitor_to_the_left_of_the_primary_comes_back_to_the_left_and_a_different_display_on_the_connector_is_a_new_one() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let _env = Environment::set();
    let (mut state, mut backend, mut socket) = desktop((1280, 800));
    // the left monitor, the way Settings > Display arranges it
    state.register_secondary_output(OutputConfig { name: "DP-2".into(), physical_size: (1024, 768), scale: 1.0, refresh_hz: 60, ..Default::default() }, (-1024, 0));
    let before = (state.outputs[0].position, state.outputs[1].position);
    assert_eq!(before.1.0 - before.0.0, -1024);
    unplug(&mut state, &mut backend, &mut socket, "DP-2");
    plug(&mut state, &mut backend, &mut socket, "DP-2", (1024, 768), 1.0);
    let (primary, back) = (state.outputs.iter().find(|o| o.primary).unwrap().position, state.outputs.iter().find(|o| o.config.name == "DP-2").unwrap().position);
    assert_eq!(back.0 - primary.0, -1024, "to the left of the primary again, not appended on the right");
    // another display on the same connector: it does not inherit the arrangement or the scale
    let mut other = CompositorState::new(OutputConfig { name: "eDP-1".into(), physical_size: (1280, 800), scale: 1., ..Default::default() });
    other.output_memory.insert("DP-2".into(), sankasi_compositor::state::OutputMemory { ident: Some("DEL DELL U2720Q #1".into()), offset: (-1024, 0), scale: 2.0, windows: vec![] });
    let (_, scale, remembered) = other.place_returning_output("DP-2", Some("SAM ODYSSEY #9"), (1920, 1080), 1.0);
    assert!(!remembered && scale == 1.0, "a different EDID is a different display");
    let (position, scale, remembered) = other.place_returning_output("DP-2", Some("DEL DELL U2720Q #1"), (1920, 1080), 1.0);
    assert!(remembered && scale == 1.5 || remembered && scale == 2.0, "the same one is remembered: {scale}");
    assert_eq!(position, (-1024 + 0, 0));
}

#[test]
fn bl2994_changing_the_primary_moves_the_bar_and_the_launcher_at_once_and_the_bar_strip_is_only_where_the_bar_is() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let _env = Environment::set();
    let (mut state, mut backend, mut socket) = desktop((1280, 800));
    add_shell_surface(&mut state, ShellSurfaceId(2), ShellKind::TopBar, Rect { x: 0, y: 0, width: 1280, height: 28 }, 10);
    add_shell_surface(&mut state, ShellSurfaceId(3), ShellKind::Launcher, Rect { x: 0, y: 28, width: 1280, height: 700 }, 20);
    plug(&mut state, &mut backend, &mut socket, "HDMI-A-1", (1280, 800), 1.0);
    let seen_on = |state: &mut CompositorState, index: usize| -> (bool, bool) {
        let (bar, launcher) = (state.shell_surfaces[&ShellSurfaceId(2)].clone(), state.shell_surfaces[&ShellSurfaceId(3)].clone());
        let view = (index != 0).then(|| state.enter_output_view(index).unwrap());
        let seen = (state.surface_in_view(&bar), state.surface_in_view(&launcher));
        if let Some(view) = view {
            state.leave_output_view(view);
        }
        seen
    };
    assert_eq!((seen_on(&mut state, 0), seen_on(&mut state, 1)), ((true, true), (false, false)));
    // the desktop's primary is chosen (Settings or the hot key): the very next frame has the bar and the launcher there
    state.desktop_primary = Some("HDMI-A-1".into());
    assert_eq!((seen_on(&mut state, 0), seen_on(&mut state, 1)), ((false, false), (true, true)));
    state.desktop_primary = None;
    assert_eq!(seen_on(&mut state, 0), (true, true));

    // a maximized window moved to a monitor keeps clear of that monitor's own bar only
    let id = window(&mut state, 1, Rect { x: 0, y: 28, width: 1280, height: 772 });
    state.windows.get_mut(&id).unwrap().maximized = true;
    state.set_bar_outputs([("HDMI-A-1".to_string(), false)].into_iter().collect());
    assert!(windows::move_window_to_output(&mut state, id, 1));
    assert_eq!(state.windows[&id].geometry.y, 0, "no strip on the monitor whose bar is off");
    assert!(windows::move_window_to_output(&mut state, id, 0));
    assert_eq!(state.windows[&id].geometry.y, 28, "the strip on the monitor with the bar");
}
