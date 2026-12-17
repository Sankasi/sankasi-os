//! BL9890 (owner/settings-mac-menu-bar): Settings > Appearance > Menu bar > "Automatically hide and show the menu bar".
//! The choice travels in desktop.json (`menu_bar_auto_hide`) and the compositor acts on it: the top bar surface of an
//! output is not drawn and not hit there while the setting hides it, and comes back when the pointer reaches the top
//! reveal strip. Driven through the real input path (a pointer motion event) and the real composition query
//! (`bar_hidden_on_output`, the same call the frame painter and the pointer router make).
use crate::input::InputSeat;
use crate::state::{CompositorState, MenuBarAutoHide, OutputConfig, Rect, ShellKind, ShellSurfaceId};

fn config(name: &str, size: (u32, u32)) -> OutputConfig {
    OutputConfig {
        name: name.to_string(),
        physical_size: size,
        scale: 1.0,
        refresh_hz: 60,
        transform: crate::output::Transform::Normal,
    }
}

/// A state with one 1920x1080 output and a top bar surface on it, the setting applied as the file says.
fn bar_state(auto_hide: &str) -> (CompositorState, ShellSurfaceId) {
    let mut state = CompositorState::new(config("DP-1", (1920, 1080)));
    state.desktop_config.menu_bar_auto_hide = auto_hide.to_string();
    let id = ShellSurfaceId(9890);
    crate::shell::add_shell_surface(&mut state, id, ShellKind::TopBar, Rect { x: 0, y: 0, width: 1920, height: 28 }, 100);
    let shell = state.shell_surfaces.get_mut(&id).unwrap();
    shell.client_drawn = true;
    (state, id)
}

fn hidden(state: &CompositorState, id: ShellSurfaceId) -> bool {
    let shell = state.shell_surfaces.get(&id).expect("the top bar surface");
    state.bar_hidden_on_output(shell, 0)
}

fn move_pointer(state: &mut CompositorState, x: f64, y: f64) {
    let mut seat = InputSeat::new_test(1920, 1080);
    seat.handle_events(vec![crate::input::CollectedEvent::PointerMotionAbsolute { x, y }], state);
}

#[test]
fn bl9890_off_keeps_the_menu_bar_there() {
    for word in ["off", "", "nonsense"] {
        let (mut state, id) = bar_state(word);
        move_pointer(&mut state, 960.0, 540.0);
        assert!(!hidden(&state, id), "menu_bar_auto_hide = {word:?} must leave the menu bar visible");
        assert_eq!(state.menu_bar_auto_hide_mode(), MenuBarAutoHide::Off);
    }
}

#[test]
fn bl9890_always_hides_the_bar_until_the_pointer_reaches_the_top() {
    let (mut state, id) = bar_state("always");
    assert_eq!(state.menu_bar_auto_hide_mode(), MenuBarAutoHide::Always);
    // the pointer is in the middle of the screen: the bar is hidden
    move_pointer(&mut state, 960.0, 540.0);
    assert!(hidden(&mut state, id), "the menu bar hides while the pointer is away from the top");
    // the pointer at the top of the output brings it back
    move_pointer(&mut state, 960.0, 3.0);
    assert!(!hidden(&state, id), "the pointer in the reveal strip brings the menu bar back");
    // and it hides again once the pointer leaves
    move_pointer(&mut state, 960.0, 400.0);
    assert!(hidden(&state, id), "the menu bar hides again when the pointer leaves the top");
    // the edge of the strip still counts as the top
    move_pointer(&mut state, 0.0, crate::state::MENU_BAR_REVEAL_PX);
    assert!(!hidden(&state, id), "the last pixel of the reveal strip counts as the top");
}

#[test]
fn bl9890_full_screen_only_hides_while_a_window_is_fullscreen() {
    let (mut state, id) = bar_state("fullscreen");
    assert_eq!(state.menu_bar_auto_hide_mode(), MenuBarAutoHide::FullScreen);
    // no window fullscreen: the bar stays even with the pointer away
    state.auto_hide_bars = false;
    move_pointer(&mut state, 960.0, 540.0);
    assert!(!hidden(&state, id), "with no window fullscreen the menu bar stays");
    // a window goes fullscreen: the bar hides
    state.auto_hide_bars = true;
    assert!(hidden(&state, id), "a fullscreen window hides the menu bar");
    // and the pointer at the top brings it back
    move_pointer(&mut state, 960.0, 1.0);
    assert!(!hidden(&state, id), "the pointer at the top brings the menu bar back");
    state.auto_hide_bars = false;
    move_pointer(&mut state, 960.0, 540.0);
    assert!(!hidden(&state, id), "leaving fullscreen leaves the menu bar there");
}

#[test]
fn bl9890_a_pointer_on_another_output_does_not_reveal_this_bars() {
    // Two outputs side by side: the pointer at the top of the right one asks for that output's bar, not the left one's.
    let mut state = CompositorState::new(config("DP-1", (1920, 1080)));
    state.desktop_config.menu_bar_auto_hide = "always".to_string();
    state.register_secondary_output(config("DP-2", (1920, 1080)), (1920, 0));
    let id = ShellSurfaceId(9891);
    crate::shell::add_shell_surface(&mut state, id, ShellKind::TopBar, Rect { x: 0, y: 0, width: 1920, height: 28 }, 100);
    let shell = state.shell_surfaces.get_mut(&id).unwrap();
    shell.client_drawn = true;
    move_pointer(&mut state, 2400.0, 2.0);
    let shell = state.shell_surfaces.get(&id).unwrap();
    assert!(state.bar_hidden_on_output(shell, 0), "the pointer on the right-hand output leaves the left bar hidden");
    // the pointer back on the left output's top brings that bar back
    move_pointer(&mut state, 960.0, 2.0);
    let shell = state.shell_surfaces.get(&id).unwrap();
    assert!(!state.bar_hidden_on_output(shell, 0), "the pointer over the left output reveals the left bar");
}

#[test]
fn bl9890_the_setting_is_the_one_the_compositor_reads_from_desktop_json() {
    // The key the compositor parses is the one Settings writes (apps/settings/src/panels/menu_bar.rs).
    let cfg: crate::config::platform_files::DesktopConfig =
        serde_json::from_str(r#"{"menu_bar_auto_hide": "always"}"#).expect("desktop.json fragment");
    assert_eq!(MenuBarAutoHide::from_config(&cfg.menu_bar_auto_hide), MenuBarAutoHide::Always);
    let plain: crate::config::platform_files::DesktopConfig = serde_json::from_str("{}").expect("empty desktop.json");
    assert_eq!(MenuBarAutoHide::from_config(&plain.menu_bar_auto_hide), MenuBarAutoHide::Off,
        "a file with no menu bar key leaves the bar visible");
    assert_eq!(MenuBarAutoHide::FullScreen.as_config_str(), "fullscreen");
    assert_eq!(MenuBarAutoHide::Always.as_config_str(), "always");
    assert_eq!(MenuBarAutoHide::Off.as_config_str(), "off");
}