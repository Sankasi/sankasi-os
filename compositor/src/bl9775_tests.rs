//! BL9775 (owner, PC5): with Claude Desktop, Slack and Chrome open (all Xwayland, maximised), the Super-key launcher must be
//! on top of every window and typing must go into its search field. Measured live: the launcher (the top bar's
//! `sankasi-launcher` Overlay popover) was drawn above the X11 windows, but a window that mapped or raised itself while it
//! was open (an app restarting, an activation request, an X11 app activating itself) took the keyboard from the bar, and
//! the BL9740 handoff hid the launcher on any app focus, as if that window were the app the launcher had just started.
use crate::state::{CompositorState, OutputConfig, Rect, ShellKind, ShellSurfaceId, WindowId};

fn state() -> CompositorState {
    CompositorState::new(OutputConfig {
        name: "HEADLESS-1".into(),
        physical_size: (2560, 1600),
        scale: 1.0,
        refresh_hz: 60,
        transform: crate::output::Transform::Normal,
        ..Default::default()
    })
}

/// The top bar's launcher popover, as the bar maps it: Overlay layer (50), namespace sankasi-launcher.
fn open_launcher(state: &mut CompositorState) -> ShellSurfaceId {
    let id = ShellSurfaceId(9775_50);
    crate::layer_shell::register_layer_surface(
        state,
        id,
        ShellKind::Launcher,
        Rect { x: 12, y: 36, width: 584, height: 480 },
        50,
        0,
        None,
        "sankasi-launcher".into(),
    );
    if let Some(s) = state.shell_surfaces.get_mut(&id) {
        s.visible = true;
        s.client_drawn = true;
    }
    id
}

fn maximised(state: &mut CompositorState, id: u64, app: &str) -> WindowId {
    let w = WindowId(id);
    crate::windows::add_window(state, w, app.into(), Rect { x: 0, y: 28, width: 1280, height: 772 }, app.into());
    crate::windows::activate(state, w);
    w
}

/// An X11 app's window that maps or raises itself while the launcher is open is not the app the launcher started: the
/// launcher stays on screen. The app the launcher did start (it asked for an activation token) still completes the
/// BL9740 handoff and dismisses it.
#[test]
fn bl9775_a_window_raising_itself_does_not_dismiss_the_open_launcher() {
    let mut st = state();
    maximised(&mut st, 9775_01, "com.anthropic.Claude");
    maximised(&mut st, 9775_02, "slack");
    let launcher = open_launcher(&mut st);
    // no launch is pending (another test's token is not this one's)
    let _ = crate::startup_feedback::take_launch_token(std::time::Instant::now());

    // Chrome activates itself / Photos restarts and maps a new window: no launch token
    maximised(&mut st, 9775_03, "google-chrome");
    assert!(
        st.shell_surfaces.get(&launcher).is_some_and(|s| s.visible),
        "BL9775: an X11 window that raised itself must not hide the open launcher"
    );
    assert!(crate::state::bar_popover_open(&st), "the launcher popover still counts as open");

    // the launcher starts Slack: its token is made, then Slack takes the focus: the handoff closes the launcher
    crate::startup_feedback::note_launch_token();
    crate::windows::activate(&mut st, WindowId(9775_02));
    assert!(
        st.shell_surfaces.get(&launcher).is_some_and(|s| !s.visible),
        "BL9740 kept: the app the launcher started dismisses it"
    );
}

/// A launch token is used once and expires: a focus change with no launcher open does not spend it, and a stale one
/// (older than LAUNCH_TIMEOUT) completes nothing.
#[test]
fn bl9775_the_launch_token_is_spent_only_by_a_handoff() {
    let mut st = state();
    let _ = crate::startup_feedback::take_launch_token(std::time::Instant::now());
    crate::startup_feedback::note_launch_token();
    maximised(&mut st, 9775_11, "com.anthropic.Claude"); // no launcher open: the token stays
    let launcher = open_launcher(&mut st);
    maximised(&mut st, 9775_12, "org.sankasi.clock");
    assert!(st.shell_surfaces.get(&launcher).is_some_and(|s| !s.visible), "the pending launch completed the handoff");

    crate::startup_feedback::note_launch_token();
    let later = std::time::Instant::now() + crate::startup_feedback::LAUNCH_TIMEOUT + std::time::Duration::from_secs(1);
    assert!(!crate::startup_feedback::take_launch_token(later), "a token older than LAUNCH_TIMEOUT is no launch");
}

/// The keyboard: while a bar popover is open and the bar has the keys, a window taking the focus by itself does not take
/// them; with no popover open, or the keys elsewhere, it does (BL9776 kept).
#[test]
fn bl9775_an_open_bar_popover_keeps_the_keyboard() {
    use crate::wayland_socket::overlay_keeps_keyboard;
    assert!(overlay_keeps_keyboard(true, true), "launcher open, bar has the keys: they stay");
    assert!(!overlay_keeps_keyboard(false, true), "no popover open: the window takes the keys (F10 menu-bar focus ends)");
    assert!(!overlay_keeps_keyboard(true, false), "the bar does not have the keys: the window takes them as before");

    // the shipped path: a headless socket has no bar holding the keys, so the window takes the focus as before
    let mut st = state();
    open_launcher(&mut st);
    let w = maximised(&mut st, 9775_21, "slack");
    let mut sock = crate::wayland_socket::WaylandSocket::bind_headless();
    assert!(sock.window_took_focus_in(&st, w), "without the bar holding the keys the window gets them");
}

/// Stacking: the launcher, Control Centre, notifications and the OSK are layer-shell Top/Overlay surfaces, drawn and hit
/// above every window, Xwayland override-redirect windows (menus, tooltips) included.
#[test]
fn bl9775_overlay_layers_stack_above_every_window_including_x11_override_redirect() {
    use crate::wayland_socket::server::WaylandServerState;
    use smithay::wayland::shell::wlr_layer::Layer;
    for layer in [Layer::Top, Layer::Overlay] {
        assert!(
            WaylandServerState::layer_z_order(layer) >= crate::shell::ABOVE_WINDOWS,
            "{layer:?} surfaces are drawn after the windows"
        );
    }
    let mut st = state();
    maximised(&mut st, 9775_31, "com.anthropic.Claude");
    // an override-redirect X11 popup (Electron menu) over the launcher's area, raised above its parent without chrome
    let or = WindowId(9775_32);
    crate::windows::add_window(&mut st, or, "".into(), Rect { x: 40, y: 60, width: 400, height: 300 }, "com.anthropic.Claude".into());
    if let Some(ws) = st.windows.get_mut(&or) {
        ws.chrome = false;
    }
    st.pane.raise(&[or.0]);
    let launcher = open_launcher(&mut st);
    assert_eq!(
        crate::shell::pointer_surface_at(&st, 100.0, 100.0).map(|h| h.0),
        Some(launcher),
        "BL9775: the launcher, not the X11 popup or window under it, is what is under the pointer"
    );
}
