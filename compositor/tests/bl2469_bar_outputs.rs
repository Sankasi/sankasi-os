//! BL2469: the top bar is on every active output by default, and desktop.json `bar_outputs` switches it off per output: the
//! compositor skips the bar's surface on a disabled output at the very next frame, draws it again when it is switched back, and
//! gives that output's windows the screen the bar covered. Headless: the compositor's own frame of each output.
#![cfg(feature = "wayland")]
use sankasi_compositor::{
    layer_shell,
    shell,
    state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, ShellKind, ShellSurfaceId},
    windows,
};
use std::collections::HashMap;
use std::time::Instant;

const BAR: [u8; 4] = [250, 40, 200, 255];
const BAR_H: u32 = 28;

fn bar(state: &mut CompositorState, id: u64, width: u32, output: usize) {
    layer_shell::register_layer_surface(state, ShellSurfaceId(id), ShellKind::TopBar, Rect { x: 0, y: 0, width, height: BAR_H }, 10, BAR_H, None, "sankasi-top-bar".into());
    layer_shell::set_layer_buffer(
        state,
        ShellSurfaceId(id),
        ClientBufferPixels { width, height: BAR_H, scale: 1, pixels: BAR.repeat((width * BAR_H) as usize) },
    );
    state.shell_surfaces.get_mut(&ShellSurfaceId(id)).unwrap().output_id = Some(sankasi_compositor::output::OutputId(format!("sankasi-output-{output}")));
}

fn desktop() -> CompositorState {
    let mut state = CompositorState::new(OutputConfig { name: "eDP-1".into(), physical_size: (640, 360), scale: 1., ..Default::default() });
    state.register_secondary_output(
        OutputConfig { name: "HDMI-A-1".into(), physical_size: (800, 450), scale: 1., ..Default::default() },
        (640, 0),
    );
    bar(&mut state, 1, 640, 0);
    bar(&mut state, 2, 800, 1);
    state
}

/// The compositor's frame of output `index`, and how many of its pixels are the bar's colour.
fn frame(state: &mut CompositorState, index: usize) -> (Vec<u8>, usize) {
    let view = (index != 0).then(|| state.enter_output_view(index).unwrap());
    let image = if index == 0 { shell::capture_screenshot(state).unwrap() } else { shell::compose_secondary_frame(state, index).unwrap() };
    if let Some(view) = view {
        state.leave_output_view(view);
    }
    let bar_pixels = image.chunks_exact(4).filter(|p| **p == BAR).count();
    (image, bar_pixels)
}

#[test]
fn bl2469_the_bar_is_on_every_output_by_default_and_a_switch_hides_it_on_one_output_at_the_next_frame() {
    let mut state = desktop();
    // by default every output has its bar
    assert!(state.bar_enabled_on("eDP-1") && state.bar_enabled_on("HDMI-A-1") && state.bar_enabled_on("DP-9"), "default: on everywhere, even on an output not seen yet");
    let (primary_on, primary_bar) = frame(&mut state, 0);
    let (secondary_on, secondary_bar) = frame(&mut state, 1);
    assert_eq!(primary_bar, 640 * BAR_H as usize, "the primary shows its bar");
    assert_eq!(secondary_bar, 800 * BAR_H as usize, "the secondary shows its bar");

    // switch the secondary's bar off (what the live desktop.json path does): the very next frame has no bar pixel on it
    let started = Instant::now();
    assert!(state.set_bar_outputs(HashMap::from([("HDMI-A-1".to_string(), false)])), "a change");
    let applied = started.elapsed();
    let (secondary_off, secondary_bar) = frame(&mut state, 1);
    assert_eq!(secondary_bar, 0, "no bar pixel on the secondary at the next frame");
    assert!(secondary_off != secondary_on);
    assert!(applied.as_millis() < 17, "the switch itself takes effect within one frame: {applied:?}");
    // the primary is untouched, pixel for pixel
    let (primary_after, primary_bar) = frame(&mut state, 0);
    assert_eq!(primary_bar, 640 * BAR_H as usize);
    assert!(primary_after == primary_on, "the primary's frame did not change");
    assert!(!state.set_bar_outputs(HashMap::from([("HDMI-A-1".to_string(), false)])), "the same setting again changes nothing");

    // an output that comes up later has its bar (it is not listed), and switching back restores the secondary's exactly
    assert!(state.bar_enabled_on("DP-9"));
    assert!(state.set_bar_outputs(HashMap::new()));
    let (secondary_back, secondary_bar) = frame(&mut state, 1);
    assert_eq!(secondary_bar, 800 * BAR_H as usize);
    assert!(secondary_back == secondary_on, "switched back, the secondary's frame is what it was");
}

#[test]
fn bl2469_an_output_without_its_bar_gives_its_windows_the_screen_the_bar_covered() {
    let mut state = desktop();
    assert_eq!(windows::top_reserve(&state), BAR_H, "the bar reserves its height");
    // the view of the secondary: its own reserve follows its own switch
    let view = state.enter_output_view(1).unwrap();
    assert_eq!(windows::top_reserve(&state), BAR_H);
    state.leave_output_view(view);
    state.set_bar_outputs(HashMap::from([("HDMI-A-1".to_string(), false)]));
    let view = state.enter_output_view(1).unwrap();
    assert_eq!(windows::top_reserve(&state), 0, "no bar on the secondary: nothing reserved there");
    state.leave_output_view(view);
    assert_eq!(windows::top_reserve(&state), BAR_H, "the primary still reserves its bar");
}

#[test]
fn bl2469_desktop_json_bar_outputs_is_read() {
    let config: sankasi_compositor::config::platform_files::DesktopConfig = serde_json::from_str(r#"{"bar_outputs":{"HDMI-A-1":false,"eDP-1":true}}"#).expect("desktop.json parses");
    assert_eq!(config.bar_outputs.get("HDMI-A-1"), Some(&false));
    assert_eq!(config.bar_outputs.get("eDP-1"), Some(&true));
    let none: sankasi_compositor::config::platform_files::DesktopConfig = serde_json::from_str("{}").unwrap();
    assert!(none.bar_outputs.is_empty(), "absent: every output has its bar");
}

#[test]
fn bl2469_a_lone_output_always_shows_its_bar_whatever_the_setting_says() {
    // one monitor (docs/design/display-bar-toggle.md section 4): a saved off-state does not hide the only bar
    let mut state = CompositorState::new(OutputConfig { name: "eDP-1".into(), physical_size: (640, 360), scale: 1., ..Default::default() });
    bar(&mut state, 1, 640, 0);
    state.set_bar_outputs(HashMap::from([("eDP-1".to_string(), false)]));
    assert!(state.bar_enabled_on("eDP-1"), "the only output keeps its bar");
    assert_eq!(frame(&mut state, 0).1, 640 * BAR_H as usize, "and draws it");
}

#[test]
fn bl2469_at_least_one_output_always_shows_the_bar_even_if_the_setting_hides_it_everywhere() {
    let mut state = desktop();
    // every output set to hide: the primary keeps it, the other one does not show it
    state.set_bar_outputs(HashMap::from([("eDP-1".to_string(), false), ("HDMI-A-1".to_string(), false)]));
    assert!(state.bar_enabled_on("eDP-1") && !state.bar_enabled_on("HDMI-A-1"), "the primary stays");
    assert_eq!(frame(&mut state, 0).1, 640 * BAR_H as usize, "the primary still draws its bar");
    assert_eq!(frame(&mut state, 1).1, 0, "the secondary does not");
    // the primary alone hidden is allowed while the secondary shows its bar
    state.set_bar_outputs(HashMap::from([("eDP-1".to_string(), false)]));
    assert!(!state.bar_enabled_on("eDP-1") && state.bar_enabled_on("HDMI-A-1"));
    assert_eq!(frame(&mut state, 0).1, 0);
    assert_eq!(frame(&mut state, 1).1, 800 * BAR_H as usize);
    // unplug the monitor that showed the last bar: the remaining output gets its bar back at once, without a saved change
    state.remove_output_by_name("HDMI-A-1");
    assert!(state.bar_enabled_on("eDP-1"), "the lone remaining output shows its bar again");
    assert_eq!(state.bar_outputs.get("eDP-1"), Some(&false), "the saved value is untouched: a policy action, not an edit");
}
