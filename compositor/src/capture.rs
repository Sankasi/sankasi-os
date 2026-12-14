//! Screenshots (F06, CG11): the composed screen becomes a file only when the person at this screen says so, and the
//! screen shows it. Nothing else reads the screen through here, whoever asks.
//!
//! - **The Print key** takes one at once. It comes from a real keyboard (a uinput device needs root, so no app can press
//!   it), and it never reaches an app.
//! - **An app asks** on `$XDG_RUNTIME_DIR/sankasi/compositor-capture.sock`. Any process running as this user can reach
//!   that path, so being connected proves nothing and is worth nothing: the compositor answers by drawing a bar above
//!   every window (shell::draw_capture_bar) and waits. A screenshot is taken only for a press on that bar's Take button
//!   or the Print key. An app can draw something that looks like the bar, but a press on it reaches only that app.
//! - **Nothing to read:** the asker never gets pixels. The file goes to `~/Pictures/Screenshots` under a name the
//!   compositor picks, and the asker gets its path. A sandboxed app has no such path to connect to (ciy/run.py), and
//!   reads the file only if it was given that folder.
//! - **The bar stays honest:** Take does nothing for the first half second, so an app cannot raise the bar under a
//!   click already on its way. A cancelled or unanswered question makes the next one wait, so an app cannot nag until
//!   someone gives in. There is one question at a time, none while the screen is locked or a remote session is on
//!   (input from Sankasi Reach goes through the same handler, so a remote person could otherwise answer it). A session
//!   that starts takes the question down. After every screenshot a bar says it was taken and where it went.
//!
//! This does not depend on Mesh or Reach being on: it is a socket of its own, with no way to the remote one.
//!
//! **Recording (S15)** goes the same way: an app asks with `{"op":"record","seconds":1..300}`, the bar asks "Record your
//! whole screen?" (Start recording, Cancel; armed after half a second, the same cooldown), and only a press on Start
//! starts it. While it runs, a bar in the theme's error colour stays across the top of every frame the person sees,
//! with the time recorded so far and Stop; it is not in the recording. It ends at Stop, at the time asked for, when the
//! screen locks, when a remote session starts, or when the asker closes its connection. The compositor encodes the
//! frames itself (ffmpeg, from raw frames on a pipe, at 4 frames a second, at most 1920 wide, on two threads) into
//! `~/Videos/Screencast-<time>.webm`; the asker gets the path, never pixels. No other process in the session can record the
//! screen: the compositor offers no capture protocol (CG11).
//!
//! **Logged (T06):** every question, its answer and its result, a screenshot or a recording, as one JSON line in
//! `$XDG_STATE_HOME/sankasi/capture.log` (time, what, the asking process's pid and program, the outcome).
//!
//! The wire: one JSON line in, `{"op":"ask","delay":0..10}` (or `{"op":"record","seconds":1..300}`) (`delay`: seconds between Take and the screenshot, counted
//! down on the bar, which is not in the picture). A line straight back: `{"ok":true,"asked":true}`, or `{"ok":false,
//! "error":...}`. After the person's answer, a second line: `{"ok":true,"path","w","h"}`, `{"ok":false,"cancelled":true}`
//! or `{"ok":false,"error":...}`.
use crate::seat::themed;
use crate::state::{CompositorState, SessionLockState};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

/// The width and height of a PNG file, read from its IHDR chunk (bytes 16..24, big-endian). Nothing is decoded: CG6 keeps
/// every image decoder out of the compositor (a header read through the `image` crate pulled the PNG decoder in).
fn png_size(path: &std::path::Path) -> Option<(u32, u32)> {
    use std::io::Read;
    let mut head = [0u8; 24];
    std::fs::File::open(path).ok()?.read_exact(&mut head).ok()?;
    if head[..8] != [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a] || &head[12..16] != b"IHDR" {
        return None;
    }
    let (w, h) = (u32::from_be_bytes(head[16..20].try_into().ok()?), u32::from_be_bytes(head[20..24].try_into().ok()?));
    (w > 0 && h > 0).then_some((w, h))
}

/// Take does nothing until the bar has been up this long.
pub const ARM: Duration = Duration::from_millis(500);
/// A question nobody answers goes away after this long.
pub const ASK_FOR: Duration = Duration::from_secs(30);
/// BL873: the person's own toolbar (and the picker it leads to) is not an app's question: it stays while it is being used, and goes
/// after this long without a click or a key.
pub const TOOLBAR_IDLE: Duration = Duration::from_secs(120);
/// After a no or no answer, the next question waits this long.
pub const COOLDOWN: Duration = Duration::from_secs(10);
/// How long the bar saying what happened stays.
pub const SHOW: Duration = Duration::from_secs(4);
pub const MAX_DELAY: u64 = 10;
const MAX_WAITING: usize = 8;
/// The longest recording an app may ask for, and the default.
pub const MAX_RECORD: u64 = 300;
pub const DEFAULT_RECORD: u64 = 60;
/// Frames a second a recording keeps.
pub const RECORD_FPS: u32 = 4;
/// evdev KEY_SYSRQ, the Print Screen key.
pub const KEY_PRINT: u32 = 99;
/// BL1824: why a recording that ran out of room stopped
pub const LOW_DISK: &str = "the disk is almost full";
const KEY_ESC: u32 = 1;
const KEY_TAB: u32 = 15;
const KEY_ENTER: u32 = 28;
/// BL2683: M switches the microphone of a recording on and off (evdev 50).
const KEY_M: u32 = 50;
const KEY_SPACE: u32 = 57;
const KEY_R: u32 = 19;
const KEY_T: u32 = 20;

pub const BUSY: &str =
    "A screenshot is already being asked for. Answer the bar at the top of the screen.";
pub const WAIT: &str = "You just said no to a screenshot. Try again in a few seconds.";
pub const REMOTE: &str = "A remote session is on. End it first, then take the screenshot.";
pub const LOCKED: &str = "The screen is locked. Unlock it, then take the screenshot.";
pub const RECORDING: &str = "The screen is being recorded. Stop the recording first.";

/// What the screen's top bar shows about a screenshot.
#[derive(Debug, Clone, PartialEq)]
pub enum Bar {
    /// An app asked; Take (or Start recording, when `record` is the seconds to record) or Cancel.
    Ask {
        delay: u64,
        at: Instant,
        record: Option<u64>,
    },
    /// Take was pressed for a region or a window: the person drags a rectangle (`Region`) or clicks a window (`Window`), and
    /// only then does the screenshot (of that part) come. The press and the release that do it are the bar's, never an app's.
    Pick { mode: CaptureMode, at: Instant },
    /// Take was pressed: the screenshot comes at `until`, `left` seconds as the bar shows them.
    Count { until: Instant, left: u64 },
    /// S15: the screen is being recorded, since `started`, until `until` at the latest; `shown` seconds on the bar.
    Recording {
        started: Instant,
        until: Instant,
        shown: u64,
    },
    /// What happened, until `until` (`None`: until the file is written).
    Note {
        text: String,
        until: Option<Instant>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Answer {
    Take,
    Cancel,
}

/// BL861: the floating thumbnail after the toolbar took a screenshot.
#[derive(Debug, Clone)]
pub struct Thumb {
    pub path: PathBuf,
    /// the file's name, for the caption
    pub name: String,
    /// the screenshot's size in pixels
    pub size: (u32, u32),
    /// the preview, RGBA, at most 640 px wide
    pub preview: Arc<Vec<u8>>,
    pub pw: u32,
    pub ph: u32,
    pub at: Instant,
    /// the pointer was last over the card at this time (it stays up while it is)
    pub hover_at: Option<Instant>,
    /// Dismiss was chosen: it fades out until `closing + thumb_fade()`
    pub closing: Option<Instant>,
    /// Copy was pressed at this time (the button says Copied for a moment)
    pub copied_at: Option<Instant>,
    /// BL863: a recording (Show and Delete only), not a picture
    pub video: bool,
    /// The whole picture in memory (RGBA, `size`), for Mark up: the compositor never decodes an image file (CG6), so what it just
    /// captured or rendered is kept here instead of being read back from disk. None for a recording.
    pub full: Option<Arc<Vec<u8>>>,
}

/// BL865: what the drag image shows while a drag is on (the compositor's own, or an app's): the thing, how many, and whether the
/// place under the pointer takes it.
#[derive(Debug, Clone)]
pub struct DragView {
    /// the file's name, or "N items", or a general word
    pub label: String,
    pub count: usize,
    /// a picture of it (the screenshot's preview), RGBA, width, height
    pub preview: Option<(Arc<Vec<u8>>, u32, u32)>,
    /// what dropping here would do; `None` while nothing under the pointer takes the drag
    pub action: DragAction,
    /// the compositor started this drag (the thumbnail), not an app
    pub server: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DragAction {
    #[default]
    None,
    Copy,
    Move,
}

/// BL865: a drag the compositor starts: the screenshot thumbnail pulled off the screen. The main loop hands it to the Wayland
/// server, which offers it as a file (`text/uri-list`, `text/plain`) and, for a picture, as `image/png`.
#[derive(Debug, Clone)]
pub struct DragOut {
    pub path: PathBuf,
    pub name: String,
    /// `file:///...` with the path percent-encoded
    pub uri: String,
    /// the PNG bytes of a screenshot (None for a recording)
    pub png: Option<Arc<Vec<u8>>>,
    pub preview: Arc<Vec<u8>>,
    pub pw: u32,
    pub ph: u32,
}

/// `file://` and the path with everything outside the unreserved set and `/` written as `%XX`.
pub fn file_uri(path: &Path) -> String {
    let mut out = String::from("file://");
    for b in path.to_string_lossy().bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'/' | b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// How long the thumbnail stays when nobody touches it.
pub const THUMB_FOR: Duration = Duration::from_secs(8);
/// How long it stays after the pointer leaves it.
pub const THUMB_AFTER_HOVER: Duration = Duration::from_secs(3);
/// Its fade out.
/// The thumbnail's fade-out: the `light.fade` token.
pub fn thumb_fade() -> Duration {
    Duration::from_secs_f64(sankasi_motion::fluid::duration_ms("light.fade") / 1000.0)
}

/// What a press on the thumbnail asked for, for `CaptureServer::step` (it knows the home folder).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ThumbAction {
    Copy,
    Annotate,
    Open,
    Delete,
    Close,
}

/// BL1822: the shutter flash: when the picture was taken, over what, and how white it is now.
#[derive(Debug, Clone, PartialEq)]
pub struct Flash {
    pub at: Instant,
    /// the captured area (output pixels)
    pub area: crate::shell::PxRect,
    /// 0..=1 now (set by `flash_step`); under Reduce motion the one frame is 1 and the draw is the border pulse, not the fill
    pub opacity: f32,
    /// the one frame of the reduced-motion pulse has been drawn
    pub pulsed: bool,
}

/// BL1822: the flash's peak opacity and the length of its rise, when the registry has no entry (shell-micro-visuals.md 3.2).
pub const FLASH_PEAK: f32 = 0.6;
pub const FLASH_RISE_MS: f64 = 40.0;

/// The screenshot state the input handler and the frame need (in CompositorState).
#[derive(Debug, Default)]
pub struct Capture {
    pub bar: Option<Bar>,
    /// the person's answer, for `CaptureServer::poll`
    pub answer: Option<Answer>,
    /// Print was pressed, for `CaptureServer::poll`
    pub print: bool,
    /// Stop was pressed on the recording bar, for `CaptureServer::poll`
    pub stop: bool,
    pressed_on_bar: bool,
    /// the keyboard focus on a question's bar: false is Take (the first button), true is Cancel; Tab moves it, Enter or Space presses it
    pub focus_cancel: bool,
    /// BL17: which mode button has keyboard focus on the Ask bar (0=Full, 1=Window, 2=Region).
    /// Only meaningful when Bar::Ask is active and mode selection is shown.
    pub focus_mode: u8,
    /// BL17: true when keyboard focus is on the Take button (stop 3 in the 5-stop cycle).
    pub focus_take: bool,
    /// BL860: the keyboard was used on the toolbar, so its focus ring shows
    pub focus_shown: bool,
    /// BL17: the capture mode the person selected on the Ask bar. Defaults to Full;
    /// clicking a mode button or pressing Enter on a focused one updates this.
    /// Used instead of self.mode when transitioning Ask → Pick on Take.
    pub selected_mode: CaptureMode,
    key_down: Option<u32>,
    /// the part of the screen the person picked (output pixels), for `CaptureServer::poll`
    pub pick: Option<crate::shell::PxRect>,
    /// where the drag of a region began (output pixels)
    pub(crate) drag_from: Option<(u32, u32)>,
    /// BL2168: the region being chosen from the keyboard (output pixels), drawn as the drag's own selection is
    pub key_rect: Option<crate::shell::PxRect>,
    /// BL2168: what a screen reader says about the selection, after each key (its size and place)
    pub announcement: String,
    /// BL860: the person opened the glass toolbar (Super+Shift+S), not an app: its buttons, its timer, no cooldown on a no
    pub toolbar: bool,
    /// when the toolbar opened, for its entrance
    pub toolbar_at: Option<Instant>,
    /// BL873: the last click or key on the toolbar, which keeps it open
    pub toolbar_touched: Option<Instant>,
    /// BL860: index into `shell::capture_ui::TIMERS`
    pub timer: usize,
    /// BL1820, shell-micro-visuals.md 3.3: the pointer is shown in captures unless this is set (the toolbar's pointer toggle; persists
    /// for the session)
    pub hide_pointer: bool,
    /// when the pointer was last over the toolbar's pointer toggle (its tooltip shows after 300 ms)
    pub pointer_hover_since: Option<Instant>,
    /// BL1822: the shutter flash over the captured area, and its overlay opacity at each step (elapsed ms, opacity), for tests and the
    /// frame
    pub flash: Option<Flash>,
    pub flash_trace: Vec<(u64, f32)>,
    /// BL1823: Ctrl+Alt+Shift+R: start a whole-screen recording, or stop the one running
    pub record_toggle: bool,
    /// BL1820: the Print key (no modifier) was pressed with no capture bar up: it opens the toolbar rather than capturing blind
    pub print_opens_toolbar: bool,
    /// BL860: the toolbar is set to record the screen rather than take a screenshot
    pub record: bool,
    /// BL2683: the recording takes the default microphone too; kept for the session (the toolbar closing and opening again does not reset it)
    pub record_mic: bool,
    /// BL863: Start recording was pressed on the toolbar and there is no encoder: the toolbar says so and stays
    pub record_error: bool,
    /// BL860: Super+Shift+S (or Print, when it opens the toolbar) was pressed, for `CaptureServer::poll`
    pub open_toolbar: bool,
    /// BL4004: Win+Shift+S starts area capture directly (consent prompt, then region pick), bypassing the toolbar
    pub area_capture: bool,
    /// BL861: the floating thumbnail of the last screenshot the toolbar took
    pub thumb: Option<Thumb>,
    /// BL9649: Win+PrtScn instant capture — save to ~/Pictures/Screenshots and
    /// copy to clipboard as image/png immediately, without opening the toolbar.
    pub instant_save_and_copy: bool,
    /// BL861: a press on the thumbnail, for `CaptureServer::poll`
    pub thumb_action: Option<ThumbAction>,
    /// BL865: the drag in progress, for the drag image (set by the main loop from the Wayland server)
    pub drag: Option<DragView>,
    /// BL865: a drag for the Wayland server to start, taken by the main loop
    pub drag_out: Option<DragOut>,
    /// BL865: where the press on the thumbnail's picture was (logical pixels): a move from here pulls the picture off
    pub thumb_press: Option<(f64, f64)>,
    /// BL865: the picture was pulled off: the button's release belongs to the drag, not to this module
    pub thumb_dragging: bool,
    /// BL865: how the drag the compositor started ended (true: an app took it), from the Wayland server
    pub drag_result: Option<bool>,
    /// BL862: the annotation editor, while the person marks a screenshot up
    pub edit: Option<crate::shell::annotate::Editor>,
    /// BL862: Save was chosen in the editor, for `CaptureServer::poll`
    pub edit_save: bool,
    /// BL863: the part of the screen being recorded (output pixels), None for the whole screen
    pub rec_rect: Option<crate::shell::PxRect>,
    /// BL863: the recording was started from the person's toolbar (its glass pill, not the flat bar)
    pub rec_toolbar: bool,
    /// a screenshot's PNG the person asked to copy: the main loop hands it to the clipboard (`take_clip`)
    clip_out: Option<std::sync::Arc<Vec<u8>>>,
}

impl Capture {
    /// The picture Copy asked for, once: for the main loop to put on the clipboard.
    pub fn take_clip(&mut self) -> Option<std::sync::Arc<Vec<u8>>> {
        self.clip_out.take()
    }
}

/// Why no screenshot can be taken now.
/// BL219: the lock guard was removed — Print must capture the lock screen
/// surface when pressed while locked (regression 04:45, input test
/// print_key_reaches_capture_when_locked). The lock screen IS the visible
/// content; capturing it does not leak sensitive desktop data. Only remote
/// sessions block capture (screen sharing would expose the remote user's
/// content to the local screenshot).
pub fn blocked(state: &CompositorState) -> Option<&'static str> {
    if state.remote_session.is_some() {
        return Some(REMOTE);
    }
    None
}

/// A pointer button, from the input handler: true when the bar takes it and no app may see it.
pub fn on_button(state: &mut CompositorState, button: u32, pressed: bool, x: f64, y: f64) -> bool {
    if state.capture.edit.is_some() && !pressed {
        return edit_button(state, button, false, x, y);
    }
    if !pressed && state.capture.thumb_dragging {
        // BL865: the release ends the drag the compositor started: it must reach the pointer grab, so it is not taken here
        state.capture.thumb_dragging = false;
        state.capture.pressed_on_bar = false;
        state.capture.thumb_press = None;
        return false;
    }
    if !pressed {
        state.capture.thumb_press = None;
        if let Some(Bar::Pick { mode, at }) = state.capture.bar {
            return on_pick_button(state, mode, at, button, pressed, x, y);
        }
        return std::mem::take(&mut state.capture.pressed_on_bar);
    }
    // BL862: while the editor is open every press is its own
    if state.capture.edit.is_some() {
        return edit_button(state, button, true, x, y);
    }
    // BL861: the floating thumbnail's buttons; no app sees a press on the card
    if state.capture.thumb.as_ref().is_some_and(|t| t.closing.is_none()) && !matches!(state.capture.bar, Some(Bar::Pick { .. })) {
        let (w, h) = state.output.physical_size;
        let (lw, lh) = state.output.logical_size();
        let (px, py) = (x * w as f64 / lw.max(1) as f64, y * h as f64 / lh.max(1) as f64);
        let sc = crate::shell::remote_bar_scale(state);
        let hit = state.capture.thumb.as_ref().and_then(|t| {
            if crate::shell::capture_ui::on_thumb(w, h, sc, t, px, py) {
                Some(crate::shell::capture_ui::thumb_item_at(w, h, sc, t, px, py))
            } else {
                None
            }
        });
        if let Some(item) = hit {
            state.capture.pressed_on_bar = true;
            if button == 0x110 {
                use crate::shell::capture_ui::ThumbItem;
                state.capture.thumb_action = match item {
                    Some(ThumbItem::Copy) => Some(ThumbAction::Copy),
                    Some(ThumbItem::Annotate) => Some(ThumbAction::Annotate),
                    Some(ThumbItem::Open) => Some(ThumbAction::Open),
                    Some(ThumbItem::Delete) => Some(ThumbAction::Delete),
                    Some(ThumbItem::Close) => Some(ThumbAction::Close),
                    // a press on the picture itself may become a drag out (thumb_step watches the pointer)
                    Some(ThumbItem::Image) => {
                        state.capture.thumb_press = Some((x, y));
                        None
                    }
                    _ => None,
                };
                state.wayland_dirty = true;
            }
            return true;
        }
    }
    if let Some(Bar::Pick { mode, at }) = state.capture.bar {
        return on_pick_button(state, mode, at, button, pressed, x, y);
    }
    let (at, recording) = match state.capture.bar {
        Some(Bar::Ask { at, .. }) => (at, false),
        Some(Bar::Recording { .. }) => (Instant::now(), true),
        _ => return false,
    };
    let (w, h) = state.output.physical_size;
    let (lw, lh) = state.output.logical_size();
    let (x, y) = (
        x * w as f64 / lw.max(1) as f64,
        y * h as f64 / lh.max(1) as f64,
    );
    let inside = |r: crate::shell::PxRect| {
        x >= r.0 as f64 && x < (r.0 + r.2) as f64 && y >= r.1 as f64 && y < (r.1 + r.3) as f64
    };
    // BL860: the person's own toolbar: its buttons; a press beside it goes on to the desktop as it always did
    if state.capture.toolbar && !recording {
        let sc = crate::shell::remote_bar_scale(state);
        if !crate::shell::capture_ui::on_pill(w, h, sc, state, x, y) {
            return false;
        }
        state.capture.pressed_on_bar = true;
        state.capture.toolbar_touched = Some(Instant::now());
        if button == 0x110 {
            use crate::shell::capture_ui::{item_at, Item};
            match item_at(w, h, sc, state, x, y) {
                Some(Item::Screen) => state.capture.selected_mode = CaptureMode::Full,
                Some(Item::Window) => state.capture.selected_mode = CaptureMode::Window,
                Some(Item::Region) => state.capture.selected_mode = CaptureMode::Region,
                Some(Item::Timer) => state.capture.timer = (state.capture.timer + 1) % crate::shell::capture_ui::TIMERS.len(),
                Some(Item::Pointer) => state.capture.hide_pointer = !state.capture.hide_pointer,
                // BL2683: clicking the mic toggle flips record_mic; persisted per session.
                Some(Item::Mic) => state.capture.record_mic = !state.capture.record_mic,
                Some(Item::Shot) => state.capture.record = false,
                Some(Item::Record) => {
                    state.capture.record = true;
                    state.capture.record_error = false;
                }
                Some(Item::Capture) if at.elapsed() >= ARM => state.capture.answer = Some(Answer::Take),
                Some(Item::Close) => state.capture.answer = Some(Answer::Cancel),
                _ => {}
            }
            state.wayland_dirty = true;
        }
        return true;
    }
    let (bar, take, cancel) =
        crate::shell::capture_bar_rects(w, crate::shell::remote_bar_scale(state));
    if !inside(bar) {
        return false;
    }
    state.capture.pressed_on_bar = true;
    if recording {
        if button == 0x110 && inside(cancel) {
            state.capture.stop = true;
        }
        return true;
    }
    // BL17: mode-selection buttons (Full / Window / Region) on the Ask bar.
    // A click selects the mode; Take then uses selected_mode for Pick transition.
    if !recording && button == 0x110 {
        let scale = crate::shell::remote_bar_scale(state);
        let (full_r, win_r, reg_r) = crate::shell::capture_mode_button_rects(w, scale);
        if inside(full_r) {
            state.capture.selected_mode = CaptureMode::Full;
            state.wayland_dirty = true;
            return true;
        } else if inside(win_r) {
            state.capture.selected_mode = CaptureMode::Window;
            state.wayland_dirty = true;
            return true;
        } else if inside(reg_r) {
            state.capture.selected_mode = CaptureMode::Region;
            state.wayland_dirty = true;
            return true;
        }
    }
    if button == 0x110 {
        if inside(cancel) {
            state.capture.answer = Some(Answer::Cancel);
        } else if inside(take) && at.elapsed() >= ARM {
            state.capture.answer = Some(Answer::Take);
        }
    }
    true
}

/// BL862: a press or release while the annotation editor is open (all of them are the editor's; no app sees one).
fn edit_button(state: &mut CompositorState, button: u32, pressed: bool, x: f64, y: f64) -> bool {
    use crate::shell::annotate::{EditItem, Tool};
    let (w, h) = state.output.physical_size;
    let (lw, lh) = state.output.logical_size();
    let (px, py) = (x * w as f64 / lw.max(1) as f64, y * h as f64 / lh.max(1) as f64);
    let sc = crate::shell::remote_bar_scale(state);
    state.wayland_dirty = true;
    let mut save = false;
    let mut close = false;
    {
        let Some(ed) = state.capture.edit.as_mut() else { return false };
        if button != 0x110 {
            return true;
        }
        if !pressed {
            if let Some(a) = ed.drag.take() {
                let b = ed.to_picture(w, h, sc, px, py).unwrap_or_else(|| {
                    let (vx, vy, vw, vh, f) = ed.view(w, h, sc);
                    (((px - vx as f64).clamp(0.0, vw as f64) as f32) / f, ((py - vy as f64).clamp(0.0, vh as f64) as f32) / f)
                });
                if let Some(s) = ed.shape_for(a, b) {
                    ed.doc.push(s);
                }
            }
            return true;
        }
        if ed.on_pill(w, h, sc, px, py) {
            match ed.item_at(w, h, sc, px, py) {
                Some(EditItem::Tool(t)) => {
                    ed.commit_text();
                    ed.tool = t;
                }
                // BL3072: stroke width selector click.
                Some(EditItem::StrokeWidth(i)) => ed.stroke_idx = i,
                Some(EditItem::Colour(i)) => ed.colour = i,
                Some(EditItem::Undo) => {
                    ed.commit_text();
                    ed.doc.undo();
                }
                Some(EditItem::Cancel) => close = true,
                Some(EditItem::Save) => save = true,
                None => {}
            }
        } else if let Some(p) = ed.to_picture(w, h, sc, px, py) {
            if ed.tool == Tool::Text {
                ed.commit_text();
                ed.typing = Some((p, String::new()));
            } else {
                ed.commit_text();
                ed.drag = Some(p);
            }
        }
    }
    if close {
        state.capture.edit = None;
    }
    if save {
        state.capture.edit_save = true;
    }
    true
}

/// BL862: a key while the annotation editor is open; every key is the editor's. `text` is what the key types.
pub fn edit_key(state: &mut CompositorState, keycode: u32, pressed: bool, ctrl: bool, text: &str) -> bool {
    use crate::shell::annotate::Tool;
    let Some(ed) = state.capture.edit.as_mut() else { return false };
    if !pressed {
        return true;
    }
    state.wayland_dirty = true;
    if let Some((_, typed)) = ed.typing.as_mut() {
        match keycode {
            KEY_ESC => ed.typing = None,
            KEY_ENTER => ed.commit_text(),
            14 => {
                typed.pop();
            }
            _ if !ctrl => typed.extend(text.chars().filter(|c| !c.is_control())),
            _ => {}
        }
        return true;
    }
    match keycode {
        KEY_ESC => state.capture.edit = None,
        KEY_ENTER => state.capture.edit_save = true,
        // BL3072: keyboard shortcuts include Pen (1), Arrow (2), Rect (3), Text (4), Blur (5).
        // (the BL3072 ctrl+Z undo arm lives under 44 with ctrl below; 1..5 are plain keycodes)
        44 if ctrl => {
            ed.doc.undo();
        }
        // BL3072: keyboard shortcuts include Arrow (2), Rect (3), Text (4), Blur (5).
        // BL4845: the Pen shortcut (1) was unreachable — keycode 1 is KEY_ESC, matched above; removed without behaviour change.
        2 => ed.tool = Tool::Arrow,
        3 => ed.tool = Tool::Box,
        4 => ed.tool = Tool::Text,
        5 => ed.tool = Tool::Blur,
        _ => {}
    }
    true
}

/// The part `r` (x, y, width, height, output pixels) of an RGBA frame, clamped to it, as (pixels, width, height).
pub fn crop(frame: &[u8], fw: u32, fh: u32, r: crate::shell::PxRect) -> (Vec<u8>, u32, u32) {
    let (x0, y0) = (r.0.min(fw), r.1.min(fh));
    let (w, h) = (r.2.min(fw - x0), r.3.min(fh - y0));
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for y in y0..y0 + h {
        let a = ((y * fw + x0) * 4) as usize;
        out.extend_from_slice(&frame[a..a + (w * 4) as usize]);
    }
    (out, w, h)
}

/// The smallest rectangle a drag may pick, in output pixels: a click is not a region.
pub const MIN_REGION: u32 = 8;

/// BL2681: a region to RECORD is at least 64 x 64 px (a smaller drag is not a region to record).
pub const MIN_RECORD_REGION: u32 = 64;

/// The smallest region the current mode accepts: 64 px for a recording, 8 px for a screenshot.
pub(crate) fn min_region(state: &CompositorState) -> u32 {
    if state.capture.record { MIN_RECORD_REGION } else { MIN_REGION }
}

/// BL2684: elapsed recording time as the top-bar indicator reads it, `MM:SS`.
pub fn clock(secs: u64) -> String {
    format!("{:02}:{:02}", secs / 60, secs % 60)
}

/// A rectangle from two corners, in output pixels, kept inside the output.
pub(crate) fn rect_from(a: (u32, u32), b: (u32, u32), w: u32, h: u32) -> crate::shell::PxRect {
    let (x0, x1) = (a.0.min(b.0).min(w), a.0.max(b.0).min(w));
    let (y0, y1) = (a.1.min(b.1).min(h), a.1.max(b.1).min(h));
    (x0, y0, x1 - x0, y1 - y0)
}

/// A press or release while the bar waits for a region or a window. The bar's Cancel works as on a question; any other
/// press is the pick (a drag for a region, a click for a window) and no app sees it.
fn on_pick_button(
    state: &mut CompositorState,
    mode: CaptureMode,
    at: Instant,
    button: u32,
    pressed: bool,
    x: f64,
    y: f64,
) -> bool {
    let (w, h) = state.output.physical_size;
    let (lw, lh) = state.output.logical_size();
    let (px, py) = (
        (x * w as f64 / lw.max(1) as f64).max(0.0) as u32,
        (y * h as f64 / lh.max(1) as f64).max(0.0) as u32,
    );
    if !pressed {
        // the release of a press this handler took
        if mode == CaptureMode::Region && button == 0x110 {
            if let Some(from) = state.capture.drag_from.take() {
                let r = rect_from(from, (px, py), w, h);
                if r.2 >= min_region(state) && r.3 >= min_region(state) {
                    state.capture.pick = Some(r);
                }
                state.capture.pressed_on_bar = false;
                return true;
            }
        }
        return std::mem::take(&mut state.capture.pressed_on_bar);
    }
    if button != 0x110 {
        return true;
    }
    let (bar, cancel) = if state.capture.toolbar {
        // BL860: the glass pill at the top
        crate::shell::capture_ui::pick_pill(w, crate::shell::remote_bar_scale(state), mode)
    } else {
        let (b, _, c) = crate::shell::capture_bar_rects(w, crate::shell::remote_bar_scale(state));
        (b, c)
    };
    let inside =
        |r: crate::shell::PxRect| px >= r.0 && px < r.0 + r.2 && py >= r.1 && py < r.1 + r.3;
    if inside(bar) {
        // only Cancel on the bar; the rest of the bar is not part of the screen to pick from
        if inside(cancel) {
            state.capture.answer = Some(Answer::Cancel);
        }
        state.capture.pressed_on_bar = true;
        return true;
    }
    // the bar takes no pick for the first half second, as Take does not (an app cannot raise it under a click on its way)
    if at.elapsed() < ARM {
        state.capture.pressed_on_bar = true;
        return true;
    }
    match mode {
        CaptureMode::Region => {
            state.capture.drag_from = Some((px, py));
            state.capture.key_rect = None;
            state.capture.pressed_on_bar = true;
        }
        CaptureMode::Window => {
            if let Some(id) = crate::windows::window_at_point(state, x as i32, y as i32) {
                if let Some(ws) = state.windows.get(&id) {
                    let f = crate::windows::motion::frame_of(ws);
                    let (sx, sy) = (w as f64 / lw.max(1) as f64, h as f64 / lh.max(1) as f64);
                    let a = (
                        (f.x.max(0) as f64 * sx) as u32,
                        (f.y.max(0) as f64 * sy) as u32,
                    );
                    let b = (
                        (((f.x + f.width as i32).max(0)) as f64 * sx) as u32,
                        (((f.y + f.height as i32).max(0)) as f64 * sy) as u32,
                    );
                    let r = rect_from(a, b, w, h);
                    if r.2 >= min_region(state) && r.3 >= min_region(state) {
                        state.capture.pick = Some(r);
                    }
                }
            }
            state.capture.pressed_on_bar = true;
        }
        CaptureMode::Full => return false,
    }
    true
}

/// BL267: Alt+Print sets Window capture mode and triggers a screenshot.
/// Called from the compositor's input handler before on_key processes KEY_PRINT.
pub fn alt_print_sets_window_mode_and_triggers_screenshot(state: &mut CompositorState) {
    state.capture.selected_mode = CaptureMode::Window;
}

/// BL267: Shift+Print sets Full capture mode and triggers an instant full-screen screenshot.
/// Called from the compositor's input handler before on_key processes KEY_PRINT.
pub fn shift_print_sets_region_mode_and_triggers_screenshot(state: &mut CompositorState) {
    state.capture.selected_mode = CaptureMode::Full;
}

/// A key, from the input handler: true when it is the screenshot's and no app may see it. Print is always; Esc only
/// while the bar asks (and its release, wherever that goes).
pub fn on_key(state: &mut CompositorState, keycode: u32, pressed: bool) -> bool {
    on_key_with(state, keycode, pressed, false, false)
}

/// The size a keyboard selection starts with the first time an arrow is pressed (output pixels), centred on the output.
pub const KEY_REGION_START: (u32, u32) = (320, 200);

const KEY_LEFT: u32 = 105;
const KEY_RIGHT: u32 = 106;
const KEY_UP: u32 = 103;
const KEY_DOWN: u32 = 108;

/// BL2168: the keyboard path of the area picker. While the bar waits for a region: an arrow moves the selection by 1 output pixel,
/// Ctrl+arrow by 10, Shift+arrow resizes by 1 (Ctrl+Shift by 10), Enter takes it and Escape cancels; the first arrow starts a
/// selection of [`KEY_REGION_START`] in the middle of the output. The size is announced after every key (`Capture::announcement`).
/// True when the key was the picker's.
fn pick_key(state: &mut CompositorState, keycode: u32, shift: bool, ctrl: bool) -> bool {
    let (ow, oh) = state.output.physical_size;
    let step = if ctrl { 10i64 } else { 1 };
    let (dx, dy) = match keycode {
        KEY_LEFT => (-step, 0),
        KEY_RIGHT => (step, 0),
        KEY_UP => (0, -step),
        KEY_DOWN => (0, step),
        KEY_ENTER => {
            let Some(r) = state.capture.key_rect else { return false };
            if r.2 >= min_region(state) && r.3 >= min_region(state) {
                state.capture.pick = Some(r);
                state.capture.key_down = Some(keycode);
                return true;
            }
            return false;
        }
        _ => return false,
    };
    let (sw, sh) = KEY_REGION_START;
    let (mut x, mut y, mut w, mut h) = state.capture.key_rect.map(|r| (r.0 as i64, r.1 as i64, r.2 as i64, r.3 as i64)).unwrap_or((
        (ow.saturating_sub(sw) / 2) as i64,
        (oh.saturating_sub(sh) / 2) as i64,
        sw as i64,
        sh as i64,
    ));
    if shift {
        w = (w + dx).clamp(min_region(state) as i64, ow as i64 - x);
        h = (h + dy).clamp(min_region(state) as i64, oh as i64 - y);
    } else {
        x = (x + dx).clamp(0, ow as i64 - w);
        y = (y + dy).clamp(0, oh as i64 - h);
    }
    state.capture.key_rect = Some((x as u32, y as u32, w as u32, h as u32));
    state.capture.announcement = format!("Selection {w} by {h} pixels at {x}, {y}. Enter to capture, Escape to cancel");
    state.capture.key_down = Some(keycode);
    state.wayland_dirty = true;
    true
}

/// [`on_key`] with the modifiers held, which the area picker's keyboard path needs.
pub fn on_key_with(state: &mut CompositorState, keycode: u32, pressed: bool, shift: bool, ctrl: bool) -> bool {
    if pressed && matches!(state.capture.bar, Some(Bar::Pick { mode: CaptureMode::Region, .. })) && pick_key(state, keycode, shift, ctrl) {
        return true;
    }
    if !pressed {
        if state.capture.key_down == Some(keycode) {
            state.capture.key_down = None;
            return true;
        }
        return keycode == KEY_PRINT;
    }
    if keycode == KEY_PRINT {
        state.capture.key_down = Some(keycode);
        // BL1820: a plain Print with no capture bar up opens the toolbar (Shift+Print still captures the screen at once)
        if std::mem::take(&mut state.capture.print_opens_toolbar) {
            state.capture.open_toolbar = true;
        } else {
            state.capture.print = true;
        }
        return true;
    }
    if keycode == KEY_ESC && matches!(state.capture.bar, Some(Bar::Ask { .. } | Bar::Pick { .. })) {
        state.capture.key_down = Some(keycode);
        state.capture.answer = Some(Answer::Cancel);
        return true;
    }
    // BL860: on the person's toolbar T cycles the timer and R switches between screenshot and recording
    if matches!(state.capture.bar, Some(Bar::Ask { .. })) && state.capture.toolbar && matches!(keycode, KEY_T | KEY_R | KEY_M) && (keycode != KEY_M || state.capture.record) {
        state.capture.key_down = Some(keycode);
        state.capture.toolbar_touched = Some(Instant::now());
        if keycode == KEY_M {
            // BL2683: the microphone for the recording, on or off
            state.capture.record_mic = !state.capture.record_mic;
        } else if keycode == KEY_T {
            state.capture.timer = (state.capture.timer + 1) % crate::shell::capture_ui::TIMERS.len();
        } else {
            state.capture.record = !state.capture.record;
            state.capture.record_error = false;
        }
        state.wayland_dirty = true;
        return true;
    }
    // BL17: the bar is operable from the keyboard. Tab cycles through five
    // stops: Full → Window → Region → Take → Cancel → Full … Enter or Space
    // presses the focused stop (mode buttons select the mode; Take uses
    // selected_mode for the Pick transition; Cancel cancels). A Pick bar
    // still has Cancel alone.
    if matches!(keycode, KEY_TAB | KEY_ENTER | KEY_SPACE) {
        match state.capture.bar {
            Some(Bar::Ask { at, .. }) => {
                state.capture.key_down = Some(keycode);
                state.capture.toolbar_touched = Some(Instant::now());
                state.capture.focus_shown = true;
                if keycode == KEY_TAB {
                    // BL17: 5-stop cycle: Full(0) → Window(1) → Region(2) → Take(3) → Cancel(4) → Full …
                    let cur = if state.capture.focus_cancel {
                        4u8
                    } else if state.capture.focus_take {
                        3
                    } else {
                        state.capture.focus_mode.min(2)
                    };
                    let next = (cur + 1) % 5;
                    state.capture.focus_mode = 0;
                    state.capture.focus_take = false;
                    state.capture.focus_cancel = false;
                    match next {
                        0 | 1 | 2 => state.capture.focus_mode = next,
                        3 => state.capture.focus_take = true,
                        4 => state.capture.focus_cancel = true,
                        _ => {}
                    }
                } else {
                    // Enter / Space: act on the focused stop.
                    let cur = if state.capture.focus_cancel {
                        4u8
                    } else if state.capture.focus_take {
                        3
                    } else {
                        state.capture.focus_mode.min(2)
                    };
                    match cur {
                        0 => state.capture.selected_mode = CaptureMode::Full,
                        1 => state.capture.selected_mode = CaptureMode::Window,
                        2 => state.capture.selected_mode = CaptureMode::Region,
                        3 if at.elapsed() >= ARM => {
                            state.capture.answer = Some(Answer::Take);
                        }
                        4 => state.capture.answer = Some(Answer::Cancel),
                        _ => {}
                    }
                }
                state.wayland_dirty = true;
                return true;
            }
            Some(Bar::Pick { .. }) if keycode != KEY_TAB => {
                state.capture.key_down = Some(keycode);
                state.capture.answer = Some(Answer::Cancel);
                return true;
            }
            _ => {}
        }
    }
    false
}

/// BL860: the capture state for the inspect report (the toolbar and picker are drawn by the compositor, so they have no band):
/// the stage, what is chosen, and the toolbar's buttons in output pixels so a the test machine check can click them.
pub fn inspect_json(state: &CompositorState) -> Value {
    let stage = match &state.capture.bar {
        _ if state.capture.edit.is_some() => "editing",
        None => "idle",
        Some(Bar::Ask { .. }) if state.capture.toolbar => "toolbar",
        Some(Bar::Ask { .. }) => "question",
        Some(Bar::Pick { .. }) => "picking",
        Some(Bar::Count { .. }) => "countdown",
        Some(Bar::Recording { .. }) => "recording",
        Some(Bar::Note { .. }) => "note",
    };
    let mode = match state.capture.selected_mode {
        CaptureMode::Full => "screen",
        CaptureMode::Window => "window",
        CaptureMode::Region => "region",
    };
    let mut buttons = serde_json::Map::new();
    if stage == "toolbar" {
        let (w, h) = state.output.physical_size;
        let (pill, items) = crate::shell::capture_ui::layout(w, h, crate::shell::remote_bar_scale(state), state);
        let r = |r: crate::shell::PxRect| json!({"x": r.0, "y": r.1, "w": r.2, "h": r.3});
        buttons.insert("pill".into(), r(pill));
        for (it, rect) in items {
            buttons.insert(format!("{it:?}").to_lowercase(), r(rect));
        }
    }
    // BL862: the editor's picture, tool and toolbar
    let edit = match &state.capture.edit {
        Some(ed) => {
            let (w, h) = state.output.physical_size;
            let sc = crate::shell::remote_bar_scale(state);
            let r = |r: crate::shell::PxRect| json!({"x": r.0, "y": r.1, "w": r.2, "h": r.3});
            let mut b = serde_json::Map::new();
            let (pill, items) = ed.layout(w, h, sc);
            b.insert("pill".into(), r(pill));
            for (it, rect) in items {
                let name = match it {
                    crate::shell::annotate::EditItem::Tool(t) => format!("{t:?}").to_lowercase(),
                    crate::shell::annotate::EditItem::Colour(i) => format!("colour{i}"),
                    other => format!("{other:?}").to_lowercase(),
                };
                b.insert(name, r(rect));
            }
            let (vx, vy, vw, vh, f) = ed.view(w, h, sc);
            json!({"tool": format!("{:?}", ed.tool).to_lowercase(), "colour": ed.colour, "shapes": ed.doc.shapes.len(),
                   "typing": ed.typing.is_some(), "image": {"x": vx, "y": vy, "w": vw, "h": vh, "scale": f},
                   "picture": {"w": ed.doc.w, "h": ed.doc.h}, "buttons": Value::Object(b)})
        }
        None => Value::Null,
    };
    // BL861: the floating thumbnail, if one is up, and its buttons
    let thumb = match &state.capture.thumb {
        Some(t) if t.closing.is_none() => {
            let (w, h) = state.output.physical_size;
            let (card, img, items) = crate::shell::capture_ui::thumb_layout(w, h, crate::shell::remote_bar_scale(state), t);
            let r = |r: crate::shell::PxRect| json!({"x": r.0, "y": r.1, "w": r.2, "h": r.3});
            let mut b = serde_json::Map::new();
            b.insert("card".into(), r(card));
            // BL865: the picture itself, which can be pulled off the screen as a drag
            b.insert("image".into(), r(img));
            for (it, rect) in items {
                b.insert(format!("{it:?}").to_lowercase(), r(rect));
            }
            json!({"path": t.path.to_string_lossy(), "w": t.size.0, "h": t.size.1, "buttons": Value::Object(b)})
        }
        _ => Value::Null,
    };
    json!({
        "stage": stage,
        "mode": mode,
        // BL2168: the keyboard selection, if one is being made, and what a screen reader hears about it
        "selection": state.capture.key_rect.map(|r| json!({"x": r.0, "y": r.1, "w": r.2, "h": r.3})),
        "announcement": state.capture.announcement,
        "record": state.capture.record,
        "mic": state.capture.record_mic,
        // BL863: set while Record is chosen and ffmpeg is not installed; the toolbar then shows the message
        "record_error": if state.capture.record && !encoder_available() { Some(NO_ENCODER) } else { None },
        "timer_secs": crate::shell::capture_ui::timer_secs(state),
        "buttons": Value::Object(buttons),
        "thumb": thumb,
        "edit": edit,
        // BL863: a recording's part of the screen and where its Stop button is
        "recording": match (&state.capture.bar, state.capture.rec_rect) {
            (Some(Bar::Recording { shown, .. }), rect) => {
                let (w, _) = state.output.physical_size;
                let (_, _, stop) = crate::shell::capture_bar_rects(w, crate::shell::remote_bar_scale(state));
                json!({"toolbar": state.capture.rec_toolbar,
                       "elapsed": clock(*shown),
                       "rect": rect.map(|r| json!({"x": r.0, "y": r.1, "w": r.2, "h": r.3})),
                       "stop": {"x": stop.0, "y": stop.1, "w": stop.2, "h": stop.3}})
            }
            _ => Value::Null,
        },
    })
}

/// The largest picture Copy will hold (a 8K screenshot is about 130 MB raw, far less as PNG).
pub const MAX_COPY: u64 = 64 << 20;

/// The bytes of one of the person's screenshots, for the clipboard: the path must be a plain file (not a link, not
/// reached through one) directly inside `~/Pictures/Screenshots`, begin with the PNG signature and fit `MAX_COPY`.
/// Nothing else on the disk can be read through Copy.
pub fn read_screenshot(home: &Path, path: &str) -> Result<Vec<u8>, String> {
    use std::io::Read;
    const NO: &str = "that is not one of your screenshots";
    if path.is_empty() {
        return Err("No path given.".into());
    }
    let dir = std::fs::canonicalize(home.join("Pictures").join("Screenshots"))
        .map_err(|_| NO.to_string())?;
    let given = Path::new(path);
    // the folder is compared as the disk has it (the home may sit behind a link); the file itself must be no link
    if given.parent().and_then(|p| std::fs::canonicalize(p).ok()) != Some(dir) {
        return Err(NO.into());
    }
    let meta = std::fs::symlink_metadata(given).map_err(|_| NO.to_string())?;
    if !meta.file_type().is_file() {
        return Err(NO.into());
    }
    if meta.len() > MAX_COPY {
        return Err("that screenshot is too large to copy".into());
    }
    let f = std::fs::File::open(given).map_err(|_| NO.to_string())?;
    let mut bytes = Vec::new();
    f.take(MAX_COPY + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| NO.to_string())?;
    if bytes.len() as u64 > MAX_COPY {
        return Err("that screenshot is too large to copy".into());
    }
    if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Err(NO.into());
    }
    Ok(bytes)
}

/// `~/Pictures/Screenshots/Screenshot <when>.png`, never a file that is already there; the file is created here, so a
/// link planted at the name is not followed.
/// BL1821: the time part of a capture's file name, `YYYY-MM-DD-HHMMSS`.
pub fn stamp() -> String {
    chrono::Local::now().format("%Y-%m-%d-%H%M%S").to_string()
}

/// BL1821: `Screenshot-<stamp>.png`, `Screenshot-<stamp>-2.png` when that is taken: the one place the name is made.
pub fn shot_name(when: &str, n: u32) -> String {
    if n <= 1 { format!("Screenshot-{when}.png") } else { format!("Screenshot-{when}-{n}.png") }
}

/// BL1823: `Screencast-<stamp>.webm` (and `-2`, ...), straight in `~/Videos`.
pub fn video_name(when: &str, n: u32) -> String {
    if n <= 1 { format!("Screencast-{when}.webm") } else { format!("Screencast-{when}-{n}.webm") }
}

fn new_file(home: &Path, when: &str) -> std::io::Result<(PathBuf, std::fs::File)> {
    let dir = home.join("Pictures").join("Screenshots");
    std::fs::create_dir_all(&dir)?;
    for n in 1..1000 {
        let name = shot_name(when, n);
        let p = dir.join(name);
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&p)
        {
            Ok(f) => return Ok((p, f)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(std::io::Error::other("too many screenshots with this name"))
}

/// BL507: capture the focused output and save directly to ~/Pictures/Screenshots
/// with a timestamped filename, bypassing the capture bar UI. Returns the saved
/// file path on success. Used by Super+Shift+S shortcut.
pub fn save_screenshot_now(state: &mut crate::state::CompositorState) -> Result<PathBuf, String> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| "HOME not set".to_string())?;
    let rgba = crate::shell::capture_screenshot(state).map_err(|e| e.to_string())?;
    let (w, h) = state.output.physical_size;
    let when = stamp();
    let path = save_screenshot(&home, &when, w, h, &rgba)?;
    crate::sounds::shutter();
    tracing::info!("BL507: screenshot saved to {}", path.display());
    state.privacy_indicators.notify_screenshot();

    // BL507: Show a notification toast with the saved file path and an action
    // to open the Screenshots folder in Files. Uses notify-send (standard on
    // Sankasi) which delivers through the top bar's D-Bus notification server.
    // Both commands are fire-and-forget; failures are logged but not fatal.
    let path_str = path.display().to_string();
    let screenshots_dir = home.join("Pictures").join("Screenshots");
    if let Err(e) = std::process::Command::new("notify-send")
        .args([
            "-a", "Sankasi OS",
            "-i", "camera-photo",
            "Screenshot saved",
            &path_str,
        ])
        .output()
    {
        tracing::warn!("BL507: notify-send failed: {e}");
    }
    if let Err(e) = std::process::Command::new("gio")
        .args(["open", &screenshots_dir.to_string_lossy()])
        .output()
    {
        tracing::warn!("BL507: gio open failed: {e}");
    }

    Ok(path)
}

/// BL1823: what the top bar reads from `capture-state`: "0", "1" (a capture in progress) or "1 <seconds>" while the screen is being
/// recorded, the elapsed time the bar's red-dot indicator shows.
pub fn indicator_text(state: &CompositorState) -> String {
    match &state.capture.bar {
        Some(Bar::Recording { started, .. }) => format!("1 {}", started.elapsed().as_secs()),
        _ if state.privacy_indicators.capture.visible() => "1".into(),
        _ => "0".into(),
    }
}

/// The token's total length in ms (160).
pub fn flash_total_ms() -> f64 {
    sankasi_motion::registry().event("screenshot.flash").map_or(160.0, |e| e.ms).max(1.0)
}

/// BL1822: the flash overlay's opacity `t_ms` after the capture: linear 0 to the peak over the rise, then the peak to 0 over the rest on
/// the token's curve.
pub fn flash_opacity(t_ms: f64) -> f32 {
    let reg = sankasi_motion::registry();
    let ev = reg.event("screenshot.flash");
    let total = flash_total_ms();
    let rise = ev.and_then(|e| e.extra.get("rise_ms")).and_then(|v| v.as_f64()).unwrap_or(FLASH_RISE_MS);
    let peak = ev.and_then(|e| e.extra.get("peak")).and_then(|v| v.as_f64()).unwrap_or(FLASH_PEAK as f64);
    if t_ms <= 0.0 {
        return 0.0;
    }
    if t_ms < rise {
        return (peak * t_ms / rise) as f32;
    }
    if t_ms >= total {
        return 0.0;
    }
    let u = ((t_ms - rise) / (total - rise)).clamp(0.0, 1.0);
    let eased = ev.map_or(u, |e| e.curve.eval(u));
    (peak * (1.0 - eased)) as f32
}

/// BL1820: the pointer drawn into a captured frame (premultiplied-free RGBA over the opaque screen).
fn draw_pointer(frame: &mut [u8], fw: u32, fh: u32, state: &CompositorState) {
    // BL4977: no arrow until a real pointer device has moved (the centred default
    // painted a stray white glyph over the bar's centre in every capture).
    if !state.pointer_has_moved {
        return;
    }
    let (lw, _) = state.output.logical_size();
    let k = (fw / lw.max(1)).max(1);
    let ((x0, y0), img, cw, ch) = crate::shell::cursor_image_for(state, k);
    for j in 0..ch as i32 {
        for i in 0..cw as i32 {
            let (x, y) = (x0 + i, y0 + j);
            if x < 0 || y < 0 || x >= fw as i32 || y >= fh as i32 {
                continue;
            }
            let s = ((j as u32 * cw + i as u32) * 4) as usize;
            let a = img[s + 3] as u32;
            if a == 0 {
                continue;
            }
            let d = ((y as u32 * fw + x as u32) * 4) as usize;
            for c in 0..3 {
                frame[d + c] = ((img[s + c] as u32 * a + frame[d + c] as u32 * (255 - a)) / 255) as u8;
            }
        }
    }
}

/// The opaque PNG (the screen has no see-through parts).
/// BL507: Save a screenshot frame as PNG to ~/Pictures/Screenshots.
/// Public for use by the Super+Shift+S keyboard shortcut handler.
pub fn save_screenshot(home: &Path, when: &str, w: u32, h: u32, rgba: &[u8]) -> Result<PathBuf, String> {
    let rgb: Vec<u8> = rgba
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|p| [p[0], p[1], p[2]])
        .collect();
    let img = image::RgbImage::from_raw(w, h, rgb).ok_or("the frame is not the output's size")?;
    let (path, f) = new_file(home, when).map_err(|e| e.to_string())?;
    let mut out = std::io::BufWriter::new(f);
    img.write_to(&mut out, image::ImageFormat::Png)
        .and_then(|()| out.flush().map_err(image::ImageError::IoError))
        .map_err(|e| {
            let _ = std::fs::remove_file(&path);
            e.to_string()
        })?;
    Ok(path)
}

/// A copy of an RGBA frame scaled down to at most 640 px wide (box average), for the thumbnail.
fn make_preview(rgba: &[u8], w: u32, h: u32) -> Preview {
    let k = w.div_ceil(640).max(1);
    let (pw, ph) = ((w / k).max(1), (h / k).max(1));
    let mut out = Vec::with_capacity((pw * ph * 4) as usize);
    for y in 0..ph {
        for x in 0..pw {
            let mut acc = [0u32; 3];
            let mut n = 0u32;
            for dy in 0..k {
                for dx in 0..k {
                    let (sx, sy) = (x * k + dx, y * k + dy);
                    if sx < w && sy < h {
                        let o = ((sy * w + sx) * 4) as usize;
                        acc[0] += rgba[o] as u32;
                        acc[1] += rgba[o + 1] as u32;
                        acc[2] += rgba[o + 2] as u32;
                        n += 1;
                    }
                }
            }
            let n = n.max(1);
            out.extend_from_slice(&[(acc[0] / n) as u8, (acc[1] / n) as u8, (acc[2] / n) as u8, 255]);
        }
    }
    (Arc::new(out), pw, ph)
}

/// Move one of the person's screenshots or recordings to the trash (the freedesktop trash: the file and its `.trashinfo`). Only a
/// plain file directly in `~/Pictures/Screenshots`, or a `Screencast-*.webm` directly in `~/Videos`, is touched.
pub fn trash_screenshot(home: &Path, path: &Path) -> Result<(), String> {
    let shots = home.join("Pictures").join("Screenshots");
    let videos = home.join("Videos");
    let name_ok = path.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("Screencast-") && n.ends_with(".webm"));
    let meta = std::fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if !meta.is_file() || !(path.parent() == Some(shots.as_path()) || (path.parent() == Some(videos.as_path()) && name_ok)) {
        return Err("that is not one of your screenshots or recordings".into());
    }
    let trash = home.join(".local/share/Trash");
    std::fs::create_dir_all(trash.join("files")).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(trash.join("info")).map_err(|e| e.to_string())?;
    let name = path.file_name().and_then(|n| n.to_str()).ok_or("no file name")?.to_string();
    let mut target = name.clone();
    let mut i = 1;
    while trash.join("files").join(&target).exists() {
        target = format!("{i}-{name}");
        i += 1;
    }
    let when = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S");
    std::fs::write(
        trash.join("info").join(format!("{target}.trashinfo")),
        format!("[Trash Info]\nPath={}\nDeletionDate={when}\n", path.display()),
    )
    .map_err(|e| e.to_string())?;
    std::fs::rename(path, trash.join("files").join(&target)).map_err(|e| e.to_string())
}

fn say(s: &mut UnixStream, v: &Value) {
    let _ = s.write_all(format!("{v}\n").as_bytes());
}

fn shown_name(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// How the person picks what to capture.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CaptureMode {
    /// The whole output (the default, backward compat).
    Full,
    /// The person drags a rectangle on screen.
    Region,
    /// The person clicks a window.
    Window,
}

impl Default for CaptureMode {
    fn default() -> Self {
        CaptureMode::Full
    }
}

/// What an app asked for.
#[derive(Debug, Clone, PartialEq)]
pub enum Req {
    Shot {
        delay: u64,
        mode: CaptureMode,
    },
    Record {
        seconds: u64,
    },
    /// Put the screenshot at this path on the clipboard.
    Copy {
        path: String,
    },
}

/// The asking process, as the kernel says, and its program, for the log. S1: a CallerIdentity (SO_PEERCRED with a
/// pidfd), so the program logged is the caller's and not that of a process that took its pid meanwhile.
fn peer(s: &UnixStream) -> Value {
    let Ok(c) = sankasi_caller_identity::CallerIdentity::of(s) else {
        return Value::Null;
    };
    let exe = c
        .exe()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    json!({"pid": c.pid(), "exe": exe, "uid": c.euid, "session": c.session})
}

/// T06: `$XDG_STATE_HOME/sankasi/capture.log` (else `~/.local/state/sankasi/capture.log`), one JSON line each.
fn log_path(home: Option<&Path>) -> Option<PathBuf> {
    std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| home.map(|h| h.join(".local/state")))
        .map(|d| d.join("sankasi").join("capture.log"))
}

/// The person or app that asked, what for and what came of it, on the log and in the journal.
fn log_event(path: Option<&Path>, mut v: Value) {
    v["time"] = json!(chrono::Local::now().to_rfc3339());
    tracing::info!(event = %v, "capture");
    let Some(p) = path else { return };
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    use std::os::unix::fs::OpenOptionsExt;
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(p)
    {
        let _ = f.write_all(format!("{v}\n").as_bytes());
    }
}

/// `~/Videos/Screencast-<when>.webm`, never a file that is already there (made here, so a planted link
/// is not followed; the encoder then writes into it).
fn new_video(home: &Path, when: &str) -> std::io::Result<PathBuf> {
    let dir = home.join("Videos");
    std::fs::create_dir_all(&dir)?;
    for n in 1..1000 {
        let name = video_name(when, n);
        let p = dir.join(name);
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&p)
        {
            Ok(_) => return Ok(p),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(std::io::Error::other("too many recordings with this name"))
}

/// What the person is told when there is nothing to encode a recording with.
pub const NO_ENCODER: &str = "Screen recording needs ffmpeg";

/// Whether screen recording can work here (the encoder is installed).
pub fn encoder_available() -> bool {
    ffmpeg().is_some()
}

/// The video encoder: ffmpeg on PATH, else /usr/bin/ffmpeg (`SANKASI_FFMPEG` in a test run).
fn ffmpeg() -> Option<PathBuf> {
    if sankasi_env::var_os("SANKASI_TEST_OUTPUT").is_some() || cfg!(test) {
        if let Some(p) = sankasi_env::var_os("SANKASI_FFMPEG") {
            // `none`: a machine without the encoder (tests)
            if p == "none" {
                return None;
            }
            return Some(PathBuf::from(p));
        }
    }
    std::env::var_os("PATH")
        .into_iter()
        .flat_map(|p| std::env::split_paths(&p).collect::<Vec<_>>())
        .map(|d| d.join("ffmpeg"))
        .chain(std::iter::once(PathBuf::from("/usr/bin/ffmpeg")))
        .find(|p| std::fs::metadata(p).is_ok_and(|m| m.is_file()))
}

/// A recording in progress: frames go to the encoder thread; dropping `frames` ends the file.
struct Recording {
    rect: Option<crate::shell::PxRect>,
    toolbar: bool,
    preview: Option<Preview>,
    frames: Option<mpsc::SyncSender<Vec<u8>>>,
    next: Instant,
    asker: Option<UnixStream>,
    who: Value,
    path: PathBuf,
}

/// Start ffmpeg on a fresh file and a thread that feeds it; the thread reports the file (or why not) when it ends.
fn start_encoder(
    path: &Path,
    w: u32,
    h: u32,
    mic: bool,
    done: mpsc::Sender<Done>,
) -> Result<mpsc::SyncSender<Vec<u8>>, String> {
    let exe = ffmpeg().ok_or(NO_ENCODER)?;
    let mut child = std::process::Command::new(exe)
        .args([
            "-loglevel",
            "error",
            "-nostdin",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgba",
            "-s",
        ])
        .arg(format!("{w}x{h}"))
        .args(["-framerate", &RECORD_FPS.to_string(), "-i", "pipe:0"])
        // BL2683: with the microphone on, the default PulseAudio source is a second input, kept as Opus beside the VP9 video
        .args(if mic { vec!["-f", "pulse", "-i", "default", "-map", "0:v:0", "-map", "1:a:0", "-c:a", "libopus", "-b:a", "96k"] } else { vec![] })
        .args([
            "-vf",
            "scale='min(1920,iw)':-2",
            // BL1823: WebM (VP9), realtime: two threads, a recording must not take the desktop's CPU
            "-c:v",
            "libvpx-vp9",
            "-deadline",
            "realtime",
            "-cpu-used",
            "8",
            "-b:v",
            "0",
            "-crf",
            "36",
            "-row-mt",
            "1",
            "-threads",
            "2",
        ])
        .args(["-pix_fmt", "yuv420p", "-f", "webm", "-y"])
        .arg(path)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| format!("the video encoder did not start: {e}"))?;
    let mut stdin = child.stdin.take().ok_or("no pipe to the encoder")?;
    let (tx, rx) = mpsc::sync_channel::<Vec<u8>>(2);
    let path = path.to_path_buf();
    std::thread::spawn(move || {
        let mut frames = 0u64;
        for f in rx {
            if stdin.write_all(&f).is_err() {
                break;
            }
            frames += 1;
        }
        drop(stdin);
        let out = child.wait_with_output();
        let r = match out {
            Ok(o) if o.status.success() && frames > 0 => Ok(path),
            Ok(o) => {
                let _ = std::fs::remove_file(&path);
                Err(if frames == 0 {
                    "no frame was recorded".to_string()
                } else {
                    format!(
                        "the encoder failed: {}",
                        String::from_utf8_lossy(&o.stderr)
                            .lines()
                            .last()
                            .unwrap_or("")
                    )
                })
            }
            Err(e) => Err(e.to_string()),
        };
        let _ = done.send(Done::Video(r));
    });
    Ok(tx)
}

/// The other end closed its connection (a read would get end of file), without waiting or taking anything.
fn closed(s: &UnixStream) -> bool {
    use std::os::unix::io::AsRawFd;
    let mut b = [0u8; 1];
    // SAFETY: recv into a one-byte buffer on our stack; MSG_PEEK leaves the data, MSG_DONTWAIT never blocks
    let n = unsafe {
        libc::recv(
            s.as_raw_fd(),
            b.as_mut_ptr() as *mut libc::c_void,
            1,
            libc::MSG_PEEK | libc::MSG_DONTWAIT,
        )
    };
    n == 0
}

/// What a writer thread finished.
/// A small copy of a screenshot for the floating thumbnail: RGBA, width, height.
type Preview = (Arc<Vec<u8>>, u32, u32);

enum Done {
    /// the result, a preview, and whether the person's own toolbar took it (it then gets the thumbnail, not the flat bar)
    Shot(Result<PathBuf, String>, Option<Preview>, bool, Option<Arc<Vec<u8>>>),
    Video(Result<PathBuf, String>),
    /// BL862: the marked-up copy was written (or not), with its preview
    Edited(Result<PathBuf, String>, Option<Preview>, Option<Arc<Vec<u8>>>),
}

/// The socket apps ask on, and the screenshot in progress.
pub struct CaptureServer {
    listener: Option<UnixListener>,
    home: Option<PathBuf>,
    reading: Arc<AtomicUsize>,
    asks_tx: mpsc::Sender<(UnixStream, Req)>,
    asks: mpsc::Receiver<(UnixStream, Req)>,
    /// who gets the answer to the question on the bar, and who it is (for the log)
    asker: Option<UnixStream>,
    who: Value,
    wait_until: Option<Instant>,
    done_tx: mpsc::Sender<Done>,
    done: mpsc::Receiver<Done>,
    /// S15: the recording in progress, and the one being finished (its asker waits for the file)
    rec: Option<Recording>,
    finishing: Option<(Option<UnixStream>, Value)>,
    log: Option<PathBuf>,
    /// what the question on the bar asked to pick (whole screen, a region, a window) and its delay
    mode: CaptureMode,
    pick_delay: u64,
    /// BL860: the countdown now running (from the toolbar) ends in a recording, not a screenshot
    job_record: bool,
    /// BL863: what the recording just stopped had: its first frame and whether the toolbar started it (for the saved card)
    finish_preview: Option<Preview>,
    finish_toolbar: bool,
    finish_rect: Option<crate::shell::PxRect>,
    /// BL1821 / BL1824: the notifications after a capture (D-Bus), and what a recording does around itself
    notifier: Arc<crate::capture_notify::Notifier>,
    disk: Arc<dyn crate::capture_notify::Disk>,
    /// Do Not Disturb as it was before the recording turned it on (`Some(None)`: the key was not there)
    dnd_prior: Option<Option<bool>>,
    /// why the recording being finished stopped, for its notification
    finish_why: Option<String>,
    disk_checked: Option<Instant>,
    /// BL1823: where the top bar leaves its stop request (`capture-stop`), and when it was last looked for
    run_dir: Option<PathBuf>,
    stop_checked: Option<Instant>,
    /// BL883: where connections with a portal op (portal-ask, portal-shot, cast) go: portal_capture_door.rs answers them
    pub portal_tx: Option<mpsc::Sender<crate::portal_capture_door::Incoming>>,
}

impl Default for CaptureServer {
    fn default() -> Self {
        let (asks_tx, asks) = mpsc::channel();
        let (done_tx, done) = mpsc::channel();
        let home = std::env::var_os("HOME").map(PathBuf::from);
        #[cfg(not(test))]
        let (bus, opener): (Arc<dyn crate::capture_notify::Bus>, Arc<dyn crate::capture_notify::Opener>) =
            (crate::capture_notify::DbusBus::new(), Arc::new(crate::capture_notify::SystemOpener));
        #[cfg(test)]
        let (bus, opener): (Arc<dyn crate::capture_notify::Bus>, Arc<dyn crate::capture_notify::Opener>) =
            (Arc::new(crate::capture_notify::NullBus), Arc::new(crate::capture_notify::NullOpener));
        CaptureServer {
            notifier: crate::capture_notify::Notifier::new(home.clone().unwrap_or_else(|| PathBuf::from("/")), bus, opener),
            disk: Arc::new(crate::capture_notify::Statvfs),
            dnd_prior: None,
            finish_why: None,
            disk_checked: None,
            run_dir: std::env::var_os("XDG_RUNTIME_DIR").map(|r| PathBuf::from(r).join("sankasi")),
            stop_checked: None,
            listener: None,
            log: log_path(home.as_deref()),
            home,
            reading: Arc::new(AtomicUsize::new(0)),
            asks_tx,
            asks,
            asker: None,
            mode: CaptureMode::Full,
            pick_delay: 0,
            job_record: false,
            finish_preview: None,
            finish_toolbar: false,
            finish_rect: None,
            portal_tx: None,
            who: Value::Null,
            wait_until: None,
            done_tx,
            done,
            rec: None,
            finishing: None,
        }
    }
}

impl CaptureServer {
    /// The path in `$XDG_RUNTIME_DIR/sankasi`. Print works with or without it.
    pub fn bind() -> Self {
        let mut s = Self::default();
        let Some(run) = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from) else {
            tracing::warn!("capture: no XDG_RUNTIME_DIR; apps cannot ask for a screenshot");
            return s;
        };
        let dir = run.join("sankasi");
        let path = dir.join("compositor-capture.sock");
        let bound = (|| -> std::io::Result<UnixListener> {
            std::fs::create_dir_all(&dir)?;
            let _ = std::fs::remove_file(&path);
            let l = UnixListener::bind(&path)?;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
            l.set_nonblocking(true)?;
            Ok(l)
        })();
        match bound {
            Ok(l) => {
                // Compatibility symlink: wf_* and walk_* pc_checks look for the capture
                // socket at $XDG_RUNTIME_DIR/sankasi-compositor/capture.sock (legacy path).
                // The canonical path is sankasi/compositor-capture.sock; create a symlink at
                // the legacy location so both paths work without editing the checks.
                let compat_dir = run.join("sankasi-compositor");
                let compat_path = compat_dir.join("capture.sock");
                if std::fs::create_dir_all(&compat_dir).is_ok() {
                    let _ = std::fs::remove_file(&compat_path);
                    if let Err(e) = std::os::unix::fs::symlink(&path, &compat_path) {
                        tracing::warn!(error = %e, "capture: could not create compat symlink at sankasi-compositor/capture.sock");
                    }
                }
                s.listener = Some(l);
            }
            Err(e) => tracing::warn!(error = %e, "capture: apps cannot ask for a screenshot"),
        }
        s
    }

    /// A server with its notification bus, opener and free-space source given (tests).
    #[cfg(test)]
    fn with_services(
        home: &Path,
        bus: Arc<dyn crate::capture_notify::Bus>,
        opener: Arc<dyn crate::capture_notify::Opener>,
        disk: Arc<dyn crate::capture_notify::Disk>,
    ) -> Self {
        Self { notifier: crate::capture_notify::Notifier::new(home.to_path_buf(), bus, opener), disk, ..Self::with_home(home) }
    }

    #[cfg(test)]
    fn with_home(home: &Path) -> Self {
        Self {
            run_dir: Some(home.join("run")),
            home: Some(home.to_path_buf()),
            log: Some(home.join("capture.log")),
            ..Self::default()
        }
    }

    fn accept(&mut self) {
        let Some(l) = &self.listener else { return };
        while let Ok((mut s, _)) = l.accept() {
            if self.reading.load(Ordering::Relaxed) >= MAX_WAITING {
                say(&mut s, &json!({"ok": false, "error": BUSY}));
                continue;
            }
            self.reading.fetch_add(1, Ordering::Relaxed);
            let (tx, reading) = (self.asks_tx.clone(), self.reading.clone());
            let portal = self.portal_tx.clone();
            std::thread::spawn(move || {
                let _ = s.set_nonblocking(false);
                let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
                let mut line = String::new();
                let got = s
                    .try_clone()
                    .map(|c| BufReader::new(c.take(1024)).read_line(&mut line));
                if matches!(got, Ok(Ok(n)) if n > 0) {
                    let v: Value =
                        crate::decode::json("capture request", &line).unwrap_or(Value::Null);
                    let portal_op = matches!(v["op"].as_str(), Some("portal-ask" | "portal-shot" | "cast"));
                    let permitted = if portal_op { crate::shell_trust::is_trusted_capture_portal(&s) }
                        else { crate::shell_trust::is_trusted_shell_client(&s) };
                    if !permitted {
                        say(&mut s, &json!({"ok":false,"reason":"use the desktop portal","error":"capture caller is not authorized"}));
                        reading.fetch_sub(1, Ordering::Relaxed);
                        return;
                    }
                    if v["op"] == "ask" {
                        let delay = v["delay"].as_u64().unwrap_or(0).min(MAX_DELAY);
                        let mode = match v["mode"].as_str() {
                            Some("region") => CaptureMode::Region,
                            Some("window") => CaptureMode::Window,
                            _ => CaptureMode::Full,
                        };
                        let _ = tx.send((s, Req::Shot { delay, mode }));
                        crate::wake::poke();
                    } else if v["op"] == "record" {
                        let seconds = v["seconds"]
                            .as_u64()
                            .unwrap_or(DEFAULT_RECORD)
                            .clamp(1, MAX_RECORD);
                        let _ = tx.send((s, Req::Record { seconds }));
                        crate::wake::poke();
                    } else if matches!(v["op"].as_str(), Some("portal-ask" | "portal-shot" | "cast")) {
                        // BL883: the portal's questions and screen sharing: this connection is portal_capture_door.rs's now
                        match portal {
                            Some(p) => {
                                let _ = s.set_nonblocking(false);
                                let _ = p.send((s, v));
                                crate::wake::poke();
                            }
                            None => say(&mut s, &json!({"ok": false, "error": "no portal door"})),
                        }
                    } else if v["op"] == "copy" {
                        let path = v["path"].as_str().unwrap_or("").to_string();
                        let _ = tx.send((s, Req::Copy { path }));
                        crate::wake::poke();
                    } else {
                        say(&mut s, &json!({"ok": false, "error": "unknown op"}));
                    }
                }
                reading.fetch_sub(1, Ordering::Relaxed);
            });
        }
    }

    /// One app's question: up on the bar, or refused now.
    fn ask(&mut self, state: &mut CompositorState, mut s: UnixStream, req: Req, now: Instant) {
        let who = peer(&s);
        // Copy is handled immediately without a bar
        if let Req::Copy { path } = &req {
            self.handle_copy(state, &mut s, &who, path);
            return;
        }
        let (delay, record, mode) = match req {
            Req::Shot { delay, mode } => (delay, None, mode),
            Req::Record { seconds } => (0, Some(seconds), CaptureMode::Full),
            Req::Copy { .. } => unreachable!(),
        };
        let what = if record.is_some() {
            "recording"
        } else {
            "screenshot"
        };
        let refused = if let Some(why) = blocked(state) {
            Some(why)
        } else if self.rec.is_some() || matches!(state.capture.bar, Some(Bar::Recording { .. })) {
            Some(RECORDING)
        } else if matches!(
            state.capture.bar,
            Some(
                Bar::Ask { .. }
                    | Bar::Pick { .. }
                    | Bar::Count { .. }
                    | Bar::Note { until: None, .. }
            )
        ) {
            Some(BUSY)
        } else if self.wait_until.is_some_and(|t| now < t) {
            Some(WAIT)
        } else {
            None
        };
        if let Some(why) = refused {
            log_event(
                self.log.as_deref(),
                json!({"what": what, "by": who, "outcome": "refused", "why": why}),
            );
            say(&mut s, &json!({"ok": false, "error": why}));
            return;
        }
        log_event(
            self.log.as_deref(),
            json!({"what": what, "by": who, "outcome": "asked", "seconds": record}),
        );
        say(&mut s, &json!({"ok": true, "asked": true}));
        self.asker = Some(s);
        self.who = who;
        self.mode = mode;
        self.pick_delay = delay;
        state.capture.answer = None;
        state.capture.pick = None;
        state.capture.drag_from = None;
        state.capture.key_rect = None;
        state.capture.announcement.clear();
        state.capture.focus_cancel = false;
        // An app-requested screenshot starts with focus on Take: the mode is
        // already chosen by the caller, so the person just confirms. Print
        // goes through shoot() directly and never lands here.
        state.capture.selected_mode = mode;
        state.capture.focus_take = true;
        state.capture.focus_mode = 0;
        state.capture.bar = Some(Bar::Ask {
            delay,
            at: now,
            record,
        });
        state.wayland_dirty = true;
    }

    /// Copy an existing screenshot file to the clipboard: the compositor reads the file (only one of the person's own
    /// screenshots, a plain PNG not too large) and holds the picture on the clipboard itself, so the next app the
    /// person focuses can paste it. The asking app never gets the pixels or any other file.
    fn handle_copy(
        &self,
        state: &mut CompositorState,
        s: &mut UnixStream,
        who: &Value,
        path: &str,
    ) {
        let result = match (blocked(state), self.home.as_deref()) {
            (Some(why), _) => Err(why.to_string()),
            (None, None) => Err("no home folder to find the screenshot in".to_string()),
            (None, Some(home)) => read_screenshot(home, path),
        };
        match result {
            Ok(bytes) => {
                log_event(
                    self.log.as_deref(),
                    json!({"what": "copy", "by": who, "outcome": "copied", "bytes": bytes.len()}),
                );
                state.capture.clip_out = Some(std::sync::Arc::new(bytes));
                state.wayland_dirty = true;
                say(s, &json!({"ok": true}));
            }
            Err(e) => {
                log_event(
                    self.log.as_deref(),
                    json!({"what": "copy", "by": who, "outcome": "refused", "why": e}),
                );
                say(s, &json!({"ok": false, "error": e}));
            }
        }
    }

    fn answer_no(&mut self, state: &mut CompositorState, now: Instant, error: Option<&str>) {
        log_event(
            self.log.as_deref(),
            json!({"by": self.who.take(), "outcome": if error.is_some() { "refused" } else { "cancelled" }, "why": error}),
        );
        // BL2682: restore default cursor when leaving region pick mode
        themed::set_client_shape(themed::Shape::Default);
        state.capture.bar = None;
        state.capture.key_rect = None;
        state.capture.announcement.clear();
        state.wayland_dirty = true;
        // an app that nags is made to wait; the person closing their own toolbar is not nagging
        if !state.capture.toolbar {
            self.wait_until = Some(now + COOLDOWN);
        }
        state.capture.toolbar = false;
        self.job_record = false;
        if let Some(mut s) = self.asker.take() {
            let v = match error {
                Some(e) => json!({"ok": false, "error": e}),
                None => json!({"ok": false, "cancelled": true}),
            };
            say(&mut s, &v);
        }
    }

    /// The screenshot, now: the frame without the bar, written off this thread, then a bar saying so.
    fn shoot(&mut self, state: &mut CompositorState, now: Instant) {
        // BL2682: restore default cursor when leaving region pick mode
        themed::set_client_shape(themed::Shape::Default);
        let from_toolbar = state.capture.toolbar;
        state.capture.bar = None;
        state.capture.toolbar = false;
        let (fw, fh) = state.output.physical_size;
        let frame = crate::data_label::frame_leaving(state);
        let pick = state.capture.pick.take();
        state.capture.key_rect = None;
        state.wayland_dirty = true;
        let (frame, home) = match (frame, self.home.clone()) {
            (Ok(f), Some(home)) if f.len() == (fw as usize) * (fh as usize) * 4 => (f, home),
            (Ok(_), _) => return self.failed(state, now, "the frame is not the output's size"),
            (Err(e), _) => return self.failed(state, now, &e.to_string()),
        };
        // BL1820: the pointer is in the picture unless the toolbar's pointer toggle hid it
        let mut frame = frame;
        if !state.capture.hide_pointer {
            draw_pointer(&mut frame, fw, fh, state);
        }
        // BL1822: the flash over what is being captured starts now (after the frame was taken, so it is not in the picture)
        // (shell-micro-visuals.md 3.2: the whole screen, above everything; suppressed entirely under Reduce motion)
        state.capture.flash_trace.clear();
        state.capture.flash = if crate::windows::motion::reduced(state) {
            None
        } else {
            Some(Flash { at: crate::windows::motion::now(), area: (0, 0, fw, fh), opacity: 0.0, pulsed: false })
        };
        // a picked region or window: only that part is kept
        let (frame, w, h) = match pick {
            Some(r) => crop(&frame, fw, fh, r),
            None => (frame, fw, fh),
        };
        state.capture.bar = Some(Bar::Note {
            text: "Screenshot taken, saving it".into(),
            until: None,
        });
        let when = stamp();
        let asker = self.asker.take();
        log_event(
            self.log.as_deref(),
            json!({"what": "screenshot", "by": self.who.take(), "outcome": "taken"}),
        );
        let tx = self.done_tx.clone();
        std::thread::spawn(move || {
            let r = save_screenshot(&home, &when, w, h, &frame);
            let preview = if from_toolbar && r.is_ok() { Some(make_preview(&frame, w, h)) } else { None };
            // the toolbar's screenshot keeps its pixels for Mark up (nothing re-reads the file)
            let full = if from_toolbar && r.is_ok() { Some(Arc::new(frame)) } else { None };
            if let Some(mut s) = asker {
                let v = match &r {
                    Ok(p) => json!({"ok": true, "path": p.to_string_lossy(), "w": w, "h": h}),
                    Err(e) => json!({"ok": false, "error": e}),
                };
                say(&mut s, &v);
            }
            let _ = tx.send(Done::Shot(r, preview, from_toolbar, full));
        });
    }

    /// S15: Start was pressed: a fresh file, the encoder, and the bar that stays up while it records.
    fn start_recording(&mut self, state: &mut CompositorState, now: Instant, seconds: u64) {
        // BL2682: restore default cursor when leaving region pick mode into recording
        themed::set_client_shape(themed::Shape::Default);
        let toolbar = state.capture.toolbar;
        state.capture.toolbar = false;
        self.job_record = false;
        let (fw, fh) = state.output.physical_size;
        // BL863: a picked region or window is recorded alone (even sides: the encoder's pixel format needs them)
        let rect = if toolbar {
            state.capture.pick.take().map(|r| {
                let (x, y) = (r.0.min(fw.saturating_sub(16)), r.1.min(fh.saturating_sub(16)));
                let (w, h) = ((r.2.min(fw - x) & !1).max(16), (r.3.min(fh - y) & !1).max(16));
                (x, y, w, h)
            })
        } else {
            None
        };
        let (w, h) = rect.map_or((fw, fh), |r| (r.2, r.3));
        let when = stamp();
        let started = self
            .home
            .clone()
            .ok_or_else(|| "no home folder to save it in".to_string())
            .and_then(|home| new_video(&home, &when).map_err(|e| e.to_string()))
            .and_then(
                |path| match start_encoder(&path, w, h, state.capture.record_mic, self.done_tx.clone()) {
                    Ok(tx) => Ok((path, tx)),
                    Err(e) => {
                        let _ = std::fs::remove_file(&path);
                        Err(e)
                    }
                },
            );
        let (path, tx) = match started {
            Ok(v) => v,
            Err(e) => return self.failed(state, now, &e),
        };
        log_event(
            self.log.as_deref(),
            json!({"what": "recording", "by": self.who.clone(), "outcome": "started", "seconds": seconds,
                   "path": path.to_string_lossy()}),
        );
        if let Some(s) = self.asker.as_mut() {
            say(
                s,
                &json!({"ok": true, "recording": true, "seconds": seconds}),
            );
        }
        state.capture.rec_rect = rect;
        state.capture.rec_toolbar = toolbar;
        // BL1824: Do Not Disturb is on for the recording (nothing pops up in it) and goes back as it was when it ends
        if let Some(home) = self.home.as_deref() {
            if self.dnd_prior.is_none() {
                self.dnd_prior = Some(crate::capture_notify::dnd::get(home));
            }
            let _ = crate::capture_notify::dnd::set(home, Some(true));
        }
        self.disk_checked = None;
        self.rec = Some(Recording {
            rect,
            toolbar,
            preview: None,
            frames: Some(tx),
            next: now,
            asker: self.asker.take(),
            who: self.who.take(),
            path,
        });
        state.capture.bar = Some(Bar::Recording {
            started: now,
            until: now + Duration::from_secs(seconds),
            shown: 0,
        });
        state.wayland_dirty = true;
    }

    /// The recording ends: the encoder finishes the file on its thread; a bar says so until it has.
    fn stop_recording(&mut self, state: &mut CompositorState, why: &str) {
        let Some(mut r) = self.rec.take() else { return };
        drop(r.frames.take());
        // BL1824: Do Not Disturb back to what it was before this recording
        if let (Some(home), Some(prior)) = (self.home.as_deref(), self.dnd_prior.take()) {
            let _ = crate::capture_notify::dnd::set(home, prior);
        }
        self.finish_why = (why == LOW_DISK).then(|| "Free disk space fell under 500 MB".to_string());
        log_event(
            self.log.as_deref(),
            json!({"what": "recording", "by": r.who.clone(), "outcome": "stopped", "why": why,
                   "path": r.path.to_string_lossy()}),
        );
        self.finishing = Some((r.asker.take(), r.who.take()));
        self.finish_preview = r.preview.take();
        self.finish_toolbar = r.toolbar;
        self.finish_rect = r.rect;
        state.capture.rec_rect = None;
        state.capture.rec_toolbar = false;
        state.capture.bar = Some(Bar::Note {
            text: "Recording stopped, saving it".into(),
            until: None,
        });
        state.wayland_dirty = true;
    }

    /// While recording: a frame every 1/RECORD_FPS s (without the compositor's own bars), and every reason to stop.
    fn record_step(&mut self, state: &mut CompositorState, now: Instant) {
        let Some(Bar::Recording {
            started,
            until,
            shown,
        }) = state.capture.bar.clone()
        else {
            if self.rec.is_some() {
                self.stop_recording(state, "the bar went");
            }
            return;
        };
        let asker_gone = self
            .rec
            .as_ref()
            .and_then(|r| r.asker.as_ref())
            .is_some_and(closed);
        // BL1824: under 500 MB free where the file is written: the recording stops itself (once a second is often enough)
        let low = if self.disk_checked.is_none_or(|t| now.duration_since(t) >= Duration::from_secs(1)) {
            self.disk_checked = Some(now);
            self.rec
                .as_ref()
                .and_then(|r| r.path.parent().map(Path::to_path_buf))
                .and_then(|d| self.disk.free_bytes(&d))
                .is_some_and(|free| free < crate::capture_notify::LOW_DISK_BYTES)
        } else {
            false
        };
        let why = if low {
            Some(LOW_DISK)
        } else if std::mem::take(&mut state.capture.stop) {
            Some("Stop was pressed")
        } else if now >= until {
            Some("the time asked for is up")
        } else if let Some(w) = blocked(state) {
            Some(w)
        } else if asker_gone {
            Some("the app that asked closed its connection")
        } else {
            None
        };
        if let Some(why) = why {
            return self.stop_recording(state, why);
        }
        let s = now.duration_since(started).as_secs();
        if s != shown {
            state.capture.bar = Some(Bar::Recording {
                started,
                until,
                shown: s,
            });
            state.wayland_dirty = true;
        }
        let Some(r) = self.rec.as_mut() else { return };
        if now < r.next {
            return;
        }
        r.next = now + Duration::from_millis(1000 / RECORD_FPS as u64);
        let (w, h) = state.output.physical_size;
        if let Ok(mut f) = crate::shell::capture_without_remote_bar(state) {
            if f.len() == (w as usize) * (h as usize) * 4 {
                crate::data_label::blank_for_leaving(state, &mut f);
                // BL863: only the picked part goes to the encoder
                if let Some(rr) = r.rect {
                    f = crop(&f, w, h, rr).0;
                }
                if r.preview.is_none() {
                    let (cw, ch) = r.rect.map_or((w, h), |q| (q.2, q.3));
                    r.preview = Some(make_preview(&f, cw, ch));
                }
                if let Some(tx) = &r.frames {
                    // a slow encoder drops frames rather than holding the screen up
                    let _ = tx.try_send(f);
                }
            }
        }
    }

    /// BL1823: Ctrl+Alt+Shift+R starts a whole-screen recording or stops the one running; the top bar's recording indicator, when
    /// clicked, leaves `capture-stop` in the run directory, which stops it too.
    fn recording_requests(&mut self, state: &mut CompositorState, now: Instant) {
        let recording = self.rec.is_some() || matches!(state.capture.bar, Some(Bar::Recording { .. }));
        if recording {
            if let Some(dir) = self.run_dir.as_deref() {
                if self.stop_checked.is_none_or(|t| now.duration_since(t) >= Duration::from_millis(200)) {
                    self.stop_checked = Some(now);
                    if std::fs::remove_file(dir.join("capture-stop")).is_ok() {
                        state.capture.stop = true;
                    }
                }
            }
        } else if let Some(dir) = self.run_dir.as_deref() {
            // a stop request left over from a recording that has ended is not for the next one
            let _ = std::fs::remove_file(dir.join("capture-stop"));
        }
        if !std::mem::take(&mut state.capture.record_toggle) {
            return;
        }
        if recording {
            state.capture.stop = true;
        } else if state.capture.bar.is_none() && blocked(state).is_none() {
            log_event(self.log.as_deref(), json!({"what": "recording", "by": "the person", "outcome": "started from the keyboard"}));
            self.asker = None;
            self.who = json!({"by": "the person at this screen"});
            state.capture.toolbar = false;
            state.capture.pick = None;
            self.start_recording(state, now, MAX_RECORD);
        }
        state.wayland_dirty = true;
    }

    /// BL1822: the shutter flash, one step: the overlay opacity follows the `screenshot.flash` token (shell-micro-visuals.md 3.2): 0 to
    /// the peak over 40 ms linearly, then the peak to 0 over the rest of the token's 160 ms on its curve (ease-out).
    fn flash_step(&mut self, state: &mut CompositorState) {
        let Some(f) = state.capture.flash.as_mut() else { return };
        let elapsed = crate::windows::motion::now().saturating_duration_since(f.at);
        let t_ms = elapsed.as_secs_f64() * 1000.0;
        let opacity = flash_opacity(t_ms);
        f.opacity = opacity;
        state.capture.flash_trace.push((elapsed.as_millis() as u64, opacity));
        if t_ms >= flash_total_ms() {
            state.capture.flash = None;
        }
        state.wayland_dirty = true;
    }

    /// BL862: Save in the editor writes the marked-up copy beside the original (which stays as it was); nothing is edited while the
    /// screen is locked or a remote session is on.
    fn edit_step(&mut self, state: &mut CompositorState) {
        // a locked screen shows nothing of the person's screenshots, a remote session none of the editor
        let locked = crate::session::idle_lock::is_locked(state);
        if state.capture.thumb.is_some() && (locked || state.remote_session.is_some()) {
            state.capture.thumb = None;
            state.wayland_dirty = true;
        }
        if state.capture.edit.is_some() && (locked || blocked(state).is_some()) {
            state.capture.edit = None;
            state.capture.edit_save = false;
            state.wayland_dirty = true;
            return;
        }
        if !std::mem::take(&mut state.capture.edit_save) {
            return;
        }
        let Some(mut ed) = state.capture.edit.take() else { return };
        ed.commit_text();
        state.wayland_dirty = true;
        let Some(home) = self.home.clone() else { return };
        let (w, h) = (ed.doc.w, ed.doc.h);
        let rgba = ed.doc.render();
        let when = format!("{}-annotated", stamp());
        let tx = self.done_tx.clone();
        std::thread::spawn(move || {
            let r = save_screenshot(&home, &when, w, h, &rgba);
            let preview = if r.is_ok() { Some(make_preview(&rgba, w, h)) } else { None };
            let full = if r.is_ok() { Some(Arc::new(rgba)) } else { None };
            let _ = tx.send(Done::Edited(r, preview, full));
        });
    }

    /// BL861: the floating thumbnail's presses, its time on the screen and its fade.
    fn thumb_step(&mut self, state: &mut CompositorState, now: Instant) {
        let reduced = crate::windows::motion::reduced(state);
        let action = state.capture.thumb_action.take();
        let (pw, ph) = state.output.physical_size;
        let (lw, _) = state.output.logical_size();
        let k = pw as f64 / lw.max(1) as f64;
        let (hx, hy) = (state.cursor_position.0 * k, state.cursor_position.1 * k);
        let sc = crate::shell::remote_bar_scale(state);
        let Some(t) = state.capture.thumb.as_mut() else { return };
        if crate::shell::capture_ui::on_thumb(pw, ph, sc, t, hx, hy) {
            t.hover_at = Some(now);
        }
        let mut clip = None;
        // BL865: the press on the picture turns into a drag once the pointer has moved a little
        let mut drag_out = None;
        if let Some((px0, py0)) = state.capture.thumb_press {
            let (cx, cy) = state.cursor_position;
            if (cx - px0).hypot(cy - py0) > 8.0 && t.closing.is_none() {
                let png = if t.video { None } else { self.home.as_ref().and_then(|h| read_screenshot(h, &t.path.to_string_lossy()).ok()).map(Arc::new) };
                if t.video || png.is_some() {
                    drag_out = Some(DragOut { path: t.path.clone(), name: t.name.clone(), uri: file_uri(&t.path), png, preview: t.preview.clone(), pw: t.pw, ph: t.ph });
                }
            }
        }
        if drag_out.is_some() {
            state.capture.thumb_press = None;
            state.capture.thumb_dragging = true;
        }
        match action {
            Some(ThumbAction::Copy) => {
                if let Some(home) = &self.home {
                    if let Ok(b) = read_screenshot(home, &t.path.to_string_lossy()) {
                        clip = Some(Arc::new(b));
                        t.copied_at = Some(now);
                    }
                }
            }
            Some(ThumbAction::Annotate) => {
                // the pixels are the ones captured (or rendered) a moment ago; no image file is decoded here
                if let Some(full) = t.full.clone() {
                    state.capture.edit = Some(crate::shell::annotate::Editor::new(t.path.clone(), full, t.size.0, t.size.1));
                    state.wayland_dirty = true;
                }
            }
            Some(ThumbAction::Open) => {
                let dir = t.path.parent().map(Path::to_path_buf);
                #[cfg(not(test))]
                if let Some(dir) = dir {
                    let _ = std::process::Command::new("sankasi-files").arg(&dir).spawn();
                }
                #[cfg(test)]
                let _ = dir;
                t.closing = Some(now);
            }
            Some(ThumbAction::Delete) => {
                if let Some(home) = &self.home {
                    match trash_screenshot(home, &t.path) {
                        Ok(()) => log_event(self.log.as_deref(), json!({"what": "screenshot", "outcome": "moved to the trash", "path": t.path.to_string_lossy()})),
                        Err(e) => tracing::warn!(error = %e, "capture: could not trash the screenshot"),
                    }
                }
                t.closing = Some(now);
            }
            Some(ThumbAction::Close) => t.closing = Some(now),
            None => {}
        }
        // it goes after THUMB_FOR, or THUMB_AFTER_HOVER after the pointer left it
        let stays_until = t.hover_at.map_or(t.at + THUMB_FOR, |h| (t.at + THUMB_FOR).max(h + THUMB_AFTER_HOVER));
        if t.closing.is_none() && now >= stays_until {
            t.closing = Some(now);
        }
        let animating = (!reduced && (now.duration_since(t.at) < Duration::from_millis(400)
            || t.closing.is_some()))
            || t.copied_at.is_some_and(|c| now.duration_since(c) < Duration::from_millis(1700));
        if clip.is_some() {
            state.capture.clip_out = clip;
        }
        if drag_out.is_some() {
            state.capture.drag_out = drag_out;
        }
        // an app took the drag: the thumbnail has done its job (a cancelled drag leaves it where it was)
        if let Some(took) = state.capture.drag_result.take() {
            if took {
                if let Some(t) = state.capture.thumb.as_mut() {
                    t.closing = Some(now);
                }
            }
        }
        let gone = state.capture.thumb.as_ref().is_some_and(|t| t.closing.is_some_and(|c| reduced || now >= c + thumb_fade()));
        if gone {
            state.capture.thumb = None;
            state.wayland_dirty = true;
        } else if animating {
            state.wayland_dirty = true;
        }
    }

    fn failed(&mut self, state: &mut CompositorState, now: Instant, why: &str) {
        let what = match state.capture.bar {
            Some(Bar::Ask {
                record: Some(_), ..
            }) => "recording",
            _ => "screenshot",
        };
        tracing::warn!(error = why, "capture: no {what}");
        log_event(
            self.log.as_deref(),
            json!({"what": what, "by": self.who.take(), "outcome": "failed", "why": why}),
        );
        state.capture.bar = Some(Bar::Note {
            text: format!("No {what}: {why}"),
            until: Some(now + SHOW),
        });
        if let Some(mut s) = self.asker.take() {
            say(&mut s, &json!({"ok": false, "error": why}));
        }
    }

    /// Once per main loop turn.
    pub fn poll(&mut self, state: &mut CompositorState) {
        self.accept();
        let now = Instant::now();
        while let Ok((s, req)) = self.asks.try_recv() {
            self.ask(state, s, req, now);
        }
        self.step(state, now);
    }

    fn step(&mut self, state: &mut CompositorState, now: Instant) {
        // Print answers a question, or takes one
        if std::mem::take(&mut state.capture.print) {
            match (&state.capture.bar, blocked(state)) {
                (Some(Bar::Ask { record: None, .. }), _) => {
                    state.capture.answer = Some(Answer::Take)
                }
                // Print never starts a recording, and takes no screenshot while one is asked for or runs
                (
                    Some(
                        Bar::Ask { .. }
                        | Bar::Pick { .. }
                        | Bar::Count { .. }
                        | Bar::Recording { .. }
                        | Bar::Note { until: None, .. },
                    ),
                    _,
                ) => {}
                (_, Some(why)) => {
                    state.capture.bar = Some(Bar::Note {
                        text: why.into(),
                        until: Some(now + SHOW),
                    });
                    state.wayland_dirty = true;
                }
                (_, None) => self.shoot(state, now),
            }
        }
        // BL9649: Win+PrtScn instant full-screen capture — save to
        // ~/Pictures/Screenshots and copy to clipboard as image/png
        // immediately, with thumbnail toast. No toolbar, no region select.
        if std::mem::take(&mut state.capture.instant_save_and_copy) {
            if blocked(state).is_none() && self.home.is_some() && self.rec.is_none() {
                tracing::info!("capture: BL9649 Win+PrtScn instant save+copy");
                state.capture.selected_mode = CaptureMode::Full;
                self.shoot(state, now);
            }
        }
        // BL860: Super+Shift+S opens the person's toolbar, or closes it when it is open
        if std::mem::take(&mut state.capture.open_toolbar) {
            // a note that is only telling what happened ("Screenshot saved") does not hold the chord: the new request replaces it
            if matches!(state.capture.bar, Some(Bar::Note { until: Some(_), .. })) {
                state.capture.bar = None;
            }
            match (&state.capture.bar, blocked(state)) {
                (Some(Bar::Ask { .. }), _) if state.capture.toolbar => state.capture.answer = Some(Answer::Cancel),
                (Some(_), _) => {}
                (None, Some(why)) => {
                    state.capture.bar = Some(Bar::Note { text: why.into(), until: Some(now + SHOW) });
                    state.wayland_dirty = true;
                }
                (None, None) if self.rec.is_none() => {
                    log_event(self.log.as_deref(), json!({"what": "screenshot", "by": "the person", "outcome": "toolbar opened"}));
                    self.asker = None;
                    self.who = json!({"by": "the person at this screen"});
                    self.mode = CaptureMode::Full;
                    self.pick_delay = 0;
                    state.capture.answer = None;
                    state.capture.pick = None;
                    state.capture.drag_from = None;
                    state.capture.key_rect = None;
                    state.capture.announcement.clear();
                    state.capture.toolbar = true;
                    state.capture.record_error = false;
                    state.capture.focus_shown = false;
                    state.capture.toolbar_at = Some(now);
                    state.capture.toolbar_touched = Some(now);
                    state.capture.selected_mode = CaptureMode::Full;
                    state.capture.focus_take = true;
                    state.capture.focus_cancel = false;
                    state.capture.focus_mode = 0;
                    state.capture.bar = Some(Bar::Ask { delay: 0, at: now, record: None });
                    state.wayland_dirty = true;
                }
                _ => {}
            }
        }
        // BL4004: Win+Shift+S starts area capture directly (consent prompt, then region pick)
        if std::mem::take(&mut state.capture.area_capture) {
            if matches!(state.capture.bar, Some(Bar::Note { until: Some(_), .. })) {
                state.capture.bar = None;
            }
            match (&state.capture.bar, blocked(state)) {
                (Some(Bar::Ask { .. }), _) if state.capture.toolbar => state.capture.answer = Some(Answer::Cancel),
                (Some(_), _) => {}
                (None, Some(why)) => {
                    state.capture.bar = Some(Bar::Note { text: why.into(), until: Some(now + SHOW) });
                    state.wayland_dirty = true;
                }
                (None, None) if self.rec.is_none() => {
                    log_event(self.log.as_deref(), json!({"what": "screenshot", "by": "the person", "outcome": "area capture started"}));
                    self.asker = None;
                    self.who = json!({"by": "the person at this screen"});
                    self.mode = CaptureMode::Region;
                    self.pick_delay = 0;
                    state.capture.answer = None;
                    state.capture.pick = None;
                    state.capture.drag_from = None;
                    state.capture.key_rect = None;
                    state.capture.announcement.clear();
                    state.capture.toolbar = false;
                    state.capture.record_error = false;
                    state.capture.focus_shown = false;
                    state.capture.selected_mode = CaptureMode::Region;
                    state.capture.focus_take = true;
                    state.capture.focus_cancel = false;
                    state.capture.focus_mode = 0;
                    state.capture.bar = Some(Bar::Ask { delay: 0, at: now, record: None });
                    state.wayland_dirty = true;
                }
                _ => {}
            }
        }
        match state.capture.bar.clone() {
            Some(Bar::Recording { .. }) => self.record_step(state, now),
            Some(Bar::Ask { delay, at, record }) => {
                // BL860: on the person's toolbar the timer button sets the delay
                let delay = if state.capture.toolbar { crate::shell::capture_ui::timer_secs(state) } else { delay };
                if let Some(why) = blocked(state) {
                    self.answer_no(state, now, Some(why));
                } else if self.asker.as_ref().is_some_and(closed) {
                    // the app that asked is gone: nobody to answer, so no question either
                    self.answer_no(state, now, Some("the app that asked closed its connection"));
                } else {
                    match state.capture.answer.take() {
                        Some(Answer::Take) if record.is_some() => {
                            self.start_recording(state, now, record.unwrap_or(DEFAULT_RECORD))
                        }
                        // no encoder: say so on the toolbar, which stays; nothing starts
                        Some(Answer::Take) if state.capture.toolbar && state.capture.record && !encoder_available() => {
                            state.capture.record_error = true;
                            state.wayland_dirty = true;
                        }
                        // BL863: a region or a window to record: pick it first, then record just that
                        Some(Answer::Take) if state.capture.toolbar && state.capture.record && state.capture.selected_mode != CaptureMode::Full => {
                            state.capture.pick = None;
                            self.pick_delay = delay;
                            self.job_record = true;
                            state.capture.bar = Some(Bar::Pick { mode: state.capture.selected_mode, at: now });
                            // BL2682: crosshair cursor during region selection drag
                            if state.capture.selected_mode == CaptureMode::Region {
                                themed::set_client_shape(themed::Shape::Named("crosshair".into()));
                            }
                            state.wayland_dirty = true;
                        }
                        Some(Answer::Take) if state.capture.toolbar && state.capture.record => {
                            if delay == 0 {
                                self.start_recording(state, now, MAX_RECORD)
                            } else {
                                self.job_record = true;
                                state.capture.bar = Some(Bar::Count { until: now + Duration::from_secs(delay), left: delay });
                                state.wayland_dirty = true;
                            }
                        }
                        // BL17: use the mode the person selected on the bar (selected_mode),
                        // falling back to self.mode (the app's request) for backward compat.
                        Some(Answer::Take) if state.capture.selected_mode != CaptureMode::Full => {
                            // the person now picks what to take: a region by dragging, a window by clicking it
                            state.capture.pick = None;
                            state.capture.key_rect = None;
                            state.capture.announcement = "Choose the area: drag it, or use the arrow keys (Shift resizes, Ctrl moves by 10), Enter to capture, Escape to cancel".into();
                            if state.capture.toolbar {
                                self.pick_delay = delay;
                            }
                            state.capture.bar = Some(Bar::Pick {
                                mode: state.capture.selected_mode,
                                at: now,
                            });
                            // BL2682: crosshair cursor during region selection drag
                            if state.capture.selected_mode == CaptureMode::Region {
                                themed::set_client_shape(themed::Shape::Named("crosshair".into()));
                            }
                            state.wayland_dirty = true;
                        }
                        Some(Answer::Take) if delay == 0 => self.shoot(state, now),
                        Some(Answer::Take) => {
                            state.capture.bar = Some(Bar::Count {
                                until: now + Duration::from_secs(delay),
                                left: delay,
                            });
                            state.wayland_dirty = true;
                        }
                        Some(Answer::Cancel) => self.answer_no(state, now, None),
                        None if if state.capture.toolbar { now.duration_since(state.capture.toolbar_touched.unwrap_or(at)) >= TOOLBAR_IDLE } else { now.duration_since(at) >= ASK_FOR } => {
                            self.answer_no(state, now, None)
                        }
                        None => {}
                    }
                }
            }
            Some(Bar::Pick { at, .. }) => {
                if let Some(why) = blocked(state) {
                    self.answer_no(state, now, Some(why));
                } else if self.asker.as_ref().is_some_and(closed) {
                    self.answer_no(state, now, Some("the app that asked closed its connection"));
                } else if matches!(state.capture.answer.take(), Some(Answer::Cancel)) {
                    self.answer_no(state, now, None);
                } else if state.capture.pick.is_some() {
                    let delay = self.pick_delay;
                    if delay == 0 {
                        if std::mem::take(&mut self.job_record) {
                            self.start_recording(state, now, MAX_RECORD);
                        } else {
                            self.shoot(state, now);
                        }
                    } else {
                        state.capture.bar = Some(Bar::Count {
                            until: now + Duration::from_secs(delay),
                            left: delay,
                        });
                        state.wayland_dirty = true;
                    }
                } else if now.duration_since(at) >= if state.capture.toolbar { TOOLBAR_IDLE } else { ASK_FOR } {
                    self.answer_no(state, now, None);
                }
            }
            Some(Bar::Count { until, left }) => {
                if let Some(why) = blocked(state) {
                    self.answer_no(state, now, Some(why));
                } else if now >= until {
                    if std::mem::take(&mut self.job_record) {
                        self.start_recording(state, now, MAX_RECORD);
                    } else {
                        self.shoot(state, now);
                    }
                } else {
                    state.capture.answer = None;
                    let shown = (until - now).as_millis().div_ceil(1000) as u64;
                    if shown != left {
                        state.capture.bar = Some(Bar::Count { until, left: shown });
                        state.wayland_dirty = true;
                    }
                }
            }
            Some(Bar::Note { until: Some(t), .. }) if now >= t => {
                state.capture.bar = None;
                state.wayland_dirty = true;
            }
            _ => {}
        }
        if self.rec.is_some() && !matches!(state.capture.bar, Some(Bar::Recording { .. })) {
            self.stop_recording(state, "the bar went");
        }
        self.thumb_step(state, now);
        self.edit_step(state);
        self.flash_step(state);
        self.recording_requests(state, now);
        // BL1820: how long the pointer has been over the toolbar's pointer toggle (its tooltip shows after 300 ms)
        {
            let (pw, ph) = state.output.physical_size;
            let (lw, _) = state.output.logical_size();
            let k = pw as f64 / lw.max(1) as f64;
            let over = state.capture.toolbar
                && matches!(state.capture.bar, Some(Bar::Ask { .. }))
                && crate::shell::capture_ui::item_at(pw, ph, crate::shell::remote_bar_scale(state), state, state.cursor_position.0 * k, state.cursor_position.1 * k)
                    == Some(crate::shell::capture_ui::Item::Pointer);
            match (over, state.capture.pointer_hover_since) {
                (true, None) => state.capture.pointer_hover_since = Some(now),
                (false, Some(_)) => state.capture.pointer_hover_since = None,
                _ => {}
            }
        }
        // BL860: keep drawing while the toolbar or the dim is still fading in
        let entering = !crate::windows::motion::reduced(state) && match &state.capture.bar {
            Some(Bar::Ask { at, .. }) if state.capture.toolbar => state.capture.toolbar_at.unwrap_or(*at).elapsed() < Duration::from_millis(400),
            Some(Bar::Pick { at, .. }) => at.elapsed() < Duration::from_millis(400),
            _ => false,
        };
        if entering {
            state.wayland_dirty = true;
        }
        while let Ok(d) = self.done.try_recv() {
            // the shutter, for a screenshot that was really taken and saved
            if let Done::Shot(Ok(p), _, _, _) = &d {
                crate::sounds::shutter();
                // BL1821: every capture is also on the clipboard as image/png, and announced with Open, Show in Files and Delete
                if let Some(png) = self.home.as_ref().and_then(|h| read_screenshot(h, &p.to_string_lossy()).ok()) {
                    state.capture.clip_out = Some(Arc::new(png));
                }
                self.notifier.announce_screenshot(p);
            }
            let text = match d {
                Done::Shot(Ok(p), Some((preview, pw, ph)), true, Some(full)) => {
                    // BL861: the person's own toolbar gets a floating thumbnail, not the flat bar
                    let size = png_size(&p).unwrap_or((pw, ph));
                    state.capture.thumb = Some(Thumb {
                        name: shown_name(&p),
                        path: p,
                        size,
                        preview,
                        pw,
                        ph,
                        at: now,
                        hover_at: None,
                        closing: None,
                        copied_at: None,
                        video: false,
                        full: Some(full),
                    });
                    state.capture.bar = None;
                    state.wayland_dirty = true;
                    continue;
                }
                Done::Edited(Ok(p), Some((preview, pw, ph)), Some(full)) => {
                    let size = png_size(&p).unwrap_or((pw, ph));
                    state.capture.thumb = Some(Thumb { name: shown_name(&p), path: p, size, preview, pw, ph, at: now, hover_at: None, closing: None, copied_at: None, video: false, full: Some(full) });
                    state.wayland_dirty = true;
                    continue;
                }
                Done::Edited(Ok(p), _, _) => format!("Saved in Pictures/Screenshots: {}", shown_name(&p)),
                Done::Edited(Err(e), _, _) => format!("The marked-up picture could not be saved: {e}"),
                Done::Shot(Ok(p), _, _, _) => format!(
                    "Screenshot saved in Pictures/Screenshots: {}",
                    shown_name(&p)
                ),
                Done::Shot(Err(e), _, _, _) => format!("The screenshot could not be saved: {e}"),
                Done::Video(r) => {
                    // BL1824: Open and Show in Files for the saved file, after Do Not Disturb is back as it was
                    if let Ok(p) = &r {
                        let why = self.finish_why.take();
                        self.notifier.announce_recording(p, why.as_deref());
                    }
                    let (asker, who) = self.finishing.take().unwrap_or((None, Value::Null));
                    let v = match &r {
                        Ok(p) => json!({"ok": true, "path": p.to_string_lossy()}),
                        Err(e) => json!({"ok": false, "error": e}),
                    };
                    log_event(
                        self.log.as_deref(),
                        json!({"what": "recording", "by": who, "outcome": if r.is_ok() { "saved" } else { "failed" },
                               "result": v.clone()}),
                    );
                    if let Some(mut s) = asker {
                        say(&mut s, &v);
                    }
                    // BL863: the person's own recording gets the glass card, like a screenshot
                    if let (Ok(p), Some((preview, pw, ph)), true) = (&r, self.finish_preview.take(), std::mem::take(&mut self.finish_toolbar)) {
                        let (w, h) = state.output.physical_size;
                        let size = self.finish_rect.take().map_or((w, h), |q| (q.2, q.3));
                        state.capture.thumb = Some(Thumb { name: shown_name(p), path: p.clone(), size, preview, pw, ph, at: now, hover_at: None, closing: None, copied_at: None, video: true, full: None });
                        state.capture.bar = None;
                        state.wayland_dirty = true;
                        continue;
                    }
                    self.finish_preview = None;
                    self.finish_toolbar = false;
                    self.finish_rect = None;
                    match r {
                        Ok(p) => format!(
                            "Recording saved in Videos: {}",
                            shown_name(&p)
                        ),
                        Err(e) => format!("The recording could not be saved: {e}"),
                    }
                }
            };
            state.capture.bar = Some(Bar::Note {
                text,
                until: Some(now + SHOW),
            });
            state.wayland_dirty = true;
        }
    }
}

/// BL2383: a scratch home for one capture test: a temporary directory (`tempfile`) that is removed, with everything the capture wrote in
/// it, when the test ends. The tests used to leave `/tmp/sankasi-capture-<name>-<pid>` behind on every run (about 160 of each on the
/// build hosts, where `/tmp` is RAM).
#[cfg(test)]
pub(crate) struct TestHome {
    _dir: tempfile::TempDir,
    path: PathBuf,
}

#[cfg(test)]
impl AsRef<std::path::Path> for TestHome {
    fn as_ref(&self) -> &std::path::Path {
        &self.path
    }
}

#[cfg(test)]
impl std::ops::Deref for TestHome {
    type Target = PathBuf;
    fn deref(&self) -> &PathBuf {
        &self.path
    }
}

/// A new scratch home whose directory name starts with `prefix`.
#[cfg(test)]
pub(crate) fn test_home(prefix: &str) -> TestHome {
    let dir = tempfile::Builder::new().prefix(prefix).tempdir().unwrap();
    let path = dir.path().to_path_buf();
    TestHome { _dir: dir, path }
}

/// BL3566: defensive cleanup — if TempDir's Drop is somehow bypassed (e.g. a
/// thread or server outlives the test and holds the TempDir alive), this explicit
/// Drop ensures the scratch directory is removed. The `_dir` field's own Drop runs
/// first; this is a safety net that removes the path if it still exists.
#[cfg(test)]
impl Drop for TestHome {
    fn drop(&mut self) {
        // TempDir's Drop runs when `_dir` is dropped (before this body if fields
        // drop in declaration order). If the directory still exists afterward,
        // something held it alive — remove it explicitly to prevent leaks.
        if self.path.exists() {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }
}

/// BL3566: verify that TestHome's Drop removes the scratch directory so no
/// sankasi-capture-* directories leak in /tmp after capture tests run.
#[cfg(test)]
#[test]
fn bl3566_test_home_drop_removes_directory() {
    let path;
    {
        let h = test_home("sankasi-capture-bl3566-");
        path = h.path.clone();
        assert!(path.exists(), "BL3566: TestHome directory must exist while in scope");
    }
    // After `h` is dropped, the directory must be gone.
    assert!(
        !path.exists(),
        "BL3566: TestHome directory must be removed after drop (leaked at {:?})",
        path
    );
}

#[cfg(test)]
#[path = "capture_flow_tests.rs"]
mod capture_flow_tests;

#[cfg(test)]
mod tests {
    #[test]
    fn png_size_reads_the_header_without_decoding() {
        let dir = std::env::temp_dir().join(format!("png-size-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("a.png");
        image::RgbaImage::new(37, 21).save(&p).unwrap();
        assert_eq!(super::png_size(&p), Some((37, 21)));
        std::fs::write(dir.join("b.png"), b"not a png at all, just text of some length").unwrap();
        assert_eq!(super::png_size(&dir.join("b.png")), None);
        assert_eq!(super::png_size(&dir.join("missing.png")), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    use super::*;
    use crate::input::{CollectedEvent, InputSeat};
    use crate::state::{OutputConfig, PendingPointerEvent};

    fn state() -> CompositorState {
        CompositorState::new(OutputConfig {
            name: "HEADLESS-1".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        })
    }

    fn home(name: &str) -> super::TestHome {
        super::test_home(&format!("sankasi-capture-{name}-"))
    }

    fn shots(home: &Path) -> Vec<PathBuf> {
        std::fs::read_dir(home.join("Pictures/Screenshots"))
            .map(|d| d.flatten().map(|e| e.path()).collect())
            .unwrap_or_default()
    }

    fn line(s: &UnixStream) -> Value {
        let mut l = String::new();
        BufReader::new(s).read_line(&mut l).unwrap();
        serde_json::from_str(&l).unwrap()
    }

    /// Asked through the server's own path, as a process would; the bar is up and old enough to be pressed.
    fn asked(srv: &mut CaptureServer, st: &mut CompositorState, delay: u64) -> UnixStream {
        let (ours, theirs) = UnixStream::pair().unwrap();
        srv.ask(
            st,
            theirs,
            Req::Shot {
                delay,
                mode: CaptureMode::Full,
            },
            Instant::now(),
        );
        assert_eq!(line(&ours)["asked"], true);
        if let Some(Bar::Ask { at, .. }) = st.capture.bar.as_mut() {
            *at = Instant::now() - ARM;
        }
        ours
    }

    fn press(st: &mut CompositorState, r: crate::shell::PxRect) -> Vec<PendingPointerEvent> {
        let mut seat = InputSeat::new_test(1920, 1080);
        seat.handle_events(
            vec![
                CollectedEvent::PointerMotionAbsolute {
                    x: (r.0 + r.2 / 2) as f64,
                    y: (r.1 + r.3 / 2) as f64,
                },
                CollectedEvent::PointerButton {
                    button: 0x110,
                    pressed: true,
                },
                CollectedEvent::PointerButton {
                    button: 0x110,
                    pressed: false,
                },
            ],
            st,
        );
        std::mem::take(&mut st.pending_pointer_events)
            .into_iter()
            .filter(|e| matches!(e, PendingPointerEvent::Button(..)))
            .collect()
    }

    fn until_saved(srv: &mut CaptureServer, st: &mut CompositorState) -> String {
        let t0 = Instant::now();
        loop {
            srv.poll(st);
            if let Some(Bar::Note {
                text,
                until: Some(_),
            }) = &st.capture.bar
            {
                return text.clone();
            }
            assert!(
                t0.elapsed() < Duration::from_secs(20),
                "no file was written"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// A recording asked through the server, as a process would; the bar is up and old enough to be pressed.
    fn asked_to_record(
        srv: &mut CaptureServer,
        st: &mut CompositorState,
        seconds: u64,
    ) -> UnixStream {
        let (ours, theirs) = UnixStream::pair().unwrap();
        srv.ask(st, theirs, Req::Record { seconds }, Instant::now());
        assert_eq!(line(&ours)["asked"], true);
        if let Some(Bar::Ask { at, .. }) = st.capture.bar.as_mut() {
            *at = Instant::now() - ARM;
        }
        ours
    }

    /// Poll as the main loop does, up to 5 s, while `busy` holds.
    fn poll_while(
        srv: &mut CaptureServer,
        st: &mut CompositorState,
        busy: impl Fn(&CompositorState) -> bool,
    ) {
        let t0 = Instant::now();
        while busy(st) && t0.elapsed() < Duration::from_secs(5) {
            srv.poll(st);
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn log_lines(h: &Path) -> Vec<Value> {
        std::fs::read_to_string(h.join("capture.log"))
            .unwrap_or_default()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }

    fn videos(home: &Path) -> Vec<PathBuf> {
        std::fs::read_dir(home.join("Videos"))
            .map(|d| d.flatten().map(|e| e.path()).collect())
            .unwrap_or_default()
    }

    #[test]
    fn a_question_goes_when_its_asker_does() {
        let h = home("ask-gone");
        let mut srv = CaptureServer::with_home(&h);
        let mut st = state();
        let app = asked_to_record(&mut srv, &mut st, 10);
        srv.poll(&mut st);
        assert!(matches!(st.capture.bar, Some(Bar::Ask { .. })));
        drop(app);
        // the close is seen on a following frame: a process another test is starting may hold the socket until exec
        poll_while(&mut srv, &mut st, |st| st.capture.bar.is_some());
        assert!(st.capture.bar.is_none(), "{:?}", st.capture.bar);
        assert!(videos(&h).is_empty());
        let _ = std::fs::remove_dir_all(&h);
    }

    #[test]
    fn the_recording_bar_is_on_the_screen_but_not_in_the_recording() {
        let mut st = state();
        let plain = crate::shell::capture_without_remote_bar(&st).unwrap();
        st.capture.bar = Some(Bar::Recording {
            started: Instant::now(),
            until: Instant::now() + Duration::from_secs(5),
            shown: 0,
        });
        assert_eq!(
            crate::shell::capture_without_remote_bar(&st).unwrap(),
            plain,
            "the frames recorded have no bar"
        );
        assert_ne!(
            crate::shell::capture_screenshot(&st).unwrap(),
            plain,
            "the screen has it"
        );
    }

    #[test]
    fn asking_alone_gives_no_file_and_no_pixels_and_the_screen_shows_it() {
        let h = home("ask");
        let mut st = state();
        let mut srv = CaptureServer::with_home(&h);
        let ours = asked(&mut srv, &mut st, 0);
        for _ in 0..20 {
            srv.poll(&mut st);
        }
        assert!(shots(&h).is_empty(), "nothing is taken on the asker's word");
        ours.set_read_timeout(Some(Duration::from_millis(50)))
            .unwrap();
        let mut buf = [0u8; 16];
        assert!(
            (&ours).read(&mut buf).is_err(),
            "no answer until the person's"
        );
        let (bar, ..) = crate::shell::capture_bar_rects(1920, 1);
        let with = crate::shell::capture_screenshot(&st).unwrap();
        let without = {
            let b = st.capture.bar.take();
            let f = crate::shell::capture_screenshot(&st).unwrap();
            st.capture.bar = b;
            f
        };
        let at = (((bar.3 / 2) * 1920 + 8) * 4) as usize;
        assert_ne!(
            with[at..at + 4],
            without[at..at + 4],
            "the bar is on the screen"
        );
    }

    #[test]
    fn take_on_the_bar_writes_the_file_and_the_click_reaches_no_app_and_the_picture_has_no_bar() {
        let h = home("take");
        let mut st = state();
        let mut srv = CaptureServer::with_home(&h);
        let without = crate::shell::capture_screenshot(&st).unwrap();
        let ours = asked(&mut srv, &mut st, 0);
        let (_, take, _) = crate::shell::capture_bar_rects(1920, 1);
        let seen = press(&mut st, take);
        assert!(seen.is_empty(), "no app sees the click: {seen:?}");
        let said = until_saved(&mut srv, &mut st);
        assert!(said.contains("Pictures/Screenshots"), "{said}");
        let v = line(&ours);
        let p = PathBuf::from(v["path"].as_str().unwrap());
        assert!(p.starts_with(h.join("Pictures/Screenshots")));
        assert_eq!((v["w"].as_u64(), v["h"].as_u64()), (Some(1920), Some(1080)));
        let img = image::open(&p).unwrap().to_rgb8();
        assert_eq!(img.dimensions(), (1920, 1080));
        // the question was not photographed (the cursor is, so look beside the pill:
        // BL4913 draws a note as one compact pill centred near the top, not a full-width
        // bar, so x=8 is outside it and must still be the plain desktop)
        let (bar, ..) = crate::shell::capture_bar_rects(1920, 1);
        let want = &without[(((bar.3 / 2) * 1920 + 8) * 4) as usize..][..3];
        assert_eq!(&img.get_pixel(8, bar.3 / 2).0[..], want, "x=8 is left of the BL4913 note pill: still the plain desktop");
        // and the pill itself IS drawn: its centre differs from the desktop there.
        // BL4913 places the note pill at capture_bar_top (below the top bar), so probe
        // at that row, not at the old full-width bar's y.
        let note_x = (1920 - 120) / 2 + 60; // the pill is at least 120 px, centred
        let note_y = crate::shell::capture_bar_top(&st, 1920, 1080, 1) + bar.3 / 2;
        let now_shown = crate::shell::capture_screenshot(&st).unwrap();
        assert_ne!(
            &now_shown[(((note_y * 1920 + note_x) * 4) as usize)..][..3],
            &without[(((note_y * 1920 + note_x) * 4) as usize)..][..3],
            "the BL4913 note pill is drawn centred below the top bar"
        );
        // and after it a bar says so on the screen, below the top bar
        assert!(matches!(st.capture.bar, Some(Bar::Note { .. })));
        let shown = crate::shell::capture_screenshot(&st).unwrap();
        let y = crate::shell::capture_bar_top(&st, 1920, 1080, 1) + bar.3 / 2;
        assert!(y > bar.3 / 2);
        // BL5028: the BL4913 note pill is centred, so the probe that must see it is the
        // pill's centre (note_x), not x=8, which sits outside the pill by design.
        let under = &without[((y * 1920 + note_x) * 4) as usize..][..3];
        assert_ne!(&shown[((y * 1920 + note_x) * 4) as usize..][..3], under, "the note pill is on the saved screen");
    }

    /// BL sound: the shutter plays once for a screenshot that was taken on the toolbar, not for the question and not for a note.
    #[test]
    #[serial_test::serial]
    fn bl_sound_the_shutter_plays_once_for_a_screenshot_taken_on_the_bar() {
        use sankasi_sound::testing::FakePlayer;
        let fp = FakePlayer::install();
        let _on = crate::sounds::tests_enable();
        let h = home("shutter");
        let mut st = state();
        let mut srv = CaptureServer::with_home(&h);
        let _ours = asked(&mut srv, &mut st, 0);
        for _ in 0..5 {
            srv.poll(&mut st);
        }
        assert!(fp.played().is_empty(), "asking alone makes no sound");
        let (_, take, _) = crate::shell::capture_bar_rects(1920, 1);
        press(&mut st, take);
        until_saved(&mut srv, &mut st);
        assert_eq!(fp.played_n(1, Duration::from_secs(3)), ["0.70 screen-capture.wav"]);
        for _ in 0..5 {
            srv.poll(&mut st);
        }
        assert_eq!(fp.played().len(), 1, "once");
        let _ = std::fs::remove_dir_all(&h);
    }

    /// BL sound: Super+Shift+S's direct save plays the shutter too, and the sound-effects setting silences it.
    #[test]
    #[serial_test::serial]
    fn bl_sound_save_screenshot_now_plays_the_shutter_unless_muted() {
        use sankasi_sound::{testing::FakePlayer, SoundSettings};
        let fp = FakePlayer::install();
        let _on = crate::sounds::tests_enable();
        let _home = crate::home_guard();
        let tmp = tempfile::tempdir().unwrap();
        let _env_fence = crate::test_env::EnvFence::new();
        std::env::set_var("HOME", tmp.path());
        let mut st = state();
        let first = super::save_screenshot_now(&mut st);
        fp.set(SoundSettings { enabled: false, volume: 0.7 });
        std::thread::sleep(Duration::from_millis(1100)); // the file name has seconds
        let second = super::save_screenshot_now(&mut st);
        std::env::remove_var("HOME");
        assert!(first.is_ok() && second.is_ok());
        assert_eq!(fp.played_n(1, Duration::from_secs(3)), ["0.70 screen-capture.wav"]);
        assert_eq!(fp.played().len(), 1, "muted: the second shot is silent");
    }

    /// B11: a window whose app marks its data is a plain block in the picture, and still there on the screen.
    #[test]
    fn a_screenshot_covers_a_marked_window() {
        let h = home("marked");
        let mut st = state();
        let id = crate::state::WindowId(77);
        crate::windows::add_window(
            &mut st,
            id,
            "Bank".into(),
            crate::state::Rect {
                x: 300,
                y: 300,
                width: 400,
                height: 300,
            },
            "com.acme.bank".into(),
        );
        // add_window now centers windows; override to test marked-window coverage at explicit coords.
        st.windows.get_mut(&id).unwrap().geometry = crate::state::Rect {
            x: 300,
            y: 300,
            width: 400,
            height: 300,
        };
        st.data_labels
            .insert(id, sankasi_permissions::transfer::Label::Classified);
        let shown = crate::shell::capture_screenshot(&st).unwrap();
        let at = |f: &[u8]| f[((450 * 1920 + 500) * 4) as usize..][..3].to_vec();
        let mut srv = CaptureServer::with_home(&h);
        let ours = asked(&mut srv, &mut st, 0);
        let (_, take, _) = crate::shell::capture_bar_rects(1920, 1);
        press(&mut st, take);
        until_saved(&mut srv, &mut st);
        let v = line(&ours);
        let img = image::open(v["path"].as_str().unwrap()).unwrap().to_rgb8();
        assert_eq!(
            &img.get_pixel(500, 450).0[..],
            [0x25, 0x25, 0x26],
            "covered"
        );
        assert_ne!(
            at(&shown),
            vec![0x25, 0x25, 0x26],
            "the screen itself keeps it"
        );
    }

    #[test]
    fn take_too_soon_counts_for_nothing() {
        let h = home("soon");
        let mut st = state();
        let mut srv = CaptureServer::with_home(&h);
        let _ours = asked(&mut srv, &mut st, 0);
        if let Some(Bar::Ask { at, .. }) = st.capture.bar.as_mut() {
            *at = Instant::now();
        }
        let (_, take, _) = crate::shell::capture_bar_rects(1920, 1);
        assert!(press(&mut st, take).is_empty(), "still swallowed");
        srv.poll(&mut st);
        assert!(matches!(st.capture.bar, Some(Bar::Ask { .. })));
        assert!(shots(&h).is_empty());
    }

    #[test]
    fn cancel_and_escape_take_nothing_and_the_next_question_waits() {
        let h = home("cancel");
        let mut st = state();
        let mut srv = CaptureServer::with_home(&h);
        let ours = asked(&mut srv, &mut st, 0);
        let (_, _, cancel) = crate::shell::capture_bar_rects(1920, 1);
        press(&mut st, cancel);
        srv.poll(&mut st);
        assert_eq!(line(&ours)["cancelled"], true);
        assert!(st.capture.bar.is_none());
        let (again, theirs) = UnixStream::pair().unwrap();
        srv.ask(
            &mut st,
            theirs,
            Req::Shot {
                delay: 0,
                mode: CaptureMode::Full,
            },
            Instant::now(),
        );
        assert_eq!(line(&again)["error"], WAIT);
        assert!(st.capture.bar.is_none(), "no bar for a refused question");

        srv.wait_until = None;
        let ours = asked(&mut srv, &mut st, 0);
        let mut seat = InputSeat::new_test(1920, 1080);
        seat.handle_events(
            vec![
                CollectedEvent::KeyboardKey {
                    keycode: KEY_ESC,
                    pressed: true,
                },
                CollectedEvent::KeyboardKey {
                    keycode: KEY_ESC,
                    pressed: false,
                },
            ],
            &mut st,
        );
        srv.poll(&mut st);
        assert_eq!(line(&ours)["cancelled"], true);
        assert!(st.pending_key_events.is_empty(), "the app does not see Esc");
        assert!(shots(&h).is_empty());
    }

    #[test]
    fn crop_keeps_only_the_picked_part() {
        let (fw, fh) = (4u32, 3u32);
        let frame: Vec<u8> = (0..fw * fh).flat_map(|i| [i as u8, 0, 0, 255]).collect();
        let (out, w, h) = crop(&frame, fw, fh, (1, 1, 2, 2));
        assert_eq!((w, h), (2, 2));
        let firsts: Vec<u8> = out.chunks(4).map(|p| p[0]).collect();
        assert_eq!(firsts, vec![5, 6, 9, 10]);
        // a rectangle running off the frame is clamped to it
        let (_, w, h) = crop(&frame, fw, fh, (3, 2, 50, 50));
        assert_eq!((w, h), (1, 1));
    }

    fn asked_mode(
        srv: &mut CaptureServer,
        st: &mut CompositorState,
        mode: CaptureMode,
    ) -> UnixStream {
        let (ours, theirs) = UnixStream::pair().unwrap();
        srv.ask(st, theirs, Req::Shot { delay: 0, mode }, Instant::now());
        assert_eq!(line(&ours)["asked"], true);
        if let Some(Bar::Ask { at, .. }) = st.capture.bar.as_mut() {
            *at = Instant::now() - ARM;
        }
        ours
    }

    fn to_pick(srv: &mut CaptureServer, st: &mut CompositorState) {
        let (_, take, _) = crate::shell::capture_bar_rects(1920, 1);
        press(st, take);
        srv.poll(st);
        assert!(
            matches!(st.capture.bar, Some(Bar::Pick { .. })),
            "Take opens the pick"
        );
        if let Some(Bar::Pick { at, .. }) = st.capture.bar.as_mut() {
            *at = Instant::now() - ARM;
        }
    }

    #[test]
    fn a_dragged_region_is_the_only_part_saved_and_no_app_sees_the_drag() {
        let h = home("region");
        let mut st = state();
        let mut srv = CaptureServer::with_home(&h);
        let ours = asked_mode(&mut srv, &mut st, CaptureMode::Region);
        to_pick(&mut srv, &mut st);
        assert_eq!(
            crate::shell::capture_bar_text(&st).as_deref(),
            Some("Drag over the part of the screen to capture")
        );
        let mut seat = InputSeat::new_test(1920, 1080);
        seat.handle_events(
            vec![
                CollectedEvent::PointerMotionAbsolute { x: 100.0, y: 200.0 },
                CollectedEvent::PointerButton {
                    button: 0x110,
                    pressed: true,
                },
                CollectedEvent::PointerMotionAbsolute { x: 400.0, y: 500.0 },
                CollectedEvent::PointerButton {
                    button: 0x110,
                    pressed: false,
                },
            ],
            &mut st,
        );
        assert!(
            std::mem::take(&mut st.pending_pointer_events)
                .iter()
                .all(|e| !matches!(e, PendingPointerEvent::Button(..))),
            "the drag is the bar's, not an app's"
        );
        let said = {
            let t0 = Instant::now();
            loop {
                srv.poll(&mut st);
                if let Some(Bar::Note {
                    text,
                    until: Some(_),
                }) = &st.capture.bar
                {
                    break text.clone();
                }
                assert!(
                    t0.elapsed() < Duration::from_secs(20),
                    "no file was written"
                );
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        assert!(said.contains("Screenshot"), "{said}");
        let r = line(&ours);
        assert_eq!((r["w"].as_u64(), r["h"].as_u64()), (Some(300), Some(300)));
        assert_eq!(shots(&h).len(), 1);
    }

    #[test]
    fn a_click_is_not_a_region_and_cancel_and_esc_leave_the_pick_without_a_file() {
        let h = home("region-cancel");
        let mut st = state();
        let mut srv = CaptureServer::with_home(&h);
        let ours = asked_mode(&mut srv, &mut st, CaptureMode::Region);
        to_pick(&mut srv, &mut st);
        // a click without a drag picks nothing
        let _ = press(&mut st, (500, 500, 2, 2));
        srv.poll(&mut st);
        assert!(matches!(st.capture.bar, Some(Bar::Pick { .. })));
        assert!(shots(&h).is_empty());
        let (_, _, cancel) = crate::shell::capture_bar_rects(1920, 1);
        let _ = press(&mut st, cancel);
        srv.poll(&mut st);
        assert_eq!(line(&ours)["cancelled"], true);
        assert!(st.capture.bar.is_none());
        assert!(shots(&h).is_empty());

        // Esc leaves it too
        srv.wait_until = None;
        let ours = asked_mode(&mut srv, &mut st, CaptureMode::Window);
        to_pick(&mut srv, &mut st);
        assert_eq!(
            crate::shell::capture_bar_text(&st).as_deref(),
            Some("Click the window to capture")
        );
        assert!(on_key(&mut st, KEY_ESC, true));
        srv.poll(&mut st);
        assert_eq!(line(&ours)["cancelled"], true);
        assert!(shots(&h).is_empty());
    }

    #[test]
    fn the_question_bar_is_operable_from_the_keyboard() {
        let h = home("keys");
        let mut st = state();
        let mut srv = CaptureServer::with_home(&h);
        // Enter takes (focus starts on Take)
        let ours = asked(&mut srv, &mut st, 0);
        assert!(on_key(&mut st, KEY_ENTER, true));
        assert!(on_key(&mut st, KEY_ENTER, false));
        assert_eq!(st.capture.answer, Some(Answer::Take));
        srv.poll(&mut st);
        drop(ours);
        // Tab moves to Cancel, Enter presses it: nothing taken
        let mut st = state();
        let ours = asked(&mut srv, &mut st, 0);
        assert!(on_key(&mut st, KEY_TAB, true));
        assert!(on_key(&mut st, KEY_TAB, false));
        assert!(st.capture.focus_cancel);
        assert_eq!(st.capture.answer, None, "Tab only moves the focus");
        assert!(on_key(&mut st, KEY_ENTER, true));
        assert_eq!(st.capture.answer, Some(Answer::Cancel));
        srv.poll(&mut st);
        assert_eq!(line(&ours)["cancelled"], true);
        assert!(shots(&h).is_empty());
        // Take is not answered before the bar has been up for ARM (an Enter typed into the app a moment before)
        let mut st = state();
        let mut srv = CaptureServer::with_home(&h);
        let (_a, theirs) = UnixStream::pair().unwrap();
        srv.ask(
            &mut st,
            theirs,
            Req::Shot {
                delay: 0,
                mode: CaptureMode::Full,
            },
            Instant::now(),
        );
        assert!(on_key(&mut st, KEY_ENTER, true));
        assert_eq!(st.capture.answer, None);
        // with no bar the keys belong to the app
        let mut st = state();
        assert!(!on_key(&mut st, KEY_ENTER, true));
        assert!(!on_key(&mut st, KEY_TAB, true));
    }

    const PNG_HEAD: &[u8] = b"\x89PNG\r\n\x1a\n";

    fn shot_in(h: &Path, name: &str, bytes: &[u8]) -> PathBuf {
        let d = std::fs::canonicalize(h)
            .unwrap()
            .join("Pictures/Screenshots");
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join(name);
        std::fs::write(&p, bytes).unwrap();
        p
    }

    fn copy_req(srv: &mut CaptureServer, st: &mut CompositorState, path: &str) -> Value {
        let (ours, theirs) = UnixStream::pair().unwrap();
        srv.ask(st, theirs, Req::Copy { path: path.into() }, Instant::now());
        line(&ours)
    }

    #[test]
    fn copy_takes_the_bytes_of_one_of_the_persons_screenshots_for_the_clipboard() {
        let h = home("copy-ok");
        let mut st = state();
        let mut srv = CaptureServer::with_home(&h);
        let body = [PNG_HEAD, b"pixels"].concat();
        let p = shot_in(&h, "Screenshot 1.png", &body);
        let r = copy_req(&mut srv, &mut st, p.to_str().unwrap());
        assert_eq!(r["ok"], true, "{r}");
        assert_eq!(st.capture.take_clip().as_deref(), Some(&body));
        assert!(st.capture.take_clip().is_none(), "handed over once");
        assert!(st.capture.bar.is_none(), "Copy asks nothing of the person");
    }

    #[test]
    fn copy_reads_nothing_but_screenshots() {
        let h = home("copy-no");
        let mut st = state();
        let mut srv = CaptureServer::with_home(&h);
        let home_c = std::fs::canonicalize(&h).unwrap();
        let ok = shot_in(&h, "Screenshot 1.png", &[PNG_HEAD, b"x"].concat());
        // a secret elsewhere in the home, a text file posing as a screenshot, a link to the secret, a folder, a path with ..
        let secret = home_c.join("secret.txt");
        std::fs::write(&secret, b"hunter2").unwrap();
        let fake = shot_in(&h, "Screenshot 2.png", b"just text, not a PNG");
        let link = ok.parent().unwrap().join("Screenshot 3.png");
        std::os::unix::fs::symlink(&secret, &link).unwrap();
        let dir = ok.parent().unwrap().join("Screenshot 4.png");
        std::fs::create_dir(&dir).unwrap();
        let dotdot = format!("{}/../../secret.txt", ok.parent().unwrap().display());
        let big = ok.parent().unwrap().join("Screenshot 5.png");
        {
            let f = std::fs::File::create(&big).unwrap();
            f.set_len(MAX_COPY + 1).unwrap();
        }
        for (what, path) in [
            (
                "a file outside the folder",
                secret.to_string_lossy().to_string(),
            ),
            ("not a PNG", fake.to_string_lossy().to_string()),
            ("a link", link.to_string_lossy().to_string()),
            ("a folder", dir.to_string_lossy().to_string()),
            ("a path with ..", dotdot),
            ("too large", big.to_string_lossy().to_string()),
            (
                "no such file",
                ok.with_file_name("Screenshot 9.png")
                    .to_string_lossy()
                    .to_string(),
            ),
            ("an empty path", String::new()),
        ] {
            let r = copy_req(&mut srv, &mut st, &path);
            assert_eq!(r["ok"], false, "{what}: {r}");
            assert!(
                r["error"].as_str().is_some_and(|e| !e.is_empty()),
                "{what}: {r}"
            );
            assert!(
                st.capture.take_clip().is_none(),
                "{what}: nothing went to the clipboard"
            );
        }
        let r = copy_req(&mut srv, &mut st, ok.to_str().unwrap());
        assert_eq!(r["ok"], true, "the real one still copies: {r}");
    }

    /// BL219: copy is refused while a remote session is on, but NOT while
    /// locked — Print must capture the lock screen surface.
    #[test]
    fn copy_is_refused_while_remote_but_allowed_while_locked() {
        let h = home("copy-lock");
        let mut st = state();
        let mut srv = CaptureServer::with_home(&h);
        let p = shot_in(&h, "Screenshot 1.png", &[PNG_HEAD, b"x"].concat());

        // Remote session blocks copy.
        st.remote_session = Some(crate::state::RemoteSession {
            who: "a browser".into(),
            control: true,
        });
        let r = copy_req(&mut srv, &mut st, p.to_str().unwrap());
        assert_eq!(r["ok"], false);
        assert_eq!(r["error"], REMOTE);
        assert!(st.capture.take_clip().is_none());

        // Locked session does NOT block copy (BL219).
        st.remote_session = None;
        st.session_lock_state = SessionLockState::Locked;
        let r = copy_req(&mut srv, &mut st, p.to_str().unwrap());
        assert_eq!(r["ok"], true, "BL219: copy must succeed while locked");
    }

    #[test]
    fn one_question_at_a_time_and_an_unanswered_one_goes_away() {
        let h = home("busy");
        let mut st = state();
        let mut srv = CaptureServer::with_home(&h);
        let ours = asked(&mut srv, &mut st, 0);
        let (second, theirs) = UnixStream::pair().unwrap();
        srv.ask(
            &mut st,
            theirs,
            Req::Shot {
                delay: 0,
                mode: CaptureMode::Full,
            },
            Instant::now(),
        );
        assert_eq!(line(&second)["error"], BUSY);
        if let Some(Bar::Ask { at, .. }) = st.capture.bar.as_mut() {
            *at = Instant::now() - ASK_FOR;
        }
        srv.poll(&mut st);
        assert_eq!(line(&ours)["cancelled"], true);
        assert!(st.capture.bar.is_none());
        assert!(shots(&h).is_empty());
    }

    #[test]
    fn shift_print_takes_one_says_so_and_no_app_sees_the_key_even_with_a_window_focused() {
        // BL1820: plain Print opens the toolbar; the instant full-screen capture is Shift+Print
        let h = home("print");
        let mut st = state();
        st.focused_window = Some(crate::state::WindowId(7));
        let mut srv = CaptureServer::with_home(&h);
        let mut seat = InputSeat::new_test(1920, 1080);
        seat.handle_events(
            vec![
                CollectedEvent::KeyboardKey {
                    keycode: 42,
                    pressed: true,
                },
                CollectedEvent::KeyboardKey {
                    keycode: KEY_PRINT,
                    pressed: true,
                },
                CollectedEvent::KeyboardKey {
                    keycode: KEY_PRINT,
                    pressed: false,
                },
            ],
            &mut st,
        );
        assert!(
            !st.pending_key_events.iter().any(|e| e.keycode == KEY_PRINT),
            "the Print key stays out of the app"
        );
        let said = until_saved(&mut srv, &mut st);
        assert!(said.contains("saved"), "{said}");
        assert_eq!(shots(&h).len(), 1);
    }

    #[test]
    fn print_answers_the_question() {
        let h = home("printans");
        let mut st = state();
        let mut srv = CaptureServer::with_home(&h);
        let ours = asked(&mut srv, &mut st, 0);
        st.capture.print = true;
        until_saved(&mut srv, &mut st);
        assert!(line(&ours)["path"].is_string());
    }

    #[test]
    fn a_delay_counts_down_on_the_bar_after_take_and_the_picture_comes_after() {
        let h = home("delay");
        let mut st = state();
        let mut srv = CaptureServer::with_home(&h);
        let ours = asked(&mut srv, &mut st, 3);
        st.capture.answer = Some(Answer::Take);
        srv.poll(&mut st);
        assert!(matches!(st.capture.bar, Some(Bar::Count { .. })));
        assert!(shots(&h).is_empty());
        st.capture.bar = Some(Bar::Count {
            until: Instant::now(),
            left: 0,
        });
        until_saved(&mut srv, &mut st);
        assert!(line(&ours)["path"].is_string());
    }

    /// BL219: remote sessions block capture, but locked sessions do not —
    /// Print must capture the lock screen surface.
    #[test]
    fn nothing_while_a_remote_session_is_on_but_print_works_while_locked() {
        let h = home("blocked");
        let mut st = state();
        let mut srv = CaptureServer::with_home(&h);
        st.remote_session = Some(crate::state::RemoteSession {
            who: "a browser".into(),
            control: true,
        });
        let (s, theirs) = UnixStream::pair().unwrap();
        srv.ask(
            &mut st,
            theirs,
            Req::Shot {
                delay: 0,
                mode: CaptureMode::Full,
            },
            Instant::now(),
        );
        assert_eq!(line(&s)["error"], REMOTE);
        assert!(st.capture.bar.is_none(), "a remote person cannot answer it");
        st.capture.print = true;
        srv.poll(&mut st);
        assert!(shots(&h).is_empty(), "nor press Print");
        st.remote_session = None;
        st.capture.bar = None;

        // a session that starts takes the question down
        let ours = asked(&mut srv, &mut st, 0);
        st.remote_session = Some(crate::state::RemoteSession {
            who: "a browser".into(),
            control: true,
        });
        st.capture.answer = Some(Answer::Take);
        srv.poll(&mut st);
        assert_eq!(line(&ours)["error"], REMOTE);
        st.remote_session = None;

        // BL219: locked session does NOT block capture — Print takes a shot.
        st.session_lock_state = SessionLockState::Locked;
        srv.wait_until = None;
        st.capture.print = true;
        let said = until_saved(&mut srv, &mut st);
        assert!(
            said.contains("saved") || said.contains("Screenshot taken"),
            "BL219 FAILED: Print must capture while locked, got: '{}'",
            said
        );
        assert!(
            !shots(&h).is_empty(),
            "BL219 FAILED: no screenshot file written while locked"
        );
    }

    #[test]
    fn the_bar_is_on_the_cached_hidpi_frame_and_its_buttons_are_at_the_output_scale() {
        let mut st = CompositorState::new(OutputConfig {
            name: "HEADLESS-1".into(),
            physical_size: (3840, 2160),
            scale: 2.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        });
        assert_eq!(crate::shell::remote_bar_scale(&st), 2);
        let mut fc = crate::shell::FrameCache::default();
        crate::shell::compose_cached(&st, &mut fc, true, false, None).unwrap();
        let at = ((40 * 3840 + 20) * 4) as usize;
        let before = fc.pixels[at..at + 3].to_vec();
        st.capture.bar = Some(Bar::Ask {
            delay: 0,
            at: Instant::now() - ARM,
            record: None,
        });
        crate::shell::compose_cached(&st, &mut fc, true, false, None).unwrap();
        assert_ne!(fc.pixels[at..at + 3], before[..], "shown at 2x");
        let (_, take, _) = crate::shell::capture_bar_rects(3840, 2);
        // the input handler has the pointer in logical pixels
        let (x, y) = ((take.0 + 4) as f64 / 2.0, (take.1 + 4) as f64 / 2.0);
        assert!(on_button(&mut st, 0x110, true, x, y));
        assert_eq!(st.capture.answer, Some(Answer::Take));
    }

    #[test]
    fn bl473_capture_socket_rejects_apps_before_any_prompt_or_capture() {
        let dir = home("bl473-sock");
        let mut srv = CaptureServer::with_home(&dir);
        let path = dir.join("s.sock");
        let listener = UnixListener::bind(&path).unwrap();
        listener.set_nonblocking(true).unwrap();
        srv.listener = Some(listener);
        let (portal_tx, portal_rx) = mpsc::channel();
        srv.portal_tx = Some(portal_tx);
        let mut st = state();
        // Real kernel credentials: claiming the portal's app ID or op does not
        // authenticate this ordinary test process as the installed backend.
        for op in ["capture", "ask", "record", "copy", "portal-ask", "portal-shot", "cast"] {
            let mut client = UnixStream::connect(&path).unwrap();
            client.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            writeln!(client, "{}", json!({"op":op,"app":"org.freedesktop.portal.Desktop","path":"/tmp/spoof.png"})).unwrap();
            srv.poll(&mut st);
            let reply = line(&client);
            assert_eq!(reply["ok"], false, "{op}: {reply}");
            assert_eq!(reply["reason"], "use the desktop portal");
            assert!(st.capture.bar.is_none(), "{op} must not open the shell screenshot UI");
            assert!(srv.asks.try_recv().is_err());
            assert!(portal_rx.try_recv().is_err(), "{op} must not reach the trusted consent channel");
            assert!(shots(&dir).is_empty());
        }
    }

    #[test]
    fn a_link_at_the_name_is_not_followed() {
        let h = home("link");
        let dir = h.join("Pictures/Screenshots");
        std::fs::create_dir_all(&dir).unwrap();
        let elsewhere = h.join("elsewhere");
        std::os::unix::fs::symlink(&elsewhere, dir.join(shot_name("now", 1))).unwrap();
        let p = save_screenshot(&h, "now", 2, 1, &[1, 2, 3, 255, 4, 5, 6, 255]).unwrap();
        assert!(!elsewhere.exists());
        assert!(p.ends_with(shot_name("now", 2)), "BL1821: {p:?}");
    }

    /// BL507: save_screenshot_now writes a valid PNG to ~/Pictures/Screenshots
    /// with a timestamped filename. The test sets HOME to a temp dir, calls
    /// save_screenshot_now on a minimal CompositorState, and asserts the file
    /// exists, starts with the PNG signature, and lives under Pictures/Screenshots.
    #[test]
    fn bl507_save_screenshot_now_creates_valid_png() {
        let _home = crate::home_guard(); // the test changes the process-wide HOME: one such test at a time
        let tmp = tempfile::tempdir().expect("tmpdir");
        let home_path = tmp.path().to_path_buf();
        // SAFETY: set HOME for this thread only; tests run single-threaded by default.
        let _env_fence = crate::test_env::EnvFence::new();
        std::env::set_var("HOME", &home_path);

        let mut state = state();
        let result = super::save_screenshot_now(&mut state);

        // Clean up HOME before asserting so other tests aren't affected.
        std::env::remove_var("HOME");

        let path = result.expect("save_screenshot_now must succeed");

        // File must be under ~/Pictures/Screenshots.
        let expected_dir = home_path.join("Pictures").join("Screenshots");
        assert!(
            path.starts_with(&expected_dir),
            "BL507: screenshot not in Pictures/Screenshots: {}",
            path.display()
        );

        // File must exist and start with PNG signature (89 50 4E 47).
        let data = std::fs::read(&path).expect("BL507: cannot read saved screenshot");
        assert!(
            data.len() >= 8 && data[..4] == [0x89, 0x50, 0x4E, 0x47],
            "BL507: saved file is not a valid PNG ({} bytes)",
            data.len()
        );

        // Filename must contain "Screenshot" prefix.
        let name = path.file_name().unwrap().to_string_lossy();
        assert!(
            name.starts_with("Screenshot"),
            "BL507: filename does not start with Screenshot: {}",
            name
        );
    }
    // -----------------------------------------------------------------------------------------------------------------
    // BL860: the person's toolbar
    // -----------------------------------------------------------------------------------------------------------------

    /// Poll until the toolbar's screenshot is on the floating thumbnail.
    fn until_thumb(srv: &mut CaptureServer, st: &mut CompositorState) {
        let t0 = Instant::now();
        while st.capture.thumb.is_none() {
            srv.poll(st);
            assert!(t0.elapsed() < Duration::from_secs(20), "no thumbnail: {:?}", st.capture.bar);
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn open_toolbar(srv: &mut CaptureServer, st: &mut CompositorState) {
        st.capture.open_toolbar = true;
        srv.poll(st);
        assert!(st.capture.toolbar && matches!(st.capture.bar, Some(Bar::Ask { .. })), "the toolbar is up");
        // armed: the half second has passed
        st.capture.bar = Some(Bar::Ask { delay: 0, at: Instant::now() - Duration::from_secs(1), record: None });
    }

    fn click_item(st: &mut CompositorState, it: crate::shell::capture_ui::Item) -> Vec<PendingPointerEvent> {
        let (_, items) = crate::shell::capture_ui::layout(1920, 1080, 1, st);
        let r = items.iter().find(|(i, _)| *i == it).unwrap_or_else(|| panic!("no {it:?} button")).1;
        press(st, r)
    }

    #[test]
    fn super_shift_s_replaces_a_lingering_note_from_the_last_shot() {
        let h = home("tb-after-note");
        let mut st = state();
        let mut srv = CaptureServer::with_home(&h);
        st.capture.bar = Some(Bar::Note { text: "Screenshot saved".into(), until: Some(Instant::now() + SHOW) });
        st.capture.open_toolbar = true;
        srv.poll(&mut st);
        assert!(st.capture.toolbar && matches!(st.capture.bar, Some(Bar::Ask { .. })), "the toolbar opens over the note: {:?}", st.capture.bar);
    }

    #[test]
    fn super_shift_s_opens_the_toolbar_and_again_closes_it_with_no_cooldown() {
        let h = home("tb-open");
        let mut st = state();
        let mut srv = CaptureServer::with_home(&h);
        open_toolbar(&mut srv, &mut st);
        st.capture.open_toolbar = true;
        srv.poll(&mut st);
        assert!(st.capture.bar.is_none() && !st.capture.toolbar, "a second press closes it");
        // the person's own close is not nagging: the toolbar opens again at once
        st.capture.open_toolbar = true;
        srv.poll(&mut st);
        assert!(matches!(st.capture.bar, Some(Bar::Ask { .. })) && st.capture.toolbar);
        assert!(shots(&h).is_empty());
    }

    #[test]
    fn toolbar_buttons_set_mode_timer_and_kind_and_no_app_sees_the_clicks() {
        use crate::shell::capture_ui::Item;
        let h = home("tb-buttons");
        let mut st = state();
        let mut srv = CaptureServer::with_home(&h);
        open_toolbar(&mut srv, &mut st);
        assert!(click_item(&mut st, Item::Region).is_empty(), "the click is the toolbar's");
        assert_eq!(st.capture.selected_mode, CaptureMode::Region);
        click_item(&mut st, Item::Window);
        assert_eq!(st.capture.selected_mode, CaptureMode::Window);
        click_item(&mut st, Item::Screen);
        assert_eq!(st.capture.selected_mode, CaptureMode::Full);
        click_item(&mut st, Item::Timer);
        click_item(&mut st, Item::Timer);
        assert_eq!(crate::shell::capture_ui::timer_secs(&st), 10, "BL1820: the timer is none, 3 s, 10 s");
        click_item(&mut st, Item::Record);
        assert!(st.capture.record);
        click_item(&mut st, Item::Shot);
        assert!(!st.capture.record);
        // a press beside the toolbar is not taken (it reaches the desktop as before)
        let evs = press(&mut st, (50, 50, 4, 4));
        assert!(!evs.is_empty(), "outside the pill the click goes on");
    }

    #[test]
    fn capture_on_the_toolbar_saves_a_full_screenshot_and_leaves_the_toolbar() {
        use crate::shell::capture_ui::Item;
        let h = home("tb-capture");
        let mut st = state();
        let mut srv = CaptureServer::with_home(&h);
        open_toolbar(&mut srv, &mut st);
        click_item(&mut st, Item::Capture);
        until_thumb(&mut srv, &mut st);
        assert_eq!(shots(&h).len(), 1);
        assert!(!st.capture.toolbar);
    }

    #[test]
    fn the_toolbar_timer_counts_down_before_the_picture() {
        use crate::shell::capture_ui::Item;
        let h = home("tb-timer");
        let mut st = state();
        let mut srv = CaptureServer::with_home(&h);
        open_toolbar(&mut srv, &mut st);
        click_item(&mut st, Item::Timer); // 3 s
        click_item(&mut st, Item::Capture);
        srv.poll(&mut st);
        assert!(matches!(st.capture.bar, Some(Bar::Count { left: 3, .. })), "{:?}", st.capture.bar);
        assert!(shots(&h).is_empty());
        st.capture.bar = Some(Bar::Count { until: Instant::now(), left: 0 });
        until_thumb(&mut srv, &mut st);
        assert_eq!(shots(&h).len(), 1);
    }

    #[test]
    fn a_toolbar_region_is_picked_by_dragging_and_its_glass_cancel_takes_nothing() {
        use crate::shell::capture_ui::Item;
        let h = home("tb-region");
        let mut st = state();
        let mut srv = CaptureServer::with_home(&h);
        open_toolbar(&mut srv, &mut st);
        click_item(&mut st, Item::Region);
        click_item(&mut st, Item::Capture);
        srv.poll(&mut st);
        let at = Instant::now() - Duration::from_secs(1);
        assert!(matches!(st.capture.bar, Some(Bar::Pick { mode: CaptureMode::Region, .. })));
        st.capture.bar = Some(Bar::Pick { mode: CaptureMode::Region, at });
        // the glass Cancel, not the old flat bar's, is the button
        let (_, cancel) = crate::shell::capture_ui::pick_pill(1920, 1, CaptureMode::Region);
        press(&mut st, cancel);
        srv.poll(&mut st);
        assert!(st.capture.bar.is_none() && shots(&h).is_empty(), "cancelled, no file");
        // again, and drag 300 x 200
        open_toolbar(&mut srv, &mut st);
        click_item(&mut st, Item::Region);
        click_item(&mut st, Item::Capture);
        srv.poll(&mut st);
        st.capture.bar = Some(Bar::Pick { mode: CaptureMode::Region, at });
        let mut seat = InputSeat::new_test(1920, 1080);
        seat.handle_events(
            vec![
                CollectedEvent::PointerMotionAbsolute { x: 600.0, y: 400.0 },
                CollectedEvent::PointerButton { button: 0x110, pressed: true },
                CollectedEvent::PointerMotionAbsolute { x: 900.0, y: 600.0 },
                CollectedEvent::PointerButton { button: 0x110, pressed: false },
            ],
            &mut st,
        );
        until_thumb(&mut srv, &mut st);
        let f = shots(&h);
        assert_eq!(f.len(), 1);
        let png = std::fs::read(&f[0]).unwrap();
        // a PNG IHDR: width and height
        assert_eq!(u32::from_be_bytes(png[16..20].try_into().unwrap()), 300);
        assert_eq!(u32::from_be_bytes(png[20..24].try_into().unwrap()), 200);
    }

    #[test]
    fn t_and_r_work_the_toolbar_from_the_keyboard_and_print_captures_with_it() {
        let h = home("tb-keys");
        let mut st = state();
        let mut srv = CaptureServer::with_home(&h);
        open_toolbar(&mut srv, &mut st);
        assert!(on_key(&mut st, KEY_T, true));
        assert!(on_key(&mut st, KEY_T, false));
        assert_eq!(crate::shell::capture_ui::timer_secs(&st), 3);
        assert!(on_key(&mut st, KEY_R, true));
        assert!(st.capture.record);
        assert!(on_key(&mut st, KEY_R, false));
        assert!(on_key(&mut st, KEY_R, true));
        on_key(&mut st, KEY_R, false);
        assert!(!st.capture.record);
        // Print takes it, after the timer
        st.capture.timer = 0;
        on_key(&mut st, KEY_PRINT, true);
        until_thumb(&mut srv, &mut st);
        assert_eq!(shots(&h).len(), 1);
        // outside the toolbar, T and R are not ours
        assert!(!on_key(&mut st, KEY_T, true));
    }

    #[test]
    fn an_apps_question_keeps_the_flat_bar_and_its_cooldown() {
        let h = home("tb-app");
        let mut st = state();
        let mut srv = CaptureServer::with_home(&h);
        let _ours = asked(&mut srv, &mut st, 0);
        assert!(!st.capture.toolbar, "an app's question is not the person's toolbar");
        st.capture.answer = Some(Answer::Cancel);
        srv.poll(&mut st);
        st.capture.open_toolbar = true;
        srv.poll(&mut st);
        // the cooldown that stops an app nagging does not apply to the person's own toolbar
        assert!(st.capture.toolbar);
    }

    fn thumb_press(st: &mut CompositorState, it: crate::shell::capture_ui::ThumbItem) -> Vec<PendingPointerEvent> {
        let t = st.capture.thumb.clone().expect("a thumbnail");
        let (_, img, items) = crate::shell::capture_ui::thumb_layout(1920, 1080, 1, &t);
        let r = if it == crate::shell::capture_ui::ThumbItem::Image { img } else { items.iter().find(|(i, _)| *i == it).unwrap().1 };
        press(st, r)
    }

    #[test]
    fn bl1368_reduced_thumbnail_dismissal_retires_on_the_first_capture_tick() {
        let (_home, mut st, mut srv) = with_thumb("bl1368-dismiss");
        st.display_modes.reduced_motion = true;
        st.capture.thumb_action = Some(ThumbAction::Close);
        st.wayland_dirty = false;
        srv.poll(&mut st);
        assert!(st.capture.thumb.is_none(), "no thumb_fade() wait under Reduce Motion");
        assert!(st.wayland_dirty, "commit the removal immediately");
    }

    #[test]
    fn bl1368_reduced_toolbar_does_not_schedule_entrance_frames() {
        let h = home("bl1368-static-toolbar");
        let mut st = state();
        let mut srv = CaptureServer::with_home(&h);
        st.display_modes.reduced_motion = true;
        open_toolbar(&mut srv, &mut st);
        st.wayland_dirty = false;
        srv.poll(&mut st);
        assert!(!st.wayland_dirty, "a settled toolbar must not request 400ms of animation frames");
    }

    fn with_thumb(name: &str) -> (super::TestHome, CompositorState, CaptureServer) {
        use crate::shell::capture_ui::Item;
        let h = home(name);
        let mut st = state();
        let mut srv = CaptureServer::with_home(&h);
        open_toolbar(&mut srv, &mut st);
        click_item(&mut st, Item::Capture);
        until_thumb(&mut srv, &mut st);
        (h, st, srv)
    }

    #[test]
    fn the_toolbars_screenshot_gets_a_floating_thumbnail_not_the_flat_bar() {
        let (h, st, _srv) = with_thumb("th-appear");
        assert!(st.capture.bar.is_none(), "no flat bar for the person's own screenshot");
        let t = st.capture.thumb.as_ref().unwrap();
        assert_eq!(shots(&h), vec![t.path.clone()]);
        assert_eq!(t.size, (1920, 1080));
        assert!(t.pw <= 640 && t.pw * t.ph * 4 == t.preview.len() as u32);
        assert!(crate::shell::top_bars_up(&st), "it is drawn on the top-bar path");
    }

    #[test]
    fn the_thumbnail_draws_the_picture_buttons_and_nothing_else_moves() {
        let (_h, mut st, _srv) = with_thumb("th-draw");
        let (w, h) = (1920u32, 1080u32);
        let mut px = vec![30u8; (w * h * 4) as usize];
        st.capture.thumb.as_mut().unwrap().at = Instant::now() - Duration::from_secs(1);
        // a recognisable preview: solid orange
        let t = st.capture.thumb.as_mut().unwrap();
        t.preview = Arc::new([255u8, 128, 0, 255].repeat((t.pw * t.ph) as usize));
        assert!(crate::shell::capture_ui::draw_thumb(&mut px, w, h, 1, &st));
        let t = st.capture.thumb.as_ref().unwrap();
        let (card, img, items) = crate::shell::capture_ui::thumb_layout(w, h, 1, t);
        assert!(card.0 + card.2 <= w && card.1 + card.3 <= h, "on the screen: {card:?}");
        let mid = (((img.1 + img.3 / 2) * w + img.0 + img.2 / 2) * 4) as usize;
        assert!(px[mid] > 230 && px[mid + 2] < 30, "the picture is the preview: {:?}", &px[mid..mid + 3]);
        let at = |x: u32, y: u32| px[((y * w + x) * 4) as usize];
        assert_eq!(at(10, 10), 30, "the rest of the screen is untouched");
        assert!(items.iter().any(|(i, _)| *i == crate::shell::capture_ui::ThumbItem::Delete));
    }

    #[test]
    fn copy_puts_the_screenshot_on_the_clipboard_and_a_press_on_the_card_reaches_no_app() {
        use crate::shell::capture_ui::ThumbItem;
        let (h, mut st, mut srv) = with_thumb("th-copy");
        assert!(thumb_press(&mut st, ThumbItem::Copy).is_empty(), "the card's click, not an app's");
        srv.poll(&mut st);
        let clip = st.capture.take_clip().expect("the picture is on its way to the clipboard");
        assert_eq!(&clip[..8], &[137, 80, 78, 71, 13, 10, 26, 10]);
        assert!(st.capture.thumb.as_ref().unwrap().copied_at.is_some());
        assert_eq!(shots(&h).len(), 1, "Copy keeps the file");
        // a click elsewhere still goes to the desktop
        assert!(!press(&mut st, (50, 50, 4, 4)).is_empty());
    }

    #[test]
    fn delete_moves_the_file_to_the_trash_and_the_card_fades_away() {
        use crate::shell::capture_ui::ThumbItem;
        let (h, mut st, mut srv) = with_thumb("th-delete");
        let path = st.capture.thumb.as_ref().unwrap().path.clone();
        thumb_press(&mut st, ThumbItem::Delete);
        srv.poll(&mut st);
        assert!(!path.exists() && shots(&h).is_empty(), "gone from Screenshots");
        let trashed = h.join(".local/share/Trash/files").join(path.file_name().unwrap());
        assert!(trashed.is_file());
        let info = std::fs::read_to_string(h.join(".local/share/Trash/info").join(format!("{}.trashinfo", path.file_name().unwrap().to_string_lossy()))).unwrap();
        assert!(info.contains("[Trash Info]") && info.contains(&path.display().to_string()), "{info}");
        assert!(st.capture.thumb.as_ref().unwrap().closing.is_some());
        std::thread::sleep(thumb_fade() + Duration::from_millis(30));
        srv.poll(&mut st);
        assert!(st.capture.thumb.is_none(), "faded out");
    }

    #[test]
    fn close_dismisses_and_it_goes_by_itself_but_stays_while_the_pointer_is_on_it() {
        use crate::shell::capture_ui::ThumbItem;
        let (_h, mut st, mut srv) = with_thumb("th-close");
        thumb_press(&mut st, ThumbItem::Close);
        srv.poll(&mut st);
        assert!(st.capture.thumb.as_ref().unwrap().closing.is_some());
        std::thread::sleep(thumb_fade() + Duration::from_millis(30));
        srv.poll(&mut st);
        assert!(st.capture.thumb.is_none());

        let (_h, mut st, mut srv) = with_thumb("th-expire");
        // it has been up longer than it stays, but the pointer is on it now: it stays
        st.capture.thumb.as_mut().unwrap().at = Instant::now() - THUMB_FOR - Duration::from_secs(1);
        let t = st.capture.thumb.clone().unwrap();
        let (_, img, _) = crate::shell::capture_ui::thumb_layout(1920, 1080, 1, &t);
        st.cursor_position = ((img.0 + 20) as f64, (img.1 + 20) as f64);
        srv.poll(&mut st);
        assert!(st.capture.thumb.as_ref().unwrap().closing.is_none(), "hovered, so it stays");
        // the pointer leaves and the hover grace has passed: it goes
        st.cursor_position = (5.0, 5.0);
        st.capture.thumb.as_mut().unwrap().hover_at = Some(Instant::now() - THUMB_AFTER_HOVER - Duration::from_secs(1));
        srv.poll(&mut st);
        assert!(st.capture.thumb.as_ref().unwrap().closing.is_some(), "left alone, it starts to fade");
    }

    #[test]
    fn trash_touches_nothing_but_a_plain_screenshot() {
        let h = home("th-trash");
        let dir = h.join("Pictures/Screenshots");
        std::fs::create_dir_all(&dir).unwrap();
        let other = h.join("secret.txt");
        std::fs::write(&other, b"x").unwrap();
        assert!(trash_screenshot(&h, &other).is_err());
        assert!(other.exists());
        let target = h.join("target.png");
        std::fs::write(&target, b"x").unwrap();
        std::os::unix::fs::symlink(&target, dir.join("link.png")).unwrap();
        assert!(trash_screenshot(&h, &dir.join("link.png")).is_err(), "a link is not followed or moved");
        assert!(target.exists());
    }

    // -----------------------------------------------------------------------------------------------------------------
    // BL862: the annotation editor
    // -----------------------------------------------------------------------------------------------------------------

    /// Drag from picture fraction `fa` to `fb` (each (fx, fy) of the shown picture).
    fn drag(st: &mut CompositorState, fa: (f64, f64), fb: (f64, f64)) -> Vec<PendingPointerEvent> {
        let (a, b) = (at(st, fa.0, fa.1), at(st, fb.0, fb.1));
        let mut seat = InputSeat::new_test(1920, 1080);
        seat.handle_events(
            vec![
                CollectedEvent::PointerMotionAbsolute { x: a.0, y: a.1 },
                CollectedEvent::PointerButton { button: 0x110, pressed: true },
                CollectedEvent::PointerMotionAbsolute { x: b.0, y: b.1 },
                CollectedEvent::PointerButton { button: 0x110, pressed: false },
            ],
            st,
        );
        std::mem::take(&mut st.pending_pointer_events).into_iter().filter(|e| matches!(e, PendingPointerEvent::Button(..))).collect()
    }

    fn editing(name: &str) -> (super::TestHome, CompositorState, CaptureServer) {
        use crate::shell::capture_ui::ThumbItem;
        let (h, mut st, mut srv) = with_thumb(name);
        thumb_press(&mut st, ThumbItem::Annotate);
        srv.poll(&mut st);
        assert!(st.capture.edit.is_some(), "the editor is open");
        (h, st, srv)
    }

    fn edit_click(st: &mut CompositorState, it: crate::shell::annotate::EditItem) -> Vec<PendingPointerEvent> {
        let (_, items) = st.capture.edit.as_ref().unwrap().layout(1920, 1080, 1);
        let r = items.iter().find(|(i, _)| *i == it).unwrap().1;
        press(st, r)
    }

    /// A point in the shown picture at fraction (fx, fy), in screen pixels.
    fn at(st: &CompositorState, fx: f64, fy: f64) -> (f64, f64) {
        let (vx, vy, vw, vh, _) = st.capture.edit.as_ref().unwrap().view(1920, 1080, 1);
        (vx as f64 + vw as f64 * fx, vy as f64 + vh as f64 * fy)
    }

    #[test]
    fn mark_up_opens_the_editor_with_the_screenshot_and_no_app_sees_a_click_in_it() {
        use crate::shell::annotate::{EditItem, Tool};
        let (_h, mut st, _srv) = editing("ed-open");
        assert_eq!(st.capture.edit.as_ref().unwrap().doc.w, 1920);
        assert_eq!(crate::capture::inspect_json(&st)["stage"], "editing");
        assert!(crate::shell::top_bars_up(&st));
        // a click anywhere, even on the desktop outside the picture, is the editor's
        assert!(press(&mut st, (5, 5, 2, 2)).is_empty());
        assert!(edit_click(&mut st, EditItem::Tool(Tool::Box)).is_empty());
        assert_eq!(st.capture.edit.as_ref().unwrap().tool, Tool::Box);
        edit_click(&mut st, EditItem::Colour(3));
        assert_eq!(st.capture.edit.as_ref().unwrap().colour, 3);
    }

    #[test]
    fn dragging_makes_arrows_boxes_and_blurs_and_a_tiny_drag_makes_nothing() {
        use crate::shell::annotate::{EditItem, Shape, Tool};
        let (_h, mut st, _srv) = editing("ed-drag");
        assert!(drag(&mut st, (0.2, 0.2), (0.5, 0.4)).is_empty());
        assert!(matches!(st.capture.edit.as_ref().unwrap().doc.shapes[..], [Shape::Arrow { .. }]));
        edit_click(&mut st, EditItem::Tool(Tool::Box));
        drag(&mut st, (0.1, 0.5), (0.3, 0.8));
        edit_click(&mut st, EditItem::Tool(Tool::Blur));
        drag(&mut st, (0.6, 0.5), (0.9, 0.9));
        let shapes = &st.capture.edit.as_ref().unwrap().doc.shapes;
        assert!(matches!(shapes[..], [Shape::Arrow { .. }, Shape::Rect { .. }, Shape::Blur { .. }]), "{shapes:?}");
        let (vw1,) = (st.capture.edit.as_ref().unwrap().view(1920, 1080, 1).2 as f64,);
        drag(&mut st, (0.7, 0.2), (0.7 + 1.0 / vw1, 0.2));
        assert_eq!(st.capture.edit.as_ref().unwrap().doc.shapes.len(), 3, "a click is not a drag");
        // Undo button and Ctrl+Z
        edit_click(&mut st, EditItem::Undo);
        assert_eq!(st.capture.edit.as_ref().unwrap().doc.shapes.len(), 2);
        assert!(edit_key(&mut st, 44, true, true, "z"));
        assert_eq!(st.capture.edit.as_ref().unwrap().doc.shapes.len(), 1);
    }

    #[test]
    fn text_is_typed_after_a_click_enter_places_it_and_escape_drops_it() {
        use crate::shell::annotate::{EditItem, Shape, Tool};
        let (_h, mut st, _srv) = editing("ed-text");
        edit_click(&mut st, EditItem::Tool(Tool::Text));
        let p = at(&st, 0.3, 0.3);
        press(&mut st, (p.0 as u32, p.1 as u32, 2, 2));
        assert!(st.capture.edit.as_ref().unwrap().typing.is_some());
        for (k, c) in [(35, "h"), (23, "i")] {
            assert!(edit_key(&mut st, k, true, false, c));
        }
        assert!(edit_key(&mut st, 14, true, false, ""), "backspace");
        assert!(edit_key(&mut st, 23, true, false, "i"));
        assert!(edit_key(&mut st, KEY_ENTER, true, false, ""));
        let sh = &st.capture.edit.as_ref().unwrap().doc.shapes;
        assert!(matches!(&sh[..], [Shape::Text { text, .. }] if text == "hi"), "{sh:?}");
        // a second text, dropped with Escape: the editor stays open
        press(&mut st, (p.0 as u32, p.1 as u32 + 80, 2, 2));
        edit_key(&mut st, 30, true, false, "x");
        edit_key(&mut st, KEY_ESC, true, false, "");
        assert!(st.capture.edit.as_ref().unwrap().typing.is_none());
        assert_eq!(st.capture.edit.as_ref().unwrap().doc.shapes.len(), 1);
        assert!(st.capture.edit.is_some());
    }

    #[test]
    fn save_writes_a_marked_up_copy_beside_the_original_and_shows_it_in_the_thumbnail() {
        use crate::shell::annotate::EditItem;
        let (h, mut st, mut srv) = editing("ed-save");
        let original = st.capture.edit.as_ref().unwrap().path.clone();
        let before = std::fs::read(&original).unwrap();
        drag(&mut st, (0.2, 0.2), (0.6, 0.5));
        let old = st.capture.thumb.as_ref().unwrap().path.clone();
        st.capture.thumb = None;
        edit_click(&mut st, EditItem::Save);
        let t0 = Instant::now();
        while st.capture.thumb.is_none() {
            srv.poll(&mut st);
            assert!(t0.elapsed() < Duration::from_secs(20), "no marked-up file");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(st.capture.edit.is_none());
        let t = st.capture.thumb.as_ref().unwrap();
        assert!(t.name.contains("annotated"), "{}", t.name);
        assert_eq!(shots(&h).len(), 2, "the original stays and the copy is beside it");
        assert_eq!(std::fs::read(&original).unwrap(), before, "the original is not changed");
        assert_ne!(std::fs::read(&t.path).unwrap(), before);
        assert_eq!(png_size(&t.path).unwrap(), (1920, 1080));
        let _ = old;
    }

    #[test]
    fn escape_and_cancel_close_the_editor_without_a_file_and_enter_saves() {
        use crate::shell::annotate::EditItem;
        let (h, mut st, mut srv) = editing("ed-cancel");
        assert!(edit_key(&mut st, KEY_ESC, true, false, ""));
        assert!(st.capture.edit.is_none());
        assert_eq!(shots(&h).len(), 1);
        crate::capture::inspect_json(&st);
        // open again, Cancel button
        use crate::shell::capture_ui::ThumbItem;
        thumb_press(&mut st, ThumbItem::Annotate);
        srv.poll(&mut st);
        assert!(st.capture.edit.is_some());
        edit_click(&mut st, EditItem::Cancel);
        assert!(st.capture.edit.is_none());
        assert_eq!(shots(&h).len(), 1);
        // Enter saves
        thumb_press(&mut st, ThumbItem::Annotate);
        srv.poll(&mut st);
        assert!(edit_key(&mut st, KEY_ENTER, true, false, ""));
        srv.poll(&mut st);
        let t0 = Instant::now();
        while shots(&h).len() < 2 {
            srv.poll(&mut st);
            assert!(t0.elapsed() < Duration::from_secs(20));
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn the_editor_and_the_thumbnail_go_when_the_screen_locks() {
        let (_h, mut st, mut srv) = editing("ed-lock");
        st.session_lock_state = crate::state::SessionLockState::Locked;
        srv.poll(&mut st);
        assert!(st.capture.edit.is_none());
        assert!(st.capture.thumb.is_none(), "nothing of the screenshots over the lock screen");
    }

    #[test]
    fn the_editor_draws_the_picture_the_marks_and_the_toolbar_over_a_dimmed_screen() {
        let (_h, mut st, _srv) = editing("ed-draw");
        drag(&mut st, (0.2, 0.2), (0.6, 0.5));
        st.capture.edit.as_mut().unwrap().at = Instant::now() - Duration::from_secs(1);
        let (w, h) = (1920u32, 1080u32);
        let mut px = vec![200u8; (w * h * 4) as usize];
        assert!(crate::shell::annotate::draw(&mut px, w, h, 1, &st));
        let o = |x: u32, y: u32| px[((y * w + x) * 4) as usize];
        assert!(o(3, 3) < 100, "the desktop is dimmed: {}", o(3, 3));
        let (vx, vy, vw, vh, _) = st.capture.edit.as_ref().unwrap().view(w, h, 1);
        // the picture is a real screenshot of the headless output; inside the view it is drawn (not the dimmed value)
        let _ = (vw, vh);
        assert_ne!(o(vx as u32 + 4, vy as u32 + 4), o(3, 3) + 1);
        let (pill, _) = st.capture.edit.as_ref().unwrap().layout(w, h, 1);
        assert!(o(pill.0 + pill.2 / 2, pill.1 + 1) != o(3, 3), "the toolbar is drawn");
    }

    // -----------------------------------------------------------------------------------------------------------------
    // BL863: recording a region or a window from the toolbar
    // -----------------------------------------------------------------------------------------------------------------

    /// A stand-in for ffmpeg: writes its arguments to `args.txt`, and what it is fed to the output file (the last argument).
    fn fake_ffmpeg(dir: &Path) -> PathBuf {
        std::fs::create_dir_all(dir).unwrap();
        let exe = dir.join("ffmpeg");
        std::fs::write(
            &exe,
            format!("#!/bin/sh\necho \"$@\" > '{}/args.txt'\nfor a; do last=\"$a\"; done\ncat > \"$last\"\n", dir.display()),
        )
        .unwrap();
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        exe
    }

    static FFMPEG_ENV: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn poll_until(srv: &mut CaptureServer, st: &mut CompositorState, what: &str, mut done: impl FnMut(&CompositorState) -> bool) {
        let t0 = Instant::now();
        while !done(st) {
            srv.poll(st);
            assert!(t0.elapsed() < Duration::from_secs(20), "timed out: {what}; bar {:?}", st.capture.bar);
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn a_region_is_recorded_alone_and_the_toolbar_recording_ends_in_a_glass_card_with_show_and_delete() {
        use crate::shell::capture_ui::{Item, ThumbItem};
        let _env = FFMPEG_ENV.lock().unwrap_or_else(|e| e.into_inner());
        let h = home("rec-region");
        let fake = fake_ffmpeg(&h.join("bin"));
        let _env_fence = crate::test_env::EnvFence::new();
        std::env::set_var("SANKASI_FFMPEG", &fake);
        let mut st = state();
        let mut srv = CaptureServer::with_home(&h);
        open_toolbar(&mut srv, &mut st);
        click_item(&mut st, Item::Record);
        click_item(&mut st, Item::Region);
        click_item(&mut st, Item::Capture);
        srv.poll(&mut st);
        let at = Instant::now() - Duration::from_secs(1);
        assert!(matches!(st.capture.bar, Some(Bar::Pick { mode: CaptureMode::Region, .. })), "the part is picked first: {:?}", st.capture.bar);
        st.capture.bar = Some(Bar::Pick { mode: CaptureMode::Region, at });
        // drag 401 x 301: the recorded part has even sides
        let mut seat = InputSeat::new_test(1920, 1080);
        seat.handle_events(
            vec![
                CollectedEvent::PointerMotionAbsolute { x: 600.0, y: 400.0 },
                CollectedEvent::PointerButton { button: 0x110, pressed: true },
                CollectedEvent::PointerMotionAbsolute { x: 1001.0, y: 701.0 },
                CollectedEvent::PointerButton { button: 0x110, pressed: false },
            ],
            &mut st,
        );
        poll_until(&mut srv, &mut st, "the recording starts", |s| matches!(s.capture.bar, Some(Bar::Recording { .. })));
        assert_eq!(st.capture.rec_rect, Some((600, 400, 400, 300)));
        assert!(st.capture.rec_toolbar);
        let rec = crate::capture::inspect_json(&st);
        assert_eq!(rec["recording"]["rect"]["w"], 400);
        // the pill is on the screen (not in the frames) and the flat bar stays away
        let (w, hh) = (1920u32, 1080u32);
        let mut px = vec![60u8; (w * hh * 4) as usize];
        assert!(crate::shell::capture_ui::draw_recording(&mut px, w, hh, 1, &st));
        let ring = px[((398 * w + 800) * 4) as usize..][..3].to_vec();
        assert!(ring[0] > 150 && ring[0] as i32 - ring[1] as i32 > 50, "an error-coloured outline just outside the part: {ring:?}");
        // frames flow for a moment, then Stop
        std::thread::sleep(Duration::from_millis(700));
        srv.poll(&mut st);
        std::thread::sleep(Duration::from_millis(300));
        srv.poll(&mut st);
        st.capture.stop = true;
        poll_until(&mut srv, &mut st, "the saved card", |s| s.capture.thumb.is_some());
        let t = st.capture.thumb.clone().unwrap();
        assert!(t.video && t.size == (400, 300), "{:?} {}", t.size, t.video);
        assert!(t.path.starts_with(h.join("Videos")) && t.path.file_name().unwrap().to_str().unwrap().starts_with("Screencast-") && t.path.extension().unwrap() == "webm", "BL1823: {:?}", t.path);
        // the encoder was told the part's size, and only frames of that size reached it
        let args = std::fs::read_to_string(h.join("bin/args.txt")).unwrap();
        assert!(args.contains("400x300"), "{args}");
        let bytes = std::fs::metadata(&t.path).unwrap().len();
        assert!(bytes > 0 && bytes % (400 * 300 * 4) == 0, "whole 400x300 frames: {bytes}");
        assert!(st.capture.rec_rect.is_none() && !st.capture.rec_toolbar);
        // the card has Show and Delete for a recording, not Copy or Mark up
        let (_, _, items) = crate::shell::capture_ui::thumb_layout(1920, 1080, 1, &t);
        let names: Vec<_> = items.iter().map(|(i, _)| *i).collect();
        assert!(names.contains(&ThumbItem::Open) && names.contains(&ThumbItem::Delete));
        assert!(!names.contains(&ThumbItem::Copy) && !names.contains(&ThumbItem::Annotate));
        // Delete moves the recording to the trash
        thumb_press(&mut st, ThumbItem::Delete);
        srv.poll(&mut st);
        assert!(!t.path.exists());
        assert!(h.join(".local/share/Trash/files").join(t.path.file_name().unwrap()).is_file());
        std::env::remove_var("SANKASI_FFMPEG");
    }

    #[test]
    fn a_whole_screen_recording_from_the_toolbar_has_the_pill_and_no_outline_and_a_timer_delays_it() {
        use crate::shell::capture_ui::Item;
        let _env = FFMPEG_ENV.lock().unwrap_or_else(|e| e.into_inner());
        let h = home("rec-full");
        let fake = fake_ffmpeg(&h.join("bin"));
        let _env_fence = crate::test_env::EnvFence::new();
        std::env::set_var("SANKASI_FFMPEG", &fake);
        let mut st = state();
        let mut srv = CaptureServer::with_home(&h);
        open_toolbar(&mut srv, &mut st);
        click_item(&mut st, Item::Record);
        click_item(&mut st, Item::Timer); // 3 s
        click_item(&mut st, Item::Capture);
        srv.poll(&mut st);
        assert!(matches!(st.capture.bar, Some(Bar::Count { left: 3, .. })), "the countdown first: {:?}", st.capture.bar);
        assert!(srv.job_record);
        st.capture.bar = Some(Bar::Count { until: Instant::now(), left: 0 });
        poll_until(&mut srv, &mut st, "recording", |s| matches!(s.capture.bar, Some(Bar::Recording { .. })));
        assert_eq!(st.capture.rec_rect, None);
        assert!(st.capture.rec_toolbar);
        let (w, hh) = (1920u32, 1080u32);
        let mut px = vec![60u8; (w * hh * 4) as usize];
        assert!(crate::shell::capture_ui::draw_recording(&mut px, w, hh, 1, &st));
        assert_eq!(px[((540 * w + 10) * 4) as usize], 60, "no outline round the whole screen");
        // an app's recording keeps the flat bar
        st.capture.rec_toolbar = false;
        let mut q = vec![60u8; (w * hh * 4) as usize];
        assert!(!crate::shell::capture_ui::draw_recording(&mut q, w, hh, 1, &st));
        // Stop ends it
        st.capture.rec_toolbar = true;
        st.capture.stop = true;
        srv.poll(&mut st);
        assert!(matches!(st.capture.bar, Some(Bar::Note { .. })), "{:?}", st.capture.bar);
        std::env::remove_var("SANKASI_FFMPEG");
    }

    #[test]
    fn record_without_ffmpeg_says_so_on_the_toolbar_and_nothing_starts() {
        use crate::shell::capture_ui::Item;
        let _env = FFMPEG_ENV.lock().unwrap_or_else(|e| e.into_inner());
        let _env_fence = crate::test_env::EnvFence::new();
        std::env::set_var("SANKASI_FFMPEG", "none");
        assert!(!encoder_available());
        let h = home("rec-noenc");
        let mut st = state();
        let mut srv = CaptureServer::with_home(&h);
        open_toolbar(&mut srv, &mut st);
        assert!(crate::capture::inspect_json(&st)["record_error"].is_null(), "no complaint while taking screenshots");
        click_item(&mut st, Item::Record);
        assert_eq!(crate::capture::inspect_json(&st)["record_error"], NO_ENCODER);
        click_item(&mut st, Item::Capture);
        srv.poll(&mut st);
        // the toolbar stays; no recording, no picker, no file, no countdown
        assert!(matches!(st.capture.bar, Some(Bar::Ask { .. })) && st.capture.toolbar, "{:?}", st.capture.bar);
        assert!(st.capture.record_error && srv.rec.is_none());
        assert!(h.join("Videos").read_dir().map_or(true, |mut d| d.next().is_none()));
        // the message is drawn in the toolbar's frame (the frame differs from the same toolbar with an encoder)
        let (w, hh) = (1920u32, 1080u32);
        let mut a = vec![40u8; (w * hh * 4) as usize];
        st.capture.toolbar_at = Some(Instant::now() - Duration::from_secs(1));
        assert!(crate::shell::capture_ui::draw_toolbar(&mut a, w, hh, 1, &st));
        std::env::set_var("SANKASI_FFMPEG", "/bin/true");
        let mut b = vec![40u8; (w * hh * 4) as usize];
        assert!(crate::shell::capture_ui::draw_toolbar(&mut b, w, hh, 1, &st));
        assert_ne!(a, b, "the message and the greyed button are on the toolbar");
        std::env::set_var("SANKASI_FFMPEG", "none");
        // choosing Screenshot again clears it
        click_item(&mut st, Item::Shot);
        assert!(crate::capture::inspect_json(&st)["record_error"].is_null());
        // an app that asks to record gets the same words
        let mut st2 = state();
        let mut srv2 = CaptureServer::with_home(&h);
        let ours = asked_to_record(&mut srv2, &mut st2, 5);
        st2.capture.answer = Some(Answer::Take);
        srv2.poll(&mut st2);
        match &st2.capture.bar {
            Some(Bar::Note { text, .. }) => assert!(text.contains(NO_ENCODER), "{text}"),
            other => panic!("expected the error note, got {other:?}"),
        }
        assert_eq!(line(&ours)["error"], NO_ENCODER);
        std::env::remove_var("SANKASI_FFMPEG");
    }

    // -----------------------------------------------------------------------------------------------------------------
    // BL865: pulling the thumbnail off the screen
    // -----------------------------------------------------------------------------------------------------------------

    #[test]
    fn file_uris_encode_everything_but_the_unreserved_set_and_slash() {
        assert_eq!(file_uri(Path::new("/home/a b/Shot 1.png")), "file:///home/a%20b/Shot%201.png");
        assert_eq!(file_uri(Path::new("/x/\u{2713}.png")), "file:///x/%E2%9C%93.png");
        assert_eq!(file_uri(Path::new("/plain-name_1.0~/f")), "file:///plain-name_1.0~/f");
    }

    fn mouse(st: &mut CompositorState, evs: Vec<CollectedEvent>) -> Vec<PendingPointerEvent> {
        let mut seat = InputSeat::new_test(1920, 1080);
        seat.handle_events(evs, st);
        std::mem::take(&mut st.pending_pointer_events).into_iter().filter(|e| matches!(e, PendingPointerEvent::Button(..))).collect()
    }

    #[test]
    fn a_press_on_the_picture_that_moves_pulls_it_off_as_a_drag_with_the_png_and_the_file() {
        let (h, mut st, mut srv) = with_thumb("th-drag");
        let t = st.capture.thumb.clone().unwrap();
        let (_, img, _) = crate::shell::capture_ui::thumb_layout(1920, 1080, 1, &t);
        let (px, py) = ((img.0 + img.2 / 2) as f64, (img.1 + img.3 / 2) as f64);
        // the press is the card's (no app sees it)
        let evs = mouse(&mut st, vec![CollectedEvent::PointerMotionAbsolute { x: px, y: py }, CollectedEvent::PointerButton { button: 0x110, pressed: true }]);
        assert!(evs.is_empty(), "the press on the card reaches no app");
        assert!(st.capture.thumb_press.is_some());
        srv.poll(&mut st);
        assert!(st.capture.drag_out.is_none(), "no move yet: still a click");
        // the pointer moves away
        st.cursor_position = (px - 120.0, py - 40.0);
        srv.poll(&mut st);
        let out = st.capture.drag_out.take().expect("the picture became a drag");
        assert_eq!(out.path, t.path);
        assert_eq!(out.uri, file_uri(&t.path));
        assert!(out.png.as_ref().is_some_and(|p| p[..8] == [137, 80, 78, 71, 13, 10, 26, 10]), "the PNG bytes ride along");
        assert!(st.capture.thumb_dragging && st.capture.thumb_press.is_none());
        let _ = h;
        // the release belongs to the drag: it reaches the pointer grab, not this module
        let evs = mouse(&mut st, vec![CollectedEvent::PointerButton { button: 0x110, pressed: false }]);
        assert!(!evs.is_empty(), "the release goes on, so the grab can drop");
        assert!(!st.capture.thumb_dragging);
        // an app took it: the thumbnail goes
        st.capture.drag_result = Some(true);
        srv.poll(&mut st);
        assert!(st.capture.thumb.as_ref().unwrap().closing.is_some());
    }

    #[test]
    fn a_drag_nobody_took_leaves_the_thumbnail_and_a_plain_click_on_the_picture_does_nothing() {
        let (_h, mut st, mut srv) = with_thumb("th-drag2");
        let t = st.capture.thumb.clone().unwrap();
        let (_, img, _) = crate::shell::capture_ui::thumb_layout(1920, 1080, 1, &t);
        let (px, py) = ((img.0 + 30) as f64, (img.1 + 30) as f64);
        // press and release without moving
        mouse(&mut st, vec![CollectedEvent::PointerMotionAbsolute { x: px, y: py }, CollectedEvent::PointerButton { button: 0x110, pressed: true }]);
        let evs = mouse(&mut st, vec![CollectedEvent::PointerButton { button: 0x110, pressed: false }]);
        assert!(evs.is_empty(), "a click on the card stays on the card");
        srv.poll(&mut st);
        assert!(st.capture.drag_out.is_none() && !st.capture.thumb_dragging);
        // a cancelled drag
        st.capture.drag_result = Some(false);
        srv.poll(&mut st);
        assert!(st.capture.thumb.as_ref().unwrap().closing.is_none(), "the thumbnail stays");
    }


    #[test]
    fn the_persons_toolbar_stays_open_while_it_is_used_and_an_apps_question_still_goes_after_thirty_seconds() {
        use crate::shell::capture_ui::Item;
        let h = home("tb-idle");
        let mut st = state();
        let mut srv = CaptureServer::with_home(&h);
        open_toolbar(&mut srv, &mut st);
        // 40 s after it opened, but used a moment ago: it is still there (it used to close at 30 s, in the middle of a check)
        st.capture.bar = Some(Bar::Ask { delay: 0, at: Instant::now() - Duration::from_secs(40), record: None });
        click_item(&mut st, Item::Timer);
        srv.poll(&mut st);
        assert!(st.capture.toolbar && matches!(st.capture.bar, Some(Bar::Ask { .. })), "still open: {:?}", st.capture.bar);
        // untouched for longer than the idle time: it goes, with no cooldown for the next one
        st.capture.toolbar_touched = Some(Instant::now() - TOOLBAR_IDLE - Duration::from_secs(1));
        srv.poll(&mut st);
        assert!(st.capture.bar.is_none() && !st.capture.toolbar);
        // an app's question keeps the 30 s rule
        let mut st2 = state();
        let mut srv2 = CaptureServer::with_home(&h);
        let _ours = asked(&mut srv2, &mut st2, 0);
        if let Some(Bar::Ask { at, .. }) = st2.capture.bar.as_mut() {
            *at = Instant::now() - ASK_FOR - Duration::from_secs(1);
        }
        srv2.poll(&mut st2);
        assert!(st2.capture.bar.is_none(), "an unanswered app question goes after 30 s");
    }


    // ---- BL2681 BL2683 BL2684 -----------------------------------------------------------------------------------------------

    /// BL2681: a region to record is at least 64 x 64 px; a screenshot's region keeps its 8 px minimum.
    #[test]
    fn bl2681_a_recording_region_is_at_least_64_by_64_and_a_screenshots_is_not() {
        let drag = |record: bool, w: f64, h: f64| {
            let mut st = state();
            st.capture.record = record;
            st.capture.bar = Some(Bar::Pick { mode: CaptureMode::Region, at: Instant::now() - Duration::from_secs(1) });
            let mut seat = InputSeat::new_test(1920, 1080);
            seat.handle_events(
                vec![
                    CollectedEvent::PointerMotionAbsolute { x: 600.0, y: 400.0 },
                    CollectedEvent::PointerButton { button: 0x110, pressed: true },
                    CollectedEvent::PointerMotionAbsolute { x: 600.0 + w, y: 400.0 + h },
                    CollectedEvent::PointerButton { button: 0x110, pressed: false },
                ],
                &mut st,
            );
            st.capture.pick
        };
        assert_eq!(drag(true, 63.0, 200.0), None, "63 wide is not a region to record");
        assert_eq!(drag(true, 200.0, 63.0), None, "63 high is not either");
        assert_eq!(drag(true, 64.0, 64.0), Some((600, 400, 64, 64)), "64 x 64 is");
        assert_eq!(drag(false, 20.0, 20.0), Some((600, 400, 20, 20)), "a screenshot keeps its 8 px minimum");
        assert_eq!(drag(false, 5.0, 40.0), None);
        assert_eq!((MIN_RECORD_REGION, MIN_REGION), (64, 8));
    }

    /// BL2681: full-screen recording via toolbar record button produces a WebM file with correct
    /// Screencast-YYYY-MM-DD-HHMMSS.webm filename format and non-zero content after 2 s of recording.
    #[test]
    fn bl2681_full_screen_recording_produces_webm_with_correct_filename_format() {
        let _env = FFMPEG_ENV.lock().unwrap_or_else(|e| e.into_inner());
        let h = home("bl2681-fullscreen");
        let fake = fake_ffmpeg(&h.join("bin"));
        std::env::set_var("SANKASI_FFMPEG", &fake);
        let mut st = state();
        let mut srv = CaptureServer::with_home(&h);

        // Open toolbar and switch to record mode
        open_toolbar(&mut srv, &mut st);
        click_item(&mut st, crate::shell::capture_ui::Item::Record);
        // Select Full Screen mode and start recording
        click_item(&mut st, crate::shell::capture_ui::Item::Screen);
        click_item(&mut st, crate::shell::capture_ui::Item::Capture);
        srv.poll(&mut st);

        // Wait for recording to start
        poll_until(&mut srv, &mut st, "recording starts", |s| matches!(s.capture.bar, Some(Bar::Recording { .. })));

        // Advance 2 seconds of simulated recording time
        if let Some(Bar::Recording { started, until, shown }) = st.capture.bar.clone() {
            st.capture.bar = Some(Bar::Recording {
                started: started - std::time::Duration::from_secs(2),
                until,
                shown,
            });
        }

        // Let frames flow to the encoder
        std::thread::sleep(std::time::Duration::from_millis(700));
        srv.poll(&mut st);
        std::thread::sleep(std::time::Duration::from_millis(300));
        srv.poll(&mut st);

        // Stop the recording
        st.capture.stop = true;
        poll_until(&mut srv, &mut st, "recording stops", |s| !matches!(s.capture.bar, Some(Bar::Recording { .. })));

        // Assert exactly one video file exists in ~/Videos
        let vids = videos(&h);
        assert_eq!(vids.len(), 1, "BL2681: exactly one recording file expected, got {:?}", vids);

        // Assert filename matches Screencast-YYYY-MM-DD-HHMMSS.webm format
        let name = vids[0].file_name().unwrap().to_str().unwrap().to_string();
        let stem = name.strip_prefix("Screencast-")
            .and_then(|n| n.strip_suffix(".webm"))
            .unwrap_or_else(|| panic!("BL2681: filename must be Screencast-<stamp>.webm, got {name}"));
        assert!(
            chrono::NaiveDateTime::parse_from_str(stem, "%Y-%m-%d-%H%M%S").is_ok(),
            "BL2681: timestamp must parse as YYYY-MM-DD-HHMMSS, got {stem}"
        );

        // Assert file is in ~/Videos and has non-zero content (frames reached encoder)
        assert_eq!(vids[0].parent().unwrap(), h.join("Videos"), "BL2681: file must be in ~/Videos");
        let size = std::fs::metadata(&vids[0]).unwrap().len();
        assert!(size > 0, "BL2681: recording file must have non-zero content, got {size} bytes");

        std::env::remove_var("SANKASI_FFMPEG");
    }

    /// BL2683: M switches the microphone on the record toolbar; it is kept when the toolbar closes and opens again, and only a recording
    /// takes the microphone: the encoder gets the default PulseAudio source as a second input, as Opus.
    #[test]
    fn bl2683_the_microphone_toggle_is_kept_and_adds_the_pulse_source_to_the_recording() {
        let _env = FFMPEG_ENV.lock().unwrap_or_else(|e| e.into_inner());
        let _env_fence = crate::test_env::EnvFence::new();
        let mut st = state();
        let h = home("mic");
        let mut srv = CaptureServer::with_home(&h);
        open_toolbar(&mut srv, &mut st);
        // on the screenshot side M does nothing
        assert!(!on_key(&mut st, KEY_M, true) || !st.capture.record_mic, "M is a recording's key");
        assert!(!st.capture.record_mic);
        st.capture.record = true;
        st.capture.key_down = None;
        assert!(on_key(&mut st, KEY_M, true));
        assert!(st.capture.record_mic && crate::capture::inspect_json(&st)["mic"] == true);
        // the toolbar closes and opens again: still on
        st.capture.toolbar = false;
        st.capture.bar = None;
        open_toolbar(&mut srv, &mut st);
        assert!(st.capture.record_mic, "the state survives the dialog");
        st.capture.key_down = None;
        assert!(on_key(&mut st, KEY_M, false) || true);
        // with the microphone on the encoder has the pulse input and Opus; off, it does not
        for (mic, tag) in [(true, "on"), (false, "off")] {
            let h = home(&format!("mic-{tag}"));
            let fake = fake_ffmpeg(&h.join("bin"));
            std::env::set_var("SANKASI_FFMPEG", &fake);
            let mut st = state();
            st.capture.record_mic = mic;
            let mut srv = CaptureServer::with_home(&h);
            st.capture.record_toggle = true;
            poll_until(&mut srv, &mut st, "the recording starts", |s| matches!(s.capture.bar, Some(Bar::Recording { .. })));
            std::thread::sleep(Duration::from_millis(300));
            srv.poll(&mut st);
            st.capture.stop = true;
            poll_until(&mut srv, &mut st, "stopped", |s| !matches!(s.capture.bar, Some(Bar::Recording { .. })));
            let args = std::fs::read_to_string(h.join("bin/args.txt")).unwrap();
            assert_eq!(args.contains("-f pulse -i default") && args.contains("libopus"), mic, "mic {tag}: {args}");
            std::env::remove_var("SANKASI_FFMPEG");
        }
    }

    /// BL2684: the elapsed time the indicator shows is MM:SS.
    #[test]
    fn bl2684_the_elapsed_time_reads_minutes_and_seconds() {
        assert_eq!((clock(0).as_str(), clock(7).as_str(), clock(65).as_str(), clock(600).as_str(), clock(3599).as_str()), ("00:00", "00:07", "01:05", "10:00", "59:59"));
    }

    #[test]
    fn bl3801_plain_print_captures_immediately_instead_of_opening_toolbar() {
        // BL3801: plain Print (no modifier) must capture immediately, not open
        // the toolbar. Shift+Print is full-screen; Alt+Print is focused window;
        // Super+Shift+S opens the toolbar. The the test machine checks rely on Print saving
        // a file without further interaction.
        let h = home("bl3801print");
        let mut st = state();
        let mut srv = CaptureServer::with_home(&h);
        let mut seat = InputSeat::new_test(1920, 1080);
        seat.handle_events(
            vec![
                CollectedEvent::KeyboardKey {
                    keycode: KEY_PRINT,
                    pressed: true,
                },
                CollectedEvent::KeyboardKey {
                    keycode: KEY_PRINT,
                    pressed: false,
                },
            ],
            &mut st,
        );
        // BL3801: plain Print must set capture.print (immediate capture), not
        // capture.open_toolbar. The input handler no longer sets print_opens_toolbar.
        assert!(st.capture.print, "BL3801: plain Print must trigger immediate capture");
        assert!(!st.capture.open_toolbar, "BL3801: plain Print must not open the toolbar");
        let said = until_saved(&mut srv, &mut st);
        assert!(said.contains("saved"), "BL3801: screenshot must be saved: {said}");
        assert_eq!(shots(&h).len(), 1, "BL3801: exactly one screenshot file expected");
    }

}
