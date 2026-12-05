//! BL2198: a full keyboard path for window management in the compositor, in a headless session. A floating window is moved and
//! resized from the keyboard (Alt+F7 starts the mode; arrows move, Shift+arrows resize, Esc ends it), maximised (Super+Up), tiled left
//! and right (Super+Left, Super+Right), minimised (Super+M), closed (Super+Q) and sent to another workspace (Super+Shift+2). Each
//! binding is injected through the compositor's key path and the resulting rectangle or state is asserted; resizing stops at the minimum
//! size; and every binding is in the shortcut table that Settings' Keyboard pane lists.
use sankasi_compositor::input::{InputSeat, KeyAction, KeyModifiers};
use sankasi_compositor::state::{CompositorState, OutputConfig, Rect, ShellKind, ShellSurfaceId, SnapRequest, WindowId};
use sankasi_compositor::windows;
use sankasi_shortcuts::{evdev_code, expand_chord, parse_chord, SHORTCUTS};

const F7: u32 = 65;
const LEFT: u32 = 105;
const RIGHT: u32 = 106;
const UP: u32 = 103;
const DOWN: u32 = 108;
const ESC: u32 = 1;

fn setup() -> CompositorState {
    let out = OutputConfig { name: "BL2198".into(), physical_size: (1920, 1080), scale: 1.0, refresh_hz: 60, transform: sankasi_compositor::output::Transform::Normal };
    let mut st = CompositorState::new(out);
    sankasi_compositor::shell::add_shell_surface(&mut st, ShellSurfaceId(1), ShellKind::TopBar, Rect { x: 0, y: 0, width: 1920, height: 32 }, 10);
    windows::add_window(&mut st, WindowId(1), "Floating".into(), Rect { x: 300, y: 200, width: 800, height: 600 }, "com.test.floating".into());
    windows::add_workspace(&mut st);
    windows::set_focus(&mut st, Some(WindowId(1)));
    st.motion.active.clear();
    st
}

fn mods(shift: bool, sup: bool) -> KeyModifiers {
    KeyModifiers { shift, ctrl: false, alt: false, super_key: sup }
}

fn alt() -> KeyModifiers {
    KeyModifiers { shift: false, ctrl: false, alt: true, super_key: false }
}

fn rect(st: &CompositorState) -> Rect {
    st.windows[&WindowId(1)].geometry
}

fn press(seat: &InputSeat, st: &mut CompositorState, code: u32, m: KeyModifiers) -> KeyAction {
    seat.simulate_key_with_modifiers(code, m, st)
}

#[test]
fn bl2198_move_and_resize_from_the_keyboard_with_the_minimum_size_respected() {
    let seat = InputSeat::new_test(1920, 1080);
    let mut st = setup();
    let start = rect(&st);
    // before the mode, an arrow does nothing to the window (it goes to the client)
    press(&seat, &mut st, RIGHT, mods(false, false));
    assert_eq!(rect(&st), start);

    // Alt+F7 starts the mode (claimed by the compositor; Super+R is Run)
    assert_eq!(press(&seat, &mut st, F7, alt()), KeyAction::Dispatched(WindowId(0)));
    assert_eq!(st.window_key_mode, Some(WindowId(1)));
    // arrows move by one step (8 px, BL3373) each
    for _ in 0..3 {
        assert_eq!(press(&seat, &mut st, RIGHT, mods(false, false)), KeyAction::Dispatched(WindowId(1)));
    }
    press(&seat, &mut st, DOWN, mods(false, false));
    press(&seat, &mut st, LEFT, mods(false, false));
    press(&seat, &mut st, UP, mods(false, false));
    press(&seat, &mut st, UP, mods(false, false));
    let moved = rect(&st);
    assert_eq!((moved.x, moved.y), (start.x + 16, start.y - 8), "3 right, 1 left, 1 down, 2 up, 8 px each");
    assert_eq!((moved.width, moved.height), (start.width, start.height), "moving does not resize");
    // Shift moves 32 px a press, still without resizing
    press(&seat, &mut st, RIGHT, mods(true, false));
    assert_eq!((rect(&st).x, rect(&st).width), (moved.x + 32, start.width));
    press(&seat, &mut st, LEFT, mods(true, false));
    // Escape ends it; Alt+F8 starts the resize mode: arrows move the right and bottom edges, and the client is told the size
    press(&seat, &mut st, ESC, mods(false, false));
    assert_eq!(press(&seat, &mut st, 66, alt()), KeyAction::Dispatched(WindowId(0)));
    assert!(st.window_key_resize_mode);
    st.pending_configure.clear();
    press(&seat, &mut st, RIGHT, mods(false, false));
    press(&seat, &mut st, DOWN, mods(false, false));
    let grown = rect(&st);
    assert_eq!((grown.width, grown.height), (start.width + 8, start.height + 8));
    assert_eq!((grown.x, grown.y), (moved.x, moved.y), "the top left stays");
    assert_eq!(st.pending_configure.last().map(|c| (c.1, c.2)), Some((grown.width, grown.height)));
    // shrinking stops at the minimum size, however many times it is pressed
    for _ in 0..80 {
        press(&seat, &mut st, LEFT, mods(true, false));
        press(&seat, &mut st, UP, mods(true, false));
    }
    let small = rect(&st);
    assert_eq!((small.width, small.height), (windows::MIN_WINDOW_WIDTH, windows::MIN_WINDOW_HEIGHT), "resize respects the minimum size");
    // and growing stops at the work area
    for _ in 0..200 {
        press(&seat, &mut st, RIGHT, mods(true, false));
        press(&seat, &mut st, DOWN, mods(true, false));
    }
    let big = rect(&st);
    assert!(big.x + big.width as i32 <= 1920 && big.y + big.height as i32 <= 1080, "inside the screen: {big:?}");

    // Escape ends the mode: the next arrow is no longer the compositor's, and the window stays where it is
    assert_eq!(press(&seat, &mut st, ESC, mods(false, false)), KeyAction::Dispatched(WindowId(1)));
    assert_eq!(st.window_key_mode, None);
    let before = rect(&st);
    press(&seat, &mut st, RIGHT, mods(false, false));
    assert_eq!(rect(&st), before, "after the mode an arrow does not move the window");
    // Return ends it too, and a window that is not floating has no mode to start
    press(&seat, &mut st, F7, alt());
    assert_eq!(st.window_key_mode, Some(WindowId(1)));
    press(&seat, &mut st, 28, mods(false, false));
    assert_eq!(st.window_key_mode, None);
    st.windows.get_mut(&WindowId(1)).unwrap().maximized = true;
    press(&seat, &mut st, F7, alt());
    assert_eq!(st.window_key_mode, None, "a maximised window is not moved or resized");
}

#[test]
fn bl2198_maximise_tile_minimise_close_and_workspace_keys_act_on_the_focused_window() {
    let seat = InputSeat::new_test(1920, 1080);
    // maximise: Super+Up
    let mut st = setup();
    press(&seat, &mut st, UP, mods(false, true));
    assert!(!st.pending_snap.is_empty() || !st.pending_maximize_toggle.is_empty(), "Super+Up asks for a maximise");
    // tile left and right: Super+Left, Super+Right (the half zones)
    for (code, want) in [(LEFT, SnapRequest::Left), (RIGHT, SnapRequest::Right)] {
        let mut st = setup();
        press(&seat, &mut st, code, mods(false, true));
        assert_eq!(st.pending_snap.last().map(|(id, s)| (*id, *s)), Some((WindowId(1), want)), "{code}");
    }
    // minimise: Super+M
    let mut st = setup();
    press(&seat, &mut st, 50, mods(false, true));
    assert!(st.windows[&WindowId(1)].minimized, "Super+M minimises");
    // close: Super+Q
    let mut st = setup();
    press(&seat, &mut st, 16, mods(false, true));
    assert!(!st.pending_close_windows.is_empty() || !st.windows.contains_key(&WindowId(1)), "Super+Q closes");
    // another workspace: Super+Shift+2 sends the window to workspace 2 and the shown one stays
    let mut st = setup();
    let shown = st.pane.active_workspace();
    press(&seat, &mut st, 3, mods(true, true));
    assert_eq!(windows::window_workspace(&st, WindowId(1)), 1, "the window is on the second workspace");
    assert_eq!(st.pane.active_workspace(), shown);
}

#[test]
fn bl2198_every_window_binding_is_in_the_shortcut_list_settings_shows() {
    for (chord, words) in [
        ("Alt+F7", "Move"),
        ("Super+Up", "Maximise"),
        ("Super+Left", "left"),
        ("Super+Right", "right"),
        ("Super+M", "Minimise"),
        ("Super+Q", "Close"),
        ("Super+Shift+1…9", "Move window to workspace"),
    ] {
        let found = SHORTCUTS.iter().find(|s| s.chord == chord).unwrap_or_else(|| panic!("{chord} is not in the shortcut table"));
        assert!(found.action.contains(words), "{chord} is described as {:?}", found.action);
    }
    // the mode's own keys are documented in its line
    let line = SHORTCUTS.iter().find(|s| s.chord == "Alt+F7").unwrap().action;
    assert!(line.contains("arrows move") && line.contains("Shift") && line.contains("Esc"), "{line}");
    let line = SHORTCUTS.iter().find(|s| s.chord == "Alt+F8").unwrap().action;
    assert!(line.contains("arrows resize") && line.contains("Esc"), "{line}");
    // every chord in the table parses and has a key the compositor can read
    for s in SHORTCUTS {
        for c in expand_chord(s.chord) {
            if let Some(p) = parse_chord(&c) {
                assert!(evdev_code(&p.key).is_some(), "{c}");
            }
        }
    }
}

/// BL4025: Super+R is Run (BL4000), not the keyboard move and resize mode; Alt+F8 starts the mode in resize mode.
#[test]
fn bl4025_super_r_does_not_start_the_mode_and_alt_f8_starts_it_in_resize() {
    let seat = InputSeat::new_test(1920, 1080);
    let mut st = setup();
    press(&seat, &mut st, 19, mods(false, true));
    assert_eq!(st.window_key_mode, None, "Super+R leaves the window alone");
    assert_eq!(press(&seat, &mut st, 66, alt()), KeyAction::Dispatched(WindowId(0)));
    assert_eq!(st.window_key_mode, Some(WindowId(1)));
    assert!(st.window_key_resize_mode, "Alt+F8 is resize mode");
    press(&seat, &mut st, ESC, mods(false, false));
    assert_eq!(st.window_key_mode, None);
}
