//! BL2476: Super+Alt+= magnifies the screen from 1.0x to 2.0x in 0.25x steps, centred on the pointer, by the compositor's own scaling of
//! the composed frame (never a client or X11 magnifier); Super+Alt+- steps back. Headless: the real input path, the real CPU
//! frame path and the pixels the display takes.
#![cfg(feature = "wayland")]
use sankasi_compositor::{
    backend::{self, BackendHandle},
    input::CollectedEvent as E,
    state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, WindowId},
    windows, zoom,
};
use std::sync::Mutex;
use std::time::Instant;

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

const RED: [u8; 3] = [220, 30, 30];

fn desktop() -> (CompositorState, BackendHandle) {
    let mut state = CompositorState::new(OutputConfig { name: "BL2476".into(), physical_size: (640, 360), scale: 1., ..Default::default() });
    state.display_modes.reduced_motion = true;
    state.active_theme.motion.reduce_motion = true;
    state.display_modes.reduced_transparency = true;
    state.keyboard_layer = true;
    // a red 40 x 30 window with the screen centre (320, 180) in the middle of it
    let geometry = Rect { x: 300, y: 165, width: 40, height: 30 };
    windows::add_window(&mut state, WindowId(1), "zoom client".into(), geometry, "bl2476".into());
    let w = state.windows.get_mut(&WindowId(1)).unwrap();
    w.geometry = geometry;
    w.chrome = false;
    w.maximized = false;
    w.ssd_radius = 0;
    w.focus_t = None;
    w.client_pixels = Some(ClientBufferPixels { width: 40, height: 30, scale: 1, pixels: [RED[0], RED[1], RED[2], 255].repeat(40 * 30) });
    state.motion.active.clear();
    state.retained.entering.clear();
    state.cursor_position = (320.0, 180.0);
    let backend = backend::init_headless(&mut state).unwrap();
    (state, backend)
}

fn shown(backend: &mut BackendHandle, state: &mut CompositorState) -> Vec<u8> {
    backend.mark_dirty_whole();
    backend.present_frame(state).unwrap();
    backend.displayed().0.to_vec()
}

fn red_columns(frame: &[u8], width: u32, y: u32) -> Vec<u32> {
    (0..width)
        .filter(|x| {
            let i = ((y * width + x) * 4) as usize;
            let px = [frame[i], frame[i + 1], frame[i + 2]];
            // clearly the window's red (the edge pixels of a magnified window are blends)
            px[0] as i32 - px[1].max(px[2]) as i32 >= 60
        })
        .collect()
}

fn keys(backend: &mut BackendHandle, state: &mut CompositorState, codes: &[(u32, bool)]) {
    backend.device_events(codes.iter().map(|(keycode, pressed)| E::KeyboardKey { keycode: *keycode, pressed: *pressed }).collect(), state);
}

/// Super+Alt+key, once.
fn chord(backend: &mut BackendHandle, state: &mut CompositorState, key: u32) {
    keys(backend, state, &[(125, true), (56, true), (key, true), (key, false), (56, false), (125, false)]);
}

#[test]
fn bl2476_super_alt_equals_four_times_magnifies_to_2x_around_the_pointer_and_minus_steps_back() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let _env = Environment::set();
    let (mut state, mut backend) = desktop();
    let before = shown(&mut backend, &mut state);
    assert!((38..=42).contains(&red_columns(&before, 640, 180).len()), "1.0x: the window is 40 px wide");

    let mut levels = Vec::new();
    for _ in 0..4 {
        chord(&mut backend, &mut state, 13); // Super+Alt+=
        levels.push(state.zoom_level);
    }
    assert_eq!(levels, [1.25, 1.5, 1.75, 2.0], "0.25 steps");

    // 2.0x around the pointer (at the screen centre): the window is twice as wide and still centred on the pointer
    let zoomed = shown(&mut backend, &mut state);
    let red = red_columns(&zoomed, 640, 180);
    assert!((76..=84).contains(&red.len()), "2.0x: the window is about 80 px wide, {} px", red.len());
    let centre = (red[0] + red[red.len() - 1]) as f32 / 2.0;
    assert!((centre - 320.0).abs() <= 2.0, "centred on the pointer: {centre}");
    assert_eq!(zoom::viewport(640, 360, state.zoom_level, (320.0, 180.0)), (160, 90, 320, 180), "the viewport is the middle quarter of the screen");

    // the pointer moves: the view follows it (here to the top left corner, where the viewport is kept on the screen)
    state.cursor_position = (50.0, 30.0);
    let corner = shown(&mut backend, &mut state);
    assert_eq!(zoom::viewport(640, 360, state.zoom_level, (50.0, 30.0)), (0, 0, 320, 180));
    assert!(red_columns(&corner, 640, 180).is_empty(), "the window is not in the top left quarter any more");
    assert_ne!(zoomed, corner, "a different part of the screen");

    // Super+Alt+- steps back down to 1.0x and the frame is the unzoomed one again
    for want in [1.75, 1.5, 1.25, 1.0, 1.0] {
        chord(&mut backend, &mut state, 12);
        assert_eq!(state.zoom_level, want);
    }
    assert!((38..=42).contains(&red_columns(&shown(&mut backend, &mut state), 640, 180).len()), "back to 1.0x");
    // BL2630 (12213fc96) widened the range to the Accessibility pane's 1.0x to 4.0x: the chord keeps stepping by 0.25 up to 4.0x, which is the most
    for step in 1..=12 {
        chord(&mut backend, &mut state, 13);
        assert_eq!(state.zoom_level, 1.0 + 0.25 * step as f32);
    }
    chord(&mut backend, &mut state, 13);
    assert_eq!(state.zoom_level, 4.0, "4.0x is the most");
}

#[test]
fn bl2476_the_magnified_frame_is_made_in_the_time_of_a_frame() {
    // a full HD frame magnified to 2.0x: the scaling pass the display path adds (the budget of a 60 Hz frame is 16.7 ms)
    let mut frame = vec![90u8; 1920 * 1080 * 4];
    let started = Instant::now();
    zoom::apply(&mut frame, 1920, 1080, 2.0, (960.0, 540.0));
    let took = started.elapsed();
    println!("BL2476: a 1920 x 1080 frame magnified to 2.0x in {took:?} (debug build: {})", cfg!(debug_assertions));
    // the 17 ms budget is a release-build figure: an unoptimised build runs this loop an order of magnitude slower (asked of the coordinator)
    if !cfg!(debug_assertions) {
        assert!(took.as_millis() <= 17, "the zoom pass takes {took:?}");
    }
}
