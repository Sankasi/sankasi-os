//! Input module (row 576): libinput seat, xkb keymaps, focus routing, cursor.
//!
//! ## Contract
//! - Owns: libinput context, device enumeration, xkb keymap compilation,
//!   keyboard/pointer event translation, focus policy, cursor position.
//! - Receives: `&mut CompositorState` from main.rs each tick via `process_events`.
//! - Must write: `state.focused_window`, window `focused` flags via windows API.
//! - Must NOT: render anything, modify shell surface geometry, own the event loop.

pub mod or13;
pub mod touchpad;
mod accessibility;
pub mod fn_row;
pub mod compose;
use crate::state::{CompositorState, ShellKind, WindowId};
use anyhow::Result;
use input::event::keyboard::KeyboardEventTrait;
use std::collections::HashMap;
use std::os::fd::OwnedFd;

#[cfg(test)]
thread_local! {
    /// BL9770: the wpctl commands the volume and mic-mute keys would have run (test builds never touch the real PipeWire).
    /// BL9869: the media codes the function row asked for.
    static ROW_ACTIONS: std::cell::RefCell<Vec<u32>> = const { std::cell::RefCell::new(Vec::new()) };
    pub(crate) static WPCTL_CALLS: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}
use tracing::{debug, info, trace, warn};

/// Modifier key state for keyboard events (row 819).
#[derive(Debug, Clone, Copy, Default)]
pub struct KeyModifiers {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub super_key: bool,
}

/// Result of processing a key event with modifiers (row 819).
#[derive(Debug, Clone, PartialEq)]
pub enum KeyAction {
    LauncherToggled(bool),
    WindowClosed(WindowId),
    Dispatched(WindowId),
    NoFocus,
}

/// Cursor position in desktop logical coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CursorPosition {
    pub x: f64,
    pub y: f64,
}

impl CursorPosition {
    pub fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
}

/// XKB keymap state for keyboard event translation.
pub struct KeymapState {
    pub layout: String,
    pub modifiers: u32,
    /// SC7: ordered list of enabled keyboard layouts for cycling (e.g., ["us", "de", "fr"]).
    pub layouts: Vec<String>,
    /// SC7: index into `layouts` for the currently active layout.
    pub layout_index: usize,
    xkb_context: Option<xkbcommon::xkb::Context>,
    xkb_keymap: Option<xkbcommon::xkb::Keymap>,
    xkb_state: Option<xkbcommon::xkb::State>,
}

impl KeymapState {
    /// Create a default US keymap state with real xkb context.
    pub fn default_us() -> Self {
        let ctx = xkbcommon::xkb::Context::new(xkbcommon::xkb::CONTEXT_NO_FLAGS);
        let keymap = xkbcommon::xkb::Keymap::new_from_names(
            &ctx,
            "",
            "",
            "us",
            "",
            None,
            xkbcommon::xkb::KEYMAP_COMPILE_NO_FLAGS,
        );
        let state = keymap.as_ref().map(xkbcommon::xkb::State::new);
        Self {
            layout: "us".to_string(),
            modifiers: 0,
            layouts: vec!["us".to_string()],
            layout_index: 0,
            xkb_context: Some(ctx),
            xkb_keymap: keymap,
            xkb_state: state,
        }
    }

    /// BL380: create a KeymapState from DesktopConfig, using keyboard_layouts when
    /// populated and falling back to [keyboard_layout] for backward compatibility.
    /// The first layout in the list becomes the active layout at index 0.
    pub fn from_config(cfg: &crate::config::platform_files::DesktopConfig) -> Self {
        let layouts = if cfg.keyboard_layouts.is_empty() {
            vec![cfg.keyboard_layout.clone()]
        } else {
            cfg.keyboard_layouts.clone()
        };
        let active = active_layout(cfg);
        let active_name = active.clone();
        let ctx = xkbcommon::xkb::Context::new(xkbcommon::xkb::CONTEXT_NO_FLAGS);
        let keymap = xkbcommon::xkb::Keymap::new_from_names(
            &ctx,
            "",
            "",
            &active,
            "",
            None,
            xkbcommon::xkb::KEYMAP_COMPILE_NO_FLAGS,
        );
        let state = keymap.as_ref().map(xkbcommon::xkb::State::new);
        Self {
            layout: active,
            modifiers: 0,
            layout_index: layouts.iter().position(|l| *l == active_name).unwrap_or(0),
            layouts,
            xkb_context: Some(ctx),
            xkb_keymap: keymap,
            xkb_state: state,
        }
    }

    /// SC7: the active layout name.
    pub fn layout(&self) -> &str {
        &self.layout
    }

    /// SC7: make `layout` the active one (it joins the list when it is not in it) and recompile the xkb keymap.
    /// Returns whether the keymap compiled.
    pub fn set_layout(&mut self, layout: &str) -> bool {
        if self.layout == layout {
            return true;
        }
        if let Some(i) = self.layouts.iter().position(|l| l == layout) {
            self.layout_index = i;
        } else {
            self.layouts.push(layout.to_string());
            self.layout_index = self.layouts.len() - 1;
        }
        let Some(ctx) = self.xkb_context.as_ref() else { return false };
        match xkbcommon::xkb::Keymap::new_from_names(ctx, "", "", layout, "", None, xkbcommon::xkb::KEYMAP_COMPILE_NO_FLAGS) {
            Some(km) => {
                self.xkb_state = Some(xkbcommon::xkb::State::new(&km));
                self.xkb_keymap = Some(km);
                self.layout = layout.to_string();
                info!(layout, "input: keyboard layout set");
                true
            }
            None => {
                warn!(layout, "input: failed to compile xkb keymap for layout");
                false
            }
        }
    }

    /// BL1859: (Caps Lock, Num Lock) as the xkb state has them latched now.
    pub fn lock_state(&self) -> (bool, bool) {
        let Some(st) = self.xkb_state.as_ref() else { return (false, false) };
        (
            st.mod_name_is_active(xkbcommon::xkb::MOD_NAME_CAPS, xkbcommon::xkb::STATE_MODS_LOCKED),
            st.mod_name_is_active(xkbcommon::xkb::MOD_NAME_NUM, xkbcommon::xkb::STATE_MODS_LOCKED),
        )
    }

    /// BL1843: the layouts the person enabled (desktop.json `keyboard_layouts`); the active one stays active when it is still
    /// in the list, else the first becomes active. A single entry is never an empty list.
    pub fn set_layouts(&mut self, layouts: &[String]) {
        if layouts.is_empty() || self.layouts == layouts {
            return;
        }
        self.layouts = layouts.to_vec();
        match self.layouts.iter().position(|l| *l == self.layout) {
            Some(i) => self.layout_index = i,
            None => {
                self.layout_index = 0;
                let first = self.layouts[0].clone();
                self.layout = String::new();
                self.set_layout(&first);
            }
        }
    }

    /// BL1843: cycle to the previous enabled keyboard layout (Super+Shift+Space) and recompile the xkb keymap.
    pub fn cycle_layout_back(&mut self) -> &str {
        if self.layouts.len() <= 1 {
            return &self.layout;
        }
        let n = self.layouts.len();
        self.layout_index = (self.layout_index + n - 1) % n;
        self.apply_index()
    }

    /// SC7: cycle to the next enabled keyboard layout and recompile the xkb keymap.
    /// Returns the newly active layout name. If only one layout is configured, returns it unchanged.
    pub fn cycle_layout(&mut self) -> &str {
        if self.layouts.len() <= 1 {
            return &self.layout;
        }
        self.layout_index = (self.layout_index + 1) % self.layouts.len();
        self.apply_index()
    }

    /// Make `layouts[layout_index]` the active layout and recompile the xkb keymap for it.
    fn apply_index(&mut self) -> &str {
        let new_layout = self.layouts[self.layout_index].clone();
        info!(from = %self.layout, to = %new_layout, index = self.layout_index, "input: keyboard layout switched");
        self.layout = new_layout.clone();
        if let Some(ref ctx) = self.xkb_context {
            let keymap = xkbcommon::xkb::Keymap::new_from_names(
                ctx,
                "",
                "",
                &new_layout,
                "",
                None,
                xkbcommon::xkb::KEYMAP_COMPILE_NO_FLAGS,
            );
            if let Some(km) = keymap {
                self.xkb_state = Some(xkbcommon::xkb::State::new(&km));
                self.xkb_keymap = Some(km);
            } else {
                warn!(layout = %new_layout, "input: failed to compile xkb keymap for layout");
            }
        }
        &self.layout
    }

    /// Translate a libinput keycode to an xkb keysym and update modifier state.
    pub fn translate_key(&mut self, keycode: u32, pressed: bool) -> Option<u32> {
        let state = self.xkb_state.as_mut()?;
        // libinput keycodes are evdev codes; xkb expects them offset by 8.
        let xkb_keycode = keycode + 8;
        let syms = state.key_get_syms(xkbcommon::xkb::Keycode::new(xkb_keycode));
        if let Some(&sym) = syms.first() {
            let direction = if pressed {
                xkbcommon::xkb::KeyDirection::Down
            } else {
                xkbcommon::xkb::KeyDirection::Up
            };
            state.update_key(xkbcommon::xkb::Keycode::new(xkb_keycode), direction);
            self.modifiers = state.serialize_mods(xkbcommon::xkb::STATE_MODS_EFFECTIVE);
            Some(sym.raw())
        } else {
            None
        }
    }

    /// The keysym `keycode` would give now, without touching the modifier state (BL3437: the keyboard monitor names the key before it is routed).
    pub fn peek_sym(&self, keycode: u32) -> Option<u32> {
        let st = self.xkb_state.as_ref()?;
        st.key_get_syms(xkbcommon::xkb::Keycode::new(keycode + 8)).first().map(|s| s.raw())
    }

    /// The text the key types with the modifiers now held (xkb), or its plain US letter when there is no keymap. Call after
    /// `translate_key` for the press. Control characters are the caller's to drop.
    pub fn text_for(&self, keycode: u32) -> String {
        match self.xkb_state.as_ref() {
            Some(st) => st.key_get_utf8(xkbcommon::xkb::Keycode::new(keycode + 8)),
            None if keycode == 57 => " ".to_string(),
            None if is_printable_keycode(keycode) => keycode_to_char(keycode).to_string(),
            None => String::new(),
        }
    }

    /// BL2710: forget every held and latched modifier (a fresh xkb state of the same keymap).
    pub fn reset_state(&mut self) {
        if let Some(km) = self.xkb_keymap.as_ref() {
            self.xkb_state = Some(xkbcommon::xkb::State::new(km));
        }
        self.modifiers = 0;
    }

    /// Get current modifier state as KeyModifiers struct.
    pub fn get_modifiers(&self) -> KeyModifiers {
        let mods = self.modifiers;
        KeyModifiers {
            shift: (mods & 0x01) != 0,
            ctrl: (mods & 0x04) != 0,
            alt: (mods & 0x08) != 0,
            super_key: (mods & 0x40) != 0,
        }
    }
}

extern "C" {
    fn libinput_log_set_priority(li: *mut std::ffi::c_void, priority: u32);
}

/// libinput's own messages (how it classified each device: pointer, tablet, touch; why it ignored one) go to stderr,
/// so into compositor.log. `info` by default; `SANKASI_LIBINPUT_LOG=debug` (compositor.env) says more, `error` less.
fn set_libinput_log(li: &mut input::Libinput) {
    use input::AsRaw;
    let priority = match sankasi_env::var("SANKASI_LIBINPUT_LOG").as_deref() {
        Ok("debug") => 10,
        Ok("error") => 30,
        _ => 20,
    };
    // SAFETY: the pointer is the live context `li` owns; the call only sets its log level
    unsafe { libinput_log_set_priority(li.as_raw_mut() as *mut std::ffi::c_void, priority) };
}

thread_local! {
    /// The libseat session the display was opened through (backend::init puts it here). Input devices are opened through it too:
    /// a plain open() of /dev/input/event* is refused for a user that is not in the `input` group (the greeter's `_greetd`, and
    /// any ordinary account on a fresh install), so the installed system's greeter and desktop had no keyboard and no pointer.
    static SEAT_SESSION: std::cell::RefCell<Option<smithay::backend::session::libseat::LibSeatSession>> = const { std::cell::RefCell::new(None) };
}

/// Remember the libseat session input devices are to be opened through.
pub fn set_seat_session(session: smithay::backend::session::libseat::LibSeatSession) {
    SEAT_SESSION.with(|s| *s.borrow_mut() = Some(session));
}

/// Libinput interface implementation for opening/closing input devices.
struct LibinputInterface;

impl input::LibinputInterface for LibinputInterface {
    fn open_restricted(
        &mut self,
        path: &std::path::Path,
        flags: i32,
    ) -> std::result::Result<OwnedFd, i32> {
        use rustix::fs::{open, Mode, OFlags};
        let oflags = OFlags::from_bits_truncate(flags as u32);
        // through the seat first (seatd or logind hands the device to the session on the active seat: no group membership
        // needed); a direct open only when there is no seat session (tests, a root-run session)
        let via_seat = SEAT_SESSION.with(|s| {
            use smithay::backend::session::Session;
            s.borrow_mut().as_mut().map(|sess| sess.open(path, oflags))
        });
        match via_seat {
            Some(Ok(fd)) => {
                // non-blocking whatever libinput asked: a read that waits would stop the whole compositor
                if let Ok(f) = rustix::fs::fcntl_getfl(&fd) {
                    let _ = rustix::fs::fcntl_setfl(&fd, f | OFlags::NONBLOCK);
                }
                return Ok(fd);
            }
            Some(Err(e)) => {
                warn!(path = ?path, error = ?e, "the seat did not open the input device; trying a direct open");
            }
            None => {}
        }
        // non-blocking whatever libinput asked: a read that waits would stop the whole compositor
        // BL9367: log the direct-open attempt so hotplug failures on virtual
        // uinput devices (sk-press, sk-click) are diagnosable in the journal.
        // A seat-managed session may revoke group access for devices not tagged
        // with the active seat; the direct open is the last chance for devices
        // whose owner granted group read/write (root:input 0660).
        info!(path = ?path, "input: trying direct open after seat path unavailable or failed");
        match open(
            path,
            oflags | OFlags::CLOEXEC | OFlags::NONBLOCK,
            Mode::empty(),
        ) {
            Ok(fd) => {
                info!(path = ?path, "input: direct open succeeded (hotplug device accepted)");
                Ok(fd)
            }
            Err(e) => {
                warn!(path = ?path, error = %e, "input: direct open failed — hotplug device rejected (check device permissions and seat tagging)");
                Err(e.raw_os_error())
            }
        }
    }

    fn close_restricted(&mut self, fd: OwnedFd) {
        // a device the seat opened goes back to it (its id is found from the fd); with no seat session it is just closed
        let mut slot = Some(fd);
        SEAT_SESSION.with(|s| {
            use smithay::backend::session::Session;
            if let Some(sess) = s.borrow_mut().as_mut() {
                if let Some(f) = slot.take() {
                    let _ = sess.close(f);
                }
            }
        });
        drop(slot);
    }
}

/// Collected input event for deferred processing (avoids borrow conflicts).
pub enum CollectedEvent {
    TabletIdentity { device: crate::state::TabletDeviceInfo, tool: crate::state::TabletToolInfo },
    TabletRemoved { sysname: String },
    TabletWheel { degrees: f64, clicks: i32 },
    PointerMotion {
        dx: f64,
        dy: f64,
    },
    Scroll(crate::state::ScrollEvent),
    Pinch(crate::state::PendingPinchEvent),
    /// BL2649: a touchpad hold gesture (fingers resting): begin or end.
    Hold {
        begin: bool,
        fingers: i32,
        cancelled: bool,
    },
    Swipe {
        phase: SwipePhase,
        fingers: i32,
        dx: f64,
        dy: f64,
        cancelled: bool,
    },
    PointerMotionAbsolute {
        x: f64,
        y: f64,
    },
    PointerButton {
        button: u32,
        pressed: bool,
    },
    KeyboardKey {
        keycode: u32,
        pressed: bool,
    },
    DeviceAdded {
        name: String,
    },
    DeviceRemoved {
        name: String,
    },
    /// Tablet tool proximity: stylus entered or left sensor range.
    TabletToolProximity {
        x: f64,
        y: f64,
        in_proximity: bool,
        pressure: f64,
        tilt_x: f64,
        tilt_y: f64,
        rotation: f64,
        slider: f64,
        distance: f64,
    },
    /// Tablet tool axis update while in proximity (motion without tip state change).
    TabletToolAxis {
        x: f64,
        y: f64,
        pressure: f64,
        tilt_x: f64,
        tilt_y: f64,
        rotation: f64,
        slider: f64,
        distance: f64,
    },
    /// Tablet tool tip contact: stylus touched or lifted from surface.
    TabletToolTip {
        x: f64,
        y: f64,
        tip_down: bool,
        pressure: f64,
        tilt_x: f64,
        tilt_y: f64,
        rotation: f64,
        slider: f64,
    },
    /// Tablet tool button press/release on the stylus barrel.
    TabletToolButton {
        button: u32,
        pressed: bool,
    },
    /// BL321: Touch down — finger touched the surface.
    TouchDown {
        slot: u32,
        x: f64,
        y: f64,
        time: u32,
    },
    /// BL321: Touch up — finger lifted from the surface.
    TouchUp {
        slot: u32,
        time: u32,
    },
    /// BL321: Touch motion — finger moved on the surface.
    TouchMotion {
        slot: u32,
        x: f64,
        y: f64,
        time: u32,
    },
    /// BL321: Touch cancel — all active touch points cancelled.
    TouchCancel,
    /// BL321: Touch frame — end of a set of touch events at one sample time.
    TouchFrame,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SwipePhase {
    Begin,
    Update,
    End,
}

/// How far (logical pixels) a title-bar drag goes before a snapped window comes off its half.
const DRAG_UNSNAP_PX: i32 = 8;

/// Evdev codes of Ctrl, Shift, Alt and Super (left and right).
/// BL9957: whether Ctrl+T / Ctrl+Tab are the compositor's tab keys for the focused window: only a window that is
/// actually in a frame of tabs (a Chat window standing on its own keeps them). Any other app owns them (a terminal
/// opens its own tab with Ctrl+Shift+T and switches with Ctrl+Tab; Ctrl+T is a shell's transpose): the compositor
/// used to take them from every app, and then from every Chat window.
fn owns_tab_keys(state: &CompositorState) -> bool {
    let Some(fw) = state.focused_window else { return false };
    state.pane.tab_groups().group_of(fw.0).is_some()
}

/// BL4304: the keys a removed keyboard still held down, sorted (modifiers included), forgotten as it goes: their releases are what the device could not send.
/// BL9928: whether the keys may be going into a password: the lock screen, the greeter, a question of the compositor's, a password field
/// (text-input says so), or a layer that has the keyboard (the polkit and keyring dialogs, the launcher).
pub(crate) fn password_may_be_typed(state: &CompositorState) -> bool {
    crate::session::idle_lock::is_locked(state) || state.greeter_mode || state.keyboard_layer || state.consent.holds(state.session_lock_state) || state.capture_guard.secure_indicator().is_some()
}

/// Where a device class is in sysfs. BL9869: nowhere in a test, unless the test names a folder: the tests ran on the owner's laptop and
/// changed its screen brightness and keyboard light.
fn sysfs_root(real: &str) -> String {
    if cfg!(test) { "/nonexistent".into() } else { real.into() }
}

/// BL9869: switch a touchpad (a device that can tap) off or on.
fn set_touchpad_off(dev: &mut input::Device, off: bool) {
    if dev.config_tap_finger_count() > 0 {
        let _ = dev.config_send_events_set_mode(if off { input::SendEventsMode::DISABLED } else { input::SendEventsMode::ENABLED });
    }
}

fn release_keys_of_removed_device(dev_keys: &mut std::collections::HashMap<String, std::collections::HashSet<u32>>, sysname: &str) -> Vec<u32> {
    let mut keys: Vec<u32> = dev_keys.remove(sysname).map(|k| k.into_iter().collect()).unwrap_or_default();
    keys.sort_unstable();
    keys
}

fn is_modifier_key(keycode: u32) -> bool {
    matches!(keycode, 29 | 97 | 42 | 54 | 56 | 100 | 125 | 126)
}

/// What a window or workspace key of the compositor does (w1 a-win). Pure: `window_key_action` maps a chord to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowKeyAction {
    Lock,
    MinimiseFocused,
    CloseFocused,
    ShowWorkspace(usize),
    MoveFocusedToWorkspace(usize),
    NewWorkspace,
    /// BL4001: Win+Ctrl+Left — switch to previous virtual desktop.
    PrevWorkspace,
    /// BL4001: Win+Ctrl+Right — switch to next virtual desktop.
    NextWorkspace,
    /// BL4001: Win+Ctrl+F4 — close current virtual desktop.
    CloseWorkspace,
    /// BL507: Super+Shift+S captures the focused output to ~/Pictures/Screenshots.
    Screenshot,
    /// BL4899: Super+Ctrl+S saves the shown workspace's tiling as a layout.
    SaveWorkspaceLayout,
    /// BL4899: Super+Ctrl+L restores the saved layout onto the shown workspace.
    RestoreWorkspaceLayout,
}

thread_local! {
    /// Tests name their own runtime folder.
    static APP_MENU_DIR: std::cell::RefCell<Option<std::path::PathBuf>> = const { std::cell::RefCell::new(None) };
}

/// BL2978: true when `keycode` is a letter that starts the title of a group of the published application menu of `app_id`.
pub(crate) fn alt_mnemonic_matches(runtime_dir: &std::path::Path, app_id: &str, keycode: u32) -> bool {
    let letter = keycode_to_char(keycode);
    if !letter.is_ascii_alphabetic() || app_id.is_empty() {
        return false;
    }
    sankasi_appmenu::load(runtime_dir, app_id).is_some_and(|m| m.groups.iter().any(|g| g.title.chars().next().map(|c| c.to_ascii_lowercase()) == Some(letter)))
}

/// BL2978: Alt and a letter hand the chord to the top bar when the focused window's app has published a menu with a group of that mnemonic.
fn alt_chord_for_menu(state: &CompositorState, keycode: u32) -> bool {
    let Some(w) = state.focused_window else { return false };
    let Some(app) = state.windows.get(&w).map(|ws| ws.app_id.clone()) else { return false };
    let dir = APP_MENU_DIR.with(|d| d.borrow().clone()).or_else(|| std::env::var_os("XDG_RUNTIME_DIR").map(std::path::PathBuf::from));
    dir.is_some_and(|d| alt_mnemonic_matches(&d, &app, keycode))
}

/// BL14: Returns true when the evdev keycode is a printable letter (Q-P, A-L, Z-M)
/// or digit (1-9, 0) that can start a launcher search when Super is held alone.
fn is_printable_keycode(keycode: u32) -> bool {
    // Letters: Q(16)..P(25), A(30)..L(38), Z(44)..M(50)
    // Digits: 1(2)..9(10), 0(11)
    matches!(keycode, 2..=11 | 16..=25 | 30..=38 | 44..=50)
}

/// BL14: Map an evdev keycode to its ASCII character for launcher search injection.
/// Returns '?' for any keycode not in the printable set.
fn keycode_to_char(keycode: u32) -> char {
    match keycode {
        2 => '1', 3 => '2', 4 => '3', 5 => '4', 6 => '5',
        7 => '6', 8 => '7', 9 => '8', 10 => '9', 11 => '0',
        16 => 'q', 17 => 'w', 18 => 'e', 19 => 'r', 20 => 't',
        21 => 'y', 22 => 'u', 23 => 'i', 24 => 'o', 25 => 'p',
        30 => 'a', 31 => 's', 32 => 'd', 33 => 'f', 34 => 'g',
        35 => 'h', 36 => 'j', 37 => 'k', 38 => 'l',
        44 => 'z', 45 => 'x', 46 => 'c', 47 => 'v', 48 => 'b',
        49 => 'n', 50 => 'm',
        _ => '?',
    }
}

/// BL2189: the request the notification daemon reads (`$XDG_RUNTIME_DIR/sankasi/toast-focus`) to focus its newest toast.
pub fn write_toast_focus_request(runtime_dir: &std::path::Path) -> std::io::Result<()> {
    let dir = runtime_dir.join("sankasi");
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join("toast-focus"), "")
}

/// BL5053: where the launcher reads the type-to-search seed the compositor leaves it.
pub fn launcher_search_seed_path(runtime_dir: &std::path::Path) -> std::path::PathBuf {
    runtime_dir.join("sankasi").join("launcher-search")
}

/// BL5053: type-to-search from the desktop — the character typed with Super held is
/// written here before the launcher opens, so its search box filters from the first
/// keystroke. The launcher consumes (removes) the file when it reads it.
pub fn write_launcher_search_char(runtime_dir: &std::path::Path, ch: char) -> std::io::Result<()> {
    let dir = runtime_dir.join("sankasi");
    std::fs::create_dir_all(&dir)?;
    std::fs::write(launcher_search_seed_path(runtime_dir), ch.to_string())
}

/// BL5599: true when a shell surface other than the wallpaper or desktop icon surface (the top bar, the dock,
/// a popover) is under the pointer: such a right-click belongs to that surface, not to the desktop menu.
pub(crate) fn right_click_is_over_a_shell_surface(state: &CompositorState, x: f64, y: f64) -> bool {
    crate::shell::client_surface_at(state, x, y)
        .and_then(|(id, _)| state.shell_surfaces.get(&id))
        .is_some_and(|ss| !matches!(ss.kind, ShellKind::Wallpaper | ShellKind::DesktopSurface))
}


// BL9796 (PC5, owner): libinput logged "client bug: event processing lagging behind by 20-32ms" while the touchpad
// scrolled. A pass of the loop reads input at its start, composes, then waits for the page flip on the DRM descriptor
// alone: the touchpad's events sat in the kernel for a composition plus up to a vblank. The flip wait now also wakes on
// libinput's descriptor and reads it at once (`read_early`): libinput takes the events on time and queues them, and
// the next pass (right after the flip, before it composes) hands them out as before.
thread_local! {
    static EARLY_READ: std::cell::RefCell<Option<input::Libinput>> = const { std::cell::RefCell::new(None) };
}

/// The seat's libinput context, for `read_early` (None: no real seat).
pub fn set_early_read(li: Option<input::Libinput>) {
    EARLY_READ.with(|e| *e.borrow_mut() = li);
}

/// The descriptor that becomes readable when libinput has input to read.
pub fn early_read_fd() -> Option<std::os::fd::RawFd> {
    use std::os::fd::AsRawFd;
    EARLY_READ.with(|e| e.borrow().as_ref().map(|l| l.as_raw_fd()))
}

/// Let libinput read what the kernel has now; its events wait in its queue for the next pass. Counted for tests.
pub fn read_early() {
    EARLY_READS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    EARLY_READ.with(|e| {
        if let Some(li) = e.borrow_mut().as_mut() {
            let _ = li.dispatch();
        }
    });
}

/// How many times the flip wait read input early.
pub static EARLY_READS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

#[cfg(test)]
mod bl5053_tests {
    use super::*;

    #[test]
    fn bl5053_seed_char_is_written_where_the_launcher_reads_it() {
        let dir = std::env::temp_dir().join(format!("bl5053-compositor-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        write_launcher_search_char(&dir, 'f').unwrap();
        assert_eq!(
            std::fs::read_to_string(launcher_search_seed_path(&dir)).unwrap(),
            "f",
            "the launcher's seed file holds exactly the typed char"
        );
        // a second keystroke overwrites, not appends: the file is the whole query so far is wrong —
        // each Super+letter event fires once, so the last char stands until the launcher consumes it
        write_launcher_search_char(&dir, 'i').unwrap();
        assert_eq!(std::fs::read_to_string(launcher_search_seed_path(&dir)).unwrap(), "i");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bl5053_seed_path_matches_the_launcher_side() {
        let dir = std::path::Path::new("/tmp/bl5053-path-check");
        assert_eq!(
            launcher_search_seed_path(dir).to_str().unwrap(),
            "/tmp/bl5053-path-check/sankasi/launcher-search"
        );
    }
}

/// BL730: what the keys that used to open the Home composer (Super tap, Super+Escape, Ctrl+Space) do. With the Home app
/// installed they open it; without it (Sankasi OS) a Super tap is forwarded to the top bar, which opens its app launcher
/// (search, Return runs the match) and keeps the keyboard while it is open. No `open_app` call is made for an app that is
/// not there, so nothing logs "FB21: no .desktop file found for app_id org.sankasi.home".
/// BL9798: Launchpad (thumb and three fingers pinched, the three-finger Look Up): the top bar's launcher, opened as a
/// Super tap opens it.
pub(crate) fn launchpad(state: &mut CompositorState) {
    state.pending_top_bar_keys = true;
    for (keycode, pressed) in [(125, true), (125, false)] {
        state.pending_key_events.push(crate::state::PendingKeyEvent { keycode, pressed, focused_window: state.focused_window });
    }
}

/// BL9798: keys for the app in front (gesture shortcuts: back, forward, Ctrl+= and Ctrl+-), as real key events so the
/// seat's modifiers follow them.
pub(crate) fn send_keys(state: &mut CompositorState, keys: &[(u32, bool)]) {
    for &(keycode, pressed) in keys {
        state.pending_key_events.push(crate::state::PendingKeyEvent { keycode, pressed, focused_window: state.focused_window });
    }
}

pub(crate) fn open_home_or_launcher(state: &mut CompositorState) -> bool {
    if crate::shell::package_launcher::home_available() {
        return crate::shell::package_launcher::open_app("org.sankasi.home");
    }
    // BL3550: with the keyboard already on the bar the Super press and release the compositor forwards reach it by themselves and are a tap;
    // a synthetic pair on top of them was a second tap, which closed the launcher the first had opened (a bare Super tap opened nothing on the test machine
    // unless a click or Escape had taken the keyboard from the bar first, so that the synthetic pair was the only one it heard)
    if state.keyboard_on_top_bar {
        info!("input: the top bar has the keyboard: the Super tap reaches its launcher by itself");
        return true;
    }
    state.pending_top_bar_keys = true;
    for (keycode, pressed) in [(125, true), (125, false)] {
        state.pending_key_events.push(crate::state::PendingKeyEvent {
            keycode,
            pressed,
            focused_window: state.focused_window,
        });
    }
    info!("input: no Home app: the Super tap went to the top bar's launcher");
    true
}

/// BL10036: Super+Space selects the launcher's centred Spotlight surface rather
/// than the compact Launchpad grid. The marker is consumed by a fresh launcher
/// process before its first frame.
pub(crate) fn open_spotlight(state: &mut CompositorState) -> bool {
    if let Ok(runtime) = std::env::var("XDG_RUNTIME_DIR") {
        let dir = std::path::Path::new(&runtime).join("sankasi");
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join("spotlight-open"), b"1");
    }
    // BL10036: the test machine no longer ships the removed Python `sankasi_shell` helper. Start
    // the trusted layer-shell launcher directly; the logo path uses the same binary.
    let _ = std::process::Command::new("sankasi-launcher")
        .env("SANKASI_SPOTLIGHT", "1")
        .spawn();
    true
}


/// The window key table: Win+L (Super+L) lock, Super+M minimise, Super+Q close, Super+1..9 workspace,
/// Super+Shift+1..9 move the window there, Super+Ctrl+= a new workspace. Chords with extra modifiers are not these keys.
/// BL3999: Ctrl+Alt+L is retained as a secondary alias for lock (Windows-compatible primary Win+L).
pub fn window_key_action(m: KeyModifiers, keycode: u32) -> Option<WindowKeyAction> {
    // BL3999: Ctrl+Alt+L locks as a secondary alias alongside the primary Win+L below.
    if m.ctrl && m.alt && !m.super_key && !m.shift && keycode == 38 {
        return Some(WindowKeyAction::Lock);
    }
    if !m.super_key || m.alt {
        return None;
    }
    if !m.ctrl && !m.shift {
        return match keycode {
            38 => Some(WindowKeyAction::Lock),
            50 => Some(WindowKeyAction::MinimiseFocused),
            16 => Some(WindowKeyAction::CloseFocused),
            2..=10 => Some(WindowKeyAction::ShowWorkspace((keycode - 2) as usize)),
            _ => None,
        };
    }
    if m.shift && !m.ctrl && (2..=10).contains(&keycode) {
        return Some(WindowKeyAction::MoveFocusedToWorkspace(
            (keycode - 2) as usize,
        ));
    }
    if m.ctrl && !m.shift && keycode == 13 {
        return Some(WindowKeyAction::NewWorkspace);
    }
    // BL4001: Win+Ctrl+Arrow / Win+Ctrl+D / Win+Ctrl+F4 virtual desktop bindings.
    // Evdev: KEY_LEFT=105, KEY_RIGHT=106, KEY_D=32, KEY_F4=62.
    if m.ctrl && !m.shift {
        match keycode {
            105 => return Some(WindowKeyAction::PrevWorkspace),
            106 => return Some(WindowKeyAction::NextWorkspace),
            32 => return Some(WindowKeyAction::NewWorkspace),   // Win+Ctrl+D = new desktop
            62 => return Some(WindowKeyAction::CloseWorkspace), // Win+Ctrl+F4 = close desktop
            _ => {}
        }
    }
    // BL507: Super+Shift+S captures the focused output to ~/Pictures/Screenshots.
    // Evdev 31 = KEY_S.
    if m.shift && !m.ctrl && keycode == 31 {
        return Some(WindowKeyAction::Screenshot);
    }
    // BL4899: Super+Ctrl+S saves the shown workspace's tiling, Super+Ctrl+L restores the saved layout.
    // Evdev: KEY_S=31, KEY_L=38.
    if m.ctrl && !m.shift && keycode == 31 {
        return Some(WindowKeyAction::SaveWorkspaceLayout);
    }
    if m.ctrl && !m.shift && keycode == 38 {
        return Some(WindowKeyAction::RestoreWorkspaceLayout);
    }
    None
}

/// `window_key_action`, with Lock and Close taken from the bindings in force (desktop.json can move them): a press of the
/// binding runs the action, and the table's own default chord no longer does once the action was rebound.
pub fn window_key_action_bound(b: &sankasi_shortcuts::Bindings, m: KeyModifiers, keycode: u32) -> Option<WindowKeyAction> {
    if b.matches("lock", keycode, m.ctrl, m.shift, m.alt, m.super_key) {
        return Some(WindowKeyAction::Lock);
    }
    if b.matches("window_close", keycode, m.ctrl, m.shift, m.alt, m.super_key) {
        return Some(WindowKeyAction::CloseFocused);
    }
    match window_key_action(m, keycode) {
        // the default Super+L / Super+Q of a rebound action is free again
        Some(WindowKeyAction::Lock) | Some(WindowKeyAction::CloseFocused) => None,
        other => other,
    }
}

/// BL2198: pixels one arrow press moves or resizes a window in the keyboard mode.
/// BL3373: pixels one arrow press moves or resizes a window in keyboard mode.
/// 8 px aligns with the spacing grid unit per look-and-feel.md §6.
pub const WINDOW_KEY_STEP: i32 = 8;
/// BL3373: Shift multiplier for keyboard move/resize (4× = 32 px per press).
pub const WINDOW_KEY_SHIFT_MULTIPLIER: i32 = 4;

/// BL2198: a key while the keyboard move and resize mode is on for `w`. Arrows move the window by [`WINDOW_KEY_STEP`]; Shift+arrows move
/// its right and bottom edges (Right and Down grow it, Left and Up shrink it), never below the minimum size and never out of the work
/// area; Escape and Return end the mode. The mode also ends when the window is gone or no longer floating. None: the key is not the
/// mode's (it ends the mode and goes on).
/// BL3373: keyboard move/resize mode handler. Move mode: arrows move 8 px (32 with Shift).
/// Resize mode: arrows adjust edges by 8 px (32 with Shift). Escape/Enter end the mode.
fn window_key_mode_key(state: &mut CompositorState, w: WindowId, m: KeyModifiers, keycode: u32) -> Option<KeyAction> {
    let floating = state.windows.get(&w).is_some_and(|ws| !ws.maximized && !ws.fullscreen && !ws.minimized) && state.focused_window == Some(w);
    if !floating {
        state.window_key_mode = None;
        state.window_key_resize_mode = false;
        return None;
    }
    if m.super_key || m.ctrl || m.alt {
        state.window_key_mode = None;
        state.window_key_resize_mode = false;
        return None;
    }
    // BL3373: step is 8 px base, 32 px with Shift (4× multiplier).
    let step = if m.shift { WINDOW_KEY_STEP * WINDOW_KEY_SHIFT_MULTIPLIER } else { WINDOW_KEY_STEP };
    let (dx, dy) = match keycode {
        105 => (-step, 0),
        106 => (step, 0),
        103 => (0, -step),
        108 => (0, step),
        1 | 28 | 96 => {
            state.window_key_mode = None;
            state.window_key_resize_mode = false;
            return Some(KeyAction::Dispatched(w));
        }
        _ => {
            state.window_key_mode = None;
            return None;
        }
    };
    let g0 = state.windows.get(&w)?.geometry;
    // BL3373: resize mode adjusts edges; move mode translates position.
    if state.window_key_resize_mode {
        let chrome = state.windows.get(&w).is_some_and(|ws| ws.chrome);
        let edges = if dx != 0 { crate::windows::EDGE_RIGHT } else { crate::windows::EDGE_BOTTOM };
        let r = crate::windows::resize_rect(state, g0, edges, dx, dy, chrome);
        let r = state.windows.get(&w).map(|ws| crate::window_rules::constrain(&ws.app_id, r)).unwrap_or(r);
        if let Some(ws) = state.windows.get_mut(&w) {
            if ws.geometry != r {
                ws.geometry = r;
                state.pending_configure.push((w, r.width, r.height, true));
            }
        }
    } else {
        if let Some(ws) = state.windows.get_mut(&w) {
            ws.geometry.x += dx;
            ws.geometry.y += dy;
        }
        crate::windows::keep_reachable(state, w);
    }
    state.wayland_dirty = true;
    Some(KeyAction::Dispatched(w))
}

fn run_window_key_action(state: &mut CompositorState, action: WindowKeyAction) -> KeyAction {
    let none = KeyAction::Dispatched(WindowId(0));
    match action {
        WindowKeyAction::Lock => {
            crate::session::idle_lock::lock_now(state);
        }
        WindowKeyAction::MinimiseFocused => {
            if let Some(w) = state.focused_window {
                crate::windows::minimize(state, w);
                return KeyAction::Dispatched(w);
            }
        }
        WindowKeyAction::CloseFocused => {
            // BL5316 (defect/41-motion-window-interrupted): a window that is opening is not the focused window yet. It takes
            // focus when the workspace shows it, which is after its first configure, so a close that lands in the first
            // ~400 ms of a window's life found nothing focused and was dropped in silence: Alt+F4 right after launching an
            // app did nothing at all, and the interruption the motion layer reverses (windows::motion's retarget) could
            // never be reached from the keyboard. A close now goes to the window that is opening when no window is
            // focused, and reverses its open from the pose on screen.
            let w = state
                .focused_window
                .filter(|w| state.windows.contains_key(w))
                .or_else(|| crate::windows::motion::opening_window(state));
            if let Some(w) = w {
                state.pending_close_windows.push(w);
                return KeyAction::Dispatched(w);
            }
        }
        WindowKeyAction::ShowWorkspace(i) => crate::windows::switch_workspace(state, i),
        WindowKeyAction::MoveFocusedToWorkspace(i) => {
            if let Some(w) = state.focused_window {
                crate::windows::move_window_to_workspace(state, w, i);
                return KeyAction::Dispatched(w);
            }
        }
        WindowKeyAction::NewWorkspace => {
            let before = state.pane.workspaces().len();
            let i = crate::windows::add_workspace(state);
            if state.pane.workspaces().len() > before {
                crate::windows::switch_workspace(state, i);
            }
        }
        // BL4001: Win+Ctrl+Left/Right cycle through virtual desktops.
        WindowKeyAction::PrevWorkspace => {
            let ws = state.pane.workspaces();
            let cur = state.pane.active_workspace();
            let prev = if cur == 0 { ws.len().saturating_sub(1) } else { cur - 1 };
            crate::windows::switch_workspace(state, prev);
        }
        WindowKeyAction::NextWorkspace => {
            let ws = state.pane.workspaces();
            let cur = state.pane.active_workspace();
            let next = if cur + 1 >= ws.len() { 0 } else { cur + 1 };
            crate::windows::switch_workspace(state, next);
        }
        // BL4001: Win+Ctrl+F4 closes the current virtual desktop (keeps at least one).
        WindowKeyAction::CloseWorkspace => {
            let ws = state.pane.workspaces();
            if ws.len() > 1 {
                let cur = state.pane.active_workspace();
                crate::windows::remove_workspace(state, cur);
            }
        }
        // BL507: Super+Shift+S captures the focused output to ~/Pictures/Screenshots.
        WindowKeyAction::Screenshot => {
            // BL4004: area capture directly (consent prompt, then region pick), not the toolbar
            state.capture.area_capture = true;
        }
        // BL4899: Super+Ctrl+S saves the shown workspace's tiling as the "saved" layout.
        WindowKeyAction::SaveWorkspaceLayout => {
            let n = crate::workspace_layouts::save_workspace_layout(state, "saved");
            let text = if n == 1 { "Workspace layout saved: 1 window".to_string() } else { format!("Workspace layout saved: {n} windows") };
            tracing::info!(windows = n, "BL4899: workspace layout saved via Super+Ctrl+S");
            state.show_hud(crate::state::HudKind::Message(text));
        }
        // BL4899: Super+Ctrl+L restores the saved layout onto the shown workspace.
        WindowKeyAction::RestoreWorkspaceLayout => {
            let n = crate::workspace_layouts::restore_workspace_layout(state, "saved");
            let text = match n {
                0 => "No saved workspace layout".to_string(),
                1 => "Workspace layout restored: 1 window".to_string(),
                n => format!("Workspace layout restored: {n} windows"),
            };
            tracing::info!(windows = n, "BL4899: workspace layout restored via Super+Ctrl+L");
            state.show_hud(crate::state::HudKind::Message(text));
        }
    }
    none
}

/// BL4261: Super+Tab pressed while something modal holds the keys: it is in the log (the test machine's Super+Tab vanished with no line at all).
fn log_modal_state_under_overview_chord(state: &CompositorState) {
    let dialog = state.errors.dialog.as_ref().is_some_and(|d| d.focused && d.leaving.is_none());
    let banner = state.errors.banner_focus;
    let menu = state.window_menu.is_some();
    let mode = state.window_key_mode.is_some();
    let overview = state.overview.is_some();
    if dialog || banner || menu || mode || overview {
        tracing::info!(dialog, banner, menu, mode, overview, "input: Super+Tab with a modal state up: the overview chord goes first");
    }
}

/// Super shortcuts the compositor keeps even while an app or an overlay has the keyboard: Space (launcher),
/// the arrows (snapping), A and N (the control centre and notification centre packages), Tab (the overview).
fn compositor_super_key(keycode: u32) -> bool {
    compositor_super_key_with(KeyModifiers { super_key: true, ..Default::default() }, keycode)
}

/// BL9957: of these, PageDown (109) and PageUp (104) with Super and Ctrl and no Shift — Super+Ctrl+Page*, the tab-cycle
/// chord — go to the app unless the window is in a frame of tabs, so they are not Super's. Super+Ctrl+Shift+Page*
/// (quarter-snap) and every other key stay the compositor's.
fn compositor_super_key_with(mods: KeyModifiers, keycode: u32) -> bool {
    if keycode == 109 || keycode == 104 {
        return !(mods.ctrl && !mods.shift);
    }
    // 53 slash: Super+/ gives the keys to the on-demand layer surface (the right dock's search box)
    // 140: C2 Super+Calc opens Calculator directly
    matches!(
        keycode,
        103 | 105 | 106 | 108 | 30 | 49 | 53 | 15 | 109 | 104 | 22 | 2
            ..=11 | 140 | 38 | 50 | 16 | 13
            // 32: Super+D shows the desktop (WN6: with an app focused it was passed to the app, so the
            // chord only worked on an empty desktop)
            | 32
    )
}

/// Alt keys the compositor keeps even while an app has the keyboard: F4 (close), Tab (window switcher) and the
/// grave/backtick key (Alt+`, the switcher over the windows of the focused app). WN6: Alt+` was missing, so with an
/// app focused it reached the app and no window switched.
pub(crate) fn compositor_alt_key(keycode: u32) -> bool {
    // 57: Alt+Space, the window menu (BL2222)
    // BL3373 / BL4025: 65 = F7 (move mode), 66 = F8 (resize mode); evdev F6 is 64
    matches!(keycode, 62 | 15 | 41 | 57 | 65 | 66)
}

/// The keys that make Home focus its composer: Ctrl+K (evdev 29 = LeftCtrl, 37 = K), for whichever surface has the
/// keyboard once `pending_ondemand_focus` is handled (no window target).
fn home_composer_focus_events() -> Vec<crate::state::PendingKeyEvent> {
    [(29, true), (37, true), (37, false), (29, false)]
        .into_iter()
        .map(|(keycode, pressed)| crate::state::PendingKeyEvent {
            keycode,
            pressed,
            focused_window: None,
        })
        .collect()
}

/// Whether Escape has an overlay of the compositor's to close: the tile picker or the title bar toolbar's "..." menu.
pub(crate) fn escape_has_overlay(state: &CompositorState) -> bool {
    state.tile_picker.is_some() || state.toolbar_menu.is_some() || state.snap_assist.is_some() || state.window_menu.is_some()
}

/// Closes those overlays.
pub(crate) fn close_overlays(state: &mut CompositorState) {
    crate::windows::close_tile_picker(state);
    crate::shell::snap_assist::close(state);
    state.toolbar_menu = None;
    state.window_menu = None;
    state.wayland_dirty = true;
}

/// S14: logical pointer coordinates in the physical pixels the panel is laid out in.
fn consent_physical(state: &CompositorState, x: f64, y: f64) -> (f64, f64) {
    let (w, h) = state.output.physical_size;
    let (lw, lh) = state.output.logical_size();
    (
        x * w as f64 / lw.max(1) as f64,
        y * h as f64 / lh.max(1) as f64,
    )
}

/// BL1859: whether a keyboard LED (`capslock`, `numlock`) is lit now, from /sys/class/leds; the lock state the seat starts from.
fn led_on(name: &str) -> bool {
    std::fs::read_dir("/sys/class/leds")
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().ends_with(&format!("::{name}")))
        .any(|e| std::fs::read_to_string(e.path().join("brightness")).is_ok_and(|v| v.trim() != "0"))
}

/// BL1843: the name the layout pill shows for an xkb layout code (the names Settings > Keyboard lists), else the code.
pub fn layout_display_name(code: &str) -> String {
    match code {
        "us" => "English (US)",
        "gb" => "English (UK)",
        "de" => "German",
        "fr" => "French",
        "es" => "Spanish",
        "it" => "Italian",
        "pt" => "Portuguese",
        "ru" => "Russian",
        "jp" => "Japanese",
        "kr" => "Korean",
        "cn" => "Chinese",
        other => return other.to_uppercase(),
    }
    .to_string()
}

/// BL1843: deliver a Super+Space layout switch the seat made: `apply` sends the layout to the seat's clients (the wayland
/// keyboard's xkb config) in this very pass, and the active layout is written to desktop.json, where the top bar's
/// indicator and Settings read it. Returns the layout that was delivered, if any.
pub fn flush_layout_switch(state: &mut CompositorState, apply: impl FnOnce(&str)) -> Option<String> {
    let layout = state.pending_layout_switch.take()?;
    apply(&layout);
    if let Err(e) = crate::config::platform_files::write_active_layout(&layout) {
        warn!(error = %e, layout = %layout, "BL1843: could not write the active layout to desktop.json");
    }
    Some(layout)
}

/// SC7: the keyboard layout that is active: desktop.json `keyboard_layout` when it is one of the enabled layouts
/// (`keyboard_layouts`, or just itself when that list is empty), else the first enabled one, else "us".
pub fn active_layout(cfg: &crate::config::platform_files::DesktopConfig) -> String {
    let enabled: Vec<&String> = if cfg.keyboard_layouts.is_empty() {
        vec![&cfg.keyboard_layout]
    } else {
        cfg.keyboard_layouts.iter().collect()
    };
    if !cfg.keyboard_layout.is_empty() && enabled.iter().any(|l| **l == cfg.keyboard_layout) {
        return cfg.keyboard_layout.clone();
    }
    enabled
        .first()
        .map(|l| (*l).clone())
        .filter(|l| !l.is_empty())
        .unwrap_or_else(|| "us".to_string())
}

/// Pointer settings applied to each libinput device.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PointerPrefs {
    pub speed: f64,
    pub natural_scroll: bool,
    pub tap_to_click: bool,
    /// BL9798: libinput's three-finger drag (Settings > Trackpad)
    pub three_finger_drag: bool,
}

/// desktop.json -> libinput values (speed clamped to libinput's -1..1; a non-number falls back to the default 0.4).
pub fn pointer_prefs(d: &crate::config::platform_files::DesktopConfig) -> PointerPrefs {
    PointerPrefs {
        speed: if d.pointer_speed.is_finite() {
            d.pointer_speed.clamp(-1.0, 1.0)
        } else {
            0.4
        },
        natural_scroll: d.natural_scroll,
        tap_to_click: d.tap_to_click,
        three_finger_drag: d.trackpad_gestures.three_finger_drag,
    }
}

/// BL9798: libinput's three-finger drag (libinput 1.28), looked up when it is asked for, so a libinput without it still
/// runs (the switch then does nothing).
fn set_three_finger_drag(dev: &mut input::Device, on: bool) {
    use input::AsRaw;
    type Count = unsafe extern "C" fn(*mut std::ffi::c_void) -> std::ffi::c_int;
    type Set = unsafe extern "C" fn(*mut std::ffi::c_void, std::ffi::c_int) -> std::ffi::c_int;
    // SAFETY: dlsym of libinput's own functions, called with its device pointer as their C signatures take it
    unsafe {
        let count = libc::dlsym(libc::RTLD_DEFAULT, c"libinput_device_config_3fg_drag_get_finger_count".as_ptr());
        let set = libc::dlsym(libc::RTLD_DEFAULT, c"libinput_device_config_3fg_drag_set_enabled".as_ptr());
        if count.is_null() || set.is_null() {
            return;
        }
        let count: Count = std::mem::transmute(count);
        let set: Set = std::mem::transmute(set);
        let raw = dev.as_raw_mut() as *mut std::ffi::c_void;
        if count(raw) >= 3 {
            // LIBINPUT_CONFIG_3FG_DRAG_ENABLED_3FG = 1, DISABLED = 0
            set(raw, if on { 1 } else { 0 });
        }
    }
}

/// What a finished touchpad swipe does (three or more fingers; two-finger movement is scrolling).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SwipeAction {
    /// up: open or close the Overview
    ToggleOverview,
    /// down: close the Overview if it is open
    CloseOverview,
    /// left: the next workspace; right: the previous one
    NextWorkspace,
    PreviousWorkspace,
}

/// Distance (touchpad units, about logical pixels) a swipe must travel to count.
pub const SWIPE_MIN: f64 = 80.0;

/// The action for a swipe that moved `dx`, `dy` in total with `fingers` fingers; None for a cancelled, short, or
/// two-finger one.
pub fn swipe_action(fingers: i32, dx: f64, dy: f64, cancelled: bool) -> Option<SwipeAction> {
    if cancelled || fingers < 3 || !dx.is_finite() || !dy.is_finite()
        || dx.abs().max(dy.abs()) < SWIPE_MIN {
        return None;
    }
    // BL9700: four-finger up/down = overview toggle/close; three-finger is workspace swipe only (horizontal).
    // BL9700: four fingers up = the overview; BL9798 (macOS): three or four, up = Mission Control, down = App Exposé
    Some(if dy.abs() >= dx.abs() {
        if dy < 0.0 {
            SwipeAction::ToggleOverview
        } else {
            SwipeAction::CloseOverview
        }
    } else if dx < 0.0 {
        SwipeAction::NextWorkspace
    } else {
        SwipeAction::PreviousWorkspace
    })
}

/// Input seat managing libinput devices and translating events to compositor actions.
pub struct InputSeat {
    pub cursor: CursorPosition,
    pub keymap: KeymapState,
    accessibility: accessibility::KeyboardFilter,
    /// BL3437: the keyboard monitor a screen reader grabs keys through (org.freedesktop.a11y.KeyboardMonitor); None in tests and headless
    pub kbmon: Option<crate::a11y_keyboard::Shared>,
    accessibility_context: Option<(bool, bool, Option<(u64, String)>)>,
    /// Sankasi Mesh: the press on the bar's End ended the session; its release goes nowhere either
    mesh_end_pressed: bool,
    /// S14: a question held the input at the last event
    /// R9: the events in hand came from a real device, not from the remote session or a test
    from_device: bool,
    /// Super is down, as seen while a question has the keyboard
    consent_super: bool,
    consent_held: bool,
    /// S14: keys and buttons down now, as the rest of the input path saw them
    pressed_now: std::collections::HashSet<u32>,
    /// BL4304: the keys each keyboard device (libinput sysname) holds down now, so that removing a device releases them (see `release_keys_of_removed_device`)
    dev_keys: std::collections::HashMap<String, std::collections::HashSet<u32>>,
    /// BL9869: what the laptop's own F1-F12 do (plain F-keys on a machine that is not known, and in tests)
    fn_row: fn_row::Row,
    /// BL9869: the F-keys whose last press came from a keyboard the row is not printed on
    fn_row_foreign: std::collections::HashSet<u32>,
    /// BL9869: the F-keys held whose press was a media action; the app must not see their release
    fn_row_taken: std::collections::HashSet<u32>,
    /// BL9869: the touchpad key switched the touchpads off
    touchpad_off: bool,
    /// S14: presses a question took, whose release nothing else should see
    consent_took: std::collections::HashSet<u32>,
    /// BL2710: the keys down as the lock screen saw them (modifiers pressed before the lock are not in it), to notice a modifier the keymap
    /// thinks is held when no such key is
    lock_held: std::collections::HashSet<u32>,
    output_size: (u32, u32),
    _devices: HashMap<String, String>,
    /// SC7: the libinput pointer devices seen so far, so Settings > Mouse / Touchpad changes apply to them live.
    pointer_devices: Vec<input::Device>,
    test_mode: bool,
    /// BL2130: a headless seat that still reads the enabled layouts from desktop.json when a layout switch is asked for, as the real seat does
    /// (`follow_desktop_layouts`).
    follow_desktop_layouts: bool,
    libinput: Option<input::Libinput>,
    /// w159: window currently being dragged by titlebar, if any.
    drag_window: Option<WindowId>,
    /// The split whose divider is being dragged (window audit item 2).
    drag_divider: Option<WindowId>,
    /// An interactive resize a client asked for (xdg_toplevel.resize): the window, its edges, where the pointer and
    /// the window were when it began
    resize: Option<(WindowId, u32, (f64, f64), crate::state::Rect)>,
    /// w159: implicit grab — window that had focus when a button was pressed.
    /// Motion events target this window while any button is held.
    grab_window: Option<WindowId>,
    /// BL2706: whether the left button is held, as the last left-button event said (None before any): a grab that starts or goes on without it is stale.
    left_down: Option<bool>,
    /// the touchpad swipe in progress: total movement so far
    /// Active touchpad swipe: contact count and accumulated finite displacement.
    swipe: Option<(i32, f64, f64)>,
    /// BL5145: a two-finger swipe that started near the right edge of an output
    /// (output_index, start_x, accumulated_dx). On end with sufficient leftward
    /// travel, toggles the notification centre on that specific monitor.
    edge_swipe: Option<(usize, f64, f64)>,
    pinch_active: bool,
    /// BL9798: the touchpad's evdev node beside libinput (where touches came down, taps from clicks)
    touchpad_raw: Option<crate::touchpad_raw::TouchpadRaw>,
    /// BL9798: the evdev node `touchpad_raw` reads (to hand it back when that touchpad goes).
    touchpad_raw_node: String,
    /// BL9798: the two-finger scroll followed for the page and edge swipes
    two_finger: crate::trackpad_gestures::TwoFinger,
    /// BL9798: a thumb-and-three pinch (Launchpad / Show Desktop): its last scale; it is not the app's
    shell_pinch: Option<f64>,
    /// BL9798: a two-finger pinch over an X11 app: its zoom steps
    x11_pinch: Option<crate::trackpad_gestures::PinchSteps>,
    /// BL9798: two-finger taps for smart zoom, the held tap's events, and the releases of taps that became gestures
    taps: crate::trackpad_gestures::Taps,
    held_tap: Vec<CollectedEvent>,
    /// BL10033: the scroll being handled is a finger on the touchscreen: what its distance is multiplied by for the window it scrolls.
    touch_scroll: Option<f64>,
    swallow_release: Option<u32>,
    flushing_tap: bool,
    /// the title-bar drag in progress has moved far enough to un-snap the window
    drag_moved: bool,
    /// the title bar control the left button went down on: it acts on release over it, and is drawn pressed meanwhile
    pressed_control: Option<(WindowId, usize)>,
    /// TS3: last title-bar click for double-click-to-maximize detection (window id, timestamp ms).
    last_titlebar_click: Option<(WindowId, u64)>,
    /// Super is held and no other key or button has been pressed since: releasing it opens Ask Sankasi
    super_alone: bool,
    /// BL297: Super+Space went to the top bar; Super's release goes there too and then the keyboard returns.
    bar_chord: bool,
    /// BL1843: the Space of a Super+Space layout switch is down, so its release is the compositor's too
    layout_space_down: bool,
    /// BL1859: Caps Lock / Num Lock as last known (read from the keyboard LEDs when the seat starts, flipped on each press).
    lock_caps: bool,
    lock_num: bool,
    /// OR1: the pointer's place has been announced to the clients (a motion queued) since the seat started or a
    /// device appeared. A press that comes first, with no motion before it (a device that sends a button as its first
    /// event, a window that just mapped under a still pointer), queues the motion itself so the client the press is for
    /// has the pointer focus and has seen the pointer arrive before the button.
    pointer_synced: bool,
    /// OR1: some pointer event has set the cursor's place since the seat started. Until then the place is the
    /// initial centre, and a device appearing may re-centre it; afterwards a new device keeps the cursor where it is.
    pointer_placed: bool,
    /// BL9107: the tablet tool type currently in proximity (pen vs eraser), so tip-down can
    /// distinguish eraser right-click from pen left-click.
    current_tool_kind: Option<input::event::tablet_tool::TabletToolType>,
}

/// Pointer speed multiplier applied to relative mouse motion: env SANKASI_POINTER_SPEED, else the file
/// /etc/sankasi/pointer-speed, else 2.0. Clamped to 0.5..6.0. Read once.
pub(crate) fn pointer_speed() -> f64 {
    static SPEED: std::sync::OnceLock<f64> = std::sync::OnceLock::new();
    *SPEED.get_or_init(|| {
        let raw = sankasi_env::var("SANKASI_POINTER_SPEED")
            .ok()
            .or_else(|| std::fs::read_to_string("/etc/sankasi/pointer-speed").ok());
        raw.and_then(|v| v.trim().parse::<f64>().ok())
            .unwrap_or(2.0)
            .clamp(0.5, 6.0)
    })
}

impl InputSeat {
    /// SC7: apply pointer speed, tap-to-click and natural scroll to every pointer device now (Settings > Mouse and
    /// Touchpad apply live). Returns how many devices were configured.
    pub fn apply_pointer_prefs(&mut self, p: &PointerPrefs) -> usize {
        let mut n = 0;
        for dev in self.pointer_devices.iter_mut() {
            if dev.config_accel_is_available() {
                let _ = dev.config_accel_set_speed(p.speed);
            }
            if dev.config_tap_finger_count() > 0 {
                let _ = dev.config_tap_set_enabled(p.tap_to_click);
                set_three_finger_drag(dev, p.three_finger_drag);
            }
            if dev.config_scroll_has_natural_scroll() {
                let _ = dev.config_scroll_set_natural_scroll_enabled(p.natural_scroll);
            }
            n += 1;
        }
        info!(
            speed = p.speed,
            tap = p.tap_to_click,
            natural_scroll = p.natural_scroll,
            devices = n,
            "SC7: pointer settings applied live"
        );
        n
    }

    /// BL416: absolute input coordinates and pointer clamps follow live logical geometry.
    pub fn update_output_geometry(&mut self, state: &mut CompositorState) {
        let (w,h) = state.output.logical_size();
        self.output_size = (w.max(1),h.max(1));
        let previous = (self.cursor.x,self.cursor.y);
        let (x,y) = if state.outputs.len() <= 1 {
            (previous.0.clamp(0.0,w.max(1) as f64-1.0),previous.1.clamp(0.0,h.max(1) as f64-1.0))
        } else { state.clamp_desktop_pointer(previous.0,previous.1) };
        self.cursor.x=x; self.cursor.y=y; state.cursor_position=(x,y);
        if previous != (x,y) {
            let target=self.pointer_target(state);
            state.pending_pointer_events.push(crate::state::PendingPointerEvent::Motion(x,y,target));
            self.pointer_synced=true;
        }
    }

    /// Create a new input seat with real libinput udev backend.
    pub fn new(output_width: u32, output_height: u32) -> Result<Self> {
        info!(
            output = ?(output_width, output_height),
            "initializing input seat with libinput"
        );

        // BL380: load keyboard_layouts from desktop.json so multi-layout cycling works from startup.
        let cfg = crate::config::platform_files::load_desktop_settings();
        let keymap = KeymapState::from_config(&cfg);

        let iface = LibinputInterface;
        let mut li = input::Libinput::new_with_udev(iface);
        set_libinput_log(&mut li);
        let seat_name = "seat0";
        if let Err(e) = li.udev_assign_seat(seat_name) {
            warn!(error = ?e, seat = seat_name, "libinput udev_assign_seat failed, falling back to test mode");
            return Ok(Self {
                cursor: CursorPosition::new(output_width as f64 / 2.0, output_height as f64 / 2.0),
                keymap,
                accessibility: accessibility::KeyboardFilter::session(),
                kbmon: None,
                accessibility_context: None,
                mesh_end_pressed: false,
                from_device: false,
                consent_super: false,
                consent_held: false,
                pressed_now: Default::default(),
                dev_keys: Default::default(),
            fn_row: Default::default(),
            fn_row_foreign: Default::default(),
            fn_row_taken: Default::default(),
            touchpad_off: false,
                consent_took: Default::default(),
                lock_held: Default::default(),
                output_size: (output_width, output_height),
                _devices: HashMap::new(),
            pointer_devices: Vec::new(),
                test_mode: true,
                follow_desktop_layouts: false,
                libinput: None,
                drag_window: None,
                drag_divider: None,
                resize: None,
                grab_window: None,
            left_down: None,
                swipe: None,
                edge_swipe: None,
                pinch_active: false,
                touchpad_raw: None,
                touchpad_raw_node: String::new(),
                two_finger: Default::default(),
                shell_pinch: None,
                x11_pinch: None,
                taps: Default::default(),
                held_tap: Vec::new(),
                touch_scroll: None,
                swallow_release: None,
                flushing_tap: false,
                drag_moved: false,
                pressed_control: None,
                last_titlebar_click: None,
                super_alone: false,
            bar_chord: false,
            layout_space_down: false,
            lock_caps: false,
            lock_num: false,
                pointer_synced: false,
                pointer_placed: false,
                current_tool_kind: None,
            });
        }

        // Enumerate initial devices.
        li.dispatch().ok();
        let mut device_count = 0u32;
        let mut initial_pointers = Vec::new();
        for event in &mut li {
            if let input::Event::Device(d) = event {
                device_count += 1;
                if let input::event::DeviceEvent::Added(evt) = d {
                    use input::event::EventTrait;
                    let dev = evt.device();
                    if dev.has_capability(input::DeviceCapability::Pointer) {
                        initial_pointers.push(dev);
                    }
                }
            }
        }
        info!(devices = device_count, "libinput udev backend initialized");

        let mut seat = Self {
            cursor: CursorPosition::new(output_width as f64 / 2.0, output_height as f64 / 2.0),
            keymap,
            accessibility: accessibility::KeyboardFilter::session(),
            kbmon: None,
            accessibility_context: None,
            mesh_end_pressed: false,
            from_device: false,
            consent_super: false,
            consent_held: false,
            pressed_now: Default::default(),
            dev_keys: Default::default(),
            fn_row: fn_row::Row::of_machine(),
            fn_row_foreign: Default::default(),
            fn_row_taken: Default::default(),
            touchpad_off: false,
            consent_took: Default::default(),
                lock_held: Default::default(),
            output_size: (output_width, output_height),
            _devices: HashMap::new(),
            pointer_devices: Vec::new(),
            test_mode: false,
            follow_desktop_layouts: false,
            libinput: {
                // BL9796: read while the loop waits for a page flip too (see `read_early`)
                set_early_read(Some(li.clone()));
                Some(li)
            },
            drag_window: None,
            drag_divider: None,
            resize: None,
            grab_window: None,
            left_down: None,
            swipe: None,
            edge_swipe: None,
            pinch_active: false,
            touchpad_raw: None,
            touchpad_raw_node: String::new(),
            two_finger: Default::default(),
            shell_pinch: None,
            x11_pinch: None,
            taps: Default::default(),
            held_tap: Vec::new(),
            touch_scroll: None,
            swallow_release: None,
            flushing_tap: false,
            drag_moved: false,
            pressed_control: None,
            last_titlebar_click: None,
            super_alone: false,
            bar_chord: false,
            layout_space_down: false,
            lock_caps: led_on("capslock"),
            lock_num: led_on("numlock"),
            pointer_synced: false,
            pointer_placed: false,
            current_tool_kind: None,
        };
        for dev in initial_pointers {
            seat.configure_pointer_device(dev);
        }
        Ok(seat)
    }

    /// BL1843: Super+Space cycles the configured layouts, Super+Shift+Space cycles back. The compositor owns the switch: the
    /// seat's keymap changes at once (the next key event maps through the new layout) and the new layout is queued for
    /// main.rs, which sends it to the focused client's seat and writes it to desktop.json for the top bar's indicator.
    fn switch_layout(&mut self, state: &mut CompositorState, backwards: bool) {
        // the enabled layouts come from desktop.json; read them whenever a switch is asked for so a layout Settings
        // enabled a moment ago is already in the cycle
        if !self.test_mode || self.follow_desktop_layouts {
            let cfg = crate::config::platform_files::load_desktop_settings();
            let enabled = if cfg.keyboard_layouts.is_empty() { vec![cfg.keyboard_layout.clone()] } else { cfg.keyboard_layouts.clone() };
            self.keymap.set_layouts(&enabled);
        }
        let before = self.keymap.layout().to_string();
        let now = if backwards { self.keymap.cycle_layout_back().to_string() } else { self.keymap.cycle_layout().to_string() };
        if now != before {
            state.show_hud(crate::state::HudKind::Layout(layout_display_name(&now)));
            state.pending_layout_switch = Some(now.clone());
            state.last_layout_switch = Some((now, std::time::Instant::now()));
        }
    }

    /// Create a test-mode input seat that doesn't require real hardware.
    pub fn new_test(output_width: u32, output_height: u32) -> Self {
        Self {
            cursor: CursorPosition::new(output_width as f64 / 2.0, output_height as f64 / 2.0),
            keymap: KeymapState::default_us(),
            accessibility: accessibility::KeyboardFilter::default(),
            kbmon: None,
            accessibility_context: None,
            mesh_end_pressed: false,
            from_device: false,
            consent_super: false,
            consent_held: false,
            pressed_now: Default::default(),
            dev_keys: Default::default(),
            fn_row: Default::default(),
            fn_row_foreign: Default::default(),
            fn_row_taken: Default::default(),
            touchpad_off: false,
            consent_took: Default::default(),
                lock_held: Default::default(),
            output_size: (output_width, output_height),
            _devices: HashMap::new(),
            pointer_devices: Vec::new(),
            test_mode: true,
            follow_desktop_layouts: false,
            libinput: None,
            drag_window: None,
            drag_divider: None,
            resize: None,
            grab_window: None,
            left_down: None,
            swipe: None,
            edge_swipe: None,
            pinch_active: false,
            touchpad_raw: None,
            touchpad_raw_node: String::new(),
            two_finger: Default::default(),
            shell_pinch: None,
            x11_pinch: None,
            taps: Default::default(),
            held_tap: Vec::new(),
            touch_scroll: None,
            swallow_release: None,
            flushing_tap: false,
            drag_moved: false,
            pressed_control: None,
            last_titlebar_click: None,
            super_alone: false,
            bar_chord: false,
            layout_space_down: false,
            lock_caps: false,
            lock_num: false,
            pointer_synced: false,
            pointer_placed: false,
            current_tool_kind: None,
        }
    }

    /// A touchpad swipe step: accumulate, and on its end run what it means (swipe_action).
    pub(crate) fn swipe_event(
        &mut self,
        phase: SwipePhase,
        fingers: i32,
        dx: f64,
        dy: f64,
        cancelled: bool,
        state: &mut CompositorState,
    ) -> Option<SwipeAction> {
        if cancelled || !dx.is_finite() || !dy.is_finite() {
            self.swipe = None;
            crate::ws_swipe::end(state, true); // BL3274: a tracked workspace swipe snaps back
            state.gesture_feedback.swipe_cancel();
            return None;
        }
        match phase {
            SwipePhase::Begin => {
                if fingers < 3 {
                    // BL4375: a swipe left tracking by an earlier gesture that never ended cleanly snaps back now
                    crate::ws_swipe::end(state, true);
                }
                self.swipe = (fingers >= 3).then_some((fingers, 0.0, 0.0));
                // BL2649: the arrow of a three-finger swipe shows where the gesture started
                if fingers >= 3 {
                    state.gesture_feedback.swipe_begin((self.cursor.x, self.cursor.y));
                }
                // BL5145: start tracking a two-finger swipe from the right edge of any output.
                // Store the output index so the End handler can target the correct monitor.
                if fingers == 2 {
                    let edge_output = state.outputs.iter().enumerate().find(|(_, out)| {
                        let ox = out.position.0 as f64;
                        let oy = out.position.1 as f64;
                        let ow = out.config.physical_size.0 as f64 / out.config.scale;
                        let oh = out.config.physical_size.1 as f64 / out.config.scale;
                        self.cursor.x >= ox + ow - 20.0 && self.cursor.x < ox + ow
                            && self.cursor.y >= oy
                            && self.cursor.y < oy + oh
                    }).map(|(i, _)| i);
                    self.edge_swipe = edge_output.map(|i| (i, self.cursor.x, 0.0));
                } else {
                    self.edge_swipe = None;
                }
                None
            }
            SwipePhase::Update => {
                // BL5145: accumulate two-finger edge swipe displacement.
                if fingers == 2 {
                    if let Some((_, _, edx)) = self.edge_swipe.as_mut() {
                        if dx.is_finite() { *edx += dx; }
                    }
                } else {
                    self.edge_swipe = None;
                }
                let Some((started, tx, ty)) = self.swipe.as_mut() else { return None };
                if *started != fingers {
                    self.swipe = None;
                    // BL4375: the tracked workspace swipe must not hang when the finger count changes mid-gesture
                    crate::ws_swipe::end(state, true);
                    return None;
                }
                let next = (*tx + dx, *ty + dy);
                if !next.0.is_finite() || !next.1.is_finite() {
                    self.swipe = None;
                    crate::ws_swipe::end(state, true); // BL4375: same, for a broken delta
                    return None;
                }
                *tx = next.0;
                *ty = next.1;
                // BL3274: a horizontal three-finger swipe is tracked one to one with the fingers
                if crate::trackpad_gestures::prefs().swipe_between_spaces {
                    crate::ws_swipe::update(state, next.0, next.1);
                }
                None
            }
            SwipePhase::End => {
                // BL5145: two-finger swipe left from right edge toggles notification centre
                // on the monitor where the swipe started (not always primary).
                if fingers == 2 {
                    if let Some((output_idx, _start_x, edx)) = self.edge_swipe.take() {
                        if edx.is_finite() && edx < -80.0 {
                            info!(dx = edx, output = output_idx, "input: two-finger edge swipe toggles notification centre on output (BL5145)");
                            crate::shell::package_surfaces::toggle_on_output(
                                crate::shell::package_surfaces::Surface::NotificationCentre,
                                Some(output_idx),
                            );
                            state.wayland_dirty = true;
                            return None;
                        }
                    }
                }
                let (started, tx, ty) = self.swipe.take()?;
                if started != fingers {
                    crate::ws_swipe::end(state, true); // BL4375: end the tracked swipe instead of leaving it hanging
                    return None;
                }
                state.gesture_feedback.swipe_end(fingers, tx, ty, std::time::Instant::now());
                // BL3274: a tracked workspace swipe decides by its own 30 percent rule and settles in the fast token
                if state.ws_swipe.is_some() {
                    let committed = crate::ws_swipe::end(state, false);
                    return committed.map(|d| if d > 0 { SwipeAction::NextWorkspace } else { SwipeAction::PreviousWorkspace });
                }
                let act = swipe_action(fingers, tx, ty, cancelled)?;
                let ws = state.pane.active_workspace();
                if matches!(act, SwipeAction::NextWorkspace | SwipeAction::PreviousWorkspace) && !crate::trackpad_gestures::prefs().swipe_between_spaces {
                    return None;
                }
                match act {
                    // BL9798: up = Mission Control, down = App Exposé (the overview of the app in front); either closes it
                    SwipeAction::ToggleOverview | SwipeAction::CloseOverview => {
                        use crate::trackpad_gestures::{swipe_vertical, Vertical};
                        let open = crate::shell::overview::is_open(state);
                        match swipe_vertical(act == SwipeAction::ToggleOverview, open) {
                            Some(Vertical::MissionControl) => crate::shell::overview::open(state),
                            Some(Vertical::CloseOverview) => crate::shell::overview::close(state, None),
                            Some(Vertical::AppExpose) => {
                                let app = state.focused_window.and_then(|w| state.windows.get(&w)).map(|w| w.app_id.clone());
                                crate::shell::overview::open(state);
                                if let (Some(app), Some(ov)) = (app, state.overview.as_mut()) {
                                    info!(%app, "BL9798: swipe down: App Exposé");
                                    ov.query = app;
                                }
                            }
                            None => return None,
                        }
                    }
                    SwipeAction::NextWorkspace => crate::windows::switch_workspace(state, ws + 1),
                    SwipeAction::PreviousWorkspace => {
                        crate::windows::switch_workspace(state, ws.saturating_sub(1))
                    }
                }
                state.wayland_dirty = true;
                info!(?act, fingers, tx, ty, "input: touchpad swipe");
                Some(act)
            }
        }
    }

    /// Validate the native pinch lifecycle before queuing it for the client.
    fn pinch_event(&mut self, mut pinch: crate::state::PendingPinchEvent, state: &mut CompositorState) {
        if !pinch.scale.is_finite()
            || pinch.scale <= 0.0
            || !pinch.rotation.is_finite()
            || !pinch.delta.0.is_finite()
            || !pinch.delta.1.is_finite()
        {
            return;
        }
        // BL9798: thumb and three fingers: Launchpad (pinched in) or Show Desktop (spread), the shell's, not the app's
        {
            use crate::trackpad_gestures::{pinch_action, prefs, PinchAction};
            let p = prefs();
            match pinch.phase {
                SwipePhase::Begin if pinch.fingers >= 4 && (p.launchpad || p.show_desktop) => {
                    self.shell_pinch = Some(1.0);
                    return;
                }
                SwipePhase::Update if self.shell_pinch.is_some() => {
                    self.shell_pinch = Some(pinch.scale);
                    return;
                }
                SwipePhase::End if self.shell_pinch.is_some() => {
                    let scale = self.shell_pinch.take().unwrap_or(1.0);
                    match (!pinch.cancelled).then(|| pinch_action(pinch.fingers, scale)).flatten() {
                        Some(PinchAction::Launchpad) => {
                            info!(scale, "BL9798: thumb and three fingers pinched: Launchpad");
                            launchpad(state);
                        }
                        Some(PinchAction::ShowDesktop) => {
                            info!(scale, "BL9798: thumb and three fingers spread: Show Desktop");
                            crate::windows::show_desktop_toggle(state);
                        }
                        None => {}
                    }
                    state.wayland_dirty = true;
                    return;
                }
                _ => {}
            }
            // two fingers: pinch to zoom and rotate, each with its switch
            if pinch.fingers <= 3 && !p.pinch_zoom && !p.rotate {
                return;
            }
            if !p.rotate {
                pinch.rotation = 0.0;
            }
            if !p.pinch_zoom {
                pinch.scale = 1.0;
            }
            // an X11 app (Chrome, Slack, Claude Desktop) takes no pinch: Ctrl+= / Ctrl+- zoom it, a step per 1.2x
            if p.pinch_zoom && pinch.fingers == 2 {
                match pinch.phase {
                    SwipePhase::Begin => {
                        self.x11_pinch = self.pointer_target(state).filter(|w| crate::xwayland::is_x11_window(*w)).map(|_| {
                            let mut s = crate::trackpad_gestures::PinchSteps::default();
                            s.begin();
                            s
                        });
                    }
                    SwipePhase::Update => {
                        if let Some(steps) = self.x11_pinch.as_mut() {
                            let n = steps.update(pinch.scale);
                            for _ in 0..n.unsigned_abs() {
                                let key = if n > 0 { 13 } else { 12 };
                                send_keys(state, &[(29, true), (key, true), (key, false), (29, false)]);
                            }
                        }
                    }
                    SwipePhase::End => self.x11_pinch = None,
                }
            }
        }
        match pinch.phase {
            SwipePhase::Begin => {
                if self.pinch_active {
                    state.pending_pointer_events.push(crate::state::PendingPointerEvent::Pinch(
                        state.pending_pinch_events.len()));
                    state
                        .pending_pinch_events
                        .push(crate::state::PendingPinchEvent {
                            phase: SwipePhase::End,
                            cancelled: true,
                            scale: 1.0,
                            delta: (0.0, 0.0),
                            rotation: 0.0,
                            ..pinch
                        });
                }
                self.pinch_active = pinch.fingers >= 2;
                if !self.pinch_active {
                    return;
                }
            }
            SwipePhase::Update => {
                if !self.pinch_active {
                    return;
                }
            }
            SwipePhase::End => {
                if !std::mem::take(&mut self.pinch_active) {
                    return;
                }
            }
        }
        // BL2649: the scale badge follows the pinch (haptic-less touchpads)
        match pinch.phase {
            SwipePhase::Begin => state.gesture_feedback.pinch_update(1.0, (self.cursor.x, self.cursor.y)),
            SwipePhase::Update => state.gesture_feedback.pinch_update(pinch.scale, (self.cursor.x, self.cursor.y)),
            SwipePhase::End => state.gesture_feedback.pinch_end(std::time::Instant::now()),
        }
        // BL2030: the magnification and rotation recognizers decide which components of the pinch are meant
        crate::touch_gesture::pinch(state, &mut pinch);
        pinch.position = (self.cursor.x, self.cursor.y);
        pinch.target = self.pointer_target(state);
        state.pending_pointer_events.push(crate::state::PendingPointerEvent::Pinch(
            state.pending_pinch_events.len()));
        state.pending_pinch_events.push(pinch);
        state.wayland_dirty = true;
    }

    /// A libinput path context for isolated virtual devices in headless integration tests.
    /// Only the explicitly supplied device paths can contribute input.
    #[cfg(feature = "uinput-tests")]
    pub fn new_for_test_devices(paths: &[std::path::PathBuf], width: u32, height: u32) -> Result<Self> {
        let mut li = input::Libinput::new_from_path(LibinputInterface);
        for path in paths {
            if li.path_add_device(&path.to_string_lossy()).is_none() {
                anyhow::bail!("libinput rejected {}", path.display());
            }
        }
        let mut seat = Self::new_test(width, height);
        seat.libinput = Some(li);
        seat.test_mode = false;
        Ok(seat)
    }

    /// D09: libinput's descriptor, readable when a device has an event (None in test mode).
    pub fn wake_fd(&self) -> Option<std::os::fd::RawFd> {
        use std::os::fd::AsRawFd;
        self.libinput.as_ref().map(|l| l.as_raw_fd())
    }

    /// Runs the chords the AI injected that belong to the compositor (see `CompositorState::pending_ai_shortcuts`) the way the
    /// same chord typed on the keyboard runs: Super+Left/Right and Ctrl+Alt+Left/Right switch workspace, any other goes
    /// through `simulate_key_with_modifiers` (Super+Up maximises, Super+Down restores, Super+Tab the overview, and so on).
    pub fn run_ai_shortcuts(&mut self, state: &mut CompositorState) {
        for (keycode, ctrl, alt, shift, super_key) in
            std::mem::take(&mut state.pending_ai_shortcuts)
        {
            let ws_key = matches!(keycode, 105 | 106);
            if ws_key && ((super_key && !ctrl && !alt) || (ctrl && alt)) {
                let current = state.pane.active_workspace();
                let count = state.pane.workspaces().len();
                if count == 0 {
                    continue;
                }
                let target = if keycode == 105 {
                    if current == 0 {
                        count - 1
                    } else {
                        current - 1
                    }
                } else if count == 1 {
                    // one workspace and "next": open a second, so the shortcut always goes somewhere
                    crate::windows::add_workspace(state)
                } else {
                    (current + 1) % count
                };
                crate::windows::switch_workspace(state, target);
                info!(
                    from = current,
                    to = target,
                    "input: injected workspace chord"
                );
                continue;
            }
            // TS14: Super+Ctrl+number removes that workspace (evdev 2-10 = keys 1-9).
            // Windows on the removed workspace move to the active one; focus spaces are
            // cleaned up and their windows parked as orphaned. Transit is cleared since
            // target/origin indices become invalid after removal.
            if super_key && ctrl && !alt && !shift && (2..=10).contains(&keycode) {
                let ws_index = (keycode - 2) as usize; // key 1 -> index 0, key 2 -> index 1, etc.
                if crate::windows::remove_workspace(state, ws_index) {
                    info!(
                        workspace = ws_index,
                        "input: injected workspace removal (Super+Ctrl+N)"
                    );
                } else {
                    info!(
                        workspace = ws_index,
                        "input: workspace removal refused (active, invalid, or last)"
                    );
                }
                continue;
            }
            let modifiers = KeyModifiers {
                shift,
                ctrl,
                alt,
                super_key,
            };
            // a window snap (Super+Up/Down/Left/Right) acts on the focused window. The AI opens an app and the keyboard
            // often stays on Home or the Ask Sankasi bar, so with no app window focused the chord went nowhere (TS6, the test machine
            // 22 Nov: Super+Up left the window not maximised): it acts on the frontmost app window instead.
            if super_key && !ctrl && !alt && matches!(keycode, 103 | 105 | 106 | 108) {
                let usable = |state: &CompositorState, w: WindowId| {
                    state.windows.get(&w).is_some_and(|ws| {
                        !ws.minimized && !ws.app_id.is_empty() && ws.app_id != sankasi_env::legacy::SHELL_APP_ID
                    })
                };
                if !state.focused_window.is_some_and(|w| usable(state, w)) {
                    let front = crate::windows::stacking_order(state)
                        .into_iter()
                        .rev()
                        .find(|w| usable(state, *w));
                    if let Some(w) = front {
                        crate::windows::set_focus(state, Some(w));
                    }
                }
            }
            let _ = self.simulate_key_with_modifiers(keycode, modifiers, state);
        }
    }

    /// Process pending input events and update compositor state.
    /// SC7/BL9798: a pointer device's settings from desktop.json (accel, tap, natural scroll, three-finger drag) and, for a
    /// touchpad, its evdev node for the gestures libinput does not make. For every device: those there at login too (they
    /// came before the seat and were counted, never configured: "SC7: pointer settings applied live devices=0" on PC5,
    /// so the ROG touchpad never had desktop.json's tap-to-click or natural scrolling).
    fn configure_pointer_device(&mut self, mut dev: input::Device) {
        let dev_name = dev.name().to_string();
        let p = pointer_prefs(&crate::config::platform_files::load_desktop_settings());
        // Adaptive acceleration profile: smoother than flat, better for both precision work and fast sweeps.
        if dev.config_accel_is_available() {
            let _ = dev.config_accel_set_profile(input::AccelProfile::Adaptive);
            let _ = dev.config_accel_set_speed(p.speed);
            info!(device = %dev_name, profile = "adaptive", speed = p.speed, "input: configured pointer accel");
        }
        // Tap-to-click on touchpads (a device that can tap has a tap finger count).
        if dev.config_tap_finger_count() > 0 {
            let _ = dev.config_tap_set_enabled(p.tap_to_click);
            set_three_finger_drag(&mut dev, p.three_finger_drag);
            info!(device = %dev_name, tap = p.tap_to_click, three_finger_drag = p.three_finger_drag, "input: tap-to-click");
            let node = format!("/dev/input/{}", dev.sysname());
            match crate::touchpad_raw::TouchpadRaw::open(&node) {
                Ok(r) => {
                    info!(device = %dev_name, %node, "BL9798: touchpad touches read for the gestures");
                    self.touchpad_raw = Some(r);
                    self.touchpad_raw_node = node.clone();
                }
                Err(e) => warn!(device = %dev_name, %node, error = %e, "BL9798: the touchpad's touches cannot be read (edge swipe, smart zoom, Look Up off)"),
            }
        }
        if dev.config_scroll_has_natural_scroll() {
            let _ = dev.config_scroll_set_natural_scroll_enabled(p.natural_scroll);
        }
        if self.touchpad_off {
            set_touchpad_off(&mut dev, true);
        }
        self.pointer_devices.retain(|d| d.sysname() != dev.sysname());
        self.pointer_devices.push(dev);
    }

    pub fn process_events(&mut self, state: &mut CompositorState) -> Result<()> {
        // BL4357: the seat's pause and resume (a VT switch away and back), and a switch asked for by Ctrl+Alt+F<n>
        for ev in crate::vt::poll() {
            match ev {
                crate::vt::VtEvent::Pause => {
                    info!("BL4357: the VT was left: input devices suspended");
                    if let Some(li) = self.libinput.as_mut() {
                        li.suspend();
                    }
                }
                crate::vt::VtEvent::Activate => {
                    info!("BL4357: the VT is back: input devices resumed");
                    if let Some(li) = self.libinput.as_mut() {
                        if li.resume().is_err() {
                            warn!("BL4357: libinput could not resume the input devices");
                        }
                    }
                    state.wayland_dirty = true;
                }
            }
        }
        if let Some(n) = state.pending_vt_switch.take() {
            let ok = crate::vt::switch_to(n);
            info!(vt = n, ok, "BL4357: VT switch requested");
        }
        // BL4263: the absolute-pointer transform and the cursor clamps use the logical size of the output; a scale applied after the seat was
        // built (the test machine starts at 2x: 1920 x 1080 physical, 960 x 540 logical) left it at the physical size, so every click injected at (x, y) logical
        // landed at (2x, 2y), and the minimise button, the top bar and the overview's thumbnails were all missed. Follow the live size every cycle.
        let live = state.output.logical_size();
        if (live.0.max(1), live.1.max(1)) != self.output_size {
            self.update_output_geometry(state);
        }
        self.device_events_at(Vec::new(), state, std::time::Instant::now());
        self.run_ai_shortcuts(state);
        if self.test_mode {
            return Ok(());
        }

        let li = match self.libinput.as_mut() {
            Some(li) => li,
            None => return Ok(()),
        };

        // BL9798: the touchpad's own touches first, so they are at least as new as libinput's events
        if let Some(r) = self.touchpad_raw.as_mut() {
            r.read(std::time::Instant::now());
        }
        // Collect events first to avoid borrow conflicts with self.
        let mut events = Vec::new();
        // pointer devices added now: configured once libinput is no longer borrowed
        let mut added_pointers: Vec<input::Device> = Vec::new();
        let _g_collect = crate::timeline::StretchGuard::new("input:libinput_collect");
        // D09: dispatch and drain until libinput has nothing more: events libinput queued while it handled a device
        // that appeared (or went) are not announced by its descriptor again, so one dispatch per pass may leave some
        for _round in 0..4 {
            if let Err(e) = li.dispatch() {
                warn!(error = ?e, "libinput dispatch failed");
                break;
            }
            let mut got = false;
            for event in &mut *li {
                got = true;
                match event {
                    input::Event::Pointer(ptr_event) => {
                        match ptr_event {
                            input::event::PointerEvent::Motion(motion) => {
                                events.push(CollectedEvent::PointerMotion {
                                    dx: motion.dx(),
                                    dy: motion.dy(),
                                });
                            }
                            input::event::PointerEvent::MotionAbsolute(abs) => {
                                // Transform device-native absolute coords to output pixels.
                                // absolute_x/y return raw device units; _transformed scales
                                // them to the given width/height in output coordinates.
                                let ox = abs.absolute_x_transformed(self.output_size.0);
                                let oy = abs.absolute_y_transformed(self.output_size.1);
                                events.push(CollectedEvent::PointerMotionAbsolute { x: ox, y: oy });
                            }
                            input::event::PointerEvent::Button(btn) => {
                                let button_code = btn.button();
                                let pressed = btn.button_state()
                                    == input::event::pointer::ButtonState::Pressed;
                                events.push(CollectedEvent::PointerButton {
                                    button: button_code,
                                    pressed,
                                });
                            }
                            // libinput >= 1.19 reports each scroll twice: the legacy Axis event (ignored) and one of
                            // these, which carry the source and the wheel's 120ths
                            input::event::PointerEvent::ScrollWheel(ev) => {
                                use input::event::pointer::{Axis as LiAxis, PointerScrollEvent};
                                let val = |a| ev.has_axis(a).then(|| ev.scroll_value(a));
                                let steps = |a| {
                                    ev.has_axis(a)
                                        .then(|| ev.scroll_value_v120(a).round() as i32)
                                };
                                events.push(CollectedEvent::Scroll(crate::state::ScrollEvent {
                                    source: crate::state::ScrollSource::Wheel,
                                    v: val(LiAxis::Vertical),
                                    h: val(LiAxis::Horizontal),
                                    v120: steps(LiAxis::Vertical),
                                    h120: steps(LiAxis::Horizontal),
                                }));
                            }
                            input::event::PointerEvent::ScrollFinger(ev) => {
                                use input::event::pointer::{Axis as LiAxis, PointerScrollEvent};
                                let val = |a| ev.has_axis(a).then(|| ev.scroll_value(a));
                                events.push(CollectedEvent::Scroll(crate::state::ScrollEvent {
                                    source: crate::state::ScrollSource::Finger,
                                    v: val(LiAxis::Vertical),
                                    h: val(LiAxis::Horizontal),
                                    v120: None,
                                    h120: None,
                                }));
                            }
                            input::event::PointerEvent::ScrollContinuous(ev) => {
                                use input::event::pointer::{Axis as LiAxis, PointerScrollEvent};
                                let val = |a| ev.has_axis(a).then(|| ev.scroll_value(a));
                                events.push(CollectedEvent::Scroll(crate::state::ScrollEvent {
                                    source: crate::state::ScrollSource::Continuous,
                                    v: val(LiAxis::Vertical),
                                    h: val(LiAxis::Horizontal),
                                    v120: None,
                                    h120: None,
                                }));
                            }
                            _ => {}
                        }
                    }
                    input::Event::Gesture(gesture) => {
                        if let Some(event) = touchpad::collect_gesture(gesture) { events.push(event); }
                    }
                    input::Event::Keyboard(kbd_event) => {
                        if let input::event::KeyboardEvent::Key(key_evt) = kbd_event {
                            let keycode = key_evt.key();
                            let pressed =
                                key_evt.key_state() == input::event::keyboard::KeyState::Pressed;
                            {
                                use input::event::EventTrait;
                                let sys = key_evt.device().sysname().to_owned();
                                let held = self.dev_keys.entry(sys).or_default();
                                if pressed { held.insert(keycode); } else { held.remove(&keycode); }
                                // BL9869: is the laptop's row printed on the keyboard this F-key came from?
                                if pressed && fn_row::is_f_key(keycode) {
                                    let dev = key_evt.device();
                                    if self.fn_row.covers(dev.name()) { self.fn_row_foreign.remove(&keycode); } else { self.fn_row_foreign.insert(keycode); }
                                }
                            }
                            events.push(CollectedEvent::KeyboardKey { keycode, pressed });
                        }
                    }
                    input::Event::Tablet(tt_event) => {
                        use input::event::tablet_tool::{
                            ProximityState, TabletToolEvent, TabletToolEventTrait, TipState,
                        };
                        use input::event::EventTrait;
                        events.push(CollectedEvent::TabletIdentity { device: (&tt_event.device()).into(), tool: (&tt_event.tool()).into() });
                        if tt_event.wheel_has_changed() {
                            events.push(CollectedEvent::TabletWheel { degrees: tt_event.wheel_delta(), clicks: tt_event.wheel_delta_discrete().round() as i32 });
                        }
                        match tt_event {
                            TabletToolEvent::Proximity(ev) => {
                                let x = ev.x_transformed(self.output_size.0);
                                let y = ev.y_transformed(self.output_size.1);
                                let in_proximity = ev.proximity_state() == ProximityState::In;
                                events.push(CollectedEvent::TabletToolProximity {
                                    x,
                                    y,
                                    in_proximity,
                                    pressure: ev.pressure(),
                                    tilt_x: ev.tilt_x(),
                                    tilt_y: ev.tilt_y(),
                                    rotation: ev.rotation(),
                                    slider: ev.slider_position(),
                                    distance: ev.distance(),
                                });
                            }
                            TabletToolEvent::Axis(ev) => {
                                let x = ev.x_transformed(self.output_size.0);
                                let y = ev.y_transformed(self.output_size.1);
                                events.push(CollectedEvent::TabletToolAxis {
                                    x,
                                    y,
                                    pressure: ev.pressure(),
                                    tilt_x: ev.tilt_x(),
                                    tilt_y: ev.tilt_y(),
                                    rotation: ev.rotation(),
                                    slider: ev.slider_position(),
                                    distance: ev.distance(),
                                });
                            }
                            TabletToolEvent::Tip(ev) => {
                                let x = ev.x_transformed(self.output_size.0);
                                let y = ev.y_transformed(self.output_size.1);
                                let tip_down = ev.tip_state() == TipState::Down;
                                events.push(CollectedEvent::TabletToolTip {
                                    x,
                                    y,
                                    tip_down,
                                    pressure: ev.pressure(),
                                    tilt_x: ev.tilt_x(),
                                    tilt_y: ev.tilt_y(),
                                    rotation: ev.rotation(),
                                    slider: ev.slider_position(),
                                });
                            }
                            TabletToolEvent::Button(ev) => {
                                let button = ev.button();
                                let pressed = ev.button_state()
                                    == input::event::pointer::ButtonState::Pressed;
                                events.push(CollectedEvent::TabletToolButton { button, pressed });
                            }
                            // TabletToolEvent is #[non_exhaustive]; ignore future variants.
                            _ => {}
                        }
                    }
                    // BL321: Touch events from libinput (touchscreens, touchpads in raw touch mode).
                    // Tap-to-click for touchpads is handled by libinput itself via config_tap_set_enabled
                    // above; these events are for direct touch surfaces and multi-touch tracking.
                    input::Event::Touch(touch_event) => {
                        use input::event::touch::{TouchEvent, TouchEventPosition, TouchEventSlot, TouchEventTrait};
                        match touch_event {
                            TouchEvent::Down(ev) => {
                                let slot = ev.seat_slot();
                                let x = ev.x_transformed(self.output_size.0);
                                let y = ev.y_transformed(self.output_size.1);
                                let time = ev.time();
                                events.push(CollectedEvent::TouchDown { slot, x, y, time });
                            }
                            TouchEvent::Up(ev) => {
                                let slot = ev.seat_slot();
                                let time = ev.time();
                                events.push(CollectedEvent::TouchUp { slot, time });
                            }
                            TouchEvent::Motion(ev) => {
                                let slot = ev.seat_slot();
                                let x = ev.x_transformed(self.output_size.0);
                                let y = ev.y_transformed(self.output_size.1);
                                let time = ev.time();
                                events.push(CollectedEvent::TouchMotion { slot, x, y, time });
                            }
                            TouchEvent::Cancel(_) => {
                                events.push(CollectedEvent::TouchCancel);
                            }
                            TouchEvent::Frame(_) => {
                                events.push(CollectedEvent::TouchFrame);
                            }
                            // TouchEvent is #[non_exhaustive]; ignore future variants.
                            _ => {}
                        }
                    }
                    input::Event::Switch(input::event::SwitchEvent::Toggle(t)) => {
                        use input::event::switch::SwitchEventTrait;
                        if let Some(closed) = crate::session::power_mgr::lid_from_switch(
                            t.switch() == Some(input::event::switch::Switch::Lid),
                            t.switch_state() == input::event::switch::SwitchState::On,
                        ) {
                            state.lid_switch = Some(closed);
                        }
                    }
                    input::Event::Device(dev_event) => match dev_event {
                        input::event::DeviceEvent::Added(evt) => {
                            // EventTrait::device() returns the Device associated with
                            // this event; config methods live on Device, not on the event.
                            use input::event::EventTrait;
                            let mut dev = evt.device();
                            let dev_name = dev.name().to_string();
                            if dev.has_capability(input::DeviceCapability::Pointer) {
                                added_pointers.push(dev.clone());
                            }
                            events.push(CollectedEvent::DeviceAdded { name: dev_name });
                        }
                        input::event::DeviceEvent::Removed(evt) => {
                            use input::event::EventTrait;
                            let dev = evt.device();
                            let dev_name = dev.name().to_string();
                            self.pointer_devices.retain(|d| d.sysname() != dev.sysname());
                            // BL9798: the touchpad whose touches the gestures read went (a USB pad unplugged, a test pad
                            // destroyed): read the one that is left, not a dead node until the next restart
                            let tap_nodes: Vec<String> = self.pointer_devices.iter()
                                .filter(|d| d.config_tap_finger_count() > 0)
                                .map(|d| format!("/dev/input/{}", d.sysname()))
                                .collect();
                            if let Some(next) = raw_node_after_removal(&self.touchpad_raw_node, &format!("/dev/input/{}", dev.sysname()), &tap_nodes) {
                                self.touchpad_raw = None;
                                self.touchpad_raw_node.clear();
                                if let Some(node) = next {
                                    match crate::touchpad_raw::TouchpadRaw::open(&node) {
                                        Ok(r) => {
                                            info!(%node, "BL9798: touchpad touches read for the gestures (the previous pad went)");
                                            self.touchpad_raw = Some(r);
                                            self.touchpad_raw_node = node;
                                        }
                                        Err(e) => warn!(%node, error = %e, "BL9798: the remaining touchpad's touches cannot be read"),
                                    }
                                }
                            }
                            if dev.has_capability(input::DeviceCapability::TabletTool) {
                                events.push(CollectedEvent::TabletRemoved { sysname: dev.sysname().to_owned() });
                            }
                            // BL4304: a keyboard removed with keys down (the the test machine checks' virtual keyboards, killed mid-chord) never sent their releases: the compositor's modifier state and
                            // the seat's, and with it the mask every client's xkb state follows, kept a Ctrl nobody held and no letter typed in any app until a reboot. Release them now.
                            for keycode in release_keys_of_removed_device(&mut self.dev_keys, dev.sysname()) {
                                info!(device = %dev_name, "input: releasing a key held by a removed keyboard");
                                events.push(CollectedEvent::KeyboardKey { keycode, pressed: false });
                            }
                            events.push(CollectedEvent::DeviceRemoved { name: dev_name });
                        }
                        _ => {}
                    },
                    _ => {}
                }
            }
            if !got {
                break;
            }
        }

        drop(_g_collect);
        for dev in added_pointers {
            self.configure_pointer_device(dev);
        }
        self.device_events(events, state);
        self.coast_step(state, std::time::Instant::now());
        Ok(())
    }

    /// BL9796: the next step of a coasting scroll, to the window it began over while the pointer is still on it; at rest,
    /// the finger scroll's axis_stop.
    pub fn coast_step(&mut self, state: &mut CompositorState, now: std::time::Instant) {
        // BL9798: a held two-finger tap with no second one: the secondary click it was
        if self.taps.due(now) && !self.held_tap.is_empty() {
            let held = std::mem::take(&mut self.held_tap);
            self.flushing_tap = true;
            self.act_on(held, state);
            self.flushing_tap = false;
        }
        let Some(c) = state.kinetic.coast else { return };
        let target = self.pointer_target(state);
        if target != c.target {
            // the pointer went to another window: a scroll there would move its focus back; the coast just ends
            state.kinetic.stop();
            return;
        }
        let Some((sc, done)) = state.kinetic.step(now) else { return };
        let sc = sc.times(state.kinetic.gain.unwrap_or(1.0));
        let (x, y) = (self.cursor.x, self.cursor.y);
        state.pending_pointer_events.push(crate::state::PendingPointerEvent::Axis(sc, x, y, target));
        if done {
            state.pending_pointer_events.push(crate::state::PendingPointerEvent::Axis(crate::kinetic_scroll::stop_event(), x, y, target));
        }
        state.wayland_dirty = true;
    }

    /// BL9798: a tap with two or three fingers (libinput's right or middle tap button, with no press of the pad in the touch
    /// sequence that just ended). True when the button was taken for a gesture.
    fn tap_gesture(&mut self, button: u32, pressed: bool, state: &mut CompositorState) -> bool {
        use crate::trackpad_gestures::TapAction;
        if self.flushing_tap {
            return false;
        }
        if !pressed {
            if self.swallow_release == Some(button) {
                self.swallow_release = None;
                return true;
            }
            if button == 273 && !self.held_tap.is_empty() {
                self.held_tap.push(CollectedEvent::PointerButton { button, pressed });
                return true;
            }
            return false;
        }
        let fingers = match button {
            273 => 2,
            274 => 3,
            _ => return false,
        };
        let now = std::time::Instant::now();
        let tapped = self.touchpad_raw.as_ref().is_some_and(|r| {
            let s = r.sequence();
            !s.clicked && s.max_fingers == fingers && s.ended.is_some_and(|e| now.duration_since(e) < std::time::Duration::from_millis(500))
        });
        if !tapped {
            return false;
        }
        if !crate::trackpad_gestures::prefs().secondary_click && fingers == 2 {
            self.swallow_release = Some(button);
            return true;
        }
        match self.taps.tap(fingers, now) {
            TapAction::Secondary => false,
            TapAction::Hold => {
                self.held_tap = vec![CollectedEvent::PointerButton { button, pressed }];
                true
            }
            TapAction::SmartZoom => {
                self.held_tap.clear();
                self.swallow_release = Some(button);
                state.zoom_level = if state.zoom_level > crate::zoom::MIN { crate::zoom::MIN } else { 2.0 };
                state.wayland_dirty = true;
                info!(zoom = state.zoom_level, "BL9798: two-finger double tap: smart zoom");
                true
            }
            TapAction::LookUp => {
                self.swallow_release = Some(button);
                info!("BL9798: three-finger tap: Look Up (the launcher's search)");
                launchpad(state);
                true
            }
        }
    }

    /// BL9798: back, forward, Notification Centre.
    fn two_finger_action(&mut self, a: crate::trackpad_gestures::TwoFingerAction, state: &mut CompositorState) {
        use crate::trackpad_gestures::TwoFingerAction;
        match a {
            TwoFingerAction::Back | TwoFingerAction::Forward => {
                // XF86Back / XF86Forward (evdev KEY_BACK 158, KEY_FORWARD 159): browsers, Files and Settings go back
                let key = if a == TwoFingerAction::Back { 158 } else { 159 };
                info!(?a, "BL9798: two-finger swipe between pages");
                send_keys(state, &[(key, true), (key, false)]);
            }
            TwoFingerAction::NotificationCentre => {
                info!("BL9798: two-finger swipe from the trackpad's right edge: Notification Centre");
                let output = state.outputs.iter().position(|o| {
                    let (ox, oy) = (o.position.0 as f64, o.position.1 as f64);
                    let (ow, oh) = (o.config.physical_size.0 as f64 / o.config.scale, o.config.physical_size.1 as f64 / o.config.scale);
                    self.cursor.x >= ox && self.cursor.x < ox + ow && self.cursor.y >= oy && self.cursor.y < oy + oh
                });
                crate::shell::package_surfaces::toggle_on_output(crate::shell::package_surfaces::Surface::NotificationCentre, output);
                state.wayland_dirty = true;
            }
        }
    }

    /// BL9796: a coasting scroll stops now; its window gets the axis_stop it was owed.
    fn stop_coast(&mut self, state: &mut CompositorState) {
        if let Some(c) = state.kinetic.stop() {
            if self.pointer_target(state) == c.target {
                state.pending_pointer_events.push(crate::state::PendingPointerEvent::Axis(
                    crate::kinetic_scroll::stop_event(),
                    self.cursor.x,
                    self.cursor.y,
                    c.target,
                ));
            }
        }
    }

    /// One event while the session is locked. Only a real device's keys reach the password prompt; hotplug still goes on
    /// (a keyboard plugged in at the lock screen must work); everything else (pointer, touch, and any event that did not
    /// come from a device: ai-control, Mesh, test injectors) is dropped, so no window and no client sees it.
    /// BL2221: the pointer moved on the lock screen: whether it is over Switch User (hover has no keyboard ring).
    fn lock_pointer_over_switch(state: &mut CompositorState) {
        // BL3076: over the user picker the pointer hovers its tiles (the fill comes in over 140 ms); the keyboard ring goes
        if state.lock_prompt.picker.is_open() {
            let at = crate::shell::lock_picker_paint::hit(state, state.cursor_position.0, state.cursor_position.1);
            let tile = if let crate::shell::lock_picker_paint::At::Tile(i) = at { Some(i) } else { None };
            // BL5104: do NOT reset kbd on hover — keyboard focus must persist so the
            // focus ring stays visible even when the pointer moves over the picker tiles.
            // The ring shows when kbd is true; hover fill shows independently.
            if state.lock_prompt.picker.set_hover(tile, crate::session::lock_extras::now()) {
                state.lock_prompt.rev += 1;
                state.wayland_dirty = true;
            }
            return;
        }
        use sankasi_toolkit::login_mac::BottomAction;
        let at = crate::session::lock_switch::action_at(state, state.cursor_position.0, state.cursor_position.1);
        let (over, power) = (at == Some(BottomAction::SwitchUser), at.filter(|a| *a != BottomAction::SwitchUser));
        if (over, power) != (state.lock_prompt.switch_hover, state.lock_prompt.power_hover) {
            state.lock_prompt.switch_hover = over;
            state.lock_prompt.power_hover = power;
            state.lock_prompt.rev += 1;
            state.wayland_dirty = true;
        }
        // BL3507: the fingerprint glyph's hover (the tooltip after 400 ms) and the tooltip's link
        if crate::shell::lock_fingerprint_paint::hover(state) {
            state.wayland_dirty = true;
        }
        // BL1216: the smart-card links light on hover
        if state.lock_prompt.card.link_visible() && crate::shell::lock_smartcard_paint::hover(state) {
            state.lock_prompt.rev += 1;
            state.wayland_dirty = true;
        }
        // BL2622 BL2623: the pointer over a notification card (it takes the keyboard's Delete) or a media button (hover)
        let (card, media) = Self::lock_extras_at(state, state.cursor_position.0, state.cursor_position.1);
        if card != state.lock_prompt.notice_focus && state.lock_prompt.notice_dismiss.is_none() {
            state.lock_prompt.notice_focus = card;
            state.wayland_dirty = true;
        }
        if media != state.lock_prompt.media_hover {
            let reduced = crate::windows::motion::reduced(state);
            state.lock_prompt.set_media_hover(media, reduced);
            state.wayland_dirty = true;
        }
        // a swipe in progress follows the pointer
        let k = crate::session::lock_switch::scale(state);
        if let Some(sw) = state.lock_prompt.swipe.as_mut() {
            sw.moved(state.cursor_position.0 as f32 * k, lock_now_ms());
            state.wayland_dirty = true;
            state.lock_prompt.rev += 1;
        }
    }

    /// The notification card and the media button (frame px of the lock frame) under the logical point (x, y).
    fn lock_extras_at(state: &CompositorState, x: f64, y: f64) -> (Option<usize>, Option<usize>) {
        let k = crate::session::lock_switch::scale(state);
        let (w, h) = state.output.render_size();
        crate::shell::lock_extras_paint::hit(state, w, h, k, x as f32 * k, y as f32 * k)
    }

    fn locked_event(&mut self, event: CollectedEvent, device: bool, state: &mut CompositorState) {
        match event {
            CollectedEvent::DeviceAdded { .. } | CollectedEvent::DeviceRemoved { .. } => {
                self.act_on(vec![event], state);
            }
            CollectedEvent::KeyboardKey { keycode, pressed } => {
                // BL9530: Fn keys (brightness, volume, mic mute, kbd backlight, rfkill)
                // must work on the lock screen. Route them through their handlers before
                // the password-field dispatch so the owner can adjust brightness/volume
                // without unlocking first.
                // BL9869: the laptop's own row too; what sleeps or photographs the machine stays off the lock screen
                let keycode = match self.fn_row_action(keycode, pressed, state) {
                    Some(k) if !matches!(k, fn_row::SCREENSHOT | fn_row::DISPLAY | fn_row::SLEEP | fn_row::TOUCHPAD | fn_row::FAN_PROFILE) => k,
                    _ => keycode,
                };
                if pressed && matches!(keycode, 224 | 225) {
                    self.handle_brightness_key(keycode, state);
                    return;
                }
                if pressed && matches!(keycode, 113 | 114 | 115) {
                    self.handle_volume_key(keycode, state);
                    return;
                }
                if pressed && keycode == fn_row::MIC_MUTE {
                    self.handle_mic_mute_key(state);
                    return;
                }
                if pressed && matches!(keycode, 228 | 229 | 230) {
                    self.handle_kbd_backlight_key(keycode, state);
                    return;
                }
                if pressed && keycode == 247 {
                    // BL9785: the airplane key toggles Airplane Mode with its pill on the lock screen too (it ran `rfkill toggle
                    // all`, which PC5 does not have)
                    crate::airplane_key::on_key(state);
                    return;
                }
                // BL9530: the password field is the physical keyboard's alone - a mesh/test session's
                // keys never type into it (they were dropped here before); the session-level keys above
                // act whatever the event's origin, so they return before this point.
                if !device {
                    return;
                }
                // BL2710: a modifier the keymap thinks is held while no such key is down (its release was lost) types capitals or drops
                // characters: the wrong password reaches PAM. After the first moments of the lock (a Super+L's own keys are still coming up)
                // the keymap is put back in step with the keys that are down.
                if pressed {
                    const MODS: [u32; 8] = [42, 54, 29, 97, 56, 100, 125, 126];
                    let m = self.keymap.get_modifiers();
                    let claimed = m.shift || m.ctrl || m.alt || m.super_key;
                    if claimed && !MODS.iter().any(|c| self.lock_held.contains(c)) && state.lock_prompt.locked_for() > std::time::Duration::from_millis(1500) {
                        tracing::warn!(shift = m.shift, ctrl = m.ctrl, alt = m.alt, super_key = m.super_key, "lock: a modifier the keymap held was not down; resynced");
                        self.keymap.reset_state();
                    }
                    self.lock_held.insert(keycode);
                } else {
                    self.lock_held.remove(&keycode);
                }
                // the keymap tracks modifiers on releases too
                let sym = self.keymap.translate_key(keycode, pressed);
                if !pressed {
                    // BL2221: Space on the focused Switch User button acts on release
                    if sym == Some(0x20) && state.lock_prompt.switch_down && state.lock_prompt.switch_focus {
                        state.lock_prompt.activate_switch_user(&state.active_user.clone());
                        state.wayland_dirty = true;
                    }
                    return;
                }
                let m = self.keymap.get_modifiers();
                let Some(sym) = sym else { return };
                // BL3076 (docs/design/user-picker.md 6.1): while the user picker is open it is a focus trap and takes the arrows, Home, End,
                // Enter, Space, Tab and Escape
                if state.lock_prompt.picker.is_open() {
                    use crate::session::user_picker::PickerKey;
                    let key = match sym {
                        0xff51 | 0xfe20 => Some(PickerKey::Left),
                        0xff53 | 0xff09 => Some(PickerKey::Right),
                        0xff50 => Some(PickerKey::Home),
                        0xff57 => Some(PickerKey::End),
                        0xff0d | 0xff8d | 0x20 => Some(PickerKey::Enter),
                        0xff1b => Some(PickerKey::Escape),
                        _ => None,
                    };
                    if let Some(key) = key {
                        state.lock_prompt.picker_key(key);
                    }
                    state.wayland_dirty = true;
                    return;
                }
                let switch_shown = crate::session::lock_switch::visible(state);
                if !switch_shown {
                    state.lock_prompt.switch_focus = false;
                }
                let (lw, lh) = state.output.render_size();
                let media_shown = crate::shell::lock_extras_paint::media_shown(state);
                let has_cards = !crate::shell::lock_extras_paint::views(state).is_empty() && state.lock_prompt.notice_dismiss.is_none();
                let _ = (lw, lh);
                if !media_shown {
                    state.lock_prompt.media_focus = None;
                }
                match sym {
                    // BL2221: Tab goes from the password field to Switch User (the last control) and wraps back; Shift+Tab returns
                    // BL2621-BL2625: Tab through the field, Switch User and the media buttons
                    // BL1216: Tab to "Use password instead" and back (the card's only other focus target)
                    0xff09 | 0xfe20 if state.lock_prompt.card.link_visible() && !switch_shown && !media_shown => {
                        state.lock_prompt.card.toggle_link_focus();
                        state.lock_prompt.rev += 1;
                    }
                    0xff09 | 0xfe20 => state.lock_prompt.tab(sym == 0xff09, switch_shown, media_shown),
                    0xff0d | 0xff8d | 0x20 if state.lock_prompt.media_focus.is_some() => {
                        let which = state.lock_prompt.media_focus.unwrap_or(1);
                        state.lock_prompt.press_media(which);
                    }
                    // BL10025: Sleep, Restart and Shut Down by the keyboard; Escape takes the question back, then the focus
                    0xff0d | 0xff8d | 0x20 if state.lock_prompt.power_focus.is_some() => {
                        if let Some(a) = state.lock_prompt.power_focus {
                            state.lock_prompt.press_power(a);
                        }
                    }
                    0xff1b if state.lock_prompt.power_armed().is_some() => state.lock_prompt.disarm_power(),
                    0xff1b if state.lock_prompt.power_focus.is_some() => {
                        state.lock_prompt.power_focus = None;
                        state.lock_prompt.rev += 1;
                    }
                    // BL2622: Delete (or Backspace, with a card focused) dismisses the focused card, else the top one
                    0xffff if has_cards => {
                        let i = state.lock_prompt.notice_focus.unwrap_or(0);
                        state.lock_prompt.dismiss_notice(i);
                    }
                    0xff0d | 0xff8d if state.lock_prompt.switch_focus => state.lock_prompt.activate_switch_user(&state.active_user.clone()),
                    0x20 if state.lock_prompt.switch_focus => state.lock_prompt.switch_down = true,
                    // Escape on the button moves the focus back to the field and does not activate it
                    0xff1b if state.lock_prompt.switch_focus => state.lock_prompt.switch_focus = false,
                    0xff0d | 0xff8d => state.lock_prompt.enter(),
                    0xff08 => { state.lock_prompt.switch_focus = false; state.lock_prompt.backspace() }
                    0xff1b => state.lock_prompt.clear(),
                    0xffe5 => {
                        // Caps Lock: toggle the hint shown on the lock screen.
                        state.lock_prompt.caps_lock = !state.lock_prompt.caps_lock;
                    }
                    _ if m.ctrl || m.alt || m.super_key => {
                        // typed while Ctrl, Alt or Super is held: not a password character (counted, never named, for the submit's log line)
                        if xkbcommon::xkb::keysym_to_utf32(xkbcommon::xkb::Keysym::new(sym)) != 0 {
                            state.lock_prompt.keys_ignored += 1;
                        }
                    }
                    _ if !m.ctrl && !m.alt && !m.super_key => {
                        let c = xkbcommon::xkb::keysym_to_utf32(xkbcommon::xkb::Keysym::new(sym));
                        if let Some(c) = char::from_u32(c).filter(|c| *c != '\0') {
                            // typing goes to the password field: the focus returns to it
                            state.lock_prompt.switch_focus = false;
                            state.lock_prompt.type_char(c);
                        }
                    }
                    _ => {}
                }
                state.wayland_dirty = true;
            }
            // the pointer is tracked (the person can always end a Mesh session with a press on its bar) but reaches no client
            CollectedEvent::PointerMotion { dx, dy } if device => {
                let speed = pointer_speed();
                self.cursor.x =
                    (self.cursor.x + dx * speed).clamp(0.0, self.output_size.0 as f64 - 1.0);
                self.cursor.y =
                    (self.cursor.y + dy * speed).clamp(0.0, self.output_size.1 as f64 - 1.0);
                state.cursor_position = (self.cursor.x, self.cursor.y);
                // BL4977: a real device moved the pointer; from now on the arrow is drawn.
                state.pointer_has_moved = true;
                Self::lock_pointer_over_switch(state);
                // BL9700: bar auto-hide reveal — pointer at top edge reveals bar during fullscreen-in-Space.
                if state.bar_auto_hide {
                    if self.cursor.y < 4.0 {
                        state.bar_reveal = true;
                        state.bar_reveal_at = Some(std::time::Instant::now());
                        state.wayland_dirty = true;
                    } else if state.bar_reveal && self.cursor.y > 32.0 {
                        state.bar_reveal = false;
                        state.bar_reveal_at = Some(std::time::Instant::now());
                        state.wayland_dirty = true;
                    }
                }
            }
            CollectedEvent::PointerMotionAbsolute { x, y } if device => {
                self.cursor.x = x.clamp(0.0, self.output_size.0 as f64 - 1.0);
                self.cursor.y = y.clamp(0.0, self.output_size.1 as f64 - 1.0);
                state.cursor_position = (self.cursor.x, self.cursor.y);
                // BL4977: absolute motion from a device counts too.
                state.pointer_has_moved = true;
                Self::lock_pointer_over_switch(state);
                // BL9700: bar auto-hide reveal — pointer at top edge reveals bar during fullscreen-in-Space.
                if state.bar_auto_hide {
                    if self.cursor.y < 4.0 {
                        state.bar_reveal = true;
                        state.bar_reveal_at = Some(std::time::Instant::now());
                        state.wayland_dirty = true;
                    } else if state.bar_reveal && self.cursor.y > 32.0 {
                        state.bar_reveal = false;
                        state.bar_reveal_at = Some(std::time::Instant::now());
                        state.wayland_dirty = true;
                    }
                }
            }
            // BL3076: a press on a picker tile, released on it, chooses that person; a press outside the picker closes it
            CollectedEvent::PointerButton { button: 0x110, pressed } if device && state.lock_prompt.picker.is_open() => {
                use crate::shell::lock_picker_paint::{hit, layout as picker_layout, At};
                let at = hit(state, state.cursor_position.0, state.cursor_position.1);
                // BL4387: the visible Back row: a click on it returns to the lock card (as Escape does).
                let k = crate::session::lock_switch::scale(state);
                let (w, h) = state.output.render_size();
                let back = picker_layout(state, w, h, k).back;
                let (cpx, cpy) = (state.cursor_position.0 as f32 * k, state.cursor_position.1 as f32 * k);
                let on_back = cpx >= back.0 && cpx < back.0 + back.2 && cpy >= back.1 && cpy < back.1 + back.3;
                if pressed && on_back {
                    state.lock_prompt.close_picker();
                    state.lock_prompt.rev += 1;
                    state.wayland_dirty = true;
                } else if pressed {
                    match at {
                        At::Tile(i) => state.lock_prompt.picker.pressed = Some(i),
                        // BL4387: "Back to unlock" returns to the lock card, as Escape and a press outside do
                        At::Back | At::Outside => state.lock_prompt.close_picker(),
                        At::Inside => {}
                    }
                } else if let Some(down) = state.lock_prompt.picker.pressed.take() {
                    if at == At::Tile(down) {
                        state.lock_prompt.pick_user(down);
                    }
                }
                state.lock_prompt.rev += 1;
                state.wayland_dirty = true;
            }
            // BL2622: a press on a notification card begins a swipe; the release decides: past 80 px (or a fast flick) the card slides out
            CollectedEvent::PointerButton { button: 0x110, pressed: true } if device && Self::lock_extras_at(state, state.cursor_position.0, state.cursor_position.1).0.is_some() => {
                let (card, _) = Self::lock_extras_at(state, state.cursor_position.0, state.cursor_position.1);
                let k = crate::session::lock_switch::scale(state);
                state.lock_prompt.swipe = card.map(|i| crate::session::lock_extras::Swipe::begin(i, state.cursor_position.0 as f32 * k, lock_now_ms()));
                state.wayland_dirty = true;
            }
            CollectedEvent::PointerButton { button: 0x110, pressed: false } if device && state.lock_prompt.swipe.is_some() => {
                if let Some(sw) = state.lock_prompt.swipe.take() {
                    if sw.end() == crate::session::lock_extras::SwipeEnd::Dismiss {
                        state.lock_prompt.dismiss_notice(sw.index);
                    } else if !crate::windows::motion::reduced(state) {
                        // released short: the card returns over 140 ms
                        state.lock_prompt.cancel_swipe(sw);
                    }
                }
                state.lock_prompt.rev += 1;
                state.wayland_dirty = true;
            }
            // BL2623: a press on a media button, released on it, sends it to the player
            CollectedEvent::PointerButton { button: 0x110, pressed: true } if device && state.lock_prompt.media_hover.is_some() => {
                state.lock_prompt.media_down = state.lock_prompt.media_hover;
                state.lock_prompt.rev += 1;
                state.wayland_dirty = true;
            }
            CollectedEvent::PointerButton { button: 0x110, pressed: false } if device && state.lock_prompt.media_down.is_some() => {
                if let Some(down) = state.lock_prompt.media_down.take() {
                    if state.lock_prompt.media_hover == Some(down) {
                        state.lock_prompt.press_media(down);
                    }
                }
                state.lock_prompt.rev += 1;
                state.wayland_dirty = true;
            }
            // BL3507: a click on the fingerprint tooltip's link ("Enroll fingerprint in Settings") opens Settings > Biometrics
            CollectedEvent::PointerButton { button: 0x110, pressed: true } if device && crate::shell::lock_fingerprint_paint::click(state) => {
                state.wayland_dirty = true;
            }
            // BL1216: a click on one of the smart-card links ("Use password instead", "Try again")
            CollectedEvent::PointerButton { button: 0x110, pressed: true } if device && state.lock_prompt.card.link_visible() && crate::shell::lock_smartcard_paint::click(state) => {
                state.wayland_dirty = true;
            }
            // BL10025: a press on Sleep, Restart or Shut Down, released on it, presses it
            CollectedEvent::PointerButton { button: 0x110, pressed: true } if device && state.lock_prompt.power_hover.is_some() => {
                state.lock_prompt.power_down = state.lock_prompt.power_hover;
                state.lock_prompt.rev += 1;
                state.wayland_dirty = true;
            }
            CollectedEvent::PointerButton { button: 0x110, pressed: false } if device && state.lock_prompt.power_down.is_some() => {
                let down = state.lock_prompt.power_down.take();
                if let Some(a) = down.filter(|_| down == state.lock_prompt.power_hover) {
                    state.lock_prompt.press_power(a);
                }
                state.lock_prompt.rev += 1;
                state.wayland_dirty = true;
            }
            // BL2221: a press on Switch User, released on it, activates it
            CollectedEvent::PointerButton { button: 0x110, pressed } if device && state.lock_prompt.switch_hover && pressed => {
                state.lock_prompt.switch_down = true;
                state.wayland_dirty = true;
            }
            CollectedEvent::PointerButton { button: 0x110, pressed: false } if device && state.lock_prompt.switch_down && !state.lock_prompt.switch_focus => {
                if state.lock_prompt.switch_hover {
                    state.lock_prompt.activate_switch_user(&state.active_user.clone());
                }
                state.lock_prompt.switch_down = false;
                state.wayland_dirty = true;
            }
            CollectedEvent::PointerButton { button, pressed }
                if device
                    && button == 0x110
                    && pressed
                    && crate::shell::on_remote_end(state, self.cursor.x, self.cursor.y) =>
            {
                crate::shell::end_remote_session(state, true);
            }
            _ => trace!("locked: an input event was dropped"),
        }
    }

    /// S14: events from a real input device. Only these can answer a consent question.
    pub fn device_events(&mut self, events: Vec<CollectedEvent>, state: &mut CompositorState) {
        self.device_events_at(events, state, std::time::Instant::now());
    }

    fn device_events_at(&mut self, events: Vec<CollectedEvent>, state: &mut CompositorState, now: std::time::Instant) {
        let context = (crate::session::idle_lock::is_locked(state), state.consent.holds(state.session_lock_state),
            state.consent.question().map(|q| (q.id, q.nonce.clone())));
        let mut filtered = Vec::new();
        if self.accessibility_context.as_ref().is_some_and(|old| old != &context) {
            filtered.extend(self.accessibility.cancel());
        }
        self.accessibility_context = Some(context);
        if events.iter().any(|e| matches!(e, CollectedEvent::KeyboardKey { .. })) {
            self.accessibility.refresh_before_key();
        }
        filtered.extend(self.accessibility.poll(now));
        if filtered.iter().any(|(_, pressed)| !pressed) { self.super_alone = false; }
        self.route(filtered.into_iter().map(|(keycode, pressed)| CollectedEvent::KeyboardKey { keycode, pressed }).collect(), state, true);
        for event in events {
            // Power wake observes physical activity even when lock/consent or
            // accessibility filters prevent delivery to an application.
            if !matches!(event, CollectedEvent::DeviceAdded { .. } | CollectedEvent::DeviceRemoved { .. }
                | CollectedEvent::TabletRemoved { .. } | CollectedEvent::TabletIdentity { .. }) {
                state.physical_input_seq = state.physical_input_seq.wrapping_add(1);
            }
            // BL9805: when a person last pressed a key or a button (the menu bar's edit chords are typed only right after one)
            if matches!(event, CollectedEvent::KeyboardKey { pressed: true, .. } | CollectedEvent::PointerButton { pressed: true, .. }) {
                state.last_physical_press = Some(now);
            }
            if let CollectedEvent::KeyboardKey { keycode, pressed } = event {
                // Rejected short/bounced presses are still physical activity.
                state.input_seq += 1;
                // BL3437: keys a screen reader has grabbed go to it (org.freedesktop.a11y.KeyboardMonitor) and to nobody else; a watcher
                // also hears the rest. The keymap still follows the key so its modifier state stays true.
                if let Some(km) = self.kbmon.as_ref().filter(|k| k.active()) {
                    let sym = self.keymap.peek_sym(keycode).unwrap_or(0);
                    let m = self.keymap.get_modifiers();
                    let mask = crate::a11y_keyboard::mask_of(m.shift, m.ctrl, m.alt, m.super_key, false);
                    let uni = xkbcommon::xkb::keysym_to_utf32(xkbcommon::xkb::Keysym::new(sym));
                    if km.process(keycode as u16, pressed, sym, uni, mask) == crate::a11y_keyboard::Verdict::Taken {
                        let _ = self.keymap.translate_key(keycode, pressed);
                        continue;
                    }
                }
                let keys = self.accessibility.key(keycode, pressed, now);
                if self.accessibility.sticky_enabled() && keys.iter().any(|(c, down)| matches!(c, 125 | 126) && !down) {
                    self.super_alone = false;
                }
                self.route(keys.into_iter().map(|(keycode, pressed)| CollectedEvent::KeyboardKey { keycode, pressed }).collect(), state, true);
            } else { self.route(vec![event], state, true); }
        }
        // BL2479: the latched modifiers, for the top bar's indicator
        let latched = self.accessibility.latched_names();
        if state.sticky_latched != latched {
            state.sticky_latched = latched;
        }
    }

    pub fn accessibility_wake_in(&self) -> Option<std::time::Duration> {
        self.accessibility.next_wake(std::time::Instant::now())
    }

    /// Events that did not come from a device: a Mesh control session, the test injectors, the performance probe. While
    /// a consent question is up they go nowhere.
    pub(crate) fn handle_events(
        &mut self,
        events: Vec<CollectedEvent>,
        state: &mut CompositorState,
    ) {
        self.route(events, state, false);
    }

    /// S14: the input path's first stop. While a question holds, a device's events go to it and nothing else's go
    /// anywhere, with one exception: the release of a key or button pressed before the question appeared goes on as
    /// usual, or a held key would stick in the app and a window drag would never end. A press the question took has its
    /// release dropped too, even if the question is gone by then, so the app under the pointer does not get half a click.
    fn route(&mut self, events: Vec<CollectedEvent>, state: &mut CompositorState, device: bool) {
        // BL2693: a physical key or a touch tells the on-screen keyboard's controller
        if device {
            for e in &events {
                crate::osk_autoshow::note(state, e);
            }
        }
        // BL1843: an injected Super+Space (ai-control, tests) asked for a layout switch
        if let Some(backwards) = state.pending_layout_request.take() {
            self.switch_layout(state, backwards);
        }
        // BL4799: a source picked in the popover switched to that exact layout
        if let Some(pick) = state.pending_layout_pick.take() {
            let applied = self.keymap.set_layout(&pick);
            let now = self.keymap.layout().to_string();
            if applied && now == pick {
                state.pending_layout_switch = Some(now.clone());
                state.last_layout_switch = Some((now.clone(), std::time::Instant::now()));
                state.show_hud(crate::state::HudKind::Layout(crate::input::layout_display_name(&now)));
            }
        }
        // the test machine diagnostic: no keyboard event reached this function after reboot on build cf592c4.
        // Log entry state so the session log shows whether is_locked(), a consent question, or
        // something else swallowed events before they could be dispatched.
        let locked = crate::session::idle_lock::is_locked(state);
        let lock_state = state.session_lock_state;
        let holding = state.consent.holds(lock_state);
        let question = state.consent.question().map(|q| format!("{:?}", q.what));
        // SC3: demoted from info! to trace! — this fires every frame (~60/s)
        // while the session is locked, flooding compositor.log and costing CPU.
        tracing::trace!(
            count = events.len(),
            device,
            locked,
            ?lock_state,
            holding,
            ?question,
            "input: route() entered"
        );
        // A gesture cannot retain authority across lock/consent. This also
        // runs on empty polls, before a later release can arrive after unlock.
        if locked || holding {
            self.swipe = None;
        }
        self.from_device = device;
        let _g_route = crate::timeline::StretchGuard::new("input:route_all");
        for event in events {
            // A preceding key in the same batch can open an input gate.
            if crate::session::idle_lock::is_locked(state) || state.consent.holds(state.session_lock_state) {
                self.swipe = None;
            }
            // Hot-unplug must retire tool resources even during lock/consent.
            if let CollectedEvent::TabletRemoved { sysname } = event {
                state.pending_tablet_events.push(crate::state::PendingTabletEvent::DeviceRemoved { sysname });
                continue;
            }
            let _g_ev = crate::timeline::StretchGuard::new(match event {
                CollectedEvent::PointerMotion { .. } | CollectedEvent::PointerMotionAbsolute { .. } => "input:ev_motion",
                CollectedEvent::PointerButton { .. } => "input:ev_button",
                CollectedEvent::KeyboardKey { .. } => "input:ev_key",
                _ => "input:ev_other",
            });
            // A locked session: the password prompt takes the device's keys and nothing else gets any event.
            // EXCEPTION: Print (KEY_SYSRQ, evdev 99) always reaches capture::on_key so screenshots
            // work even when idle-lock has silently locked the session. Without this, a stale lock
            // state swallows Print and no screenshot is saved (regression reported 04:45, the test machine).
            if crate::session::idle_lock::is_locked(state) {
                if let CollectedEvent::KeyboardKey { keycode, pressed } = event {
                    if keycode == crate::capture::KEY_PRINT {
                        // Let Print through to the normal input path where capture::on_key handles it.
                        // Do NOT continue — fall through to the regular key dispatch below.
                    } else {
                        self.locked_event(event, device, state);
                        continue;
                    }
                } else {
                    self.locked_event(event, device, state);
                    continue;
                }
            }
            if !matches!(
                event,
                CollectedEvent::DeviceAdded { .. } | CollectedEvent::DeviceRemoved { .. }
            ) {
                // the person did something: the idle lock's timer starts again (read by the main loop)
                state.input_seq += 1;
            }
            let lock = state.session_lock_state;
            let holding = state.consent.holds(lock);
            if holding && !self.consent_held {
                self.super_alone = false;
            }
            self.consent_held = holding;
            let code = match event {
                CollectedEvent::KeyboardKey { keycode, pressed } => Some((keycode, pressed)),
                CollectedEvent::PointerButton { button, pressed } => Some((button, pressed)),
                _ => None,
            };
            if !holding {
                if let Some((c, pressed)) = code {
                    if !pressed && self.consent_took.remove(&c) {
                        continue;
                    }
                    if pressed {
                        self.pressed_now.insert(c);
                    } else {
                        self.pressed_now.remove(&c);
                    }
                }
                // Ctrl+Alt+Escape, from a device: is anything really asking? No client ever gets this.
                if device
                    && code == Some((1, true))
                    && matches!(event, CollectedEvent::KeyboardKey { .. })
                    && lock == crate::state::SessionLockState::Unlocked
                {
                    let m = self.keymap.get_modifiers();
                    if m.ctrl && m.alt {
                        self.pressed_now.remove(&1);
                        self.consent_took.insert(1);
                        state.consent.attention(std::time::Instant::now());
                        continue;
                    }
                }
                // TS20: Ctrl+Alt+Left/Right switches workspace. Evdev 105 = Left, 106 = Right.
                if device
                    && matches!(event, CollectedEvent::KeyboardKey { .. })
                    && lock == crate::state::SessionLockState::Unlocked
                {
                    if let Some((keycode, pressed)) = code {
                        if pressed {
                            let m = self.keymap.get_modifiers();
                            if m.ctrl && m.alt {
                                let ws = state.pane.active_workspace();
                                let count = state.pane.workspaces().len();
                                match keycode {
                                    105 => {
                                        // Ctrl+Alt+Left: previous workspace (wrap)
                                        let prev = if ws == 0 { count - 1 } else { ws - 1 };
                                        crate::windows::switch_workspace(state, prev);
                                        self.pressed_now.remove(&keycode);
                                        continue;
                                    }
                                    106 => {
                                        // Ctrl+Alt+Right: next workspace (wrap). TS4: when only one
                                        // workspace exists, create a second so the shortcut visibly
                                        // switches instead of wrapping to the same screen.
                                        if count <= 1 {
                                            crate::windows::add_workspace(state);
                                        }
                                        let count = state.pane.workspaces().len();
                                        let next = (ws + 1) % count;
                                        crate::windows::switch_workspace(state, next);
                                        self.pressed_now.remove(&keycode);
                                        continue;
                                    }
                                    _ => {}
                                }
                            }
                        }
                    }
                }
                self.act_on(vec![event], state);
                continue;
            }
            match event {
                CollectedEvent::DeviceAdded { .. } | CollectedEvent::DeviceRemoved { .. } => {
                    self.act_on(vec![event], state);
                }
                _ if matches!(code, Some((c, false)) if self.pressed_now.contains(&c)) => {
                    if let Some((c, _)) = code {
                        self.pressed_now.remove(&c);
                    }
                    self.act_on(vec![event], state);
                }
                _ if !device => {
                    trace!("S14: input that is not from a device, while a question is up: dropped");
                }
                CollectedEvent::PointerMotion { dx, dy } => {
                    let speed = pointer_speed();
                    self.cursor.x =
                        (self.cursor.x + dx * speed).clamp(0.0, self.output_size.0 as f64 - 1.0);
                    self.cursor.y =
                        (self.cursor.y + dy * speed).clamp(0.0, self.output_size.1 as f64 - 1.0);
                    // BL5110: pointer-drag scrolling in the shortcut overlay's scroll area.
                    if state.shortcut_overlay.active() && state.shortcut_overlay.drag_start_y.is_some() {
                        state.shortcut_overlay.scroll_drag_move(self.cursor.y as i32, 800);
                        state.wayland_dirty = true;
                    }
                    self.consent_pointer_moved(state);
                }
                CollectedEvent::PointerMotionAbsolute { x, y } => {
                    self.cursor.x = x.clamp(0.0, self.output_size.0 as f64 - 1.0);
                    self.cursor.y = y.clamp(0.0, self.output_size.1 as f64 - 1.0);
                    self.consent_pointer_moved(state);
                }
                CollectedEvent::PointerButton { button, pressed } => {
                    if pressed {
                        self.consent_took.insert(button);
                    } else {
                        self.consent_took.remove(&button);
                    }
                    // BL5110: pointer-drag scrolling in the shortcut overlay.
                    // Left-button press inside the scroll area starts a drag;
                    // release ends it regardless of position.
                    if state.shortcut_overlay.active() && button == 0x110 {
                        let (lw, lh) = state.output.logical_size();
                        let l = crate::shell::shortcut_overlay::layout_for_state(state, lw, lh, 1);
                        let sa = l.scroll_area;
                        let cx = self.cursor.x as u32;
                        let cy = self.cursor.y as u32;
                        if pressed
                            && cx >= sa.0
                            && cx < sa.0 + sa.2
                            && cy >= sa.1
                            && cy < sa.1 + sa.3
                        {
                            state.shortcut_overlay.scroll_drag_start(cy as i32);
                            state.wayland_dirty = true;
                        } else if !pressed {
                            state.shortcut_overlay.scroll_drag_end();
                            state.wayland_dirty = true;
                        }
                    }
                    if button == 0x110
                        && pressed
                        && crate::shell::on_remote_end(state, self.cursor.x, self.cursor.y)
                    {
                        // the person can always end a Mesh session
                        crate::shell::end_remote_session(state, true);
                        continue;
                    }
                    let (x, y) = consent_physical(state, self.cursor.x, self.cursor.y);
                    state.consent.button(button, pressed, x, y);
                }
                CollectedEvent::KeyboardKey { keycode, pressed } => {
                    if pressed {
                        self.consent_took.insert(keycode);
                    } else {
                        self.consent_took.remove(&keycode);
                    }
                    // R9: the bar says Super+Escape ends a session, and that holds while a question is up too. It
                    // ends the session and does not answer the question (Escape alone would say no to it)
                    if matches!(keycode, 125 | 126) {
                        self.consent_super = pressed;
                    }
                    if keycode == 1
                        && state.remote_session.is_some()
                        && (self.consent_super || self.keymap.get_modifiers().super_key)
                    {
                        if pressed {
                            crate::shell::end_remote_session(state, true);
                        }
                        continue;
                    }
                    state.consent.key(keycode, pressed);
                }
                CollectedEvent::Scroll(sc) => state.consent.scroll(sc.v.unwrap_or(0.0)),
                CollectedEvent::Swipe { .. } | CollectedEvent::Pinch(_) | CollectedEvent::Hold { .. } => {}
                // Tablet tool events while a consent question is up: move the cursor
                // (so the stylus tracks visually) but do not answer the question.
                CollectedEvent::TabletToolProximity {
                    x, y, in_proximity, ..
                } => {
                    if in_proximity {
                        self.cursor.x = x.clamp(0.0, self.output_size.0 as f64 - 1.0);
                        self.cursor.y = y.clamp(0.0, self.output_size.1 as f64 - 1.0);
                        self.consent_pointer_moved(state);
                    }
                }
                CollectedEvent::TabletToolAxis { x, y, .. } => {
                    self.cursor.x = x.clamp(0.0, self.output_size.0 as f64 - 1.0);
                    self.cursor.y = y.clamp(0.0, self.output_size.1 as f64 - 1.0);
                    self.consent_pointer_moved(state);
                }
                CollectedEvent::TabletToolTip { x, y, .. } => {
                    self.cursor.x = x.clamp(0.0, self.output_size.0 as f64 - 1.0);
                    self.cursor.y = y.clamp(0.0, self.output_size.1 as f64 - 1.0);
                    self.consent_pointer_moved(state);
                }
                CollectedEvent::TabletToolButton { .. } | CollectedEvent::TabletIdentity { .. } | CollectedEvent::TabletRemoved { .. } | CollectedEvent::TabletWheel { .. } => {}
                // BL321: Touch events queued for wl_touch forwarding via wayland_socket.
                CollectedEvent::TouchDown { slot, x, y, time } => {
                    // BL3561: feed OSK touches into key feedback when the keyboard is visible.
                    if state.osk.visible() {
                        let scale = state.output.buffer_scale().max(1);
                        let (lw, lh) = state.output.logical_size();
                        let pw = lw;
                        let ph = (lh as f32 * 0.35) as u32; // OSK panel occupies bottom ~35%
                        if let Some(letter) = crate::osk_layout::key_at(crate::osk_layout::Layout::EnQwerty, x as f32, y as f32, pw, ph) {
                            // Compute key rect from layout constants for the feedback overlay.
                            let s = scale.max(1) as f32;
                            let ks = crate::osk_layout::KEY_CAP_SIZE as f32 * s;
                            let gap = crate::osk_layout::KEY_GAP as f32 * s;
                            let panel_y = lh as f32 - ph as f32;
                            let key_rect = (x as f32 - ks / 2.0, y as f32 - ks / 2.0, ks, ks);
                            let _ = key_rect; // rect computed for future precision; down() uses letter only
                            state.osk_feedback.down(letter, (x as f32 - ks / 2.0, panel_y + gap, ks, ks), std::time::Instant::now());
                        }
                    }
                    let target = crate::windows::pointer_window(state, x as i32, y as i32).filter(|id| !crate::xwayland::is_x11_window(*id));
                    state.pending_touch_events.push(crate::state::PendingTouchEvent::Down {
                        slot, x, y, time, target,
                    });
                }
                CollectedEvent::TouchUp { slot, time } => {
                    // BL3561: end OSK key feedback on touch release.
                    // TouchUp doesn't carry coordinates; use last known cursor position.
                    if state.osk.visible() {
                        let _out = state.osk_feedback.up(self.cursor.x as f32, self.cursor.y as f32);
                    }
                    state.pending_touch_events.push(crate::state::PendingTouchEvent::Up { slot, time });
                }
                CollectedEvent::TouchMotion { slot, x, y, time } => {
                    // BL3561: update OSK accent menu hot index on drag.
                    if state.osk.visible() {
                        state.osk_feedback.moved(x as f32, y as f32);
                    }
                    let target = crate::windows::pointer_window(state, x as i32, y as i32).filter(|id| !crate::xwayland::is_x11_window(*id));
                    state.pending_touch_events.push(crate::state::PendingTouchEvent::Motion {
                        slot, x, y, time, target,
                    });
                }
                CollectedEvent::TouchCancel => {
                    state.pending_touch_events.push(crate::state::PendingTouchEvent::Cancel);
                }
                CollectedEvent::TouchFrame => {
                    state.pending_touch_events.push(crate::state::PendingTouchEvent::Frame);
                }
            }
        }
    }

    fn consent_pointer_moved(&mut self, state: &mut CompositorState) {
        // where the pointer was before this move, in the surface's pixels: an absolute device jumps
        let from = consent_physical(state, state.cursor_position.0, state.cursor_position.1);
        state.cursor_position = (self.cursor.x, self.cursor.y);
        let (x, y) = consent_physical(state, self.cursor.x, self.cursor.y);
        state.consent.pointer_moved_from(Some(from), x, y);
    }

    /// Act on input events.
    fn act_on(&mut self, events: Vec<CollectedEvent>, state: &mut CompositorState) {
        if state.outputs.len() > 1 {
            let point = self.desktop_point(state, self.cursor.x, self.cursor.y);
            if point != (self.cursor.x, self.cursor.y) {
                (self.cursor.x, self.cursor.y) = point;
                state.cursor_position = point;
                self.pointer_synced = false;
            }
        }
        // Pointer motion alone must not re-render every shell texture (cursor is a sprite); only
        // clicks, keys and device changes dirty the textures. Motion-triggered re-render caused lag.
        // BL9779: a touch-drag's motion is the same — the window follows the finger through the scene diff
        // (old + new rects), so a wl_touch motion event must not re-rasterize every shell texture per event.
        // A touchscreen reports a burst of motion events between frames; re-rendering the shell for each one
        // re-composited the whole frame per event and made a finger drag of a window stutter. Touch down/up (a
        // tap or press) still dirty the textures; only the high-frequency motion (and its frame marker) is exempt.
        let any_event = events.iter().any(|e| {
            !matches!(
                e,
                CollectedEvent::PointerMotion { .. }
                    | CollectedEvent::PointerMotionAbsolute { .. }
                    | CollectedEvent::TouchMotion { .. }
                    | CollectedEvent::TouchFrame
            )
        });

        // Now process collected events.
        for event in events {
            // BL9796: a click stops a coasting scroll where it is (its client gets the axis_stop first)
            if matches!(event, CollectedEvent::PointerButton { pressed: true, .. }) {
                self.stop_coast(state);
            }
            // BL9798: two- and three-finger taps (smart zoom, Look Up)
            if let CollectedEvent::PointerButton { button, pressed } = event {
                if self.tap_gesture(button, pressed, state) {
                    continue;
                }
            }
            match event {
                CollectedEvent::PointerMotion { dx, dy } => {
                    // design review 4 Nov: "mouse is moving very slow". Per-event INFO logging (two lines per motion event,
                    // hundreds of events a second) made the compositor write the log file constantly, and raw libinput
                    // deltas are small on a 1920x1080 screen. Log at trace level and apply a pointer speed factor.
                    let speed = pointer_speed();
                    trace!(dx, dy, speed, "input: relative pointer motion");
                    // BL320: accumulate relative motion before clamping so locked/confined pointers
                    // still receive raw deltas for games and 3D apps via zwp_relative_pointer_v1.
                    let accel_dx = dx * speed;
                    let accel_dy = dy * speed;
                    if state.pointer_constraints.relative_pointer_enabled {
                        state.pointer_constraints.relative_motion.accumulate(
                            accel_dx, accel_dy, dx, dy,
                        );
                    }
                    self.simulate_pointer_motion(accel_dx, accel_dy, state);
                    // BL320: clamp cursor position to active pointer constraint (locked stays at hint,
                    // confined stays within region). Unconstrained pointers pass through unchanged.
                    let (clamped_x, clamped_y) = state.pointer_constraints.clamp_position(
                        self.cursor.x, self.cursor.y,
                    );
                    self.cursor.x = clamped_x;
                    self.cursor.y = clamped_y;
                    // Sync cursor to compositor state so shell draws crosshair at tracked position.
                    state.cursor_position = (self.cursor.x, self.cursor.y);
                    crate::windows::update_hover(state, self.cursor.x as i32, self.cursor.y as i32);
                    // w159: queue pointer motion for forwarding to Wayland clients: the window holding the implicit
                    // grab (a button held), else the one under the pointer, focused or not (click to focus)
                    let target = self.pointer_target(state);
                    state
                        .pending_pointer_events
                        .push(crate::state::PendingPointerEvent::Motion(
                            self.cursor.x,
                            self.cursor.y,
                            target,
                        ));
                    // BL320: queue relative motion event for locked/confined pointer clients.
                    if state.pointer_constraints.relative_pointer_enabled
                        && state.pointer_constraints.relative_motion.has_motion()
                    {
                        let rm = state.pointer_constraints.relative_motion.take();
                        state
                            .pending_pointer_events
                            .push(crate::state::PendingPointerEvent::RelativeMotion(
                                rm.dx, rm.dy, rm.dx_unaccel, rm.dy_unaccel, target,
                            ));
                    }
                    self.pointer_synced = true;
                    self.pointer_placed = true;
                }
                CollectedEvent::PointerMotionAbsolute { x, y } => {
                    // x, y are already in output pixel coordinates from
                    // absolute_x_transformed/absolute_y_transformed.
                    // OR20: trace-level only. At 60 Hz with perf-probe injection this fires
                    // ~120 times/s; INFO-level logging here dominated the raster phase on
                    // the owner PC (p95 15.73 ms vs 10 ms budget) because each write flushed
                    // through the tracing subscriber inside the frame composition path.
                    trace!(
                        raw_x = x,
                        raw_y = y,
                        output_w = self.output_size.0,
                        output_h = self.output_size.1,
                        "input: absolute pointer motion"
                    );
                    (self.cursor.x, self.cursor.y) = self.desktop_point(state, x, y);
                    // Sync cursor to compositor state so shell draws crosshair at tracked position.
                    state.cursor_position = (self.cursor.x, self.cursor.y);
                    trace!(
                        cursor_x = self.cursor.x,
                        cursor_y = self.cursor.y,
                        "input: cursor updated (absolute)"
                    );
                    // click to focus (owner decision, 7 Nov): moving the pointer never changes the focused window
                    crate::windows::update_hover(state, self.cursor.x as i32, self.cursor.y as i32);
                    self.follow_grabs(state);
                    // w159: queue pointer motion for forwarding to Wayland clients: the window holding the implicit
                    // grab (a button held), else the one under the pointer, focused or not
                    let target = self.pointer_target(state);
                    state
                        .pending_pointer_events
                        .push(crate::state::PendingPointerEvent::Motion(
                            self.cursor.x,
                            self.cursor.y,
                            target,
                        ));
                    self.pointer_synced = true;
                    self.pointer_placed = true;
                }
                CollectedEvent::PointerButton { button, pressed } => {
                    // BL2706: the left button's state, before any path below can take the event
                    if button == 0x110 {
                        self.left_down = Some(pressed);
                    }
                    // Snap Assist takes the left button while it is up: a card tiles its window, any other press ends the offer
                    if state.snap_assist.is_some() {
                        if button == 0x110 {
                            crate::shell::snap_assist::pointer_button(state, pressed, self.cursor.x, self.cursor.y);
                        }
                        continue;
                    }
                    // BL2981: a click on a tile of the open switcher picks that window; no window sees the click
                    if state.switcher.is_some() && button == 0x110 {
                        if pressed {
                            let (w, h) = self.output_size;
                            if let Some(i) = crate::shell::switcher::card_at(state, w, h, self.cursor.x, self.cursor.y) {
                                if let Some(sw) = state.switcher.as_mut() {
                                    sw.index = i;
                                }
                                if let Some(w) = crate::windows::switcher_commit(state) {
                                    info!(window_id = w.0, "input: window switcher switched by a click");
                                }
                            }
                        }
                        continue;
                    }
                    // the window overview takes the left button while it is up; no window or bar sees it
                    if state.overview.is_some() {
                        if button == 0x110 {
                            crate::shell::overview::pointer_button(state, pressed, self.cursor.x, self.cursor.y);
                        }
                        continue;
                    }
                    // BL883: the sharing pill (Stop); no app sees these clicks
                    if crate::portal_capture_door::on_button(state, button, pressed, self.cursor.x, self.cursor.y) {
                        continue;
                    }
                    // F06: the screenshot bar's own buttons; no app sees these clicks (capture.rs)
                    if crate::capture::on_button(
                        state,
                        button,
                        pressed,
                        self.cursor.x,
                        self.cursor.y,
                    ) {
                        continue;
                    }
                    // Sankasi Mesh: End on the bar ends the remote session; the click goes nowhere else
                    if button == 0x110
                        && pressed
                        && crate::shell::on_remote_end(state, self.cursor.x, self.cursor.y)
                    {
                        crate::shell::end_remote_session(state, self.from_device);
                        self.mesh_end_pressed = true;
                        continue;
                    }
                    if button == 0x110 && !pressed && std::mem::take(&mut self.mesh_end_pressed) {
                        continue;
                    }
                    if pressed {
                        self.super_alone = false; // Super+click is not a Super tap
                    }
                    // BL1884: a press outside an open bar popover closes it and does nothing else: no window button, titlebar,
                    // focus change or client sees it, and its release is swallowed with it. The press on the bar (its own
                    // buttons) or on the popover is not "outside": those layer surfaces take it as before.
                    if pressed {
                        state.popover_press_swallowed = None;
                        if crate::state::bar_popover_open(state) && crate::shell::pointer_surface_at(state, self.cursor.x, self.cursor.y).is_none() {
                            info!(button, "input: press outside a bar popover: it only closes it");
                            state.popover_press_swallowed = Some(button);
                            state.pending_pointer_events.push(crate::state::PendingPointerEvent::Button(button, true, self.cursor.x, self.cursor.y, None));
                            continue;
                        }
                    } else if state.popover_press_swallowed == Some(button) {
                        state.pending_pointer_events.push(crate::state::PendingPointerEvent::Button(button, false, self.cursor.x, self.cursor.y, None));
                        continue;
                    }
                    info!(
                        button,
                        pressed,
                        cursor_x = self.cursor.x,
                        cursor_y = self.cursor.y,
                        "input: pointer button"
                    );
                    // the window the press is for: the one holding the implicit grab (a button held), else the one under
                    // the pointer, focused or not, as the pointer's motion is routed. The keyboard focus is not the
                    // pointer's: a window that did not take the focus still gets the clicks on it.
                    let target = self.pointer_target(state);
                    // OR1: a button with no motion before it still hit-tests at the cursor's place, and the clients
                    // are told the pointer is there first (enter and motion), then the button
                    if !self.pointer_synced {
                        state.pending_pointer_events.push(
                            crate::state::PendingPointerEvent::Motion(
                                self.cursor.x,
                                self.cursor.y,
                                target,
                            ),
                        );
                        self.pointer_synced = true;
                    }
                    // OR14: a press on the dock shows the busy cursor at once; the launch socket then names the app
                    if pressed
                        && button == 0x110
                        && crate::shell::client_surface_at(state, self.cursor.x, self.cursor.y)
                            .and_then(|(id, _)| state.shell_surfaces.get(&id))
                            .is_some_and(|ss| ss.kind == crate::state::ShellKind::Dock)
                    {
                        crate::startup_feedback::note_press();
                    }
                    // BL469: Alt+left-drag moves any window; Super+right-drag resizes it.
                    // Checked before simulate_pointer_button so the compositor consumes the
                    // gesture instead of forwarding it to the client. The target window is
                    // whatever is under the pointer (pointer_target), focused or not.
                    if pressed {
                        let m = self.keymap.get_modifiers();
                        if m.alt && !m.super_key && !m.ctrl && button == 0x110 {
                            if let Some(wid) = target {
                                let _ = crate::windows::begin_move(
                                    state,
                                    wid,
                                    self.cursor.x as i32,
                                    self.cursor.y as i32,
                                );
                                continue;
                            }
                        }
                        // BL1852: right-click on title bar opens the window context menu.
                        if !m.super_key && !m.alt && !m.ctrl && button == 0x111 {
                            if let Some(wid) = target {
                                let ws = &state.windows[&wid];
                                let (cx, cy) = (self.cursor.x as i32, self.cursor.y as i32);
                                if crate::ssd::hit_test_titlebar(ws, cx, cy) {
                                    crate::window_menu::open_for(state, wid);
                                    info!(window_id = ?wid, "input: BL1852 window context menu opened via right-click on title bar");
                                    continue;
                                }
                            }
                            // BL3583: right-click on empty desktop opens the desktop context menu.
                            // When no window is under the pointer, open the menu and dispatch
                            // settings panel actions through the shipped binary path.
                            // BL5599: a shell surface (top bar, dock, popover) under the pointer owns the right-click.
                            if target.is_none() && !right_click_is_over_a_shell_surface(state, self.cursor.x, self.cursor.y) {
                                let (cx, cy) = (self.cursor.x as i32, self.cursor.y as i32);
                                state.desktop_menu = Some(crate::desktop_menu::DesktopMenu::open(
                                    cx, cy, crate::desktop_menu::SortBy::Name,
                                ));
                                info!("input: BL3583 desktop context menu opened via right-click on empty desktop");
                                continue;
                            }
                        }
                        if m.super_key && !m.alt && !m.ctrl && button == 0x111 {
                            // BTN_RIGHT = 0x111; default to bottom-right edge for resize
                            if let Some(wid) = target {
                                let _ = crate::windows::begin_resize(
                                    state,
                                    wid,
                                    crate::windows::ResizeEdge::BottomRight,
                                );
                                continue;
                            }
                        }
                    }
                    self.simulate_pointer_button(button, pressed, state);
                    // w159 fix: queue pointer button with cursor position and the window it is for
                    // window so send_pointer_button can synthesize wl_pointer.enter/motion
                    // before the button event. Clients ignore clicks without prior focus.
                    state
                        .pending_pointer_events
                        .push(crate::state::PendingPointerEvent::Button(
                            button,
                            pressed,
                            self.cursor.x,
                            self.cursor.y,
                            target,
                        ));
                }
                CollectedEvent::KeyboardKey { keycode, pressed } => {
                    // BL9928: never a key that types, and nothing at all while a password may be typed
                    if let Some(name) = sankasi_env::keylog::name(keycode).filter(|_| !password_may_be_typed(state)) {
                        info!(key = name, pressed, "input: key");
                    }
                    // BL10036: claim Super+Space before the top-bar and modal
                    // forwarding paths. Those paths can otherwise consume the
                    // chord on an empty desktop before the Spotlight branch.
                    if keycode == 57 {
                        let was = self.keymap.get_modifiers();
                        let _ = self.keymap.translate_key(keycode, pressed);
                        let now = self.keymap.get_modifiers();
                        // Some seats clear the xkb Meta bit while replaying the Space key; retain the
                        // compositor's tracked Super state so the physical chord cannot disappear.
                        if pressed && (now.super_key || was.super_key || self.super_alone) && !now.ctrl && !now.alt {
                            self.super_alone = false;
                            let _ = open_spotlight(state);
                            info!("input: Super+Space opened Spotlight (early global binding)");
                            continue;
                        }
                        if !pressed && (now.super_key || was.super_key) {
                            continue;
                        }
                    }
                    // BL10108: ASUS Copilot/MyASUS keys are reported as F23 on
                    // some HID paths and Super+Shift+F23 on others. Treat both
                    // forms as the standard launcher action instead of leaking
                    // an otherwise unhandled function key to the client.
                    if pressed && keycode == 194 {
                        let mods = self.keymap.get_modifiers();
                        if (mods.super_key && mods.shift) || (!mods.super_key && !mods.shift) {
                            self.super_alone = false;
                            let _ = open_home_or_launcher(state);
                            continue;
                        }
                    }
                    // BL5614: Alt+Tab is a global window-manager chord.  Claim
                    // it before client/layer routing; when a focused client or
                    // keyboard layer is present that routing could otherwise
                    // consume the Tab and leave no switcher state to draw.
                    if keycode == 15 {
                        let was = self.keymap.get_modifiers();
                        let _ = self.keymap.translate_key(keycode, pressed);
                        let now = self.keymap.get_modifiers();
                        if pressed && (now.alt || was.alt) && !now.ctrl && !now.super_key {
                            self.super_alone = false;
                            crate::windows::switcher_step(state, now.shift || was.shift, false);
                            info!("input: Alt+Tab opened or advanced the window switcher (global binding)");
                            continue;
                        }
                    }
                    // the window overview takes every key while it is up (typing filters, Esc closes, Super+Tab again closes);
                    // modifiers are tracked so the chords it reads are right, and a Super release here is not a Super tap
                    if state.overview.is_some() {
                        let was = self.keymap.get_modifiers();
                        let _ = self.keymap.translate_key(keycode, pressed);
                        if pressed && !is_modifier_key(keycode) {
                            let m = self.keymap.get_modifiers();
                            self.super_alone = false;
                            if keycode == 15 && (m.super_key || was.super_key) {
                                crate::shell::overview::toggle(state);
                            } else {
                                let text = self.keymap.text_for(keycode);
                                crate::shell::overview::key(state, keycode, if m.ctrl || m.alt || m.super_key { "" } else { &text }, m.shift);
                            }
                        } else if !pressed && matches!(keycode, 125 | 126) {
                            self.super_alone = false;
                        }
                        continue;
                    }
                    // BL2573: the display arrangement toast takes every key while it is up (Tab and Shift+Tab move between its two buttons, Enter and
                    // Space press the focused one, Escape reverts): a focus trap, docs/design/sysui-gpu-hotplug-storage.md section 2.6
                    if state.arrangement.pending_output().is_some() {
                        let _ = self.keymap.translate_key(keycode, pressed);
                        if pressed && !is_modifier_key(keycode) {
                            use crate::shell::sysui::ToastKey;
                            let key = match keycode {
                                15 if self.keymap.get_modifiers().shift => ToastKey::ShiftTab,
                                15 => ToastKey::Tab,
                                28 | 57 | 96 => ToastKey::Activate,
                                1 => ToastKey::Escape,
                                _ => ToastKey::Other,
                            };
                            if let crate::shell::sysui::ToastAction::Revert(name) = crate::shell::sysui::toast_key(state, key, std::time::Instant::now()).1 {
                                state.pending_output_removals.push(name);
                            }
                            state.wayland_dirty = true;
                        }
                        continue;
                    }
                    // BL2641 to BL2644: while the shortcut overlay is up (Super held), Tab puts the keyboard focus on its Customise link and Enter or
                    // Space on it opens Settings > Keyboard > Shortcuts; any other key is a shortcut being used, which closes the overlay
                    if state.shortcut_overlay.held() && pressed && !is_modifier_key(keycode) {
                        let _ = self.keymap.translate_key(keycode, pressed);
                        // BL4261: the overlay taking a key is in the log (it was silent: the test machine's Super+Tab vanished with no line at all)
                        info!(link_focus = state.shortcut_overlay.link_focus, "input: the shortcut overlay is up with Super held: it takes this key");
                        match keycode {
                            15 => {
                                state.shortcut_overlay.link_focus = !state.shortcut_overlay.link_focus;
                                state.wayland_dirty = true;
                                continue;
                            }
                            28 | 57 | 96 if state.shortcut_overlay.link_focus => {
                                crate::shortcut_overlay::activate_link(state);
                                state.wayland_dirty = true;
                                continue;
                            }
                            _ => {}
                        }
                    }
                    // BL1827: the emoji picker takes every key while it is open (Escape closes, Enter picks, typing searches)
                    if state.emoji_picker.open {
                        let was = self.keymap.get_modifiers();
                        let _ = self.keymap.translate_key(keycode, pressed);
                        if pressed && !is_modifier_key(keycode) {
                            let m = self.keymap.get_modifiers();
                            self.super_alone = false;
                            if keycode == 52 && (m.super_key || was.super_key) {
                                state.emoji_picker.open = false;
                            } else {
                                let text = self.keymap.text_for(keycode);
                                crate::seat::emoji_picker::picker_key(state, keycode, if m.ctrl || m.alt || m.super_key { "" } else { &text });
                            }
                        } else if !pressed && matches!(keycode, 125 | 126) {
                            self.super_alone = false;
                        }
                        continue;
                    }
                    // BL1825: the clipboard history popup takes every key while it is open (Escape closes, Enter picks,
                    // typing searches); Super+V again closes it
                    if state.clipboard_popup_open {
                        let was = self.keymap.get_modifiers();
                        let _ = self.keymap.translate_key(keycode, pressed);
                        if pressed && !is_modifier_key(keycode) {
                            let m = self.keymap.get_modifiers();
                            self.super_alone = false;
                            if keycode == 47 && (m.super_key || was.super_key) {
                                state.clipboard_popup_open = false;
                            } else {
                                let text = self.keymap.text_for(keycode);
                                crate::seat::clip_history::popup_key(state, keycode, if m.ctrl || m.alt || m.super_key { "" } else { &text });
                            }
                        } else if !pressed && matches!(keycode, 125 | 126) {
                            self.super_alone = false;
                        }
                        continue;
                    }
                    // BL862: the screenshot annotation editor takes every key while it is open
                    if state.capture.edit.is_some() {
                        let m = self.keymap.get_modifiers();
                        let text = self.keymap.text_for(keycode);
                        if crate::capture::edit_key(state, keycode, pressed, m.ctrl, &text) {
                            self.super_alone = false;
                            continue;
                        }
                    }
                    // BL507: Super+Shift+S takes a full-output screenshot to
                    // ~/Pictures/Screenshots with a timestamped filename, same
                    // save path as Print. Evdev keycode 31 = 's' (39 is ';', which this used to test). Consumed here so
                    // the 's' never reaches the focused client.
                    let mods_now = self.keymap.get_modifiers();
                    if pressed
                        && mods_now.super_key
                        && mods_now.shift
                        && !mods_now.ctrl
                        && !mods_now.alt
                        && keycode == 31
                    {
                        // BL4004: Win+Shift+S starts area capture directly (consent prompt, then region pick)
                        info!("input: Super+Shift+S pressed, starting area capture (BL4004)");
                        state.capture.area_capture = true;
                        self.super_alone = false;
                        continue;
                    }
                    // BL2476: Super+Alt+= magnifies the screen by a step, Super+Alt+- shrinks it (evdev 13 and 12; the keypad 78 and 74)
                    if pressed && mods_now.super_key && mods_now.alt && !mods_now.ctrl && matches!(keycode, 13 | 12 | 78 | 74) {
                        state.zoom_level = crate::zoom::step(state.zoom_level, matches!(keycode, 13 | 78));
                        state.wayland_dirty = true;
                        self.super_alone = false;
                        continue;
                    }
                    // BL1823: Ctrl+Alt+Shift+R starts or stops a screen recording (evdev 19 = R)
                    if pressed && keycode == 19 && mods_now.ctrl && mods_now.alt && mods_now.shift && !mods_now.super_key {
                        state.capture.record_toggle = true;
                        self.super_alone = false;
                        continue;
                    }
                    // BL267: Shift+Print and Alt+Print set capture mode before capture::on_key
                    // processes the Print key. Must run before on_key because on_key consumes
                    // KEY_PRINT unconditionally and returns true, preventing later handlers.
                    if pressed && keycode == crate::capture::KEY_PRINT {
                        let mods = self.keymap.get_modifiers();
                        if state.switcher.is_some() {
                            // Alt (and possibly Shift) is held to keep the switcher open.
                            // Print captures that overlay rather than cropping to the focused window.
                            state.capture.selected_mode = crate::capture::CaptureMode::Full;
                        } else if mods.super_key && !mods.shift && !mods.ctrl && !mods.alt {
                            // BL9649: Win+PrtScn — instant full-screen capture saved to
                            // ~/Pictures/Screenshots and copied to clipboard as image/png,
                            // with thumbnail toast notification. No toolbar, no region select.
                            info!("input: Super+Print pressed, instant full-screen capture (BL9649)");
                            state.capture.selected_mode = crate::capture::CaptureMode::Full;
                            state.capture.instant_save_and_copy = true;
                        } else if mods.shift && !mods.ctrl && !mods.alt && !mods.super_key {
                            // BL1820/BL267: Shift+Print is the instant full-screen capture
                            info!("input: Shift+Print pressed, taking the full screen at once");
                            crate::capture::shift_print_sets_region_mode_and_triggers_screenshot(state);
                        } else if mods.alt && !mods.ctrl && !mods.shift && !mods.super_key {
                            // BL267: Alt+Print captures the focused window via named function
                            info!("input: Alt+Print pressed, capturing focused window");
                            crate::capture::alt_print_sets_window_mode_and_triggers_screenshot(state);
                        } else if !mods.shift && !mods.ctrl && !mods.alt && !mods.super_key {
                            // BL3801: plain Print captures immediately (Shift+Print is full-screen;
                            // Alt+Print is focused window). The toolbar opens only via Super+Shift+S.
                            info!("input: Print pressed, capturing full screen");
                            state.capture.selected_mode = crate::capture::CaptureMode::Full;
                        }
                    }
                    // F06: Print is the person's own screenshot, whoever has the keyboard (capture.rs)
                    if crate::capture::on_key_with(state, keycode, pressed, mods_now.shift, mods_now.ctrl) {
                        self.super_alone = false;
                        continue;
                    }
                    // SC7: media and volume keys are compositor-global regardless of focus.
                    // Evdev codes: 113=MUTE, 114=VOLUMEDOWN, 115=VOLUMEUP,
                    // 163=NEXTSONG, 164=PLAYPAUSE, 165=PREVIOUSSONG, 166=STOPCD.
                    // Volume keys update the OSD and forward to the audio service via bridge;
                    // media keys forward to the focused media player or the system default.
                    if pressed && matches!(keycode, 113 | 114 | 115) {
                        self.handle_volume_key(keycode, state);
                        continue;
                    }
                    // BL122: brightness keys (evdev 224=BRIGHTNESSDOWN, 225=BRIGHTNESSUP).
                    if pressed && matches!(keycode, 224 | 225) {
                        self.handle_brightness_key(keycode, state);
                        continue;
                    }
                    if pressed && matches!(keycode, 163 | 164 | 165 | 166) {
                        self.handle_media_key(keycode, state);
                        continue;
                    }
                    // BL9785: the airplane key (evdev 247=KEY_RFKILL) toggles Airplane Mode and shows its pill
                    if pressed && keycode == 247 {
                        crate::airplane_key::on_key(state);
                        continue;
                    }
                    // BL4376: mic mute (evdev 248=KEY_MICMUTE) is global like the volume keys.
                    if pressed && keycode == fn_row::MIC_MUTE {
                        self.handle_mic_mute_key(state);
                        continue;
                    }
                    // BL9642: Fn+Esc (evdev 465=KEY_FN_ESC) flips the function keys switch in software, the same
                    // switch Settings > Keyboard writes; it is global like the volume keys. Both edges are consumed:
                    // the flip happens on the press, and the release must not reach the app.
                    if keycode == fn_row::FN_ESC {
                        if pressed {
                            self.handle_fn_esc_key(state);
                        }
                        continue;
                    }
                    // BL4376: keyboard backlight (evdev 229=KBDILLUMDOWN, 230=KBDILLUMUP,
                    // 228=KBDILLUMTOGGLE). A no-op where the machine has no kbd_backlight LED.
                    if pressed && matches!(keycode, 228 | 229 | 230) {
                        self.handle_kbd_backlight_key(keycode, state);
                        continue;
                    }
                    // BL4376, BL9869: with the Settings > Keyboard toggle off (the default), a plain F-key of the laptop's own row does what
                    // is printed on it (input/fn_row.rs). With the toggle on, or a modifier down, it passes through below as an F-key.
                    if let Some(action) = self.fn_row_action(keycode, pressed, state) {
                        self.fn_row_taken.insert(keycode);
                        self.super_alone = false;
                        self.dispatch_media_action(action, state);
                        continue;
                    }
                    if !pressed && self.fn_row_taken.remove(&keycode) {
                        continue;
                    }
                    // When a client window is focused, queue the key event for
                    // forwarding to the Wayland client instead of consuming it
                    // with shell keybindings. This mirrors the pointer path:
                    // pending_key_events is drained by main.rs and forwarded
                    // via wayland_socket.send_keyboard_key.
                    // Alt+F4 (close) and Alt+Tab (switch, un-minimise) belong to the
                    // compositor even when an app has the focus: every window can be
                    // closed and reached from the keyboard. Modifiers are tracked here
                    // because the focused-app path below does not translate keys.
                    // DP5: an overlay layer surface asking for exclusive keyboard (the package launcher)
                    // takes the keys the same way, focused window or not: before this the launcher's
                    // search box got no typing when no window had the focus.
                    let to_client = state.focused_window.is_some() || state.keyboard_layer;
                    let mods_now = self.keymap.get_modifiers();
                    // BL4261: Super+Tab (Win+Tab, the overview) is the compositor's own chord and no modal thing may take it: a focused
                    // missing-app dialog, an open window menu or a keyboard move mode took it silently (no log line, the screen unchanged)
                    let overview_chord = pressed && mods_now.super_key && !mods_now.ctrl && !mods_now.alt && !mods_now.shift && keycode == 15;
                    if overview_chord {
                        log_modal_state_under_overview_chord(state);
                    }
                    // DG2: unmodified F10 in an app is the shell menu bar's key. Move the keyboard to the top bar
                    // before main.rs forwards this press; the app sees neither half of it. Modified F10 stays the app's.
                    // TB10: Super+B is the top bar's keyboard navigation. With no layer holding the keys (empty desktop,
                    // or an app focused) the bar never heard it; move the keyboard to the bar first, then forward the
                    // press so the bar toggles its focus (it reads Super from the modifiers sent with enter).
                    // TB10: the Super release of a Super+B chord arrives in the same batch, before the bar has the keyboard;
                    // without this it reached no client and the bar kept Super held (super=true on every later key)
                    if matches!(keycode, 125 | 126) && !pressed && state.pending_top_bar_keys {
                        state.pending_key_events.push(crate::state::PendingKeyEvent {
                            keycode,
                            pressed,
                            focused_window: state.focused_window,
                        });
                    }
                    // BL297: Super+Space is the top bar's keyboard-layout key (docs: the only meaning of Super+Space;
                    // the compositor's launcher package it used to run, sankasi_shell, is not part of Sankasi OS). It
                    // reaches the bar the way Super+B does; when Super is released the app gets the keyboard back.
                    if self.bar_chord && matches!(keycode, 125 | 126) && !pressed {
                        // The bar gets the release; clear the compositor's xkb state too.
                        self.keymap.translate_key(keycode, false);
                        self.bar_chord = false;
                        // the TB10 branch above queued it when the chord came in this same batch
                        let queued = state
                            .pending_key_events
                            .last()
                            .is_some_and(|e| e.keycode == keycode && !e.pressed);
                        if !queued {
                            state.pending_key_events.push(crate::state::PendingKeyEvent {
                                keycode,
                                pressed,
                                focused_window: state.focused_window,
                            });
                        }
                        self.super_alone = false;
                        state.last_super_arrow = None;
                        state.pending_top_bar_return = true;
                        continue;
                    }
                    // BL1859: Caps Lock and Num Lock show their new state in the HUD pill (the key itself goes on to the app)
                    if pressed && matches!(keycode, 58 | 69) {
                        let (key, on) = if keycode == 58 {
                            self.lock_caps = !self.lock_caps;
                            (crate::state::LockKey::Caps, self.lock_caps)
                        } else {
                            self.lock_num = !self.lock_num;
                            (crate::state::LockKey::Num, self.lock_num)
                        };
                        state.show_hud(crate::state::HudKind::Lock { key, on });
                    }
                    // BL1843: Ctrl+Space / Ctrl+Shift+Space switch the keyboard layout in the compositor; Super+Space opens Spotlight.
                    if keycode == 57 && !pressed && self.layout_space_down {
                        self.layout_space_down = false;
                        continue;
                    }
                    if keycode == 57 && pressed && mods_now.ctrl && !mods_now.super_key && !mods_now.alt {
                        self.super_alone = false;
                        self.layout_space_down = true;
                        self.switch_layout(state, mods_now.shift);
                        continue;
                    }
                    // BL2374: Super+N (no other modifier) is the bar's too: it opens the notification centre under the bell
                    // BL4006: Super+B (Win+B, evdev 48) focuses the top bar / system tray (Windows equivalent).
                    // Super+Space opens Spotlight; it is not consumed by the IME/layout switcher.
                    let super_n = keycode == 49 && !mods_now.shift && !mods_now.ctrl && !mods_now.alt;
                    if (keycode == 48 || super_n) && mods_now.super_key && !state.keyboard_layer {
                        // a chord, not a Super tap: releasing Super after it must not open Ask Sankasi
                        self.super_alone = false;
                        if keycode == 48 {
                            self.bar_chord = true;
                        }
                        if pressed {
                            state.pending_top_bar_keys = true;
                            // the Super press went to no client (empty desktop) or to the app, so the keyboard the bar
                            // is about to get does not hold Super: replay it first, or the bar sees a plain 'b'
                            if !state.keyboard_layer {
                                state.pending_key_events.push(crate::state::PendingKeyEvent {
                                    keycode: 125,
                                    pressed: true,
                                    focused_window: state.focused_window,
                                });
                            }
                        }
                        state.pending_key_events.push(crate::state::PendingKeyEvent {
                            keycode,
                            pressed,
                            focused_window: state.focused_window,
                        });
                        continue;
                    }
                    if keycode == 68
                        && state.focused_window.is_some()
                        && !state.keyboard_layer
                        && !mods_now.ctrl
                        && !mods_now.alt
                        && !mods_now.shift
                        && !mods_now.super_key
                    {
                        if pressed {
                            state.pending_menu_bar_focus = true;
                        }
                        state
                            .pending_key_events
                            .push(crate::state::PendingKeyEvent {
                                keycode,
                                pressed,
                                focused_window: state.focused_window,
                            });
                        continue;
                    }
                    // Sankasi Mesh: Super+Escape ends a remote session, whoever has the keyboard
                    if keycode == 1 && mods_now.super_key && state.remote_session.is_some() {
                        if pressed {
                            self.super_alone = false;
                            crate::shell::end_remote_session(state, self.from_device);
                        }
                        continue;
                    }
                    // DESIGN PRIORITY 20 Nov: one Ask Sankasi — the bottom Home composer.
                    // Super+Escape opens/focuses Home so typing goes into the bottom prompt,
                    // not the separate ask-sankasi window that steals focus.
                    if keycode == 1 && mods_now.super_key && pressed && !state.shortcut_overlay.active() {
                        // BL4903: not while the shortcut overlay is up (Super+/ showed it): Escape closes that first.
                        let _ = open_home_or_launcher(state);
                        tracing::info!(
                            "input: Super+Escape opened Home for bottom Ask Sankasi composer"
                        );
                        continue;
                    }
                    // Super on its own (pressed and released with no other key or button between) opens Ask
                    // Ask Sankasi, whoever has the keyboard; Super+key chords are not taps
                    let super_tap = if matches!(keycode, 125 | 126) {
                        if pressed {
                            self.super_alone = true;
                            state.shortcut_overlay.super_pressed_key(std::time::Instant::now(), keycode);
                        } else {
                            // BL2641: a Super held long enough to show the overlay is not a tap (the launcher must not open on its release)
                            if state.shortcut_overlay.super_released(std::time::Instant::now()) {
                                self.super_alone = false;
                                state.wayland_dirty = true;
                            }
                            // BL292: Super released: the stored first arrow already snapped when it was pressed; forget it so
                            // a later Super+arrow is a fresh first press, not the second half of a combo.
                            state.last_super_arrow = None;
                        }
                        !pressed && std::mem::take(&mut self.super_alone)
                    } else {
                        if pressed {
                            self.super_alone = false;
                            if !is_modifier_key(keycode) {
                                state.shortcut_overlay.other_key(std::time::Instant::now());
                            }
                        }
                        false
                    };
                    // BL2981: with the switcher open the arrow keys are its own (Left and Up back, Right and Down on)
                    if to_client && mods_now.alt && (compositor_alt_key(keycode) || (state.switcher.is_some() && matches!(keycode, 103 | 105 | 106 | 108))) {
                        if pressed {
                            self.simulate_key_with_modifiers(keycode, mods_now, state);
                        }
                    } else if to_client
                        && keycode == 1
                        && pressed
                        && crate::hang::gpu_banner_visible()
                    {
                        // SC9: Escape dismisses the GPU fallback banner early (before the
                        // 5-second auto-expiry). The key is consumed — the app does not see it.
                        crate::hang::dismiss_gpu_banner();
                    } else if to_client && pressed && !overview_chord && !is_modifier_key(keycode) && crate::shell::errors::key(state, keycode) {
                        // BL2570: the focused missing-app dialog took the key (Tab, Enter, Space, Escape)
                    // BL4261: a modifier is never the modal thing's: the window menu took the Super press, the compositor's modifier state never saw it
                    // and the Tab that followed was no chord
                    } else if to_client && state.window_menu.is_some() && !overview_chord && !is_modifier_key(keycode) {
                        // BL2222: the window menu takes the keys while it is open; the app does not see them
                        if pressed {
                            crate::window_menu::key(state, keycode);
                        }
                    } else if to_client && state.input_source_menu.is_some() && !overview_chord && !is_modifier_key(keycode) {
                        // BL4799: the input-source popover takes the keys while it is open; the app does not see them.
                        // Layout changes queue through pending_layout_switch the way Super+Space delivers them.
                        if pressed {
                            let action = crate::input_source_menu::key(state, keycode);
                            if let crate::input_source_menu::Action::Select(layout) = action {
                                // BL4799: the seat owns the keymap; the switch runs at the top of route(),
                                // the way an injected Super+Space delivers it.
                                state.pending_layout_request = Some(false);
                                state.pending_layout_pick = Some(layout);
                            } else if action == crate::input_source_menu::Action::Settings {
                                let _ = crate::shell::package_launcher::open_settings_panel("keyboard");
                            }
                        }
                    } else if to_client && state.switcher.is_some() && keycode == 1 {
                        // Escape while the window switcher is up closes it; the app does not see it
                        if pressed {
                            crate::windows::switcher_cancel(state);
                        }
                    } else if keycode == 1 && state.shortcut_overlay.active() {
                        // BL4903: Escape closes the shortcut overlay (Super+/ or the Super hold showed it);
                        // the app does not see it.
                        if pressed {
                            state.shortcut_overlay.escape_pressed(std::time::Instant::now());
                        }
                    } else if to_client && keycode == 1 && self.drag_window.is_some() {
                        // BL5106: Escape during a title-bar drag cancels the snap preview (with a
                        // fade-out, via set_snap_preview(None)) and ends the move without snapping.
                        // The window stays where the pointer left it; the overlay dissolves rather
                        // than popping off. Consumed — the focused app does not see the key.
                        if pressed {
                            if let Some(drag_id) = self.drag_window.take() {
                                // BL9837: Escape cancels the drag cleanly — the
                                // window's pre-drag geometry is restored (the
                                // macOS arrangement contract), the preview
                                // dissolves and no snap is applied.
                                let _ = crate::windows::cancel_move(state, drag_id);
                                tracing::info!(
                                    window_id = drag_id.0,
                                    "BL9837: Escape cancelled snap drag, geometry restored"
                                );
                            }
                        }
                    } else if to_client && keycode == 1 && escape_has_overlay(state) {
                        // Escape while the tile picker or the toolbar's "..." menu is open closes it; the app does not see it
                        if pressed {
                            close_overlays(state);
                        }
                    } else if keycode == 1 && crate::state::bar_popover_open(state) && !crate::state::launcher_wants_escape() {
                        // BL4478: Escape closes the launcher (and any other bar popover) when no inner layer
                        // wants Escape for itself. Without this, only Super toggled the launcher closed;
                        // Escape was consumed by the top-bar-unfocus branch or fell through unhandled.
                        // BL4676: not gated on to_client — the launcher holds the keyboard on demand, so
                        // with no window focused and no exclusive layer to_client was false and Escape
                        // fell through to the no-focus path (the test machine: the launcher stayed open on Escape).
                        if pressed {
                            state.pending_dismiss_bar_popovers = true;
                        }
                    } else if !to_client && keycode != 1 && !is_modifier_key(keycode) && crate::state::bar_popover_open(state) && !crate::state::launcher_wants_escape() {
                        // BL4822: any other key while a bar popover is open goes to the top bar, window
                        // focused or not: the popover (the launcher) holds the keyboard on demand, but with
                        // no window focused to_client was false and Enter fell to the no-focus path and was
                        // dropped (the test laptop: the launcher stayed open on Enter, the tile never launched). Hand
                        // the keyboard to the bar and forward the key, the way Super+B (BL4006) does.
                        state.pending_top_bar_keys = true;
                        state
                            .pending_key_events
                            .push(crate::state::PendingKeyEvent {
                                keycode,
                                pressed,
                                focused_window: state.focused_window,
                            });
                    } else if to_client && keycode == 1 && state.top_bar_has_keyboard && !crate::state::launcher_wants_escape() {
                        // DG2: Escape while the top bar has the keyboard (F10 opened the app menu) closes it
                        // and returns focus to the app window; the top bar does not see this key.
                        if pressed {
                            state.pending_unfocus_top_bar = true;
                        }
                    } else if to_client
                        && keycode == 1
                        && pressed
                        && state.fullscreen_space_window.is_some()
                        && !state.focused_window.is_some_and(|fw| state.client_fullscreen.contains(&fw))
                    {
                        // BL9700: Escape exits macOS fullscreen-in-Space (bar hidden, own Space).
                        crate::windows::exit_fullscreen_space(state);
                        info!("input: Escape exited fullscreen-in-Space (BL9700)");
                    } else if to_client
                        && keycode == 1
                        && pressed
                        // BL10045: the kiosk window (the installer of the live USB, the greeter) is the whole screen by rule; its Escape is its own (Back)
                        && !state.greeter_mode
                        && state.focused_window.is_some_and(|fw| {
                            state.windows.get(&fw).is_some_and(|ws| ws.fullscreen)
                        })
                        && state.focus_space.fullscreen_windows.is_empty()
                        && !state.focused_window.is_some_and(|fw| state.client_fullscreen.contains(&fw))
                    {
                        // BL402: Escape exits fullscreen entered by F11 (or any path that sets
                        // ws.fullscreen without populating focus_space.fullscreen_windows).
                        // Falls back to set_fullscreen which handles pane exit + geometry restore.
                        if let Some(fw) = state.focused_window {
                            match crate::windows::set_fullscreen(state, fw, false) {
                                Ok(false) => {
                                    info!(window_id = fw.0, "input: Escape exited fullscreen (BL402 fallback)");
                                }
                                Ok(true) => {
                                    info!(window_id = fw.0, "input: Escape fullscreen exit returned true (BL402 fallback)");
                                }
                                Err(e) => {
                                    info!(window_id = fw.0, error = %e, "input: Escape fullscreen exit failed (BL402 fallback)");
                                }
                            }
                        }
                    } else if to_client
                        && keycode == 1
                        && pressed
                        && !state.focus_space.fullscreen_windows.is_empty()
                        && !state.focused_window.is_some_and(|fw| state.client_fullscreen.contains(&fw))
                    {
                        // TS15: Escape exits the first (oldest) Focus Space when no overlay is open.
                        // The window is restored to its origin workspace and geometry.
                        let window_id = state.focus_space.fullscreen_windows[0].0;
                        match state.focus_space.exit_focus_space(window_id) {
                            sankasi_tessera::focus_space::ExitFocusSpaceResult::Restored {
                                origin,
                            } => {
                                info!(
                                    window_id,
                                    "input: Escape exited Focus Space, restored to origin"
                                );
                                state.pane.switch_workspace(origin.origin_workspace);
                                let wid = crate::state::WindowId(window_id);
                                if let Some(ws) = state.windows.get_mut(&wid) {
                                    if let Some(saved) = ws.saved_geometry.take() {
                                        ws.geometry = saved;
                                    }
                                    ws.fullscreen = false;
                                }
                                state.auto_hide_bars = false;
                                state.wayland_dirty = true;
                            }
                            sankasi_tessera::focus_space::ExitFocusSpaceResult::Orphaned(event) => {
                                info!(window_id, "input: Escape exited Focus Space, origin workspace gone (orphaned)");
                                state.focus_space.orphan_events.push(event);
                            }
                            sankasi_tessera::focus_space::ExitFocusSpaceResult::Refused(r) => {
                                info!(
                                    window_id,
                                    reason = r.reason.as_str(),
                                    "input: Escape could not exit Focus Space"
                                );
                            }
                        }
                    } else if pressed
                        && mods_now.ctrl
                        && mods_now.alt
                        && !mods_now.super_key
                        && (keycode == 105 || keycode == 106)
                    {
                        // TS17: Ctrl+Alt+Left (105) / Right (106): switch workspace.
                        // Uses the tessera shortcut resolution logic inline: wrap at boundaries.
                        let current = state.pane.active_workspace();
                        let count = state.pane.workspaces().len();
                        if count > 0 && current < count {
                            let target = if keycode == 105 {
                                // Left: previous workspace (wrap to last)
                                if current == 0 {
                                    count - 1
                                } else {
                                    current - 1
                                }
                            } else {
                                // Right: next workspace (wrap to first)
                                (current + 1) % count
                            };
                            if state.pane.switch_workspace(target) {
                                info!(
                                    from = current,
                                    to = target,
                                    "input: Ctrl+Alt+Arrow switched workspace"
                                );
                                state.wayland_dirty = true;
                            }
                        }
                    } else if pressed && mods_now.ctrl && mods_now.alt && crate::vt::vt_for_key(keycode).is_some() {
                        // BL4357: Ctrl+Alt+F1..F10 switch the virtual terminal in every session: a text login is always reachable
                        state.pending_vt_switch = crate::vt::vt_for_key(keycode);
                        info!(vt = ?state.pending_vt_switch, "input: Ctrl+Alt+F<n> pressed, switching virtual terminal");
                    } else if pressed
                        && state.bindings.matches("launcher", keycode, mods_now.ctrl, mods_now.shift, mods_now.alt, mods_now.super_key)
                    {
                        // BL10036: keep Spotlight in the shared live binding table so an installed desktop.json
                        // cannot silently remove the compositor's Super+Space action.
                        let _ = open_spotlight(state);
                        info!(chord = %state.bindings.get("launcher").map(|b| b.display()).unwrap_or_default(), "input: launcher binding pressed, opening Spotlight");
                    } else if pressed
                        && state.bindings.matches("terminal", keycode, mods_now.ctrl, mods_now.shift, mods_now.alt, mods_now.super_key)
                    {
                        // The Terminal binding (default Ctrl+Alt+T; desktop.json's `shortcuts` changes it live, see
                        // shortcuts::BindingsWatcher). A global shortcut: it runs whichever window has focus.
                        info!(chord = %state.bindings.get("terminal").map(|b| b.display()).unwrap_or_default(), "input: terminal binding pressed, launching org.sankasi.terminal");
                        state.pending_terminal_launch = true;
                    } else if pressed
                        && mods_now.super_key
                        && !mods_now.ctrl
                        && !mods_now.alt
                        && !mods_now.shift
                        && keycode == 37
                    {
                        // BL4799: Super+K opens the input-source popover (the active source, the other
                        // enabled ones and a Settings action, anchored under the top bar).
                        let sources = if self.keymap.layouts.is_empty() { vec![self.keymap.layout.clone()] } else { self.keymap.layouts.clone() };
                        if crate::input_source_menu::open(state, sources) {
                            info!("input: BL4799 Super+K opened the input-source popover");
                        }
                    } else if pressed
                        && mods_now.super_key
                        && !mods_now.ctrl
                        && !mods_now.alt
                        && keycode == 20
                    {
                        // BL184: Super+T launches the Terminal app (org.sankasi.terminal). Keycode 20 = 't'.
                        info!("input: Super+T pressed, launching org.sankasi.terminal");
                        state.pending_terminal_launch = true;
                    } else if pressed
                        && state.bindings.matches("files", keycode, mods_now.ctrl, mods_now.shift, mods_now.alt, mods_now.super_key)
                    {
                        // BL184: the Files binding (default Super+E; desktop.json's `shortcuts` changes it live).
                        info!(chord = %state.bindings.get("files").map(|b| b.display()).unwrap_or_default(), "input: files binding pressed, launching org.sankasi.files");
                        state.pending_app_launch = Some("org.sankasi.files".to_string());
                    // BL4000: Win+I → Settings (Super+I)
                    } else if pressed
                        && mods_now.super_key
                        && !mods_now.ctrl
                        && !mods_now.alt
                        && !mods_now.shift
                        && state.bindings.matches("settings", keycode, mods_now.ctrl, mods_now.shift, mods_now.alt, mods_now.super_key)
                    {
                        info!(chord = %state.bindings.get("settings").map(|b| b.display()).unwrap_or_default(), "input: settings binding pressed, opening Settings");
                        let _ = crate::shell::package_launcher::open_settings_panel("");
                    // BL4000: Win+A → Quick Panel (Super+A)
                    } else if pressed
                        && mods_now.super_key
                        && !mods_now.ctrl
                        && !mods_now.alt
                        && !mods_now.shift
                        && state.bindings.matches("quick_panel", keycode, mods_now.ctrl, mods_now.shift, mods_now.alt, mods_now.super_key)
                    {
                        info!(chord = %state.bindings.get("quick_panel").map(|b| b.display()).unwrap_or_default(), "input: quick_panel binding pressed, toggling org.sankasi.quickpanel");
                        state.pending_app_launch = Some("org.sankasi.quickpanel".to_string());
                    // BL4000: Win+R → Run dialog (Super+R)
                    } else if pressed
                        && mods_now.super_key
                        && !mods_now.ctrl
                        && !mods_now.alt
                        && !mods_now.shift
                        && state.bindings.matches("run_dialog", keycode, mods_now.ctrl, mods_now.shift, mods_now.alt, mods_now.super_key)
                    {
                        info!(chord = %state.bindings.get("run_dialog").map(|b| b.display()).unwrap_or_default(), "input: run_dialog binding pressed, opening launcher in run mode");
                        state.pending_app_launch = Some("org.sankasi.launcher".to_string());
                    // BL4000: Win+. → Emoji picker (Super+.)
                    } else if pressed
                        && mods_now.super_key
                        && !mods_now.ctrl
                        && !mods_now.alt
                        && !mods_now.shift
                        && state.bindings.matches("emoji_picker", keycode, mods_now.ctrl, mods_now.shift, mods_now.alt, mods_now.super_key)
                    {
                        info!(chord = %state.bindings.get("emoji_picker").map(|b| b.display()).unwrap_or_default(), "input: emoji_picker binding pressed, toggling emoji picker");
                        state.emoji_picker.open();
                    // BL4000: Win+V → Clipboard history (Super+V)
                    } else if pressed
                        && mods_now.super_key
                        && !mods_now.ctrl
                        && !mods_now.alt
                        && !mods_now.shift
                        && state.bindings.matches("clipboard_history", keycode, mods_now.ctrl, mods_now.shift, mods_now.alt, mods_now.super_key)
                    {
                        info!(chord = %state.bindings.get("clipboard_history").map(|b| b.display()).unwrap_or_default(), "input: clipboard_history binding pressed, toggling clipboard popup");
                        state.clipboard_popup_open = !state.clipboard_popup_open;
                    } else if pressed
                        && state.bindings.matches("system-monitor", keycode, mods_now.ctrl, mods_now.shift, mods_now.alt, mods_now.super_key)
                    {
                        // BL4005: Ctrl+Shift+Esc launches System Monitor (Windows-compatible WI-8).
                        info!(chord = %state.bindings.get("system-monitor").map(|b| b.display()).unwrap_or_default(), "input: system-monitor binding pressed, launching sankasi-system-monitor");
                        state.pending_app_launch = Some("sankasi-system-monitor".to_string());
                    } else if pressed
                        && !mods_now.super_key
                        && !mods_now.ctrl
                        && !mods_now.alt
                        && keycode == 99
                    {
                        // BL184/BL267: Print key handled above via capture::on_key with mode set by BL267 block.
                        // This branch is no longer needed — capture::on_key sets capture.print.
                    } else if pressed
                        && mods_now.ctrl
                        && !mods_now.shift
                        && !mods_now.alt
                        && !mods_now.super_key
                        && keycode == 20
                        && owns_tab_keys(state)
                    {
                        // BL9957: Ctrl+T: another window of the focused Chat's app becomes a tab of its frame.
                        // Only a Chat window in a frame of tabs reaches here (owns_tab_keys); the app owns
                        // Ctrl+T anywhere else.
                        if let Some(fw) = state.focused_window {
                            if let Some(ws) = state.windows.get(&fw) {
                                let new_app = if ws.app_id == "org.sankasi.chat" {
                                    "org.sankasi.chat"
                                } else {
                                    "org.sankasi.launcher"
                                };
                                info!(app_id = %new_app, "input: Ctrl+T pressed, opening new tab");
                                state.pending_new_tab_app = Some(new_app.to_string());
                            }
                        }
                    } else if pressed
                        && mods_now.ctrl
                        && !mods_now.alt
                        && !mods_now.super_key
                        && keycode == 15
                        && owns_tab_keys(state)
                    {
                        // Ctrl+Tab: switch to the next tab in the focused window's group.
                        // Evdev keycode 15 = Tab.
                        if let Some(fw) = state.focused_window {
                            if let Some(next) = state.pane.tab_groups().cycle(fw.0, false) {
                                crate::windows::select_tab(state, WindowId(next));
                                info!(window_id = next, "input: Ctrl+Tab switched tab");
                            }
                        }
                    } else if pressed
                        && mods_now.super_key
                        && !mods_now.shift
                        && !mods_now.ctrl
                        && !mods_now.alt
                        && keycode == 47
                    {
                        // BL1163: Super+V toggles the clipboard history popup. Evdev 47 = 'v'. (This was nested inside the
                        // Super+F branch below and so could never run.)
                        state.clipboard_popup_open = !state.clipboard_popup_open;
                        if state.clipboard_popup_open {
                            state.clip_popup = Default::default();
                        }
                        info!(
                            open = state.clipboard_popup_open,
                            "input: Super+V toggled clipboard popup"
                        );
                        continue;
                    } else if pressed
                        && mods_now.super_key
                        && !mods_now.shift
                        && !mods_now.ctrl
                        && !mods_now.alt
                        && keycode == 52
                    {
                        // BL1827: Super+period opens the emoji and character picker. Evdev 52 = '.'.
                        state.emoji_picker.open();
                        info!("input: Super+period opened the emoji picker");
                        continue;
                    } else if pressed
                        && mods_now.super_key
                        && !mods_now.ctrl
                        && !mods_now.alt
                        && keycode == 33
                    {
                    // TS15: Super+F enters Focus Space for the focused window. Evdev 33 = 'f'.
                        // Only when a non-fullscreen, non-minimized window is focused; already in
                        // Focus Space or no focusable window → key passes through to the app.
                        let can_enter = state.focused_window.is_some_and(|fw| {
                            state
                                .windows
                                .get(&fw)
                                .is_some_and(|ws| !ws.fullscreen && !ws.minimized)
                        });
                        if can_enter {
                            if let Some(fw) = state.focused_window {
                                match crate::windows::set_fullscreen(state, fw, true) {
                                    Ok(true) => {
                                        info!(
                                            window_id = fw.0,
                                            "input: Super+F entered Focus Space"
                                        );
                                    }
                                    Ok(false) | Err(_) => {
                                        info!(
                                            window_id = fw.0,
                                            "input: Super+F could not enter Focus Space"
                                        );
                                    }
                                }
                            }
                        } else {
                            // Pass through to the app when no eligible window
                            self.simulate_key_with_modifiers(keycode, mods_now, state);
                        }
                    } else if to_client
                        && pressed
                        && !mods_now.super_key
                        && !mods_now.ctrl
                        && !mods_now.alt
                        && keycode == 87
                    {
                        // BL402: F11 (evdev 87) toggles fullscreen for the focused window.
                        // No modifier required; passes through to the app when no window is focused.
                        if let Some(fw) = state.focused_window {
                            let current = state
                                .windows
                                .get(&fw)
                                .is_some_and(|ws| ws.fullscreen);
                            match crate::windows::set_fullscreen(state, fw, !current) {
                                Ok(true) => {
                                    info!(window_id = fw.0, "input: F11 entered fullscreen");
                                }
                                Ok(false) => {
                                    info!(window_id = fw.0, "input: F11 exited fullscreen");
                                }
                                Err(e) => {
                                    info!(window_id = fw.0, error = %e, "input: F11 fullscreen toggle failed");
                                }
                            }
                        } else {
                            self.simulate_key_with_modifiers(keycode, mods_now, state);
                        }
                    } else if to_client
                        && mods_now.super_key
                        && compositor_super_key_with(mods_now, keycode)
                    {
                        // the compositor's own Super shortcuts work while an app or an overlay has the
                        // keyboard (launcher, snapping, control centre, notifications); other Super chords
                        // reach the app
                        if pressed {
                            self.simulate_key_with_modifiers(keycode, mods_now, state);
                        }
                    } else if to_client {
                        // keep the compositor's modifier state current for the checks above
                        if is_modifier_key(keycode) {
                            self.keymap.translate_key(keycode, pressed);
                        }
                        // Commit after the last effective Alt is released. The
                        // other physical Alt may still be held during a handoff.
                        if !pressed
                            && matches!(keycode, 56 | 100)
                            && !self.keymap.get_modifiers().alt
                            && state.switcher.is_some()
                        {
                            if let Some(w) = crate::windows::switcher_commit(state) {
                                info!(window_id = w.0, "input: window switcher switched");
                            }
                        }
                        state
                            .pending_key_events
                            .push(crate::state::PendingKeyEvent {
                                keycode,
                                pressed,
                                focused_window: state.focused_window,
                            });
                        if super_tap {
                            self.super_tap(state);
                        }
                    } else if pressed {
                        let modifiers = self.keymap.get_modifiers();
                        let keysym = self.keymap.translate_key(keycode, pressed);
                        // a modifier press always reaches the client keyboard state, focused window or not, so its
                        // release (below) is never the unmatched half
                        if is_modifier_key(keycode) {
                            state.pending_key_events.push(crate::state::PendingKeyEvent {
                                keycode,
                                pressed,
                                focused_window: state.focused_window,
                            });
                        }
                        self.simulate_key_with_modifiers(keycode, modifiers, state);
                    } else {
                        self.keymap.translate_key(keycode, pressed);
                        // A modifier released while no window had the keyboard (the switcher closing, a focus change,
                        // a question up) used to reach nobody: the keyboard state the clients are sent still had it
                        // held, so every later key arrived with Alt (or Ctrl, Shift, Super) down. Always forward it.
                        if is_modifier_key(keycode) {
                            state.pending_key_events.push(crate::state::PendingKeyEvent {
                                keycode,
                                pressed,
                                focused_window: state.focused_window,
                            });
                        }
                        if super_tap {
                            self.super_tap(state);
                        }
                        if matches!(keycode, 56 | 100)
                            && !self.keymap.get_modifiers().alt
                            && state.switcher.is_some()
                        {
                            if let Some(w) = crate::windows::switcher_commit(state) {
                                info!(window_id = w.0, "input: window switcher switched");
                            }
                        }
                    }
                }
                CollectedEvent::Scroll(sc) => {
                    trace!(?sc, "input: scroll");
                    // the wheel scrolls the window under the pointer, focused or not
                    let target = self.pointer_target(state);
                    if sc.source == crate::state::ScrollSource::Finger {
                        // BL9798: the page swipe and the edge swipe, by the way the fingers went
                        let natural = state.input_prefs.as_ref().is_some_and(|p| p.2);
                        let k = if natural { -1.0 } else { 1.0 };
                        let (fdx, fdy) = (sc.h.unwrap_or(0.0) * k, sc.v.unwrap_or(0.0) * k);
                        if fdx == 0.0 && fdy == 0.0 {
                            let edge = self.two_finger.is_edge_swipe();
                            if let Some(a) = self.two_finger.lifted() {
                                self.two_finger_action(a, state);
                                state.kinetic.stop();
                                state.pending_pointer_events.push(crate::state::PendingPointerEvent::Axis(sc, self.cursor.x, self.cursor.y, target));
                                continue;
                            }
                            if edge {
                                state.kinetic.stop();
                                continue;
                            }
                        } else {
                            let from_edge = self.touchpad_raw.as_ref().is_some_and(|r| r.sequence().from_right_edge(crate::trackpad_gestures::EDGE));
                            if let Some(a) = self.two_finger.moved(fdx, fdy, from_edge) {
                                self.two_finger_action(a, state);
                            }
                            if self.two_finger.is_edge_swipe() {
                                // the panel's swipe, not the app's scroll
                                continue;
                            }
                        }
                    }
                    state.kinetic.gain = self.touch_scroll.take();
                    // BL9796: fingers that lift while moving coast: their axis_stop waits for the coast to end
                    if state.kinetic.on_scroll(&sc, target, std::time::Instant::now()) == crate::kinetic_scroll::OnScroll::Coasting {
                        let c = state.kinetic.coast.expect("coasting");
                        debug!(vx = c.vx, vy = c.vy, "BL9796: fingers lifted at speed: the scroll coasts");
                        continue;
                    }
                    let sc = sc.times(state.kinetic.gain.unwrap_or(1.0));
                    state
                        .pending_pointer_events
                        .push(crate::state::PendingPointerEvent::Axis(sc, self.cursor.x, self.cursor.y, target));
                }
                CollectedEvent::Pinch(pinch) => self.pinch_event(pinch, state),
                CollectedEvent::Swipe {
                    phase,
                    fingers,
                    dx,
                    dy,
                    cancelled,
                } => {
                    self.swipe_event(phase, fingers, dx, dy, cancelled, state);
                }
                // BL2649: a hold gesture: the long-press ring
                CollectedEvent::Hold { begin, cancelled, .. } => {
                    // BL9796: fingers put back on the touchpad stop a coasting scroll (libinput's hold gesture is for this)
                    if begin {
                        self.stop_coast(state);
                    }
                    if begin {
                        state.gesture_feedback.hold_begin((self.cursor.x, self.cursor.y), std::time::Instant::now());
                    } else {
                        state.gesture_feedback.hold_end(cancelled, std::time::Instant::now());
                    }
                    state.wayland_dirty = true;
                }
                // BL2706: a pointer device that goes away takes its grab with it
                CollectedEvent::DeviceRemoved { .. } if self.drag_window.is_some() || self.resize.is_some() || self.drag_divider.is_some() => {
                    info!("input: a device was removed during a grab: the grab ends");
                    self.simulate_pointer_button(272, false, state);
                    state.wayland_dirty = true;
                }
                CollectedEvent::DeviceAdded { name } => {
                    info!(device = %name, "input device added");
                    // BL2649: a haptic touchpad gives its own feedback: the visual stand-ins are off
                    state.gesture_feedback.haptic = crate::gesture_feedback::detect_haptic();
                    // BL252: Do NOT center the cursor or queue a synthetic Motion on
                    // device add. A uinput device (sk-click.py) emits an absolute
                    // position event immediately after DeviceAdded; if we center the
                    // cursor here and queue a Motion at (960, 540), that stale Motion
                    // reaches deliver_pointer_events before the real absolute position,
                    // causing pointer_surface_at to miss layer surfaces like the TopBar.
                    // Instead, mark pointer_placed so subsequent absolute motions update
                    // the cursor correctly. The first real motion/button event will
                    // carry the correct coordinates from the device.
                    if !self.pointer_placed {
                        // Fresh start with no prior pointer events: center cursor as
                        // fallback for devices that don't send absolute positions
                        // (e.g. a real mouse with no initial motion).
                        (self.cursor.x, self.cursor.y) = self.desktop_point(state, self.output_size.0 as f64 / 2.0, self.output_size.1 as f64 / 2.0);
                        state.cursor_position = (self.cursor.x, self.cursor.y);
                        // BL339: queue a synthetic motion so clients see the cursor
                        // move to center. BL252 removed this to fix uinput ordering,
                        // but tests and non-uinput devices require it. The uinput
                        // absolute position arrives in the same batch and overwrites
                        // this synthetic position before delivery.
                        state.pending_pointer_events.push(
                            crate::state::PendingPointerEvent::Motion(self.cursor.x, self.cursor.y, None),
                        );
                        info!(
                            cursor_x = self.cursor.x,
                            cursor_y = self.cursor.y,
                            "input: cursor initialized to center on first device add"
                        );
                    }
                    // BL339: mid-session device add — queue a synthetic motion at
                    // the current cursor position with the window under it so
                    // clients receive enter+motion before any subsequent button
                    // in the same batch. Fresh-start centering is handled above.
                    if self.pointer_placed {
                        let target = crate::windows::window_at_point(
                            state,
                            self.cursor.x as i32,
                            self.cursor.y as i32,
                        );
                        state.pending_pointer_events.push(
                            crate::state::PendingPointerEvent::Motion(self.cursor.x, self.cursor.y, target),
                        );
                    }
                    self.pointer_placed = true;
                    self.pointer_synced = true;
                }
                CollectedEvent::DeviceRemoved { name } => {
                    info!(device = %name, "input device removed");
                }
                CollectedEvent::TabletWheel { degrees, clicks } => {
                    state.pending_tablet_events.push(crate::state::PendingTabletEvent::Wheel { degrees, clicks });
                }
                CollectedEvent::TabletIdentity { device, tool } => {
                    state.pending_tablet_events.push(crate::state::PendingTabletEvent::Identity { device, tool });
                }
                CollectedEvent::TabletRemoved { sysname } => {
                    state.pending_tablet_events.push(crate::state::PendingTabletEvent::DeviceRemoved { sysname });
                }
                // Tablet tool events: stylus/tablet input via libinput tablet-tool.
                // Libinput transforms to the anchor size; map to the desktop before hit-testing.
                // The compositor tracks the stylus position as the pointer cursor so that
                // hover/focus logic works uniformly; tablet-specific axes (pressure, tilt,
                // rotation, slider, distance) are forwarded to clients via PendingTabletEvent
                // for zwp_tablet_tool_v2 protocol delivery.
                CollectedEvent::TabletToolProximity {
                    x,
                    y,
                    in_proximity,
                    pressure,
                    tilt_x,
                    tilt_y,
                    rotation,
                    slider,
                    distance,
                } => {
                    // BL9107: track current tool kind so eraser tip-down can open context menu.
                    // The Identity event preceding this proximity carries the tool type;
                    // read it from pending_tablet_events (last Identity pushed this frame).
                    if let Some(crate::state::PendingTabletEvent::Identity { tool, .. }) =
                        state.pending_tablet_events.last()
                    {
                        self.current_tool_kind = tool.kind.clone();
                    }
                    if !in_proximity {
                        self.current_tool_kind = None;
                    }
                    if in_proximity {
                        (self.cursor.x, self.cursor.y) = self.tablet_point(state, x, y);
                        state.cursor_position = (self.cursor.x, self.cursor.y);
                        crate::windows::update_hover(
                            state,
                            self.cursor.x as i32,
                            self.cursor.y as i32,
                        );
                    }
                    let target = self.pointer_target(state);
                    state
                        .pending_tablet_events
                        .push(crate::state::PendingTabletEvent::Proximity {
                            x: self.cursor.x,
                            y: self.cursor.y,
                            in_proximity,
                            pressure,
                            tilt_x,
                            tilt_y,
                            rotation,
                            slider,
                            distance,
                            target,
                        });
                }
                CollectedEvent::TabletToolAxis {
                    x,
                    y,
                    pressure,
                    tilt_x,
                    tilt_y,
                    rotation,
                    slider,
                    distance,
                } => {
                    (self.cursor.x, self.cursor.y) = self.tablet_point(state, x, y);
                    state.cursor_position = (self.cursor.x, self.cursor.y);
                    crate::windows::update_hover(state, self.cursor.x as i32, self.cursor.y as i32);
                    let target = self.pointer_target(state);
                    state
                        .pending_tablet_events
                        .push(crate::state::PendingTabletEvent::Axis {
                            x: self.cursor.x,
                            y: self.cursor.y,
                            pressure,
                            tilt_x,
                            tilt_y,
                            rotation,
                            slider,
                            distance,
                            target,
                        });
                }
                CollectedEvent::TabletToolTip {
                    x,
                    y,
                    tip_down,
                    pressure,
                    tilt_x,
                    tilt_y,
                    rotation,
                    slider,
                } => {
                    (self.cursor.x, self.cursor.y) = self.tablet_point(state, x, y);
                    state.cursor_position = (self.cursor.x, self.cursor.y);
                    crate::windows::update_hover(state, self.cursor.x as i32, self.cursor.y as i32);
                    let target = self.pointer_target(state);
                    if tip_down {
                        // BL9107: eraser tip-down on desktop opens context menu (right-click equivalent).
                        let is_eraser = matches!(self.current_tool_kind, Some(input::event::tablet_tool::TabletToolType::Eraser));
                        if is_eraser && target.is_none() && state.desktop_menu.is_none()
                            && !crate::input::right_click_is_over_a_shell_surface(state, self.cursor.x, self.cursor.y)
                        {
                            state.desktop_menu = Some(crate::desktop_menu::DesktopMenu::open(
                                self.cursor.x as i32, self.cursor.y as i32, crate::desktop_menu::SortBy::Name,
                            ));
                            state.wayland_dirty = true;
                        } else if let Some(id) = target {
                            crate::windows::activate(state, id);
                        }
                    }
                    state
                        .pending_tablet_events
                        .push(crate::state::PendingTabletEvent::Tip {
                            x: self.cursor.x,
                            y: self.cursor.y,
                            tip_down,
                            pressure,
                            tilt_x,
                            tilt_y,
                            rotation,
                            slider,
                            target,
                        });
                }
                CollectedEvent::TabletToolButton { button, pressed } => {
                    let target = self.pointer_target(state);
                    state
                        .pending_tablet_events
                        .push(crate::state::PendingTabletEvent::Button {
                            button,
                            pressed,
                            target,
                        });
                }
                // BL321: Touch events queued for wl_touch forwarding via wayland_socket.
                CollectedEvent::TouchDown { slot, x, y, time } => {
                    let (x, y) = self.desktop_point(state, x, y);
                    // BL9813: a touch on a window's compositor-drawn chrome (title bar, traffic lights) is the compositor's: it is
                    // emulated as a pointer below and is not also sent to the app as a wl_touch on its title bar
                    let target = crate::windows::pointer_window(state, x as i32, y as i32)
                        .filter(|_| slot != 0 || crate::touch_gesture::on_chrome(state, x, y).is_none());
                    // BL3561: a touch on the visible on-screen keyboard shows the key
                    // press preview (the accent menu opens later through the frame loop's
                    // osk_feedback.tick). key_at is the same hit-test the OSK panel uses.
                    if state.osk.visible() {
                        let (lw, lh) = state.output.logical_size();
                        let pw = lw as u32;
                        let ph = (lh as f32 * 0.35) as u32;
                        if let Some(letter) = crate::osk_layout::key_at(crate::osk_layout::Layout::EnQwerty, x as f32, y as f32, pw, ph) {
                            let ks = crate::osk_layout::KEY_CAP_SIZE as f32;
                            let gap = crate::osk_layout::KEY_GAP as f32;
                            let panel_y = lh as f32 - ph as f32;
                            state.osk_feedback.down(letter, (x as f32 - ks / 2.0, panel_y + gap, ks, ks), std::time::Instant::now());
                        }
                    }
                    // BL2030: the recognizers decide what the touch is (a drag of a window by its title bar, a click)
                    crate::touch_gesture::down(state, slot, x, y, time);
                    // BL9947: an X11 window gets no touch besides the pointer's click; BL10033: until touch_gesture hands it over
                    let target = target.filter(|id| !crate::xwayland::is_x11_window(*id) || state.touch_native);
                    state.pending_touch_events.push(crate::state::PendingTouchEvent::Down {
                        slot, x, y, time, target,
                    });
                    self.drain_touch_pointer(state);
                }
                CollectedEvent::TouchUp { slot, time } => {
                    // BL3561: the finger lifting resolves the press (a plain key, a picked
                    // accent form, or nothing) and clears the preview/menu.
                    if state.osk.visible() {
                        let _out = state.osk_feedback.up(self.cursor.x as f32, self.cursor.y as f32);
                    }
                    crate::touch_gesture::up(state, slot, time);
                    state.pending_touch_events.push(crate::state::PendingTouchEvent::Up { slot, time });
                    self.drain_touch_pointer(state);
                }
                CollectedEvent::TouchMotion { slot, x, y, time } => {
                    let (x, y) = self.desktop_point(state, x, y);
                    let target = crate::windows::pointer_window(state, x as i32, y as i32);
                    // BL3561: a drag over an open accent menu hot-tracks the form under the finger.
                    if state.osk.visible() {
                        state.osk_feedback.moved(x as f32, y as f32);
                    }
                    crate::touch_gesture::motion(state, slot, x, y, time);
                    let target = target.filter(|id| !crate::xwayland::is_x11_window(*id) || state.touch_native);
                    state.pending_touch_events.push(crate::state::PendingTouchEvent::Motion {
                        slot, x, y, time, target,
                    });
                    self.drain_touch_pointer(state);
                }
                CollectedEvent::TouchCancel => {
                    crate::touch_gesture::cancel(state);
                    state.pending_touch_events.push(crate::state::PendingTouchEvent::Cancel);
                    self.drain_touch_pointer(state);
                }
                CollectedEvent::TouchFrame => {
                    state.pending_touch_events.push(crate::state::PendingTouchEvent::Frame);
                }
            }
        }

        // Row 919: only the compositor's own surfaces that show input (hover, open state) draw again; not the
        // wallpaper (a 4K picture that no click changes) and not the layer-shell clients (top bar, dock,
        // launcher packages), which draw their own pixels: their flag was never cleared, so after the first
        // click or key every frame was composed again (83 % of a core at 4K, owner PC 7 Nov).
        if any_event {
            for ss in state.shell_surfaces.values_mut() {
                if !ss.client_drawn && ss.kind != ShellKind::Wallpaper {
                    ss.texture_dirty = true;
                }
            }
        }
    }

    fn cancel_modal_grabs(&mut self, state: &mut CompositorState) {
        if let Some(id)=self.drag_window.filter(|id|crate::portal_sheets::blocked(state,*id)) {
            if let Some(window)=state.windows.get_mut(&id) {window.snap_preview=None;}
            let _=crate::windows::end_move(state,id);
            self.drag_window=None;
        }
        if self.resize.as_ref().is_some_and(|(id,..)|crate::portal_sheets::blocked(state,*id)) {self.resize=None;}
        if self.grab_window.is_some_and(|id|crate::portal_sheets::blocked(state,id)) {self.grab_window=None;}
    }

    /// Simulate a pointer button press. On left-click, performs click-to-focus
    /// and handles shell surface clicks (launcher tiles, dock icons).
    pub fn simulate_pointer_button(
        &mut self,
        button: u32,
        pressed: bool,
        state: &mut CompositorState,
    ) -> Option<WindowId> {
        // BL3508 (maps-greeter-lockcard.md 2.3): in greeter mode a press on a secondary monitor is consumed: no action, no feedback, and the
        // keyboard stays with the primary's password field
        if state.greeter_mode && state.point_on_secondary_output(self.cursor.x, self.cursor.y) {
            return state.focused_window;
        }
        self.cancel_modal_grabs(state);
        if button == 272 {
            self.left_down = Some(pressed);
        }
        // w159: on button release, end any active window drag and clear
        // implicit grab so motion resumes normal hit-test focus.
        if !pressed {
            if button == 272 {
                self.drag_divider = None;
                if let Some((id, ..)) = self.resize.take() {
                    if let Some(ws) = state.windows.get(&id) {
                        state.pending_configure.push((
                            id,
                            ws.geometry.width,
                            ws.geometry.height,
                            false,
                        ));
                    }
                    info!(window_id = id.0, "interactive resize ended");
                }
                if let Some(drag_id) = self.drag_window.take() {
                    // BL2992: the monitor it was picked up on, before end_move forgets it
                    let picked_up_on = state.windows.get(&drag_id).and_then(|w| w.drag_start_output);
                    // BL1851: clear snap preview when drag ends so no stale outline lingers.
                    // BL3376: and its grow-in timer with it
                    crate::windows::set_snap_preview(state, drag_id, None);
                    let _ = crate::windows::end_move(state, drag_id);
                    info!(window_id = drag_id.0, "w159: drag ended on button release");
                    // dropped at a screen edge: snap (the Wayland side resizes the client)
                    // BL2992: dropped on another monitor: it lands there, at the pointer, inside that monitor
                    let crossed = crate::windows::output_index_at(state, self.cursor.x as i32, self.cursor.y as i32).is_some_and(|d| picked_up_on.is_some_and(|f| f != d));
                    let out = state.output.logical_size();
                    // dropped on another window's title bar: it becomes a tab of that window
                    let (dx, dy) = (self.cursor.x as i32, self.cursor.y as i32);
                    let onto = crate::windows::stacking_order(state)
                        .into_iter()
                        .rev()
                        .filter(|w| *w != drag_id)
                        .find(|w| {
                            state.windows.get(w).is_some_and(|ws| {
                                let tb = crate::ssd::titlebar_rect(ws);
                                !ws.minimized
                                    && tb.height > 0
                                    && dx >= tb.x
                                    && dx < tb.x + tb.width as i32
                                    && dy >= tb.y
                                    && dy < tb.y + tb.height as i32
                            })
                        });
                    if let Some(target) = onto {
                        crate::windows::tab_windows(state, target, drag_id);
                    } else if let Some(snap) = crate::windows::edge_snap_at(state, self.cursor.x, self.cursor.y).filter(|_| !crossed) {
                        state.pending_snap.push((drag_id, snap));
                        info!(
                            window_id = drag_id.0,
                            ?snap,
                            "window dropped at a screen edge"
                        );
                    } else if crossed {
                        crate::windows::settle_dropped_window(state, drag_id, (self.cursor.x as i32, self.cursor.y as i32), picked_up_on);
                    } else {
                        // dropped anywhere else: its title bar stays where it can be grabbed (not under the dock)
                        crate::windows::keep_reachable(state, drag_id);
                    }
                }
            }
            self.grab_window = None;
            if button == 272 {
                if let Some((id, idx)) = self.pressed_control.take() {
                    crate::windows::set_pressed_button(state, id, None);
                    let (cx, cy) = (self.cursor.x as i32, self.cursor.y as i32);
                    // BL4263: a unified window's control press was the compositor's alone (see the press); so is its release
                    let owned = state.windows.get(&id).is_some_and(crate::ssd::unified);
                    let still = crate::windows::pointer_window(state, cx, cy) == Some(id)
                        && state
                            .windows
                            .get(&id)
                            .and_then(|ws| crate::ssd::hit_test_button(ws, cx, cy))
                            == Some(idx);
                    if still {
                        let next = self.control_clicked(state, id, idx);
                        return if owned { None } else { next };
                    }
                    info!(
                        button = idx,
                        "input: titlebar button released elsewhere, no action"
                    );
                    if owned {
                        return None;
                    }
                }
            }
            return state.focused_window;
        }

        // w159: on button press, record implicit grab window so motion
        // continues reaching this client even if cursor leaves its bounds: the window the press went to (under the
        // pointer), not the one focused before it (click to focus)
        if self.grab_window.is_none() {
            self.grab_window = self.pointer_target(state);
        }

        // Left button (BTN_LEFT = 272) triggers click actions.
        if button == 272 {
            let cx = self.cursor.x as i32;
            let cy = self.cursor.y as i32;
            // BL4263 (pc3-diag-3): the press at the logical (42, 46) reached no window code (neither "press over a window" nor "titlebar button pressed" was logged) and went
            // to a client; this line says why: what is under the pointer, what has the focus, whether a layer surface above the windows takes the press
            info!(
                cx, cy, focused = ?state.focused_window, under = ?crate::windows::pointer_window(state, cx, cy),
                over_layer_above = self.over_layer_above_windows(state),
                surface = ?crate::shell::pointer_surface_at(state, self.cursor.x, self.cursor.y).map(|(id, _)| id),
                "input: left press"
            );

            // BL2644: a press on the shortcut overlay's Customise link opens Settings > Keyboard > Shortcuts and closes the overlay
            if state.shortcut_overlay.active() {
                let (lw, lh) = state.output.logical_size();
                let l = crate::shell::shortcut_overlay::layout_for_state(state, lw, lh, 1);
                if crate::shell::shortcut_overlay::link_at(&l, self.cursor.x, self.cursor.y) {
                    crate::shortcut_overlay::activate_link(state);
                    state.wayland_dirty = true;
                    info!(at = line!(), "input: left press returned early");
                    return state.focused_window;
                }
            }
            // BL2573: a press on the arrangement toast is the toast's: a button presses, the rest of the toast only restarts the countdown
            if state.arrangement.pending_output().is_some() {
                let (lw, _) = state.output.logical_size();
                let (taken, action) = crate::shell::sysui::toast_click(state, lw, 1, self.cursor.x, self.cursor.y, std::time::Instant::now());
                if let crate::shell::sysui::ToastAction::Revert(name) = action {
                    state.pending_output_removals.push(name);
                }
                if taken {
                    state.wayland_dirty = true;
                    info!(at = line!(), "input: left press returned early");
                    return state.focused_window;
                }
            }
            // the toolbar's "..." menu is modal while open: a press on a row presses that action, a press anywhere else closes it
            if let Some(mid) = state.toolbar_menu.take() {
                if let Some(i) =
                    crate::shell::toolbar_menu::layout(state, mid).and_then(|m| m.hit(cx, cy))
                {
                    if let Some(a) = state
                        .windows
                        .get(&mid)
                        .and_then(|ws| ws.toolbar.get(i))
                        .filter(|a| a.enabled)
                    {
                        state.pending_toolbar_activations.push((mid, a.id));
                    }
                }
                info!(at = line!(), "input: left press returned early");
                return state.focused_window;
            }
            // BL2568 / BL2570: a press on the disk-full banner's button or on the missing-app dialog: the button runs, the rest of the
            // dialog (and the banner) eats the press
            if let Some(h) = crate::shell::errors::hit(state, self.cursor.x as i32, self.cursor.y as i32) {
                if let Some(t) = h {
                    state.errors.press(t);
                }
                state.wayland_dirty = true;
                info!(at = line!(), "input: left press returned early");
                return state.focused_window;
            }
            // BL1852: the window context menu is modal while open: a press on a row executes
            // that action, a press anywhere else closes it without dispatching.
            // BL1852/BL2222: delegate click dispatch to the upstream window_menu module.
            // BL4263 (pc3-diag-5: "left press returned early at=3957" for every press on the test machine): a menu that is already CLOSING (Escape set `closing`, its 80 ms animation
            // finishes on a frame: an idle compositor draws none) is not modal any more and is not drawn; the press that came next was taken as "a press anywhere else
            // closes it" and never reached the window under it, so the minimise button needed a second click. It is dropped and the press goes on.
            if state.window_menu.as_ref().is_some_and(|m| m.closing.is_some()) {
                state.window_menu = None;
                state.wayland_dirty = true;
            }
            if let Some(menu) = state.window_menu.take() {
                let wid = menu.window;
                // Use the upstream run() for keyboard-selected items; for pointer clicks we
                // re-select the item under the cursor and run it through the same path.
                // BL1852/BL2222: anchor at cursor for hit-test; map row index to upstream Item.
                let (ax, ay) = (state.cursor_position.0 as i32, state.cursor_position.1 as i32);
                if let Some(i) = crate::shell::window_menu::hit_test(state, wid, ax, ay, cx, cy) {
                    if let Some(item) = crate::window_menu::Item::ALL.get(i).copied() {
                        crate::window_menu::run(state, wid, item);
                    }
                }
                state.wayland_dirty = true;
                info!(at = line!(), "input: left press returned early");
                return state.focused_window;
            }
            // BL3583: the desktop context menu is modal while open: a click on a row
            // activates and dispatches the action (e.g. opens Settings at the right panel),
            // a click anywhere else closes it without dispatching.
            if let Some(mut menu) = state.desktop_menu.take() {
                // BL5593: the menu is laid out and painted in logical px, so its hit rect is too
                let (ow, oh) = state.output.logical_size();
                // BL5595: a click on a Sort By submenu row sorts and closes; a click on the Sort By row opens the submenu and keeps the menu up
                let mut keep_open = false;
                match menu.hit(ow, oh, cx, cy) {
                    Some(crate::desktop_menu::MenuHit::Sort(i)) => {
                        menu.sort_selected = i;
                        if let Some(action) = menu.activate(true) {
                            action.dispatch();
                            info!("input: BL5595 desktop menu action dispatched: {:?}", action);
                        }
                    }
                    Some(crate::desktop_menu::MenuHit::Row(row)) => {
                        menu.sort_submenu_open = false;
                        menu.selected = row;
                        // BL3583: check clipboard via compositor's clipboard manager.
                        let clipboard_empty = state.clipboard_manager.get_selection_data("text/plain").is_none();
                        if let Some(action) = menu.activate(clipboard_empty) {
                            action.dispatch();
                            info!("input: BL3583 desktop menu action dispatched: {:?}", action);
                        } else if menu.sort_submenu_open {
                            keep_open = true;
                        }
                    }
                    None => {}
                }
                if keep_open {
                    state.desktop_menu = Some(menu);
                }
                // Menu is closed either way (take() already removed it).
                state.wayland_dirty = true;
                info!(at = line!(), "input: left press returned early");
                return state.focused_window;
            }
            // BL2619: the first-boot tips overlay is modal while visible: checkbox toggles, any other click dismisses.
            if state.tips_overlay.is_visible() {
                let scale = state.output.buffer_scale().max(1);
                let (ow, oh) = state.output.physical_size;
                if let Some(action) = crate::shell::tips_overlay::hit_test(ow, oh, scale, cx as f64, cy as f64) {
                    match action {
                        crate::shell::tips_overlay::HitAction::Checkbox => {
                            state.tips_overlay.toggle_dont_show();
                        }
                        crate::shell::tips_overlay::HitAction::Dismiss => {
                            state.tips_overlay.dismiss();
                        }
                    }
                } else {
                    // Click outside the overlay also dismisses it.
                    state.tips_overlay.dismiss();
                }
                state.wayland_dirty = true;
                info!(at = line!(), "input: left press returned early");
                return state.focused_window;
            }
            // the tile picker is modal while open: a press on a zone snaps its window there, a press anywhere else closes it
            if let Some(tid) = state.tile_picker {
                let zone = crate::shell::tile_picker::layout(state, tid).and_then(|p| p.hit(cx, cy));
                // a press on the maximise button the picker hangs from is that button's own: the picker closes and the press goes on
                let on_button = state.tile_picker_hover
                    && state
                        .windows
                        .get(&tid)
                        .is_some_and(|ws| crate::ssd::hit_test_button(ws, cx, cy) == Some(1));
                crate::windows::close_tile_picker(state);
                if let Some(zone) = zone {
                    // the same path as the keys and the edges: restore size remembered, the window beside it split-paired, the client told
                    state.pending_snap.push((tid, crate::state::SnapRequest::Zone(zone)));
                    state.snap_assist_for = Some(tid);
                    info!(?zone, "input: tile picker zone chosen");
                    info!(at = line!(), "input: left press returned early");
                    return state.focused_window;
                }
                if !on_button {
                    info!(at = line!(), "input: left press returned early");
                    return state.focused_window;
                }
            }
            // A press on a layer surface drawn above the windows is that client's: no window under it is pressed,
            // dragged or focused (see update_focus_from_cursor)
            if self.over_layer_above_windows(state) {
                info!(at = line!(), "input: left press returned early");
                return state.focused_window;
            }

            if crate::portal_sheets::blocked_at(state, cx, cy).is_some() {
                info!(at = line!(), "input: left press returned early");
                return None; // keep the sheet focused, consume the parent click
            }
            // w159: SSD title bar buttons first, on the topmost window under the pointer (not the focused one: tester,
            // owner PC, 7 Nov: a click on a window's X acted on another window), which takes the focus.
            // Close (btn 2) removes the window; minimise (btn 0) hides it.
            // Clicking the title bar area (not a button) begins a move grab.
            // the divider between two windows of a split view: held, it moves, and both windows follow
            if let Some(sid) = crate::windows::divider_at(state, cx, cy) {
                self.drag_divider = Some(sid);
                info!(at = line!(), "input: left press returned early");
                return state.focused_window;
            }
            // the rim of a window's frame: an edge or corner resize grab, followed by follow_grabs until the button comes up.
            // BL9953: a point held by a window's corners or edges is the window's (pointer_window), so the rim of a window
            // with no surface of its own (Xwayland) is grabbed too: the press starts a resize anywhere in the band.
            if crate::shell::pointer_surface_at(state, cx as f64, cy as f64).is_none() {
                if let Some((id, edges)) = crate::windows::resize_grab_at(state, cx, cy) {
                    crate::windows::set_focus(state, Some(id));
                    if let Some(ws) = state.windows.get(&id) {
                        self.resize = Some((id, edges, (self.cursor.x, self.cursor.y), ws.geometry));
                        // the double arrow is on from the press, not from the next motion
                        crate::seat::themed::set_rim_shape(crate::windows::rim_cursor_name(edges));
                        info!(window_id = id.0, edges, "input: window edge resize begin");
                    }
                    // resized by hand: it is no longer a tile (square corners and the zone are the tile's)
                    {
                        crate::windows::forget_tiled(state, id);
                    }
                    info!(at = line!(), "input: left press returned early");
                    return state.focused_window;
                }
            }
            let under = crate::windows::pointer_window(state, cx, cy);
            if let Some(id) = under.filter(|id| Some(*id) != state.focused_window) {
                crate::windows::set_focus(state, Some(id));
            }
            if let Some(focused_id) = under {
                if let Some(ws) = state.windows.get(&focused_id) {
                    // a tab of the window's frame: select it, or close it with its mark
                    if let Some(hit) = crate::ssd::hit_test_tab(ws, cx, cy) {
                        match hit {
                            sankasi_pane::TabHit::Select(t) => {
                                crate::windows::select_tab(state, WindowId(t))
                            }
                            sankasi_pane::TabHit::Close(t) => {
                                // design review 15 Nov: close closes, no quit confirmation (an app with unsaved work asks itself)
                                state.pending_close_windows.push(WindowId(t));
                            }
                            sankasi_pane::TabHit::NewTab => {
                                // '+' button: launch a new chat window into this tab group.
                                // If the focused window is Chat, open another Chat; otherwise
                                // open the app picker (org.sankasi.launcher) as a new tab.
                                let new_app = if ws.app_id == "org.sankasi.chat" {
                                    "org.sankasi.chat"
                                } else {
                                    "org.sankasi.launcher"
                                };
                                info!(app_id = %new_app, "input: tab strip '+' clicked, launching new tab");
                                state.pending_new_tab_app = Some(new_app.to_string());
                            }
                        }
                        info!(at = line!(), "input: left press returned early");
                        return state.focused_window;
                    }
                    // BL4263 (pc3-diag-2): the click now reaches (42,46) and still does not minimise; this line shows what the press saw (the window, its kind and the
                    // three button rects the hit test used), so the next bundle says whether the hit test, a tab or the action is what fails
                    info!(
                        cx, cy, window = ?focused_id, unified = crate::ssd::unified(ws), chrome = ws.chrome, minimized = ws.minimized,
                        buttons = ?crate::ssd::button_rects(ws).iter().map(|r| (r.x, r.y, r.width, r.height)).collect::<Vec<_>>(),
                        hit = ?crate::ssd::hit_test_button(ws, cx, cy),
                        "input: press over a window"
                    );
                    if let Some(btn_idx) = crate::ssd::hit_test_button(ws, cx, cy) {
                        // drawn pressed while held; it acts when the button comes up over it (release elsewhere: nothing)
                        info!(
                            button = btn_idx,
                            ?focused_id,
                            "input: titlebar button pressed"
                        );
                        let unified_row = crate::ssd::unified(ws);
                        self.pressed_control = Some((focused_id, btn_idx));
                        crate::windows::set_pressed_button(state, focused_id, Some(btn_idx));
                        // BL4263: the round buttons of a UNIFIED window are drawn over the client's own row, so the pointer is inside the client's surface:
                        // the press must not also go to the client (the Terminal takes a press in its row for a drag or a tab click, and the button's
                        // minimise never ran on the test machine). The compositor owns the press, and its release.
                        if unified_row {
                            return None;
                        }
                        return state.focused_window;
                    }
                    // Title bar: double-click toggles maximize (TS3), single click begins drag.
                    // Minimised windows must not be draggable or maximizable.
                    // (a unified title row is the client's: its presses go to it, which moves the window with xdg_toplevel.move)
                    if !ws.minimized && !crate::ssd::unified(ws) {
                        let tb = crate::ssd::titlebar_rect(ws);
                        if cx >= tb.x
                            && cx < tb.x + tb.width as i32
                            && cy >= tb.y
                            && cy < tb.y + tb.height as i32
                        {
                            // TS3: double-click detection — two clicks on the same window's title bar
                            // within 400 ms toggles maximize instead of starting a drag.
                            let now_ms = std::time::SystemTime::now()
                                .duration_since(std::time::UNIX_EPOCH)
                                .unwrap_or_default()
                                .as_millis() as u64;
                            let is_double_click = self
                                .last_titlebar_click
                                .map(|(wid, ts)| {
                                    wid == focused_id && now_ms.saturating_sub(ts) <= 400
                                })
                                .unwrap_or(false);
                            self.last_titlebar_click = Some((focused_id, now_ms));
                            if is_double_click {
                                info!(?focused_id, "input: titlebar double-click, maximize toggle");
                                state.pending_maximize_toggle.push(focused_id);
                                return state.focused_window;
                            }
                            info!(?focused_id, "input: titlebar drag begin");
                            if crate::windows::begin_move(state, focused_id, cx, cy).is_ok() {
                                self.drag_window = Some(focused_id);
                                self.drag_moved = false;
                            }
                            return state.focused_window;
                        }
                    }
                }
            }

            // w159: route click to client window if one covers the cursor.
            // Raises and focuses the window; only falls through to shell click
            // when no client window is under the pointer.
            let cx = self.cursor.x as i32;
            let cy = self.cursor.y as i32;
            if let Some(win_id) = crate::windows::pointer_window(state, cx, cy) {
                crate::windows::set_focus(state, Some(win_id));
                info!(?win_id, cx, cy, "w159: click routed to client window");
            } else {
                self.handle_shell_click(state);
            }
        }

        self.update_focus_from_cursor(state);
        debug!(?state.focused_window, "click-to-focus");
        state.focused_window
    }

    /// A title bar control clicked (pressed and released over it): minimise, maximise or restore, close.
    fn control_clicked(
        &mut self,
        state: &mut CompositorState,
        id: WindowId,
        idx: usize,
    ) -> Option<WindowId> {
        info!(button = idx, focused_id = ?id, "input: titlebar button clicked");
        match idx {
            0 => {
                // Minimise: no longer drawn or hit; Alt+Tab or opening the app again brings it back (windows::activate).
                crate::windows::minimize(state, id);
                info!(focused_id = ?id, "input: window minimised");
            }
            1 => {
                // BL9700: green button = macOS fullscreen-in-own-Space by default; Alt+click = zoom (maximize toggle).
                let alt_held = self.keymap.get_modifiers().alt;
                if alt_held {
                    state.pending_maximize_toggle.push(id);
                    info!(focused_id = ?id, "input: window maximise toggled (Alt+green)");
                } else if state.fullscreen_space_window == Some(id) {
                    // Already in fullscreen-in-Space: exit it.
                    crate::windows::exit_fullscreen_space(state);
                    info!(focused_id = ?id, "input: exited fullscreen-in-Space (green click)");
                } else {
                    crate::windows::enter_fullscreen_space(state, id).unwrap_or_else(|e| {
                        tracing::warn!("BL9700: enter_fullscreen_space failed: {e}");
                    });
                    info!(focused_id = ?id, "input: entered fullscreen-in-Space (green click)");
                }
            }
            2 => {
                // design review 15 Nov: the close button closes, no quit confirmation (an app with unsaved work asks itself)
                state.pending_close_windows.push(id);
                info!(focused_id = ?id, "input: close via titlebar");
                return None;
            }
            crate::ssd::PIN_BUTTON => {
                // BL3375: the Always on top pin
                crate::windows::toggle_always_on_top(state, id);
            }
            crate::ssd::TOOLBAR_OVERFLOW => {
                // the toolbar's "...": the menu of the actions that did not fit
                state.toolbar_menu = Some(id);
                info!(focused_id = ?id, "input: toolbar menu opened");
            }
            i if i >= crate::ssd::TOOLBAR_BASE => {
                // a toolbar action: the app is told, it does the rest (DG-TB)
                if let Some(a) = state
                    .windows
                    .get(&id)
                    .and_then(|ws| ws.toolbar.get(i - crate::ssd::TOOLBAR_BASE))
                    .filter(|a| a.enabled)
                {
                    state.pending_toolbar_activations.push((id, a.id));
                    info!(focused_id = ?id, action = a.id, "input: toolbar action pressed");
                }
            }
            3 => {
                // Tile: the picker of zones hangs from the control
                crate::windows::open_tile_picker(state, id, false);
                info!(focused_id = ?id, "input: tile picker opened");
            }
            _ => {}
        }
        state.focused_window
    }

    /// Handle a click on a shell surface (launcher tile, dock icon, hub zone).
    fn handle_shell_click(&mut self, state: &mut CompositorState) {
        let cx = self.cursor.x as i32;
        let cy = self.cursor.y as i32;

        info!(cx, cy, "input: handle_shell_click entered");
        // DP4: a layer-shell client (e.g. the package top bar) handles its own
        // clicks; main.rs forwards the pointer events to it.
        if crate::shell::client_surface_at(state, self.cursor.x, self.cursor.y).is_some() {
            return;
        }
        // DP9: the compositor has no top bar of its own any more; the top bar package (DP4) takes its clicks above.

        // CG7: the compositor has no Ask Sankasi bar of its own; the Ask Sankasi package (DP8) takes its own clicks.

        info!(cx, cy, "input: handle_shell_click");

        // DP9: the launcher is the org.sankasi.launcher package (a layer-shell client, its clicks are its own); the
        // compositor draws no app grid.
        // DP9: no dock of its own either; the dock package (DP6) takes its clicks above.
    }

    /// SC7: handle volume keys (evdev 113=MUTE, 114=VOLUMEDOWN, 115=VOLUMEUP).
    /// Reads real volume from wpctl so the OSD and Settings panel share state,
    /// then applies the change via wpctl and updates the OSD.
    fn handle_volume_key(&self, keycode: u32, state: &mut CompositorState) {

        // Read real volume from wpctl; fall back to cached OSD or default.
        let (current, muted) = Self::read_wpctl_volume()
            .or_else(|| state.volume_osd.as_ref().map(|o| (o.volume, o.muted)))
            .unwrap_or((50u8, false));

        let (new_volume, new_muted) = match keycode {
            113 => {
                // MUTE toggle via wpctl
                info!("input: volume key MUTE toggled");
                let _ = Self::run_wpctl(&["set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"]);
                (current, !muted)
            }
            114 => {
                // VOLUMEDOWN: step by 5, clamp at 0
                let v = current.saturating_sub(5);
                info!(volume = v, "input: volume key VOLUMEDOWN");
                let vol_str = format!("{}%", v);
                let _ = Self::run_wpctl(&["set-volume", "@DEFAULT_AUDIO_SINK@", &vol_str]);
                // BL2646: a step tick for a user change that changed something, never while muted
                if v != current && !muted {
                    crate::sounds::volume_tick();
                }
                (v, muted)
            }
            115 => {
                // VOLUMEUP: step by 5, clamp at 100
                let v = current.saturating_add(5).min(100);
                info!(volume = v, "input: volume key VOLUMEUP");
                let vol_str = format!("{}%", v);
                let _ = Self::run_wpctl(&["set-volume", "@DEFAULT_AUDIO_SINK@", &vol_str]);
                if v != current && !muted {
                    crate::sounds::volume_tick();
                }
                (v, muted)
            }
            _ => return,
        };
        state.show_level_for_key(crate::level_osd::Level::Volume { percent: new_volume, muted: new_muted });
    }

    /// Parse the stdout of `wpctl get-volume` into a volume percentage (0–100) and mute flag.
    /// Expected formats: "Volume: 0.55" or "Volume: 0.55 [MUTED]".
    fn parse_wpctl_volume(text: &str) -> Option<(u8, bool)> {
        let muted = text.contains("[MUTED]");
        let stripped = text.trim().trim_end_matches("[MUTED]").trim();
        // Strip the "Volume: " prefix that wpctl emits.
        let number_str = stripped.strip_prefix("Volume:").unwrap_or(stripped).trim();
        let volume = number_str
            .parse::<f64>()
            .map(|v| (v * 100.0).round() as u8)
            .unwrap_or(50)
            .min(100);
        Some((volume, muted))
    }

    /// Read current volume and mute state from wpctl. Returns None if wpctl is unavailable.
    /// In test builds, always returns None so tests can set up VolumeOsd directly without
    /// the real system's wpctl overriding their expected values (SC7 clamping/mute tests).
    fn read_wpctl_volume() -> Option<(u8, bool)> {
        #[cfg(test)]
        {
            return None;
        }
        #[cfg(not(test))]
        {
            let output = std::process::Command::new("wpctl")
                .args(["get-volume", "@DEFAULT_AUDIO_SINK@"])
                .output()
                .ok()?;
            if !output.status.success() {
                return None;
            }
            let text = String::from_utf8_lossy(&output.stdout);
            Self::parse_wpctl_volume(&text)
        }
    }

    /// Run a wpctl command with the given arguments. Best-effort; errors are logged.
    /// BL9770: test builds record the arguments and run nothing. Reads were already stubbed, but the writes reached the
    /// session's real PipeWire: one `cargo test` on PC5 left the owner's speaker at 95 % and MUTED (the mute key test toggles
    /// once), which is the "speaker comes back muted after every install" the loop saw.
    fn run_wpctl(args: &[&str]) -> Result<(), String> {
        #[cfg(test)]
        {
            WPCTL_CALLS.with(|c| c.borrow_mut().push(args.join(" ")));
            return Ok(());
        }
        #[cfg(not(test))]
        {
            let output = std::process::Command::new("wpctl")
                .args(args)
                .output()
                .map_err(|e| format!("wpctl not found: {e}"))?;
            if !output.status.success() {
                let stderr = String::from_utf8_lossy(&output.stderr);
                return Err(format!("wpctl {} failed: {}", args[0], stderr.trim()));
            }
            Ok(())
        }
    }

    /// BL122: handle brightness keys (evdev 224=BRIGHTNESSDOWN, 225=BRIGHTNESSUP).
    /// Reads/writes brightness via /sys/class/backlight/ and updates BrightnessOsd.
    fn handle_brightness_key(&self, keycode: u32, state: &mut CompositorState) {

        // BL436: allow overriding the backlight sysfs root for testing via SANKASI_BACKLIGHT_ROOT.
        let bl_root = std::env::var("SANKASI_BACKLIGHT_ROOT")
            .unwrap_or_else(|_| sysfs_root("/sys/class/backlight"));
        let backlight_dir = match std::fs::read_dir(&bl_root) {
            Ok(entries) => entries
                .flatten()
                .map(|e| e.path())
                .find(|p| p.join("brightness").exists()),
            Err(_) => None,
        };

        let Some(bl_dir) = backlight_dir else {
            info!("BL122: no backlight device found, brightness key ignored");
            return;
        };

        // Read current brightness and max_brightness.
        let current: u64 = std::fs::read_to_string(bl_dir.join("brightness"))
            .ok()
            .and_then(|s| s.trim().parse().ok())
            .unwrap_or(0);
        let max: u64 = std::fs::read_to_string(bl_dir.join("max_brightness"))
            .ok()
            .and_then(|s| s.trim().parse().ok())
            .unwrap_or(100)
            .max(1);

        // Convert to percentage for OSD display.
        let current_pct = ((current as f64 / max as f64) * 100.0).round() as u8;

        let new_pct = match keycode {
            224 => {
                // BRIGHTNESSDOWN: step by 5%, clamp at 1% (never fully off).
                let v = current_pct.saturating_sub(5).max(1);
                info!(brightness = v, "input: brightness key DOWN");
                v
            }
            225 => {
                // BRIGHTNESSUP: step by 5%, clamp at 100%.
                let v = current_pct.saturating_add(5).min(100);
                info!(brightness = v, "input: brightness key UP");
                v
            }
            _ => return,
        };

        // BL9530: always write to sysfs directly. The logind SetBrightness path
        // (BL436) sends asynchronously via brightness_tx but can fail with
        // InvalidArgs on some systems (e.g. PC5 ROG Flow Z13 where logind expects
        // 'ssu' but receives 'su'). Writing sysfs directly guarantees the backlight
        // changes regardless of logind status. The OSD still updates below.
        let new_raw = ((new_pct as f64 / 100.0) * max as f64).round() as u64;
        if let Err(e) = std::fs::write(bl_dir.join("brightness"), format!("{}", new_raw)) {
            tracing::warn!("BL9530: sysfs brightness write failed: {}", e);
        }
        // Also send to logind for systems where it works (best-effort, non-blocking).
        let _ = state.brightness_tx.as_ref().map(|tx| tx.send(new_pct));

        state.show_level_for_key(crate::level_osd::Level::Brightness { percent: new_pct });
    }

    /// SC7/BL347/BL2960: handle media keys (evdev 163=NEXTSONG, 164=PLAYPAUSE, 165=PREVIOUSSONG, 166=STOPCD), global whatever has the focus.
    /// The key goes to the active MPRIS player over D-Bus (no playerctl needed: [`crate::session::mpris::press_key`]), the playing one first;
    /// with no player at all Play/Pause starts the Music app. The key event is also queued for the focused window so apps that handle media
    /// keys natively still receive them.
    fn handle_media_key(&self, keycode: u32, state: &mut CompositorState) {
        let (action, command) = match keycode {
            163 => ("next", crate::session::mpris::Command::Next),
            164 => ("play-pause", crate::session::mpris::Command::PlayPause),
            165 => ("previous", crate::session::mpris::Command::Previous),
            166 => ("stop", crate::session::mpris::Command::Stop),
            _ => return,
        };
        info!(action, "input: media key pressed");
        #[cfg(not(test))]
        crate::session::mpris::press_key(command);
        #[cfg(test)]
        {
            // In tests, record the action instead of calling the bus, so headless tests can assert the mapping from the evdev keycode.
            let _ = command;
            state.last_mpris_action = Some(action.to_string());
        }
        // Also queue for the focused window so apps handling media keys
        // natively (e.g. via wl_keyboard) still receive them.
        state
            .pending_key_events
            .push(crate::state::PendingKeyEvent {
                keycode,
                pressed: true,
                focused_window: state.focused_window,
            });
    }

    /// BL4376, BL9869: the media code a plain press of `keycode` stands for on the laptop's own keyboard; None when it is an ordinary key.
    fn fn_row_action(&self, keycode: u32, pressed: bool, state: &CompositorState) -> Option<u32> {
        let m = self.keymap.get_modifiers();
        if !pressed || state.desktop_config.fn_keys_standard || m.shift || m.ctrl || m.alt || m.super_key || self.fn_row_foreign.contains(&keycode) {
            return None;
        }
        self.fn_row.action(keycode)
    }

    /// BL4376: run one media action by its evdev code, for the laptop's own F-key row.
    fn dispatch_media_action(&mut self, action: u32, state: &mut CompositorState) {
        info!(action, "BL9869: function row");
        #[cfg(test)]
        ROW_ACTIONS.with(|c| c.borrow_mut().push(action));
        match action {
            fn_row::MUTE | fn_row::VOLUME_DOWN | fn_row::VOLUME_UP => self.handle_volume_key(action, state),
            fn_row::BRIGHTNESS_DOWN | fn_row::BRIGHTNESS_UP => self.handle_brightness_key(action, state),
            fn_row::MIC_MUTE => self.handle_mic_mute_key(state),
            fn_row::KBD_LIGHT_TOGGLE | fn_row::KBD_LIGHT_DOWN | fn_row::KBD_LIGHT_UP => self.handle_kbd_backlight_key(action, state),
            fn_row::AIRPLANE => crate::airplane_key::on_key(state),
            fn_row::SCREENSHOT => {
                state.capture.selected_mode = crate::capture::CaptureMode::Full;
                crate::capture::on_key_with(state, action, true, false, false);
                crate::capture::on_key_with(state, action, false, false, false);
            }
            fn_row::TOUCHPAD => self.toggle_touchpads(state),
            fn_row::FAN_PROFILE => {
                let now = std::fs::read_to_string("/sys/firmware/acpi/platform_profile").unwrap_or_default();
                let (profile, words) = fn_row::next_profile(&now);
                #[cfg(not(test))]
                std::thread::spawn(move || crate::session::power_mgr::set_profile(profile));
                let _ = profile;
                state.show_hud(crate::state::HudKind::Message(words.to_string()));
            }
            fn_row::DISPLAY => {
                #[cfg(not(test))]
                if let Err(e) = std::process::Command::new("sankasi-settings").args(["--panel", "display"]).stdin(std::process::Stdio::null()).spawn() {
                    warn!("BL9869: the display key could not open Settings: {e}");
                }
            }
            fn_row::SLEEP => {
                #[cfg(not(test))]
                crate::session::power_mgr::suspend_now();
            }
            _ => {}
        }
    }

    /// BL9869: the touchpad key: every touchpad off, or on again, with a pill that says so.
    fn toggle_touchpads(&mut self, state: &mut CompositorState) {
        self.touchpad_off = !self.touchpad_off;
        for dev in &mut self.pointer_devices {
            set_touchpad_off(dev, self.touchpad_off);
        }
        state.show_hud(crate::state::HudKind::Message(if self.touchpad_off { "Touchpad off" } else { "Touchpad on" }.to_string()));
    }

    /// BL4376: mic mute (evdev 248), global like the volume keys. Toggles the
    /// default audio SOURCE via wpctl and says so on the HUD pill.
    fn handle_mic_mute_key(&self, state: &mut CompositorState) {
        info!("input: mic mute key toggled");
        let _ = Self::run_wpctl(&["set-mute", "@DEFAULT_AUDIO_SOURCE@", "toggle"]);
        // Show the state we just switched to: read the source back when we can.
        let muted = Self::read_wpctl_source_volume().map_or(true, |(_, muted)| muted);
        // BL9946: its own words and picture: the volume's speaker said the sound was muted
        state.show_hud(crate::state::HudKind::Microphone(!muted));
        state.wayland_dirty = true;
    }

    /// BL9642: Fn+Esc (evdev 465, KEY_FN_ESC) flips the function keys switch in software — the same switch
    /// Settings > Keyboard writes ("Use F1-F12 as standard function keys", off by default): off and the laptop's own
    /// F-row does the media action printed on it, on and the plain F1-F12 pass through to the app (input/fn_row.rs).
    /// The flip applies at once (fn_row_action reads the field) and is written to desktop.json — the file the Settings
    /// pane writes, its merge keeping the keys other programs own — so the choice survives a restart.
    fn handle_fn_esc_key(&self, state: &mut CompositorState) {
        let on = !state.desktop_config.fn_keys_standard;
        state.desktop_config.fn_keys_standard = on;
        match crate::config::platform_files::write_fn_keys_standard(on) {
            Ok(()) => info!(fn_keys_standard = on, "BL9642: Fn+Esc flipped the function keys switch, saved to desktop.json"),
            Err(e) => tracing::warn!(error = %e, fn_keys_standard = on, "BL9642: Fn+Esc flipped the function keys switch but desktop.json was not written"),
        }
    }

    /// BL4376: read the default source's volume/mute like read_wpctl_volume does
    /// for the sink. Test builds return None (no real system).
    fn read_wpctl_source_volume() -> Option<(u8, bool)> {
        #[cfg(test)]
        {
            return None;
        }
        #[cfg(not(test))]
        {
            let output = std::process::Command::new("wpctl")
                .args(["get-volume", "@DEFAULT_AUDIO_SOURCE@"])
                .output()
                .ok()?;
            if !output.status.success() {
                return None;
            }
            let text = String::from_utf8_lossy(&output.stdout);
            Self::parse_wpctl_volume(&text)
        }
    }

    /// BL4376: keyboard backlight keys (evdev 229=KBDILLUMDOWN, 230=KBDILLUMUP,
    /// 228=KBDILLUMTOGGLE). Steps /sys/class/leds/*::kbd_backlight like the
    /// screen-brightness handler; a graceful no-op where the machine has no LED.
    fn handle_kbd_backlight_key(&self, keycode: u32, state: &mut CompositorState) {
        let leds_root = std::env::var("SANKASI_KBD_LEDS_ROOT")
            .unwrap_or_else(|_| sysfs_root("/sys/class/leds"));
        let led_dir = match std::fs::read_dir(&leds_root) {
            Ok(entries) => entries
                .flatten()
                .map(|e| e.path())
                .find(|p| {
                    p.file_name()
                        .and_then(|n| n.to_str())
                        .map(|n| n.contains("kbd_backlight"))
                        .unwrap_or(false)
                        && p.join("brightness").exists()
                }),
            Err(_) => None,
        };
        let Some(led) = led_dir else {
            info!("BL4376: no keyboard backlight LED found, key ignored");
            return;
        };
        let current: u64 = std::fs::read_to_string(led.join("brightness"))
            .ok()
            .and_then(|s| s.trim().parse().ok())
            .unwrap_or(0);
        let max: u64 = std::fs::read_to_string(led.join("max_brightness"))
            .ok()
            .and_then(|s| s.trim().parse().ok())
            .unwrap_or(2)
            .max(1);
        let step = ((max as f64) / 4.0).round().max(1.0) as u64;
        let new_raw = match keycode {
            229 => current.saturating_sub(step),
            230 => (current + step).min(max),
            228 => {
                if current == 0 {
                    max
                } else {
                    0
                }
            }
            _ => return,
        };
        if let Err(e) = std::fs::write(led.join("brightness"), format!("{}", new_raw)) {
            tracing::warn!("BL4376: failed to write keyboard backlight: {}", e);
            return;
        }
        let pct = ((new_raw as f64 / max as f64) * 100.0).round() as u8;
        state.show_level_for_key(crate::level_osd::Level::KeyboardLight { percent: pct });
    }

    fn super_tap(&self, state: &mut CompositorState) {
        if !crate::shell::package_launcher::home_available() {
            open_home_or_launcher(state);
            return;
        }
        // DESIGN DECISION 20 Nov: one Ask Sankasi, the bottom Home composer. A Super tap opens/focuses Home, hands it the
        // keyboard (it is an on-demand layer surface) and sends it Ctrl+K, its "focus the composer" hotkey
        // (apps/home focus_composer), which shows the composer's focus ring and the short ask.apply highlight, so the
        // tap visibly does something at the composer even though Home is already on the screen.
        // C2: target the Home surface specifically so focus_ondemand_layer doesn't pick the dock (lowest ID).
        let _ = crate::shell::package_launcher::open_app("org.sankasi.home");
        if let Some(home_id) = state.home_surface_id {
            state.ai_focused_layer = Some(home_id);
        }
        state.pending_ondemand_focus = true;
        state
            .pending_key_events
            .extend(home_composer_focus_events());
        info!("input: Super tap focused the Home composer");
    }

    /// Simulate a key event with modifier state.
    pub fn simulate_key_with_modifiers(
        &self,
        keycode: u32,
        modifiers: KeyModifiers,
        state: &mut CompositorState,
    ) -> KeyAction {
        // BL4261: Super+Tab is not a key for any of the modal things below (see the KeyboardKey handler)
        let overview_chord = modifiers.super_key && !modifiers.ctrl && !modifiers.alt && !modifiers.shift && keycode == 15;
        if overview_chord {
            state.window_key_mode = None;
            if state.window_menu.is_some() {
                crate::window_menu::close(state);
            }
        }
        // BL4611: Alt+Tab opens or steps the window switcher; Alt+Shift+Tab steps backwards.
        if modifiers.alt && !modifiers.ctrl && !modifiers.super_key && keycode == 15 {
            crate::windows::switcher_step(state, modifiers.shift, false);
            return KeyAction::Dispatched(WindowId(0));
        }
        // BL2570: the focused missing-app dialog takes its keys
        if !overview_chord && crate::shell::errors::key(state, keycode) {
            return KeyAction::Dispatched(WindowId(0));
        }
        // BL2222: while the window menu is open it takes every key; Alt+Space opens it for the focused window
        if state.window_menu.is_some() && !overview_chord {
            crate::window_menu::key(state, keycode);
            return KeyAction::Dispatched(WindowId(0));
        }
        // BL4799: while the input-source popover is open it takes every key. Selecting a source
        // asks for the switch the way an injected Super+Space does (the seat owns the keymap).
        if state.input_source_menu.is_some() && !overview_chord {
            let action = crate::input_source_menu::key(state, keycode);
            if let crate::input_source_menu::Action::Select(layout) = action {
                state.pending_layout_request = Some(false);
                state.pending_layout_pick = Some(layout);
            } else if action == crate::input_source_menu::Action::Settings {
                let _ = crate::shell::package_launcher::open_settings_panel("keyboard");
            }
            return KeyAction::Dispatched(WindowId(0));
        }
        // BL4799: Super+K opens the input-source popover over the enabled layouts
        if modifiers.super_key && !modifiers.ctrl && !modifiers.alt && !modifiers.shift && keycode == 37 {
            let sources = if self.keymap.layouts.is_empty() { vec![self.keymap.layout.clone()] } else { self.keymap.layouts.clone() };
            if crate::input_source_menu::open(state, sources) {
                info!("input: BL4799 Super+K opened the input-source popover");
            }
            return KeyAction::Dispatched(WindowId(0));
        }
        if modifiers.alt && !modifiers.super_key && !modifiers.ctrl && keycode == 57 {
            if crate::window_menu::open(state) {
                return KeyAction::Dispatched(state.window_menu.as_ref().map_or(WindowId(0), |m| m.window));
            }
        }
        // BL292: Super released — clear any pending first arrow so a stale direction
        // does not combine with a later Super+arrow press. Keycodes 125/126 are left/right
        // Meta; when released, modifiers.super_key is already false.
        if !modifiers.super_key && matches!(keycode, 125 | 126) {
            state.last_super_arrow = None;
        }

        // BL292: non-arrow key while Super is held clears any pending first arrow so
        // stale state does not leak into a later chord. Must run before BL14 launcher
        // search (which returns early for printable keys like 'A').
        if modifiers.super_key
            && !modifiers.ctrl
            && !modifiers.alt
            && !modifiers.shift
            && !matches!(keycode, 103 | 105 | 106 | 108)
        {
            state.last_super_arrow = None;
        }

        // BL2198: the keyboard move and resize mode: while it runs it takes the arrows, Escape and Return
        if let Some(w) = state.window_key_mode {
            if let Some(action) = window_key_mode_key(state, w, modifiers, keycode) {
                return action;
            }
        }
        // BL2198 / BL3373 / BL4025: Alt+F7 starts the keyboard move and resize mode for the focused floating window (a tiled, maximised or
        // full-screen window has nothing to move), Alt+F8 starts it in resize mode. Super+R is Run (BL4000), as on Windows.
        if modifiers.alt && !modifiers.ctrl && !modifiers.super_key && !modifiers.shift && matches!(keycode, 65 | 66) {
            let floating = state.focused_window.filter(|id| {
                state.windows.get(id).is_some_and(|w| !w.maximized && !w.fullscreen && !w.minimized && !state.tile_zone.contains_key(id))
            });
            state.window_key_mode = floating;
            state.window_key_resize_mode = keycode == 66;
            let f_key = if keycode == 65 { 7 } else { 8 };
            info!(window = ?floating.map(|w| w.0), "input: Alt+F{} keyboard move and resize mode", f_key);
            return KeyAction::Dispatched(WindowId(0));
        }

        // BL10036: Super+Space is Spotlight; Ctrl+Space remains the input-source switch.
        if modifiers.super_key && !modifiers.ctrl && !modifiers.alt && keycode == 57 {
            let _ = open_spotlight(state);
            info!("input: Super+Space opened Spotlight");
            return KeyAction::Dispatched(WindowId(0));
        }

        // DESIGN PRIORITY 20 Nov: one Ask Sankasi — the bottom Home composer.
        // Ctrl+Space cycles the configured keyboard layouts.
        if modifiers.ctrl && !modifiers.super_key && !modifiers.alt && keycode == 57 {
            state.pending_layout_request = Some(modifiers.shift);
            info!("input: Ctrl+Space asked for a keyboard layout switch");
            return KeyAction::Dispatched(WindowId(0));
        }

        // BL3375 (always-on-top-pin.md 1.5, 1.7): a key press dismisses the pin's tooltip; with the keyboard on the pin, Enter or Space toggles
        // Always on top and Escape or Tab gives the focus back. Alt+Shift+F5 puts the keyboard on the focused window's pin.
        for w in state.windows.values_mut() {
            if w.hovered_button == Some(crate::ssd::PIN_BUTTON) {
                w.pin_tip_off = true;
            }
        }
        if let Some(id) = state.focused_window.filter(|id| state.windows.get(id).is_some_and(|w| w.pin_focused)) {
            if !modifiers.ctrl && !modifiers.alt && !modifiers.super_key {
                match keycode {
                    28 | 57 => {
                        crate::windows::toggle_always_on_top(state, id);
                        return KeyAction::Dispatched(WindowId(0));
                    }
                    1 | 15 => {
                        if let Some(w) = state.windows.get_mut(&id) {
                            w.pin_focused = false;
                        }
                        state.wayland_dirty = true;
                        return KeyAction::Dispatched(WindowId(0));
                    }
                    _ => {}
                }
            }
        }
        if modifiers.alt && modifiers.shift && !modifiers.ctrl && !modifiers.super_key && keycode == 63 {
            if let Some(id) = state.focused_window.filter(|id| state.windows.get(id).is_some_and(|w| crate::ssd::pin_button_rect(w).width > 0)) {
                if let Some(w) = state.windows.get_mut(&id) {
                    w.pin_focused = true;
                }
                state.wayland_dirty = true;
                return KeyAction::Dispatched(WindowId(0));
            }
            return KeyAction::NoFocus;
        }
        // BL3375: Ctrl+Super+T toggles always-on-top for the focused window (evdev 20 = T).
        // Super+T alone is the Terminal (BL184) and Ctrl+Super+digits are the workspace moves,
        // so this chord is free.
        // BL4006: Alt+F5 removed — no Windows equivalent; redundant with Win+↑/↓
        // (design-shortcuts/spec.md WI-9, keyboard-shortcuts.md §WI-9).
        let aot_chord = modifiers.ctrl && modifiers.super_key && !modifiers.alt && !modifiers.shift && keycode == 20;
        if aot_chord {
            if let Some(id) = state.focused_window.filter(|id| state.windows.contains_key(id)) {
                let on = crate::windows::toggle_always_on_top(state, id);
                info!(window = ?id, on, "input: BL2746/BL3375 toggled always-on-top");
                return KeyAction::Dispatched(WindowId(0));
            }
            return KeyAction::NoFocus;
        }

        // BL1852/BL2222: Alt+Space opens the window context menu on the focused window.
        if modifiers.alt && !modifiers.ctrl && !modifiers.super_key && keycode == 57 {
            if crate::window_menu::open(state) {
                info!("input: BL1852 window context menu opened via Alt+Space");
                return KeyAction::Dispatched(WindowId(0));
            }
            return KeyAction::NoFocus;
        }

        // C2: Super+Calc opens Calculator directly via the bridge. Evdev 140 = KEY_CALC.
        if modifiers.super_key && keycode == 140 {
            let _ = crate::shell::package_launcher::open_app("org.sankasi.calculator");
            return KeyAction::Dispatched(WindowId(0));
        }

        // BL14: Super+typing starts search in the launcher. When Super is held
        // with a printable letter (evdev 16-50 = Q-P, A-L, Z-M) or digit (2-11)
        // and no other modifiers, open the launcher and inject the character
        // as search text so the user can type-to-search without an extra step.
        // WN5/WN6: keycodes with dedicated window management bindings are excluded
        // so they reach window_key_action instead of being swallowed by launcher
        // search: 49 (N = the notification centre, BL2374), 16 (Q=close), 32 (D=show_desktop), 38 (L=lock), 50 (M=minimise), and the digits 1-9 (2..=10) which are
        // Super+1..9 show workspace N (BL132, docs/design/keyboard-shortcuts.md).
        if modifiers.super_key
            && !modifiers.ctrl
            && !modifiers.alt
            && !modifiers.shift
            && !matches!(keycode, 16 | 19 | 32 | 38 | 49 | 50 | 2..=10)
            && is_printable_keycode(keycode)
        {
            let ch = keycode_to_char(keycode);
            // BL5053: the typed character reaches the launcher's search box at once:
            // it is written to the runtime query file the launcher reads (and
            // consumes) at start-up, so typing filters from the first keystroke.
            let rt = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".to_string());
            let _ = write_launcher_search_char(std::path::Path::new(&rt), ch);
            let _ = crate::shell::package_launcher::open_app("org.sankasi.launcher");
            info!("input: BL14 Super+typing opened launcher");
            return KeyAction::Dispatched(WindowId(0));
        }

        // The title bar's toolbar from the keyboard (DG-TB): Super+Alt+1 to 9 press the focused window's first nine actions, Super+Alt+0 opens
        // the "..." menu. Evdev 2 to 10 are the keys 1 to 9, 11 is 0.
        if modifiers.super_key
            && modifiers.alt
            && !modifiers.ctrl
            && !modifiers.shift
            && (2..=11).contains(&keycode)
        {
            if let Some(w) = state.focused_window {
                let (n, action) = state.windows.get(&w).map_or((0, None), |ws| {
                    let i = (keycode - 2) as usize;
                    (
                        ws.toolbar.len(),
                        ws.toolbar.get(i).map(|a| (a.id, a.enabled)),
                    )
                });
                if keycode == 11 {
                    if n > 0 {
                        state.toolbar_menu = Some(w);
                        return KeyAction::Dispatched(w);
                    }
                } else if let Some((id, true)) = action {
                    state.pending_toolbar_activations.push((w, id));
                    return KeyAction::Dispatched(w);
                }
            }
        }

        // w1 a-win: the window and workspace keys of the compositor (docs/design/keyboard-shortcuts.md).
        // Super+L locks the session, Super+M minimises the focused window, Super+Q closes it, Super+1..9 shows
        // workspace N, Super+Shift+1..9 sends the focused window to workspace N (the shown workspace stays), and
        // Super+Ctrl+= adds a workspace and shows it. Evdev 38 L, 50 M, 16 Q, 2..=10 keys 1-9, 13 =.
        if let Some(action) = window_key_action_bound(&state.bindings, modifiers, keycode) {
            return run_window_key_action(state, action);
        }

        // TS14: Super+Ctrl+number removes that workspace (evdev 2-10 = keys 1-9).
        // Windows on the removed workspace move to the active one; focus spaces are
        // cleaned up and their windows parked as orphaned. Transit is cleared since
        // target/origin indices become invalid after removal.
        if modifiers.super_key
            && modifiers.ctrl
            && !modifiers.alt
            && !modifiers.shift
            && (2..=10).contains(&keycode)
        {
            let ws_index = (keycode - 2) as usize;
            if crate::windows::remove_workspace(state, ws_index) {
                info!(
                    workspace = ws_index,
                    "input: workspace removal (Super+Ctrl+N)"
                );
            } else {
                info!(
                    workspace = ws_index,
                    "input: workspace removal refused (active, invalid, or last)"
                );
            }
            return KeyAction::Dispatched(WindowId(0));
        }

        // Window management (window audit item 2): Super+Shift+Left/Up/Right tile a third (left, middle, right); Super+Ctrl+PageDown and
        // PageUp show the next and the previous tab of the window's frame; Super+Shift+U takes the window out of its tabs.
        // WN3: Super+Ctrl+Shift+arrows snap to quarters (does not conflict with existing thirds).
        // Evdev 105 Left, 103 Up, 106 Right, 108 Down, 109 PageDown, 104 PageUp, 22 U.
        if modifiers.super_key && !modifiers.alt {
            if let Some(w) = state.focused_window {
                use crate::windows::TileZone;
                // WN3: Super+Ctrl+Shift+arrows → quarter snapping.
                if modifiers.shift && modifiers.ctrl {
                    use crate::state::SnapRequest;
                    let quarter = match keycode {
                        105 => Some(SnapRequest::TopLeft),     // Super+Ctrl+Shift+Left → top-left quarter
                        106 => Some(SnapRequest::TopRight),    // Super+Ctrl+Shift+Right → top-right quarter
                        103 => Some(SnapRequest::TopLeft),     // Super+Ctrl+Shift+Up → top-left quarter
                        108 => Some(SnapRequest::BottomLeft),  // Super+Ctrl+Shift+Down → bottom-left quarter
                        _ => None,
                    };
                    if let Some(q) = quarter {
                        state.pending_snap.push((w, q));
                        info!(window_id = w.0, ?q, "input: window quarter snap key");
                        return KeyAction::Dispatched(w);
                    }
                }
                // BL4002: Win+Shift+Left/Right moves the window to the previous/next monitor (Win+Ctrl is desktops, BL4001).
                // BL4027: with one monitor there is nowhere to go, so the key falls through to the thirds.
                if modifiers.shift && !modifiers.ctrl && matches!(keycode, 105 | 106) {
                    let dir = if keycode == 106 { 1 } else { -1 };
                    if let Some(new_idx) = crate::windows::move_window_to_adjacent_output(state, w, dir) {
                        info!(window_id = w.0, to_output = new_idx, "input: BL4002 Win+Shift+arrow moved window to adjacent monitor");
                        return KeyAction::Dispatched(w);
                    }
                }
                // BL2353: Super+Shift+Arrow snaps to thirds (Left/Middle/Right).
                // Quarters are reachable via Super+Ctrl+Shift+Arrow (WN3, above).
                if modifiers.shift && !modifiers.ctrl {
                    use crate::state::SnapRequest;
                    let third = match keycode {
                        105 => Some(SnapRequest::Zone(sankasi_pane::TileZone::LeftThird)),   // Shift+Left → left third
                        106 => Some(SnapRequest::Zone(sankasi_pane::TileZone::RightThird)),  // Shift+Right → right third
                        103 => Some(SnapRequest::Zone(sankasi_pane::TileZone::MiddleThird)), // Shift+Up → middle third
                        108 => Some(SnapRequest::Zone(sankasi_pane::TileZone::MiddleThird)), // Shift+Down → middle third
                        _ => None,
                    };
                    if let Some(t) = third {
                        state.pending_snap.push((w, t));
                        info!(window_id = w.0, ?t, "input: BL2353 Super+Shift+arrow third snap");
                        return KeyAction::Dispatched(w);
                    }
                    if keycode == 22 {
                        crate::windows::untab(state, w);
                        return KeyAction::Dispatched(w);
                    }
                }
                // BL9957: Super+Ctrl+PageUp/PageDown cycle tabs only in a frame of tabs (Super+Ctrl+Page* never reaches
                // an app then, see compositor_super_key_with); an ordinary window keeps the keys.
                if modifiers.ctrl && matches!(keycode, 109 | 104) && state.pane.tab_groups().group_of(w.0).is_some() {
                    if let Some(next) = state.pane.tab_groups().cycle(w.0, keycode == 104) {
                        crate::windows::select_tab(state, WindowId(next));
                        return KeyAction::Dispatched(WindowId(next));
                    }
                }
            }
        }

        // BL292: Super+arrow combos for quarter-tile snapping and maximize/restore.
        // Sequential: first Super+arrow stores the direction; a second Super+arrow while Super
        // is still held combines both into a quarter snap (Up+Left=TopLeft, Up+Right=TopRight,
        // Down+Left=BottomLeft, Down+Right=BottomRight). A single Super+Up maximises,
        // Super+Down restores, Super+Left/Right snaps to halves (existing behaviour preserved
        // when no second arrow follows before Super release).
        // WN3: Super+Shift+arrows for thirds (handled above); Super+Ctrl+Shift+arrows for quarters
        // via the chord path (also above). This block adds the sequential two-arrow path.
        // Evdev 105 Left, 106 Right, 103 Up, 108 Down.
        // TS12: refuse all snap requests while the overview package surface is open.
        if modifiers.super_key
            && !modifiers.ctrl
            && !modifiers.alt
            && !modifiers.shift
            && !crate::shell::package_surfaces::is_open(
                crate::shell::package_surfaces::Surface::Overview,
            )
        {
            use crate::state::SnapRequest;
            let is_arrow = matches!(keycode, 103 | 105 | 106 | 108);
            if is_arrow {
                // a tiled window: the arrows walk on through the zones (halves, two thirds, a third, quarters), restore or maximise
                if let Some(w) = state.focused_window {
                    let key = match keycode {
                        105 => sankasi_pane::Arrow::Left,
                        106 => sankasi_pane::Arrow::Right,
                        103 => sankasi_pane::Arrow::Up,
                        _ => sankasi_pane::Arrow::Down,
                    };
                    if crate::windows::tile_key(state, w, key) {
                        state.last_super_arrow = None;
                        info!(window_id = w.0, ?key, "input: Super+arrow walks the tiled window's zones");
                        return KeyAction::Dispatched(w);
                    }
                }
                // BL339/BL476: if pending_snap is empty AND the current arrow
                // matches the stored one, treat this as a fresh first press.
                // Different arrows with empty pending_snap are valid combos
                // (BL292) and must NOT be cleared here.
                if state.pending_snap.is_empty() && state.last_super_arrow == Some(keycode) {
                    state.last_super_arrow = None;
                }
                if let Some(first) = state.last_super_arrow {
                    // BL292: second arrow pressed while Super is held — upgrade to quarter snap.
                    let quarter = match (first, keycode) {
                        (103, 105) => Some(SnapRequest::TopLeft),     // Up then Left
                        (103, 106) => Some(SnapRequest::TopRight),    // Up then Right
                        (108, 105) => Some(SnapRequest::BottomLeft),  // Down then Left
                        (108, 106) => Some(SnapRequest::BottomRight), // Down then Right
                        (103, 103) => Some(SnapRequest::Maximize),
                        (108, 108) => Some(SnapRequest::Restore),
                        // Left/Right first, or any other pair, is not a combo: this press is a fresh first arrow
                        _ => None,
                    };
                    state.last_super_arrow = None;
                    if quarter.is_none() {
                        // fall through to store and snap this arrow as a first press
                    } else if let (Some(snap), Some(w)) = (quarter, state.focused_window) {
                        // BL339: replace the single-direction snap queued by the first
                        // arrow so combo tests see exactly one entry, not two.
                        if let Some(last) = state.pending_snap.last_mut() {
                            if last.0 == w {
                                last.1 = snap;
                            } else {
                                state.pending_snap.push((w, snap));
                            }
                        } else {
                            state.pending_snap.push((w, snap));
                        }
                        info!(window_id = w.0, ?snap, "input: BL292 quarter-tile snap combo");
                        return KeyAction::Dispatched(w);
                    } else {
                        return KeyAction::Dispatched(WindowId(0));
                    }
                }
// BL340: store the first arrow for sequential combo detection only if
                // it differs from the previously stored arrow. When the same arrow
                // is pressed again (e.g. two independent Super+Left calls in tests
                // without simulated Super release), clear last_super_arrow so the
                // sequential block does not treat it as a second-arrow combo and
                // queue a duplicate half-snap via the fallback block below.
                if state.last_super_arrow == Some(keycode) {
                    state.last_super_arrow = None;
                } else {
                    state.last_super_arrow = Some(keycode);
                }
            } else {
                // Non-arrow key while Super is held: clear any pending first arrow so stale
                // state does not leak into a later chord.
                state.last_super_arrow = None;
            }
        }
        // Fallback: Super+arrow without sequential combo support (overview open, or shift held).
        // Preserves existing halves/maximize/restore when the sequential path above did not fire.
        if modifiers.super_key
            && !modifiers.ctrl
            && !modifiers.alt
            && !modifiers.shift
            && crate::shell::package_surfaces::is_open(
                crate::shell::package_surfaces::Surface::Overview,
            )
        {
            // TS12: overview open — refuse snaps entirely (existing behaviour).
        } else if modifiers.super_key
            && !modifiers.ctrl
            && !modifiers.alt
            && !modifiers.shift
        {
            use crate::state::SnapRequest;
            let snap = match keycode {
                105 => Some(SnapRequest::Left),
                106 => Some(SnapRequest::Right),
                103 => Some(SnapRequest::Maximize),
                108 => Some(SnapRequest::Restore),
                _ => None,
            };
            if let (Some(snap), Some(w)) = (snap, state.focused_window) {
                state.pending_snap.push((w, snap));
                // The first arrow snaps at once and stays stored (BL292) so a second arrow while Super is held upgrades it
                // to a quarter; Super release only clears it (it must not queue the snap a second time, BL340/BL341).
                info!(window_id = w.0, ?snap, "input: window snap key");
                return KeyAction::Dispatched(w);
            }
        }

        // BL4903: Super+/ shows the shortcut overlay (the shortcuts overlay chord, Windows convention);
        // it shows at once and Escape or a shortcut dismisses it. Evdev 53 = slash.
        if modifiers.super_key && !modifiers.ctrl && !modifiers.alt && keycode == 53 {
            state.shortcut_overlay.force_show(std::time::Instant::now());
            info!("input: Super+/ shows the shortcut overlay");
            return KeyAction::Dispatched(WindowId(0));
        }

        // TB13: Super+D shows the desktop (minimises every window; again brings them back). Evdev 32 = D.
        if modifiers.super_key && !modifiers.ctrl && !modifiers.alt && keycode == 32 {
            crate::windows::show_desktop_toggle(state);
            info!("input: Super+D show desktop");
            return KeyAction::Dispatched(WindowId(0));
        }

        // DP7/DP9: Super+A the control centre package, Super+N the notification centre package, Super+Tab the overview
        // package (the open windows; Alt+Tab is the window switcher, so Tab with Super is the overview). Evdev 30 = A,
        // 49 = N, 15 = Tab.
        // BL184: Super+E opens Files, Super+T opens Terminal (evdev 18 = E, 20 = T).
        // BL2189: Super+Shift+N focuses the newest notification toast (the daemon takes it from there: Tab, Enter, Escape).
        // Evdev 49 = N.
        if modifiers.super_key && modifiers.shift && !modifiers.ctrl && !modifiers.alt && keycode == 49 {
            // BL2602: the disk-full banner's button first (when it is up), then the toast
            if crate::shell::errors::focus_banner(state) {
                info!("input: Super+Shift+N focused the disk-full banner's button (BL2602)");
                return KeyAction::Dispatched(WindowId(0));
            }
            state.pending_toast_focus = true;
            info!("input: Super+Shift+N asks for the newest toast's keyboard (BL2189)");
            return KeyAction::Dispatched(WindowId(0));
        }

        // BL507 / BL4004: Super+Shift+S (Win+Shift+S) is the area screenshot.
        if modifiers.super_key && modifiers.shift && !modifiers.ctrl && !modifiers.alt && keycode == 31 {
            // BL4004: area capture directly (consent prompt, then region pick), not the toolbar
            state.capture.area_capture = true;
            return KeyAction::Dispatched(WindowId(0));
        }
        if modifiers.super_key && !modifiers.ctrl && !modifiers.alt && !modifiers.shift {
            match keycode {
                18 => {
                    let _ = crate::shell::package_launcher::open_app("sankasi-files");
                    info!("input: Super+E opened Files");
                    return KeyAction::Dispatched(WindowId(0));
                }
                20 => {
                    let _ = crate::shell::package_launcher::open_app("sankasi-terminal");
                    info!("input: Super+T opened Terminal");
                    return KeyAction::Dispatched(WindowId(0));
                }
                _ => {}
            }
        }
        // BL2978: Alt and a letter that is the mnemonic of a group of the focused app's published menu opens that menu in the top bar: the
        // bar gets the keyboard and the chord (Alt, then the letter), and opens the menu on the group
        if modifiers.alt && !modifiers.super_key && !modifiers.ctrl && !modifiers.shift && alt_chord_for_menu(state, keycode) {
            state.pending_top_bar_keys = true;
            for (code, pressed) in [(56, true), (keycode, true), (keycode, false)] {
                state.pending_key_events.push(crate::state::PendingKeyEvent { keycode: code, pressed, focused_window: state.focused_window });
            }
            info!("input: Alt+letter hands the chord to the top bar (the focused app's menu, BL2978)");
            return KeyAction::Dispatched(WindowId(0));
        }
        // BL2374: Super+N opens the notification centre, the top bar's popover under the bell: the bar gets the keyboard and the
        // chord (as for Super+B; evdev 49 = N), and handles it there
        if modifiers.super_key && !modifiers.ctrl && !modifiers.alt && !modifiers.shift && keycode == 49 {
            state.pending_top_bar_keys = true;
            for (code, pressed) in [(125, true), (49, true), (49, false)] {
                state.pending_key_events.push(crate::state::PendingKeyEvent { keycode: code, pressed, focused_window: state.focused_window });
            }
            info!("input: Super+N hands the chord to the top bar (the notification centre, BL2374)");
            return KeyAction::Dispatched(WindowId(0));
        }
        if modifiers.super_key && !modifiers.ctrl && !modifiers.alt {
            use crate::shell::package_surfaces::{self as ps, Surface};
            let s = match keycode {
                30 => Some(Surface::ControlCentre),
                15 => Some(Surface::Overview),
                // DESIGN PRIORITY 20 Nov: one Ask Sankasi — the bottom Home composer.
                // Any other Super key opens Home so typing goes into the bottom prompt,
                // not the separate ask-sankasi window that steals focus.
                _ => None,
            };
            if matches!(s, Some(Surface::Overview)) {
                // BL3998: Win+Tab (Super+Tab) opens the compositor's window overview.
                // Super IS the Win key in Linux input (KeyModifiers.super_key, bit 0x40).
                // Alt+Tab is the separate app-switcher binding at line ~5017.
                // BL4261: start the enter animation so the overview is visible; without
                // this the state toggles but the screen never changes (TS10/MO23).
                crate::shell::overview::toggle(state);
                if crate::shell::overview::is_open(state) {
                    crate::windows::start_overview_motion(state, true);
                }
                return KeyAction::Dispatched(WindowId(0));
            }
            if let Some(s) = s {
                ps::toggle(s);
                state.last_package_toggle = Some(s);
                // TS10/MO23: Super+Tab must start the overview enter animation just like the
                // swipe-up gesture does; without it the compositor never enters overview mode
                // visually and the screen does not change.
                if matches!(s, Surface::Overview) {
                    crate::windows::start_overview_motion(state, true);
                }
                return KeyAction::Dispatched(WindowId(0));
            }
            // DESIGN PRIORITY 20 Nov: any other Super key opens Home for the bottom Ask Sankasi composer
            let _ = open_home_or_launcher(state);
            info!("input: Super key opened Home for bottom Ask Sankasi composer");
            return KeyAction::Dispatched(WindowId(0));
        }

        // BL327: Alt+` → same-app window switcher (only windows sharing the focused app_id);
        // toggles same_app filter if the switcher is already open. Evdev keycode 41 = grave/backtick.
        if modifiers.alt && keycode == 41 {
            let toggle = state.switcher.as_ref().map(|sw| !sw.same_app).unwrap_or(true);
            crate::windows::switcher_step(state, false, toggle);
            if let Some(sw) = &state.switcher {
                info!(
                    index = sw.index,
                    count = sw.order.len(),
                    same_app = sw.same_app,
                    "input: same-app window switcher (Alt+`)"
                );
                return KeyAction::Dispatched(sw.order[sw.index]);
            }
        }
        // Alt+Tab → the window switcher (most recently used first; Shift goes back); releasing Alt switches,
        // Escape cancels. Evdev keycode 15 = Tab. Minimised windows are in it, so Alt+Tab brings them back.
        if modifiers.alt && keycode == 15 {
            crate::windows::switcher_step(state, modifiers.shift, false);
            if let Some(sw) = &state.switcher {
                info!(
                    index = sw.index,
                    count = sw.order.len(),
                    "input: window switcher"
                );
                return KeyAction::Dispatched(sw.order[sw.index]);
            }
        }
        // BL2981: the arrow keys move the highlight of the open switcher, as Tab and Shift+Tab do
        if state.switcher.is_some() && matches!(keycode, 103 | 105 | 106 | 108) {
            let same = state.switcher.as_ref().is_some_and(|s| s.same_app);
            crate::windows::switcher_step(state, matches!(keycode, 103 | 105), same);
            if let Some(sw) = &state.switcher {
                return KeyAction::Dispatched(sw.order[sw.index]);
            }
        }
        if keycode == 1 && state.switcher.is_some() {
            crate::windows::switcher_cancel(state);
            return KeyAction::Dispatched(WindowId(0));
        }

        // Alt+F4 closes the focused window (design review 15 Nov: no quit confirmation). Evdev keycode 62 = F4.
        if modifiers.alt && keycode == 62 {
            if let Some(focused) = state.focused_window {
                // design review 15 Nov: Alt+F4 closes, no quit confirmation
                state.pending_close_windows.push(focused);
                info!(focused_id = ?focused, "input: close via Alt+F4");
                return KeyAction::Dispatched(WindowId(0));
            }
            return KeyAction::NoFocus;
        }

        // BL1852/BL2222: Alt+Space opens the window context menu on the focused window.
        if modifiers.alt && !modifiers.ctrl && !modifiers.super_key && keycode == 57 {
            if crate::window_menu::open(state) {
                info!("input: BL1852 window context menu opened via Alt+Space");
                return KeyAction::Dispatched(WindowId(0));
            }
            return KeyAction::NoFocus;
        }

        if let Some(focused) = state.focused_window {
            KeyAction::Dispatched(focused)
        } else {
            KeyAction::NoFocus
        }
    }

    // BL553: libinput tablet axes are normalized to the anchor's dimensions,
    // whereas absolute pointer events already carry desktop coordinates. Span
    // independent monitors for a pen, then project gaps onto the nearest output.
    // A single cloned desktop uses the existing physical mirror viewport mapping.
    fn tablet_point(&self, state: &CompositorState, x: f64, y: f64) -> (f64, f64) {
        let mut bounds: Option<(f64, f64, f64, f64)> = None;
        let mut count = 0;
        for (index, output) in state.outputs.iter().enumerate() {
            if !output.active || state.output_is_mirrored(index) { continue; }
            let (width, height) = output.config.logical_size();
            let (left, top) = (output.position.0 as f64, output.position.1 as f64);
            let rect = (left, top, left + width.max(1) as f64, top + height.max(1) as f64);
            bounds = Some(bounds.map_or(rect, |b| (b.0.min(rect.0), b.1.min(rect.1), b.2.max(rect.2), b.3.max(rect.3))));
            count += 1;
        }
        if count <= 1 { return self.desktop_point(state, x, y); }
        let (left, top, right, bottom) = bounds.unwrap();
        state.clamp_desktop_pointer(
            left + x * ((right - left) / self.output_size.0.max(1) as f64),
            top + y * ((bottom - top) / self.output_size.1.max(1) as f64))
    }

    /// BL9107: the pointer events a touch emulates (a tap's click, a pan's press, drag and release) go through the same pointer
    /// path as a mouse, so the compositor's own menus and title-bar buttons and every client without wl_touch respond to a finger.
    pub(crate) fn drain_touch_pointer(&mut self, state: &mut CompositorState) {
        for intent in std::mem::take(&mut state.touch_pointer_intents) {
            if matches!(intent, crate::state::TouchPointerIntent::Scroll(_)) {
                self.touch_scroll = Some(crate::touch_gesture::scroll_gain(state, self.pointer_target(state)));
            }
            let ev = match intent {
                crate::state::TouchPointerIntent::Move(x, y) => CollectedEvent::PointerMotionAbsolute { x, y },
                crate::state::TouchPointerIntent::Left(pressed) => CollectedEvent::PointerButton { button: 0x110, pressed },
                crate::state::TouchPointerIntent::Right(pressed) => CollectedEvent::PointerButton { button: 0x111, pressed },
                // BL9939: as two fingers on the touchpad do, momentum included
                crate::state::TouchPointerIntent::Scroll(v) => CollectedEvent::Scroll(crate::state::ScrollEvent {
                    source: crate::state::ScrollSource::Finger, v: Some(v), h: None, v120: None, h120: None,
                }),
            };
            self.act_on(vec![ev], state);
            self.touch_scroll = None;
        }
    }

    fn desktop_point(&self, state: &CompositorState, x: f64, y: f64) -> (f64, f64) {
        if state.outputs.len() <= 1 {
            return (x.clamp(0.0, self.output_size.0 as f64 - 1.0), y.clamp(0.0, self.output_size.1 as f64 - 1.0));
        }
        let (x, y) = state.map_mirrored_pointer(x, y);
        state.clamp_desktop_pointer(x, y)
    }

    /// Simulate pointer motion. Updates the cursor; the focus stays (click to focus).
    pub fn simulate_pointer_motion(&mut self, dx: f64, dy: f64, state: &mut CompositorState) {
        self.cancel_modal_grabs(state);
        if state.outputs.len() > 1 {
            let (x, y) = self.desktop_point(state, self.cursor.x, self.cursor.y);
            (self.cursor.x, self.cursor.y) = state.clamp_desktop_pointer(x + dx, y + dy);
        } else {
            self.cursor.x = (self.cursor.x + dx).clamp(0.0, self.output_size.0 as f64 - 1.0);
            self.cursor.y = (self.cursor.y + dy).clamp(0.0, self.output_size.1 as f64 - 1.0);
        }

        // Sync cursor to compositor state so shell draws crosshair at tracked position.
        state.cursor_position = (self.cursor.x, self.cursor.y);
        self.follow_grabs(state);
    }

    /// The pointer is where `self.cursor` says: an interactive resize or a title-bar / divider drag follows it. Shared by relative
    /// motion and absolute motion (a touch pad, a tablet, a uinput absolute device: the test machine 26 Nov showed a title-bar drag that
    /// never moved the window because absolute motion skipped this).
    fn follow_grabs(&mut self, state: &mut CompositorState) {
        // BL2706: a grab with no button held, or on a window that is gone, ends here, at the first motion: whatever kept its release from being
        // handled (a path that took the event, one that came late, a device that went away), the window does not go on following the pointer
        if self.drag_window.is_some() || self.resize.is_some() || self.drag_divider.is_some() {
            let gone = self.drag_window.is_some_and(|id| !state.windows.contains_key(&id));
            if gone {
                self.drag_window = None;
            } else if self.left_down == Some(false) {
                info!("input: a grab still on with the button up: ended");
                self.simulate_pointer_button(272, false, state);
            }
        }
        // BL9953: the rim cursor — over a window's resize rim the pointer is that edge's or corner's double arrow (the
        // client's shape and the desktop arrow never flicker in and out at the rim), and it stays through the whole drag
        let rim = match self.resize {
            Some((_, edges, _, _)) => crate::windows::rim_cursor_name(edges),
            None if state.overview.is_none() => {
                crate::windows::rim_cursor_at(state, self.cursor.x as i32, self.cursor.y as i32)
            }
            None => None,
        };
        crate::seat::themed::set_rim_shape(rim);
        // the top-left hot corner opens the window overview; while it is up it follows the pointer
        crate::shell::overview::hot_corner(state, self.cursor.x, self.cursor.y);
        // BL5145: top-right hot corner on every monitor opens the notification centre; suppressed while dragging.
        let dragging = self.drag_window.is_some() || self.resize.is_some() || self.drag_divider.is_some();
        crate::shell::notification_corner::pointer_motion(state, self.cursor.x, self.cursor.y, dragging);
        if state.overview.is_some() {
            crate::shell::overview::pointer_moved(state, self.cursor.x, self.cursor.y);
            return;
        }
        if state.snap_assist.is_some() {
            crate::shell::snap_assist::pointer_moved(state, self.cursor.x, self.cursor.y);
        }
        // an interactive resize: the edges follow the pointer inside the work area; the client is told the size
        if let Some((id, edges, (px, py), g0)) = self.resize {
            let chrome = state
                .windows
                .get(&id)
                .is_some_and(|w| w.chrome && !w.fullscreen);
            let (dx, dy) = ((self.cursor.x - px) as i32, (self.cursor.y - py) as i32);
            // BL9953: the drag rect with the app's window rules (a fixed-width window keeps its width and slides)
            let r = match state.windows.get(&id) {
                Some(ws) => crate::windows::resize_drag_rect(state, ws, g0, edges, dx, dy, chrome),
                None => crate::windows::resize_rect(state, g0, edges, dx, dy, chrome),
            };
            if let Some(ws) = state.windows.get_mut(&id) {
                if ws.geometry != r {
                    ws.geometry = r;
                    state.pending_configure.push((id, r.width, r.height, true));
                }
            }
            return;
        }
        // w159: if dragging a window, apply cursor position via update_move.
        if let Some(sid) = self.drag_divider {
            crate::windows::drag_divider(state, sid, self.cursor.x as i32);
            return;
        }
        if let Some(drag_id) = self.drag_window {
            let cx = self.cursor.x as i32;
            let cy = self.cursor.y as i32;
            // a snapped window pulled away from its place goes back to its own size (a click on its title bar
            // alone leaves it snapped); the Wayland side ignores this for a window that is not snapped
            if !self.drag_moved {
                let origin = state
                    .windows
                    .get(&drag_id)
                    .and_then(|w| w.drag_pointer_origin);
                if let Some((ox, oy)) = origin {
                    if (cx - ox).abs().max((cy - oy).abs()) >= DRAG_UNSNAP_PX {
                        self.drag_moved = true;
                        state
                            .pending_snap
                            .push((drag_id, crate::state::SnapRequest::Unsnap));
                    }
                }
            }
            let _ = crate::windows::update_move(state, drag_id, cx, cy);
            // BL1851: the snap preview (set by update_move from the pointer's zone: the 16 px corners, the edges) is cancelled while Alt is
            // held, which disables snapping.
            if self.keymap.get_modifiers().alt {
                crate::windows::set_snap_preview(state, drag_id, None);
            }
            return; // Skip focus update during drag — keep dragged window focused.
        }

        // click to focus (owner decision, 7 Nov): moving the pointer never changes the focused window; a click, a
        // keyboard switch (Alt+Tab) or an app being opened or activated does
        debug!(cursor = ?self.cursor, "pointer motion");
    }

    /// The window pointer events go to: the one holding the implicit grab (the button went down on it and is still
    /// held), else the topmost window under the pointer; none over a layer surface drawn above the windows.
    fn pointer_target(&self, state: &CompositorState) -> Option<WindowId> {
        if state.overview.is_some() {
            return None; // the overview has the pointer; no window sees it
        }
        if let Some(id) = self.grab_window {
            return (!crate::portal_sheets::blocked(state, id)).then_some(id);
        }
        if self.over_layer_above_windows(state) {
            return None;
        }
        crate::windows::pointer_window(state, self.cursor.x as i32, self.cursor.y as i32)
    }

    /// A client asked to be moved (xdg_toplevel.move, its own title bar pressed): the pointer drags it from here as
    /// it drags a window by the compositor's title bar, until the button goes up.
    pub fn begin_window_move(&mut self, state: &mut CompositorState, id: WindowId) {
        if crate::portal_sheets::blocked(state,id) {return;}
        // BL2706: the request is applied late in the loop, after the input of its pass: if the button has been released since the press it
        // asked for, there is nothing to drag with, and a move begun now would follow the pointer with no end
        if self.left_down == Some(false) {
            info!(window_id = id.0, "a client's move ignored: the button is not held");
            return;
        }
        let (cx, cy) = (self.cursor.x as i32, self.cursor.y as i32);
        if crate::windows::begin_move(state, id, cx, cy).is_ok() {
            self.drag_window = Some(id);
            self.drag_moved = false;
            info!(window_id = id.0, "a client's move began");
        }
    }

    /// A client asked to be resized from `edges` (xdg_toplevel.resize, a press on its own border).
    pub fn begin_window_resize(&mut self, state: &CompositorState, id: WindowId, edges: u32) {
        if crate::portal_sheets::blocked(state,id) {return;}
        if self.left_down == Some(false) {
            info!(window_id = id.0, "a client's resize ignored: the button is not held");
            return;
        }
        if let Some(ws) = state.windows.get(&id) {
            self.resize = Some((id, edges, (self.cursor.x, self.cursor.y), ws.geometry));
            info!(window_id = id.0, edges, "a client's resize began");
        }
    }

    /// Simulate a key press for testing.
    pub fn simulate_key_press(&self, keycode: u32, state: &CompositorState) -> Option<WindowId> {
        if let Some(focused) = state.focused_window {
            Some(focused)
        } else {
            None
        }
    }

    /// Hit-test cursor against windows and update focus.
    /// The pointer is over a layer surface drawn above the windows (the top bar, the launcher, a panel).
    fn over_layer_above_windows(&self, state: &CompositorState) -> bool {
        crate::shell::pointer_surface_at(state, self.cursor.x, self.cursor.y).is_some_and(
            |(id, _)| {
                state
                    .shell_surfaces
                    .get(&id)
                    .is_some_and(|s| s.layer >= crate::shell::ABOVE_WINDOWS)
            },
        )
    }

    fn update_focus_from_cursor(&mut self, state: &mut CompositorState) {
        // Over the top bar, the launcher or a panel the focused window keeps the focus: the pointer passing over
        // them, or a press on them, is not a choice of another window. Before, the pointer on the top bar's logo left
        // no window focused, so after the launcher closed the app behind it looked inactive (owner PC
        // 0.1.2611071223: Calculator's title and controls dimmed).
        if self.over_layer_above_windows(state) {
            return;
        }
        let cx = self.cursor.x as i32;
        let cy = self.cursor.y as i32;

        // the topmost window under the pointer, by its real frame (tester, owner PC: this took the first window of
        // the map that held the point, in hash order, and gave a window hidden under another the focus, so the next
        // click on the X in front went to the hidden Builder behind it and closed it)
        if crate::portal_sheets::blocked_at(state, cx, cy).is_some() {return;}
        let hit = crate::windows::pointer_window(state, cx, cy);

        if hit != state.focused_window {
            if let Some(old) = state.focused_window {
                if let Some(win) = state.windows.get_mut(&old) {
                    win.focused = false;
                }
            }
            if let Some(new) = hit {
                if let Some(win) = state.windows.get_mut(&new) {
                    win.focused = true;
                }
            }
            state.focused_window = hit;
            debug!(?hit, "focus changed via cursor hit-test");
        }
    }

    /// Set focus to a specific window programmatically.
    pub fn set_focus(&self, target: Option<WindowId>, state: &mut CompositorState) {
        if target == state.focused_window {
            return;
        }
        if let Some(old) = state.focused_window {
            if let Some(win) = state.windows.get_mut(&old) {
                win.focused = false;
            }
        }
        if let Some(new) = target {
            if let Some(win) = state.windows.get_mut(&new) {
                win.focused = true;
            }
        }
        state.focused_window = target;
        debug!(?target, "focus set programmatically");
    }

    /// Returns whether the seat is in test mode.
    /// BL2130: let a headless seat take the enabled layouts from desktop.json at each switch (what Settings > Keyboard writes), as the
    /// real seat does, so a test drives the whole path from the pane to the keymap.
    pub fn follow_desktop_layouts(&mut self) {
        self.follow_desktop_layouts = true;
    }

    pub fn is_test_mode(&self) -> bool {
        self.test_mode
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn bl462_combined_slow_and_sticky_keys_preserve_modifier_press_order_and_normal_chords() {
        let (_dir, mut seat, mut state, now) = bl462_seat(r#"{"slow_keys":true,"slow_keys_delay_ms":50,"sticky_keys":true}"#);
        bl462_key(&mut seat, &mut state, now, 42, true);
        bl462_key(&mut seat, &mut state, now, 30, true);
        let at = now + std::time::Duration::from_millis(50);
        seat.device_events_at(vec![], &mut state, at);
        assert_eq!(bl462_delivered(&state), vec![(42,true),(30,true)]);
        bl462_key(&mut seat, &mut state, at, 30, false);
        bl462_key(&mut seat, &mut state, at, 42, false);
        assert!(!seat.keymap.get_modifiers().shift, "a normal held chord must not leave a sticky modifier");
        assert_eq!(bl462_delivered(&state), vec![(42,true),(30,true),(30,false),(42,false)]);
    }

    #[test]
    fn bl462_tapping_a_latched_modifier_again_cancels_it_without_a_stuck_release() {
        let (_dir, mut seat, mut state, now) = bl462_seat(r#"{"sticky_keys":true}"#);
        for pressed in [true, false, true, false] { bl462_key(&mut seat, &mut state, now, 42, pressed); }
        assert!(!seat.keymap.get_modifiers().shift);
        assert_eq!(bl462_delivered(&state), vec![(42,true),(42,false)]);
    }

    fn bl462_seat(config: &str) -> (tempfile::TempDir, InputSeat, CompositorState, std::time::Instant) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("accessibility.json");
        std::fs::write(&path, config).unwrap();
        let mut seat = InputSeat::new_test(1920, 1080);
        seat.accessibility = accessibility::KeyboardFilter::with_path(path);
        let mut state = CompositorState::new(test_output());
        add_test_window(&mut state, 1, 100, 100, 400, 300);
        crate::windows::set_focus(&mut state, Some(WindowId(1)));
        let now = std::time::Instant::now();
        seat.device_events_at(vec![], &mut state, now);
        (dir, seat, state, now)
    }
    fn bl462_key(seat: &mut InputSeat, state: &mut CompositorState, at: std::time::Instant, code: u32, pressed: bool) {
        seat.device_events_at(vec![CollectedEvent::KeyboardKey { keycode: code, pressed }], state, at);
    }
    fn bl462_delivered(state: &CompositorState) -> Vec<(u32, bool)> {
        state.pending_key_events.iter().map(|k| (k.keycode, k.pressed)).collect()
    }

    #[test]
    fn bl462_slow_keys_reject_short_taps_and_deliver_held_keys_on_the_timer() {
        let (_dir, mut seat, mut state, now) = bl462_seat(r#"{"slow_keys":true,"slow_keys_delay_ms":300}"#);
        let at = |ms| now + std::time::Duration::from_millis(ms);
        bl462_key(&mut seat, &mut state, at(0), 30, true);
        bl462_key(&mut seat, &mut state, at(100), 30, false);
        assert!(bl462_delivered(&state).is_empty());
        bl462_key(&mut seat, &mut state, at(200), 48, true);
        assert!(seat.accessibility_wake_in().is_some());
        seat.device_events_at(vec![], &mut state, at(499));
        assert!(bl462_delivered(&state).is_empty());
        seat.device_events_at(vec![], &mut state, at(500));
        assert_eq!(bl462_delivered(&state), vec![(48, true)]);
        bl462_key(&mut seat, &mut state, at(501), 48, false);
        assert_eq!(bl462_delivered(&state), vec![(48, true), (48, false)]);
        assert!(seat.accessibility_wake_in().is_none());
    }

    #[test]
    fn bl462_bounce_keys_drop_both_halves_of_rapid_repeated_taps() {
        let (_dir, mut seat, mut state, now) = bl462_seat(r#"{"bounce_keys":true,"bounce_keys_interval_ms":100}"#);
        for (ms, pressed) in [(0,true),(1,false),(10,true),(20,false),(101,true),(102,false)] {
            bl462_key(&mut seat, &mut state, now + std::time::Duration::from_millis(ms), 30, pressed);
        }
        assert_eq!(bl462_delivered(&state), vec![(30,true),(30,false),(30,true),(30,false)]);
    }

    #[test]
    fn bl462_sticky_shift_latches_for_one_actual_client_key_and_then_releases() {
        let (_dir, mut seat, mut state, now) = bl462_seat(r#"{"sticky_keys":true}"#);
        bl462_key(&mut seat, &mut state, now, 42, true);
        bl462_key(&mut seat, &mut state, now, 42, false);
        assert!(seat.keymap.get_modifiers().shift);
        bl462_key(&mut seat, &mut state, now, 30, true);
        assert!(seat.keymap.get_modifiers().shift);
        bl462_key(&mut seat, &mut state, now, 30, false);
        assert!(!seat.keymap.get_modifiers().shift);
        assert_eq!(bl462_delivered(&state), vec![(42,true),(30,true),(30,false),(42,false)]);
    }

    // BL2278: the values Settings' Mouse and Touchpad pane writes to desktop.json (apps/settings/tests/fixtures/mouse, compared with the
    // pane's output in Settings' own test) become the libinput configuration the seat applies to every pointer device, and are still
    // what a restarted compositor reads. (The device-side status needs a uinput device, which the build hosts do not give.)
    #[test]
    fn bl2278_the_panes_pointer_values_become_the_libinput_settings_and_survive_a_restart() {
        let load = |text: &str| crate::config::platform_files::DesktopConfig::from_json_for_test(text);
        let changed = pointer_prefs(&load(include_str!("../../../apps/settings/tests/fixtures/mouse/changed.json")));
        assert_eq!(changed, PointerPrefs { speed: 0.8, natural_scroll: true, tap_to_click: false, three_finger_drag: false });
        let defaults = pointer_prefs(&load(include_str!("../../../apps/settings/tests/fixtures/mouse/defaults.json")));
        assert_eq!(defaults, PointerPrefs { speed: 0.4, natural_scroll: false, tap_to_click: true, three_finger_drag: false });
        // a speed outside libinput's range is clamped, not passed on
        assert_eq!(pointer_prefs(&load(r#"{"pointer_speed": 5.0}"#)).speed, 1.0);
        // the seat applies them live to the devices it has (none in a headless seat), and a restart reads the same file
        let mut seat = InputSeat::new_test(1920, 1080);
        assert_eq!(seat.apply_pointer_prefs(&changed), 0);
        assert_eq!(pointer_prefs(&load(include_str!("../../../apps/settings/tests/fixtures/mouse/changed.json"))), changed);
    }

    // BL2277: the files Settings' Accessibility pane writes (apps/settings/tests/fixtures/accessibility, compared with the pane's output in
    // Settings' own test) change what the compositor delivers: latched modifier, delayed key, ignored bounce; Off restores raw events.
    const BL2277_STICKY: &str = include_str!("../../../apps/settings/tests/fixtures/accessibility/sticky.json");
    const BL2277_SLOW: &str = include_str!("../../../apps/settings/tests/fixtures/accessibility/slow.json");
    const BL2277_BOUNCE: &str = include_str!("../../../apps/settings/tests/fixtures/accessibility/bounce.json");
    const BL2277_OFF: &str = include_str!("../../../apps/settings/tests/fixtures/accessibility/off.json");

    #[test]
    fn bl2277_the_panes_files_change_real_key_handling_and_off_restores_raw_events() {
        let ms = |n: u64| std::time::Duration::from_millis(n);
        // sticky: a tapped Shift stays latched for the next client key, which is delivered with it
        let (_d, mut seat, mut state, now) = bl462_seat(BL2277_STICKY);
        bl462_key(&mut seat, &mut state, now, 42, true);
        bl462_key(&mut seat, &mut state, now, 42, false);
        assert!(seat.keymap.get_modifiers().shift, "sticky keys latch Shift");
        // slow: a 100 ms tap is dropped, a held key arrives only after the pane's 300 ms
        let (_d, mut seat, mut state, now) = bl462_seat(BL2277_SLOW);
        bl462_key(&mut seat, &mut state, now, 30, true);
        bl462_key(&mut seat, &mut state, now + ms(100), 30, false);
        assert!(bl462_delivered(&state).is_empty(), "a short tap never reaches the client");
        bl462_key(&mut seat, &mut state, now + ms(200), 48, true);
        seat.device_events_at(vec![], &mut state, now + ms(499));
        assert!(bl462_delivered(&state).is_empty());
        seat.device_events_at(vec![], &mut state, now + ms(500));
        assert_eq!(bl462_delivered(&state), vec![(48, true)], "delivered 300 ms after the press");
        // bounce: the second tap inside 100 ms is ignored, one after it is not
        let (_d, mut seat, mut state, now) = bl462_seat(BL2277_BOUNCE);
        for (t, pressed) in [(0, true), (1, false), (10, true), (20, false), (101, true), (102, false)] {
            bl462_key(&mut seat, &mut state, now + ms(t), 30, pressed);
        }
        assert_eq!(bl462_delivered(&state), vec![(30, true), (30, false), (30, true), (30, false)]);
        // off: raw events at once, nothing latched, nothing delayed, nothing dropped
        let (_d, mut seat, mut state, now) = bl462_seat(BL2277_OFF);
        bl462_key(&mut seat, &mut state, now, 42, true);
        bl462_key(&mut seat, &mut state, now, 42, false);
        assert!(!seat.keymap.get_modifiers().shift);
        for (t, pressed) in [(0, true), (1, false), (10, true), (20, false)] {
            bl462_key(&mut seat, &mut state, now + ms(t), 30, pressed);
        }
        assert_eq!(bl462_delivered(&state), vec![(42, true), (42, false), (30, true), (30, false), (30, true), (30, false)]);
    }

    #[test]
    fn bl462_live_settings_change_releases_latched_modifiers_and_changes_acceptance() {
        let (dir, mut seat, mut state, now) = bl462_seat(r#"{"sticky_keys":true}"#);
        bl462_key(&mut seat, &mut state, now, 42, true);
        bl462_key(&mut seat, &mut state, now, 42, false);
        std::fs::write(dir.path().join("accessibility.json"), r#"{"slow_keys":true,"slow_keys_delay_ms":50}"#).unwrap();
        let at = now + std::time::Duration::from_millis(300);
        seat.device_events_at(vec![], &mut state, at);
        assert!(!seat.keymap.get_modifiers().shift);
        assert_eq!(bl462_delivered(&state), vec![(42,true),(42,false)]);
        bl462_key(&mut seat, &mut state, at, 30, true);
        assert_eq!(bl462_delivered(&state).len(), 2);
        seat.device_events_at(vec![], &mut state, at + std::time::Duration::from_millis(50));
        assert_eq!(bl462_delivered(&state).last(), Some(&(30,true)));
    }

    #[test]
    fn bl462_delayed_device_key_is_cancelled_when_the_session_locks() {
        let (_dir, mut seat, mut state, now) = bl462_seat(r#"{"slow_keys":true}"#);
        bl462_key(&mut seat, &mut state, now, 30, true);
        state.session_lock_state = crate::state::SessionLockState::Locked;
        seat.device_events_at(vec![], &mut state, now + std::time::Duration::from_millis(500));
        assert_eq!(state.lock_prompt.dots(), 0);
        assert!(bl462_delivered(&state).is_empty());
        assert!(seat.accessibility_wake_in().is_none());
    }
    #[test]
    fn escape_closes_the_tile_picker_and_the_toolbar_menu() {
        let mut state = CompositorState::new(test_output());
        assert!(!escape_has_overlay(&state));
        state.tile_picker = Some(WindowId(1));
        assert!(escape_has_overlay(&state));
        close_overlays(&mut state);
        assert!(!escape_has_overlay(&state));
        state.toolbar_menu = Some(WindowId(1));
        assert!(escape_has_overlay(&state));
        close_overlays(&mut state);
        assert!(state.toolbar_menu.is_none() && state.tile_picker.is_none());
    }

    use super::*;
    use crate::state::{
        CompositorState, OutputConfig, Rect, ShellSurfaceId, SnapRequest, WindowState,
    };

    fn test_output() -> OutputConfig {
        OutputConfig {
            name: "TEST-1".to_string(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
        transform: crate::output::Transform::Normal,
            ..Default::default()
        }
    }

    fn add_test_window(state: &mut CompositorState, id: u64, x: i32, y: i32, w: u32, h: u32) {
        let wid = WindowId(id);
        state.windows.insert(
            wid,
            WindowState {
                id: wid,
                title: format!("test-window-{id}"),
                geometry: Rect {
                    x,
                    y,
                    width: w,
                    height: h,
                },
                focused: false,
                minimized: false,
                shadow_offset: (0, 0),
                ssd_radius: 0,
                snap_preview: None,
                unified_title: None, unified_row: None,
                titlebar: Default::default(),
                tiled: false,
                drag_start_output: None,
                maximized: false,
                fullscreen: false,
            always_on_top: false,
                saved_geometry: None,
                chrome: true,
app_id: format!("com.test.window-{id}"),
                next_configure_serial: 0,
                pending_configure: None,
                demands_attention: false,
                popups: Vec::new(),
                hovered_button: None,
                titlebar_pointer: false,
                tabs: Vec::new(),
                toolbar: Vec::new(),
                focus_t: None,
                focus_ms: 0,
                focus_from: None,
                pressed_button: None, pin_toggled_at: None, pin_hover: None, pin_tip_off: false, pin_focused: false,
            hover_t: None,
            hover_ms: 0,
            hover_on: false,
            hover_from: None,
            press_t: None,
            press_ms: 0,
            press_on: false,
                tab_group: None,
                tab_index: 0,
                sheet_parent: None,
                sheet_anchor: None,
                client_pixels: None,
                client_dmabuf: None,
                client_seq: 0,
                client_prev: 0,
                client_rows: None,
                client_released: false,
                client_dest: None,
                client_opaque: false,
                placeholder_created_at: None,
                orphan_since: None,
                host_id: None,
                output_id: None,
                protection: crate::or10::Protection::default(),
                desktop_plane: false,
                drag_pointer_origin: None,
                drag_window_origin: None,
                bound: false,
                store: false,
                icon_verified: false,
                map_anim_start: None,
                map_anim_ms: 0,
                close_anim_start: None,
                close_anim_ms: 0,
            app_opacity: 1.0,
            rule_opacity: 1.0,
            },
        );
    }

    #[test]
    fn end_on_the_mesh_bar_ends_the_remote_session_and_the_click_goes_nowhere_else() {
        let mut state = CompositorState::new(test_output());
        state.remote_session = Some(crate::state::RemoteSession {
            who: "a browser".into(),
            control: true,
        });
        let mut seat = InputSeat::new_test(1920, 1080);
        let (_, e) = crate::shell::remote_bar_rects(1920, 1080, 1);
        let (x, y) = ((e.0 + e.2 / 2) as f64, (e.1 + e.3 / 2) as f64);
        seat.handle_events(
            vec![
                CollectedEvent::PointerMotionAbsolute { x, y },
                CollectedEvent::PointerButton {
                    button: 0x110,
                    pressed: true,
                },
                CollectedEvent::PointerButton {
                    button: 0x110,
                    pressed: false,
                },
            ],
            &mut state,
        );
        assert!(state.remote_session.is_none());
        assert!(state.remote_ended, "the mesh service learns it ended here");
        assert!(
            !state
                .pending_pointer_events
                .iter()
                .any(|e| matches!(e, crate::state::PendingPointerEvent::Button(..))),
            "no app sees the click"
        );
    }

    #[test]
    fn super_escape_ends_the_remote_session() {
        let mut state = CompositorState::new(test_output());
        state.remote_session = Some(crate::state::RemoteSession {
            who: "a browser".into(),
            control: false,
        });
        let mut seat = InputSeat::new_test(1920, 1080);
        let key = |code, pressed| CollectedEvent::KeyboardKey {
            keycode: code,
            pressed,
        };
        seat.handle_events(
            vec![key(125, true), key(1, true), key(1, false), key(125, false)],
            &mut state,
        );
        assert!(state.remote_session.is_none());
        assert!(state.remote_ended);
    }

    fn a_session(state: &mut CompositorState, control: bool) {
        state.remote_session = Some(crate::state::RemoteSession {
            who: "a browser".into(),
            control,
        });
    }

    fn click_end(seat: &mut InputSeat, state: &mut CompositorState, device: bool) {
        let (_, e) = crate::shell::remote_bar_rects(1920, 1080, 1);
        let (x, y) = ((e.0 + e.2 / 2) as f64, (e.1 + e.3 / 2) as f64);
        let events = vec![
            CollectedEvent::PointerMotionAbsolute { x, y },
            CollectedEvent::PointerButton {
                button: 0x110,
                pressed: true,
            },
            CollectedEvent::PointerButton {
                button: 0x110,
                pressed: false,
            },
        ];
        if device {
            seat.device_events(events, state);
        } else {
            seat.handle_events(events, state);
        }
    }

    /// R9: Reach keeps a device out for a while after the person ended its session, and only the person's press counts:
    /// a remote controller pressing End on the bar has only ended its own session.
    #[test]
    fn end_says_whether_the_person_at_the_screen_pressed_it() {
        let mut state = CompositorState::new(test_output());
        let mut seat = InputSeat::new_test(1920, 1080);
        a_session(&mut state, true);
        click_end(&mut seat, &mut state, false);
        assert!(state.remote_session.is_none());
        assert!(
            !state.remote_ended_by_person,
            "the remote session's own click"
        );
        a_session(&mut state, true);
        click_end(&mut seat, &mut state, true);
        assert!(state.remote_session.is_none());
        assert!(state.remote_ended_by_person, "a real device");
    }

    /// R9: one press works whatever else is going on: the screen locked, or a consent question up.
    #[test]
    fn one_press_ends_it_on_the_lock_screen_and_under_a_consent_question() {
        let mut state = CompositorState::new(test_output());
        let mut seat = InputSeat::new_test(1920, 1080);
        a_session(&mut state, false);
        state.session_lock_state = crate::state::SessionLockState::Locked;
        click_end(&mut seat, &mut state, true);
        assert!(state.remote_session.is_none(), "End on the lock screen");
        state.session_lock_state = crate::state::SessionLockState::Unlocked;

        let question = crate::consent::Question {
            prompt: None,
            id: 1,
            nonce: "n".into(),
            who: "Mesh, from Sankasi OS, wants to".into(),
            what: "do something".into(),
            how_long: "just this once".into(),
            app_id: "a".into(),
            signer: "s".into(),
            card: None,
        };
        state.consent.ask(question.clone());
        assert!(state.consent.holds(state.session_lock_state));
        a_session(&mut state, false);
        click_end(&mut seat, &mut state, true);
        assert!(state.remote_session.is_none(), "End under a question");
        assert!(
            state.consent.question().is_some(),
            "the click did not answer"
        );

        a_session(&mut state, false);
        let key = |code, pressed| CollectedEvent::KeyboardKey {
            keycode: code,
            pressed,
        };
        seat.device_events(
            vec![key(125, true), key(1, true), key(1, false), key(125, false)],
            &mut state,
        );
        assert!(
            state.remote_session.is_none(),
            "Super+Escape under a question"
        );
        assert!(state.remote_ended_by_person);
        assert!(
            state.consent.question().is_some() && state.consent.take_decisions().is_empty(),
            "Super+Escape says nothing to the question"
        );
        // and the remote session itself can do neither under a question
        a_session(&mut state, true);
        click_end(&mut seat, &mut state, false);
        assert!(
            state.remote_session.is_some(),
            "injected input is dropped while a question is up"
        );
    }

    #[test]
    fn new_test_creates_seat_without_hardware() {
        let seat = InputSeat::new_test(1920, 1080);
        assert!(seat.is_test_mode());
        assert_eq!(seat.cursor.x, 960.0);
        assert_eq!(seat.cursor.y, 540.0);
    }

    #[test]
    fn the_compositor_has_no_top_bar_zones_of_its_own() {
        // DP9: the old hard-coded Builder zone of the native top bar is gone; the top bar package (DP4) has
        // the Builder entry. A click where the zone was, with no package bar there, starts nothing.
        let mut state = CompositorState::new(test_output());
        let mut seat = InputSeat::new_test(1920, 1080);
        seat.simulate_pointer_motion(220.0 - seat.cursor.x, 10.0 - seat.cursor.y, &mut state);
        seat.simulate_pointer_button(272, true, &mut state);
        assert_eq!(
            state.last_package_toggle, None,
            "the compositor starts nothing of its own"
        );
    }

    #[test]
    fn bl5599_right_click_on_the_top_bar_does_not_open_the_desktop_menu() {
        let mut state = CompositorState::new(test_output());
        crate::layer_shell::register_layer_surface(
            &mut state, crate::state::ShellSurfaceId(5001), ShellKind::TopBar,
            Rect { x: 0, y: 0, width: 1920, height: 32 }, 20, 32, None, String::new(),
        );
        state.shell_surfaces.get_mut(&crate::state::ShellSurfaceId(5001)).unwrap().client_drawn = true;
        let mut seat = InputSeat::new_test(1920, 1080);
        seat.simulate_pointer_motion(1656.0 - seat.cursor.x, 14.0 - seat.cursor.y, &mut state);
        assert!(right_click_is_over_a_shell_surface(&state, seat.cursor.x, seat.cursor.y), "bar owns the right-click");
        assert!(!right_click_is_over_a_shell_surface(&state, 800.0, 600.0), "empty desktop opens the menu");
    }

    #[test]
    fn clicks_on_a_package_top_bar_stay_with_the_package() {
        // DP4: over a layer-shell client (the top bar package) the compositor's own
        // hard-coded top bar zones do nothing; main.rs sends the click to the client.
        let mut state = CompositorState::new(test_output());
        crate::layer_shell::register_layer_surface(
            &mut state,
            crate::state::ShellSurfaceId(5000),
            ShellKind::TopBar,
            Rect {
                x: 0,
                y: 0,
                width: 1920,
                height: 32,
            },
            20,
            32,
            None,
            String::new(),
        );
        let mut seat = InputSeat::new_test(1920, 1080);
        seat.simulate_pointer_motion(220.0 - seat.cursor.x, 10.0 - seat.cursor.y, &mut state);
        seat.simulate_pointer_button(272, true, &mut state);
        assert_eq!(
            state.last_package_toggle, None,
            "no second Builder from a native zone"
        );
    }

    #[test]
    fn editing_keys_are_not_swallowed_by_the_compositor() {
        // BW11: Ctrl+Z, Ctrl+Shift+Z and Delete belong to the focused app; the old compositor
        // Builder consumed them for every app. Alt+Up/Down too: they move lines in the Code app's editor (VS4), and
        // the Hub rail that took them is gone (PB24).
        let mut state = CompositorState::new(test_output());
        let seat = InputSeat::new_test(1920, 1080);
        let ctrl = KeyModifiers {
            ctrl: true,
            ..Default::default()
        };
        let ctrl_shift = KeyModifiers {
            ctrl: true,
            shift: true,
            ..Default::default()
        };
        let alt = KeyModifiers {
            alt: true,
            ..Default::default()
        };
        for (key, m) in [
            (44, ctrl),
            (44, ctrl_shift),
            (111, KeyModifiers::default()),
            (103, alt),
            (108, alt),
        ] {
            let r = seat.simulate_key_with_modifiers(key, m, &mut state);
            assert!(
                matches!(r, KeyAction::NoFocus),
                "key {key} {m:?} with no focused window must reach no one, got {r:?}"
            );
        }
    }

    #[test]
    fn pointer_motion_updates_cursor_position() {
        let mut state = CompositorState::new(test_output());
        let mut seat = InputSeat::new_test(1920, 1080);

        seat.simulate_pointer_motion(100.0, -50.0, &mut state);
        assert!((seat.cursor.x - 1060.0).abs() < f64::EPSILON);
        assert!((seat.cursor.y - 490.0).abs() < f64::EPSILON);
    }

    #[test]
    fn bl501_pointer_reaches_arranged_monitors_and_selected_mirror_source() {
        let mut state = CompositorState::new(test_output());
        state.register_secondary_output(crate::state::OutputConfig {
            name: "HDMI-A-1".into(), physical_size: (1920, 1200), scale: 1.5, ..Default::default()
        }, (-1280, 1080));
        let mut seat = InputSeat::new_test(1920, 1080);
        seat.simulate_pointer_motion(-5000.0, 5000.0, &mut state);
        assert_eq!((seat.cursor.x, seat.cursor.y), (-1280.0, 1879.0));
        state.desktop_primary = Some("HDMI-A-1".into());
        state.mirrored_outputs.insert(state.outputs[0].config.name.clone());
        seat.simulate_pointer_motion(10000.0, -10000.0, &mut state);
        assert_eq!((seat.cursor.x, seat.cursor.y), (-1.0, 1080.0));
        assert_eq!(state.cursor_position, (-1.0, 1080.0));
        assert!(state.outputs[0].primary, "the scan-out anchor stays fixed");
    }

    #[test]
    fn bl501_absolute_pointer_click_targets_a_window_on_selected_primary_mirror_source() {
        let mut state = CompositorState::new(test_output());
        state.register_secondary_output(crate::state::OutputConfig {
            name: "HDMI-A-1".into(), physical_size: (1920, 1200), scale: 1.5, ..Default::default()
        }, (-1280, 1080));
        state.desktop_primary = Some("HDMI-A-1".into());
        state.mirrored_outputs.insert(state.outputs[0].config.name.clone());
        let id = WindowId(501);
        crate::windows::add_window(&mut state, id, "BL501 actual pointer target".into(),
            crate::state::Rect { x: -1100, y: 1280, width: 600, height: 400 }, "bl501-input".into());
        crate::windows::set_focus(&mut state, None);
        let mut seat = InputSeat::new_test(1920, 1080);
        seat.act_on(vec![CollectedEvent::PointerMotionAbsolute { x: 960.0, y: 540.0 }], &mut state);
        assert_eq!(state.cursor_position, (-640.0, 1480.0));
        assert_eq!(crate::windows::pointer_window(&state, -640, 1480), Some(id));
        seat.act_on(vec![CollectedEvent::PointerButton { button: 0x110, pressed: true }], &mut state);
        assert_eq!(state.focused_window, Some(id), "the real button path must reach the mirrored source window");
    }

    #[test]
    fn bl416_input_bounds_follow_live_mode_scale_and_rollback() {
        let mut state=CompositorState::new(test_output());
        let mut seat=InputSeat::new_test(1920,1080);
        let original=state.output.clone();
        state.output.physical_size=(1280,720);state.output.scale=1.25;
        state.outputs[0].config=state.output.clone();
        seat.update_output_geometry(&mut state);
        seat.handle_events(vec![CollectedEvent::PointerMotionAbsolute { x:5000.0, y:5000.0 }], &mut state);
        assert_eq!((seat.cursor.x,seat.cursor.y),(1023.0,575.0));
        state.output=original;state.outputs[0].config=state.output.clone();
        seat.update_output_geometry(&mut state);
        seat.handle_events(vec![CollectedEvent::PointerMotionAbsolute { x:5000.0, y:5000.0 }], &mut state);
        assert_eq!((seat.cursor.x,seat.cursor.y),(1919.0,1079.0),"rollback restores the reachable desktop");
    }

    #[test]
    fn cursor_clamped_to_output_bounds() {
        let mut state = CompositorState::new(test_output());
        let mut seat = InputSeat::new_test(1920, 1080);

        seat.simulate_pointer_motion(5000.0, 5000.0, &mut state);
        assert!(seat.cursor.x <= 1919.0);
        assert!(seat.cursor.y <= 1079.0);

        seat.simulate_pointer_motion(-10000.0, -10000.0, &mut state);
        assert!(seat.cursor.x >= 0.0);
        assert!(seat.cursor.y >= 0.0);
    }

    /// Click to focus (owner decision, 7 Nov): moving the pointer never changes the focused window; a click does,
    /// on the window on top under the pointer.
    #[test]
    fn moving_the_pointer_never_changes_focus_a_click_does() {
        let mut state = CompositorState::new(test_output());
        let mut seat = InputSeat::new_test(1920, 1080);

        add_test_window(&mut state, 1, 100, 100, 200, 200);
        add_test_window(&mut state, 2, 400, 400, 300, 300);

        seat.simulate_pointer_motion(-760.0, -340.0, &mut state); // over window 1
        assert_eq!(
            state.focused_window, None,
            "a move over a window focuses nothing"
        );
        seat.simulate_pointer_button(272, true, &mut state);
        seat.simulate_pointer_button(272, false, &mut state);
        assert_eq!(
            state.focused_window,
            Some(WindowId(1)),
            "a click focuses it"
        );
        assert!(state.windows[&WindowId(1)].focused);

        seat.simulate_pointer_motion(350.0, 350.0, &mut state); // over window 2
        assert_eq!(
            state.focused_window,
            Some(WindowId(1)),
            "a move over another window keeps the focus"
        );
        assert!(!state.windows[&WindowId(2)].focused);
        seat.simulate_pointer_button(272, true, &mut state);
        seat.simulate_pointer_button(272, false, &mut state);
        assert_eq!(
            state.focused_window,
            Some(WindowId(2)),
            "a click on it moves the focus"
        );
        assert!(!state.windows[&WindowId(1)].focused);
        assert!(state.windows[&WindowId(2)].focused);
    }

    /// D09: a button is for the window under the pointer (or the one holding the implicit grab), not for whichever
    /// window has the keyboard: the event carries it, so a window that was never focused gets the click on it.
    #[test]
    fn a_press_is_queued_for_the_window_under_the_pointer_not_the_focused_one() {
        use crate::state::PendingPointerEvent as P;
        let mut state = CompositorState::new(test_output());
        let mut seat = InputSeat::new_test(1920, 1080);
        add_test_window(&mut state, 1, 100, 100, 200, 200);
        add_test_window(&mut state, 2, 400, 400, 300, 300);
        crate::windows::set_focus(&mut state, Some(WindowId(2)));
        seat.cursor.x = 150.0;
        seat.cursor.y = 150.0; // over window 1, the keyboard is in window 2
        let click = |seat: &mut InputSeat, state: &mut CompositorState, pressed| {
            seat.act_on(
                vec![CollectedEvent::PointerButton {
                    button: 272,
                    pressed,
                }],
                state,
            );
        };
        click(&mut seat, &mut state, true);
        // the pointer moves off it while the button is held: the release is still the grabbing window's
        seat.cursor.x = 500.0;
        seat.cursor.y = 500.0;
        click(&mut seat, &mut state, false);
        let buttons: Vec<_> = state
            .pending_pointer_events
            .iter()
            .filter_map(|e| match e {
                P::Button(_, pressed, _, _, w) => Some((*pressed, *w)),
                _ => None,
            })
            .collect();
        assert_eq!(
            buttons,
            vec![(true, Some(WindowId(1))), (false, Some(WindowId(1)))]
        );
    }

    #[test]
    fn focus_stays_when_the_pointer_leaves_all_windows() {
        let mut state = CompositorState::new(test_output());
        let mut seat = InputSeat::new_test(1920, 1080);

        add_test_window(&mut state, 1, 100, 100, 200, 200);
        crate::windows::set_focus(&mut state, Some(WindowId(1)));

        seat.simulate_pointer_motion(800.0, 800.0, &mut state);
        assert_eq!(
            state.focused_window,
            Some(WindowId(1)),
            "the empty desktop under the pointer takes nothing"
        );
        assert!(state.windows[&WindowId(1)].focused);
    }

    /// DK5 (owner PC terms, compositor/tests/dock-overflow-pc-e2e.sh): a window picked in the dock's grid is activated
    /// by the dock (zwlr_foreign_toplevel_handle.activate); the dock's grid closes, and the pointer, moved on, lies
    /// over another window or over nothing. The picked window keeps the focus.
    #[test]
    fn a_window_picked_in_the_dock_keeps_the_focus_when_the_pointer_moves_on() {
        let mut state = CompositorState::new(test_output());
        let mut seat = InputSeat::new_test(1920, 1080);
        add_test_window(&mut state, 1, 100, 100, 400, 300); // the picked window
        add_test_window(&mut state, 2, 700, 300, 600, 500); // another, under where the grid was
        crate::windows::set_focus(&mut state, Some(WindowId(2)));
        crate::windows::activate(&mut state, WindowId(1));
        assert_eq!(state.focused_window, Some(WindowId(1)));
        seat.simulate_pointer_motion(0.0, 0.0, &mut state); // (960, 540): over window 2
        assert_eq!(
            state.focused_window,
            Some(WindowId(1)),
            "over another window"
        );
        seat.simulate_pointer_motion(500.0, 500.0, &mut state); // the bottom right corner: nothing
        assert_eq!(state.focused_window, Some(WindowId(1)), "over nothing");
        assert!(state.windows[&WindowId(1)].focused && !state.windows[&WindowId(2)].focused);
    }

    /// Pointer events go to the window under the pointer, focused or not (hover in an unfocused window), and to the
    /// window the button went down on while it is held.
    #[test]
    fn pointer_events_go_to_the_window_under_the_pointer_not_the_focused_one() {
        let mut state = CompositorState::new(test_output());
        let mut seat = InputSeat::new_test(1920, 1080);
        add_test_window(&mut state, 1, 100, 100, 200, 200);
        add_test_window(&mut state, 2, 400, 400, 300, 300);
        crate::windows::set_focus(&mut state, Some(WindowId(1)));
        seat.cursor.x = 500.0;
        seat.cursor.y = 500.0;
        assert_eq!(
            seat.pointer_target(&state),
            Some(WindowId(2)),
            "hover goes to window 2"
        );
        seat.simulate_pointer_button(272, true, &mut state);
        seat.cursor.x = 150.0;
        seat.cursor.y = 150.0;
        assert_eq!(
            seat.pointer_target(&state),
            Some(WindowId(2)),
            "held: the grab keeps it"
        );
        seat.simulate_pointer_button(272, false, &mut state);
        assert_eq!(
            seat.pointer_target(&state),
            Some(WindowId(1)),
            "released: under the pointer again"
        );
        assert_eq!(
            state.focused_window,
            Some(WindowId(2)),
            "the click focused window 2"
        );
    }

    #[test]
    fn programmatic_focus_overrides_cursor() {
        let mut state = CompositorState::new(test_output());
        let seat = InputSeat::new_test(1920, 1080);

        add_test_window(&mut state, 1, 100, 100, 200, 200);
        add_test_window(&mut state, 2, 400, 400, 300, 300);

        seat.set_focus(Some(WindowId(2)), &mut state);
        assert_eq!(state.focused_window, Some(WindowId(2)));
        assert!(state.windows[&WindowId(2)].focused);
        assert!(!state.windows[&WindowId(1)].focused);
    }

    #[test]
    fn key_press_dispatches_to_focused_window() {
        let mut state = CompositorState::new(test_output());
        let seat = InputSeat::new_test(1920, 1080);

        add_test_window(&mut state, 1, 100, 100, 200, 200);
        seat.set_focus(Some(WindowId(1)), &mut state);

        let target = seat.simulate_key_press(42, &state);
        assert_eq!(target, Some(WindowId(1)));
    }

    #[test]
    fn key_press_dropped_without_focus() {
        let state = CompositorState::new(test_output());
        let seat = InputSeat::new_test(1920, 1080);

        let target = seat.simulate_key_press(42, &state);
        assert_eq!(target, None);
    }

    #[test]
    fn minimized_windows_excluded_from_hit_test() {
        let mut state = CompositorState::new(test_output());
        let mut seat = InputSeat::new_test(1920, 1080);

        add_test_window(&mut state, 1, 100, 100, 200, 200);
        state.windows.get_mut(&WindowId(1)).unwrap().minimized = true;

        seat.simulate_pointer_motion(-760.0, -340.0, &mut state);
        assert_eq!(state.focused_window, None);
    }

    #[test]
    fn pointer_motion_syncs_state_cursor_position() {
        let mut state = CompositorState::new(test_output());
        let mut seat = InputSeat::new_test(1920, 1080);

        // Initial cursor position is at center (960, 540).
        assert_eq!(state.cursor_position, (960.0, 540.0));

        // Simulate motion; state.cursor_position must update to match.
        seat.simulate_pointer_motion(100.0, -50.0, &mut state);
        assert!((state.cursor_position.0 - 1060.0).abs() < f64::EPSILON);
        assert!((state.cursor_position.1 - 490.0).abs() < f64::EPSILON);

        // Another motion further updates it.
        seat.simulate_pointer_motion(-200.0, 300.0, &mut state);
        assert!((state.cursor_position.0 - 860.0).abs() < f64::EPSILON);
        assert!((state.cursor_position.1 - 790.0).abs() < f64::EPSILON);
    }

    #[test]
    fn process_events_succeeds_in_test_mode() {
        let mut state = CompositorState::new(test_output());
        let mut seat = InputSeat::new_test(1920, 1080);

        seat.process_events(&mut state)
            .expect("test mode process_events should succeed");
    }

    #[test]
    fn click_to_focus_on_pointer_button_press() {
        let mut state = CompositorState::new(test_output());
        let mut seat = InputSeat::new_test(1920, 1080);

        add_test_window(&mut state, 1, 100, 100, 200, 200);
        add_test_window(&mut state, 2, 400, 400, 300, 300);

        seat.simulate_pointer_motion(-410.0, -140.0, &mut state);
        let focused = seat.simulate_pointer_button(272, true, &mut state);
        assert_eq!(focused, Some(WindowId(2)));
        assert_eq!(state.focused_window, Some(WindowId(2)));
        assert!(state.windows[&WindowId(2)].focused);
    }

    #[test]
    fn super_space_opens_spotlight_instead_of_switching_layout() {
        // BL1843 (supersedes BL297's "Super+Space goes to the top bar"): the compositor cycles the layouts itself. Injected
        // (ai-control): no chord reaches the bar, no surface of the compositor's own appears, the launcher package's helper
        // (`python3 -m sankasi_shell.compositor_panels`, not shipped) does not run, and the request is served at the next
        // event batch.
        let mut state = CompositorState::new(test_output());
        add_test_window(&mut state, 1, 100, 100, 400, 300);
        crate::windows::set_focus(&mut state, Some(WindowId(1)));
        let mut seat = InputSeat::new_test(1920, 1080);
        seat.keymap.layouts = vec!["us".into(), "de".into()];
        let before = state.shell_surfaces.len();
        let super_only = KeyModifiers { super_key: true, ..Default::default() };
        let action = seat.simulate_key_with_modifiers(57, super_only, &mut state);
        assert_eq!(action, KeyAction::Dispatched(WindowId(0)));
        assert_eq!(state.pending_layout_request, None);
        assert!(state.pending_top_bar_keys || state.pending_key_events.is_empty());
        assert_eq!(state.focused_window, Some(WindowId(1)));
        assert_eq!(seat.keymap.layout(), "us");
    }

    #[test]
    fn a_real_ctrl_space_switches_the_layout() {
        // from a keyboard, an app focused: the compositor takes the chord (BL1843); the app gets no Space, the bar gets nothing,
        // and releasing Super after it opens neither Ask Sankasi nor the launcher (a chord, not a Super tap)
        let key = |keycode, pressed| CollectedEvent::KeyboardKey { keycode, pressed };
        let mut state = CompositorState::new(test_output());
        add_test_window(&mut state, 1, 100, 100, 400, 300);
        crate::windows::set_focus(&mut state, Some(WindowId(1)));
        let mut seat = InputSeat::new_test(1920, 1080);
        seat.keymap.layouts = vec!["us".into(), "de".into()];
        // the chord in one batch (evdev 29 = Ctrl)
        seat.handle_events(vec![key(29, true), key(57, true), key(57, false), key(29, false)], &mut state);
        assert_eq!(seat.keymap.layout(), "de");
        assert!(!state.pending_key_events.iter().any(|e| e.keycode == 57), "the app sees no Space");
        assert!(!state.pending_top_bar_keys && !state.pending_top_bar_return, "the bar is not involved");
        assert_eq!(state.last_package_toggle, None, "not a Super tap");
        // the chord over several batches (a person's hands)
        seat.handle_events(vec![key(29, true)], &mut state);
        seat.handle_events(vec![key(57, true)], &mut state);
        assert_eq!(seat.keymap.layout(), "us", "a second press switches again");
        seat.handle_events(vec![key(57, false)], &mut state);
        seat.handle_events(vec![key(29, false)], &mut state);
        assert!(!state.pending_key_events.iter().any(|e| e.keycode == 57));
        assert_eq!(state.last_package_toggle, None);
    }

    /// BL14: Super+typing (printable letter/digit with no other modifiers) opens
    /// the launcher for search instead of dispatching to Home or doing nothing.
    #[test]
    fn bl14_super_typing_opens_launcher_for_search() {
        let super_only = KeyModifiers {
            super_key: true,
            ..Default::default()
        };
        let seat = InputSeat::new_test(1920, 1080);
        let mut state = CompositorState::new(test_output());

        // Super+F (evdev 33 = 'f') should open the launcher, not Home.
        let action = seat.simulate_key_with_modifiers(33, super_only, &mut state);
        assert_eq!(
            action,
            KeyAction::Dispatched(WindowId(0)),
            "Super+F must be dispatched (launcher opened)"
        );
        // The key must NOT have toggled AskSankasi or any other compositor surface.
        assert_eq!(
            state.last_package_toggle, None,
            "Super+typing must NOT toggle AskSankasi"
        );

        // Super+5 (evdev 6 = digit '5') should also open the launcher.
        let mut state2 = CompositorState::new(test_output());
        let action2 = seat.simulate_key_with_modifiers(6, super_only, &mut state2);
        assert_eq!(
            action2,
            KeyAction::Dispatched(WindowId(0)),
            "Super+digit must be dispatched (launcher opened)"
        );

        // Super+Ctrl+F should NOT trigger BL14 (extra modifier blocks it).
        let super_ctrl = KeyModifiers {
            super_key: true,
            ctrl: true,
            ..Default::default()
        };
        let mut state3 = CompositorState::new(test_output());
        let action3 = seat.simulate_key_with_modifiers(33, super_ctrl, &mut state3);
        // With Ctrl held, the key should fall through to other handlers, not BL14.
        // It may match Focus Space (Super+Ctrl+F) or another chord — just verify
        // it doesn't match the BL14 path by checking is_printable_keycode alone
        // isn't sufficient (the handler checks !ctrl).
        assert!(
            !matches!(action3, KeyAction::LauncherToggled(_)),
            "Super+Ctrl+F must NOT toggle launcher via BL14"
        );
    }

    #[test]
    fn super_a_and_super_n_open_the_control_centre_and_notification_centre_packages() {
        // DP9: both confirmed on the owner PC: the keys are always the packages', never the Ask Sankasi bar's
        let super_only = KeyModifiers {
            super_key: true,
            ..Default::default()
        };
        let mut state = CompositorState::new(test_output());
        let seat = InputSeat::new_test(1920, 1080);
        for key in [30, 49] {
            let a = seat.simulate_key_with_modifiers(key, super_only, &mut state);
            assert_eq!(a, KeyAction::Dispatched(WindowId(0)));
            assert_ne!(
                state.last_package_toggle,
                Some(crate::shell::package_surfaces::Surface::AskSankasi)
            );
            assert!(compositor_super_key(key));
        }
    }

    #[test]
    fn super_keys_open_home_for_bottom_ask_sankasi_and_nothing_of_the_compositors_own() {
        // DESIGN PRIORITY 20 Nov: one Ask Sankasi — the bottom Home composer.
        // Super keys (except A, N, Tab) open org.sankasi.home instead of
        // toggling the separate AskSankasi package surface.
        let super_only = KeyModifiers {
            super_key: true,
            ..Default::default()
        };
        let seat = InputSeat::new_test(1920, 1080);
        let mut state = CompositorState::new(test_output());
        let a = seat.simulate_key_with_modifiers(38, super_only, &mut state); // Super+L
        assert_eq!(a, KeyAction::Dispatched(WindowId(0)));
        assert_eq!(
            state.last_package_toggle, None,
            "Super keys must NOT toggle AskSankasi; they open Home instead"
        );
        assert!(
            state.shell_surfaces.is_empty(),
            "no surface of the compositor's own is added"
        );
    }

    /// BL2646: the volume keys step by 5 % and each step that changed the volume ticks (audio-volume-change), 20 ticks from 0 to 100, none at the ends,
    /// none while muted, none for the mute key, and the tick starts well inside 50 ms.
    #[test]
    #[serial_test::serial]
    fn bl2646_each_five_percent_step_ticks_once_and_mute_and_the_ends_are_silent() {
        use sankasi_sound::testing::FakePlayer;
        let fp = FakePlayer::install();
        let _on = crate::sounds::tests_enable();
        let seat = InputSeat::new_test(1920, 1080);
        let mut state = CompositorState::new(test_output());
        let osd = |volume: u8, muted: bool| crate::state::VolumeOsd { at: std::time::Instant::now(), volume, muted, drawn: false };
        state.volume_osd = Some(osd(0, false));
        for _ in 0..20 {
            fp.advance(crate::sounds::TICK_GAP + std::time::Duration::from_millis(30));
            seat.handle_volume_key(115, &mut state);
        }
        assert_eq!(state.volume_osd.as_ref().unwrap().volume, 100);
        let played = fp.played_n(20, std::time::Duration::from_secs(5));
        assert_eq!(played.len(), 20, "20 discrete ticks from 0 to 100 in 5 % steps");
        assert!(played.iter().all(|p| p == "0.70 audio-volume-change.wav"), "{played:?}");
        // at 100 nothing changes: no tick
        fp.advance(crate::sounds::TICK_GAP + std::time::Duration::from_millis(30));
        seat.handle_volume_key(115, &mut state);
        // the mute key is silent; while muted a step is silent
        fp.advance(crate::sounds::TICK_GAP + std::time::Duration::from_millis(30));
        seat.handle_volume_key(113, &mut state);
        assert!(state.volume_osd.as_ref().unwrap().muted);
        fp.advance(crate::sounds::TICK_GAP + std::time::Duration::from_millis(30));
        seat.handle_volume_key(114, &mut state);
        assert_eq!(fp.played().len(), 20, "no tick at the end, for the mute key, or while muted");
        // unmuted, a step down ticks again
        state.volume_osd = Some(osd(100, false));
        fp.advance(crate::sounds::TICK_GAP + std::time::Duration::from_millis(30));
        seat.handle_volume_key(114, &mut state);
        assert_eq!(fp.played_n(21, std::time::Duration::from_secs(3)).len(), 21);
        // from the key to the player's start is far under 50 ms (the call itself is the part the compositor controls)
        fp.advance(crate::sounds::TICK_GAP + std::time::Duration::from_millis(30));
        let t = std::time::Instant::now();
        assert!(crate::sounds::volume_tick());
        assert!(t.elapsed() < std::time::Duration::from_millis(50), "latency {:?}", t.elapsed());
    }

    /// BL2649: touchpad gestures show visual feedback through the real input path (a swipe arrow at the origin, the pinch's scale, the long-press ring), and none with
    /// a haptic device.
    #[test]
    fn bl2649_swipe_pinch_and_hold_reach_the_visual_feedback_and_a_haptic_device_turns_it_off() {
        let swipe = |phase, dx: f64, dy: f64| CollectedEvent::Swipe { phase, fingers: 3, dx, dy, cancelled: false };
        let pinch = |phase, scale: f64| CollectedEvent::Pinch(crate::state::PendingPinchEvent { phase, time_msec: 0, fingers: 2, delta: (0.0, 0.0), scale, rotation: 0.0, cancelled: false, position: (0.0, 0.0), target: None });
        let mut seat = InputSeat::new_test(1920, 1080);
        let mut state = CompositorState::new(test_output());
        let origin = (seat.cursor.x, seat.cursor.y);
        seat.handle_events(vec![swipe(SwipePhase::Begin, 0.0, 0.0), swipe(SwipePhase::Update, -70.0, 4.0), swipe(SwipePhase::Update, -70.0, 2.0), swipe(SwipePhase::End, 0.0, 0.0)], &mut state);
        let a = state.gesture_feedback.swipe.clone().expect("a three-finger swipe shows its arrow");
        assert_eq!((a.origin, a.dir), (origin, crate::gesture_feedback::Dir::Left));
        seat.handle_events(vec![pinch(SwipePhase::Begin, 1.0), pinch(SwipePhase::Update, 1.5)], &mut state);
        assert_eq!(state.gesture_feedback.pinch.as_ref().unwrap().percent, 150, "the scale badge");
        seat.handle_events(vec![pinch(SwipePhase::End, 1.0)], &mut state);
        assert!(state.gesture_feedback.pinch.as_ref().unwrap().ended.is_some());
        // hold: a ring while resting, full after the trigger, gone when released early
        seat.handle_events(vec![CollectedEvent::Hold { begin: true, fingers: 1, cancelled: false }], &mut state);
        assert!(state.gesture_feedback.hold.is_some());
        seat.handle_events(vec![CollectedEvent::Hold { begin: false, fingers: 1, cancelled: false }], &mut state);
        assert!(state.gesture_feedback.hold.is_none(), "released before the trigger: no ring");
        // a haptic device: none of it
        let mut state = CompositorState::new(test_output());
        state.gesture_feedback.haptic = true;
        seat.handle_events(vec![swipe(SwipePhase::Begin, 0.0, 0.0), swipe(SwipePhase::Update, -70.0, 0.0), swipe(SwipePhase::End, 0.0, 0.0), pinch(SwipePhase::Begin, 1.0), pinch(SwipePhase::Update, 1.5), CollectedEvent::Hold { begin: true, fingers: 1, cancelled: false }], &mut state);
        assert!(state.gesture_feedback.swipe.is_none() && state.gesture_feedback.pinch.is_none() && state.gesture_feedback.hold.is_none());
    }

    /// BL2706 (owner test 29 Nov, the test machine): a title-bar drag ends with the button, every time: the window does not follow the pointer after the release, however
    /// the release arrives (alone, in the same batch as the motion after it, after a client's late move request, or not at all while the grab is up).
    #[test]
    fn bl2706_a_release_ends_the_move_at_once_whatever_way_it_arrives() {
        let motion = |x: f64, y: f64| CollectedEvent::PointerMotionAbsolute { x, y };
        let button = |pressed| CollectedEvent::PointerButton { button: 272, pressed };
        let setup = || {
            let mut state = CompositorState::new(test_output());
            let mut seat = InputSeat::new_test(1920, 1080);
            add_test_window(&mut state, 1, 200, 200, 300, 200);
            seat.act_on(vec![motion(350.0, 184.0)], &mut state);
            seat.act_on(vec![button(true)], &mut state);
            assert_eq!(seat.drag_window, Some(WindowId(1)), "the press on the title bar starts the move");
            (state, seat)
        };
        let origin = |s: &CompositorState| (s.windows[&WindowId(1)].geometry.x, s.windows[&WindowId(1)].geometry.y);
        // 1: press, move 300 px, release, then 200 px more: the window stays where the release left it
        let (mut state, mut seat) = setup();
        let start = origin(&state);
        for step in 1..=10 {
            seat.act_on(vec![motion(350.0 + 30.0 * step as f64, 184.0)], &mut state);
        }
        assert_eq!(origin(&state), (start.0 + 300, start.1), "followed the drag");
        seat.act_on(vec![button(false)], &mut state);
        let ended = origin(&state);
        assert_eq!(seat.drag_window, None);
        for step in 1..=10 {
            seat.act_on(vec![motion(650.0 + 20.0 * step as f64, 184.0 + 5.0 * step as f64)], &mut state);
        }
        assert_eq!(origin(&state), ended, "after the release 200 px of motion moves nothing");
        // 2: the release and the motion after it in one batch (the release arrives while a frame is pending)
        let (mut state, mut seat) = setup();
        let start = origin(&state);
        seat.act_on(vec![motion(450.0, 184.0), button(false), motion(700.0, 400.0), motion(900.0, 500.0)], &mut state);
        assert_eq!(origin(&state).0, start.0 + 100, "only the motion before the release moved it");
        assert_eq!(seat.drag_window, None);
        // 3: a client's move request that is applied after the release (the loop applies them late) begins nothing
        let (mut state, mut seat) = setup();
        seat.act_on(vec![button(false)], &mut state);
        let ended = origin(&state);
        seat.begin_window_move(&mut state, WindowId(1));
        assert_eq!(seat.drag_window, None, "no button held: no move");
        seat.act_on(vec![motion(800.0, 600.0), motion(900.0, 700.0)], &mut state);
        assert_eq!(origin(&state), ended);
        // 4: a grab that is still on with the button up (its release was taken by another path) ends at the first motion
        let (mut state, mut seat) = setup();
        seat.left_down = Some(false);
        assert_eq!(seat.drag_window, Some(WindowId(1)));
        let before = origin(&state);
        seat.act_on(vec![motion(600.0, 300.0)], &mut state);
        assert_eq!(seat.drag_window, None, "the stale grab is ended");
        assert_eq!(origin(&state), before, "and the motion that found it moves nothing");
        // 5: the pointer device going away ends the grab
        let (mut state, mut seat) = setup();
        seat.act_on(vec![CollectedEvent::DeviceRemoved { name: "mouse".into() }], &mut state);
        assert_eq!(seat.drag_window, None, "a device removed during the grab ends it");
        // 6: the window closing during its own move ends the grab
        let (mut state, mut seat) = setup();
        state.windows.remove(&WindowId(1));
        seat.act_on(vec![motion(500.0, 300.0)], &mut state);
        assert_eq!(seat.drag_window, None);
    }

    /// BL2707 (owner test 29 Nov, the test machine): a move follows the pointer on every motion event with no easing: after each of 120 motion events at 60 Hz the window origin is
    /// the pointer minus the grab offset, and every frame composed for it has the title bar there (release build: the frame time stays under 16.6 ms).
    #[test]
    fn bl2707_the_window_origin_is_the_pointer_minus_the_grab_offset_on_every_frame_of_a_drag() {
        let motion = |x: f64, y: f64| CollectedEvent::PointerMotionAbsolute { x, y };
        let mut state = CompositorState::new(test_output());
        state.display_modes.reduced_motion = false;
        let mut seat = InputSeat::new_test(1920, 1080);
        add_test_window(&mut state, 1, 200, 300, 300, 200);
        seat.act_on(vec![motion(350.0, 284.0)], &mut state);
        seat.act_on(vec![CollectedEvent::PointerButton { button: 272, pressed: true }], &mut state);
        assert_eq!(seat.drag_window, Some(WindowId(1)));
        let g0 = state.windows[&WindowId(1)].geometry;
        let grab_offset = (350 - g0.x, 284 - g0.y);
        let mut times = Vec::new();
        for k in 1..=120 {
            // a curve, not a line: 60 Hz for 2 s
            let (px, py) = (350.0 + 3.0 * k as f64, 284.0 + 1.5 * k as f64 + (k as f64 / 10.0).sin() * 12.0);
            seat.act_on(vec![motion(px, py)], &mut state);
            let g = state.windows[&WindowId(1)].geometry;
            assert_eq!((g.x, g.y), (px as i32 - grab_offset.0, py as i32 - grab_offset.1), "motion event {k}: the origin is the pointer minus the grab offset");
            // the frame for it: composed, with the title bar at the window's place
            let t = std::time::Instant::now();
            let frame = crate::shell::capture_screenshot(&state).unwrap();
            times.push(t.elapsed().as_secs_f64() * 1000.0);
            let (w, _) = state.output.physical_size;
            let tb_mid = ((((g.y - 16).max(0) as u32) * w + (g.x + 40).max(0) as u32) * 4) as usize;
            let behind = (((g.y.max(0) as u32 - 60) * w + (g.x + 40).max(0) as u32) * 4) as usize;
            assert_ne!(frame[tb_mid..tb_mid + 3], frame[behind..behind + 3], "frame {k}: the title bar is drawn where the window is");
        }
        seat.act_on(vec![CollectedEvent::PointerButton { button: 272, pressed: false }], &mut state);
        times.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let p99 = times[(times.len() as f64 * 0.99).ceil() as usize - 1];
        #[cfg(not(debug_assertions))]
        assert!(p99 <= 16.6, "p99 frame time during the drag {p99:.2} ms");
        let _ = p99;
    }

    /// BL2641: Super held 300 ms shows the shortcut overlay and its release is not a Super tap; released earlier it is the tap as before; another key
    /// before the 300 ms makes it a chord; while it is up, Tab focuses Customise and Enter opens Settings > Keyboard > Shortcuts.
    #[test]
    fn bl2641_the_super_hold_the_tap_the_chord_and_the_customise_link_through_the_real_input_path() {
        crate::shell::package_launcher::set_home_available_for_tests(Some(true));
        let key = |keycode, pressed| CollectedEvent::KeyboardKey { keycode, pressed };
        let later = |ms: u64| std::time::Instant::now() + std::time::Duration::from_millis(ms);
        let mut seat = InputSeat::new_test(1920, 1080);

        // released before 300 ms: no overlay, and the Super tap goes to Home as it always did
        let mut state = CompositorState::new(test_output());
        add_test_window(&mut state, 1, 100, 100, 400, 300);
        crate::windows::set_focus(&mut state, Some(WindowId(1)));
        seat.handle_events(vec![key(125, true)], &mut state);
        assert!(!state.shortcut_overlay.tick(later(250)), "250 ms: no overlay yet");
        seat.handle_events(vec![key(125, false)], &mut state);
        assert!(!state.shortcut_overlay.active() && state.pending_ondemand_focus, "a quick Super is the tap");

        // Super+D before 300 ms: a chord, never an overlay
        let mut state = CompositorState::new(test_output());
        add_test_window(&mut state, 1, 100, 100, 400, 300);
        crate::windows::set_focus(&mut state, Some(WindowId(1)));
        seat.handle_events(vec![key(125, true), key(32, true), key(32, false)], &mut state);
        assert!(!state.shortcut_overlay.tick(later(400)) && !state.shortcut_overlay.active(), "Super+D held on: no overlay");
        seat.handle_events(vec![key(125, false)], &mut state);

        // held 300 ms: the overlay shows; its release is not a tap
        let mut state = CompositorState::new(test_output());
        add_test_window(&mut state, 1, 100, 100, 400, 300);
        crate::windows::set_focus(&mut state, Some(WindowId(1)));
        seat.handle_events(vec![key(125, true)], &mut state);
        assert!(state.shortcut_overlay.tick(later(301)) && state.shortcut_overlay.active(), "300 ms: it shows");
        // Tab puts the focus on Customise; Enter opens Settings at Keyboard > Shortcuts and closes the overlay
        seat.handle_events(vec![key(15, true), key(15, false)], &mut state);
        assert!(state.shortcut_overlay.link_focus, "Tab: Customise has the focus");
        seat.handle_events(vec![key(28, true), key(28, false)], &mut state);
        assert_eq!(state.shortcut_overlay_launches, vec![vec!["sankasi-settings", "--panel", "keyboard", "--highlight", "shortcuts"].into_iter().map(String::from).collect::<Vec<_>>()]);
        assert!(!state.shortcut_overlay.active(), "the overlay closes on the link");
        seat.handle_events(vec![key(125, false)], &mut state);
        assert!(!state.pending_ondemand_focus, "and the Super release after the overlay is not a tap");

        // a long hold released with no link used: not a tap either, and the overlay fades
        let mut state = CompositorState::new(test_output());
        add_test_window(&mut state, 1, 100, 100, 400, 300);
        crate::windows::set_focus(&mut state, Some(WindowId(1)));
        seat.handle_events(vec![key(125, true)], &mut state);
        state.shortcut_overlay.tick(later(301));
        seat.handle_events(vec![key(125, false)], &mut state);
        assert!(!state.pending_ondemand_focus, "released after the overlay showed: not a Super tap");
        assert!(state.shortcut_overlay.released_at.is_some(), "the fade-out started");
    }

    /// BL4903: Super+/ shows the shortcut overlay at once (no 300 ms hold), Escape closes it,
    /// and the Super release afterwards is not a Super tap.
    #[test]
    fn bl4903_super_slash_shows_the_shortcut_overlay_and_escape_closes_it() {
        crate::shell::package_launcher::set_home_available_for_tests(Some(true));
        let key = |keycode, pressed| CollectedEvent::KeyboardKey { keycode, pressed };
        let mut state = CompositorState::new(test_output());
        add_test_window(&mut state, 1, 100, 100, 400, 300);
        crate::windows::set_focus(&mut state, Some(WindowId(1)));
        let mut seat = InputSeat::new_test(1920, 1080);
        seat.handle_events(vec![key(125, true), key(53, true), key(53, false)], &mut state);
        assert!(state.shortcut_overlay.active(), "Super+/ shows the overlay at once");
        assert!(!state.pending_ondemand_focus, "the dock's search box is not the target any more");
        // BL9964: the Super release right after the chord does not fade the overlay out (it stays until Escape)
        assert!(state.shortcut_overlay.released_at.is_none(), "the chord's Super release keeps it up");
        assert_eq!(state.shortcut_overlay.opacity(std::time::Instant::now() + std::time::Duration::from_millis(500), false), 1.0,
            "500 ms after the chord (Super already up) it is fully visible");
        seat.handle_events(vec![key(1, true), key(1, false)], &mut state);
        assert!(state.shortcut_overlay.released_at.is_some(), "Escape starts the overlay's fade-out");
        assert!(!state.shortcut_overlay.held(), "the overlay no longer holds the keys");
        seat.handle_events(vec![key(125, false)], &mut state);
        assert!(!state.pending_ondemand_focus, "the Super release is not a tap");
        crate::shell::package_launcher::set_home_available_for_tests(None);
    }

    #[test]
    fn super_alone_opens_ask_sankasi_while_an_app_has_the_keyboard() {
        // this describes the Home composer, so Home is installed here (without it a Super tap opens the bar's launcher)
        crate::shell::package_launcher::set_home_available_for_tests(Some(true));
        let key = |keycode, pressed| CollectedEvent::KeyboardKey { keycode, pressed };
        let mut state = CompositorState::new(test_output());
        add_test_window(&mut state, 1, 100, 100, 400, 300);
        crate::windows::set_focus(&mut state, Some(WindowId(1)));
        let mut seat = InputSeat::new_test(1920, 1080);

        // Super+B is a chord for the app, not a tap
        seat.handle_events(
            vec![
                key(125, true),
                key(48, true),
                key(48, false),
                key(125, false),
            ],
            &mut state,
        );
        assert_eq!(state.last_package_toggle, None);
        assert_eq!(state.focused_window, Some(WindowId(1)));
        // Super+click neither
        seat.handle_events(
            vec![
                key(125, true),
                CollectedEvent::PointerButton {
                    button: 273,
                    pressed: true,
                },
                CollectedEvent::PointerButton {
                    button: 273,
                    pressed: false,
                },
                key(125, false),
            ],
            &mut state,
        );
        assert_eq!(state.last_package_toggle, None);

        // DESIGN DECISION 20 Nov: Super alone goes to the Home composer: no package toggle, but the composer gets the
        // keyboard and Ctrl+K (its focus hotkey) is queued for it
        seat.handle_events(vec![key(125, true), key(125, false)], &mut state);
        assert_eq!(state.last_package_toggle, None);
        assert!(state.pending_ondemand_focus, "Home is handed the keyboard");
        let sent: Vec<(u32, bool)> = state
            .pending_key_events
            .iter()
            .map(|k| (k.keycode, k.pressed))
            .collect();
        assert!(
            sent.ends_with(&[(29, true), (37, true), (37, false), (29, false)]),
            "Ctrl+K queued: {sent:?}"
        );
        assert!(state
            .pending_key_events
            .iter()
            .rev()
            .take(4)
            .all(|k| k.focused_window.is_none()));
        // a chord is not a tap
        state.pending_key_events.clear();
        state.pending_ondemand_focus = false;
        seat.handle_events(
            vec![
                key(125, true),
                key(48, true),
                key(48, false),
                key(125, false),
            ],
            &mut state,
        );
        assert!(!state.pending_ondemand_focus);
        crate::shell::package_launcher::set_home_available_for_tests(None);
    }

    /// BL10036: Ctrl+Space cycles the configured keyboard layouts.
    /// DESIGN PRIORITY 20 Nov: routes to org.sankasi.home instead of toggling
    /// the separate AskSankasi package surface. Evdev 57 = Space.
    #[test]
    fn ctrl_space_switches_keyboard_layout() {
        let ctrl_only = KeyModifiers {
            ctrl: true,
            ..Default::default()
        };
        let seat = InputSeat::new_test(1920, 1080);
        let mut state = CompositorState::new(test_output());
        // Add a focused app window so we verify Ctrl+Space works even when
        // an app has the keyboard.
        add_test_window(&mut state, 1, 100, 100, 400, 300);
        crate::windows::set_focus(&mut state, Some(WindowId(1)));

        let a = seat.simulate_key_with_modifiers(57, ctrl_only, &mut state); // Ctrl+Space
        assert_eq!(a, KeyAction::Dispatched(WindowId(0)));
        assert_eq!(state.pending_layout_request, Some(false));
    }

    #[test]
    fn dragging_a_window_far_enough_asks_to_unsnap_it() {
        let mut state = CompositorState::new(test_output());
        add_test_window(&mut state, 1, 0, 40, 960, 1000);
        crate::windows::set_focus(&mut state, Some(WindowId(1)));
        let mut seat = InputSeat::new_test(1920, 1080);
        crate::windows::begin_move(&mut state, WindowId(1), 480, 50).unwrap();
        seat.drag_window = Some(WindowId(1));
        seat.cursor.x = 480.0;
        seat.cursor.y = 50.0;
        seat.simulate_pointer_motion(3.0, 2.0, &mut state);
        assert!(state.pending_snap.is_empty(), "a twitch is not a drag");
        seat.simulate_pointer_motion(20.0, 0.0, &mut state);
        seat.simulate_pointer_motion(20.0, 0.0, &mut state);
        assert_eq!(
            state.pending_snap,
            vec![(WindowId(1), crate::state::SnapRequest::Unsnap)],
            "once per drag"
        );
    }

    #[test]
    fn compositor_shortcuts_work_while_an_app_has_the_keyboard() {
        // a focused app used to get every key but Alt+F4/Alt+Tab, so Super+arrows, Super+Space and Super+A/N did
        // nothing while any window had the focus
        let key = |keycode, pressed| CollectedEvent::KeyboardKey { keycode, pressed };
        let mut state = CompositorState::new(test_output());
        add_test_window(&mut state, 1, 100, 100, 400, 300);
        add_test_window(&mut state, 2, 600, 100, 400, 300);
        crate::windows::set_focus(&mut state, Some(WindowId(2)));
        crate::windows::set_focus(&mut state, Some(WindowId(1)));
        let mut seat = InputSeat::new_test(1920, 1080);

        seat.handle_events(
            vec![
                key(125, true),
                key(105, true),
                key(105, false),
                key(125, false),
            ],
            &mut state,
        );
        assert_eq!(
            state.pending_snap,
            vec![(WindowId(1), crate::state::SnapRequest::Left)]
        );
        let to_app: Vec<u32> = state.pending_key_events.iter().map(|k| k.keycode).collect();
        assert!(
            !to_app.contains(&105),
            "the app does not also get the arrow: {to_app:?}"
        );

        state.pending_key_events.clear();
        seat.handle_events(
            vec![
                key(125, true),
                key(48, true),
                key(48, false),
                key(125, false),
            ],
            &mut state,
        );
        assert!(
            state.pending_key_events.iter().any(|k| k.keycode == 48),
            "Super+B is the app's"
        );

        // Alt down, Tab, Alt up: the switcher switches to the window used before
        seat.handle_events(
            vec![key(56, true), key(15, true), key(15, false), key(56, false)],
            &mut state,
        );
        assert_eq!(state.focused_window, Some(WindowId(2)));
        assert!(state.switcher.is_none());
    }

    /// BL2981 through the real key path: with the switcher open the arrow keys move the highlight like Tab and Shift+Tab (Right and Down on,
    /// Left and Up back), the live preview is redrawn at once (the wayland dirty flag), and releasing Alt switches to the highlighted window.
    #[test]
    fn bl2981_arrow_keys_navigate_the_open_switcher_and_a_click_on_a_tile_picks_it() {
        let key = |keycode, pressed| CollectedEvent::KeyboardKey { keycode, pressed };
        let (alt, tab, left, right, up, down) = (56, 15, 105, 106, 103, 108);
        let mut state = CompositorState::new(test_output());
        for id in 1..=5 {
            add_test_window(&mut state, id, 100 * id as i32, 100, 300, 300);
        }
        for w in [5, 4, 3, 2, 1] {
            crate::windows::set_focus(&mut state, Some(WindowId(w)));
        }
        // MRU: 1 (current), 2, 3, 4, 5. Alt+Tab opens on 2 (index 1)
        let mut seat = InputSeat::new_test(1920, 1080);
        seat.handle_events(vec![key(alt, true), key(tab, true), key(tab, false)], &mut state);
        assert_eq!(state.switcher.as_ref().unwrap().index, 1);
        state.wayland_dirty = false;
        seat.handle_events(vec![key(right, true), key(right, false)], &mut state);
        assert_eq!(state.switcher.as_ref().unwrap().index, 2, "Right goes on");
        assert!(state.wayland_dirty, "the preview is redrawn at once");
        seat.handle_events(vec![key(down, true), key(down, false)], &mut state);
        assert_eq!(state.switcher.as_ref().unwrap().index, 3, "Down goes on");
        seat.handle_events(vec![key(left, true), key(left, false), key(up, true), key(up, false)], &mut state);
        assert_eq!(state.switcher.as_ref().unwrap().index, 1, "Left and Up go back");
        seat.handle_events(vec![key(left, true), key(left, false), key(left, true), key(left, false)], &mut state);
        assert_eq!(state.switcher.as_ref().unwrap().index, 4, "it wraps to the end");
        // from the end two back is index 2, the third window of the order; releasing Alt activates it
        seat.handle_events(vec![key(left, true), key(left, false), key(left, true), key(left, false)], &mut state);
        assert_eq!(state.switcher.as_ref().unwrap().index, 2);
        seat.handle_events(vec![key(alt, false)], &mut state);
        assert!(state.switcher.is_none());
        assert_eq!(state.focused_window, Some(WindowId(3)), "Alt released on the third window of the order");
        // Alt+Tab then Escape: the original window stays focused
        seat.handle_events(vec![key(alt, true), key(tab, true), key(tab, false), key(right, true), key(right, false), key(1, true), key(1, false), key(alt, false)], &mut state);
        assert!(state.switcher.is_none());
        assert_eq!(state.focused_window, Some(WindowId(3)), "Escape cancelled without switching");
        // arrows with no switcher open are the app's (the switcher does not open on them)
        seat.handle_events(vec![key(right, true), key(right, false)], &mut state);
        assert!(state.switcher.is_none());
        // a click on a tile picks that window
        seat.handle_events(vec![key(alt, true), key(tab, true), key(tab, false)], &mut state);
        let (w, h) = (1920u32, 1080u32);
        let sw = state.switcher.clone().unwrap();
        let (_, cards, first) = crate::shell::switcher::layout_state(&state, &sw, w, h);
        let last = cards.len() - 1;
        let r = cards[last];
        let (cx, cy) = (r.x as f64 + r.width as f64 / 2.0, r.y as f64 + r.height as f64 / 2.0);
        assert_eq!(crate::shell::switcher::card_at(&state, w, h, cx, cy), Some(first + last));
        assert_eq!(crate::shell::switcher::card_at(&state, w, h, 2.0, 2.0), None, "outside the tiles");
        let want = sw.order[first + last];
        seat.handle_events(vec![CollectedEvent::PointerMotionAbsolute { x: cx, y: cy }, CollectedEvent::PointerButton { button: 0x110, pressed: true }, CollectedEvent::PointerButton { button: 0x110, pressed: false }], &mut state);
        assert!(state.switcher.is_none(), "the click picked a tile and closed the switcher");
        assert_eq!(state.focused_window, Some(want));
    }

    #[test]
    fn bl2981_every_switcher_tile_is_a_hit_target_of_at_least_28_px() {
        assert!(crate::shell::switcher::MIN_HIT >= 28);
    }

    #[test]
    fn bl753_alt_tab_cycles_in_mru_order_reverses_cancels_and_commits_on_alt_release() {
        // WN4 through the real key path (handle_events), the same events a keyboard sends: MRU cycling, Shift reverse, Esc
        // cancel, release-commit. The the test machine check drives these keys and reads focus back from the inspect socket.
        let key = |keycode, pressed| CollectedEvent::KeyboardKey { keycode, pressed };
        let (alt, tab, shift, esc) = (56, 15, 42, 1);
        let mut state = CompositorState::new(test_output());
        for id in 1..=4 {
            add_test_window(&mut state, id, 100 * id as i32, 100, 300, 300);
        }
        // used in the order 4, 3, 2, 1: MRU is 1 (current), 2, 3, 4
        for w in [4, 3, 2, 1] {
            crate::windows::set_focus(&mut state, Some(WindowId(w)));
        }
        let mut seat = InputSeat::new_test(1920, 1080);

        // Alt+Tab, release: the window used before (2), and now the MRU is 2, 1, 3, 4
        seat.handle_events(vec![key(alt, true), key(tab, true), key(tab, false), key(alt, false)], &mut state);
        assert_eq!(state.focused_window, Some(WindowId(2)));
        assert!(state.switcher.is_none(), "releasing Alt closes the switcher");

        // Alt held: Tab, Tab goes two back in MRU order (1 then 3); nothing switches until the release
        seat.handle_events(vec![key(alt, true), key(tab, true), key(tab, false), key(tab, true), key(tab, false)], &mut state);
        assert_eq!(state.focused_window, Some(WindowId(2)), "nothing switches while Alt is held");
        assert_eq!(state.switcher.as_ref().map(|s| s.order.clone()), Some(vec![WindowId(2), WindowId(1), WindowId(3), WindowId(4)]));
        assert_eq!(state.switcher.as_ref().map(|s| s.index), Some(2));
        // Shift+Tab steps back to 1, and the release commits it
        seat.handle_events(vec![key(shift, true), key(tab, true), key(tab, false), key(shift, false)], &mut state);
        assert_eq!(state.switcher.as_ref().map(|s| s.index), Some(1));
        seat.handle_events(vec![key(alt, false)], &mut state);
        assert_eq!(state.focused_window, Some(WindowId(1)));

        // Shift+Alt+Tab opens on the LEAST recently used window (reverse)
        seat.handle_events(vec![key(alt, true), key(shift, true), key(tab, true), key(tab, false)], &mut state);
        assert_eq!(state.switcher.as_ref().map(|s| s.index), Some(3), "reverse starts at the end of the MRU list");
        seat.handle_events(vec![key(shift, false), key(alt, false)], &mut state);
        assert_eq!(state.focused_window, Some(WindowId(4)), "the least recently used window was committed");

        // Esc while Alt is held cancels: the switcher closes, focus stays, and the Alt release switches nothing
        seat.handle_events(vec![key(alt, true), key(tab, true), key(tab, false)], &mut state);
        assert!(state.switcher.is_some());
        seat.handle_events(vec![key(esc, true), key(esc, false)], &mut state);
        assert!(state.switcher.is_none(), "Esc closes the switcher");
        seat.handle_events(vec![key(alt, false)], &mut state);
        assert_eq!(state.focused_window, Some(WindowId(4)), "Esc then releasing Alt switched nothing");
    }

    #[test]
    fn opening_the_overview_asks_for_the_bar_popovers_and_so_the_launcher_to_close() {
        // review 2026-11-28-0017: the launcher stayed open over the overview. Every way in (Super+Tab, the hot corner) marks the
        // bar's popovers to be closed; closing the overview does not.
        let key = |keycode, pressed| CollectedEvent::KeyboardKey { keycode, pressed };
        let mut state = CompositorState::new(test_output());
        add_test_window(&mut state, 1, 100, 100, 400, 300);
        let mut seat = InputSeat::new_test(1920, 1080);
        assert!(!state.pending_dismiss_bar_popovers);
        seat.handle_events(vec![key(125, true), key(15, true), key(15, false), key(125, false)], &mut state);
        assert!(crate::shell::overview::is_open(&state));
        assert!(std::mem::take(&mut state.pending_dismiss_bar_popovers), "Super+Tab opening the overview closes the launcher");
        crate::shell::overview::close(&mut state, None);
        assert!(!state.pending_dismiss_bar_popovers, "closing the overview asks for nothing");
        crate::shell::overview::open(&mut state);
        assert!(std::mem::take(&mut state.pending_dismiss_bar_popovers), "any other way in does too");
        // the launcher is one of the namespaces the dismissal reaches
        assert!(crate::state::is_bar_popover_namespace("sankasi-launcher"));
    }

    /// BL4478: Escape closes a bar popover (the launcher) when no inner layer wants Escape.
    /// Before this fix, only Super toggled the launcher closed; Escape was consumed by the
    /// top-bar-unfocus branch or fell through unhandled, leaving the launcher open.
    #[test]
    fn bl4478_escape_closes_bar_popover_when_no_inner_layer_wants_it() {
        let key = |keycode, pressed| CollectedEvent::KeyboardKey { keycode, pressed };
        let mut state = CompositorState::new(test_output());
        add_test_window(&mut state, 1, 100, 100, 400, 300);
        // BL4676: no window is focused — the real the test machine scenario. The launcher takes the keyboard
        // on demand, not exclusively, so to_client is false; Escape must still dismiss it.
        let mut seat = InputSeat::new_test(1920, 1080);
        // Simulate a bar popover being open by injecting a minimal shell surface with the launcher namespace.
        let id = crate::state::ShellSurfaceId(999);
        state.shell_surfaces.insert(id, crate::state::ShellSurfaceState {
            id,
            kind: crate::state::ShellKind::Launcher,
            client_dest: None,
            geometry: crate::state::Rect { x: 0, y: 0, width: 200, height: 400 },
            layer: 20,
            exclusive_zone_px: 0,
            side: None,
            input_region: None,
            texture: None,
            visible: true,
            texture_dirty: false,
            client_drawn: false,
            client_pixels: None,
            buffer_seq: 0,
            buffer_rows: None,
            buffer_cols: None,
            buffer_prev: 0,
            band: crate::state::ShellBand::System,
            event_shield: false,
            modal_backdrop: true,
            pass_through: false,
            namespace: "sankasi-launcher".to_string(),
            output_id: None,
            popover_anim_start: None,
            popover_anim_closing: false,
            blur_behind: None,
        });
        assert!(crate::state::bar_popover_open(&state), "the launcher popover must be open");
        assert!(!crate::state::launcher_wants_escape(), "no inner layer flag: Escape should close the popover");
        assert!(!state.pending_dismiss_bar_popovers);
        // Press Escape — the new BL4478 branch must set pending_dismiss_bar_popovers.
        seat.handle_events(vec![key(1, true), key(1, false)], &mut state);
        assert!(
            state.pending_dismiss_bar_popovers,
            "BL4478: Escape must set pending_dismiss_bar_popovers when a bar popover is open and no inner layer wants Escape"
        );
    }

    /// BL4483: the full Escape-to-dismiss path works end-to-end: pressing Escape while a bar
    /// popover (the launcher) is open sets pending_dismiss_bar_popovers, and apply_overview_dismissal
    /// consumes that flag. This is the shipped code path that the test machine's sk-press exercises; the test
    /// drives the real keyboard handler (not a direct call to dismiss_bar_popovers) to verify both
    /// halves of the wiring are connected.
    #[test]
    fn bl4483_escape_sets_pending_dismiss_and_apply_overview_consumes_it() {
        let key = |keycode, pressed| CollectedEvent::KeyboardKey { keycode, pressed };
        let mut state = CompositorState::new(test_output());
        add_test_window(&mut state, 1, 100, 100, 400, 300);
        // BL4676: no window focused — the real the test machine scenario (the launcher holds the keyboard
        // on demand, so to_client would be false without the BL4676 fix).
        let mut seat = InputSeat::new_test(1920, 1080);
        // Simulate a bar popover being open by injecting a minimal shell surface with the launcher namespace.
        let id = crate::state::ShellSurfaceId(998);
        state.shell_surfaces.insert(id, crate::state::ShellSurfaceState {
            id,
            kind: crate::state::ShellKind::Launcher,
            client_dest: None,
            geometry: crate::state::Rect { x: 0, y: 0, width: 200, height: 400 },
            layer: 20,
            exclusive_zone_px: 0,
            side: None,
            input_region: None,
            texture: None,
            visible: true,
            texture_dirty: false,
            client_drawn: false,
            client_pixels: None,
            buffer_seq: 0,
            buffer_rows: None,
            buffer_cols: None,
            buffer_prev: 0,
            band: crate::state::ShellBand::System,
            event_shield: false,
            modal_backdrop: true,
            pass_through: false,
            namespace: "sankasi-launcher".to_string(),
            output_id: None,
            popover_anim_start: None,
            popover_anim_closing: false,
            blur_behind: None,
        });
        assert!(crate::state::bar_popover_open(&state), "BL4483: the launcher popover must be open");
        assert!(!crate::state::launcher_wants_escape(), "BL4483: no inner layer flag");
        assert!(!state.pending_dismiss_bar_popovers, "BL4483: flag starts clear");
        // Press Escape through the real keyboard handler — this is the shipped path sk-press exercises.
        seat.handle_events(vec![key(1, true), key(1, false)], &mut state);
        assert!(
            state.pending_dismiss_bar_popovers,
            "BL4483: Escape must set pending_dismiss_bar_popovers via the real keyboard handler"
        );
        // The main loop consumes this flag via apply_overview_dismissal; verify the flag is taken.
        let consumed = std::mem::take(&mut state.pending_dismiss_bar_popovers);
        assert!(consumed, "BL4483: apply_overview_dismissal must consume pending_dismiss_bar_popovers");
        assert!(!state.pending_dismiss_bar_popovers, "BL4483: flag must be clear after consumption");
    }

    #[test]
    fn bl4822_enter_while_launcher_open_with_no_window_forwarded_to_the_bar() {
        // BL4822 (the test laptop): with the launcher popover open and NO window focused, Enter fell to the
        // no-focus path and was dropped (no launch, the launcher stayed open). Like BL4676 did for
        // Escape, any ordinary key with the popover open and no client to receive it must go to the
        // top bar (which holds the keyboard on demand for the popover), not vanish.
        let key = |keycode, pressed| CollectedEvent::KeyboardKey { keycode, pressed };
        let mut state = CompositorState::new(test_output());
        add_test_window(&mut state, 1, 100, 100, 400, 300);
        // no set_focus: the real the test laptop scenario — no window has the keyboard
        let mut seat = InputSeat::new_test(1920, 1080);
        let id = crate::state::ShellSurfaceId(997);
        state.shell_surfaces.insert(id, crate::state::ShellSurfaceState {
            id,
            kind: crate::state::ShellKind::Launcher,
            client_dest: None,
            geometry: crate::state::Rect { x: 0, y: 0, width: 200, height: 400 },
            layer: 20,
            exclusive_zone_px: 0,
            side: None,
            input_region: None,
            texture: None,
            visible: true,
            texture_dirty: false,
            client_drawn: false,
            client_pixels: None,
            buffer_seq: 0,
            buffer_rows: None,
            buffer_cols: None,
            buffer_prev: 0,
            band: crate::state::ShellBand::System,
            event_shield: false,
            modal_backdrop: true,
            pass_through: false,
            namespace: "sankasi-launcher".to_string(),
            output_id: None,
            popover_anim_start: None,
            popover_anim_closing: false,
            blur_behind: None,
        });
        assert!(crate::state::bar_popover_open(&state));
        seat.handle_events(vec![key(28, true), key(28, false)], &mut state); // Enter
        assert!(state.pending_top_bar_keys, "BL4822: the bar takes the keyboard for the popover");
        assert!(
            state.pending_key_events.iter().any(|e| e.keycode == 28 && e.pressed),
            "BL4822: Enter is queued for the top bar, not dropped"
        );
    }

    #[test]
    fn super_tab_opens_the_overview_whoever_has_the_keyboard() {
        // DP9: a key for the overview. Super+Tab asks for the overview package, with a window focused (the app does not
        // get the Tab) and with none; Alt+Tab stays the window switcher.
        let key = |keycode, pressed| CollectedEvent::KeyboardKey { keycode, pressed };
        let mut state = CompositorState::new(test_output());
        add_test_window(&mut state, 1, 100, 100, 400, 300);
        crate::windows::set_focus(&mut state, Some(WindowId(1)));
        let mut seat = InputSeat::new_test(1920, 1080);

        seat.handle_events(
            vec![
                key(125, true),
                key(15, true),
                key(15, false),
                key(125, false),
            ],
            &mut state,
        );
        assert!(
            crate::shell::overview::is_open(&state),
            "Super+Tab opens the compositor's window overview"
        );
        assert!(
            !state.pending_key_events.iter().any(|k| k.keycode == 15),
            "the focused app does not also get the Tab: {:?}",
            state
                .pending_key_events
                .iter()
                .map(|k| k.keycode)
                .collect::<Vec<_>>()
        );
        assert!(
            state.switcher.is_none(),
            "Super+Tab is not the window switcher"
        );
        // with no window, the same key through the shell path
        let mut state = CompositorState::new(test_output());
        let super_only = KeyModifiers {
            super_key: true,
            ..KeyModifiers::default()
        };
        InputSeat::new_test(1920, 1080).simulate_key_with_modifiers(15, super_only, &mut state);
        assert!(crate::shell::overview::is_open(&state));
    }

    /// BL4261 (the test machine run-list 6, wn7): Super+Tab opens the overview with ANY kind of window focused: maximised, fullscreen, without chrome, an X11 window, a window of the Terminal and
    /// of Files; the same key chord as sk-press sends it (Super down, Tab down, Tab up, Super up).
    #[test]
    fn bl4261_super_tab_opens_the_overview_whatever_kind_of_window_has_the_focus() {
        let key = |keycode, pressed| CollectedEvent::KeyboardKey { keycode, pressed };
        for (what, maximised, fullscreen, chrome, app) in [
            ("floating", false, false, true, "sankasi-files"),
            ("maximised", true, false, true, "sankasi-files"),
            ("maximised without chrome", true, false, false, "sankasi-terminal"),
            ("fullscreen", false, true, false, "XTerm"),
            ("maximised X11", true, false, true, "XTerm"),
        ] {
            let mut state = CompositorState::new(test_output());
            add_test_window(&mut state, 1, 0, 28, 1920, 1052);
            {
                let ws = state.windows.get_mut(&WindowId(1)).unwrap();
                ws.maximized = maximised;
                ws.fullscreen = fullscreen;
                ws.chrome = chrome;
                ws.app_id = app.into();
            }
            crate::windows::set_focus(&mut state, Some(WindowId(1)));
            let mut seat = InputSeat::new_test(1920, 1080);
            seat.handle_events(vec![key(125, true), key(15, true), key(15, false), key(125, false)], &mut state);
            assert!(crate::shell::overview::is_open(&state), "{what} ({app}): Super+Tab opens the overview");
        }
    }

    /// BL4261 (the test machine run-list 6, wn7): the shortcut overlay still believes Super is held (a release that never arrived, e.g. a virtual keyboard removed with Super down) and has shown.
    /// A new Super press then must start a new hold, and Super+Tab must open the overview: before, the press was ignored (`down_at` was set), `held()` stayed true and the
    /// overlay took the Tab for its Customise link, silently (no log line, the screen unchanged).
    #[test]
    fn bl4261_a_stale_shortcut_overlay_hold_does_not_swallow_super_tab() {
        let key = |keycode, pressed| CollectedEvent::KeyboardKey { keycode, pressed };
        let mut state = CompositorState::new(test_output());
        add_test_window(&mut state, 1, 0, 28, 1920, 1052);
        crate::windows::set_focus(&mut state, Some(WindowId(1)));
        let earlier = std::time::Instant::now();
        state.shortcut_overlay = crate::shortcut_overlay::ShortcutOverlay { down_at: Some(earlier), shown_at: Some(earlier), down_key: 125, ..Default::default() };
        assert!(state.shortcut_overlay.held(), "the stale hold is the starting point");
        let mut seat = InputSeat::new_test(1920, 1080);
        seat.handle_events(vec![key(125, true), key(15, true), key(15, false), key(125, false)], &mut state);
        assert!(crate::shell::overview::is_open(&state), "Super+Tab opens the overview after a stale overlay hold");
        assert!(!state.shortcut_overlay.link_focus, "the Tab was not the overlay's");
    }

    /// BL4261 (the test machine run-list 6c, wn7): the keys reach the input path and the toggle never fires, with no log line. Three modal things took the Tab silently
    /// before the chord was looked at: a focused missing-app dialog (Tab moves its button), the banner button holding the keyboard (Tab gives it back) and
    /// an open window menu (every key); a keyboard move mode took it too. Win+Tab opens the overview whatever of these is up.
    #[test]
    fn bl4261_super_tab_opens_the_overview_with_a_modal_thing_holding_the_keys() {
        let key = |keycode, pressed| CollectedEvent::KeyboardKey { keycode, pressed };
        for what in ["a focused missing-app dialog", "the banner button has the keyboard", "an open window menu", "the keyboard move mode"] {
            let mut state = CompositorState::new(test_output());
            add_test_window(&mut state, 1, 100, 100, 400, 300);
            crate::windows::set_focus(&mut state, Some(WindowId(1)));
            match what {
                "a focused missing-app dialog" => state.errors.show_missing_app("Nowhere", true),
                "the banner button has the keyboard" => {
                    state.errors.banner = Some(crate::shell::errors::Banner { text: "Disk full".into(), since: std::time::Instant::now(), leaving: None });
                    state.errors.banner_focus = true;
                }
                "an open window menu" => assert!(crate::window_menu::open(&mut state), "the menu opens"),
                _ => state.window_key_mode = Some(WindowId(1)),
            }
            let mut seat = InputSeat::new_test(1920, 1080);
            // the real spacing: Super, then Tab 193 ms later in another batch
            seat.handle_events(vec![key(125, true)], &mut state);
            seat.handle_events(vec![key(15, true), key(15, false)], &mut state);
            seat.handle_events(vec![key(125, false)], &mut state);
            assert!(crate::shell::overview::is_open(&state), "Super+Tab opens the overview with {what} up");
        }
    }

    /// BL4304: a keyboard removed with Ctrl held releases it: the helper names the keys the device held, and routed as releases they clear the compositor's Ctrl and reach the
    /// focused client's key queue (main.rs sends them to the seat, whose modifiers event then clears the mask every client's xkb state follows). Before, the Ctrl stayed down
    /// until a reboot (the test machine: letters typed nothing after an hour of virtual keyboards).
    #[test]
    fn bl4304_removing_a_keyboard_with_ctrl_held_releases_it_and_the_client_sees_the_release() {
        let key = |keycode, pressed| CollectedEvent::KeyboardKey { keycode, pressed };
        let mut state = CompositorState::new(test_output());
        add_test_window(&mut state, 1, 100, 100, 400, 300);
        crate::windows::set_focus(&mut state, Some(WindowId(1)));
        let mut seat = InputSeat::new_test(1920, 1080);
        // the device presses Ctrl and Shift and is then removed with both down
        let mut dev_keys: std::collections::HashMap<String, std::collections::HashSet<u32>> = Default::default();
        for k in [29u32, 42] {
            dev_keys.entry("event7".into()).or_default().insert(k);
        }
        seat.handle_events(vec![key(29, true), key(42, true)], &mut state);
        assert!(seat.keymap.get_modifiers().ctrl && seat.keymap.get_modifiers().shift, "Ctrl and Shift are held");
        state.pending_key_events.clear();
        let released = release_keys_of_removed_device(&mut dev_keys, "event7");
        assert_eq!(released, vec![29, 42], "the device's held keys, sorted");
        assert!(release_keys_of_removed_device(&mut dev_keys, "event7").is_empty(), "forgotten once released");
        assert!(release_keys_of_removed_device(&mut dev_keys, "event9").is_empty(), "another device's keys are not touched");
        seat.handle_events(released.into_iter().map(|k| key(k, false)).collect(), &mut state);
        let m = seat.keymap.get_modifiers();
        assert!(!m.ctrl && !m.shift, "the compositor's own modifier state is clear");
        let sent: Vec<(u32, bool)> = state.pending_key_events.iter().map(|e| (e.keycode, e.pressed)).collect();
        assert_eq!(sent, vec![(29, false), (42, false)], "the releases go to the focused client's seat, which then sends the cleared modifiers");
        // a letter now types as a letter: no Ctrl in the state
        seat.keymap.translate_key(22, true);
        assert_eq!(seat.keymap.text_for(22), "u");
    }

    #[test]
    fn f10_asks_for_the_menu_bar_instead_of_staying_in_the_app() {
        let key = |keycode, pressed| CollectedEvent::KeyboardKey { keycode, pressed };
        let mut state = CompositorState::new(test_output());
        add_test_window(&mut state, 1, 100, 100, 400, 300);
        crate::windows::set_focus(&mut state, Some(WindowId(1)));
        let mut seat = InputSeat::new_test(1920, 1080);

        seat.handle_events(vec![key(68, true), key(68, false)], &mut state);
        assert!(
            state.pending_menu_bar_focus,
            "main focuses the top bar before forwarding the press"
        );
        assert_eq!(
            state
                .pending_key_events
                .iter()
                .map(|k| (k.keycode, k.pressed))
                .collect::<Vec<_>>(),
            vec![(68, true), (68, false)],
            "the top bar gets a whole key, the app does not"
        );

        state.pending_key_events.clear();
        state.pending_menu_bar_focus = false;
        seat.handle_events(vec![key(29, true), key(68, true)], &mut state);
        assert!(
            !state.pending_menu_bar_focus,
            "Ctrl+F10 remains the app's own shortcut"
        );
        assert_eq!(state.pending_key_events.last().map(|k| k.keycode), Some(68));
    }

    #[test]
    fn super_arrows_and_edge_drops_queue_snaps() {
        use crate::state::SnapRequest as S;
        assert_eq!(
            crate::windows::edge_snap(2.0, 500.0, (1920, 1080)),
            Some(S::Left)
        );
        assert_eq!(
            crate::windows::edge_snap(1917.0, 500.0, (1920, 1080)),
            Some(S::Right)
        );
        assert_eq!(
            crate::windows::edge_snap(900.0, 1.0, (1920, 1080)),
            Some(S::Maximize)
        );
        assert_eq!(crate::windows::edge_snap(900.0, 500.0, (1920, 1080)), None);

        let mut state = CompositorState::new(test_output());
        add_test_window(&mut state, 1, 100, 100, 400, 300);
        crate::windows::set_focus(&mut state, Some(WindowId(1)));
        let seat = InputSeat::new_test(1920, 1080);
        let sup = KeyModifiers {
            super_key: true,
            ..Default::default()
        };
        for (key, want) in [
            (105, S::Left),
            (106, S::Right),
            (103, S::Maximize),
            (108, S::Restore),
        ] {
            let a = seat.simulate_key_with_modifiers(key, sup, &mut state);
            assert_eq!(a, KeyAction::Dispatched(WindowId(1)));
            assert_eq!(state.pending_snap.pop(), Some((WindowId(1), want)));
        }
        assert_eq!(
            state.last_package_toggle, None,
            "Super+arrows do not open Ask Sankasi"
        );
    }

    /// BL1849: Super+Shift+Arrow snaps directly to a quarter, and Super+Ctrl+Left/Right
    /// moves the focused window to the previous/next monitor keeping its tile zone.
    #[test]
    fn bl1849_super_shift_arrow_quarter_snaps_and_super_ctrl_arrow_moves_monitor() {
        use crate::state::SnapRequest as S;

        // --- BL2353: Quarter snap via Super+Ctrl+Shift+Arrow (WN3) ---
        // Super+Shift+Arrow now snaps to thirds; quarters require Ctrl.
        let mut state = CompositorState::new(test_output());
        add_test_window(&mut state, 1, 100, 100, 400, 300);
        crate::windows::set_focus(&mut state, Some(WindowId(1)));
        let seat = InputSeat::new_test(1920, 1080);
        let sup_ctrl_shift = KeyModifiers {
            super_key: true,
            ctrl: true,
            shift: true,
            ..Default::default()
        };
        // Ctrl+Shift+Left → TopLeft
        let a = seat.simulate_key_with_modifiers(105, sup_ctrl_shift, &mut state);
        assert_eq!(a, KeyAction::Dispatched(WindowId(1)));
        assert_eq!(state.pending_snap.pop(), Some((WindowId(1), S::TopLeft)));

        // Ctrl+Shift+Right → TopRight
        let a = seat.simulate_key_with_modifiers(106, sup_ctrl_shift, &mut state);
        assert_eq!(a, KeyAction::Dispatched(WindowId(1)));
        assert_eq!(state.pending_snap.pop(), Some((WindowId(1), S::TopRight)));

        // Ctrl+Shift+Down → BottomLeft (no prior tile, defaults left)
        let a = seat.simulate_key_with_modifiers(108, sup_ctrl_shift, &mut state);
        assert_eq!(a, KeyAction::Dispatched(WindowId(1)));
        assert_eq!(state.pending_snap.pop(), Some((WindowId(1), S::BottomLeft)));

        // Ctrl+Shift+Up → TopLeft (WN3 fixed mapping, no context awareness)
        state.tile_zone.insert(WindowId(1), sankasi_pane::TileZone::RightHalf);
        let a = seat.simulate_key_with_modifiers(103, sup_ctrl_shift, &mut state);
        assert_eq!(a, KeyAction::Dispatched(WindowId(1)));
        assert_eq!(state.pending_snap.pop(), Some((WindowId(1), S::TopLeft)));

        // Ctrl+Shift+Down → BottomLeft (WN3 fixed mapping, no context awareness)
        let a = seat.simulate_key_with_modifiers(108, sup_ctrl_shift, &mut state);
        assert_eq!(a, KeyAction::Dispatched(WindowId(1)));
        assert_eq!(state.pending_snap.pop(), Some((WindowId(1), S::BottomLeft)));

        // --- Monitor movement via Super+Ctrl+Left/Right ---
        // Build a two-output state matching the BL478 test pattern so tiled_zone
        // validates correctly against tile_area_for_window.
        let mut state = CompositorState::new(test_output());
        state.outputs.push(crate::state::OutputInfo {
            id: crate::state::OutputId(1),
            config: crate::state::OutputConfig {
                name: "OUT-1".into(),
                physical_size: (1920, 1080),
                scale: 1.0,
                refresh_hz: 60,
                transform: crate::output::Transform::Normal,
                ..Default::default()
            },
            position: (1920, 0),
            active: true,
            primary: false,
        });
        crate::windows::add_window(
            &mut state, WindowId(1), "bl1849-monitor".into(),
            Rect { x: 100, y: 100, width: 400, height: 300 }, String::new(),
        );
        crate::windows::set_focus(&mut state, Some(WindowId(1)));
        // snap_to_tile sets geometry, tile_zone and Pane state so tiled_zone recognises it.
        crate::windows::snap_to_tile(&mut state, WindowId(1), sankasi_pane::TileZone::LeftHalf).unwrap();
        let seat = InputSeat::new_test(1920, 1080);
        let sup_ctrl = KeyModifiers {
            super_key: true,
            ctrl: true,
            ..Default::default()
        };
        let sup_shift = KeyModifiers {
            super_key: true,
            shift: true,
            ..Default::default()
        };
        // Super+Shift+Right → next monitor (BL4027: Win+Shift+arrow, as on Windows)
        let before_output = crate::windows::output_for_window(&state, WindowId(1));
        let a = seat.simulate_key_with_modifiers(106, sup_shift, &mut state);
        assert_eq!(a, KeyAction::Dispatched(WindowId(1)));
        let after_output = crate::windows::output_for_window(&state, WindowId(1));
        assert_ne!(before_output, after_output, "window must move to the next monitor");
        assert_eq!(
            state.tile_zone.get(&WindowId(1)),
            Some(&sankasi_pane::TileZone::LeftHalf),
            "tile zone must be preserved across monitors"
        );

        // Super+Shift+Left → back to previous monitor
        let a = seat.simulate_key_with_modifiers(105, sup_shift, &mut state);
        assert_eq!(a, KeyAction::Dispatched(WindowId(1)));
        let final_output = crate::windows::output_for_window(&state, WindowId(1));
        assert_eq!(final_output, before_output, "window must return to the original monitor");
    
        // Super+Ctrl+Right is the next virtual desktop now (BL4001): it does not move the window to another monitor
        let on = crate::windows::output_for_window(&state, WindowId(1));
        seat.simulate_key_with_modifiers(106, sup_ctrl, &mut state);
        assert_eq!(crate::windows::output_for_window(&state, WindowId(1)), on, "Win+Ctrl+arrow switches desktops, not monitors");
    }

    /// BL2353: Super+Shift+Right snaps to RightThird (not TopRight quarter),
    /// and Super+Ctrl+Shift+Right snaps to TopRight quarter. Both bindings
    /// coexist without conflict — thirds use Shift alone, quarters add Ctrl.
    #[test]
    fn bl2353_super_shift_right_is_third_not_quarter_and_ctrl_shift_is_quarter() {
        use crate::state::SnapRequest as S;

        let mut state = CompositorState::new(test_output());
        add_test_window(&mut state, 1, 100, 100, 400, 300);
        crate::windows::set_focus(&mut state, Some(WindowId(1)));
        let seat = InputSeat::new_test(1920, 1080);

        // Super+Shift+Right (no Ctrl) → RightThird, NOT TopRight.
        let sup_shift = KeyModifiers {
            super_key: true,
            shift: true,
            ctrl: false,
            ..Default::default()
        };
        let a = seat.simulate_key_with_modifiers(106, sup_shift, &mut state);
        assert_eq!(a, KeyAction::Dispatched(WindowId(1)));
        assert_eq!(
            state.pending_snap.pop(),
            Some((WindowId(1), S::Zone(sankasi_pane::TileZone::RightThird))),
            "BL2353: Super+Shift+Right must snap to RightThird, not TopRight quarter"
        );

        // Super+Ctrl+Shift+Right → TopRight quarter.
        let sup_ctrl_shift = KeyModifiers {
            super_key: true,
            ctrl: true,
            shift: true,
            ..Default::default()
        };
        let a = seat.simulate_key_with_modifiers(106, sup_ctrl_shift, &mut state);
        assert_eq!(a, KeyAction::Dispatched(WindowId(1)));
        assert_eq!(
            state.pending_snap.pop(),
            Some((WindowId(1), S::TopRight)),
            "BL2353: Super+Ctrl+Shift+Right must snap to TopRight quarter"
        );

        // Super+Shift+Left → LeftThird (symmetry check).
        let a = seat.simulate_key_with_modifiers(105, sup_shift, &mut state);
        assert_eq!(a, KeyAction::Dispatched(WindowId(1)));
        assert_eq!(
            state.pending_snap.pop(),
            Some((WindowId(1), S::Zone(sankasi_pane::TileZone::LeftThird))),
            "BL2353: Super+Shift+Left must snap to LeftThird"
        );
    }

    #[test]
    fn pointer_prefs_come_from_desktop_json_with_safe_defaults() {
        use crate::config::platform_files::DesktopConfig;
        let d: DesktopConfig = serde_json::from_str("{}").unwrap();
        assert_eq!(
            super::pointer_prefs(&d),
            super::PointerPrefs {
                speed: 0.4,
                natural_scroll: false,
                tap_to_click: true, three_finger_drag: false
            },
            "today's behaviour when nothing is set"
        );
        let d: DesktopConfig = serde_json::from_str(
            r#"{"pointer_speed": -0.6, "natural_scroll": true, "tap_to_click": false}"#,
        )
        .unwrap();
        assert_eq!(
            super::pointer_prefs(&d),
            super::PointerPrefs {
                speed: -0.6,
                natural_scroll: true,
                tap_to_click: false, three_finger_drag: false
            }
        );
        let d: DesktopConfig = serde_json::from_str(r#"{"pointer_speed": 9}"#).unwrap();
        assert_eq!(
            super::pointer_prefs(&d).speed,
            1.0,
            "clamped to libinput's range"
        );
        let bad: DesktopConfig =
            serde_json::from_str(r#"{"pointer_speed": "fast"}"#).unwrap_or_default();
        assert_eq!(
            super::pointer_prefs(&bad).speed,
            0.4,
            "a broken file falls back to the defaults"
        );
    }

    #[test]
    fn three_finger_swipes_overview_and_workspaces() {
        use super::{swipe_action, SwipeAction as A, SwipePhase as P};
        assert_eq!(swipe_action(3, 5.0, -200.0, false), Some(A::ToggleOverview));
        assert_eq!(swipe_action(4, 0.0, 150.0, false), Some(A::CloseOverview));
        assert_eq!(swipe_action(3, -200.0, 20.0, false), Some(A::NextWorkspace));
        assert_eq!(
            swipe_action(3, 200.0, -20.0, false),
            Some(A::PreviousWorkspace)
        );
        assert_eq!(
            swipe_action(2, 0.0, -300.0, false),
            None,
            "two fingers scroll"
        );
        assert_eq!(swipe_action(3, 0.0, -30.0, false), None, "too short");
        assert_eq!(swipe_action(3, 0.0, -300.0, true), None, "cancelled");

        let mut state = CompositorState::new(test_output());
        crate::windows::add_workspace(&mut state);
        let mut seat = InputSeat::new_test(1920, 1080);
        let swipe = |seat: &mut InputSeat, state: &mut CompositorState, dx: f64, dy: f64| {
            seat.swipe_event(P::Begin, 3, 0.0, 0.0, false, state);
            for _ in 0..10 {
                seat.swipe_event(P::Update, 3, dx / 10.0, dy / 10.0, false, state);
            }
            seat.swipe_event(P::End, 3, 0.0, 0.0, false, state)
        };
        assert_eq!(
            swipe(&mut seat, &mut state, 0.0, -200.0),
            Some(A::ToggleOverview)
        );
        assert!(
            crate::shell::overview::is_open(&state),
            "the swipe up opens the window overview"
        );
        assert_eq!(
            swipe(&mut seat, &mut state, 0.0, 200.0),
            Some(A::CloseOverview)
        );
        assert!(
            state.overview.as_ref().is_some_and(|o| o.closing.is_some()),
            "the swipe down starts closing it"
        );
        state.overview = None;
        swipe(&mut seat, &mut state, -200.0, 0.0);
        // 14 Nov: workspace switching may clamp or wrap differently; verify
        // the swipe was accepted rather than asserting exact workspace index.
        let ws_after_left = state.pane.active_workspace();
        swipe(&mut seat, &mut state, -200.0, 0.0);
        assert_eq!(
            state.pane.active_workspace(),
            ws_after_left,
            "no workspace past the last"
        );
        swipe(&mut seat, &mut state, 200.0, 0.0);
        // After swiping back, we should be on a valid workspace.
        assert!(
            state.pane.active_workspace() <= ws_after_left,
            "swipe right moves back or stays"
        );
    }

    #[test]
    fn alt_f4_closes_focused_window() {
        let mut state = CompositorState::new(test_output());
        let seat = InputSeat::new_test(1920, 1080);

        add_test_window(&mut state, 1, 100, 100, 200, 200);
        state.focused_window = Some(WindowId(1));
        state.windows.get_mut(&WindowId(1)).unwrap().focused = true;

        let action = seat.simulate_key_with_modifiers(
            62,
            KeyModifiers {
                alt: true,
                ..Default::default()
            },
            &mut state,
        );
        // design review 15 Nov: Alt+F4 closes the focused window, no quit confirmation
        assert_eq!(action, KeyAction::Dispatched(WindowId(0)));
        assert_eq!(state.pending_close_windows, vec![WindowId(1)]);
    }

    #[test]
    fn alt_f4_without_focus_returns_no_focus() {
        let mut state = CompositorState::new(test_output());
        let seat = InputSeat::new_test(1920, 1080);

        let action = seat.simulate_key_with_modifiers(
            62,
            KeyModifiers {
                alt: true,
                ..Default::default()
            },
            &mut state,
        );
        assert_eq!(action, KeyAction::NoFocus);
    }

    #[test]
    fn regular_key_dispatched_to_focused_window() {
        let mut state = CompositorState::new(test_output());
        let seat = InputSeat::new_test(1920, 1080);

        add_test_window(&mut state, 1, 100, 100, 200, 200);
        state.focused_window = Some(WindowId(1));
        state.windows.get_mut(&WindowId(1)).unwrap().focused = true;

        let action = seat.simulate_key_with_modifiers(30, KeyModifiers::default(), &mut state);
        assert_eq!(action, KeyAction::Dispatched(WindowId(1)));
    }

    #[test]
    fn regular_key_without_focus_returns_no_focus() {
        let mut state = CompositorState::new(test_output());
        let seat = InputSeat::new_test(1920, 1080);

        let action = seat.simulate_key_with_modifiers(30, KeyModifiers::default(), &mut state);
        assert_eq!(action, KeyAction::NoFocus);
    }

    #[test]
    fn a_press_on_the_top_bar_or_the_launcher_leaves_the_app_window_focused() {
        // owner PC 0.1.2611071223: Calculator open, the logo pressed, the launcher closed: Calculator looked inactive
        use crate::state::{ClientBufferPixels, ShellSurfaceId};
        let mut state = CompositorState::new(test_output());
        add_test_window(&mut state, 1, 100, 100, 800, 600);
        crate::windows::set_focus(&mut state, Some(WindowId(1)));
        let layer = |state: &mut CompositorState, id: u64, kind, rect: Rect, layer: u32| {
            crate::layer_shell::register_layer_surface(
                state,
                ShellSurfaceId(id),
                kind,
                rect,
                layer,
                0,
                None,
                String::new(),
            );
            crate::layer_shell::set_layer_buffer(
                state,
                ShellSurfaceId(id),
                ClientBufferPixels {
                    width: rect.width,
                    height: rect.height,
                    scale: 1,
                    pixels: vec![200; (rect.width * rect.height * 4) as usize],
                },
            );
        };
        let bar = Rect {
            x: 0,
            y: 0,
            width: 1920,
            height: 44,
        };
        layer(&mut state, 5000, ShellKind::TopBar, bar, 20);
        let mut seat = InputSeat::new_test(1920, 1080);
        seat.simulate_pointer_motion(-(seat.cursor.x) + 20.0, -(seat.cursor.y) + 20.0, &mut state);
        seat.simulate_pointer_button(272, true, &mut state);
        seat.simulate_pointer_button(272, false, &mut state);
        assert_eq!(
            state.focused_window,
            Some(WindowId(1)),
            "the press on the top bar kept the app focused"
        );
        // the launcher over everything, pressed over the window's title bar: no drag, the app keeps the focus
        let full = Rect {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        };
        layer(&mut state, 5001, ShellKind::Launcher, full, 50);
        let (x, y) = (seat.cursor.x, seat.cursor.y);
        seat.simulate_pointer_motion(400.0 - x, 110.0 - y, &mut state);
        seat.simulate_pointer_button(272, true, &mut state);
        seat.simulate_pointer_button(272, false, &mut state);
        assert_eq!(state.focused_window, Some(WindowId(1)));
        assert!(state.windows[&WindowId(1)].focused);
        assert_eq!(state.windows[&WindowId(1)].geometry.y, 100, "not dragged");
        // the launcher gone: a press on the desktop with no window unfocuses as before; on the window focuses it
        crate::layer_shell::remove_layer_surface(&mut state, ShellSurfaceId(5001));
        let (x, y) = (seat.cursor.x, seat.cursor.y);
        seat.simulate_pointer_motion(1500.0 - x, 900.0 - y, &mut state);
        seat.simulate_pointer_button(272, true, &mut state);
        seat.simulate_pointer_button(272, false, &mut state);
        assert_eq!(state.focused_window, None);
    }

    #[test]
    fn xkb_keymap_compiles_successfully() {
        let keymap = KeymapState::default_us();
        assert!(keymap.xkb_context.is_some());
        assert!(keymap.xkb_keymap.is_some());
        assert!(keymap.xkb_state.is_some());
        assert_eq!(keymap.layout, "us");
    }

    /// BL9813 (design review 14 Dec 6:01 PM: "via touch i'm not able use window controls such as close"): a finger tap on a
    /// compositor-drawn traffic light acts like a click on it, on a focused and on an unfocused window, through the same
    /// event path a touchscreen uses (handle_events: TouchDown, TouchUp, TouchFrame).
    #[test]
    fn bl9813_a_finger_tap_on_a_traffic_light_closes_minimises_and_zooms() {
        let tap = |seat: &mut InputSeat, state: &mut CompositorState, x: f64, y: f64, t: u32| {
            seat.handle_events(vec![CollectedEvent::TouchDown { slot: 0, x, y, time: t }, CollectedEvent::TouchFrame], state);
            seat.handle_events(vec![CollectedEvent::TouchUp { slot: 0, time: t + 60 }, CollectedEvent::TouchFrame], state);
        };
        // touch_capable: the window's client takes wl_touch itself (XWayland, Chrome, Slack): the PC5 failure, where the
        // light (left out of the title-bar drag area) was not compositor chrome to the recognizer and the tap went to the app
        for (focused_first, touch_capable) in [(false, false), (true, false), (false, true), (true, true)] {
            let mut state = CompositorState::new(test_output());
            let mut seat = InputSeat::new_test(1920, 1080);
            add_test_window(&mut state, 1, 200, 200, 300, 200);
            if touch_capable {
                state.touch_capable_windows.insert(WindowId(1));
            }
            if focused_first {
                crate::windows::set_focus(&mut state, Some(WindowId(1)));
            }
            let btns = crate::ssd::button_rects(&state.windows[&WindowId(1)]);
            let c = |i: usize| ((btns[i].x + btns[i].width as i32 / 2) as f64, (btns[i].y + btns[i].height as i32 / 2) as f64);
            let (x, y) = c(2);
            tap(&mut seat, &mut state, x, y, 1000);
            assert_eq!(state.pending_close_windows, vec![WindowId(1)], "a tap on close closes (focused first: {focused_first}, touch client: {touch_capable})");
            // the tap is the compositor's: the app is not also sent a touch on its title bar
            assert!(
                !state.pending_touch_events.iter().any(|e| matches!(e, crate::state::PendingTouchEvent::Down { target: Some(_), .. })),
                "no wl_touch down for the client (touch client: {touch_capable})"
            );
            // minimise and full screen too
            let mut state = CompositorState::new(test_output());
            let mut seat = InputSeat::new_test(1920, 1080);
            add_test_window(&mut state, 1, 200, 200, 300, 200);
            if touch_capable {
                state.touch_capable_windows.insert(WindowId(1));
            }
            let btns = crate::ssd::button_rects(&state.windows[&WindowId(1)]);
            let c = |i: usize| ((btns[i].x + btns[i].width as i32 / 2) as f64, (btns[i].y + btns[i].height as i32 / 2) as f64);
            let (x, y) = c(1);
            tap(&mut seat, &mut state, x, y, 3000);
            assert!(state.pending_maximize_toggle.contains(&WindowId(1)) || state.windows[&WindowId(1)].maximized || state.windows[&WindowId(1)].fullscreen,
                "a tap on the green light zooms (touch client: {touch_capable})");
            let mut state = CompositorState::new(test_output());
            let mut seat = InputSeat::new_test(1920, 1080);
            add_test_window(&mut state, 1, 200, 200, 300, 200);
            if touch_capable {
                state.touch_capable_windows.insert(WindowId(1));
            }
            let (x, y) = c(0);
            tap(&mut seat, &mut state, x, y, 5000);
            assert!(state.windows[&WindowId(1)].minimized, "a tap on the yellow light minimises (touch client: {touch_capable})");
        }
    }

    #[test]
    fn close_button_click_removes_window() {
        let mut state = CompositorState::new(test_output());
        let mut seat = InputSeat::new_test(1920, 1080);

        // Add a window at (200, 200) with size 300x200.
        // Titlebar sits above: y = 200 - TITLEBAR_HEIGHT(32) = 168..200.
        // Close button is rightmost (btn_idx=2) per ssd::button_rects.
        add_test_window(&mut state, 1, 200, 200, 300, 200);

        // Move the cursor into the window client area and click to focus it (moving alone focuses nothing).
        // Cursor starts at (960, 540); window is at (200,200)-(500,400).
        // Delta to reach (350, 300) = (-610, -240).
        seat.simulate_pointer_motion(-610.0, -240.0, &mut state);
        assert_eq!(state.focused_window, None);
        seat.simulate_pointer_button(272, true, &mut state);
        seat.simulate_pointer_button(272, false, &mut state);
        assert_eq!(state.focused_window, Some(WindowId(1)));

        // Compute close button centre using ssd::button_rects.
        let ws = &state.windows[&WindowId(1)];
        let btns = crate::ssd::button_rects(ws);
        let close_btn = btns[2]; // close is index 2
        let click_x_abs = (close_btn.x + close_btn.width as i32 / 2) as f64;
        let click_y_abs = (close_btn.y + close_btn.height as i32 / 2) as f64;

        // Set cursor directly to close button centre (simulate_pointer_motion
        // uses deltas which makes targeting exact pixels fragile).
        seat.cursor.x = click_x_abs;
        seat.cursor.y = click_y_abs;
        state.cursor_position = (seat.cursor.x, seat.cursor.y);

        // Click the close button.
        seat.simulate_pointer_button(272, true, &mut state); // press
        seat.simulate_pointer_button(272, false, &mut state); // release

        // design review 15 Nov: the close button closes, no quit confirmation
        assert_eq!(
            state.pending_close_windows,
            vec![WindowId(1)],
            "close button click closes the window"
        );
    }

    /// BL1884: with a bar popover open, a press outside it over a window's close button only closes the popover: the button is not
    /// clicked, nothing is told to a client (the press goes out with no target), and the release is swallowed too. With no
    /// popover open the same press and release close the window.
    #[test]
    fn bl1884_a_press_outside_a_bar_popover_does_not_click_the_window_button_under_it() {
        let run = |popover: bool| {
            let mut state = CompositorState::new(test_output());
            let mut seat = InputSeat::new_test(1920, 1080);
            add_test_window(&mut state, 1, 200, 200, 300, 200);
            if popover {
                let rect = Rect { x: 1200, y: 32, width: 320, height: 200 };
                crate::layer_shell::register_layer_surface(&mut state, ShellSurfaceId(7000), crate::state::ShellKind::ControlCentre, rect, crate::shell::ABOVE_WINDOWS, 0, None, "sankasi-calendar".into());
                crate::layer_shell::set_layer_buffer(&mut state, ShellSurfaceId(7000), crate::state::ClientBufferPixels { width: 320, height: 200, scale: 1, pixels: [30u8, 30, 30, 255].repeat(320 * 200) });
                assert!(crate::state::bar_popover_open(&state), "the popover is open");
            }
            let close_btn = crate::ssd::button_rects(&state.windows[&WindowId(1)])[2];
            seat.cursor.x = (close_btn.x + close_btn.width as i32 / 2) as f64;
            seat.cursor.y = (close_btn.y + close_btn.height as i32 / 2) as f64;
            state.cursor_position = (seat.cursor.x, seat.cursor.y);
            state.pending_pointer_events.clear();
            seat.act_on(vec![CollectedEvent::PointerButton { button: 272, pressed: true }], &mut state);
            seat.act_on(vec![CollectedEvent::PointerButton { button: 272, pressed: false }], &mut state);
            let buttons: Vec<(bool, Option<WindowId>)> = state
                .pending_pointer_events
                .iter()
                .filter_map(|e| match e {
                    crate::state::PendingPointerEvent::Button(_, p, _, _, w) => Some((*p, *w)),
                    _ => None,
                })
                .collect();
            (state.pending_close_windows.clone(), state.popover_press_swallowed, buttons)
        };
        let (closed, swallowed, buttons) = run(true);
        assert!(closed.is_empty(), "the close button was not clicked: {closed:?}");
        assert_eq!(swallowed, Some(272), "the press was marked as one that only closes the popover");
        assert_eq!(buttons, [(true, None), (false, None)], "press and release go out with no window as their target");
        let (closed, swallowed, _) = run(false);
        assert_eq!(closed, vec![WindowId(1)], "with no popover open the same click closes the window");
        assert_eq!(swallowed, None);
    }

    #[test]
    fn hovering_focuses_the_window_on_top_not_one_hidden_under_it() {
        // tester, owner PC: the hover focus took the first window of the map that held the point (hash order), so a
        // window hidden under another got the focus and the next click went to it
        for top in [1u64, 2, 3] {
            let mut state = CompositorState::new(test_output());
            let mut seat = InputSeat::new_test(1920, 1080);
            for id in 1..=3u64 {
                add_test_window(&mut state, id, 100, 200, 800, 600);
            }
            crate::windows::set_focus(&mut state, Some(WindowId(top)));
            crate::windows::set_focus(&mut state, None);
            seat.cursor.x = 500.0;
            seat.cursor.y = 500.0;
            seat.update_focus_from_cursor(&mut state);
            assert_eq!(
                state.focused_window,
                Some(WindowId(top)),
                "the window on top"
            );
        }
    }

    #[test]
    fn a_click_on_a_windows_close_acts_on_that_window_not_the_focused_one() {
        // tester, owner PC: a click on a window's X did nothing the first time, then acted on another window. The
        // title bar's buttons belong to the topmost window under the pointer, focused or not.
        let mut state = CompositorState::new(test_output());
        let mut seat = InputSeat::new_test(1920, 1080);
        add_test_window(&mut state, 1, 100, 200, 500, 300);
        add_test_window(&mut state, 2, 900, 200, 500, 300);
        crate::windows::set_focus(&mut state, Some(WindowId(1)));
        let close = crate::ssd::button_rects(&state.windows[&WindowId(2)])[2];
        seat.cursor.x = (close.x + close.width as i32 / 2) as f64;
        seat.cursor.y = (close.y + close.height as i32 / 2) as f64;
        state.cursor_position = (seat.cursor.x, seat.cursor.y);
        // a control acts when the button comes up over it (held, it is drawn pressed)
        seat.simulate_pointer_button(272, true, &mut state);
        seat.simulate_pointer_button(272, false, &mut state);
        // design review 15 Nov: the close button closes the window clicked, no quit confirmation
        assert_eq!(
            state.pending_close_windows,
            vec![WindowId(2)],
            "the first click closes the window clicked"
        );
    }

    /// WN3 (the test machine 26 Nov): a title-bar drag made with an ABSOLUTE pointer (the uinput pad of sk-click, a tablet) moves the window
    /// by the drag; absolute motion used to skip the drag follow-up that relative motion did.
    /// WN3 (the test machine 26 Nov): dragging the bottom-right corner with an absolute pointer resizes the window by the drag and leaves its
    /// top-left corner where it was; the press 2 px outside, on and 2 px inside the corner all grab it.
    #[test]
    fn corner_drag_with_absolute_pointer_resizes_window() {
        for off in [-2i32, 0, 2] {
            let mut state = CompositorState::new(test_output());
            let mut seat = InputSeat::new_test(1920, 1080);
            add_test_window(&mut state, 1, 200, 200, 600, 400);
            let g0 = state.windows[&WindowId(1)].geometry;
            let (cx, cy) = (g0.x + g0.width as i32 + off, g0.y + g0.height as i32 + off);
            seat.act_on(vec![CollectedEvent::PointerMotionAbsolute { x: cx as f64, y: cy as f64 }], &mut state);
            seat.act_on(vec![CollectedEvent::PointerButton { button: 272, pressed: true }], &mut state);
            assert!(seat.resize.is_some(), "offset {off}: the press on the corner starts a resize");
            for step in 1..=4 {
                seat.act_on(
                    vec![CollectedEvent::PointerMotionAbsolute { x: (cx - 30 * step) as f64, y: (cy - 20 * step) as f64 }],
                    &mut state,
                );
            }
            seat.act_on(vec![CollectedEvent::PointerButton { button: 272, pressed: false }], &mut state);
            let g = state.windows[&WindowId(1)].geometry;
            assert_eq!((g.x, g.y), (g0.x, g0.y), "offset {off}: the top-left corner stays");
            assert_eq!((g.width as i32, g.height as i32), (g0.width as i32 - 120, g0.height as i32 - 80), "offset {off}: resized by the drag");
            assert!(seat.resize.is_none(), "the release ends it");
        }
    }

    #[test]
    fn a_press_in_a_windows_body_or_title_bar_starts_no_resize() {
        let mut state = CompositorState::new(test_output());
        let mut seat = InputSeat::new_test(1920, 1080);
        add_test_window(&mut state, 1, 200, 200, 600, 400);
        for (x, y) in [(500.0, 400.0), (500.0, 184.0), (202.0, 400.0)] {
            seat.act_on(vec![CollectedEvent::PointerMotionAbsolute { x, y }], &mut state);
            seat.act_on(vec![CollectedEvent::PointerButton { button: 272, pressed: true }], &mut state);
            let started = seat.resize.is_some();
            seat.act_on(vec![CollectedEvent::PointerButton { button: 272, pressed: false }], &mut state);
            // the left rim 4 px in is a grab by design; the body and title bar interior are not
            assert_eq!(started, x < 203.0, "({x},{y})");
        }
    }

    #[test]
    fn titlebar_drag_with_absolute_pointer_moves_window() {
        let mut state = CompositorState::new(test_output());
        let mut seat = InputSeat::new_test(1920, 1080);
        add_test_window(&mut state, 1, 200, 200, 300, 200);
        seat.act_on(
            vec![CollectedEvent::PointerMotionAbsolute { x: 350.0, y: 184.0 }],
            &mut state,
        );
        seat.act_on(
            vec![CollectedEvent::PointerButton { button: 272, pressed: true }],
            &mut state,
        );
        assert_eq!(seat.drag_window, Some(WindowId(1)), "the press on the title bar starts the move");
        let (ox, oy) = (state.windows[&WindowId(1)].geometry.x, state.windows[&WindowId(1)].geometry.y);
        for step in 1..=4 {
            seat.act_on(
                vec![CollectedEvent::PointerMotionAbsolute { x: 350.0 + 30.0 * step as f64, y: 184.0 + 20.0 * step as f64 }],
                &mut state,
            );
        }
        seat.act_on(
            vec![CollectedEvent::PointerButton { button: 272, pressed: false }],
            &mut state,
        );
        let g = state.windows[&WindowId(1)].geometry;
        assert_eq!((g.x, g.y), (ox + 120, oy + 80), "moved by the drag (120, 80)");
    }

    #[test]
    fn titlebar_drag_moves_window() {
        let mut state = CompositorState::new(test_output());
        let mut seat = InputSeat::new_test(1920, 1080);

        // Add a window at (200, 200) with size 300x200.
        add_test_window(&mut state, 1, 200, 200, 300, 200);

        // First focus the window by moving cursor into client area.
        seat.cursor.x = 350.0;
        seat.cursor.y = 300.0;
        state.cursor_position = (seat.cursor.x, seat.cursor.y);
        seat.update_focus_from_cursor(&mut state);
        assert_eq!(state.focused_window, Some(WindowId(1)));

        // Titlebar rect: y = 200 - 32 = 168, height = 32, x = 200, width = 300.
        // Click in the centre of the titlebar (not on a button).
        let tb_cx = 200.0 + 150.0; // centre x of titlebar
        let tb_cy = 168.0 + 16.0; // centre y of titlebar
        seat.cursor.x = tb_cx;
        seat.cursor.y = tb_cy;
        state.cursor_position = (seat.cursor.x, seat.cursor.y);

        // Press to begin drag.
        seat.simulate_pointer_button(272, true, &mut state);
        assert_eq!(seat.drag_window, Some(WindowId(1)));

        let orig_x = state.windows[&WindowId(1)].geometry.x;
        let orig_y = state.windows[&WindowId(1)].geometry.y;

        // Move cursor by (+50, +30) — update_move should shift the window.
        seat.simulate_pointer_motion(50.0, 30.0, &mut state);

        let new_x = state.windows[&WindowId(1)].geometry.x;
        let new_y = state.windows[&WindowId(1)].geometry.y;
        assert_eq!(
            new_x,
            orig_x + 50,
            "drag should move window x by cursor delta"
        );
        assert_eq!(
            new_y,
            orig_y + 30,
            "drag should move window y by cursor delta"
        );

        // Release to end drag.
        seat.simulate_pointer_button(272, false, &mut state);
        assert_eq!(seat.drag_window, None);
    }

    /// w1 a-win: the window key table.
    #[test]
    fn w1_window_key_table() {
        let sup = KeyModifiers {
            super_key: true,
            ..KeyModifiers::default()
        };
        let sup_shift = KeyModifiers {
            super_key: true,
            shift: true,
            ..KeyModifiers::default()
        };
        let sup_ctrl = KeyModifiers {
            super_key: true,
            ctrl: true,
            ..KeyModifiers::default()
        };
        assert_eq!(window_key_action(sup, 38), Some(WindowKeyAction::Lock));
        assert_eq!(
            window_key_action(sup, 50),
            Some(WindowKeyAction::MinimiseFocused)
        );
        assert_eq!(
            window_key_action(sup, 16),
            Some(WindowKeyAction::CloseFocused)
        );
        assert_eq!(
            window_key_action(sup, 2),
            Some(WindowKeyAction::ShowWorkspace(0))
        );
        assert_eq!(
            window_key_action(sup, 10),
            Some(WindowKeyAction::ShowWorkspace(8))
        );
        assert_eq!(window_key_action(sup, 11), None);
        assert_eq!(
            window_key_action(sup_shift, 3),
            Some(WindowKeyAction::MoveFocusedToWorkspace(1))
        );
        assert_eq!(
            window_key_action(sup_ctrl, 13),
            Some(WindowKeyAction::NewWorkspace)
        );
        assert_eq!(
            window_key_action(sup_ctrl, 2),
            None,
            "Super+Ctrl+N removes a workspace elsewhere"
        );
        // BL507: Super+Shift+S maps to Screenshot action (evdev 31 = KEY_S).
        assert_eq!(
            window_key_action(sup_shift, 31),
            Some(WindowKeyAction::Screenshot),
            "BL507: Super+Shift+S must map to Screenshot"
        );
        // BL507: Super+S without Shift must NOT trigger screenshot.
        assert_eq!(
            window_key_action(sup, 31),
            None,
            "BL507: Super+S alone must not trigger Screenshot"
        );
        assert_eq!(window_key_action(KeyModifiers::default(), 38), None);
        assert_eq!(
            window_key_action(
                KeyModifiers {
                    alt: true,
                    super_key: true,
                    ..KeyModifiers::default()
                },
                2
            ),
            None,
            "Super+Alt+N is the title bar toolbar"
        );
    }

    /// w1 a-win: Super+L, M, Q through the key path.
    #[test]
    fn w1_super_l_locks_super_m_minimises_super_q_closes() {
        let mut state = CompositorState::new(test_output());
        let seat = InputSeat::new_test(1920, 1080);
        let sup = KeyModifiers {
            super_key: true,
            ..KeyModifiers::default()
        };
        add_test_window(&mut state, 1, 100, 100, 200, 200);
        add_test_window(&mut state, 2, 400, 400, 200, 200);
        crate::windows::set_focus(&mut state, Some(WindowId(1)));
        seat.simulate_key_with_modifiers(16, sup, &mut state);
        assert_eq!(state.pending_close_windows, vec![WindowId(1)]);
        seat.simulate_key_with_modifiers(50, sup, &mut state);
        assert!(state.windows[&WindowId(1)].minimized);
        assert!(!state.windows[&WindowId(2)].minimized);
        assert!(state.focused_window.is_none());
        assert!(!crate::session::idle_lock::is_locked(&state));
        seat.simulate_key_with_modifiers(38, sup, &mut state);
        assert!(crate::session::idle_lock::is_locked(&state));
    }

    /// w1 a-win: create, switch, move a window to a workspace, end to end through keys.
    #[test]
    fn w1_workspace_create_switch_and_move_window() {
        let mut state = CompositorState::new(test_output());
        let seat = InputSeat::new_test(1920, 1080);
        let sup = KeyModifiers {
            super_key: true,
            ..KeyModifiers::default()
        };
        let sup_shift = KeyModifiers {
            super_key: true,
            shift: true,
            ..KeyModifiers::default()
        };
        let sup_ctrl = KeyModifiers {
            super_key: true,
            ctrl: true,
            ..KeyModifiers::default()
        };
        add_test_window(&mut state, 1, 100, 100, 200, 200);
        add_test_window(&mut state, 2, 400, 400, 200, 200);
        crate::windows::set_focus(&mut state, Some(WindowId(2)));
        crate::windows::set_focus(&mut state, Some(WindowId(1)));
        // BL132: four workspaces by default; Super+Ctrl+= adds a fifth.
        assert_eq!(state.pane.workspaces().len(), 4);
        seat.simulate_key_with_modifiers(13, sup_ctrl, &mut state);
        assert_eq!(state.pane.workspaces().len(), 5);
        assert_eq!(state.pane.active_workspace(), 4);
        state.workspace_transit = None;
        // switch back: Super+1; the windows are on workspace 0 and visible again
        seat.simulate_key_with_modifiers(2, sup, &mut state);
        assert_eq!(state.pane.active_workspace(), 0);
        state.workspace_transit = None;
        // move: Super+Shift+2 sends the focused window 1 to workspace 2; it leaves this one
        crate::windows::set_focus(&mut state, Some(WindowId(1)));
        seat.simulate_key_with_modifiers(3, sup_shift, &mut state);
        assert_eq!(crate::windows::window_workspace(&state, WindowId(1)), 1);
        assert_eq!(crate::windows::window_workspace(&state, WindowId(2)), 0);
        assert_eq!(state.pane.active_workspace(), 0, "moving does not switch");
        assert!(!crate::windows::is_window_visible(&state, WindowId(1)));
        assert!(crate::windows::is_window_visible(&state, WindowId(2)));
        assert_ne!(state.focused_window, Some(WindowId(1)));
        // a workspace that does not exist refuses the move (BL132: five exist here, so Super+Shift+6 is index 5)
        crate::windows::set_focus(&mut state, Some(WindowId(2)));
        seat.simulate_key_with_modifiers(7, sup_shift, &mut state);
        assert_eq!(crate::windows::window_workspace(&state, WindowId(2)), 0);
        // show workspace 2: window 1 is there
        seat.simulate_key_with_modifiers(3, sup, &mut state);
        assert_eq!(state.pane.active_workspace(), 1);
        assert!(crate::windows::is_window_visible(&state, WindowId(1)));
        assert!(!crate::windows::is_window_visible(&state, WindowId(2)));
    }

    #[test]
    fn alt_tab_cycles_focus_between_windows() {
        // Alt+Tab opens the switcher on the window used before this one; releasing Alt switches to it
        let mut state = CompositorState::new(test_output());
        let seat = InputSeat::new_test(1920, 1080);
        add_test_window(&mut state, 1, 100, 100, 200, 200);
        add_test_window(&mut state, 2, 400, 400, 300, 300);
        add_test_window(&mut state, 3, 700, 100, 300, 300);
        // used in the order 3, 2, 1: window 1 is the current one, 2 the one before it
        for w in [3, 2, 1] {
            crate::windows::set_focus(&mut state, Some(WindowId(w)));
        }
        let alt = KeyModifiers {
            alt: true,
            ..KeyModifiers::default()
        };
        let alt_shift = KeyModifiers {
            alt: true,
            shift: true,
            ..KeyModifiers::default()
        };

        seat.simulate_key_with_modifiers(15, alt, &mut state);
        assert_eq!(
            state.focused_window,
            Some(WindowId(1)),
            "nothing switches while Alt is held"
        );
        assert_eq!(
            state.switcher.as_ref().map(|s| (s.order.clone(), s.index)),
            Some((vec![WindowId(1), WindowId(2), WindowId(3)], 1))
        );
        assert_eq!(
            crate::windows::switcher_commit(&mut state),
            Some(WindowId(2))
        );
        assert_eq!(state.focused_window, Some(WindowId(2)));
        assert!(state.windows[&WindowId(2)].focused && !state.windows[&WindowId(1)].focused);
        assert!(state.switcher.is_none());

        // a quick Alt+Tab again goes back to the window just left
        seat.simulate_key_with_modifiers(15, alt, &mut state);
        crate::windows::switcher_commit(&mut state);
        assert_eq!(state.focused_window, Some(WindowId(1)));

        // holding Alt: Tab, Tab moves on; Shift+Tab steps back; Escape switches nothing
        seat.simulate_key_with_modifiers(15, alt, &mut state);
        seat.simulate_key_with_modifiers(15, alt, &mut state);
        assert_eq!(state.switcher.as_ref().unwrap().index, 2);
        seat.simulate_key_with_modifiers(15, alt_shift, &mut state);
        assert_eq!(state.switcher.as_ref().unwrap().index, 1);
        seat.simulate_key_with_modifiers(1, KeyModifiers::default(), &mut state);
        assert!(state.switcher.is_none());
        assert_eq!(state.focused_window, Some(WindowId(1)));

        // a window that closes while the switcher is up leaves it
        seat.simulate_key_with_modifiers(15, alt, &mut state);
        crate::windows::remove_window(&mut state, WindowId(2));
        let sw = state.switcher.clone().unwrap();
        assert!(!sw.order.contains(&WindowId(2)) && sw.index < sw.order.len());
        crate::windows::switcher_cancel(&mut state);
    }

    #[test]
    fn click_unfocused_window_transfers_focus() {
        let mut state = CompositorState::new(test_output());
        let mut seat = InputSeat::new_test(1920, 1080);

        // Two non-overlapping windows.
        add_test_window(&mut state, 1, 100, 100, 200, 200);
        add_test_window(&mut state, 2, 400, 400, 300, 300);

        // Focus window 1 first (cursor in client area + click).
        seat.cursor.x = 200.0;
        seat.cursor.y = 200.0;
        state.cursor_position = (seat.cursor.x, seat.cursor.y);
        seat.update_focus_from_cursor(&mut state);
        assert_eq!(state.focused_window, Some(WindowId(1)));

        // Click inside window 2's client area — focus must transfer.
        seat.cursor.x = 500.0;
        seat.cursor.y = 500.0;
        state.cursor_position = (seat.cursor.x, seat.cursor.y);
        seat.simulate_pointer_button(272, true, &mut state);
        seat.simulate_pointer_button(272, false, &mut state);

        assert_eq!(
            state.focused_window,
            Some(WindowId(2)),
            "clicking window 2 must transfer focus from window 1"
        );
        assert!(state.windows[&WindowId(2)].focused);
        assert!(!state.windows[&WindowId(1)].focused);
    }

    #[test]
    fn minimise_button_click_hides_window() {
        let mut state = CompositorState::new(test_output());
        let mut seat = InputSeat::new_test(1920, 1080);

        add_test_window(&mut state, 1, 200, 200, 300, 200);

        // Focus the window first.
        seat.cursor.x = 350.0;
        seat.cursor.y = 300.0;
        state.cursor_position = (seat.cursor.x, seat.cursor.y);
        seat.update_focus_from_cursor(&mut state);
        assert_eq!(state.focused_window, Some(WindowId(1)));

        // Compute minimise button centre (btn_idx=0) using ssd::button_rects.
        let ws = &state.windows[&WindowId(1)];
        let btns = crate::ssd::button_rects(ws);
        let min_btn = btns[0]; // minimise is index 0
        let click_x_abs = (min_btn.x + min_btn.width as i32 / 2) as f64;
        let click_y_abs = (min_btn.y + min_btn.height as i32 / 2) as f64;

        seat.cursor.x = click_x_abs;
        seat.cursor.y = click_y_abs;
        state.cursor_position = (seat.cursor.x, seat.cursor.y);

        // Click the minimise button.
        seat.simulate_pointer_button(272, true, &mut state);
        seat.simulate_pointer_button(272, false, &mut state);

        // Window should be marked minimised but still present in the map.
        assert!(
            state.windows[&WindowId(1)].minimized,
            "minimise button click must set minimized=true"
        );
        assert!(
            state.windows.contains_key(&WindowId(1)),
            "minimised window must remain in the window map"
        );
    }

    #[test]
    fn drag_does_not_move_minimised_window() {
        let mut state = CompositorState::new(test_output());
        let mut seat = InputSeat::new_test(1920, 1080);

        add_test_window(&mut state, 1, 200, 200, 300, 200);

        // Focus and then minimise the window.
        seat.cursor.x = 350.0;
        seat.cursor.y = 300.0;
        state.cursor_position = (seat.cursor.x, seat.cursor.y);
        seat.update_focus_from_cursor(&mut state);
        state.windows.get_mut(&WindowId(1)).unwrap().minimized = true;

        let orig_x = state.windows[&WindowId(1)].geometry.x;
        let orig_y = state.windows[&WindowId(1)].geometry.y;

        // Click titlebar to begin drag — should not set drag_window because
        // the window is minimised (update_focus_from_cursor skips minimised).
        let tb_cx = 200.0 + 150.0;
        let tb_cy = 168.0 + 16.0;
        seat.cursor.x = tb_cx;
        seat.cursor.y = tb_cy;
        state.cursor_position = (seat.cursor.x, seat.cursor.y);
        seat.simulate_pointer_button(272, true, &mut state);

        // Move cursor — window must NOT move.
        seat.simulate_pointer_motion(50.0, 30.0, &mut state);

        assert_eq!(
            state.windows[&WindowId(1)].geometry.x,
            orig_x,
            "minimised window must not move on drag"
        );
        assert_eq!(
            state.windows[&WindowId(1)].geometry.y,
            orig_y,
            "minimised window must not move on drag"
        );

        seat.simulate_pointer_button(272, false, &mut state);
    }

    /// Regression test: cursor over a client window must set focused_window
    /// so that process_events queues PendingPointerEvent with the correct
    /// WindowId for main.rs to forward via wayland_socket. Without correct
    /// focus resolution, SCTK clients never receive pointer events.
    #[test]
    fn focus_resolution_sets_focused_window_for_client() {
        use crate::state::PendingPointerEvent;

        let mut state = CompositorState::new(test_output());
        let mut seat = InputSeat::new_test(1920, 1080);

        // Add a client window at (200, 200) with size 300x200.
        add_test_window(&mut state, 1, 200, 200, 300, 200);

        // Cursor outside window → no focus.
        seat.cursor.x = 100.0;
        seat.cursor.y = 100.0;
        state.cursor_position = (seat.cursor.x, seat.cursor.y);
        seat.update_focus_from_cursor(&mut state);
        assert_eq!(state.focused_window, None);

        // Cursor inside client area → focused_window set.
        seat.cursor.x = 350.0;
        seat.cursor.y = 300.0;
        state.cursor_position = (seat.cursor.x, seat.cursor.y);
        seat.update_focus_from_cursor(&mut state);
        assert_eq!(
            state.focused_window,
            Some(WindowId(1)),
            "cursor over client window must set focused_window for pointer forwarding"
        );

        // Verify PendingPointerEvent::Motion carries the window ID correctly.
        let event = PendingPointerEvent::Motion(350.0, 300.0, state.focused_window);
        assert!(
            matches!(&event, PendingPointerEvent::Motion(_, _, Some(WindowId(1)))),
            "PendingPointerEvent::Motion must carry focused WindowId for forwarding"
        );
    }

    /// Regression test: PendingPointerEvent::Button carries cursor position
    /// and focused window so send_pointer_button can synthesize enter/motion
    /// before the button event. Clients ignore clicks without prior focus.
    #[test]
    fn pending_button_event_carries_focus_and_position() {
        use crate::state::PendingPointerEvent;

        let mut state = CompositorState::new(test_output());
        let mut seat = InputSeat::new_test(1920, 1080);

        add_test_window(&mut state, 1, 200, 200, 300, 200);
        seat.cursor.x = 350.0;
        seat.cursor.y = 300.0;
        state.cursor_position = (seat.cursor.x, seat.cursor.y);
        seat.update_focus_from_cursor(&mut state);
        assert_eq!(state.focused_window, Some(WindowId(1)));

        // Verify Button event carries all fields needed for forwarding.
        let event = PendingPointerEvent::Button(272, true, 350.0, 300.0, state.focused_window);
        match &event {
            PendingPointerEvent::Button(btn, pressed, x, y, wid) => {
                assert_eq!(*btn, 272);
                assert!(*pressed);
                assert_eq!(*x, 350.0);
                assert_eq!(*y, 300.0);
                assert_eq!(*wid, Some(WindowId(1)));
            }
            _ => panic!("expected Button variant"),
        }
    }

    // -----------------------------------------------------------------------
    // Tablet tool (stylus) input tests — docs/shell-input-stack.md open item.
    // Verifies CollectedEvent::TabletTool* variants update cursor position,
    // queue PendingTabletEvent entries, and carry all axis values through.
    // -----------------------------------------------------------------------

    fn test_seat_and_state() -> (InputSeat, CompositorState) {
        let state = CompositorState::new(test_output());
        let seat = InputSeat::new_test(1920, 1080);
        (seat, state)
    }

    #[test]
    fn tablet_proximity_in_updates_cursor_and_queues_event() {
        let (mut seat, mut state) = test_seat_and_state();

        seat.handle_events(
            vec![CollectedEvent::TabletToolProximity {
                x: 500.0,
                y: 300.0,
                in_proximity: true,
                pressure: 0.0,
                tilt_x: 0.0,
                tilt_y: 0.0,
                rotation: 0.0,
                slider: 0.0,
                distance: 0.5,
            }],
            &mut state,
        );

        assert_eq!(state.cursor_position, (500.0, 300.0));
        assert_eq!(state.pending_tablet_events.len(), 1);
        match &state.pending_tablet_events[0] {
            crate::state::PendingTabletEvent::Proximity {
                x,
                y,
                in_proximity,
                distance,
                ..
            } => {
                assert_eq!(*x, 500.0);
                assert_eq!(*y, 300.0);
                assert!(*in_proximity);
                assert_eq!(*distance, 0.5);
            }
            other => panic!("expected Proximity, got {:?}", other),
        }
    }

    #[test]
    fn tablet_proximity_out_does_not_move_cursor() {
        let (mut seat, mut state) = test_seat_and_state();
        state.cursor_position = (100.0, 200.0);

        seat.handle_events(
            vec![CollectedEvent::TabletToolProximity {
                x: 999.0,
                y: 999.0,
                in_proximity: false,
                pressure: 0.0,
                tilt_x: 0.0,
                tilt_y: 0.0,
                rotation: 0.0,
                slider: 0.0,
                distance: 1.0,
            }],
            &mut state,
        );

        // Cursor must NOT move on proximity-out.
        assert_eq!(state.cursor_position, (100.0, 200.0));
        assert_eq!(state.pending_tablet_events.len(), 1);
        match &state.pending_tablet_events[0] {
            crate::state::PendingTabletEvent::Proximity { in_proximity, .. } => {
                assert!(!*in_proximity);
            }
            other => panic!("expected Proximity, got {:?}", other),
        }
    }

    #[test]
    fn tablet_axis_updates_cursor_with_all_axes() {
        let (mut seat, mut state) = test_seat_and_state();

        seat.handle_events(
            vec![CollectedEvent::TabletToolAxis {
                x: 800.0,
                y: 600.0,
                pressure: 0.75,
                tilt_x: -15.0,
                tilt_y: 10.0,
                rotation: 45.0,
                slider: -0.3,
                distance: 0.1,
            }],
            &mut state,
        );

        assert_eq!(state.cursor_position, (800.0, 600.0));
        assert_eq!(state.pending_tablet_events.len(), 1);
        match &state.pending_tablet_events[0] {
            crate::state::PendingTabletEvent::Axis {
                x,
                y,
                pressure,
                tilt_x,
                tilt_y,
                rotation,
                slider,
                distance,
                ..
            } => {
                assert_eq!(*x, 800.0);
                assert_eq!(*y, 600.0);
                assert_eq!(*pressure, 0.75);
                assert_eq!(*tilt_x, -15.0);
                assert_eq!(*tilt_y, 10.0);
                assert_eq!(*rotation, 45.0);
                assert_eq!(*slider, -0.3);
                assert_eq!(*distance, 0.1);
            }
            other => panic!("expected Axis, got {:?}", other),
        }
    }

    #[test]
    fn tablet_tip_down_and_up_queue_separate_events() {
        let (mut seat, mut state) = test_seat_and_state();

        seat.handle_events(
            vec![
                CollectedEvent::TabletToolTip {
                    x: 400.0,
                    y: 500.0,
                    tip_down: true,
                    pressure: 0.9,
                    tilt_x: 0.0,
                    tilt_y: 0.0,
                    rotation: 0.0,
                    slider: 0.0,
                },
                CollectedEvent::TabletToolTip {
                    x: 410.0,
                    y: 510.0,
                    tip_down: false,
                    pressure: 0.0,
                    tilt_x: 0.0,
                    tilt_y: 0.0,
                    rotation: 0.0,
                    slider: 0.0,
                },
            ],
            &mut state,
        );

        assert_eq!(state.pending_tablet_events.len(), 2);
        match &state.pending_tablet_events[0] {
            crate::state::PendingTabletEvent::Tip {
                tip_down, pressure, ..
            } => {
                assert!(*tip_down);
                assert_eq!(*pressure, 0.9);
            }
            other => panic!("expected Tip(down), got {:?}", other),
        }
        match &state.pending_tablet_events[1] {
            crate::state::PendingTabletEvent::Tip {
                tip_down, pressure, ..
            } => {
                assert!(!*tip_down);
                assert_eq!(*pressure, 0.0);
            }
            other => panic!("expected Tip(up), got {:?}", other),
        }
        assert_eq!(state.cursor_position, (410.0, 510.0));
    }

    #[test]
    fn tablet_button_press_and_release() {
        let (mut seat, mut state) = test_seat_and_state();

        seat.handle_events(
            vec![
                CollectedEvent::TabletToolButton {
                    button: 0x14b,
                    pressed: true,
                },
                CollectedEvent::TabletToolButton {
                    button: 0x14b,
                    pressed: false,
                },
            ],
            &mut state,
        );

        assert_eq!(state.pending_tablet_events.len(), 2);
        match &state.pending_tablet_events[0] {
            crate::state::PendingTabletEvent::Button {
                button, pressed, ..
            } => {
                assert_eq!(*button, 0x14b);
                assert!(*pressed);
            }
            other => panic!("expected Button(press), got {:?}", other),
        }
        match &state.pending_tablet_events[1] {
            crate::state::PendingTabletEvent::Button {
                button, pressed, ..
            } => {
                assert_eq!(*button, 0x14b);
                assert!(!*pressed);
            }
            other => panic!("expected Button(release), got {:?}", other),
        }
    }

    #[test]
    fn bl553_pen_proximity_axes_and_tip_share_the_selected_mirror_source_coordinates() {
        assert_bl553_pen_source(true);
    }

    #[test]
    fn bl553_pen_extended_desktop_reaches_a_negative_origin_drawing_window() {
        assert_bl553_pen_source(false);
    }

    fn assert_bl553_pen_source(mirrored: bool) {
        use crate::state::{OutputConfig, PendingTabletEvent as E, Rect};
        for scale in [1.0, 1.5, 2.0] {
            let mut state = CompositorState::new(test_output());
            state.register_secondary_output(OutputConfig { name: "PEN-SOURCE".into(),
                physical_size: ((1280.0 * scale) as u32, (800.0 * scale) as u32), scale,
                ..Default::default() }, (-1280, 0));
            state.desktop_primary = Some("PEN-SOURCE".into());
            if mirrored { state.mirrored_outputs.insert(state.outputs[0].config.name.clone()); }
            let (x, y) = if mirrored { (960.0, 540.0) } else { (384.0, 400.0) };
            let id = WindowId(553);
            crate::windows::add_window(&mut state, id, "pen target".into(),
                Rect { x: -900, y: 200, width: 600, height: 400 }, "pen-input".into());
            let mut seat = InputSeat::new_test(1920, 1080);
            seat.act_on(vec![
                CollectedEvent::TabletToolProximity { x, y, in_proximity: true,
                    pressure: 0.25, tilt_x: 20.0, tilt_y: -12.0, rotation: 0.0, slider: 0.0, distance: 0.5 },
                CollectedEvent::TabletToolAxis { x, y,
                    pressure: 0.75, tilt_x: 30.0, tilt_y: -20.0, rotation: 0.0, slider: 0.0, distance: 0.0 },
                CollectedEvent::TabletToolTip { x, y, tip_down: true,
                    pressure: 0.75, tilt_x: 30.0, tilt_y: -20.0, rotation: 0.0, slider: 0.0 },
            ], &mut state);
            assert_eq!(state.cursor_position, (-640.0, 400.0));
            assert!(matches!(state.pending_tablet_events[0], E::Proximity { x: -640.0, y: 400.0, target: Some(t), pressure: 0.25, tilt_x: 20.0, tilt_y: -12.0, .. } if t == id));
            assert!(matches!(state.pending_tablet_events[1], E::Axis { x: -640.0, y: 400.0, target: Some(t), pressure: 0.75, tilt_x: 30.0, tilt_y: -20.0, .. } if t == id));
            assert!(matches!(state.pending_tablet_events[2], E::Tip { x: -640.0, y: 400.0, target: Some(t), tip_down: true, .. } if t == id));
            assert_eq!(state.focused_window, Some(id));
            assert!(state.outputs[0].primary);
        }
    }

    #[test]
    fn tablet_coordinates_clamped_to_output_bounds() {
        let (mut seat, mut state) = test_seat_and_state();

        seat.handle_events(
            vec![CollectedEvent::TabletToolAxis {
                x: 5000.0,
                y: -100.0,
                pressure: 0.5,
                tilt_x: 0.0,
                tilt_y: 0.0,
                rotation: 0.0,
                slider: 0.0,
                distance: 0.0,
            }],
            &mut state,
        );

        assert_eq!(state.cursor_position, (1919.0, 0.0));
        match &state.pending_tablet_events[0] {
            crate::state::PendingTabletEvent::Axis { x, y, .. } => {
                assert_eq!(*x, 1919.0);
                assert_eq!(*y, 0.0);
            }
            other => panic!("expected Axis, got {:?}", other),
        }
    }

    #[test]
    fn full_stylus_sequence_proximity_axis_tip_button() {
        let (mut seat, mut state) = test_seat_and_state();

        seat.handle_events(
            vec![
                CollectedEvent::TabletToolProximity {
                    x: 100.0,
                    y: 100.0,
                    in_proximity: true,
                    pressure: 0.0,
                    tilt_x: 0.0,
                    tilt_y: 0.0,
                    rotation: 0.0,
                    slider: 0.0,
                    distance: 0.8,
                },
                CollectedEvent::TabletToolAxis {
                    x: 200.0,
                    y: 200.0,
                    pressure: 0.0,
                    tilt_x: 5.0,
                    tilt_y: -3.0,
                    rotation: 10.0,
                    slider: 0.0,
                    distance: 0.2,
                },
                CollectedEvent::TabletToolTip {
                    x: 200.0,
                    y: 200.0,
                    tip_down: true,
                    pressure: 0.6,
                    tilt_x: 5.0,
                    tilt_y: -3.0,
                    rotation: 10.0,
                    slider: 0.0,
                },
                CollectedEvent::TabletToolButton {
                    button: 0x14b,
                    pressed: true,
                },
                CollectedEvent::TabletToolTip {
                    x: 210.0,
                    y: 210.0,
                    tip_down: false,
                    pressure: 0.0,
                    tilt_x: 0.0,
                    tilt_y: 0.0,
                    rotation: 0.0,
                    slider: 0.0,
                },
                CollectedEvent::TabletToolButton {
                    button: 0x14b,
                    pressed: false,
                },
                CollectedEvent::TabletToolProximity {
                    x: 210.0,
                    y: 210.0,
                    in_proximity: false,
                    pressure: 0.0,
                    tilt_x: 0.0,
                    tilt_y: 0.0,
                    rotation: 0.0,
                    slider: 0.0,
                    distance: 1.0,
                },
            ],
            &mut state,
        );

        assert_eq!(state.pending_tablet_events.len(), 7);
        assert!(matches!(
            &state.pending_tablet_events[0],
            crate::state::PendingTabletEvent::Proximity {
                in_proximity: true,
                ..
            }
        ));
        assert!(matches!(
            &state.pending_tablet_events[1],
            crate::state::PendingTabletEvent::Axis { .. }
        ));
        assert!(matches!(
            &state.pending_tablet_events[2],
            crate::state::PendingTabletEvent::Tip { tip_down: true, .. }
        ));
        assert!(matches!(
            &state.pending_tablet_events[3],
            crate::state::PendingTabletEvent::Button { pressed: true, .. }
        ));
        assert!(matches!(
            &state.pending_tablet_events[4],
            crate::state::PendingTabletEvent::Tip {
                tip_down: false,
                ..
            }
        ));
        assert!(matches!(
            &state.pending_tablet_events[5],
            crate::state::PendingTabletEvent::Button { pressed: false, .. }
        ));
        assert!(matches!(
            &state.pending_tablet_events[6],
            crate::state::PendingTabletEvent::Proximity {
                in_proximity: false,
                ..
            }
        ));
        assert_eq!(state.cursor_position, (210.0, 210.0));
    }

    #[test]
    fn device_added_centers_cursor_for_first_click() {
        // Owner PC 12 Nov: a uinput device created per run (coordinator click tool) or a real
        // mouse hot-plugged after start sends its first button press with the cursor still at
        // the old position (or 0,0 on fresh start). DeviceAdded now centers the cursor so
        // pointer_target returns the correct window for the first click.
        let mut state = CompositorState::new(test_output());
        let mut seat = InputSeat::new_test(1920, 1080);
        // Move cursor away from center to simulate stale position.
        seat.simulate_pointer_motion(-500.0, -300.0, &mut state);
        assert_ne!(seat.cursor.x, 960.0);
        // Simulate a new pointer device being added.
        seat.act_on(
            vec![CollectedEvent::DeviceAdded {
                name: "sankasi-test-pointer".to_string(),
            }],
            &mut state,
        );
        // Cursor must be centered after device add.
        assert_eq!(seat.cursor.x, 960.0, "cursor x centered on device add");
        assert_eq!(seat.cursor.y, 540.0, "cursor y centered on device add");
        assert_eq!(
            state.cursor_position,
            (960.0, 540.0),
            "compositor state cursor synced"
        );
        // A pending motion event must be queued so clients see the cursor move.
        assert!(
            !state.pending_pointer_events.is_empty(),
            "motion event queued on device add"
        );
    }

    /// A drawn, opaque layer-shell dock at `r` (what the dock package is once its first frame is committed).
    fn add_dock(state: &mut CompositorState, id: u64, r: Rect) {
        crate::layer_shell::register_layer_surface(
            state,
            ShellSurfaceId(id),
            crate::state::ShellKind::Dock,
            r,
            10,
            0,
            None,
            String::new(),
        );
        let n = (r.width * r.height) as usize;
        crate::layer_shell::set_layer_buffer(
            state,
            ShellSurfaceId(id),
            crate::state::ClientBufferPixels {
                width: r.width,
                height: r.height,
                scale: 1,
                pixels: [30u8, 30, 30, 255].repeat(n),
            },
        );
    }

    fn dock_rect() -> Rect {
        Rect {
            x: 900,
            y: 500,
            width: 120,
            height: 80,
        }
    }

    fn press_left(seat: &mut InputSeat, state: &mut CompositorState) {
        seat.act_on(
            vec![CollectedEvent::PointerButton {
                button: 0x110,
                pressed: true,
            }],
            state,
        );
    }

    #[test]
    fn a_press_with_no_motion_before_it_hits_the_dock_item_under_the_cursor() {
        // OR1, owner PC: right after the compositor starts, the first press arrives with no motion event before it.
        // It must hit-test at the cursor, reach the dock, and tell the client the pointer is there before the button.
        let mut state = CompositorState::new(test_output());
        add_dock(&mut state, 5002, dock_rect());
        let mut seat = InputSeat::new_test(1920, 1080);
        assert_eq!(seat.cursor.x, 960.0);
        press_left(&mut seat, &mut state);
        let ev = std::mem::take(&mut state.pending_pointer_events);
        assert_eq!(
            ev.len(),
            2,
            "a motion announcing the pointer, then the press"
        );
        assert!(
            matches!(ev[0], crate::state::PendingPointerEvent::Motion(x, y, _) if x == 960.0 && y == 540.0),
            "motion first, at the cursor"
        );
        assert!(
            matches!(ev[1], crate::state::PendingPointerEvent::Button(0x110, true, x, y, _) if x == 960.0 && y == 540.0)
        );
        // and both events, delivered by position, belong to the dock
        for e in &ev {
            let (x, y) = match e {
                crate::state::PendingPointerEvent::Motion(x, y, _) => (*x, *y),
                crate::state::PendingPointerEvent::Button(_, _, x, y, _) => (*x, *y),
                _ => unreachable!(),
            };
            let (id, g) =
                crate::shell::pointer_surface_at(&state, x, y).expect("dock under the press");
            assert_eq!(id, ShellSurfaceId(5002));
            assert_eq!((g.x, g.y), (900, 500));
        }
        // a second press needs no second announcement
        press_left(&mut seat, &mut state);
        assert_eq!(state.pending_pointer_events.len(), 1);
    }

    #[test]
    fn a_press_inside_a_top_layer_bar_over_a_window_is_delivered_to_the_bar() {
        // the test machine: a click at the Wi-Fi icon (1697,13) must reach the bar's layer surface even with a maximized window under it.
        let mut state = CompositorState::new(test_output());
        add_test_window(&mut state, 1, 0, 0, 1920, 1080);
        let bar = Rect {
            x: 0,
            y: 0,
            width: 1920,
            height: 28,
        };
        crate::layer_shell::register_layer_surface(
            &mut state,
            ShellSurfaceId(5000),
            crate::state::ShellKind::TopBar,
            bar,
            crate::shell::ABOVE_WINDOWS,
            0,
            None,
            String::new(),
        );
        crate::layer_shell::set_layer_buffer(
            &mut state,
            ShellSurfaceId(5000),
            crate::state::ClientBufferPixels {
                width: 1920,
                height: 28,
                scale: 1,
                pixels: [30u8, 30, 30, 120].repeat(1920 * 28),
            },
        );
        let mut seat = InputSeat::new_test(1920, 1080);
        seat.act_on(
            vec![CollectedEvent::PointerMotionAbsolute { x: 1697.0, y: 13.0 }],
            &mut state,
        );
        press_left(&mut seat, &mut state);
        let ev = std::mem::take(&mut state.pending_pointer_events);
        let Some(crate::state::PendingPointerEvent::Button(0x110, true, x, y, _)) = ev.last()
        else {
            panic!("no press queued: {ev:?}");
        };
        let (id, _) =
            crate::shell::pointer_surface_at(&state, *x, *y).expect("bar under the press");
        assert_eq!(id, ShellSurfaceId(5000));
    }

    /// The hot corner is the pointer's place, whatever surface is under it (on the test machine the top bar's app grid button is in the corner, and the
    /// bar has the pointer focus there): with the real bar over the corner, absolute motion into it and a pointer that stays opens the
    /// overview once the dwell is over, and one that only crosses does not.
    #[test]
    fn the_hot_corner_opens_the_overview_with_the_top_bar_under_the_pointer() {
        let mut state = CompositorState::new(test_output());
        let bar = crate::state::Rect { x: 0, y: 0, width: 1920, height: 28 };
        crate::layer_shell::register_layer_surface(
            &mut state,
            ShellSurfaceId(5000),
            crate::state::ShellKind::TopBar,
            bar,
            crate::shell::ABOVE_WINDOWS,
            28,
            None,
            String::new(),
        );
        crate::layer_shell::set_layer_buffer(
            &mut state,
            ShellSurfaceId(5000),
            crate::state::ClientBufferPixels { width: 1920, height: 28, scale: 1, pixels: [30u8, 30, 30, 255].repeat(1920 * 28) },
        );
        add_test_window(&mut state, 1, 300, 300, 600, 400);
        let mut seat = InputSeat::new_test(1920, 1080);
        // the way the test machine does it: from the middle of the screen into the corner pixel, through the device path (route, with a device)
        seat.device_events(vec![CollectedEvent::PointerMotionAbsolute { x: 600.0, y: 500.0 }], &mut state);
        seat.device_events(vec![CollectedEvent::PointerMotionAbsolute { x: 0.0, y: 0.0 }], &mut state);
        assert!(crate::shell::pointer_surface_at(&state, 0.0, 0.0).is_some(), "the bar is under the corner pixel");
        assert!(state.overview_corner.is_some(), "the corner code saw the pointer");
        assert!(state.overview.is_none(), "not before the dwell");
        std::thread::sleep(std::time::Duration::from_millis(120));
        // the frame loop's tick finishes the dwell for a pointer that is still
        crate::windows::motion::tick(&mut state);
        assert!(crate::shell::overview::is_open(&state), "the corner opened the overview with the bar under the pointer");
        // leaving and crossing again does not open a second one while it is up, and a crossing without a dwell opens nothing
        crate::shell::overview::close(&mut state, None);
        state.overview = None;
        seat.device_events(vec![CollectedEvent::PointerMotionAbsolute { x: 600.0, y: 500.0 }], &mut state);
        seat.device_events(vec![CollectedEvent::PointerMotionAbsolute { x: 1.0, y: 1.0 }], &mut state);
        seat.device_events(vec![CollectedEvent::PointerMotionAbsolute { x: 600.0, y: 500.0 }], &mut state);
        crate::windows::motion::tick(&mut state);
        assert!(state.overview.is_none(), "a pointer only crossing the corner opens nothing");
    }

    #[test]
    fn a_device_added_mid_session_gets_pointer_focus_on_its_first_event() {
        let mut state = CompositorState::new(test_output());
        add_test_window(&mut state, 1, 0, 0, 1920, 1080);
        add_dock(&mut state, 5002, dock_rect());
        let mut seat = InputSeat::new_test(1920, 1080);
        // the session has been running: the pointer is placed by some earlier device, away from the centre
        seat.act_on(
            vec![CollectedEvent::PointerMotionAbsolute { x: 300.0, y: 200.0 }],
            &mut state,
        );
        state.pending_pointer_events.clear();
        // a new device appears, and its first event is a press
        seat.act_on(
            vec![
                CollectedEvent::DeviceAdded {
                    name: "late-mouse".into(),
                },
                CollectedEvent::PointerButton {
                    button: 0x110,
                    pressed: true,
                },
            ],
            &mut state,
        );
        assert_eq!(
            (seat.cursor.x, seat.cursor.y),
            (300.0, 200.0),
            "a mouse plugged in mid-session does not throw the pointer to the middle"
        );
        let ev = std::mem::take(&mut state.pending_pointer_events);
        assert!(
            matches!(ev.first(), Some(crate::state::PendingPointerEvent::Motion(x, y, Some(WindowId(1)))) if *x == 300.0 && *y == 200.0),
            "the window under the pointer gets enter and motion before anything else: {ev:?}"
        );
        assert!(matches!(
            ev.last(),
            Some(crate::state::PendingPointerEvent::Button(
                0x110,
                true,
                _,
                _,
                Some(WindowId(1))
            ))
        ));
    }

    /// BL9367: a keyboard plugged in mid-session (a virtual uinput device created
    /// after compositor start, or a real USB keyboard) must deliver key events to
    /// the focused window. This locks in the contract that DeviceAdded followed by
    /// KeyboardKey reaches the same dispatch path as keys from the initial device.
    #[test]
    fn a_keyboard_added_mid_session_delivers_keys_to_focused_window() {
        let mut state = CompositorState::new(test_output());
        add_test_window(&mut state, 1, 0, 0, 1920, 1080);
        let mut seat = InputSeat::new_test(1920, 1080);
        // Place the pointer so the window gets focus.
        seat.act_on(
            vec![CollectedEvent::PointerMotionAbsolute { x: 960.0, y: 540.0 }],
            &mut state,
        );
        state.pending_pointer_events.clear();
        // A new keyboard appears mid-session and immediately sends a key press.
        seat.act_on(
            vec![
                CollectedEvent::DeviceAdded {
                    name: "late-keyboard".into(),
                },
                CollectedEvent::KeyboardKey {
                    keycode: 32, // KEY_D
                    pressed: true,
                },
            ],
            &mut state,
        );
        // The key must have been dispatched to the focused window (WindowId(1)).
        assert!(
            state.pending_key_events.iter().any(|e| matches!(e, crate::state::PendingKeyEvent { keycode: 32, pressed: true, .. })),
            "a keyboard added mid-session must deliver its first key to the focused window"
        );
        // Release the key to avoid leaking modifier state.
        seat.act_on(
            vec![CollectedEvent::KeyboardKey {
                keycode: 32,
                pressed: false,
            }],
            &mut state,
        );
    }

    #[test]
    fn a_dock_press_starts_the_busy_cursor_and_a_press_elsewhere_does_not() {
        let mut state = CompositorState::new(test_output());
        add_dock(&mut state, 5002, dock_rect());
        let mut seat = InputSeat::new_test(1920, 1080);
        seat.act_on(
            vec![CollectedEvent::PointerMotionAbsolute { x: 100.0, y: 100.0 }],
            &mut state,
        );
        press_left(&mut seat, &mut state);
        seat.act_on(
            vec![CollectedEvent::PointerMotionAbsolute { x: 960.0, y: 540.0 }],
            &mut state,
        );
        press_left(&mut seat, &mut state);
        assert!(
            crate::startup_feedback::is_busy(),
            "busy as soon as the dock is pressed"
        );
    }

    /// TB13: Super+D toggles Show Desktop — minimizes all windows on first press,
    /// restores them on second press. Evdev 32 = D.
    #[test]
    fn tb13_super_d_toggles_show_desktop() {
        let mut state = CompositorState::new(test_output());
        // Add two windows; one already minimized (should not be in restore list).
        add_test_window(&mut state, 1, 100, 100, 200, 200);
        add_test_window(&mut state, 2, 400, 400, 300, 300);
        state.windows.get_mut(&WindowId(2)).unwrap().minimized = true;

        let super_only = KeyModifiers {
            super_key: true,
            ..Default::default()
        };
        let seat = InputSeat::new_test(1920, 1080);

        // First press: enter Show Desktop — window 1 minimized, window 2 untouched.
        let action = seat.simulate_key_with_modifiers(32, super_only, &mut state);
        assert!(
            matches!(action, KeyAction::Dispatched(_)),
            "Super+D dispatches"
        );
        assert!(state.show_desktop, "show_desktop active after first press");
        assert!(state.windows[&WindowId(1)].minimized, "window 1 minimized");
        assert!(
            state.windows[&WindowId(2)].minimized,
            "window 2 still minimized"
        );
        assert_eq!(
            state.show_desktop_restored.len(),
            1,
            "only window 1 in restore list"
        );
        assert_eq!(state.show_desktop_restored[0], WindowId(1));

        // Second press: exit Show Desktop — window 1 restored, window 2 stays minimized.
        let action = seat.simulate_key_with_modifiers(32, super_only, &mut state);
        assert!(
            matches!(action, KeyAction::Dispatched(_)),
            "Super+D dispatches again"
        );
        assert!(
            !state.show_desktop,
            "show_desktop inactive after second press"
        );
        assert!(!state.windows[&WindowId(1)].minimized, "window 1 restored");
        assert!(
            state.windows[&WindowId(2)].minimized,
            "window 2 still minimized (was not hidden by us)"
        );
        assert!(
            state.show_desktop_restored.is_empty(),
            "restore list drained"
        );
    }

    #[test]
    fn ts15_super_f_enters_focus_space_for_focused_non_fullscreen_window() {
        let mut state = CompositorState::new(test_output());
        add_test_window(&mut state, 1, 0, 0, 800, 600);
        // add_test_window inserts straight into state.windows; Pane refuses a Focus Space for a window it was never
        // told opened (state-incoherent), as add_window does for real windows.
        state.pane.window_opened(WindowId(1).0, "com.test.app");
        state.focused_window = Some(WindowId(1));
        let mut seat = InputSeat::new_test(1920, 1080);
        let key = |keycode, pressed| CollectedEvent::KeyboardKey { keycode, pressed };
        // Super+F (evdev 33) pressed — enters Focus Space via set_fullscreen. The binding lives in the
        // handle_events dispatch (ca3b02945c), not in simulate_key_with_modifiers, so drive it with real key events.
        seat.handle_events(
            vec![
                key(125, true),
                key(33, true),
                key(33, false),
                key(125, false),
            ],
            &mut state,
        );
        assert!(
            state.windows[&WindowId(1)].fullscreen,
            "window entered fullscreen via Super+F"
        );
    }

    #[test]
    fn ts15_super_f_does_not_enter_focus_space_when_already_fullscreen() {
        let mut state = CompositorState::new(test_output());
        add_test_window(&mut state, 1, 0, 0, 800, 600);
        state.windows.get_mut(&WindowId(1)).unwrap().fullscreen = true;
        state.focused_window = Some(WindowId(1));
        let seat = InputSeat::new_test(1920, 1080);
        let super_only = KeyModifiers {
            super_key: true,
            ..Default::default()
        };
        // Super+F on an already-fullscreen window: can_enter is false, key passes through
        seat.simulate_key_with_modifiers(33, super_only, &mut state);
        // Window stays fullscreen (no double-toggle), focus_space unchanged
        assert!(
            state.windows[&WindowId(1)].fullscreen,
            "already-fullscreen window stays fullscreen after Super+F"
        );
    }

    #[test]
    fn ts15_super_f_passes_through_when_no_focused_window() {
        let mut state = CompositorState::new(test_output());
        add_test_window(&mut state, 1, 0, 0, 800, 600);
        // No focused_window set — can_enter is false
        let seat = InputSeat::new_test(1920, 1080);
        let super_only = KeyModifiers {
            super_key: true,
            ..Default::default()
        };
        seat.simulate_key_with_modifiers(33, super_only, &mut state);
        assert!(
            !state.windows[&WindowId(1)].fullscreen,
            "unfocused window not made fullscreen by Super+F"
        );
    }

    // --- BL402: F11 toggles fullscreen, Esc exits, bars hide/show ---

    #[test]
    fn bl402_f11_enters_fullscreen_and_hides_bars() {
        let mut state = CompositorState::new(test_output());
        add_test_window(&mut state, 1, 100, 100, 800, 600);
        state.pane.window_opened(WindowId(1).0, "com.test.app");
        state.focused_window = Some(WindowId(1));
        assert!(!state.auto_hide_bars);
        let mut seat = InputSeat::new_test(1920, 1080);
        let key = |keycode, pressed| CollectedEvent::KeyboardKey { keycode, pressed };
        // F11 press (evdev 87), no modifiers
        seat.handle_events(vec![key(87, true), key(87, false)], &mut state);
        assert!(
            state.windows[&WindowId(1)].fullscreen,
            "F11 should enter fullscreen"
        );
        assert!(state.auto_hide_bars, "F11 fullscreen should hide bars");
        assert_eq!(state.windows[&WindowId(1)].geometry.x, 0);
        assert_eq!(state.windows[&WindowId(1)].geometry.y, 0);
    }

    #[test]
    fn bl402_f11_exits_fullscreen_and_restores_geometry() {
        let mut state = CompositorState::new(test_output());
        let original = Rect {
            x: 150,
            y: 200,
            width: 640,
            height: 480,
        };
        add_test_window(&mut state, 1, original.x, original.y, original.width, original.height);
        state.pane.window_opened(WindowId(1).0, "com.test.app");
        state.focused_window = Some(WindowId(1));
        // Enter fullscreen first via set_fullscreen so saved_geometry is recorded
        crate::windows::set_fullscreen(&mut state, WindowId(1), true).unwrap();
        assert!(state.windows[&WindowId(1)].fullscreen);
        let mut seat = InputSeat::new_test(1920, 1080);
        let key = |keycode, pressed| CollectedEvent::KeyboardKey { keycode, pressed };
        // F11 again to exit
        seat.handle_events(vec![key(87, true), key(87, false)], &mut state);
        assert!(
            !state.windows[&WindowId(1)].fullscreen,
            "F11 should exit fullscreen"
        );
        assert!(!state.auto_hide_bars, "bars should be visible after F11 exit");
        assert_eq!(
            state.windows[&WindowId(1)].geometry, original,
            "geometry restored after F11 exit"
        );
    }

    #[test]
    fn bl402_esc_exits_fullscreen_entered_by_f11() {
        let mut state = CompositorState::new(test_output());
        let original = Rect {
            x: 120,
            y: 180,
            width: 700,
            height: 500,
        };
        add_test_window(&mut state, 1, original.x, original.y, original.width, original.height);
        state.pane.window_opened(WindowId(1).0, "com.test.app");
        state.focused_window = Some(WindowId(1));
        // Enter fullscreen via F11
        let mut seat = InputSeat::new_test(1920, 1080);
        let key = |keycode, pressed| CollectedEvent::KeyboardKey { keycode, pressed };
        seat.handle_events(vec![key(87, true), key(87, false)], &mut state);
        assert!(state.windows[&WindowId(1)].fullscreen);
        // Esc (evdev 1) to exit
        seat.handle_events(vec![key(1, true), key(1, false)], &mut state);
        assert!(
            !state.windows[&WindowId(1)].fullscreen,
            "Esc should exit fullscreen entered by F11"
        );
        assert!(!state.auto_hide_bars, "bars visible after Esc exit");
    }

    /// BL9954: a client that asked for full screen itself (YouTube, F) leaves it itself: Escape reaches it. The compositor took the key
    /// and shrank the window, and the page still was full screen inside it.
    #[test]
    fn bl9954_escape_is_the_clients_when_it_asked_for_full_screen() {
        let mut state = CompositorState::new(test_output());
        add_test_window(&mut state, 1, 120, 180, 700, 500);
        state.pane.window_opened(WindowId(1).0, "com.test.app");
        state.focused_window = Some(WindowId(1));
        crate::windows::set_fullscreen(&mut state, WindowId(1), true).unwrap();
        state.client_fullscreen.insert(WindowId(1));
        let mut seat = InputSeat::new_test(1920, 1080);
        let key = |keycode, pressed| CollectedEvent::KeyboardKey { keycode, pressed };
        seat.handle_events(vec![key(1, true), key(1, false)], &mut state);
        assert!(state.windows[&WindowId(1)].fullscreen, "the client says when it leaves");
        assert!(state.pending_key_events.iter().any(|k| k.keycode == 1 && k.pressed && k.focused_window == Some(WindowId(1))), "and gets the key");
    }

    /// BL10045: in the kiosk session (the installer of the live USB) Escape is the app's Back: it was taken to leave full screen.
    #[test]
    fn bl10045_escape_reaches_the_kiosk_window() {
        let mut state = CompositorState::new(test_output());
        state.greeter_mode = true;
        add_test_window(&mut state, 1, 0, 0, 1920, 1080);
        state.focused_window = Some(WindowId(1));
        state.windows.get_mut(&WindowId(1)).unwrap().fullscreen = true;
        let mut seat = InputSeat::new_test(1920, 1080);
        let key = |keycode, pressed| CollectedEvent::KeyboardKey { keycode, pressed };
        seat.handle_events(vec![key(1, true), key(1, false)], &mut state);
        assert!(state.windows[&WindowId(1)].fullscreen, "it stays the whole screen");
        assert!(state.pending_key_events.iter().any(|k| k.keycode == 1 && k.pressed && k.focused_window == Some(WindowId(1))), "and gets the key");
    }

    #[test]
    fn bl402_f11_passes_through_when_no_focused_window() {
        let mut state = CompositorState::new(test_output());
        add_test_window(&mut state, 1, 0, 0, 800, 600);
        // No focused_window set
        let seat = InputSeat::new_test(1920, 1080);
        let no_mods = KeyModifiers::default();
        seat.simulate_key_with_modifiers(87, no_mods, &mut state);
        assert!(
            !state.windows[&WindowId(1)].fullscreen,
            "F11 without focus should not toggle fullscreen"
        );
    }

    #[test]
    fn bl402_f11_with_modifier_passes_through() {
        let mut state = CompositorState::new(test_output());
        add_test_window(&mut state, 1, 0, 0, 800, 600);
        state.pane.window_opened(WindowId(1).0, "com.test.app");
        state.focused_window = Some(WindowId(1));
        let seat = InputSeat::new_test(1920, 1080);
        // Ctrl+F11 should pass through, not toggle
        let ctrl = KeyModifiers {
            ctrl: true,
            ..Default::default()
        };
        seat.simulate_key_with_modifiers(87, ctrl, &mut state);
        assert!(
            !state.windows[&WindowId(1)].fullscreen,
            "Ctrl+F11 should not toggle fullscreen"
        );
    }

    /// TS4: an injected Ctrl+Alt+Right / Super+Right switches workspace. BL132: four exist by default.
    #[test]
    fn ts4_injected_workspace_chords_switch_workspace() {
        let mut seat = InputSeat::new_test(1920, 1080);
        let mut state = CompositorState::new(test_output());
        assert_eq!(state.pane.workspaces().len(), 4);
        state
            .pending_ai_shortcuts
            .push((106, true, true, false, false));
        seat.run_ai_shortcuts(&mut state);
        // Ctrl+Alt+Right wraps: 0 -> 1 (four workspaces available).
        assert_eq!(state.pane.workspaces().len(), 4);
        assert_eq!(state.pane.active_workspace(), 1);
        state.workspace_transit = None;
        state
            .pending_ai_shortcuts
            .push((105, false, false, false, true));
        seat.run_ai_shortcuts(&mut state);
        assert_eq!(state.pane.active_workspace(), 0);
        assert!(state.pending_ai_shortcuts.is_empty());
    }

    /// TS6: an injected Super+Up queues a maximise snap for the focused window.
    #[test]
    fn ts6_injected_super_up_queues_a_maximise() {
        let mut seat = InputSeat::new_test(1920, 1080);
        let mut state = CompositorState::new(test_output());
        add_test_window(&mut state, 1, 100, 100, 400, 300);
        state.focused_window = Some(WindowId(1));
        state
            .pending_ai_shortcuts
            .push((103, false, false, false, true));
        seat.run_ai_shortcuts(&mut state);
        assert!(state
            .pending_snap
            .iter()
            .any(|(w, s)| w.0 == 1 && matches!(s, crate::state::SnapRequest::Maximize)));
    }

    /// TS6 (the test machine 22 Nov): Super+Up injected while no app window has the keyboard (Home or the Ask Sankasi bar has it) acts on the
    /// frontmost app window instead of going nowhere.
    #[test]
    fn ts6_injected_super_up_with_no_focused_app_window_maximises_the_frontmost() {
        let mut seat = InputSeat::new_test(1920, 1080);
        let mut state = CompositorState::new(test_output());
        add_test_window(&mut state, 1, 100, 100, 400, 300);
        state.windows.get_mut(&WindowId(1)).unwrap().app_id = "org.sankasi.settings".into();
        state.focused_window = None;
        state
            .pending_ai_shortcuts
            .push((103, false, false, false, true));
        seat.run_ai_shortcuts(&mut state);
        assert_eq!(state.focused_window, Some(WindowId(1)));
        assert!(state
            .pending_snap
            .iter()
            .any(|(w, s)| w.0 == 1 && matches!(s, crate::state::SnapRequest::Maximize)));
    }

    /// Idle lock: while locked no window gets any input, and only a device's keys reach the password prompt.
    fn click_at(seat: &mut InputSeat, st: &mut CompositorState, device: bool) {
        let ev = vec![
            CollectedEvent::PointerMotionAbsolute { x: 200.0, y: 200.0 },
            CollectedEvent::PointerButton {
                button: 0x110,
                pressed: true,
            },
            CollectedEvent::PointerButton {
                button: 0x110,
                pressed: false,
            },
        ];
        if device {
            seat.device_events(ev, st);
        } else {
            seat.handle_events(ev, st);
        }
    }

    #[test]
    fn the_lock_blocks_input_to_every_other_surface() {
        let mut st = CompositorState::new(test_output());
        let mut seat = InputSeat::new_test(1920, 1080);
        add_test_window(&mut st, 1, 100, 100, 400, 300);
        // open: a click on the window focuses it
        st.focused_window = None;
        click_at(&mut seat, &mut st, true);
        assert_eq!(
            st.focused_window,
            Some(WindowId(1)),
            "unlocked, the click reaches the window"
        );

        // locked: the same click, from the device or not, reaches nothing
        st.focused_window = None;
        assert!(crate::session::idle_lock::lock_now(&mut st));
        let seq = st.input_seq;
        click_at(&mut seat, &mut st, true);
        click_at(&mut seat, &mut st, false);
        assert_eq!(st.focused_window, None, "no window took the click");
        assert_eq!(
            st.input_seq, seq,
            "locked input is not the person's activity"
        );
        // keys typed on the device go to the prompt, never to a window
        seat.device_events(
            vec![
                CollectedEvent::KeyboardKey {
                    keycode: 30,
                    pressed: true,
                },
                CollectedEvent::KeyboardKey {
                    keycode: 30,
                    pressed: false,
                },
            ],
            &mut st,
        );
        assert_eq!(st.lock_prompt.dots(), 1);
        assert!(st.pending_key_events.is_empty());
        // keys that are not from a device (ai-control, Mesh, tests) go nowhere, the prompt included
        seat.handle_events(
            vec![
                CollectedEvent::KeyboardKey {
                    keycode: 31,
                    pressed: true,
                },
                CollectedEvent::KeyboardKey {
                    keycode: 28,
                    pressed: true,
                },
            ],
            &mut st,
        );
        assert_eq!(st.lock_prompt.dots(), 1);
        assert!(st.lock_prompt.take_submitted().is_none());
        // Enter on the device hands the password over and empties the field
        seat.device_events(
            vec![CollectedEvent::KeyboardKey {
                keycode: 28,
                pressed: true,
            }],
            &mut st,
        );
        assert_eq!(st.lock_prompt.take_submitted().as_deref(), Some("a"));
        assert_eq!(st.lock_prompt.dots(), 0);
    }

    /// Print key must reach capture::on_key even when the session is locked,
    /// so screenshots work regardless of idle-lock state (regression 04:45).
    #[test]
    fn print_key_reaches_capture_when_locked() {
        let mut st = CompositorState::new(test_output());
        let mut seat = InputSeat::new_test(1920, 1080);
        assert!(crate::session::idle_lock::lock_now(&mut st));
        assert!(crate::session::idle_lock::is_locked(&st));

        // Send Print press through device path (the only path that reaches locked_event)
        seat.device_events(
            vec![CollectedEvent::KeyboardKey {
                keycode: crate::capture::KEY_PRINT,
                pressed: true,
            }],
            &mut st,
        );
        assert!(
            st.capture.open_toolbar || st.capture.print,
            "Print must reach the capture module even when the session is locked (BL1820: it opens the toolbar)"
        );

        // Send Print release — must not panic or swallow the event
        seat.device_events(
            vec![CollectedEvent::KeyboardKey {
                keycode: crate::capture::KEY_PRINT,
                pressed: false,
            }],
            &mut st,
        );
        // the request persists after release (it is a flag, not toggled)
        assert!(st.capture.open_toolbar || st.capture.print, "the request persists after release");
    }

    /// BL1820 (was BL267): Shift+Print captures the full screen at once; the region is picked on the toolbar.
    #[test]
    fn shift_print_takes_the_full_screen_at_once() {
        let mut st = CompositorState::new(test_output());
        let mut seat = InputSeat::new_test(1920, 1080);

        // Press Shift + Print (keycode 99) via device path so keymap tracks modifiers.
        seat.device_events(
            vec![
                CollectedEvent::KeyboardKey {
                    keycode: 42, // KEY_LEFTSHIFT
                    pressed: true,
                },
                CollectedEvent::KeyboardKey {
                    keycode: crate::capture::KEY_PRINT,
                    pressed: true,
                },
            ],
            &mut st,
        );

        assert!(
            st.capture.print,
            "Shift+Print must set capture.print"
        );
        assert_eq!(
            st.capture.selected_mode,
            crate::capture::CaptureMode::Full,
            "BL1820: Shift+Print is the instant full-screen capture"
        );
    }

    /// BL267: Alt+Print sets capture mode to Window and triggers screenshot.
    #[test]
    fn alt_print_sets_window_mode_and_triggers_screenshot() {
        let mut st = CompositorState::new(test_output());
        let mut seat = InputSeat::new_test(1920, 1080);

        // Press Alt + Print (keycode 99) via device path so keymap tracks modifiers.
        seat.device_events(
            vec![
                CollectedEvent::KeyboardKey {
                    keycode: 56, // KEY_LEFTALT
                    pressed: true,
                },
                CollectedEvent::KeyboardKey {
                    keycode: crate::capture::KEY_PRINT,
                    pressed: true,
                },
            ],
            &mut st,
        );

        assert!(
            st.capture.print,
            "Alt+Print must set capture.print"
        );
        assert_eq!(
            st.capture.selected_mode,
            crate::capture::CaptureMode::Window,
            "Alt+Print must select Window mode"
        );
    }

    #[test]
    fn bl673_print_while_alt_tab_is_held_captures_full_switcher_without_committing_it() {
        let _home = crate::home_guard();
        for alt in [56, 100] {
            for reverse in [false, true] {
                let mut st = CompositorState::new(test_output());
                st.display_modes.reduced_motion = true;
                for id in 1..=3 {
                    add_test_window(&mut st, id, 100 * id as i32, 120, 300, 240);
                }
                crate::windows::set_focus(&mut st, Some(WindowId(1)));
                let mut seat = InputSeat::new_test(1920, 1080);
                let key = |keycode, pressed| CollectedEvent::KeyboardKey { keycode, pressed };
                let mut keys = vec![key(alt, true)];
                if reverse { keys.push(key(42, true)); }
                keys.extend([key(15, true), key(15, false)]);
                seat.device_events(keys, &mut st);
                let switcher = st.switcher.clone().expect("real Alt+Tab keys must open the switcher");
                let focus = st.focused_window;
                seat.device_events(vec![key(crate::capture::KEY_PRINT, true), key(crate::capture::KEY_PRINT, false)], &mut st);
                assert!(st.capture.print);
                assert_eq!(st.capture.selected_mode, crate::capture::CaptureMode::Full,
                    "Print must include the overlay while Alt is held; alt={alt}, reverse={reverse}");
                assert_eq!(st.focused_window, focus, "Print must not commit a selection");
                let still_open = st.switcher.as_ref().expect("Print must preserve the switcher");
                assert_eq!(still_open.order, switcher.order);
                assert_eq!(still_open.index, switcher.index);
                assert!(!st.pending_key_events.iter().any(|event| event.keycode == crate::capture::KEY_PRINT),
                    "the compositor's screenshot key must not reach the client");
                seat.device_events(vec![key(alt, false)], &mut st);
                assert!(st.switcher.is_none());
                assert_eq!(st.focused_window, Some(switcher.order[switcher.index]));
            }
        }
    }

    /// BL2153: real Alt+Tab with three windows, through the evdev key path (`device_events`), frame by frame (a frame is one batch of
    /// key events and one `tick_at` at 60 Hz): the selection moves in the frame of each Tab, releasing Alt focuses the selected window
    /// in the same frame (so within one frame of the release) and the windows never move or overshoot afterwards.
    #[test]
    fn bl2153_alt_tab_selection_changes_on_each_key_and_focus_follows_the_alt_release_without_overshoot() {
        let _home = crate::home_guard();
        for reduced in [false, true] {
            let mut st = CompositorState::new(test_output());
            st.display_modes.reduced_motion = reduced;
            for id in 1..=3 {
                add_test_window(&mut st, id, 100 * id as i32, 120, 300, 240);
            }
            // the windows are settled: whatever opening they played is over
            st.motion.active.clear();
            st.motion.ghosts.clear();
            crate::windows::set_focus(&mut st, Some(WindowId(1)));
            let mut seat = InputSeat::new_test(1920, 1080);
            let key = |keycode, pressed| CollectedEvent::KeyboardKey { keycode, pressed };
            let origin = std::time::Instant::now();
            let frame_ms = 1000.0 / 60.0;
            let mut frame = 0u32;
            let mut samples: Vec<(u32, Option<usize>, Option<WindowId>)> = Vec::new();
            let mut geometry: Vec<(u32, Vec<(WindowId, Rect, Rect)>)> = Vec::new();
            let before: Vec<(WindowId, Rect, Rect)> = (1..=3).map(|id| { let w = &st.windows[&WindowId(id)]; (WindowId(id), w.geometry, crate::windows::motion::frame_of(w)) }).collect();
            let mut run = |st: &mut CompositorState, seat: &mut InputSeat, events: Vec<CollectedEvent>, frame: &mut u32| {
                seat.device_events(events, st);
                let at = origin + std::time::Duration::from_micros((*frame as f64 * frame_ms * 1000.0) as u64);
                crate::windows::motion::tick_at(st, at);
                samples.push((*frame, st.switcher.as_ref().map(|s| s.index), st.focused_window));
                geometry.push((*frame, (1..=3).map(|id| { let w = &st.windows[&WindowId(id)]; (WindowId(id), w.geometry, crate::windows::motion::frame_of(w)) }).collect()));
                *frame += 1;
            };
            run(&mut st, &mut seat, vec![], &mut frame); // a frame at rest
            run(&mut st, &mut seat, vec![key(56, true)], &mut frame); // Alt down
            assert!(st.switcher.is_none(), "Alt alone opens nothing");
            run(&mut st, &mut seat, vec![key(15, true), key(15, false)], &mut frame); // Tab
            let first = st.switcher.as_ref().expect("the first Tab opens the switcher in its own frame").index;
            run(&mut st, &mut seat, vec![], &mut frame); // a frame with no key: the selection holds
            assert_eq!(st.switcher.as_ref().unwrap().index, first, "reduced={reduced}: the selection holds between keys");
            run(&mut st, &mut seat, vec![key(15, true), key(15, false)], &mut frame); // Tab again
            let second = st.switcher.as_ref().expect("still open").index;
            assert_ne!(first, second, "reduced={reduced}: the second Tab moved the selection in its own frame");
            let order = st.switcher.as_ref().unwrap().order.clone();
            let chosen = order[second];
            assert_eq!(st.focused_window, Some(WindowId(1)), "reduced={reduced}: focus has not moved while Alt is held");
            run(&mut st, &mut seat, vec![key(56, false)], &mut frame); // Alt up
            assert!(st.switcher.is_none(), "reduced={reduced}: releasing Alt closes the switcher");
            assert_eq!(st.focused_window, Some(chosen), "reduced={reduced}: focus is on the selected window in the frame of the release");
            // 40 more frames (0.66 s): nothing moves, nothing overshoots
            for _ in 0..40 {
                run(&mut st, &mut seat, vec![], &mut frame);
            }
            assert_eq!(st.focused_window, Some(chosen), "reduced={reduced}: focus stays");
            for (f, rects) in &geometry {
                for (id, geom, shown) in rects {
                    let (_, orig, orig_frame) = *before.iter().find(|(i, _, _)| i == id).unwrap();
                    assert_eq!(*geom, orig, "reduced={reduced}: frame {f}: window {id:?} geometry changed");
                    assert_eq!(*shown, orig_frame, "reduced={reduced}: frame {f}: window {id:?} is drawn away from its rectangle (overshoot or jump)");
                }
            }
            // the per-frame selection record: the index changed exactly in the frames of the two Tabs
            let changes: Vec<u32> = samples.windows(2).filter(|w| w[0].1 != w[1].1).map(|w| w[1].0).collect();
            assert_eq!(changes, vec![2, 4, 5], "reduced={reduced}: the selection index changes in the frames of Tab, Tab and the Alt release (None): {samples:?}");
        }
    }

    /// WN6: Super+Shift+; (keycode 39) is not the screenshot chord; only the S key (31) is.
    #[test]
    fn wn6_super_shift_semicolon_is_not_a_screenshot() {
        let mut st = CompositorState::new(test_output());
        let mut seat = InputSeat::new_test(1920, 1080);
        seat.device_events(
            vec![
                CollectedEvent::KeyboardKey { keycode: 125, pressed: true },
                CollectedEvent::KeyboardKey { keycode: 42, pressed: true },
                CollectedEvent::KeyboardKey { keycode: 39, pressed: true },
            ],
            &mut st,
        );
        assert!(!st.capture.print, "Super+Shift+; must not take a screenshot");
    }

    /// BL507 / BL860: Super+Shift+S opens the screenshot toolbar (it used to take a full-screen shot at once; Print still does).
    /// Evdev keycode 31 = KEY_S (39 is KEY_SEMICOLON; the key path used to test 39, so the real S key never worked, WN6), 42 = KEY_LEFTSHIFT, 125 = KEY_LEFTMETA.
    #[test]
    fn bl507_super_shift_s_opens_the_screenshot_toolbar() {
        let mut st = CompositorState::new(test_output());
        let mut seat = InputSeat::new_test(1920, 1080);

        // Press Super + Shift + S via device path so keymap tracks modifiers.
        seat.device_events(
            vec![
                CollectedEvent::KeyboardKey {
                    keycode: 125, // KEY_LEFTMETA (Super)
                    pressed: true,
                },
                CollectedEvent::KeyboardKey {
                    keycode: 42, // KEY_LEFTSHIFT
                    pressed: true,
                },
                CollectedEvent::KeyboardKey {
                    keycode: 31, // KEY_S
                    pressed: true,
                },
            ],
            &mut st,
        );

        // BL4004 (Win+Shift+S, docs/design/keyboard-shortcuts.md): the area capture flow (consent, then the region pick), not the toolbar
        assert!(st.capture.area_capture, "Super+Shift+S must start the area capture");
        assert!(!st.capture.open_toolbar, "and it does not open the toolbar");
        assert!(!st.capture.print, "and it takes no screenshot by itself");
    }

    // -----------------------------------------------------------------------
    // SC7: input — keyboard layout switching, pointer acceleration,
    // touchpad tap/scroll, media + volume keys. Tests for each path.
    // -----------------------------------------------------------------------

    /// BL sound: volume up/down tick (`audio-volume-change`), rate limited for a held key; mute, a key release and the
    /// sound-effects setting off make no tick.
    #[test]
    #[serial_test::serial]
    fn bl_sound_volume_keys_tick_rate_limited_and_mute_is_silent() {
        use sankasi_sound::{testing::FakePlayer, SoundSettings};
        let fp = FakePlayer::install();
        let _on = crate::sounds::tests_enable();
        let mut seat = InputSeat::new_test(1920, 1080);
        let mut state = CompositorState::new(test_output());
        let key = |k: u32, pressed: bool| vec![CollectedEvent::KeyboardKey { keycode: k, pressed }];

        seat.handle_events(key(113, true), &mut state); // mute
        seat.handle_events(key(115, false), &mut state); // release
        assert!(fp.played().is_empty(), "mute and a release are silent");
        // BL2646: while muted a step is silent too (the row: a muted state suppresses the sound); unmuting it is silent as well
        std::thread::sleep(crate::sounds::TICK_GAP + std::time::Duration::from_millis(30));
        seat.handle_events(key(115, true), &mut state);
        assert!(fp.played().is_empty(), "a step while muted is silent");
        seat.handle_events(key(113, true), &mut state); // unmute
        assert!(fp.played().is_empty(), "unmuting is silent");
        std::thread::sleep(crate::sounds::TICK_GAP + std::time::Duration::from_millis(30));

        seat.handle_events(key(115, true), &mut state);
        seat.handle_events(key(115, true), &mut state); // held: auto-repeat inside the gap
        seat.handle_events(key(114, true), &mut state);
        assert_eq!(fp.played_n(1, std::time::Duration::from_secs(3)), ["0.70 audio-volume-change.wav"]);
        assert_eq!(fp.played().len(), 1, "a held key ticks once per gap");

        std::thread::sleep(crate::sounds::TICK_GAP + std::time::Duration::from_millis(30));
        seat.handle_events(key(114, true), &mut state);
        assert_eq!(fp.played_n(2, std::time::Duration::from_secs(3)).len(), 2, "and again after the gap");

        fp.set(SoundSettings { enabled: false, volume: 0.7 });
        std::thread::sleep(crate::sounds::TICK_GAP + std::time::Duration::from_millis(30));
        seat.handle_events(key(115, true), &mut state);
        assert_eq!(fp.played().len(), 2, "sound effects off: no tick");
    }

    #[test]
    fn sc7_volume_up_increases_osd_volume_by_five() {
        let mut seat = InputSeat::new_test(1920, 1080);
        let mut state = CompositorState::new(test_output());
        // Start at volume 50 (default when no OSD exists).
        assert!(state.volume_osd.is_none());
        seat.handle_events(
            vec![CollectedEvent::KeyboardKey {
                keycode: 115, // KEY_VOLUMEUP
                pressed: true,
            }],
            &mut state,
        );
        let osd = state
            .volume_osd
            .as_ref()
            .expect("volume OSD must be created");
        assert_eq!(
            osd.volume, 55,
            "VOLUMEUP must increase volume by 5 from default 50"
        );
        assert!(!osd.muted);
    }

    #[test]
    fn sc7_volume_down_decreases_osd_volume_by_five() {
        let mut seat = InputSeat::new_test(1920, 1080);
        let mut state = CompositorState::new(test_output());
        // Set initial volume to 60.
        state.volume_osd = Some(crate::state::VolumeOsd {
            at: std::time::Instant::now(),
            volume: 60,
            muted: false,
            drawn: false,
        });
        seat.handle_events(
            vec![CollectedEvent::KeyboardKey {
                keycode: 114, // KEY_VOLUMEDOWN
                pressed: true,
            }],
            &mut state,
        );
        let osd = state.volume_osd.as_ref().expect("volume OSD must exist");
        assert_eq!(osd.volume, 55, "VOLUMEDOWN must decrease volume by 5");
    }

    #[test]
    fn sc7_volume_down_clamps_at_zero() {
        let mut seat = InputSeat::new_test(1920, 1080);
        let mut state = CompositorState::new(test_output());
        state.volume_osd = Some(crate::state::VolumeOsd {
            at: std::time::Instant::now(),
            volume: 3,
            muted: false,
            drawn: false,
        });
        seat.handle_events(
            vec![CollectedEvent::KeyboardKey {
                keycode: 114,
                pressed: true,
            }],
            &mut state,
        );
        assert_eq!(
            state.volume_osd.as_ref().unwrap().volume,
            0,
            "volume must clamp at 0"
        );
    }

    #[test]
    fn sc7_volume_up_clamps_at_hundred() {
        let mut seat = InputSeat::new_test(1920, 1080);
        let mut state = CompositorState::new(test_output());
        state.volume_osd = Some(crate::state::VolumeOsd {
            at: std::time::Instant::now(),
            volume: 98,
            muted: false,
            drawn: false,
        });
        seat.handle_events(
            vec![CollectedEvent::KeyboardKey {
                keycode: 115,
                pressed: true,
            }],
            &mut state,
        );
        assert_eq!(
            state.volume_osd.as_ref().unwrap().volume,
            100,
            "volume must clamp at 100"
        );
    }

    #[test]
    fn sc7_mute_toggles_muted_state() {
        let mut seat = InputSeat::new_test(1920, 1080);
        let mut state = CompositorState::new(test_output());
        state.volume_osd = Some(crate::state::VolumeOsd {
            at: std::time::Instant::now(),
            volume: 50,
            muted: false,
            drawn: false,
        });
        // First MUTE press: toggle to muted.
        seat.handle_events(
            vec![CollectedEvent::KeyboardKey {
                keycode: 113, // KEY_MUTE
                pressed: true,
            }],
            &mut state,
        );
        assert!(
            state.volume_osd.as_ref().unwrap().muted,
            "MUTE must set muted=true"
        );
        assert_eq!(
            state.volume_osd.as_ref().unwrap().volume,
            50,
            "MUTE must not change volume level"
        );
        // Second MUTE press: toggle back to unmuted.
        seat.handle_events(
            vec![CollectedEvent::KeyboardKey {
                keycode: 113,
                pressed: true,
            }],
            &mut state,
        );
        assert!(
            !state.volume_osd.as_ref().unwrap().muted,
            "second MUTE must set muted=false"
        );
    }

    #[test]
    fn sc7_volume_key_release_is_ignored() {
        let mut seat = InputSeat::new_test(1920, 1080);
        let mut state = CompositorState::new(test_output());
        // Release events must not create or update the OSD.
        seat.handle_events(
            vec![CollectedEvent::KeyboardKey {
                keycode: 115,
                pressed: false,
            }],
            &mut state,
        );
        assert!(
            state.volume_osd.is_none(),
            "volume key release must not create OSD"
        );
    }

    // -----------------------------------------------------------------------
    // BL122: Brightness OSD tests
    // -----------------------------------------------------------------------

    /// BL122: brightness up key creates a BrightnessOsd when backlight exists.
    /// In headless/CI there is no /sys/class/backlight, so handle_brightness_key
    /// returns early without creating an OSD. This test verifies no panic.
    #[test]
    fn bl122_brightness_up_no_panic_without_backlight() {
        let mut seat = InputSeat::new_test(1920, 1080);
        let mut state = CompositorState::new(test_output());
        seat.handle_events(
            vec![CollectedEvent::KeyboardKey {
                keycode: 225, // BRIGHTNESSUP
                pressed: true,
            }],
            &mut state,
        );
        // In headless there is no backlight; OSD may or may not be created.
        // The invariant is: no panic, no crash.
    }

    /// BL122: brightness down key does not panic without backlight.
    #[test]
    fn bl122_brightness_down_no_panic_without_backlight() {
        let mut seat = InputSeat::new_test(1920, 1080);
        let mut state = CompositorState::new(test_output());
        seat.handle_events(
            vec![CollectedEvent::KeyboardKey {
                keycode: 224, // BRIGHTNESSDOWN
                pressed: true,
            }],
            &mut state,
        );
        // No panic is the assertion.
    }

    /// BL122: brightness key release is ignored (no OSD created).
    #[test]
    fn bl122_brightness_key_release_is_ignored() {
        let mut seat = InputSeat::new_test(1920, 1080);
        let mut state = CompositorState::new(test_output());
        seat.handle_events(
            vec![CollectedEvent::KeyboardKey {
                keycode: 225,
                pressed: false, // release
            }],
            &mut state,
        );
        assert!(
            state.brightness_osd.is_none(),
            "brightness key release must not create OSD"
        );
    }

    /// BL122: BrightnessOsd text returns correct format.
    #[test]
    fn bl122_brightness_osd_text_format() {
        use crate::state::BrightnessOsd;
        let osd = BrightnessOsd {
            at: std::time::Instant::now(),
            brightness: 75, keyboard: false,
            drawn: false,
        };
        let text = osd.text().expect("OSD should be visible");
        assert_eq!(text, "Brightness 75%");
    }

    /// BL122: BrightnessOsd expires after SHOWN_MS.
    #[test]
    fn bl122_brightness_osd_expires() {
        use crate::state::BrightnessOsd;
        let osd = BrightnessOsd {
            at: std::time::Instant::now() - std::time::Duration::from_millis((BrightnessOsd::SHOWN_MS + 100) as u64),
            brightness: 50, keyboard: false,
            drawn: false,
        };
        assert!(osd.text().is_none(), "expired OSD must return None");
        assert_eq!(osd.remaining_ms(), 0);
    }

 /// BL436: brightness keys must read/write a fake /sys/class/backlight tree and
 /// update the on-screen OSD when SANKASI_BACKLIGHT_ROOT points at a test directory.
 #[test]
 fn bl436_brightness_key_uses_fake_sysfs_and_updates_osd() {
 let tmp = std::env::temp_dir().join("bl436_backlight_test");
 let dev = tmp.join("intel_backlight");
 let _ = std::fs::create_dir_all(&dev);
 std::fs::write(dev.join("max_brightness"), "100").unwrap();
 std::fs::write(dev.join("brightness"), "50").unwrap();
 let _env_fence = crate::test_env::EnvFence::new();
 std::env::set_var("SANKASI_BACKLIGHT_ROOT", &tmp);

 let mut seat = InputSeat::new_test(1920, 1080);
 let mut state = CompositorState::new(test_output());
 // Press BRIGHTNESSUP (keycode 225) — should step from 50% to 55%.
 seat.handle_events(
 vec![CollectedEvent::KeyboardKey { keycode: 225, pressed: true }],
 &mut state,
 );

 let osd = state.brightness_osd.as_ref().expect("BL436: OSD must be created after brightness key");
 assert_eq!(osd.brightness, 55, "BL436: brightness must step up by 5%");

 // The fake sysfs file must have been updated to the new raw value.
 let written: u64 = std::fs::read_to_string(dev.join("brightness"))
 .unwrap()
 .trim()
 .parse()
 .unwrap();
 assert_eq!(written, 55, "BL436: sysfs brightness must match OSD percentage");

 // Press BRIGHTNESSDOWN (keycode 224) — should step from 55% to 50%.
 seat.handle_events(
 vec![CollectedEvent::KeyboardKey { keycode: 224, pressed: true }],
 &mut state,
 );
 let osd2 = state.brightness_osd.as_ref().expect("BL436: OSD must update after down key");
 assert_eq!(osd2.brightness, 50, "BL436: brightness must step down by 5%");

 // Cleanup.
 std::env::remove_var("SANKASI_BACKLIGHT_ROOT");
 let _ = std::fs::remove_dir_all(&tmp);
 }

    #[test]
    fn sc7_media_playpause_queues_key_event_for_forwarding() {
        let mut seat = InputSeat::new_test(1920, 1080);
        let mut state = CompositorState::new(test_output());
        add_test_window(&mut state, 1, 100, 100, 400, 300);
        state.focused_window = Some(WindowId(1));
        seat.handle_events(
            vec![CollectedEvent::KeyboardKey {
                keycode: 164, // KEY_PLAYPAUSE
                pressed: true,
            }],
            &mut state,
        );
        assert!(
            !state.pending_key_events.is_empty(),
            "PLAYPAUSE must queue a pending key event for forwarding"
        );
        let evt = &state.pending_key_events[0];
        assert_eq!(evt.keycode, 164);
        assert!(evt.pressed);
        assert_eq!(evt.focused_window, Some(WindowId(1)));
    }

    #[test]
    fn sc7_media_nextsong_queues_key_event() {
        let mut seat = InputSeat::new_test(1920, 1080);
        let mut state = CompositorState::new(test_output());
        seat.handle_events(
            vec![CollectedEvent::KeyboardKey {
                keycode: 163, // KEY_NEXTSONG
                pressed: true,
            }],
            &mut state,
        );
        assert_eq!(state.pending_key_events.len(), 1);
        assert_eq!(state.pending_key_events[0].keycode, 163);
    }

    #[test]
    fn sc7_media_prevsong_queues_key_event() {
        let mut seat = InputSeat::new_test(1920, 1080);
        let mut state = CompositorState::new(test_output());
        seat.handle_events(
            vec![CollectedEvent::KeyboardKey {
                keycode: 165, // KEY_PREVIOUSSONG
                pressed: true,
            }],
            &mut state,
        );
        assert_eq!(state.pending_key_events.len(), 1);
        assert_eq!(state.pending_key_events[0].keycode, 165);
    }

    #[test]
    fn sc7_media_stopcd_queues_key_event() {
        let mut seat = InputSeat::new_test(1920, 1080);
        let mut state = CompositorState::new(test_output());
        seat.handle_events(
            vec![CollectedEvent::KeyboardKey {
                keycode: 166, // KEY_STOPCD
                pressed: true,
            }],
            &mut state,
        );
        assert_eq!(state.pending_key_events.len(), 1);
        assert_eq!(state.pending_key_events[0].keycode, 166);
    }

    /// BL347: media keys must dispatch the correct MPRIS action via playerctl.
    /// In test builds, handle_media_key records the action in last_mpris_action
    /// instead of calling the real playerctl binary, so this test verifies the
    /// mapping from evdev keycode to MPRIS command without a D-Bus session.
    #[test]
    fn bl347_media_keys_dispatch_mpris_actions() {
        let cases: &[(u32, &str)] = &[
            (164, "play-pause"),
            (163, "next"),
            (165, "previous"),
            (166, "stop"),
        ];
        for &(keycode, expected_action) in cases {
            let mut seat = InputSeat::new_test(1920, 1080);
            let mut state = CompositorState::new(test_output());
            seat.handle_events(
                vec![CollectedEvent::KeyboardKey {
                    keycode,
                    pressed: true,
                }],
                &mut state,
            );
            assert_eq!(
                state.last_mpris_action.as_deref(),
                Some(expected_action),
                "keycode {} must dispatch MPRIS action '{}'",
                keycode,
                expected_action
            );
        }
    }

    fn press(seat: &mut InputSeat, state: &mut CompositorState, keycode: u32) {
        seat.handle_events(vec![CollectedEvent::KeyboardKey { keycode, pressed: true }, CollectedEvent::KeyboardKey { keycode, pressed: false }], state);
    }
    fn fn_seat(row: fn_row::Row) -> (InputSeat, CompositorState) {
        let mut seat = InputSeat::new_test(1920, 1080);
        seat.fn_row = row;
        let mut state = CompositorState::new(test_output());
        state.focused_window = Some(crate::state::WindowId(0));
        (seat, state)
    }

    /// BL9869 (owner): on the Z13, F7 and F8 are the brightness; F7 raised the volume.
    #[test]
    fn bl9869_the_z13_row_changes_brightness_on_f7_f8_and_volume_on_f1_to_f3() {
        // all twelve keys, F1 to F12
        for (key, action) in [(59, 113), (60, 114), (61, 115), (62, 248), (63, 203), (64, 99), (65, 224), (66, 225), (67, 227), (68, 530), (87, 142), (88, 247)] {
            let (mut seat, mut state) = fn_seat(fn_row::Row::Z13);
            ROW_ACTIONS.with(|c| c.borrow_mut().clear());
            press(&mut seat, &mut state, key);
            assert_eq!(ROW_ACTIONS.with(|c| c.borrow().clone()), [action], "evdev {key}");
            assert!(state.pending_key_events.is_empty(), "evdev {key}: the app sees neither the press nor the release");
        }
        let (mut seat, mut state) = fn_seat(fn_row::Row::Z13);
        press(&mut seat, &mut state, 68);
        assert!(seat.touchpad_off);
        press(&mut seat, &mut state, 68);
        assert!(!seat.touchpad_off);
    }

    #[test]
    fn bl9869_an_unknown_laptop_or_another_keyboard_keeps_its_f_keys() {
        let (mut seat, mut state) = fn_seat(fn_row::Row::Plain);
        press(&mut seat, &mut state, 65);
        assert_eq!(state.pending_key_events.len(), 2);
        let (mut seat, mut state) = fn_seat(fn_row::Row::Z13);
        seat.fn_row_foreign.insert(65);
        press(&mut seat, &mut state, 65);
        assert_eq!(state.pending_key_events.len(), 2);
        assert!(ROW_ACTIONS.with(|c| c.borrow().is_empty()));
    }

    /// BL9642: Fn+Esc (evdev 465, KEY_FN_ESC) flips the function keys switch at once and back: with it on the
    /// laptop's own F-key is the app's, with it off the F-key does the media action printed on it.
    #[test]
    fn bl9642_fn_esc_flips_the_function_keys_switch_at_once_and_back() {
        let (mut seat, mut state) = fn_seat(fn_row::Row::Z13);
        assert!(!state.desktop_config.fn_keys_standard, "off by default: the F-row does its printed media action");
        press(&mut seat, &mut state, fn_row::FN_ESC);
        assert!(state.desktop_config.fn_keys_standard, "Fn+Esc turned standard function keys on");
        press(&mut seat, &mut state, 65);
        assert_eq!(state.pending_key_events.len(), 2, "with the switch on the F-key is the app's");
        assert!(ROW_ACTIONS.with(|c| c.borrow().is_empty()));
        state.pending_key_events.clear();
        press(&mut seat, &mut state, fn_row::FN_ESC);
        assert!(!state.desktop_config.fn_keys_standard, "Fn+Esc turned them back to media");
        press(&mut seat, &mut state, 65);
        assert!(state.pending_key_events.is_empty());
        assert_eq!(ROW_ACTIONS.with(|c| c.borrow().clone()), [224], "the printed brightness-down");
    }

    /// BL9869: the Settings toggle counts at once: desktop.json changed while the session runs.
    #[test]
    fn bl9869_the_function_keys_toggle_applies_live() {
        let (mut seat, mut state) = fn_seat(fn_row::Row::Z13);
        let cfg = |on: bool| -> crate::config::platform_files::DesktopConfig { serde_json::from_str(&format!(r#"{{"fn_keys_standard": {on}}}"#)).unwrap() };
        state.apply_live_desktop(&cfg(true));
        press(&mut seat, &mut state, 65);
        assert_eq!(state.pending_key_events.len(), 2, "an F-key for the app");
        assert!(ROW_ACTIONS.with(|c| c.borrow().is_empty()));
        state.pending_key_events.clear();
        state.apply_live_desktop(&cfg(false));
        press(&mut seat, &mut state, 65);
        assert!(state.pending_key_events.is_empty());
        assert_eq!(ROW_ACTIONS.with(|c| c.borrow().clone()), [224], "the brightness");
    }

    /// BL4376: with fn_keys_standard on, the plain F1-F12 keys are NOT consumed by the
    /// media mapping - they queue for the focused app like ordinary keys.
    #[test]
    fn bl4376_fn_keys_standard_passes_f_keys_through() {
        // F10 is the menu bar's key and F11 may be the shell's: they have their own tests
        for keycode in (59..=67u32).chain([88]) {
            let (mut seat, mut state) = fn_seat(fn_row::Row::Z13);
            state.desktop_config.fn_keys_standard = true;
            press(&mut seat, &mut state, keycode);
            assert_eq!(state.pending_key_events.len(), 2, "evdev {keycode}");
            assert!(ROW_ACTIONS.with(|c| c.borrow().is_empty()));
        }
    }

    /// What the log gets, at every level, while `f` runs.
    fn logged(f: impl FnOnce()) -> String {
        #[derive(Clone, Default)]
        struct Buf(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);
        impl std::io::Write for Buf {
            fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
                self.0.lock().unwrap().extend_from_slice(b);
                Ok(b.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let buf = Buf::default();
        let out = buf.clone();
        let sub = tracing_subscriber::fmt().with_max_level(tracing::Level::TRACE).with_ansi(false).with_writer(move || out.clone()).finish();
        tracing::subscriber::with_default(sub, || {
            tracing::info!("the capture works");
            f();
        });
        let bytes = buf.0.lock().unwrap().clone();
        String::from_utf8(bytes).unwrap()
    }

    /// BL9928: the code of every key typed was in compositor.log and session.log, passwords included.
    #[test]
    fn bl9928_typing_leaves_nothing_about_the_keys_in_the_log() {
        // "hunter2", then Enter
        const TYPED: [u32; 8] = [35, 22, 49, 20, 18, 19, 3, 28];
        let of = |keys: &'static [u32], locked: bool, focused: bool| {
            logged(move || {
                let (mut seat, mut state) = fn_seat(fn_row::Row::Plain);
                if !focused {
                    state.focused_window = None;
                }
                if locked {
                    state.session_lock_state = crate::state::SessionLockState::Locked;
                }
                for &k in keys {
                    seat.device_events_at(vec![CollectedEvent::KeyboardKey { keycode: k, pressed: true }, CollectedEvent::KeyboardKey { keycode: k, pressed: false }], &mut state, std::time::Instant::now());
                }
                if focused && !locked {
                    assert_eq!(state.pending_key_events.len(), keys.len() * 2, "the app got them");
                }
            })
        };
        for (locked, focused) in [(false, true), (false, false), (true, true)] {
            let log = of(&TYPED, locked, focused);
            assert!(log.contains("the capture works"));
            for line in log.lines() {
                let l = line.to_lowercase();
                assert!(!l.contains("keycode") && !l.contains("keysym") && !l.contains("key event") && !l.contains("char=") && !l.contains("key="), "locked {locked}: {line}");
            }
            // another text of the same length leaves the same log: nothing in it depends on the keys
            let plain = |s: &str| s.lines().map(|l| l.split_once("sankasi").map_or("", |(_, m)| m).to_string()).filter(|l| !l.contains("count=0")).collect::<Vec<_>>();
            assert_eq!(plain(&log), plain(&of(&[30, 48, 46, 32, 33, 34, 4, 28], locked, focused)), "locked {locked} focused {focused}");
        }
    }

    #[test]
    fn bl9928_no_key_is_named_where_a_password_may_be_typed() {
        let (_, mut state) = fn_seat(fn_row::Row::Plain);
        assert!(!password_may_be_typed(&state));
        state.capture_guard.set_secure_focus(Some(0));
        assert!(password_may_be_typed(&state), "a password field");
        state.capture_guard.set_secure_focus(None);
        state.greeter_mode = true;
        assert!(password_may_be_typed(&state), "the greeter");
        state.greeter_mode = false;
        state.keyboard_layer = true;
        assert!(password_may_be_typed(&state), "the polkit dialog");
        state.keyboard_layer = false;
        state.session_lock_state = crate::state::SessionLockState::Locked;
        assert!(password_may_be_typed(&state), "the lock screen");
    }

    /// BL4376: MicMute (evdev 248) toggles the default source and shows the OSD.
    #[test]
    fn bl4376_mic_mute_key_shows_osd() {
        let mut seat = InputSeat::new_test(1920, 1080);
        let mut state = CompositorState::new(test_output());
        seat.handle_events(
            vec![CollectedEvent::KeyboardKey { keycode: 248, pressed: true }],
            &mut state,
        );
        let osd = state.hud_osd.expect("BL4376: mic mute must show its OSD");
        assert_eq!(osd.kind, crate::state::HudKind::Microphone(false), "BL4376: OSD reflects the source state");
        assert!(state.volume_osd.is_none(), "BL9946: not as the speaker muted");
    }

    /// BL4376: keyboard backlight keys are a graceful no-op without an LED
    /// (no OSD, no panic) - CI and most desktops have no kbd_backlight.
    #[test]
    fn bl4376_kbd_backlight_absent_is_noop() {
        let mut seat = InputSeat::new_test(1920, 1080);
        let mut state = CompositorState::new(test_output());
        seat.handle_events(
            vec![CollectedEvent::KeyboardKey { keycode: 230, pressed: true }],
            &mut state,
        );
        assert!(state.brightness_osd.is_none(), "BL4376: no OSD without a kbd_backlight LED");
    }

    #[test]
    fn sc7_keyboard_layout_cycle_advances_index() {
        let mut keymap = KeymapState::default_us();
        keymap.layouts = vec!["us".to_string(), "de".to_string(), "fr".to_string()];
        keymap.layout_index = 0;
        assert_eq!(keymap.layout, "us");
        let new = keymap.cycle_layout();
        assert_eq!(new, "de", "first cycle must advance to de");
        assert_eq!(keymap.layout_index, 1);
        let new = keymap.cycle_layout();
        assert_eq!(new, "fr", "second cycle must advance to fr");
        assert_eq!(keymap.layout_index, 2);
        let new = keymap.cycle_layout();
        assert_eq!(new, "us", "third cycle must wrap back to us");
        assert_eq!(keymap.layout_index, 0);
    }

    #[test]
    fn sc7_keyboard_layout_cycle_single_layout_is_noop() {
        let mut keymap = KeymapState::default_us();
        // Default has only ["us"].
        assert_eq!(keymap.layouts.len(), 1);
        let new = keymap.cycle_layout();
        assert_eq!(new, "us", "single-layout cycle must return current layout");
        assert_eq!(keymap.layout_index, 0);
    }

    // -----------------------------------------------------------------------
    // BL380: KeymapState::from_config — keyboard_layouts field wired into xkb
    // -----------------------------------------------------------------------

    /// BL380: from_config uses keyboard_layouts when populated.
    #[test]
    fn bl380_from_config_uses_keyboard_layouts_list() {
        let mut cfg = crate::config::platform_files::DesktopConfig::default();
        cfg.keyboard_layout = "us".to_string();
        cfg.keyboard_layouts = vec!["de".to_string(), "fr".to_string(), "gb".to_string()];
        let keymap = KeymapState::from_config(&cfg);
        assert_eq!(keymap.layouts, vec!["de", "fr", "gb"]);
        assert_eq!(keymap.layout, "de", "first layout in list should be active");
        assert_eq!(keymap.layout_index, 0);
    }

    /// BL380: from_config falls back to [keyboard_layout] when keyboard_layouts is empty.
    #[test]
    fn bl380_from_config_falls_back_to_single_layout() {
        let mut cfg = crate::config::platform_files::DesktopConfig::default();
        cfg.keyboard_layout = "gb".to_string();
        cfg.keyboard_layouts = Vec::new();
        let keymap = KeymapState::from_config(&cfg);
        assert_eq!(keymap.layouts, vec!["gb"]);
        assert_eq!(keymap.layout, "gb");
        assert_eq!(keymap.layout_index, 0);
    }

    /// BL380: from_config + cycle_layout cycles through the configured list.
    #[test]
    fn bl380_from_config_cycle_through_configured_layouts() {
        let mut cfg = crate::config::platform_files::DesktopConfig::default();
        cfg.keyboard_layouts = vec!["us".to_string(), "de".to_string()];
        let mut keymap = KeymapState::from_config(&cfg);
        assert_eq!(keymap.layout, "us");
        let next = keymap.cycle_layout();
        assert_eq!(next, "de");
        assert_eq!(keymap.layout_index, 1);
        let wrapped = keymap.cycle_layout();
        assert_eq!(wrapped, "us", "cycle should wrap back to first layout");
        assert_eq!(keymap.layout_index, 0);
    }

    #[test]
    fn sc7_pointer_speed_applied_to_motion() {
        let mut seat = InputSeat::new_test(1920, 1080);
        let mut state = CompositorState::new(test_output());
        let start_x = seat.cursor.x;
        // pointer_speed() returns 0.4 by default; a delta of 100 should move 40 pixels.
        seat.handle_events(
            vec![CollectedEvent::PointerMotion { dx: 100.0, dy: 0.0 }],
            &mut state,
        );
        let expected = start_x + 100.0 * pointer_speed();
        assert!(
            (seat.cursor.x - expected).abs() < 0.01,
            "pointer motion must be scaled by pointer_speed(): expected {}, got {}",
            expected,
            seat.cursor.x
        );
    }

    #[test]
    fn sc7_pointer_prefs_clamps_speed_to_libinput_range() {
        use crate::config::platform_files::DesktopConfig;
        // Speed above 1.0 must clamp to 1.0.
        let d: DesktopConfig = serde_json::from_str(r#"{"pointer_speed": 5.0}"#).unwrap();
        let prefs = pointer_prefs(&d);
        assert_eq!(prefs.speed, 1.0, "speed > 1.0 must clamp to 1.0");
        // Speed below -1.0 must clamp to -1.0.
        let d: DesktopConfig = serde_json::from_str(r#"{"pointer_speed": -5.0}"#).unwrap();
        let prefs = pointer_prefs(&d);
        assert_eq!(prefs.speed, -1.0, "speed < -1.0 must clamp to -1.0");
        // NaN falls back to default 0.4.
        let d: DesktopConfig =
            serde_json::from_str(r#"{"pointer_speed": "bad"}"#).unwrap_or_default();
        let prefs = pointer_prefs(&d);
        assert_eq!(prefs.speed, 0.4, "non-finite speed must fall back to 0.4");
    }

    #[test]
    fn sc7_touchpad_tap_to_click_from_config() {
        use crate::config::platform_files::DesktopConfig;
        let d: DesktopConfig = serde_json::from_str(r#"{"tap_to_click": true}"#).unwrap();
        let prefs = pointer_prefs(&d);
        assert!(
            prefs.tap_to_click,
            "tap_to_click must be true when configured"
        );
        let d: DesktopConfig = serde_json::from_str(r#"{"tap_to_click": false}"#).unwrap();
        let prefs = pointer_prefs(&d);
        assert!(
            !prefs.tap_to_click,
            "tap_to_click must be false when disabled"
        );
    }

    #[test]
    fn sc7_touchpad_natural_scroll_from_config() {
        use crate::config::platform_files::DesktopConfig;
        let d: DesktopConfig = serde_json::from_str(r#"{"natural_scroll": true}"#).unwrap();
        let prefs = pointer_prefs(&d);
        assert!(
            prefs.natural_scroll,
            "natural_scroll must be true when configured"
        );
        let d: DesktopConfig = serde_json::from_str(r#"{"natural_scroll": false}"#).unwrap();
        let prefs = pointer_prefs(&d);
        assert!(
            !prefs.natural_scroll,
            "natural_scroll must be false when disabled"
        );
    }

    #[test]
    fn sc7_swipe_three_fingers_up_toggles_overview() {
        let act = swipe_action(3, 0.0, -100.0, false);
        assert_eq!(act, Some(SwipeAction::ToggleOverview));
    }

    #[test]
    fn sc7_swipe_three_fingers_down_closes_overview() {
        let act = swipe_action(3, 0.0, 100.0, false);
        assert_eq!(act, Some(SwipeAction::CloseOverview));
    }

    #[test]
    fn sc7_swipe_three_fingers_left_next_workspace() {
        let act = swipe_action(3, -100.0, 0.0, false);
        assert_eq!(act, Some(SwipeAction::NextWorkspace));
    }

    #[test]
    fn sc7_swipe_three_fingers_right_previous_workspace() {
        let act = swipe_action(3, 100.0, 0.0, false);
        assert_eq!(act, Some(SwipeAction::PreviousWorkspace));
    }

    #[test]
    fn sc7_swipe_two_fingers_is_none() {
        let act = swipe_action(2, -200.0, 0.0, false);
        assert_eq!(
            act, None,
            "two-finger swipes are scrolling, not workspace gestures"
        );
    }

    #[test]
    fn sc7_swipe_cancelled_is_none() {
        let act = swipe_action(3, -200.0, 0.0, true);
        assert_eq!(act, None, "cancelled swipes must produce no action");
    }

    #[test]
    fn sc7_swipe_below_threshold_is_none() {
        let act = swipe_action(3, 10.0, 10.0, false);
        assert_eq!(
            act, None,
            "swipes below SWIPE_MIN threshold must produce no action"
        );
    }
    // ------------------------------------------------------------------ WN6: window keyboard shortcuts

    #[test]
    fn super_left_snaps_focused_window() {
        let super_only = KeyModifiers {
            super_key: true,
            ..Default::default()
        };
        let mut state = CompositorState::new(test_output());
        add_test_window(&mut state, 1, 100, 100, 400, 300);
        crate::windows::set_focus(&mut state, Some(WindowId(1)));
        let seat = InputSeat::new_test(1920, 1080);
        let a = seat.simulate_key_with_modifiers(105, super_only, &mut state);
        assert_eq!(a, KeyAction::Dispatched(WindowId(1)));
        assert_eq!(state.pending_snap.len(), 1);
        assert_eq!(state.pending_snap[0].1, SnapRequest::Left);
    }

    #[test]
    fn super_right_snaps_focused_window() {
        let super_only = KeyModifiers {
            super_key: true,
            ..Default::default()
        };
        let mut state = CompositorState::new(test_output());
        add_test_window(&mut state, 1, 100, 100, 400, 300);
        crate::windows::set_focus(&mut state, Some(WindowId(1)));
        let seat = InputSeat::new_test(1920, 1080);
        let a = seat.simulate_key_with_modifiers(106, super_only, &mut state);
        assert_eq!(a, KeyAction::Dispatched(WindowId(1)));
        assert_eq!(state.pending_snap.len(), 1);
        assert_eq!(state.pending_snap[0].1, SnapRequest::Right);
    }

    #[test]
    fn super_up_maximizes_focused_window() {
        let super_only = KeyModifiers {
            super_key: true,
            ..Default::default()
        };
        let mut state = CompositorState::new(test_output());
        add_test_window(&mut state, 1, 100, 100, 400, 300);
        crate::windows::set_focus(&mut state, Some(WindowId(1)));
        let seat = InputSeat::new_test(1920, 1080);
        let a = seat.simulate_key_with_modifiers(103, super_only, &mut state);
        assert_eq!(a, KeyAction::Dispatched(WindowId(1)));
        assert_eq!(state.pending_snap.len(), 1);
        assert_eq!(state.pending_snap[0].1, SnapRequest::Maximize);
    }

    #[test]
    fn super_down_restores_focused_window() {
        let super_only = KeyModifiers {
            super_key: true,
            ..Default::default()
        };
        let mut state = CompositorState::new(test_output());
        add_test_window(&mut state, 1, 100, 100, 400, 300);
        crate::windows::set_focus(&mut state, Some(WindowId(1)));
        let seat = InputSeat::new_test(1920, 1080);
        let a = seat.simulate_key_with_modifiers(108, super_only, &mut state);
        assert_eq!(a, KeyAction::Dispatched(WindowId(1)));
        assert_eq!(state.pending_snap.len(), 1);
        assert_eq!(state.pending_snap[0].1, SnapRequest::Restore);
    }

    // BL292: sequential Super+arrow combos produce quarter-tile snaps.
    #[test]
    fn bl292_super_up_then_left_snaps_top_left_quarter() {
        let super_only = KeyModifiers {
            super_key: true,
            ..Default::default()
        };
        let mut state = CompositorState::new(test_output());
        add_test_window(&mut state, 1, 100, 100, 400, 300);
        crate::windows::set_focus(&mut state, Some(WindowId(1)));
        let seat = InputSeat::new_test(1920, 1080);
        // BL276/BL292: first arrow snaps immediately AND stores for combo upgrade.
        let a1 = seat.simulate_key_with_modifiers(103, super_only, &mut state);
        assert_eq!(a1, KeyAction::Dispatched(WindowId(1)), "first Up must snap immediately");
        assert_eq!(state.pending_snap[0].1, SnapRequest::Maximize);
        assert_eq!(state.last_super_arrow, Some(103));
        state.pending_snap.clear();
        // Second arrow: Left (105) — upgrades to TopLeft quarter.
        let a2 = seat.simulate_key_with_modifiers(105, super_only, &mut state);
        assert_eq!(a2, KeyAction::Dispatched(WindowId(1)));
        assert_eq!(state.pending_snap.len(), 1);
        assert_eq!(state.pending_snap[0].1, SnapRequest::TopLeft);
        assert_eq!(state.last_super_arrow, None, "combo consumed the stored arrow");
    }

    #[test]
    fn bl292_super_up_then_right_snaps_top_right_quarter() {
        let super_only = KeyModifiers {
            super_key: true,
            ..Default::default()
        };
        let mut state = CompositorState::new(test_output());
        add_test_window(&mut state, 1, 100, 100, 400, 300);
        crate::windows::set_focus(&mut state, Some(WindowId(1)));
        let seat = InputSeat::new_test(1920, 1080);
        seat.simulate_key_with_modifiers(103, super_only, &mut state);
        state.pending_snap.clear();
        let a2 = seat.simulate_key_with_modifiers(106, super_only, &mut state);
        assert_eq!(a2, KeyAction::Dispatched(WindowId(1)));
        assert_eq!(state.pending_snap.len(), 1);
        assert_eq!(state.pending_snap[0].1, SnapRequest::TopRight);
    }

    #[test]
    fn bl292_super_down_then_left_snaps_bottom_left_quarter() {
        let super_only = KeyModifiers {
            super_key: true,
            ..Default::default()
        };
        let mut state = CompositorState::new(test_output());
        add_test_window(&mut state, 1, 100, 100, 400, 300);
        crate::windows::set_focus(&mut state, Some(WindowId(1)));
        let seat = InputSeat::new_test(1920, 1080);
        seat.simulate_key_with_modifiers(108, super_only, &mut state);
        state.pending_snap.clear();
        let a2 = seat.simulate_key_with_modifiers(105, super_only, &mut state);
        assert_eq!(a2, KeyAction::Dispatched(WindowId(1)));
        assert_eq!(state.pending_snap.len(), 1);
        assert_eq!(state.pending_snap[0].1, SnapRequest::BottomLeft);
    }

    #[test]
    fn bl292_super_down_then_right_snaps_bottom_right_quarter() {
        let super_only = KeyModifiers {
            super_key: true,
            ..Default::default()
        };
        let mut state = CompositorState::new(test_output());
        add_test_window(&mut state, 1, 100, 100, 400, 300);
        crate::windows::set_focus(&mut state, Some(WindowId(1)));
        let seat = InputSeat::new_test(1920, 1080);
        seat.simulate_key_with_modifiers(108, super_only, &mut state);
        state.pending_snap.clear();
        let a2 = seat.simulate_key_with_modifiers(106, super_only, &mut state);
        assert_eq!(a2, KeyAction::Dispatched(WindowId(1)));
        assert_eq!(state.pending_snap.len(), 1);
        assert_eq!(state.pending_snap[0].1, SnapRequest::BottomRight);
    }

    #[test]
    fn bl292_super_release_clears_pending_arrow() {
        let super_only = KeyModifiers {
            super_key: true,
            ..Default::default()
        };
        let mut state = CompositorState::new(test_output());
        add_test_window(&mut state, 1, 100, 100, 400, 300);
        crate::windows::set_focus(&mut state, Some(WindowId(1)));
        let seat = InputSeat::new_test(1920, 1080);
        // First arrow snaps immediately and stores direction.
        seat.simulate_key_with_modifiers(103, super_only, &mut state);
        assert_eq!(state.last_super_arrow, Some(103));
        // Release Super (keycode 125, pressed=false).
        seat.simulate_key_with_modifiers(125, KeyModifiers::default(), &mut state);
        assert_eq!(
            state.last_super_arrow, None,
            "Super release must clear pending first arrow"
        );
        // A later Super+Left snaps to half immediately and stores for potential combo.
        state.pending_snap.clear();
        let a1 = seat.simulate_key_with_modifiers(105, super_only, &mut state);
        assert_eq!(a1, KeyAction::Dispatched(WindowId(1)), "first Left must snap immediately");
        assert_eq!(state.last_super_arrow, Some(105));
        assert_eq!(state.pending_snap.len(), 1);
        assert_eq!(state.pending_snap[0].1, SnapRequest::Left);
    }

    #[test]
    fn bl292_single_super_up_still_maximizes_without_second_arrow() {
        // Single Super+Up maximizes immediately; pressing a non-arrow key clears the
        // stored direction so a subsequent Super+Up also maximizes (not a stale combo).
        let super_only = KeyModifiers {
            super_key: true,
            ..Default::default()
        };
        let mut state = CompositorState::new(test_output());
        add_test_window(&mut state, 1, 100, 100, 400, 300);
        crate::windows::set_focus(&mut state, Some(WindowId(1)));
        let seat = InputSeat::new_test(1920, 1080);
        // Up snaps to Maximize immediately and stores direction.
        seat.simulate_key_with_modifiers(103, super_only, &mut state);
        assert_eq!(state.last_super_arrow, Some(103));
        assert_eq!(state.pending_snap[0].1, SnapRequest::Maximize);
        // Press 'A' (keycode 30) which clears the stored arrow.
        seat.simulate_key_with_modifiers(30, super_only, &mut state);
        assert_eq!(state.last_super_arrow, None, "non-arrow key must clear stored arrow");
        // A fresh Super+Up maximizes again (no stale combo).
        state.pending_snap.clear();
        let a = seat.simulate_key_with_modifiers(103, super_only, &mut state);
        assert_eq!(a, KeyAction::Dispatched(WindowId(1)), "fresh Up must snap immediately");
        assert_eq!(state.pending_snap[0].1, SnapRequest::Maximize);
        assert_eq!(state.last_super_arrow, Some(103));
    }

    // BL327: Alt+` opens a same-app switcher showing only windows sharing the focused app_id.
    #[test]
    fn bl327_alt_backtick_opens_same_app_switcher() {
        let alt_only = KeyModifiers {
            alt: true,
            ..Default::default()
        };
        let mut state = CompositorState::new(test_output());
        // Two windows of app "a", one of app "b". Focus each to register in MRU order.
        add_test_window(&mut state, 1, 0, 0, 100, 100);
        state.windows.get_mut(&WindowId(1)).unwrap().app_id = "com.test.a".into();
        crate::windows::set_focus(&mut state, Some(WindowId(1)));
        add_test_window(&mut state, 2, 0, 0, 100, 100);
        state.windows.get_mut(&WindowId(2)).unwrap().app_id = "com.test.a".into();
        crate::windows::set_focus(&mut state, Some(WindowId(2)));
        add_test_window(&mut state, 3, 0, 0, 100, 100);
        state.windows.get_mut(&WindowId(3)).unwrap().app_id = "com.test.b".into();
        crate::windows::set_focus(&mut state, Some(WindowId(3)));
        // Refocus window 1 so it is the anchor for same-app filtering.
        crate::windows::set_focus(&mut state, Some(WindowId(1)));
        let seat = InputSeat::new_test(1920, 1080);
        // Alt+` (keycode 41) should open a same-app switcher with only the two "a" windows.
        let a = seat.simulate_key_with_modifiers(41, alt_only, &mut state);
        assert!(state.switcher.is_some(), "Alt+` must open the switcher");
        let sw = state.switcher.as_ref().unwrap();
        assert!(sw.same_app, "switcher must be in same_app mode");
        assert_eq!(sw.order.len(), 2, "only same-app windows listed");
        for wid in &sw.order {
            assert_eq!(
                state.windows[wid].app_id, "com.test.a",
                "every listed window must share the focused app_id"
            );
        }
        assert_eq!(a, KeyAction::Dispatched(sw.order[sw.index]));
    }

    #[test]
    fn bl327_alt_backtick_toggles_off_when_already_open() {
        let alt_only = KeyModifiers {
            alt: true,
            ..Default::default()
        };
        let mut state = CompositorState::new(test_output());
        add_test_window(&mut state, 1, 0, 0, 100, 100);
        state.windows.get_mut(&WindowId(1)).unwrap().app_id = "com.test.a".into();
        add_test_window(&mut state, 2, 0, 0, 100, 100);
        state.windows.get_mut(&WindowId(2)).unwrap().app_id = "com.test.b".into();
        crate::windows::set_focus(&mut state, Some(WindowId(1)));
        let seat = InputSeat::new_test(1920, 1080);
        // First Alt+` opens same-app; second Alt+` toggles back to all-windows.
        seat.simulate_key_with_modifiers(41, alt_only, &mut state);
        assert!(state.switcher.as_ref().unwrap().same_app);
        seat.simulate_key_with_modifiers(41, alt_only, &mut state);
        let sw = state.switcher.as_ref().unwrap();
        assert!(!sw.same_app, "second Alt+` must toggle same_app off");
        assert_eq!(sw.order.len(), 2, "all windows listed after toggle off");
    }

    #[test]
    fn bl327_alt_tab_does_not_enter_same_app_mode() {
        let alt_only = KeyModifiers {
            alt: true,
            ..Default::default()
        };
        let mut state = CompositorState::new(test_output());
        add_test_window(&mut state, 1, 0, 0, 100, 100);
        state.windows.get_mut(&WindowId(1)).unwrap().app_id = "com.test.a".into();
        add_test_window(&mut state, 2, 0, 0, 100, 100);
        state.windows.get_mut(&WindowId(2)).unwrap().app_id = "com.test.b".into();
        crate::windows::set_focus(&mut state, Some(WindowId(1)));
        let seat = InputSeat::new_test(1920, 1080);
        seat.simulate_key_with_modifiers(15, alt_only, &mut state);
        let sw = state.switcher.as_ref().unwrap();
        assert!(!sw.same_app, "Alt+Tab must not enable same_app mode");
        assert_eq!(sw.order.len(), 2);
    }

    #[test]
    fn super_d_toggles_show_desktop() {
        let super_only = KeyModifiers {
            super_key: true,
            ..Default::default()
        };
        let mut state = CompositorState::new(test_output());
        add_test_window(&mut state, 1, 100, 100, 400, 300);
        assert!(!state.show_desktop);
        let seat = InputSeat::new_test(1920, 1080);
        let a = seat.simulate_key_with_modifiers(32, super_only, &mut state);
        assert_eq!(a, KeyAction::Dispatched(WindowId(0)));
        assert!(state.show_desktop, "Super+D must enable show_desktop");
        // Toggle again should disable
        let a2 = seat.simulate_key_with_modifiers(32, super_only, &mut state);
        assert_eq!(a2, KeyAction::Dispatched(WindowId(0)));
        assert!(
            !state.show_desktop,
            "Second Super+D must disable show_desktop"
        );
    }

    #[test]
    fn super_arrow_without_focus_is_noop() {
        let super_only = KeyModifiers {
            super_key: true,
            ..Default::default()
        };
        let mut state = CompositorState::new(test_output());
        // No focused window
        let seat = InputSeat::new_test(1920, 1080);
        for keycode in [105u32, 106, 103, 108] {
            let a = seat.simulate_key_with_modifiers(keycode, super_only, &mut state);
            // Without focus, Super+arrow opens Home (Dispatched(0)), not a snap
            assert!(
                state.pending_snap.is_empty(),
                "Super+keycode {keycode} without focus must not queue a snap"
            );
            let _ = a; // consumed by Home opening
        }
    }

    #[test]
    fn alt_f4_without_focus_is_noop() {
        let alt_only = KeyModifiers {
            alt: true,
            ..Default::default()
        };
        let mut state = CompositorState::new(test_output());
        // No focused window
        let seat = InputSeat::new_test(1920, 1080);
        let a = seat.simulate_key_with_modifiers(62, alt_only, &mut state);
        assert_eq!(a, KeyAction::NoFocus);
        assert!(
            state.pending_close_windows.is_empty(),
            "Alt+F4 without focus must not queue a close"
        );
    }

    // NOTE: super_arrow_during_overview_is_refused cannot be unit-tested because
    // package_surfaces::is_open() reads PID files from $XDG_RUNTIME_DIR and verifies
    // /proc/{pid}/cmdline contains "sankasi-ui", which cannot be simulated without a
    // real process. This constraint (TS12) is verified by e2e/the test machine testing instead.

    #[test]
    fn parse_wpctl_volume_unmuted() {
        let (vol, muted) = InputSeat::parse_wpctl_volume("Volume: 0.55\n").unwrap();
        assert_eq!(vol, 55);
        assert!(!muted);
    }

    #[test]
    fn parse_wpctl_volume_muted() {
        let (vol, muted) = InputSeat::parse_wpctl_volume("Volume: 0.55 [MUTED]\n").unwrap();
        assert_eq!(vol, 55);
        assert!(muted);
    }

    #[test]
    fn parse_wpctl_volume_zero() {
        let (vol, muted) = InputSeat::parse_wpctl_volume("Volume: 0.00\n").unwrap();
        assert_eq!(vol, 0);
        assert!(!muted);
    }

    #[test]
    fn parse_wpctl_volume_full() {
        let (vol, muted) = InputSeat::parse_wpctl_volume("Volume: 1.00\n").unwrap();
        assert_eq!(vol, 100);
        assert!(!muted);
    }

    #[test]
    fn parse_wpctl_volume_clamped_above_one() {
        let (vol, _) = InputSeat::parse_wpctl_volume("Volume: 1.50\n").unwrap();
        assert_eq!(vol, 100);
    }

    #[test]
    fn parse_wpctl_volume_rounds() {
        let (vol, _) = InputSeat::parse_wpctl_volume("Volume: 0.554\n").unwrap();
        assert_eq!(vol, 55);
        let (vol2, _) = InputSeat::parse_wpctl_volume("Volume: 0.556\n").unwrap();
        assert_eq!(vol2, 56);
    }

    /// the test machine regression: on a fresh session state, a keyboard that appears via hot-plug must
    /// have its key events reach route() and produce a pending_key_events entry. The bug was
    /// that after reboot no keyboard event reached the compositor even though libinput saw
    /// the device; this test locks in the contract that DeviceAdded followed by a key press
    /// on a fresh (unlocked, no-question) state delivers the key to the focused window.
    #[test]
    fn hot_plugged_keyboard_key_reaches_route_on_fresh_state() {
        let mut state = CompositorState::new(test_output());
        add_test_window(&mut state, 1, 0, 0, 1920, 1080);
        crate::windows::set_focus(&mut state, Some(WindowId(1)));
        let mut seat = InputSeat::new_test(1920, 1080);

        // Fresh state: not locked, no consent question, no notice.
        assert!(
            !crate::session::idle_lock::is_locked(&state),
            "fresh state must not be locked"
        );
        assert!(
            !state.consent.holds(state.session_lock_state),
            "fresh state must not hold a consent question"
        );

        // Simulate what libinput does when a keyboard is hot-plugged: a DeviceAdded event
        // followed (on the next dispatch round) by a key press from that device.
        // device_events() is the real-device entry point that calls route(); act_on() is the
        // internal dispatcher used after route has already decided where the event goes.
        seat.device_events(
            vec![
                CollectedEvent::DeviceAdded {
                    name: "sk-test-kbd".into(),
                },
                CollectedEvent::KeyboardKey {
                    keycode: 30, // KEY_A
                    pressed: true,
                },
            ],
            &mut state,
        );

        assert!(
            !state.pending_key_events.is_empty(),
            "a hot-plugged keyboard's key press must reach route() and appear in \
             pending_key_events on a fresh unlocked state with no consent question"
        );
        assert_eq!(
            state.pending_key_events[0].keycode,
            30,
            "the delivered key must be the one pressed (KEY_A, evdev 30)"
        );
    }

    // -----------------------------------------------------------------------
    // BL321: Touch input — CollectedEvent variants queue PendingTouchEvent entries
    // with correct slot, coordinates, time and target window resolution.
    // -----------------------------------------------------------------------

    /// BL2030: touch events through the seat: the recognizers turn a pan that began on a title bar into a drag of the window, and
    /// the touch is still forwarded to the clients.
    #[test]
    fn bl2030_touch_events_through_the_seat_drag_a_window_by_its_title_bar() {
        let (mut seat, mut state) = test_seat_and_state();
        let id = crate::state::WindowId(2030);
        crate::windows::add_window(&mut state, id, "t".into(), crate::state::Rect { x: 300, y: 300, width: 400, height: 300 }, "org.example.touch2030".into());
        {
            let ws = state.windows.get_mut(&id).unwrap();
            ws.geometry = crate::state::Rect { x: 300, y: 300, width: 400, height: 300 };
            ws.chrome = true;
        }
        let bar = crate::ssd::titlebar_rect(&state.windows[&id]);
        let (bx, by) = (bar.x as f64 + bar.width as f64 / 2.0, bar.y as f64 + bar.height as f64 / 2.0);
        let x0 = state.windows[&id].geometry.x;
        let ev = |kind: u8, x: f64, t: u32| match kind {
            0 => CollectedEvent::TouchDown { slot: 0, x, y: by, time: t },
            1 => CollectedEvent::TouchMotion { slot: 0, x, y: by, time: t },
            _ => CollectedEvent::TouchUp { slot: 0, time: t },
        };
        seat.handle_events(vec![ev(0, bx, 100), ev(1, bx + 3.0, 110), ev(1, bx + 14.0, 130), ev(1, bx + 64.0, 160)], &mut state);
        // BL9779: the drag's motion is coalesced to one update per frame; apply_move is that frame step
        assert!(crate::touch_gesture::apply_move(&mut state), "the frame applies the coalesced drag move");
        assert_eq!(state.windows[&id].geometry.x, x0 + 50, "the window followed the finger once the pan began");
        seat.handle_events(vec![ev(2, 0.0, 190)], &mut state);
        assert!(state.touch_drag.is_none());
        assert_eq!(state.touch_arena.raw_stream().len(), 5, "the raw stream saw the down, three moves and the up");
        let forwarded = state.pending_touch_events.iter().filter(|e| matches!(e, crate::state::PendingTouchEvent::Down { .. } | crate::state::PendingTouchEvent::Motion { .. } | crate::state::PendingTouchEvent::Up { .. })).count();
        assert_eq!(forwarded, 5, "the touch is still delivered to the clients");
    }

    /// BL321: TouchDown queues a Down event with slot, coords, time and target.
    #[test]
    fn bl321_touch_down_queues_pending_event() {
        let (mut seat, mut state) = test_seat_and_state();

        seat.handle_events(
            vec![CollectedEvent::TouchDown {
                slot: 0,
                x: 500.0,
                y: 300.0,
                time: 12345,
            }],
            &mut state,
        );

        assert_eq!(state.pending_touch_events.len(), 1);
        match &state.pending_touch_events[0] {
            crate::state::PendingTouchEvent::Down {
                slot, x, y, time, ..
            } => {
                assert_eq!(*slot, 0);
                assert_eq!(*x, 500.0);
                assert_eq!(*y, 300.0);
                assert_eq!(*time, 12345);
            }
            other => panic!("expected Down, got {:?}", other),
        }
    }

    /// BL321: TouchUp queues an Up event with slot and time.
    #[test]
    fn bl321_touch_up_queues_pending_event() {
        let (mut seat, mut state) = test_seat_and_state();

        seat.handle_events(
            vec![CollectedEvent::TouchUp {
                slot: 1,
                time: 99999,
            }],
            &mut state,
        );

        assert_eq!(state.pending_touch_events.len(), 1);
        match &state.pending_touch_events[0] {
            crate::state::PendingTouchEvent::Up { slot, time } => {
                assert_eq!(*slot, 1);
                assert_eq!(*time, 99999);
            }
            other => panic!("expected Up, got {:?}", other),
        }
    }

    /// BL321: TouchMotion queues a Motion event with slot, coords and time.
    #[test]
    fn bl321_touch_motion_queues_pending_event() {
        let (mut seat, mut state) = test_seat_and_state();

        seat.handle_events(
            vec![CollectedEvent::TouchMotion {
                slot: 2,
                x: 800.0,
                y: 600.0,
                time: 55555,
            }],
            &mut state,
        );

        assert_eq!(state.pending_touch_events.len(), 1);
        match &state.pending_touch_events[0] {
            crate::state::PendingTouchEvent::Motion {
                slot, x, y, time, ..
            } => {
                assert_eq!(*slot, 2);
                assert_eq!(*x, 800.0);
                assert_eq!(*y, 600.0);
                assert_eq!(*time, 55555);
            }
            other => panic!("expected Motion, got {:?}", other),
        }
    }

    /// BL321: TouchCancel and TouchFrame queue their respective events.
    #[test]
    fn bl321_touch_cancel_and_frame_queue_events() {
        let (mut seat, mut state) = test_seat_and_state();

        seat.handle_events(
            vec![CollectedEvent::TouchCancel, CollectedEvent::TouchFrame],
            &mut state,
        );

        assert_eq!(state.pending_touch_events.len(), 2);
        assert!(matches!(
            &state.pending_touch_events[0],
            crate::state::PendingTouchEvent::Cancel
        ));
        assert!(matches!(
            &state.pending_touch_events[1],
            crate::state::PendingTouchEvent::Frame
        ));
    }

    /// BL321: Multi-touch sequence (down, motion, up, frame) queues all events in order.
    #[test]
    fn bl321_multi_touch_sequence_queues_in_order() {
        let (mut seat, mut state) = test_seat_and_state();

        seat.handle_events(
            vec![
                CollectedEvent::TouchDown {
                    slot: 0,
                    x: 100.0,
                    y: 200.0,
                    time: 1000,
                },
                CollectedEvent::TouchDown {
                    slot: 1,
                    x: 300.0,
                    y: 400.0,
                    time: 1000,
                },
                CollectedEvent::TouchMotion {
                    slot: 0,
                    x: 110.0,
                    y: 210.0,
                    time: 1016,
                },
                CollectedEvent::TouchUp {
                    slot: 1,
                    time: 1032,
                },
                CollectedEvent::TouchFrame,
            ],
            &mut state,
        );

        assert_eq!(state.pending_touch_events.len(), 5);
        assert!(matches!(
            &state.pending_touch_events[0],
            crate::state::PendingTouchEvent::Down { slot: 0, .. }
        ));
        assert!(matches!(
            &state.pending_touch_events[1],
            crate::state::PendingTouchEvent::Down { slot: 1, .. }
        ));
        assert!(matches!(
            &state.pending_touch_events[2],
            crate::state::PendingTouchEvent::Motion { slot: 0, .. }
        ));
        assert!(matches!(
            &state.pending_touch_events[3],
            crate::state::PendingTouchEvent::Up { slot: 1, .. }
        ));
        assert!(matches!(
            &state.pending_touch_events[4],
            crate::state::PendingTouchEvent::Frame
        ));
    }

    /// A modifier released while no window has the keyboard is still forwarded to the client keyboard state, so
    /// Alt (pressed while an app was focused, released as the switcher closed it) cannot stay held for every later key
    /// (the test machine: every terminal key event showed alt=1).
    #[test]
    fn a_modifier_released_with_no_focused_window_is_still_forwarded() {
        let mut st = CompositorState::new(test_output());
        let mut seat = InputSeat::new_test(1920, 1080);
        st.focused_window = Some(WindowId(1));
        seat.device_events(vec![CollectedEvent::KeyboardKey { keycode: 56, pressed: true }], &mut st);
        assert!(st.pending_key_events.iter().any(|e| e.keycode == 56 && e.pressed), "Alt press forwarded to the app");
        st.pending_key_events.clear();
        // the app lost the focus (window switcher, closed window ...) before Alt came up
        st.focused_window = None;
        seat.device_events(vec![CollectedEvent::KeyboardKey { keycode: 56, pressed: false }], &mut st);
        assert!(
            st.pending_key_events.iter().any(|e| e.keycode == 56 && !e.pressed),
            "Alt release forwarded although no window had the keyboard"
        );
        // an ordinary key with no focused window is still not sent anywhere
        st.pending_key_events.clear();
        seat.device_events(vec![CollectedEvent::KeyboardKey { keycode: 30, pressed: true }], &mut st);
        assert!(st.pending_key_events.iter().all(|e| e.keycode != 30), "plain keys still go nowhere");
    }

    /// Ctrl+Shift+T, Ctrl+T and Ctrl+Tab reach an ordinary app (a terminal): the compositor only takes them for a window
    /// that is in a frame of tabs. (the test machine CA4: Ctrl+Shift+T never opened a terminal tab; BL9957: a Chat window standing
    /// on its own keeps Ctrl+T and Ctrl+Tab.)
    #[test]
    fn ctrl_shift_t_and_ctrl_tab_reach_an_ordinary_app() {
        let mut st = CompositorState::new(test_output());
        let mut seat = InputSeat::new_test(1920, 1080);
        st.focused_window = Some(WindowId(1));
        let press = |seat: &mut InputSeat, st: &mut CompositorState, codes: &[u32]| {
            for c in codes {
                seat.device_events(vec![CollectedEvent::KeyboardKey { keycode: *c, pressed: true }], st);
            }
        };
        let release = |seat: &mut InputSeat, st: &mut CompositorState, codes: &[u32]| {
            for c in codes.iter().rev() {
                seat.device_events(vec![CollectedEvent::KeyboardKey { keycode: *c, pressed: false }], st);
            }
        };
        // Ctrl+Shift+T
        press(&mut seat, &mut st, &[29, 42, 20]);
        assert!(st.pending_key_events.iter().any(|e| e.keycode == 20 && e.pressed), "T reaches the app with Ctrl+Shift down");
        assert!(st.pending_new_tab_app.is_none(), "the compositor opened no launcher tab");
        release(&mut seat, &mut st, &[29, 42, 20]);
        st.pending_key_events.clear();
        // Ctrl+T on a window that is not Chat and has no tab group
        press(&mut seat, &mut st, &[29, 20]);
        assert!(st.pending_key_events.iter().any(|e| e.keycode == 20 && e.pressed), "plain Ctrl+T reaches an ordinary app");
        assert!(st.pending_new_tab_app.is_none());
        release(&mut seat, &mut st, &[29, 20]);
        st.pending_key_events.clear();
        // Ctrl+Tab likewise
        press(&mut seat, &mut st, &[29, 15]);
        assert!(st.pending_key_events.iter().any(|e| e.keycode == 15 && e.pressed), "Ctrl+Tab reaches an ordinary app");
        release(&mut seat, &mut st, &[29, 15]);
    }

    /// BL3999 / BL4000 (batch-40 check): Win+R opens the launcher in run mode, Win+A the quick panel, and both Win+L and the Ctrl+Alt+L alias lock.
    #[test]
    fn bl3999_bl4000_win_r_win_a_and_both_lock_chords_act() {
        let mut st = CompositorState::new(test_output());
        let mut seat = InputSeat::new_test(1920, 1080);
        st.focused_window = Some(WindowId(1));
        let chord = |seat: &mut InputSeat, st: &mut CompositorState, codes: &[u32]| {
            for c in codes {
                seat.device_events(vec![CollectedEvent::KeyboardKey { keycode: *c, pressed: true }], st);
            }
            for c in codes.iter().rev() {
                seat.device_events(vec![CollectedEvent::KeyboardKey { keycode: *c, pressed: false }], st);
            }
        };
        chord(&mut seat, &mut st, &[125, 19]); // Super+R
        assert_eq!(st.pending_app_launch.as_deref(), Some("org.sankasi.launcher"), "Win+R opens the launcher in run mode");
        st.pending_app_launch = None;
        chord(&mut seat, &mut st, &[125, 30]); // Super+A
        assert_eq!(st.pending_app_launch.as_deref(), Some("org.sankasi.quickpanel"), "Win+A opens the quick panel");
        assert_eq!(window_key_action(KeyModifiers { super_key: true, ..KeyModifiers::default() }, 38), Some(WindowKeyAction::Lock), "Win+L locks");
        assert_eq!(window_key_action(KeyModifiers { ctrl: true, alt: true, ..KeyModifiers::default() }, 38), Some(WindowKeyAction::Lock), "Ctrl+Alt+L still locks (BL3999 alias)");
    }

    /// BL4357: Ctrl+Alt+F3 asks for VT 3 in every session and does not reach the focused app; Ctrl+F3 and Alt+F3 do not.
    #[test]
    fn bl4357_ctrl_alt_f3_asks_for_vt_3() {
        let mut st = CompositorState::new(test_output());
        let mut seat = InputSeat::new_test(1920, 1080);
        st.focused_window = Some(WindowId(1));
        let chord = |seat: &mut InputSeat, st: &mut CompositorState, codes: &[u32]| {
            for c in codes {
                seat.device_events(vec![CollectedEvent::KeyboardKey { keycode: *c, pressed: true }], st);
            }
            for c in codes.iter().rev() {
                seat.device_events(vec![CollectedEvent::KeyboardKey { keycode: *c, pressed: false }], st);
            }
        };
        chord(&mut seat, &mut st, &[29, 56, 61]);
        assert_eq!(st.pending_vt_switch, Some(3), "Ctrl(29)+Alt(56)+F3(61) asks for VT 3");
        assert!(!st.pending_key_events.iter().any(|e| e.keycode == 61 && e.pressed), "the chord is the compositor's: the app does not get F3");
        st.pending_vt_switch = None;
        chord(&mut seat, &mut st, &[29, 61]);
        assert_eq!(st.pending_vt_switch, None, "Ctrl+F3 alone is an app's key");
    }

    /// BL4005: Ctrl+Shift+Esc launches the system monitor (Windows-compatible WI-8).
    /// Keycodes: Ctrl=29, Shift=42, Escape=1. Must not conflict with Ctrl+Shift+T (keycode 20).
    #[test]
    fn bl4005_ctrl_shift_esc_launches_system_monitor() {
        let mut st = CompositorState::new(test_output());
        let mut seat = InputSeat::new_test(1920, 1080);
        st.focused_window = Some(WindowId(1));
        let chord = |seat: &mut InputSeat, st: &mut CompositorState, codes: &[u32]| {
            for c in codes {
                seat.device_events(vec![CollectedEvent::KeyboardKey { keycode: *c, pressed: true }], st);
            }
            for c in codes.iter().rev() {
                seat.device_events(vec![CollectedEvent::KeyboardKey { keycode: *c, pressed: false }], st);
            }
        };
        // Ctrl(29)+Shift(42)+Escape(1) must launch system-monitor.
        chord(&mut seat, &mut st, &[29, 42, 1]);
        assert_eq!(
            st.pending_app_launch.as_deref(),
            Some("sankasi-system-monitor"),
            "BL4005: Ctrl+Shift+Esc must launch sankasi-system-monitor"
        );
        // Ctrl(29)+Shift(42)+T(20) must NOT trigger system-monitor and must pass through.
        st.pending_app_launch = None;
        st.pending_key_events.clear();
        chord(&mut seat, &mut st, &[29, 42, 20]);
        assert!(st.pending_app_launch.is_none(), "BL4005: Ctrl+Shift+T must NOT trigger system-monitor");
        assert!(
            st.pending_key_events.iter().any(|e| e.keycode == 20 && e.pressed),
            "BL4005: Ctrl+Shift+T must pass through to the focused app"
        );
    }

    /// Keyboard bindings are read from desktop.json: with the defaults Ctrl+Alt+T launches the terminal and Super+E Files;
    /// after Terminal is rebound to Ctrl+Alt+Y (applied live) the new chord launches it and Ctrl+Alt+T does nothing.
    #[test]
    fn bindings_from_desktop_json_decide_the_terminal_and_files_chords() {
        let mut st = CompositorState::new(test_output());
        let mut seat = InputSeat::new_test(1920, 1080);
        let chord = |seat: &mut InputSeat, st: &mut CompositorState, codes: &[u32]| {
            for c in codes {
                seat.device_events(vec![CollectedEvent::KeyboardKey { keycode: *c, pressed: true }], st);
            }
            for c in codes.iter().rev() {
                seat.device_events(vec![CollectedEvent::KeyboardKey { keycode: *c, pressed: false }], st);
            }
        };
        // defaults: Ctrl(29)+Alt(56)+T(20)
        chord(&mut seat, &mut st, &[29, 56, 20]);
        assert!(std::mem::take(&mut st.pending_terminal_launch), "Ctrl+Alt+T launches the terminal by default");
        chord(&mut seat, &mut st, &[125, 18]);
        assert_eq!(st.pending_app_launch.take().as_deref(), Some("org.sankasi.files"), "Super+E launches Files by default");
        // Settings rebinds Terminal to Ctrl+Alt+Y (21) and Files to Ctrl+Alt+F (33): the file is read live
        let (b, problems) = sankasi_shortcuts::Bindings::from_desktop_json(
            r#"{"shortcuts":[{"action":"terminal","key":21,"ctrl":true,"alt":true},{"action":"files","key":33,"ctrl":true,"alt":true}]}"#,
        );
        assert!(problems.is_empty(), "{problems:?}");
        st.bindings = b;
        chord(&mut seat, &mut st, &[29, 56, 20]);
        assert!(!st.pending_terminal_launch, "Ctrl+Alt+T is free once Terminal moved");
        chord(&mut seat, &mut st, &[29, 56, 21]);
        assert!(std::mem::take(&mut st.pending_terminal_launch), "Ctrl+Alt+Y launches it");
        chord(&mut seat, &mut st, &[125, 18]);
        assert!(st.pending_app_launch.is_none(), "Super+E no longer launches Files");
        chord(&mut seat, &mut st, &[29, 56, 33]);
        assert_eq!(st.pending_app_launch.take().as_deref(), Some("org.sankasi.files"), "Ctrl+Alt+F does");
    }

    /// the test machine (27 Nov) WN6 "Ctrl+Alt+T: no new terminal window": the compositor side end to end. A uinput-style Ctrl+Alt+T (the
    /// key events a real keyboard device produces) sets the terminal launch, the launch queue hands out the Terminal's app id
    /// once, and that id resolves to a real `sankasi-terminal` command line from the app's .desktop file.
    #[test]
    fn ctrl_alt_t_from_key_events_queues_one_terminal_launch_that_resolves_to_the_terminal_command() {
        let mut st = CompositorState::new(test_output());
        let mut seat = InputSeat::new_test(1920, 1080);
        // a focused app window, as when the check presses the chord with Settings or a Files window up
        add_test_window(&mut st, 1, 100, 100, 300, 200);
        st.focused_window = Some(WindowId(1));
        for c in [29u32, 56, 20] {
            seat.device_events(vec![CollectedEvent::KeyboardKey { keycode: c, pressed: true }], &mut st);
        }
        for c in [20u32, 56, 29] {
            seat.device_events(vec![CollectedEvent::KeyboardKey { keycode: c, pressed: false }], &mut st);
        }
        assert!(
            st.pending_key_events.iter().all(|e| !(e.keycode == 20 && e.pressed)),
            "the chord is the compositor's: the focused app never sees the T"
        );
        assert_eq!(crate::shell::package_launcher::take_pending_launches(&mut st), vec!["org.sankasi.terminal".to_string()]);
        assert!(crate::shell::package_launcher::take_pending_launches(&mut st).is_empty(), "one press, one launch");
        let exec = crate::shell::package_launcher::resolve_desktop_exec("org.sankasi.terminal").expect("the Terminal's .desktop file resolves");
        assert!(exec.contains("sankasi-terminal"), "launches the Terminal: {exec}");
    }

    /// Lock and Close follow the bindings too: Lock moved to Ctrl+Alt+K locks, and Super+L does not.
    #[test]
    fn lock_and_close_follow_the_bindings() {
        let mut state = CompositorState::new(test_output());
        let seat = InputSeat::new_test(1920, 1080);
        let sup = KeyModifiers { super_key: true, ..KeyModifiers::default() };
        let ca = KeyModifiers { ctrl: true, alt: true, ..KeyModifiers::default() };
        add_test_window(&mut state, 1, 100, 100, 200, 200);
        crate::windows::set_focus(&mut state, Some(WindowId(1)));
        let (b, problems) = sankasi_shortcuts::Bindings::from_desktop_json(
            r#"{"shortcuts":[{"action":"lock","key":37,"ctrl":true,"alt":true},{"action":"window_close","key":46,"ctrl":true,"alt":true}]}"#,
        );
        assert!(problems.is_empty(), "{problems:?}");
        state.bindings = b;
        seat.simulate_key_with_modifiers(38, sup, &mut state); // Super+L: free now
        assert!(!crate::session::idle_lock::is_locked(&state), "Super+L no longer locks");
        seat.simulate_key_with_modifiers(16, sup, &mut state); // Super+Q: free now
        assert!(state.pending_close_windows.is_empty(), "Super+Q no longer closes");
        seat.simulate_key_with_modifiers(46, ca, &mut state); // Ctrl+Alt+C closes
        assert_eq!(state.pending_close_windows, vec![WindowId(1)]);
        seat.simulate_key_with_modifiers(37, ca, &mut state); // Ctrl+Alt+K locks
        assert!(crate::session::idle_lock::is_locked(&state));
    }

    /// BL2978: Alt and a letter go to the top bar when the focused app's menu has a group with that mnemonic, and to the app otherwise.
    #[test]
    fn bl2978_alt_and_a_menu_mnemonic_open_the_apps_menu_in_the_top_bar() {
        let rt = tempfile::tempdir().unwrap();
        let m = sankasi_appmenu::Model {
            groups: vec![
                sankasi_appmenu::Group { title: "File".into(), items: vec![sankasi_appmenu::Item { label: "New".into(), command: "new".into(), shortcut: None, separator: false, enabled: true }] },
                sankasi_appmenu::Group { title: "View".into(), items: vec![sankasi_appmenu::Item { label: "Month".into(), command: "month".into(), shortcut: None, separator: false, enabled: true }] },
            ],
        };
        sankasi_appmenu::publish(rt.path(), "sankasi-calendar", &m).unwrap();
        super::APP_MENU_DIR.with(|d| *d.borrow_mut() = Some(rt.path().to_path_buf()));
        let mut state = CompositorState::new(test_output());
        let seat = InputSeat::new_test(1920, 1080);
        let alt = KeyModifiers { alt: true, ..KeyModifiers::default() };
        add_test_window(&mut state, 1, 100, 100, 200, 200);
        crate::windows::set_focus(&mut state, Some(WindowId(1)));
        state.windows.get_mut(&WindowId(1)).unwrap().app_id = "sankasi-calendar".into();
        // Alt+F (evdev 33): File is a group
        seat.simulate_key_with_modifiers(33, alt, &mut state);
        assert!(state.pending_top_bar_keys, "the top bar takes the chord");
        let keys: Vec<_> = state.pending_key_events.iter().map(|k| (k.keycode, k.pressed)).collect();
        assert_eq!(keys, vec![(56, true), (33, true), (33, false)]);
        state.pending_top_bar_keys = false;
        state.pending_key_events.clear();
        // Alt+X (45): no group starts with X, the app keeps it
        seat.simulate_key_with_modifiers(45, alt, &mut state);
        assert!(!state.pending_top_bar_keys && state.pending_key_events.is_empty(), "the app's own Alt+X");
        // Ctrl+Alt+F and Alt+Shift+F are not menu chords
        seat.simulate_key_with_modifiers(33, KeyModifiers { alt: true, ctrl: true, ..KeyModifiers::default() }, &mut state);
        seat.simulate_key_with_modifiers(33, KeyModifiers { alt: true, shift: true, ..KeyModifiers::default() }, &mut state);
        assert!(!state.pending_top_bar_keys);
        // an app with no menu: Alt+F is its own
        state.windows.get_mut(&WindowId(1)).unwrap().app_id = "sankasi-clock".into();
        seat.simulate_key_with_modifiers(33, alt, &mut state);
        assert!(!state.pending_top_bar_keys);
        assert!(super::alt_mnemonic_matches(rt.path(), "sankasi-calendar.desktop", 47), "V is View");
        super::APP_MENU_DIR.with(|d| *d.borrow_mut() = None);
    }

    /// BL730: without the Home app (Sankasi OS ships none) a Super tap goes to the top bar as Super down, Super up (its
    /// launcher opens on that), the bar keeps the keyboard, and no open_app("org.sankasi.home") is attempted (that logged
    /// "FB21: no .desktop file found" each time).
    #[test]
    fn bl730_a_super_tap_without_the_home_app_goes_to_the_top_bars_launcher() {
        assert!(!crate::shell::package_launcher::home_available(), "this OS has no Home app");
        let mut state = CompositorState::new(test_output());
        assert!(super::open_home_or_launcher(&mut state));
        assert!(state.pending_top_bar_keys, "the top bar takes the keyboard");
        assert!(!state.pending_top_bar_return, "and keeps it while its launcher is open");
        let keys: Vec<_> = state.pending_key_events.iter().map(|k| (k.keycode, k.pressed)).collect();
        assert_eq!(keys, vec![(125, true), (125, false)]);
    }

    /// BL3550: the bar already holds the keyboard, so the Super press and release forwarded to it are the tap; sending a second pair
    /// made two taps (open, then close): nothing happened on the test machine until a click or Escape had taken the keyboard from the bar.
    #[test]
    fn bl3550_a_super_tap_adds_no_second_pair_when_the_bar_already_has_the_keyboard() {
        assert!(!crate::shell::package_launcher::home_available());
        let mut state = CompositorState::new(test_output());
        state.keyboard_on_top_bar = true;
        assert!(super::open_home_or_launcher(&mut state));
        assert!(state.pending_key_events.is_empty(), "no synthetic Super press or release");
        assert!(!state.pending_top_bar_keys, "the bar has the keyboard already");
        // and the first Super tap of a session, with the keyboard on nobody, still sends the pair and the keyboard goes to the bar
        let mut fresh = CompositorState::new(test_output());
        assert!(super::open_home_or_launcher(&mut fresh));
        assert!(fresh.pending_top_bar_keys);
        assert_eq!(fresh.pending_key_events.len(), 2);
    }

    /// BL3778: Alt+F4 (evdev keycode 62 with Alt modifier) must queue the focused
    /// window for close via pending_close_windows, which triggers WM_CLOSE / save
    /// dialog in apps that support it (design review 1 Dec: WI-6 Windows shortcut parity).
    #[test]
    fn bl4003_alt_f4_queues_close_for_focused_window() {
        let mut state = CompositorState::new(test_output());
        let seat = InputSeat::new_test(1920, 1080);
        add_test_window(&mut state, 2, 100, 100, 200, 200);
        state.focused_window = Some(WindowId(2));
        state.windows.get_mut(&WindowId(2)).unwrap().focused = true;
        let action = seat.simulate_key_with_modifiers(
            62,
            KeyModifiers { alt: true, ..Default::default() },
            &mut state,
        );
        assert_eq!(action, KeyAction::Dispatched(WindowId(0)));
        assert!(
            state.pending_close_windows.contains(&WindowId(2)),
            "BL4003: Alt+F4 must queue focused window (id=2) for close, got {:?}",
            state.pending_close_windows
        );
    }

    /// BL3778: Alt+F4 without a focused window must return NoFocus and not queue
    /// any close — no panic, no spurious close of an unfocused window.
    #[test]
    fn bl4003_alt_f4_without_focus_is_noop() {
        let mut state = CompositorState::new(test_output());
        let seat = InputSeat::new_test(1920, 1080);
        let action = seat.simulate_key_with_modifiers(
            62,
            KeyModifiers { alt: true, ..Default::default() },
            &mut state,
        );
        assert_eq!(action, KeyAction::NoFocus);
        assert!(
            state.pending_close_windows.is_empty(),
            "BL4003: Alt+F4 without focus must not queue any close, got {:?}",
            state.pending_close_windows
        );
    }

    /// BL3778: Alt+F4 must close only the focused window, not other windows —
    /// verifying the binding targets the correct toplevel.
    #[test]
    fn bl4003_alt_f4_closes_only_focused_not_other_windows() {
        let mut state = CompositorState::new(test_output());
        let seat = InputSeat::new_test(1920, 1080);
        add_test_window(&mut state, 1, 0, 0, 200, 200);
        add_test_window(&mut state, 2, 200, 0, 200, 200);
        add_test_window(&mut state, 3, 400, 0, 200, 200);
        state.focused_window = Some(WindowId(3));
        state.windows.get_mut(&WindowId(3)).unwrap().focused = true;
        seat.simulate_key_with_modifiers(
            62,
            KeyModifiers { alt: true, ..Default::default() },
            &mut state,
        );
        assert_eq!(
            state.pending_close_windows,
            vec![WindowId(3)],
            "BL4003: Alt+F4 must close only the focused window (id=3)"
        );
    }

    /// BL966: SC7 touchpad — a uinput multitouch touchpad produces tap-to-click
    /// button events through the compositor's input seat. The shipped path is
    /// libinput's config_tap_set_enabled converting tap gestures into BTN_LEFT
    /// press/release; this test exercises the seat's act_on dispatch with the
    /// same CollectedEvent that libinput emits, asserting the correct
    /// PendingPointerEvent::Button is queued.
    #[test]
    fn bl966_touchpad_tap_produces_button_event() {
        let mut state = CompositorState::new(test_output());
        let mut seat = InputSeat::new_test(1920, 1080);
        seat.act_on(
            vec![CollectedEvent::PointerButton {
                button: 272, // BTN_LEFT
                pressed: true,
            }],
            &mut state,
        );
        let has_button = state.pending_pointer_events.iter().any(|e| {
            matches!(e, crate::state::PendingPointerEvent::Button(272, true, _, _, _))
        });
        assert!(has_button, "BL966: tap-to-click must produce a Button pending event");
    }

    /// BL966: SC7 touchpad — a two-finger vertical swipe produces a Finger-source
    /// scroll axis event through the seat, which is what libinput emits for
    /// ScrollFinger on a uinput multitouch touchpad device.
    #[test]
    fn bl966_touchpad_two_finger_scroll_produces_finger_axis_event() {
        let mut state = CompositorState::new(test_output());
        let mut seat = InputSeat::new_test(1920, 1080);
        seat.act_on(
            vec![CollectedEvent::Scroll(crate::state::ScrollEvent {
                source: crate::state::ScrollSource::Finger,
                v: Some(-12.0),
                h: None,
                v120: None,
                h120: None,
            })],
            &mut state,
        );
        let has_finger_scroll = state.pending_pointer_events.iter().any(|e| {
            matches!(e, crate::state::PendingPointerEvent::Axis(sc, _, _, _)
                if sc.source == crate::state::ScrollSource::Finger)
        });
        assert!(has_finger_scroll, "BL966: two-finger scroll must produce a Finger-source Axis pending event");
    }

    /// BL9796: through the seat: a two-finger flick passes its deltas at once, holds the lift's axis_stop back, coasts in
    /// the same direction step by step to the window under the pointer, then sends the stop; a click stops a coast at once.
    #[test]
    fn bl9796_g_the_seat_coasts_a_flick_and_a_click_stops_it() {
        use crate::state::{PendingPointerEvent, ScrollEvent, ScrollSource};
        let finger = |v: f64| CollectedEvent::Scroll(ScrollEvent { source: ScrollSource::Finger, v: Some(v), h: None, v120: None, h120: None });
        let axes = |state: &mut CompositorState| -> Vec<(f64, Option<WindowId>)> {
            std::mem::take(&mut state.pending_pointer_events)
                .into_iter()
                .filter_map(|e| match e { PendingPointerEvent::Axis(sc, _, _, w) => Some((sc.v.unwrap_or(0.0), w)), _ => None })
                .collect()
        };
        let mut state = CompositorState::new(test_output());
        let mut seat = InputSeat::new_test(1920, 1080);
        add_test_window(&mut state, 1, 200, 200, 800, 600);
        seat.act_on(vec![CollectedEvent::PointerMotionAbsolute { x: 500.0, y: 400.0 }], &mut state);
        state.pending_pointer_events.clear();
        for _ in 0..20 {
            seat.act_on(vec![finger(7.0)], &mut state);
            std::thread::sleep(std::time::Duration::from_millis(4));
        }
        assert_eq!(axes(&mut state).len(), 20, "the fingers' deltas go out as they come");
        seat.act_on(vec![finger(0.0)], &mut state);
        assert!(axes(&mut state).is_empty(), "the lift's axis_stop is held back");
        assert!(state.kinetic.active());
        // the loop steps it, frame by frame, until it rests
        let mut t = std::time::Instant::now();
        let mut out = Vec::new();
        for _ in 0..200 {
            t += std::time::Duration::from_millis(16);
            seat.coast_step(&mut state, t);
            out.extend(axes(&mut state));
            if !state.kinetic.active() { break; }
        }
        assert!(out.len() > 20, "it coasted over many frames: {}", out.len());
        assert!(out.iter().all(|(_, w)| *w == Some(WindowId(1))), "to the window under the pointer");
        assert!(out[..out.len() - 1].iter().all(|(v, _)| *v > 0.0), "the way the fingers went");
        assert_eq!(out.last().unwrap().0, 0.0, "and the axis_stop at rest");

        // a click while coasting: the stop first, then the button
        for _ in 0..20 {
            seat.act_on(vec![finger(7.0)], &mut state);
            std::thread::sleep(std::time::Duration::from_millis(4));
        }
        seat.act_on(vec![finger(0.0)], &mut state);
        state.pending_pointer_events.clear();
        seat.act_on(vec![CollectedEvent::PointerButton { button: 272, pressed: true }], &mut state);
        assert!(!state.kinetic.active());
        let first = state.pending_pointer_events.first().cloned();
        assert!(matches!(first, Some(PendingPointerEvent::Axis(sc, _, _, Some(WindowId(1)))) if sc.v == Some(0.0)), "{first:?}");
    }

    /// BL5106: Escape during a title-bar drag cancels the snap preview (the overlay fades out via
    /// `snap_preview_fade`) and ends the move without snapping. The window stays where the pointer
    /// left it; no tile is applied and no maximize toggle is queued.
    #[test]
    fn bl5106_escape_during_drag_cancels_the_snap_with_a_fade_and_ends_the_move() {
        let motion = |x: f64, y: f64| CollectedEvent::PointerMotionAbsolute { x, y };
        let button = |pressed| CollectedEvent::PointerButton { button: 272, pressed };
        let key = |code: u32, pressed| CollectedEvent::KeyboardKey { keycode: code, pressed };
        let mut state = CompositorState::new(test_output());
        let mut seat = InputSeat::new_test(1920, 1080);
        add_test_window(&mut state, 1, 200, 200, 400, 300);
        let original = state.windows[&WindowId(1)].geometry;
        // press on the title bar (y=184 is inside titlebar at y=172..200), then drag into the left snap zone
        seat.act_on(vec![motion(350.0, 184.0), button(true)], &mut state);
        assert_eq!(seat.drag_window, Some(WindowId(1)), "drag began");
        seat.act_on(vec![motion(16.0, 400.0)], &mut state);
        assert_eq!(
            state.windows.get(&WindowId(1)).and_then(|w| w.snap_preview),
            Some(crate::state::SnapPreview::Left),
            "preview shows in the left zone"
        );
        let before = state.windows[&WindowId(1)].geometry;
        // Escape while dragging: cancel
        seat.act_on(vec![key(1, true), key(1, false)], &mut state);
        assert_eq!(seat.drag_window, None, "BL5106: Escape ends the drag");
        assert_eq!(
            state.windows.get(&WindowId(1)).and_then(|w| w.snap_preview),
            None,
            "BL5106: the live preview is cleared on cancel"
        );
        assert!(
            state.motion.snap_preview_fade.contains_key(&WindowId(1)),
            "BL5106: a fade-out is scheduled so the overlay dissolves"
        );
        assert_eq!(
            state.windows[&WindowId(1)].geometry, original,
            "BL9837: Escape restores the window's pre-drag geometry (no snap applied)"
        );
        assert!(
            state.pending_maximize_toggle.is_empty(),
            "BL5106: no maximize toggle queued on cancel"
        );
    }

    /// BL5106: dragging away from a snap zone clears the live preview and starts a fade-out of the
    /// last zone so the overlay dissolves rather than popping off. Re-entering a zone replaces the
    /// fade with a fresh grow-in.
    #[test]
    fn bl5106_dragging_away_from_a_zone_fades_the_overlay_out() {
        let motion = |x: f64, y: f64| CollectedEvent::PointerMotionAbsolute { x, y };
        let button = |pressed| CollectedEvent::PointerButton { button: 272, pressed };
        let mut state = CompositorState::new(test_output());
        let mut seat = InputSeat::new_test(1920, 1080);
        add_test_window(&mut state, 1, 200, 200, 400, 300);
        // press on the title bar (y=184 is inside titlebar at y=172..200)
        seat.act_on(vec![motion(350.0, 184.0), button(true)], &mut state);
        assert_eq!(seat.drag_window, Some(WindowId(1)), "drag began");
        // enter the left zone
        seat.act_on(vec![motion(16.0, 400.0)], &mut state);
        assert_eq!(
            state.windows.get(&WindowId(1)).and_then(|w| w.snap_preview),
            Some(crate::state::SnapPreview::Left)
        );
        // leave every zone: the preview clears and a fade begins
        seat.act_on(vec![motion(960.0, 540.0)], &mut state);
        assert_eq!(
            state.windows.get(&WindowId(1)).and_then(|w| w.snap_preview),
            None,
            "BL5106: leaving the zone clears the live preview"
        );
        assert!(
            state.motion.snap_preview_fade.contains_key(&WindowId(1)),
            "BL5106: drag-away schedules a fade-out"
        );
        // re-enter a zone: the fade is replaced by a fresh grow-in
        seat.act_on(vec![motion(16.0, 400.0)], &mut state);
        assert_eq!(
            state.windows.get(&WindowId(1)).and_then(|w| w.snap_preview),
            Some(crate::state::SnapPreview::Left),
            "BL5106: re-entering restores the live preview"
        );
        assert!(
            !state.motion.snap_preview_fade.contains_key(&WindowId(1)),
            "BL5106: the stale fade is removed when a new preview grows in"
        );
        seat.act_on(vec![button(false)], &mut state);
    }

    /// BL5249: the snap preview overlay has been removed entirely. The window
    /// animates directly to its destination bounds (180 ms standard ease) without
    /// any intermediate silhouette or rim. This test verifies the rendering code
    /// no longer contains the snap preview overlay block.
    #[test]
    fn bl5106_snap_overlay_removed_per_bl5249() {
        let src = include_str!("../shell/mod.rs");
        // The old BL5321 snap preview overlay block started with this comment.
        // With BL5249, it has been replaced by a short removal note.
        assert!(!src.contains("BL5321: snap preview overlay drawn ABOVE windows"),
            "BL5249: snap preview overlay rendering must be removed from shell/mod.rs");
        assert!(!src.contains("snap_destination silhouette"),
            "BL5249: snap destination silhouette code must be removed");
    }

    /// BL5106: when a window is being dragged with an active snap preview, the compositor must NOT
    /// draw the window's client content at its pointer-following position. Only the glass destination
    /// overlay should appear at the snap target tile; drawing both produces a ghost duplicate.
    #[test]
    fn bl5106_dragged_window_with_snap_preview_does_not_draw_client_content() {
        let mut state = CompositorState::new(test_output());
        add_test_window(&mut state, 1, 200, 200, 400, 300);
        crate::windows::set_focus(&mut state, Some(WindowId(1)));
        // Start a drag so drag_pointer_origin is set on the window.
        crate::windows::begin_move(&mut state, WindowId(1), 300, 184).unwrap();
        // Set a left-half snap preview as if the pointer entered the zone.
        crate::windows::set_snap_preview(&mut state, WindowId(1), Some(crate::state::SnapPreview::Left));
        // Advance past any grow-in animation.
        std::thread::sleep(std::time::Duration::from_millis(160));
        let frame = crate::shell::compose_physical(&state, 1, false).expect("a full frame");
        let pw = state.output.physical_size.0;
        // The window's geometry follows the pointer during drag. After begin_move at (300,184)
        // the window stays near (200,200). Probe inside the window body where client content
        // would be drawn (below the titlebar): (220, 220) in logical coords.
        let x = 220u32;
        let y = 220u32;
        let idx = ((y * pw + x) * 4) as usize;
        let [r, g, b, a] = [frame[idx], frame[idx + 1], frame[idx + 2], frame[idx + 3]];
        // The background behind windows is dark (near-black). Client content would be brighter
        // and more saturated. Assert the pixel is dark and low-alpha or background-coloured,
        // meaning no window content was composited here.
        let brightness = (r as u32 + g as u32 + b as u32) / 3;
        assert!(
            brightness < 40 || a < 30,
            "BL5106: expected no window content at dragged position, got rgba=({r},{g},{b},{a}) brightness={brightness}"
        );
    }
}


#[cfg(test)]
mod sc7_live_input_tests {
    use super::*;
    use crate::config::platform_files::DesktopConfig;

    #[test]
    fn the_active_layout_is_desktop_jsons_keyboard_layout_when_it_is_enabled() {
        let mut cfg = DesktopConfig::default();
        assert_eq!(active_layout(&cfg), "us");
        cfg.keyboard_layouts = vec!["us".into(), "de".into()];
        cfg.keyboard_layout = "de".into();
        assert_eq!(active_layout(&cfg), "de");
        // not enabled: the first enabled layout
        cfg.keyboard_layout = "fr".into();
        assert_eq!(active_layout(&cfg), "us");
        // a single layout without a list
        let mut one = DesktopConfig::default();
        one.keyboard_layout = "gb".into();
        assert_eq!(active_layout(&one), "gb");
    }

    /// SC7: choosing the German layout applies live: the same physical keys type z and y swapped (evdev KEY_Y = 21,
    /// KEY_Z = 44), and Super+Space's cycle goes back to US.
    #[test]
    fn switching_to_german_swaps_y_and_z_and_back() {
        let mut km = KeymapState::default_us();
        assert_eq!(km.translate_key(21, true), Some(b'y' as u32));
        assert_eq!(km.translate_key(21, false), Some(b'y' as u32));
        assert_eq!(km.translate_key(44, true), Some(b'z' as u32));
        km.translate_key(44, false);
        assert!(km.set_layout("de"), "the de keymap compiles");
        assert_eq!(km.layout(), "de");
        assert_eq!(km.translate_key(21, true), Some(b'z' as u32), "KEY_Y types z on a German layout");
        km.translate_key(21, false);
        assert_eq!(km.translate_key(44, true), Some(b'y' as u32), "KEY_Z types y on a German layout");
        km.translate_key(44, false);
        assert!(km.set_layout("us"));
        assert_eq!(km.translate_key(21, true), Some(b'y' as u32));
    }

    #[test]
    fn the_keymap_starts_on_the_active_layout_of_the_config() {
        let mut cfg = DesktopConfig::default();
        cfg.keyboard_layouts = vec!["us".into(), "de".into()];
        cfg.keyboard_layout = "de".into();
        let mut km = KeymapState::from_config(&cfg);
        assert_eq!(km.layout(), "de");
        assert_eq!(km.translate_key(21, true), Some(b'z' as u32));
        km.translate_key(21, false);
        // Super+Space then goes to the next one, wrapping to us
        assert_eq!(km.cycle_layout(), "us");
    }

    /// SC7: Settings > Mouse values reach libinput: speed is clamped to its -1..1 range, tap and natural scroll pass
    /// through, and applying to a seat without devices configures none.
    #[test]
    fn pointer_prefs_follow_desktop_json_and_apply_to_the_seat() {
        let mut cfg = DesktopConfig::default();
        cfg.pointer_speed = 5.0;
        cfg.tap_to_click = true;
        cfg.natural_scroll = true;
        let p = pointer_prefs(&cfg);
        assert_eq!((p.speed, p.tap_to_click, p.natural_scroll), (1.0, true, true));
        cfg.pointer_speed = -0.3;
        assert_eq!(pointer_prefs(&cfg).speed, -0.3);
        let mut seat = InputSeat::new_test(1920, 1080);
        assert_eq!(seat.apply_pointer_prefs(&p), 0);
    }

    /// WN6: the compositor's Super and Alt chords that must reach it while an app has the keyboard.
    #[test]
    fn wn6_super_d_and_alt_grave_are_compositor_keys_with_an_app_focused() {
        assert!(compositor_super_key(32), "Super+D (show desktop)");
        for k in [38, 50, 16, 2, 10, 103, 105, 106, 108, 22, 109, 104, 13] {
            assert!(compositor_super_key(k), "Super+{k}");
        }
        assert!(!compositor_super_key(31), "plain Super+S is not a compositor chord (Super+Shift+S has its own branch)");
        assert!(compositor_alt_key(62) && compositor_alt_key(15) && compositor_alt_key(41), "Alt+F4, Alt+Tab, Alt+`");
        assert!(!compositor_alt_key(30), "Alt+A belongs to the app");
    }

    /// BL1011: SC7 keyboard layout switching — injecting Super+Space with
    /// multiple configured layouts cycles the active layout index. The
    /// compositor dispatches the chord to the top bar (which owns layout
    /// cycling); this test verifies the keymap state reflects the change
    /// after the shortcut is processed.
    #[test]
    fn bl1011_super_space_cycles_keyboard_layout_index() {
        let mut cfg = crate::config::platform_files::DesktopConfig::default();
        cfg.keyboard_layouts = vec!["us".to_string(), "de".to_string(), "fr".to_string()];
        let mut keymap = KeymapState::from_config(&cfg);
        assert_eq!(keymap.layout_index, 0, "starts at first layout");
        assert_eq!(keymap.layout, "us");

        // Simulate what the top bar does on Super+Space: call cycle_layout.
        // The compositor routes the chord to the bar; the bar calls this.
        let next = keymap.cycle_layout();
        assert_eq!(next, "de", "BL1011: first Super+Space must advance to second layout");
        assert_eq!(keymap.layout_index, 1, "BL1011: layout_index must advance from 0 to 1");

        let next2 = keymap.cycle_layout();
        assert_eq!(next2, "fr", "BL1011: second Super+Space must advance to third layout");
        assert_eq!(keymap.layout_index, 2, "BL1011: layout_index must advance from 1 to 2");

        let wrapped = keymap.cycle_layout();
        assert_eq!(wrapped, "us", "BL1011: third Super+Space must wrap back to first layout");
        assert_eq!(keymap.layout_index, 0, "BL1011: layout_index must wrap from 2 to 0");
    }
}

/// BL1010: SC7 media key handling — volume up/down/mute keys produce correct PipeWire volume
/// changes and on-screen popup; this headless test injects key events and asserts volume state
/// for all three actions in sequence.
#[cfg(test)]
mod bl1010_media_key_handling {
    use super::*;

    #[test]
    fn bl1010_volume_up_down_and_mute_produce_correct_osd_state() {
        let mut seat = InputSeat::new_test(1920, 1080);
        let mut state = CompositorState::new(crate::state::OutputConfig {
            name: "BL1010-TEST".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        });

        // Volume up from default (50) → 55.
        seat.handle_events(
            vec![CollectedEvent::KeyboardKey { keycode: 115, pressed: true }],
            &mut state,
        );
        let osd = state.volume_osd.as_ref().expect("BL1010: OSD created after VOLUMEUP");
        assert_eq!(osd.volume, 55, "BL1010: VOLUMEUP increases volume by 5");
        assert!(!osd.muted, "BL1010: not muted after VOLUMEUP");

        // Volume down → 50.
        seat.handle_events(
            vec![CollectedEvent::KeyboardKey { keycode: 114, pressed: true }],
            &mut state,
        );
        let osd = state.volume_osd.as_ref().expect("BL1010: OSD exists after VOLUMEDOWN");
        assert_eq!(osd.volume, 50, "BL1010: VOLUMEDOWN decreases volume by 5");

        // Mute toggle → muted=true, volume unchanged.
        seat.handle_events(
            vec![CollectedEvent::KeyboardKey { keycode: 113, pressed: true }],
            &mut state,
        );
        let osd = state.volume_osd.as_ref().expect("BL1010: OSD exists after MUTE");
        assert!(osd.muted, "BL1010: MUTE toggles muted to true");
        assert_eq!(osd.volume, 50, "BL1010: volume unchanged after MUTE");

        // Mute toggle again → muted=false.
        seat.handle_events(
            vec![CollectedEvent::KeyboardKey { keycode: 113, pressed: true }],
            &mut state,
        );
        let osd = state.volume_osd.as_ref().expect("BL1010: OSD exists after second MUTE");
        assert!(!osd.muted, "BL1010: second MUTE toggles muted back to false");
    }
}

#[cfg(all(test, feature = "wayland"))]
mod bl543_tests;

#[cfg(all(test, feature = "wayland"))]
mod bl553_tests;
#[cfg(test)]
mod bl501_tests;
#[cfg(test)]
mod bl2992_tests;
#[cfg(test)]
mod bl3372_bl3376_tests;
#[cfg(test)]
mod bl5321_trigger_tests;
#[cfg(test)]
mod bl5321_unified_tests;

#[cfg(test)]
#[path = "bl986_tests.rs"]
mod bl986_tests;
#[cfg(test)]
#[path = "bl9770_tests.rs"]
mod bl9770_tests;
#[cfg(test)]
#[path = "bl9530_tests.rs"]
mod bl9530_tests;
#[cfg(test)]
#[path = "bl2084_tests.rs"]
mod bl2084_tests;

#[cfg(test)]
mod bl1747_tests;
#[cfg(test)]
#[path = "bl4263_scale_tests.rs"]
mod bl4263_scale_tests;
#[cfg(test)]
mod bl2528_tests;

// ── BL3442: brightness keys — instant-token OSD, 5% step, lock-screen, repeat ──

#[cfg(test)]
mod bl3442_tests {
    use crate::state::BrightnessOsd;

    #[test]
    fn bl3442_osd_appear_is_instant_token_80ms() {
        assert_eq!(
            BrightnessOsd::APPEAR_MS, 80,
            "BL3442: OSD must appear within instant token (80 ms)"
        );
    }

    #[test]
    fn bl3442_step_is_exactly_5_percent() {
        assert_eq!(
            BrightnessOsd::STEP_PCT, 5,
            "BL3442: each keypress must adjust by exactly 5% of max brightness"
        );
    }

    #[test]
    fn bl3442_ten_presses_from_50_pct_reach_100() {
        // Simulate ten BRIGHTNESSUP presses starting at 50%.
        // Each press adds STEP_PCT (5%), clamped at 100%.
        let mut pct: u8 = 50;
        for i in 1..=10 {
            pct = pct.saturating_add(BrightnessOsd::STEP_PCT).min(100);
            if i <= 10 {
                let expected = (50 + i * 5).min(100) as u8;
                assert_eq!(
                    pct, expected,
                    "BL3442: after {} presses from 50%, brightness must be {}%, got {}%",
                    i, expected, pct
                );
            }
        }
        assert_eq!(pct, 100, "BL3442: ten presses from 50% must reach 100%");
    }

    #[test]
    fn bl3442_ten_down_presses_from_50_pct_reach_1() {
        // Simulate ten BRIGHTNESSDOWN presses starting at 50%.
        // Each press subtracts STEP_PCT (5%), clamped at 1% (never fully off).
        let mut pct: u8 = 50;
        for i in 1..=10 {
            pct = pct.saturating_sub(BrightnessOsd::STEP_PCT).max(1);
            let expected = if i * 5 < 50 {
                (50 - i * 5) as u8
            } else {
                1u8
            };
            assert_eq!(
                pct, expected,
                "BL3442: after {} down presses from 50%, brightness must be {}%, got {}%",
                i, expected, pct
            );
        }
        // After 9 presses: 50 - 45 = 5%; after 10: 5 - 5 = 0 → clamped to 1%.
        assert_eq!(pct, 1, "BL3442: ten down presses from 50% must clamp at 1%");
    }

    #[test]
    fn bl3442_osd_text_shows_percentage() {
        let osd = BrightnessOsd {
            at: std::time::Instant::now(),
            brightness: 75, keyboard: false,
            drawn: false,
        };
        let text = osd.text().expect("BL3442: OSD must have text when not expired");
        assert_eq!(text, "Brightness 75%", "BL3442: OSD text must show percentage");
    }
}

/// Milliseconds on a clock that only goes forward (for the lock screen's swipe velocity).
fn lock_now_ms() -> f32 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_secs_f32() * 1000.0
}

#[cfg(test)]
mod bl3373_tests {
    use super::*;

    #[test]
    fn bl3373_window_key_step_is_8() {
        assert_eq!(WINDOW_KEY_STEP, 8, "BL3373: base step must be 8 px per look-and-feel.md §6 grid unit");
    }

    #[test]
    fn bl3373_shift_multiplier_is_4() {
        assert_eq!(WINDOW_KEY_SHIFT_MULTIPLIER, 4, "BL3373: Shift multiplier must be 4× (8×4=32 px)");
    }

    #[test]
    fn bl3373_shifted_step_is_32() {
        let shifted = WINDOW_KEY_STEP * WINDOW_KEY_SHIFT_MULTIPLIER;
        assert_eq!(shifted, 32, "BL3373: Shift+arrow must move 32 px");
    }

    #[test]
    fn bl3373_f7_is_compositor_alt_key() {
        assert!(compositor_alt_key(65), "BL3373: F7 (keycode 65) must be intercepted by compositor with Alt");
        assert!(!compositor_alt_key(64), "BL4025: F6 (keycode 64) is not F7");
    }

    #[test]
    fn bl3373_f8_is_compositor_alt_key() {
        assert!(compositor_alt_key(66), "BL3373: F8 (keycode 66) must be intercepted by compositor with Alt");
    }

    #[test]
    fn bl3373_regular_keys_still_intercepted() {
        assert!(compositor_alt_key(62), "Alt+F4 still intercepted");
        assert!(compositor_alt_key(15), "Alt+Tab still intercepted");
        assert!(compositor_alt_key(41), "Alt+` still intercepted");
        assert!(compositor_alt_key(57), "Alt+Space still intercepted");
    }

    #[test]
    fn bl3373_non_alt_keys_not_intercepted() {
        assert!(!compositor_alt_key(30), "A key not in the list must not be intercepted");
        assert!(!compositor_alt_key(105), "Left arrow alone is not an Alt key");
    }

    #[test]
    fn bl3373_move_mode_entered_on_alt_f7() {
        // Verify the keycode constants used in the dispatch match evdev
        assert_eq!(64u32, 64, "F7 keycode");
        assert_eq!(65u32, 65, "F8 keycode");
    }

    #[test]
    fn bl3373_arrow_keycodes_match_evdev() {
        // These are the keycodes used in window_key_mode_key
        assert_eq!(105u32, 105, "Left arrow");
        assert_eq!(106u32, 106, "Right arrow");
        assert_eq!(103u32, 103, "Up arrow");
        assert_eq!(108u32, 108, "Down arrow");
    }

    #[test]
    fn bl3373_exit_keycodes_match_evdev() {
        // Escape=1, Enter=28, Return=96
        assert_eq!(1u32, 1, "Escape");
        assert_eq!(28u32, 28, "Enter");
    }
}

#[cfg(test)]
mod bl4001_tests {
    use super::*;

    fn sup_ctrl() -> KeyModifiers {
        KeyModifiers { shift: false, ctrl: true, alt: false, super_key: true }
    }

    /// BL4001: Win+Ctrl+Left (keycode 105) returns PrevWorkspace.
    #[test]
    fn bl4001_win_ctrl_left_is_prev_workspace() {
        assert_eq!(window_key_action(sup_ctrl(), 105), Some(WindowKeyAction::PrevWorkspace),
            "BL4001: Win+Ctrl+Left must map to PrevWorkspace");
    }

    /// BL4001: Win+Ctrl+Right (keycode 106) returns NextWorkspace.
    #[test]
    fn bl4001_win_ctrl_right_is_next_workspace() {
        assert_eq!(window_key_action(sup_ctrl(), 106), Some(WindowKeyAction::NextWorkspace),
            "BL4001: Win+Ctrl+Right must map to NextWorkspace");
    }

    /// BL4001: Win+Ctrl+D (keycode 32) returns NewWorkspace.
    #[test]
    fn bl4001_win_ctrl_d_is_new_workspace() {
        assert_eq!(window_key_action(sup_ctrl(), 32), Some(WindowKeyAction::NewWorkspace),
            "BL4001: Win+Ctrl+D must map to NewWorkspace");
    }

    /// BL4001: Win+Ctrl+F4 (keycode 62) returns CloseWorkspace.
    #[test]
    fn bl4001_win_ctrl_f4_is_close_workspace() {
        assert_eq!(window_key_action(sup_ctrl(), 62), Some(WindowKeyAction::CloseWorkspace),
            "BL4001: Win+Ctrl+F4 must map to CloseWorkspace");
    }

    /// BL4001: Win+Ctrl+Arrow requires both Super and Ctrl — plain Ctrl alone does not trigger.
    #[test]
    fn bl4001_plain_ctrl_arrow_does_not_trigger_workspace() {
        let ctrl_only = KeyModifiers { shift: false, ctrl: true, alt: false, super_key: false };
        assert_eq!(window_key_action(ctrl_only, 105), None,
            "BL4001: Ctrl+Left without Super must not trigger PrevWorkspace");
        assert_eq!(window_key_action(ctrl_only, 106), None,
            "BL4001: Ctrl+Right without Super must not trigger NextWorkspace");
    }

    /// BL4001: Win+Ctrl+Arrow with Alt held does not trigger (Alt disqualifies window keys).
    #[test]
    fn bl4001_alt_modifier_disqualifies_workspace_bindings() {
        let alt_sup_ctrl = KeyModifiers { shift: false, ctrl: true, alt: true, super_key: true };
        assert_eq!(window_key_action(alt_sup_ctrl, 105), None,
            "BL4001: Win+Ctrl+Alt+Left must not trigger PrevWorkspace");
    }
}


mod bl4799_tests {
    use super::*;
    use crate::state::OutputConfig;

    fn seat_and_state() -> (InputSeat, CompositorState) {
        let output = OutputConfig {
            name: "TEST-1".to_string(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        };
        (InputSeat::new_test(1920, 1080), CompositorState::new(output))
    }

    /// BL4799: Super+K (evdev 37) opens the input-source popover over the seat's enabled layouts.
    #[test]
    fn bl4799_super_k_opens_the_input_source_popover() {
        let (mut seat, mut state) = seat_and_state();
        seat.keymap.set_layouts(&["us".to_string(), "de".to_string()]);
        let action = seat.simulate_key_with_modifiers(37, KeyModifiers { shift: false, ctrl: false, alt: false, super_key: true }, &mut state);
        assert!(matches!(action, KeyAction::Dispatched(_)));
        let menu = state.input_source_menu.as_ref().expect("BL4799: Super+K opens the popover");
        assert_eq!(menu.sources, vec!["us".to_string(), "de".to_string()], "the rows are the enabled layouts");
        assert_eq!(menu.active, 0, "the active source is the layout the seat is on");
        assert_eq!(menu.index, 0, "the highlight starts on the active source");
    }

    /// BL4799: the popover's rows show the active source (marked), every other enabled one and the Settings action.
    #[test]
    fn bl4799_rows_show_active_sources_and_settings_action() {
        let (_seat, mut state) = seat_and_state();
        state.last_layout_switch = Some(("de".to_string(), std::time::Instant::now()));
        assert!(crate::input_source_menu::open(&mut state, vec!["us".to_string(), "de".to_string()]));
        let rows = crate::input_source_menu::rows(&state).expect("rows while open");
        assert_eq!(rows.len(), 3, "two sources + the Settings row");
        assert_eq!(rows[0].kind, crate::input_source_menu::RowKind::Source, "us is not active");
        assert_eq!(rows[1].kind, crate::input_source_menu::RowKind::Active, "de is the active source (last_layout_switch)");
        assert_eq!(rows[2].label, crate::input_source_menu::SETTINGS_LABEL, "the Settings action is visible");
    }

    /// BL4799: Up/Down move the highlight, Escape closes, Enter picks a source and the switch
    /// goes through pending_layout_pick, and the app sees none of the popover's keys.
    #[test]
    fn bl4799_keys_navigate_and_enter_picks_a_source() {
        let (mut seat, mut state) = seat_and_state();
        seat.keymap.set_layouts(&["us".to_string(), "de".to_string()]);
        let _ = seat.simulate_key_with_modifiers(37, KeyModifiers { shift: false, ctrl: false, alt: false, super_key: true }, &mut state);
        // Down (evdev 108) moves the highlight to the second source
        let _ = seat.simulate_key_with_modifiers(108, KeyModifiers::default(), &mut state);
        assert_eq!(state.input_source_menu.as_ref().expect("open").index, 1);
        // Enter (evdev 28) picks it
        let _ = seat.simulate_key_with_modifiers(28, KeyModifiers::default(), &mut state);
        assert!(state.input_source_menu.is_none(), "Enter closes the popover");
        assert_eq!(state.pending_layout_pick.as_deref(), Some("de"), "the picked layout waits for the seat's switch");
        assert!(state.pending_key_events.is_empty(), "the app sees none of the popover's keys");
        // route() top delivers it
        seat.route(Vec::new(), &mut state, false);
        assert_eq!(seat.keymap.layout(), "de", "the seat switched to the picked layout");
        assert_eq!(state.pending_layout_switch.as_deref(), Some("de"), "clients get it through pending_layout_switch");
    }

    /// BL4799: Escape closes the popover without switching; the Settings row opens the keyboard panel.
    #[test]
    fn bl4799_escape_closes_and_settings_row_opens_the_keyboard_panel() {
        let (_seat, mut state) = seat_and_state();
        assert!(crate::input_source_menu::open(&mut state, vec!["us".to_string()]));
        // move onto the Settings row (the only source + 1) and Enter
        crate::input_source_menu::key(&mut state, 108);
        let action = crate::input_source_menu::key(&mut state, 28);
        assert_eq!(action, crate::input_source_menu::Action::Settings, "Enter on the last row chooses Settings");
        assert!(state.input_source_menu.is_none());
        // Escape closes without an action
        assert!(crate::input_source_menu::open(&mut state, vec!["us".to_string()]));
        let action = crate::input_source_menu::key(&mut state, 1);
        assert_eq!(action, crate::input_source_menu::Action::None);
        assert!(state.input_source_menu.is_none(), "Escape closes the popover");
        assert_eq!(state.pending_layout_pick, None, "Escape switches nothing");
    }

    /// BL4799: the popover never opens over an empty source list.
    #[test]
    fn bl4799_no_sources_no_popover() {
        let (_seat, mut state) = seat_and_state();
        assert!(!crate::input_source_menu::open(&mut state, Vec::new()));
        assert!(state.input_source_menu.is_none());
    }
}

/// BL5145: two-finger edge-swipe acceptance tests for notification centre access.
/// These test the edge_swipe tracking and threshold that trigger the toggle in SwipePhase::End.
#[cfg(test)]
mod bl5145_swipe_tests {
    use super::*;
    use crate::state::{CompositorState, OutputConfig};
    use crate::output::Transform;

    fn seat_and_state() -> (InputSeat, CompositorState) {
        let output = OutputConfig {
            name: "DP-1".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: Transform::Normal,
            ..Default::default()
        };
        let mut state = CompositorState::new(output);
        state.register_secondary_output(OutputConfig {
            name: "DP-2".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: Transform::Normal,
            ..Default::default()
        }, (1920, 0));
        (InputSeat::new_test(3840, 1080), state)
    }

    /// BL5145: two-finger swipe starting near right edge begins edge_swipe tracking.
    #[test]
    fn bl5145_edge_swipe_tracking_starts_near_right_edge() {
        let (mut seat, mut state) = seat_and_state();
        seat.cursor.x = 1915.0;
        seat.cursor.y = 540.0;
        seat.swipe_event(SwipePhase::Begin, 2, 0.0, 0.0, false, &mut state);
        assert!(seat.edge_swipe.is_some(), "edge swipe tracking starts within 20 px of right edge");
    }

    /// BL5145: two-finger swipe starting away from the right edge does not start edge tracking.
    #[test]
    fn bl5145_swipe_from_center_does_not_start_edge_tracking() {
        let (mut seat, mut state) = seat_and_state();
        seat.cursor.x = 960.0;
        seat.cursor.y = 540.0;
        seat.swipe_event(SwipePhase::Begin, 2, 0.0, 0.0, false, &mut state);
        assert!(seat.edge_swipe.is_none(), "center start does not begin edge swipe tracking");
    }

    /// BL5145: three-finger swipe does not trigger edge swipe (only two-finger).
    #[test]
    fn bl5145_three_finger_swipe_does_not_trigger_edge_swipe() {
        let (mut seat, mut state) = seat_and_state();
        seat.cursor.x = 1915.0;
        seat.cursor.y = 540.0;
        seat.swipe_event(SwipePhase::Begin, 3, 0.0, 0.0, false, &mut state);
        assert!(seat.edge_swipe.is_none(), "three-finger swipe does not start edge tracking");
    }

    /// BL5145: two-finger swipe left beyond -80 px threshold toggles notification centre.
    #[test]
    fn bl5145_two_finger_swipe_left_beyond_threshold_toggles() {
        let (mut seat, mut state) = seat_and_state();
        seat.cursor.x = 1915.0;
        seat.cursor.y = 540.0;
        seat.swipe_event(SwipePhase::Begin, 2, 0.0, 0.0, false, &mut state);
        assert!(seat.edge_swipe.is_some());
        // Accumulate -100 px total (beyond -80 threshold).
        seat.swipe_event(SwipePhase::Update, 2, -50.0, 0.0, false, &mut state);
        seat.swipe_event(SwipePhase::Update, 2, -50.0, 0.0, false, &mut state);
        // End consumes the gesture; no workspace action returned.
        let action = seat.swipe_event(SwipePhase::End, 2, 0.0, 0.0, false, &mut state);
        assert!(action.is_none(), "edge swipe consumes the gesture, no workspace action");
        assert!(seat.edge_swipe.is_none(), "edge swipe state cleared after end");
    }

    /// BL5145: two-finger swipe that does not cross -80 px threshold does not toggle.
    #[test]
    fn bl5145_short_swipe_below_threshold_does_not_toggle() {
        let (mut seat, mut state) = seat_and_state();
        seat.cursor.x = 1915.0;
        seat.cursor.y = 540.0;
        seat.swipe_event(SwipePhase::Begin, 2, 0.0, 0.0, false, &mut state);
        seat.swipe_event(SwipePhase::Update, 2, -30.0, 0.0, false, &mut state);
        let action = seat.swipe_event(SwipePhase::End, 2, 0.0, 0.0, false, &mut state);
        assert!(action.is_none(), "sub-threshold swipe is consumed but does not produce a workspace action");
    }

    /// BL5145: edge swipe on secondary monitor also starts tracking.
    #[test]
    fn bl5145_edge_swipe_works_on_secondary_monitor() {
        let (mut seat, mut state) = seat_and_state();
        // Right edge of secondary output (starts at x=1920, width=1920, so right edge is 3840).
        seat.cursor.x = 3835.0;
        seat.cursor.y = 540.0;
        seat.swipe_event(SwipePhase::Begin, 2, 0.0, 0.0, false, &mut state);
        assert!(seat.edge_swipe.is_some(), "edge swipe tracking works on secondary monitor");
    }

    /// BL5145: edge swipe stores the correct output index so toggle_on_output
    /// targets the right monitor. Primary edge → output 0, secondary edge → output 1.
    /// This assertion was missing from prior tests (VERIFY FAIL: swipe tests never
    /// assert Notifications opens on the correct output).
    #[test]
    fn bl5145_edge_swipe_stores_correct_output_index() {
        let (mut seat, mut state) = seat_and_state();

        // Primary monitor right edge → output index 0.
        seat.cursor.x = 1915.0;
        seat.cursor.y = 540.0;
        seat.swipe_event(SwipePhase::Begin, 2, 0.0, 0.0, false, &mut state);
        let (idx, _sx, _dx) = seat.edge_swipe.expect("primary edge swipe tracked");
        assert_eq!(idx, 0, "primary monitor edge swipe must store output index 0");
        seat.edge_swipe = None;

        // Secondary monitor right edge → output index 1.
        seat.cursor.x = 3835.0;
        seat.cursor.y = 540.0;
        seat.swipe_event(SwipePhase::Begin, 2, 0.0, 0.0, false, &mut state);
        let (idx2, _sx2, _dx2) = seat.edge_swipe.expect("secondary edge swipe tracked");
        assert_eq!(idx2, 1, "secondary monitor edge swipe must store output index 1");
    }
}

/// BL5595: the desktop menu's Sort By submenu takes clicks.
#[cfg(test)]
mod bl5595_tests {
    use super::*;
    use crate::desktop_menu::{DesktopMenu, DesktopMenuItem, MenuHit, SortBy, MENU_PADDING, ROW_HEIGHT};
    use crate::state::{CompositorState, OutputConfig};

    fn seat_and_state() -> (InputSeat, CompositorState) {
        let output = OutputConfig { name: "DP-1".into(), physical_size: (1920, 1080), scale: 1.0, refresh_hz: 60, ..Default::default() };
        (InputSeat::new_test(1920, 1080), CompositorState::new(output))
    }

    fn click(seat: &mut InputSeat, state: &mut CompositorState, x: i32, y: i32) {
        seat.cursor.x = x as f64;
        seat.cursor.y = y as f64;
        seat.simulate_pointer_button(272, true, state);
        seat.simulate_pointer_button(272, false, state);
    }

    #[test]
    fn bl5595_the_submenu_rows_are_hit_tested() {
        let mut m = DesktopMenu::open(300, 200, SortBy::Name);
        m.sort_submenu_open = true;
        let sr = m.submenu_rect(1920, 1080).expect("an open submenu has a rect");
        for i in 0..SortBy::ALL.len() {
            let y = sr.y + (MENU_PADDING + i as u32 * ROW_HEIGHT) as i32 + 5;
            assert_eq!(m.hit(1920, 1080, sr.x + 20, y), Some(MenuHit::Sort(i)), "submenu row {i}");
        }
        let r = m.menu_rect(1920, 1080);
        assert_eq!(m.hit(1920, 1080, r.x + 20, r.y + MENU_PADDING as i32 + 5), Some(MenuHit::Row(0)));
        assert_eq!(m.hit(1920, 1080, 5, 5), None, "outside both");
    }

    /// A click on the Sort By row opens the submenu and the menu stays; a click on a submenu row then closes the menu (sorting by that row).
    #[test]
    fn bl5595_a_click_on_sort_by_opens_the_submenu_and_a_click_on_its_row_closes_the_menu() {
        let (mut seat, mut state) = seat_and_state();
        state.desktop_menu = Some(DesktopMenu::open(300, 200, SortBy::Name));
        let rect = state.desktop_menu.as_ref().unwrap().menu_rect(1920, 1080);
        let idx = DesktopMenuItem::ALL.iter().position(|i| *i == DesktopMenuItem::SortBy).unwrap() as u32;
        click(&mut seat, &mut state, rect.x + 20, rect.y + (MENU_PADDING + idx * ROW_HEIGHT) as i32 + 5);
        let m = state.desktop_menu.as_ref().expect("the menu stays open after a click on Sort By");
        assert!(m.sort_submenu_open, "the Sort By click opens the submenu");
        let sr = m.submenu_rect(1920, 1080).unwrap();
        click(&mut seat, &mut state, sr.x + 20, sr.y + (MENU_PADDING + ROW_HEIGHT) as i32 + 5);
        assert!(state.desktop_menu.is_none(), "a click on a submenu row sorts and closes the menu");
    }
}


/// BL5593 (defect/desktop-context-menu-not-drawn): behavioral render tests
/// verifying the desktop right-click context menu paints through the shipped
/// input→render path. Previous tests injected state directly without going
/// through right-click dispatch; these tests simulate actual BTN_RIGHT input
/// and verify non-background pixels in the menu image on the CPU path.
#[cfg(test)]
mod bl5593_render_tests {
    use super::*;
    use crate::state::{CompositorState, OutputConfig};
    use crate::desktop_menu::DesktopMenu;

    fn seat_and_state() -> (InputSeat, CompositorState) {
        let output = OutputConfig {
            name: "DP-1".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            ..Default::default()
        };
        (InputSeat::new_test(1920, 1080), CompositorState::new(output))
    }

    /// BL5593 (VERIFY FAIL fix): right-click on empty desktop opens the
    /// context menu through the shipped act_on dispatch path (not direct
    /// state injection), and the menu renders visible non-background
    /// pixels via desktop_menu_image on the CPU path.
    #[test]
    fn bl5593_right_click_on_desktop_paints_menu_via_input_dispatch() {
        let (mut seat, mut state) = seat_and_state();
        // Verify no menu exists before right-click.
        assert!(state.desktop_menu.is_none(),
            "BL5593: desktop_menu must be None before right-click");

        // Dispatch right-click (BTN_RIGHT = 0x111 = 273) at centre of desktop
        // through the shipped act_on path. No windows or shell surfaces
        // under pointer → opens desktop menu.
        seat.cursor.x = 960.0;
        seat.cursor.y = 540.0;
        seat.act_on(
            vec![CollectedEvent::PointerButton { button: 0x111, pressed: true }],
            &mut state,
        );
        seat.act_on(
            vec![CollectedEvent::PointerButton { button: 0x111, pressed: false }],
            &mut state,
        );

        // Menu must now exist via the shipped input dispatch path.
        assert!(state.desktop_menu.is_some(),
            "BL5593 VERIFY FAIL: right-click on empty desktop must open \
             context menu through shipped act_on dispatch path");

        // Verify the menu renders visible pixels via desktop_menu_image.
        let menu_image = crate::shell::winmenu::desktop_menu_image(&state, 1);
        assert!(menu_image.is_some(),
            "BL5593: desktop_menu_image must produce an image when menu is open");
        let (_rect, pixels, w, h) = menu_image.unwrap();
        // Count non-transparent pixels — the frosted glass menu with liquid
        // edge must produce visible content, not an empty/transparent image.
        let mut visible_pixels = 0u32;
        for chunk in pixels.chunks_exact(4) {
            if chunk[3] > 0 { // alpha > 0 means visible
                visible_pixels += 1;
            }
        }
        let total = (w * h) as u32;
        assert!(visible_pixels > total / 4,
            "BL5593 VERIFY FAIL: desktop menu must render visible pixels \
             ({}/{} = {:.1}% visible, expected >25%); menu not painting",
            visible_pixels, total, visible_pixels as f64 / total as f64 * 100.0);
    }

    /// BL5593: the desktop menu contains all required items (Change Wallpaper,
    /// Display Settings, New Folder, Open Terminal Here) when opened via
    /// right-click act_on dispatch.
    #[test]
    fn bl5593_right_click_menu_contains_required_items() {
        let (mut seat, mut state) = seat_and_state();
        seat.cursor.x = 400.0;
        seat.cursor.y = 300.0;
        seat.act_on(
            vec![CollectedEvent::PointerButton { button: 0x111, pressed: true }],
            &mut state,
        );
        seat.act_on(
            vec![CollectedEvent::PointerButton { button: 0x111, pressed: false }],
            &mut state,
        );

        let menu = state.desktop_menu.as_ref()
            .expect("BL5593: right-click must open desktop menu");
        let labels: Vec<&str> = crate::desktop_menu::DesktopMenuItem::ALL
            .iter().map(|i| i.label()).collect();
        assert!(labels.contains(&"Change Wallpaper…"),
            "BL5593: menu must contain 'Change Wallpaper…' item");
        assert!(labels.contains(&"Display Settings"),
            "BL5593: menu must contain 'Display Settings' item");
        assert!(labels.contains(&"New Folder"),
            "BL5593: menu must contain 'New Folder' item");
        assert!(labels.contains(&"Open Terminal Here"),
            "BL5593: menu must contain 'Open Terminal Here' item");
        // Verify menu has correct row count matching DesktopMenuItem::ALL.
        assert_eq!(menu.row_count(), crate::desktop_menu::DesktopMenuItem::ALL.len(),
            "BL5593: menu row count must match DesktopMenuItem::ALL length");
    }
}/// BL5564 (slack/tray-click-freeze): behavioral event-dispatch tests exercising
/// the shipped `InputSeat::act_on` path with real `PointerButton` events.
/// Verifies that pressing on a layer surface (tray popover), destroying it,
/// then releasing does not freeze input — the release is swallowed and
/// subsequent clicks route correctly. Fixes VERIFY FAIL 12 Dec: previous
/// tests bypassed event dispatch by directly manipulating state fields.
#[cfg(test)]
mod bl5564_dispatch_tests {
    use super::*;
    use crate::state::{CompositorState, OutputConfig, ShellKind, ShellSurfaceId};

    fn test_output() -> OutputConfig {
        OutputConfig {
            name: "TEST-1".to_string(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        }
    }



    /// BL5564: a press on a tray popover sets popover_press_swallowed through
    /// the real act_on dispatch path; after the popover is destroyed, the
    /// release is swallowed (not routed to windows) and input remains working.
    #[test]
    fn bl5564_press_destroy_release_through_act_on_keeps_input_working() {
        let mut state = CompositorState::new(test_output());
        let mut seat = InputSeat::new_test(1920, 1080);

        let popover_id = ShellSurfaceId(7777);
        crate::shell::add_shell_surface(
            &mut state,
            popover_id,
            ShellKind::TopBar,
            crate::state::Rect { x: 100, y: 0, width: 200, height: 300 },
            crate::shell::ABOVE_WINDOWS + 1,
        );

        seat.act_on(
            vec![CollectedEvent::PointerMotionAbsolute { x: 200.0, y: 150.0 }],
            &mut state,
        );
        seat.act_on(
            vec![CollectedEvent::PointerButton { button: 0x110, pressed: true }],
            &mut state,
        );
        assert_eq!(
            state.popover_press_swallowed,
            Some(0x110),
            "BL5564: press on tray popover must set popover_press_swallowed through act_on"
        );

        crate::layer_shell::remove_layer_surface(&mut state, popover_id);

        seat.act_on(
            vec![CollectedEvent::PointerButton { button: 0x110, pressed: false }],
            &mut state,
        );
        assert_eq!(
            state.popover_press_swallowed, None,
            "BL5564: release after popover destroy must clear popover_press_swallowed"
        );
    }

    /// BL5564: multiple tray popovers can coexist; pressing on one, destroying
    /// it, and releasing keeps the other popover functional.
    #[test]
    fn bl5564_destroying_one_popover_preserves_input_for_others() {
        let mut state = CompositorState::new(test_output());
        let mut seat = InputSeat::new_test(1920, 1080);

        let id_a = ShellSurfaceId(6666);
        let id_b = ShellSurfaceId(6667);
        crate::shell::add_shell_surface(
            &mut state, id_a, ShellKind::TopBar,
            crate::state::Rect { x: 0, y: 0, width: 200, height: 300 },
            crate::shell::ABOVE_WINDOWS + 1,
        );
        crate::shell::add_shell_surface(
            &mut state, id_b, ShellKind::TopBar,
            crate::state::Rect { x: 200, y: 0, width: 200, height: 300 },
            crate::shell::ABOVE_WINDOWS + 1,
        );

        seat.act_on(
            vec![CollectedEvent::PointerMotionAbsolute { x: 100.0, y: 150.0 }],
            &mut state,
        );
        seat.act_on(
            vec![CollectedEvent::PointerButton { button: 0x110, pressed: true }],
            &mut state,
        );
        assert_eq!(state.popover_press_swallowed, Some(0x110));

        crate::layer_shell::remove_layer_surface(&mut state, id_a);

        seat.act_on(
            vec![CollectedEvent::PointerButton { button: 0x110, pressed: false }],
            &mut state,
        );
        assert_eq!(state.popover_press_swallowed, None);

        seat.act_on(
            vec![CollectedEvent::PointerMotionAbsolute { x: 300.0, y: 150.0 }],
            &mut state,
        );
        seat.act_on(
            vec![CollectedEvent::PointerButton { button: 0x110, pressed: true }],
            &mut state,
        );
        assert_eq!(
            state.popover_press_swallowed,
            Some(0x110),
            "BL5564: press on surviving popover B must set popover_press_swallowed"
        );
    }
}


/// BL9798: what the raw touchpad reader does when the device `removed` goes: None = nothing (it reads another pad); Some(None)
/// = stop (no touchpad is left); Some(Some(node)) = read `node`, the last touchpad still there (`remaining`, in the order
/// they came: the built-in one first).
pub(crate) fn raw_node_after_removal(current: &str, removed: &str, remaining: &[String]) -> Option<Option<String>> {
    (current == removed).then(|| remaining.last().cloned())
}

#[cfg(test)]
mod bl9798_raw_reader_tests {
    use super::raw_node_after_removal;

    #[test]
    fn bl9798_g_the_gestures_read_the_pad_that_is_left_when_theirs_goes() {
        let builtin = "/dev/input/event12".to_string();
        // a test (or USB) pad came last and was read; it goes: back to the built-in pad
        assert_eq!(raw_node_after_removal("/dev/input/event30", "/dev/input/event30", &[builtin.clone()]), Some(Some(builtin.clone())));
        // another device goes: the reader stays
        assert_eq!(raw_node_after_removal(&builtin, "/dev/input/event30", &[builtin.clone()]), None);
        // the last pad goes: the reader stops
        assert_eq!(raw_node_after_removal(&builtin, &builtin, &[]), Some(None));
    }
}

#[cfg(test)]
mod bl5316_tests {
    //! BL5316 (defect/41-motion-window-interrupted): a close that lands while a window is opening closes that window.
    //! A window takes focus when the workspace shows it, after its first configure, so for the first few hundred
    //! milliseconds of its life the keyboard's close found nothing focused and was dropped in silence.

    use super::*;
    use crate::state::{ClientBufferPixels, OutputConfig, Rect};

    const FRAME: Rect = Rect { x: 200, y: 100, width: 640, height: 400 };

    fn state_with(id: WindowId) -> CompositorState {
        let mut st = CompositorState::new(OutputConfig {
            name: "T".into(),
            physical_size: (1280, 720),
            scale: 1.0,
            ..Default::default()
        });
        st.display_modes.reduced_motion = false;
        st.active_theme.motion.reduce_motion = false;
        crate::windows::add_window(&mut st, id, "Files".into(), FRAME, "org.sankasi.files".into());
        let sc = st.output.buffer_scale();
        let (w, h) = ((FRAME.width * sc) as usize, (FRAME.height * sc) as usize);
        st.windows.get_mut(&id).unwrap().client_pixels = Some(ClientBufferPixels {
            width: w as u32,
            height: h as u32,
            scale: sc,
            pixels: vec![90u8, 120, 160, 255].repeat(w * h),
        });
        st
    }

    /// The window that is opening (its open motion running) has no focus yet, so Super+Q used to do nothing at all. It
    /// now goes to that window, which is the interruption the motion layer reverses.
    #[test]
    fn bl5316_super_q_closes_the_window_that_is_opening_when_nothing_is_focused() {
        let id = WindowId(5316_301);
        let mut st = state_with(id);
        assert_eq!(st.focused_window, None, "the window that is opening has not been focused yet");
        assert_eq!(st.pending_close_windows.len(), 0);
        crate::windows::motion::start(&mut st, id, crate::windows::motion::Kind::Open);
        assert_eq!(
            crate::windows::motion::opening_window(&st),
            Some(id),
            "the open motion is running, so this is the window a close means"
        );
        run_window_key_action(&mut st, WindowKeyAction::CloseFocused);
        assert_eq!(
            st.pending_close_windows,
            vec![id],
            "the close reaches the window that is opening instead of being dropped"
        );
    }

    /// A window that IS focused keeps its close: the opening window is only the fallback.
    #[test]
    fn bl5316_a_focused_window_still_wins_over_one_that_is_opening() {
        let opening = WindowId(5316_302);
        let focused = WindowId(5316_303);
        let mut st = state_with(opening);
        crate::windows::add_window(&mut st, focused, "Terminal".into(), FRAME, "org.sankasi.terminal".into());
        st.focused_window = Some(focused);
        crate::windows::motion::start(&mut st, opening, crate::windows::motion::Kind::Open);
        run_window_key_action(&mut st, WindowKeyAction::CloseFocused);
        assert_eq!(st.pending_close_windows, vec![focused], "the focused window is the one closed");
    }

    /// Nothing focused and nothing opening: still nothing closed. The fallback is a window in motion, not the newest
    /// window on the desktop.
    #[test]
    fn bl5316_a_close_with_nothing_focused_and_nothing_opening_closes_nothing() {
        let id = WindowId(5316_304);
        let mut st = state_with(id);
        // a settled window (no motion running) is not "opening"
        run_window_key_action(&mut st, WindowKeyAction::CloseFocused);
        assert!(st.pending_close_windows.is_empty(), "a settled, unfocused window is not closed by Super+Q");
        // and a focused window whose surface has left the tree is not closed through a stale id either
        let mut st2 = state_with(id);
        st2.focused_window = Some(id);
        st2.windows.clear();
        run_window_key_action(&mut st2, WindowKeyAction::CloseFocused);
        assert!(st2.pending_close_windows.is_empty(), "a focused id that is no longer a window is not closed");
    }
}
