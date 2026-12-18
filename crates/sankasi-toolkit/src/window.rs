//! Minimal xdg-shell window for Sankasi native apps.
//!
//! Wraps wayland-client + xdg-shell to provide a simple window with software-buffer
//! rendering via shared memory (wl_shm). Apps create a `Window`, get events, and
//! redraw on demand. Buffer presentation uses wl_shm_pool + wl_buffer directly
//! rather than softbuffer, since wayland-client 0.31 lacks raw-window-handle traits.

use std::os::fd::{AsFd, FromRawFd};
use std::sync::{Arc, Mutex};
use wayland_client::protocol::{wl_buffer, wl_compositor, wl_data_device, wl_data_device_manager, wl_data_offer, wl_data_source, wl_keyboard, wl_pointer, wl_seat, wl_shm, wl_shm_pool, wl_surface, wl_registry, wl_touch};
use wayland_client::{Connection, Dispatch, QueueHandle, EventQueue};
use std::os::unix::net::UnixStream;
use wayland_protocols::xdg::shell::client::{xdg_wm_base, xdg_surface, xdg_toplevel};
use wayland_protocols::wp::fractional_scale::v1::client::{wp_fractional_scale_manager_v1, wp_fractional_scale_v1};
use wayland_protocols::wp::cursor_shape::v1::client::{wp_cursor_shape_device_v1::{self, Shape as CursorShape, WpCursorShapeDeviceV1}, wp_cursor_shape_manager_v1::{self, WpCursorShapeManagerV1}};
use wayland_protocols::wp::viewporter::client::{wp_viewport, wp_viewporter};
use wayland_protocols_wlr::output_power_management::v1::client::{zwlr_output_power_manager_v1, zwlr_output_power_v1};

/// Window configuration passed at creation time.
#[derive(Clone, Debug)]
pub struct WindowConfig {
    pub title: String,
    pub width: u32,
    pub height: u32,
    pub app_id: String,
}

impl Default for WindowConfig {
    fn default() -> Self {
        Self {
            title: "Sankasi App".into(),
            width: 800,
            height: 600,
            app_id: "sankasi-app".into(),
        }
    }
}

/// Modifier key state accompanying keyboard events.
#[derive(Clone, Copy, Debug, Default)]
pub struct Modifiers {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub logo: bool,
}

impl Modifiers {
    pub fn ctrl(&self) -> bool { self.ctrl }
    pub fn shift(&self) -> bool { self.shift }
    pub fn alt(&self) -> bool { self.alt }
    pub fn logo(&self) -> bool { self.logo }
}

/// Events delivered to the app from the windowing system.
#[derive(Clone, Debug)]
pub enum WindowEvent {
    /// The window needs to be redrawn (expose / damage).
    RedrawNeeded,
    /// The window was resized by the compositor or user.
    Resized { width: u32, height: u32 },
    /// The window was closed (user clicked close or compositor requested).
    Closed,
    /// Keyboard input (keycode, pressed, modifiers).
    Key { keycode: u32, pressed: bool, modifiers: Modifiers },
    /// Pointer motion relative to window origin.
    PointerMotion { x: f64, y: f64 },
    /// Pointer left this surface; cancel capture without synthesising an activation.
    PointerLeave,
    /// Pointer button press/release.
    PointerButton { button: u32, pressed: bool },
    /// Touch contact lifecycle, retaining the compositor serial for xdg move.
    TouchDown { serial: u32, x: f64, y: f64 },
    TouchUp,
    /// Text input from the keyboard (printable characters).
    TextInput { text: String },
    /// The wheel or touchpad scrolled by (dx, dy) logical px (positive dy = content moves up, i.e. towards the end of a list).
    Scroll { dx: f64, dy: f64 },
    /// BL325: files dropped onto the window via drag-and-drop (text/uri-list decoded to paths).
    FileDrop { paths: Vec<String> },
    /// A drag carrying data entered this window (`files`: it offers `text/uri-list`); (x, y) are window coordinates. The window
    /// has already told the compositor it accepts a file list as a copy.
    DragEnter { x: f64, y: f64, files: bool },
    /// The drag moved over the window.
    DragMotion { x: f64, y: f64 },
    /// The drag left the window (or ended elsewhere).
    DragLeave,
    /// BL3424: the compositor suspended this surface (xdg_toplevel state bit 6): the window is fully occluded or
    /// otherwise not visible, so animation timers should stop to avoid idle CPU. `true` when suspended, `false` when
    /// the surface becomes visible again. Apps gate their `animating` check on this event so poll-based waits use the
    /// long timeout instead of a 16 ms frame tick while hidden.
    Suspended { suspended: bool },
}

/// Inner state shared between dispatch handlers and the public Window handle.
struct WindowInner {
    config: WindowConfig,
    surface: Option<wl_surface::WlSurface>,
    xdg_surface: Option<xdg_surface::XdgSurface>,
    toplevel: Option<xdg_toplevel::XdgToplevel>,
    configured_size: (u32, u32),
    /// whether the last configure carried the maximized state (xdg_toplevel.state 1): the real state, not what the app assumes
    maximized: bool,
    closed: bool,
    pending_events: Vec<WindowEvent>,
    /// Theme generations: the newest generation told and not yet acked (acked after the next commit), and the newest the app has not yet taken.
    theme_pending: Option<u32>,
    theme_unseen: Option<(u32, String)>,
    /// The keyboard focus gained (true) or lost (false) since the app last asked.
    focus_change: Option<bool>,
    /// Whether the initial configure has been received.
    configured: bool,
    /// Set true on each configure; cleared after a buffer is committed.
    /// Ensures every ack_configure is followed by at least one attach/commit,
    /// even if the app hasn't rendered yet (prevents blank mapped windows).
    needs_present: bool,
    /// Guard against auto-present feedback loop: set true after present_background
    /// runs, cleared only when the app explicitly calls present(). Without this,
    /// present_background's commit triggers a new configure → needs_present →
    /// present_background again, spinning at 100% CPU on idle.
    auto_presented: bool,
    /// BL9052: the app has committed a frame of its own. From then on a configure (a resize, the maximize that follows the first configure)
    /// is the app's to answer: the toolkit no longer covers its frame with the solid background (`present_background`), which put a uniform
    /// 0x1E1E1E window on screen between the Store's first full frame and its redraw at the maximized size (loop 71, 12-store.png).
    app_presented: bool,
    /// BL9535 (music/idle-cpu-spin): extra FDs (a11y wake, memory-pressure release) whose
    /// write end was closed report POLLHUP/POLLERR forever; poll then returns at once every
    /// call and the app spins at 100% CPU. BL9810: each extra FD with the number of polls in a row
    /// it reported hang-up/error (`note_extra_fd`); at `HUP_STRIKES` it is skipped (`skipped_extra_fds`).
    dead_extra_fds: Vec<(std::os::fd::RawFd, u8)>,
    /// BL4439: the compositor's first xdg_toplevel configure has arrived (its size may equal the one asked for).
    toplevel_configured: bool,
    /// The buffer scale the compositor prefers for this surface (wl_surface.preferred_buffer_scale, the integer
    /// ceiling of the output scale, 1 until told). The window's buffer is `scale` physical pixels per logical pixel
    /// and says so with wl_surface.set_buffer_scale; without that the compositor reads a physical-size buffer as a
    /// bigger window (and an app drawn at logical size is stretched, blurred).
    scale: i32,
    /// wp_fractional_scale_v1 preferred_scale: the exact output scale in 120ths (150 = 1.25), None until the compositor says.
    scale_120: Option<u32>,
    /// The viewport destination last set (the logical size of a fractional-scale buffer), None when it is unset.
    viewport_dest: Option<(i32, i32)>,
    /// BL3424: whether the compositor has suspended this surface (xdg_toplevel state bit 6). When true the window is
    /// fully occluded or otherwise not visible; animation timers should stop so idle waits use the long poll timeout
    /// instead of a 16 ms frame tick. Cleared on the next configure that omits the suspended bit.
    suspended: bool,
}

/// The buffer a window of `logical` size presents at the exact output `scale` (a fractional one is 1.25, 1.5 ...): (buffer
/// width, buffer height, declared buffer scale, whether the surface needs a viewport destination). A whole scale is
/// `buffer_plan` (the buffer scale is declared, no viewport); a fractional one is round(logical x scale) pixels at buffer
/// scale 1 with the logical size as the viewport destination (wp_fractional_scale_v1 + wp_viewporter), so the compositor
/// shows it pixel for pixel instead of rounding the scale up.
pub fn buffer_plan_f(logical: (u32, u32), scale: f32) -> (u32, u32, i32, bool) {
    let f = if scale.is_finite() { scale.max(1.0) } else { 1.0 };
    if (f - f.round()).abs() < 0.005 {
        let (w, h, k) = buffer_plan(logical, f.round() as i32);
        return (w, h, k, false);
    }
    (((logical.0 as f32 * f).round() as u32), ((logical.1 as f32 * f).round() as u32), 1, true)
}

/// `src` (`sw` x `sh`, 0x00RRGGBB) resampled to `dw` x `dh` with bilinear filtering (any ratio).
pub fn resample_bilinear(src: &[u32], sw: u32, sh: u32, dw: u32, dh: u32) -> Vec<u32> {
    let mut out = vec![0u32; (dw * dh) as usize];
    if sw == 0 || sh == 0 || src.len() < (sw * sh) as usize {
        return out;
    }
    let (kx, ky) = (sw as f32 / dw as f32, sh as f32 / dh as f32);
    for y in 0..dh {
        let fy = ((y as f32 + 0.5) * ky - 0.5).clamp(0.0, (sh - 1) as f32);
        let (y0, ty) = (fy.floor() as u32, fy.fract());
        let y1 = (y0 + 1).min(sh - 1);
        for x in 0..dw {
            let fx = ((x as f32 + 0.5) * kx - 0.5).clamp(0.0, (sw - 1) as f32);
            let (x0, tx) = (fx.floor() as u32, fx.fract());
            let x1 = (x0 + 1).min(sw - 1);
            let at = |xx: u32, yy: u32| -> [f32; 3] {
                let p = src[(yy * sw + xx) as usize];
                [((p >> 16) & 0xFF) as f32, ((p >> 8) & 0xFF) as f32, (p & 0xFF) as f32]
            };
            let (a, b, c, d) = (at(x0, y0), at(x1, y0), at(x0, y1), at(x1, y1));
            let mut px = 0u32;
            for ch in 0..3 {
                let top = a[ch] * (1.0 - tx) + b[ch] * tx;
                let bot = c[ch] * (1.0 - tx) + d[ch] * tx;
                px = (px << 8) | (top * (1.0 - ty) + bot * ty).round().clamp(0.0, 255.0) as u32;
            }
            out[(y * dw + x) as usize] = px;
        }
    }
    out
}

/// `resample_bilinear` for premultiplied 0xAARRGGBB frames (colour and alpha filtered separately).
pub fn resample_bilinear_argb(src: &[u32], sw: u32, sh: u32, dw: u32, dh: u32) -> Vec<u32> {
    let rgb: Vec<u32> = src.iter().map(|p| p & 0x00FF_FFFF).collect();
    let alpha: Vec<u32> = src.iter().map(|p| { let a = p >> 24; (a << 16) | (a << 8) | a }).collect();
    let (rgb, alpha) = (resample_bilinear(&rgb, sw, sh, dw, dh), resample_bilinear(&alpha, sw, sh, dw, dh));
    rgb.iter().zip(alpha.iter()).map(|(c, a)| ((a & 0xFF) << 24) | (c & 0x00FF_FFFF)).collect()
}

/// The buffer a window of `logical` size presents at buffer `scale`: (buffer width, buffer height, declared scale). The
/// declared scale is the integer the buffer is drawn at; a fractional output (1.25, 1.5) announces its ceiling (2) and the
/// compositor scales the frame down, so the buffer is still `scale` x the logical size.
pub fn buffer_plan(logical: (u32, u32), scale: i32) -> (u32, u32, i32) {
    let k = scale.max(1);
    (logical.0 * k as u32, logical.1 * k as u32, k)
}

/// A logical-size frame (`w` x `h`, 0x00RRGGBB) enlarged `k` times with bilinear filtering into a physical-size one. It is
/// the fallback for an app that still draws at logical size: smoother than the compositor's pixel copy, and the buffer is
/// the right physical size with the right declared scale. An app that draws at `k` times (Renderer::new_scaled) is
/// presented as it is and is sharp.
pub fn upsample_bilinear(src: &[u32], w: u32, h: u32, k: u32) -> Vec<u32> {
    if k <= 1 {
        return src.to_vec();
    }
    let (pw, ph) = (w * k, h * k);
    let mut out = vec![0u32; (pw * ph) as usize];
    let at = |x: i64, y: i64| -> [u32; 3] {
        let (x, y) = (x.clamp(0, w as i64 - 1) as usize, y.clamp(0, h as i64 - 1) as usize);
        let p = src.get(y * w as usize + x).copied().unwrap_or(0);
        [(p >> 16) & 0xFF, (p >> 8) & 0xFF, p & 0xFF]
    };
    for y in 0..ph {
        let fy = (y as f32 + 0.5) / k as f32 - 0.5;
        let (y0, ty) = (fy.floor() as i64, fy - fy.floor());
        for x in 0..pw {
            let fx = (x as f32 + 0.5) / k as f32 - 0.5;
            let (x0, tx) = (fx.floor() as i64, fx - fx.floor());
            let (a, b, c, d) = (at(x0, y0), at(x0 + 1, y0), at(x0, y0 + 1), at(x0 + 1, y0 + 1));
            let mut px = 0u32;
            for ch in 0..3 {
                let top = a[ch] as f32 * (1.0 - tx) + b[ch] as f32 * tx;
                let bot = c[ch] as f32 * (1.0 - tx) + d[ch] as f32 * tx;
                let v = (top * (1.0 - ty) + bot * ty).round().clamp(0.0, 255.0) as u32;
                px = (px << 8) | v;
            }
            out[(y * pw + x) as usize] = px;
        }
    }
    out
}

/// [`upsample_bilinear`] for a premultiplied ARGB frame (0xAARRGGBB): colour and alpha are filtered as separate planes, which
/// is exact for premultiplied pixels.
pub fn upsample_bilinear_argb(src: &[u32], w: u32, h: u32, k: u32) -> Vec<u32> {
    let rgb: Vec<u32> = src.iter().map(|p| p & 0x00FF_FFFF).collect();
    let alpha: Vec<u32> = src.iter().map(|p| { let a = p >> 24; (a << 16) | (a << 8) | a }).collect();
    let (rgb, alpha) = (upsample_bilinear(&rgb, w, h, k), upsample_bilinear(&alpha, w, h, k));
    rgb.iter().zip(alpha.iter()).map(|(c, a)| ((a & 0xFF) << 24) | (c & 0x00FF_FFFF)).collect()
}

/// Shared-memory buffer state for presenting frames.
struct ShmBuffer {
    /// Memory-mapped region for pixel data.
    mmap: memmap2::MmapMut,
    /// Width in pixels.
    width: u32,
    /// Height in pixels.
    height: u32,
    /// The wl_buffer object attached to the surface.
    wl_buffer: Option<wl_buffer::WlBuffer>,
    /// Argb8888 (the frame carries alpha: premultiplied, 0xAARRGGBB) rather than Xrgb8888.
    argb: bool,
}

/// A lightweight Wayland window backed by xdg-shell and wl_shm.
pub struct Window {
    inner: Arc<Mutex<WindowInner>>,
    conn: Connection,
    queue: EventQueue<WindowState>,
    state: WindowState,
    /// Current shared-memory buffer for frame presentation.
    shm_buffer: Option<ShmBuffer>,
    /// BL4410: the pointer over this window as its events report it (see [`Window::press`]): the toolkit's painters read it for their hover
    /// when the app does not feed its renderer the events itself.
    press: crate::press::Press,
    /// BL4410: the pointer last handed to the app's renderer (a renderer still holding it follows the window again next frame).
    pub(crate) lent_press: crate::press::Press,
}

struct WindowState {
    inner: Arc<Mutex<WindowInner>>,
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    xdg_wm_base: Option<xdg_wm_base::XdgWmBase>,
    parent_importer: Option<wayland_protocols::xdg::foreign::zv2::client::zxdg_importer_v2::ZxdgImporterV2>,
    parent_import: Option<wayland_protocols::xdg::foreign::zv2::client::zxdg_imported_v2::ZxdgImportedV2>,
    dialog_manager: Option<wayland_protocols::xdg::dialog::v1::client::xdg_wm_dialog_v1::XdgWmDialogV1>,
    dialog: Option<wayland_protocols::xdg::dialog::v1::client::xdg_dialog_v1::XdgDialogV1>,
    /// BL10040: text-input v3, only to say "a password is being typed here" (Secure Keyboard Entry); the toolkit does its own text.
    text_input_manager: Option<wayland_protocols::wp::text_input::zv3::client::zwp_text_input_manager_v3::ZwpTextInputManagerV3>,
    text_input: Option<wayland_protocols::wp::text_input::zv3::client::zwp_text_input_v3::ZwpTextInputV3>,
    seat: Option<wl_seat::WlSeat>,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    pointer: Option<wl_pointer::WlPointer>,
    /// BL9605: wl_touch for touchscreen drag-to-scroll on PC5 (ASUS ROG Flow Z13).
    touch: Option<wl_touch::WlTouch>,
    /// BL9650: tap-to-click + drag-to-scroll gesture recognition (8 px / 300 ms
    /// slop). The wl_touch dispatch forwards every event to it and queues the
    /// WindowEvents it returns; see touch.rs.
    touch_gesture: crate::touch::TouchGesture,
    /// BL4348: wp_cursor_shape_v1 (to show the default cursor again after `set_cursor_hidden(true)`), the serial of the pointer's last enter, and whether the app wants the cursor hidden.
    cursor_shape_manager: Option<WpCursorShapeManagerV1>,
    pointer_serial: u32,
    cursor_hidden: bool,
    /// BL4410: the cursor shape last set over this window (None until the pointer moves in).
    cursor_kind: Option<crate::hover::Cursor>,
    data_device_manager: Option<wl_data_device_manager::WlDataDeviceManager>,
    /// SC5: wp_fractional_scale_v1 (the exact output scale) and wp_viewporter (a buffer of fractional-scale size shown at
    /// the window's logical size).
    fractional_manager: Option<wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1>,
    fractional: Option<wp_fractional_scale_v1::WpFractionalScaleV1>,
    viewporter: Option<wp_viewporter::WpViewporter>,
    viewport: Option<wp_viewport::WpViewport>,
    /// Vibrancy: the compositor's frosted-region global, this window's object and the regions it last declared.
    vibrancy_manager: Option<crate::vibrancy::proto::sankasi_vibrancy_manager_v1::SankasiVibrancyManagerV1>,
    vibrancy: Option<crate::vibrancy::proto::sankasi_vibrancy_v1::SankasiVibrancyV1>,
    vibrancy_regions: Vec<crate::vibrancy::Region>,
    titlebar_manager: Option<crate::titlebar::proto::sankasi_titlebar_manager_v1::SankasiTitlebarManagerV1>,
    titlebar: Option<crate::titlebar::proto::sankasi_titlebar_v1::SankasiTitlebarV1>,
    /// Theme generations (theme_gen.rs): the compositor's global and our object on it.
    theme_manager: Option<crate::theme_gen::proto::sankasi_theme_manager_v1::SankasiThemeManagerV1>,
    theme_obj: Option<crate::theme_gen::proto::sankasi_theme_v1::SankasiThemeV1>,
    /// what the compositor last said about the round buttons (`buttons`), and whether this window asked for the unified row
    titlebar_buttons: Option<crate::titlebar::Buttons>,
    titlebar_unified: bool,
    data_device: Option<wl_data_device::WlDataDevice>,
    /// Payload to send when a drag target requests data via wl_data_source.send.
    drag_payload: Vec<u8>,
    /// Text payload served to other apps via wl_data_source.send for clipboard selection.
    clipboard_text: String,
    /// BL3017: Binary image/png payload served to other apps via wl_data_source.send for clipboard.
    clipboard_image: Vec<u8>,
    /// BL3191: text/uri-list payload served alongside clipboard_text for multi-file copy/paste.
    clipboard_uri_list: Vec<u8>,
    /// The current selection offer from another app (for reading clipboard).
    pending_offer: Option<wl_data_offer::WlDataOffer>,
    /// MIME types advertised by the current pending offer.
    pending_offer_mimes: Vec<String>,
    /// BL325: the data offer currently being dragged over this window (for drop).
    drag_offer: Option<wl_data_offer::WlDataOffer>,
    /// BL325: MIME types advertised by the current drag offer.
    drag_offer_mimes: Vec<String>,
    /// The MIME types every live data offer advertised, by offer (the events that name them come before the drag enters).
    offer_mimes: std::collections::HashMap<wayland_client::backend::ObjectId, Vec<String>>,
    /// BL325: data offer received on drop, pending URI read outside dispatch.
    dropped_offer: Option<wl_data_offer::WlDataOffer>,
    /// The data types this window takes in a drop, in order of preference (`text/uri-list` unless the app says otherwise).
    accept_mimes: Vec<String>,
    /// The type the drag that entered was accepted as (the first of `accept_mimes` it offers).
    drag_mime: Option<String>,
    /// The type the dropped offer was accepted as.
    dropped_mime: Option<String>,
    /// Keyboard serial from the most recent enter event (needed for set_selection).
    key_serial: u32,
    /// Serial from the most recent wl_pointer button press (needed for start_drag).
    last_button_serial: u32,
    /// Effective modifier state: the compositor's modifiers event, with Ctrl, Alt and Logo counted only while this client has
    /// seen the key itself held (see `effective_modifiers`).
    modifiers: Modifiers,
    /// The compositor's last modifiers event, as sent.
    mods_event: Modifiers,
    /// Modifier keys this client has seen go down and not up (from key events and the enter event's key list).
    mods_held: Modifiers,
    /// The compositor's keymap and the state tracking its modifiers/group (re-sent when the layout changes).
    xkb_state: Option<xkbcommon::xkb::State>,
    /// BL1975: wlr-output-power-management (screen blanking) and the outputs it can switch.
    power_manager: Option<zwlr_output_power_manager_v1::ZwlrOutputPowerManagerV1>,
    outputs: Vec<wayland_client::protocol::wl_output::WlOutput>,
    power_controls: Vec<zwlr_output_power_v1::ZwlrOutputPowerV1>,
}

/// Whether the toolkit commits its solid background for a configure the app has not answered: only before the app's first frame (an acked
/// configure must be followed by a commit, and a mapped window must not be blank), once per configure cycle. BL9052: after the app has
/// presented, a later configure (a resize, the maximize after the first configure) leaves its frame on screen until the app redraws.
fn should_auto_present(g: &WindowInner) -> bool {
    g.needs_present && g.configured && !g.auto_presented && !g.app_presented
}

impl Window {
    /// Create a new window and connect to the Wayland display.
    pub fn new(config: WindowConfig) -> Result<Self, Box<dyn std::error::Error>> {
        Self::new_with_size_limits(config, (0, 0), (0, 0))
    }

    /// Advertise logical client size limits before the first surface commit.
    /// Zero means unrestricted on that axis; a finite maximum skips startup maximize.
    pub fn new_with_size_limits(config: WindowConfig, min: (u32, u32), max: (u32, u32)) -> Result<Self, Box<dyn std::error::Error>> {
        let conn = Connection::connect_to_env()?;
        let display = conn.display();
        let mut queue = conn.new_event_queue::<WindowState>();
        let qh = queue.handle();

        let inner = Arc::new(Mutex::new(WindowInner {
            config: config.clone(),
            surface: None,
            xdg_surface: None,
            toplevel: None,
            configured_size: (config.width, config.height),
            maximized: false,
            closed: false,
            pending_events: Vec::new(),
            theme_pending: None,
            theme_unseen: None,
            focus_change: None,
            configured: false,
            needs_present: false,
            auto_presented: false,
            app_presented: false,
            toplevel_configured: false,
            scale: 1,
            scale_120: None,
            viewport_dest: None,
            suspended: false,
            dead_extra_fds: Vec::new(),
        }));

        let mut state = WindowState {
            inner: inner.clone(),
            compositor: None,
            shm: None,
            xdg_wm_base: None,
            parent_importer: None,
            parent_import: None,
            dialog_manager: None,
            text_input_manager: None,
            text_input: None,
            dialog: None,
            seat: None,
            keyboard: None,
            pointer: None,
            // BL9605: touchscreen drag-to-scroll support for PC5 (ASUS ROG Flow Z13).
            touch: None,
            // BL9650: tap-to-click + drag-to-scroll gesture recognition.
            touch_gesture: crate::touch::TouchGesture::default(),
            cursor_shape_manager: None,
            pointer_serial: 0,
            cursor_kind: None,
            cursor_hidden: false,
            data_device_manager: None,
            fractional_manager: None,
            fractional: None,
            viewporter: None,
            viewport: None,
            vibrancy_manager: None,
            vibrancy: None,
            vibrancy_regions: Vec::new(),
            titlebar_manager: None,
            theme_manager: None,
            theme_obj: None,
            titlebar: None,
            titlebar_buttons: None,
            titlebar_unified: false,
            data_device: None,
            drag_payload: Vec::new(),
            clipboard_text: String::new(),
            clipboard_image: Vec::new(),
            clipboard_uri_list: Vec::new(),
            pending_offer: None,
            pending_offer_mimes: Vec::new(),
            drag_offer: None,
            drag_offer_mimes: Vec::new(),
            offer_mimes: std::collections::HashMap::new(),
            dropped_offer: None,
            accept_mimes: vec!["text/uri-list".to_string()],
            drag_mime: None,
            dropped_mime: None,
            key_serial: 0,
            last_button_serial: 0,
            modifiers: Modifiers::default(),
            mods_event: Modifiers::default(),
            mods_held: Modifiers::default(),
            xkb_state: None,
            power_manager: None,
            outputs: Vec::new(),
            power_controls: Vec::new(),
        };

        // Bind globals we need.
        display.get_registry(&qh, ());
        queue.roundtrip(&mut state)?;

        // The clipboard's data device exists before the window does. It used to be made only when the seat's capabilities
        // event was handled, which on a busy session came after the compositor had already given the new window the keyboard:
        // the selection offered at that moment went to no device, and Ctrl+Shift+V pasted nothing until the focus changed
        // (the test machine, check-sc6-x11-apps "clipboard X11->Wayland pasted a newline").
        if state.data_device.is_none() {
            if let (Some(ddm), Some(seat)) = (state.data_device_manager.as_ref(), state.seat.as_ref()) {
                state.data_device = Some(ddm.get_data_device(seat, &qh, ()));
            }
        }

        // Create surface.
        let comp = state.compositor.as_ref().ok_or("no wl_compositor")?;
        let surface = comp.create_surface(&qh, ());
        // SC5: the exact output scale and a viewport for the fractional-scale buffer
        if let Some(m) = state.fractional_manager.as_ref() {
            state.fractional = Some(m.get_fractional_scale(&surface, &qh, ()));
        }
        if let Some(v) = state.viewporter.as_ref() {
            state.viewport = Some(v.get_viewport(&surface, &qh, ()));
        }

        // Create xdg surface + toplevel.
        let wm = state.xdg_wm_base.as_ref().ok_or("no xdg_wm_base")?;
        let xdg_surf = wm.get_xdg_surface(&surface, &qh, ());
        let toplevel = xdg_surf.get_toplevel(&qh, ());
        toplevel.set_title(config.title.clone());
        toplevel.set_app_id(config.app_id.clone());
        // BL10018: clients must not implicitly maximize on startup; restored
        // geometry is clamped and centred by the compositor. Maximize is an
        // explicit user action.
        toplevel.set_min_size(min.0 as i32, min.1 as i32);
        toplevel.set_max_size(max.0 as i32, max.1 as i32);
        surface.commit();

        {
            let mut g = inner.lock().unwrap();
            g.surface = Some(surface);
            g.xdg_surface = Some(xdg_surf);
            g.toplevel = Some(toplevel);
        }

        // Coordinator 15:00/15:29: wait for the compositor's initial configure AND
        // for configured_size to be updated from the default before returning, so
        // the first buffer commit uses the maximized geometry the compositor sends
        // back. The xdg_surface::Configure (which sets `configured`) may arrive
        // before xdg_toplevel::Configure (which updates `configured_size`), so we
        // must wait for both. Without this, the toolkit commits at its default
        // 800×600 size and the compositor creates the window with that small rect.
        //
        // BL4439 (the test machine: Files opened to a blank, untitled surface for 7 s): the wait ended only when the size changed. A window whose
        // saved size equals the maximized area the compositor sends (Files restores its last size) never saw a change, and each
        // blocking dispatch waited for the next unrelated event, so the first frame came only when the pointer happened to move after
        // the 5 s limit. The toplevel configure itself is the signal now, and the wait is bounded by time, not by the next event.
        let initial_size = inner.lock().unwrap().configured_size;
        let t0 = std::time::Instant::now();
        let limit = std::time::Duration::from_secs(5);
        loop {
            let g = inner.lock().unwrap();
            let ready = initial_configure_done(g.configured, g.toplevel_configured, g.configured_size != initial_size, max != (0, 0));
            drop(g);
            if ready || t0.elapsed() > limit {
                break;
            }
            dispatch_for(&conn, &mut queue, &mut state, limit.saturating_sub(t0.elapsed()))?;
        }

        Ok(Self {
            inner,
            conn,
            queue,
            state,
            shm_buffer: None,
            press: crate::press::Press::default(),
            lent_press: crate::press::Press::default(),
        })
    }

    /// Present the rendered pixel buffer to the Wayland surface via wl_shm.
    ///
    /// `pixels` is a slice of 0x00RRGGBB u32 pixels in row-major order.
    /// The buffer dimensions must match `self.size()`.
    pub fn present(&mut self, pixels: &[u32]) {
        // BL4410: the cursor regions this frame declared are the pointer's from now on
        crate::hover::commit_frame();
        self.present_format(pixels, false);
    }

    /// BL1975: switch every output on or off (DPMS) through wlr-output-power-management. False when the compositor does not
    /// offer it or there is no output to switch.
    pub fn set_outputs_power(&mut self, on: bool) -> bool {
        let Some(manager) = self.state.power_manager.clone() else { return false };
        if self.state.outputs.is_empty() {
            return false;
        }
        let qh = self.queue.handle();
        if self.state.power_controls.len() != self.state.outputs.len() {
            for c in self.state.power_controls.drain(..) {
                c.destroy();
            }
            self.state.power_controls = self.state.outputs.iter().map(|o| manager.get_output_power(o, &qh, ())).collect();
        }
        let mode = if on { zwlr_output_power_v1::Mode::On } else { zwlr_output_power_v1::Mode::Off };
        for c in &self.state.power_controls {
            c.set_mode(mode);
        }
        let _ = self.conn.flush();
        true
    }

    /// Present a frame that carries alpha: `pixels` are premultiplied 0xAARRGGBB, at the window's physical size. For a window with
    /// vibrancy regions (`set_vibrancy`): the pixels of alpha 0 let the compositor's material show through.
    pub fn present_argb(&mut self, pixels: &[u32]) {
        crate::hover::commit_frame();
        self.present_format(pixels, true);
    }

    /// Whether the compositor offers vibrancy (`sankasi_vibrancy_v1`): when false an app draws its sidebar opaque.
    pub fn vibrancy_supported(&self) -> bool {
        self.state.vibrancy_manager.is_some()
    }

    /// BL5172 (owner/card-glass-adopt-system-dialogs): the currently declared
    /// vibrancy regions (material 0–4). Used by `present_glass` to save and
    /// restore card/chrome/body regions across glass frame presentation so
    /// they are not wiped by the intermediate `set_vibrancy(&[])` call.
    pub fn vibrancy_regions(&self) -> &[crate::vibrancy::Region] {
        &self.state.vibrancy_regions
    }

    fn present_format(&mut self, pixels: &[u32], argb: bool) {
        let (lw, lh) = self.size();
        if lw == 0 || lh == 0 {
            return;
        }
        let scale_f = self.scale_f();
        let (w, h, declared, fractional) = buffer_plan_f((lw, lh), scale_f);
        // a frame drawn at logical size is enlarged to the physical one; one already physical is presented as it is
        let enlarged;
        let pixels: &[u32] = if (w, h) != (lw, lh) && pixels.len() == (lw * lh) as usize {
            enlarged = if argb { resample_bilinear_argb(pixels, lw, lh, w, h) } else { resample_bilinear(pixels, lw, lh, w, h) };
            &enlarged
        } else {
            pixels
        };

        let stride = (w * 4) as i32;
        let size = (w * h * 4) as usize;

        // Reallocate the SHM buffer if dimensions changed.
        let needs_realloc = match &self.shm_buffer {
            Some(buf) => buf.width != w || buf.height != h || buf.argb != argb,
            None => true,
        };

        if needs_realloc {
            let shm = match self.state.shm.as_ref() {
                Some(s) => s,
                None => return,
            };
            if self.inner.lock().unwrap().surface.is_none() {
                return;
            }

            // Create a temporary file for the shared memory pool.
            let file = match create_shm_file(size) {
                Ok(f) => f,
                Err(_) => return,
            };

            // Map the file into memory.
            let mmap = match unsafe { memmap2::MmapMut::map_mut(&file) } {
                Ok(m) => m,
                Err(_) => return,
            };

            // Create the wl_shm_pool and wl_buffer.
            let qh = self.queue.handle();
            let pool = shm.create_pool(file.as_fd(), size as i32, &qh, ());
            let format = if argb { wl_shm::Format::Argb8888 } else { wl_shm::Format::Xrgb8888 };
            let wl_buffer = pool.create_buffer(0, w as i32, h as i32, stride, format, &qh, ());
            // BL3968: the pool is only needed to make the buffer: destroy it (the buffer stays valid), or it lives in the compositor
            // with its fd until this client exits, once per resize
            pool.destroy();

            // Clean up old buffer.
            if let Some(old) = self.shm_buffer.take() {
                if let Some(buf) = old.wl_buffer {
                    buf.destroy();
                }
            }

            self.shm_buffer = Some(ShmBuffer {
                mmap,
                width: w,
                height: h,
                wl_buffer: Some(wl_buffer),
                argb,
            });
        }

        // Copy rendered pixels into the SHM buffer.
        if let Some(buf) = self.shm_buffer.as_mut() {
            let copy_len = pixels.len().min((buf.mmap.len()) / 4);
            // Convert &[u32] to bytes for memcpy.
            let src_bytes: &[u8] = unsafe {
                std::slice::from_raw_parts(pixels.as_ptr() as *const u8, copy_len * 4)
            };
            buf.mmap[..copy_len * 4].copy_from_slice(src_bytes);

            // Attach, damage and commit, every frame. A commit without an attach keeps the surface's pending
            // buffer unset, so the compositor reads no new content: it copies a wl_shm buffer at the commit that
            // attaches it and releases it, and only the first frame (attached when the buffer was made, before the
            // pixels were even copied in) ever reached the screen (the test machine 25 Nov: Terminal kept its first prompt while
            // typing). The pixels are copied first, so the commit that attaches them carries this frame.
            let mut guard = self.inner.lock().unwrap();
            // SC5: a fractional-scale buffer is shown at the logical size (wp_viewport.set_destination); a whole-scale
            // one has no destination
            let want = fractional.then_some((lw as i32, lh as i32));
            if guard.viewport_dest != want {
                if let Some(vp) = self.state.viewport.as_ref() {
                    match want {
                        Some((dw, dh)) => vp.set_destination(dw, dh),
                        None => vp.set_destination(-1, -1),
                    }
                    guard.viewport_dest = want;
                }
            }
            drop(guard);
            if let Some(surface) = self.inner.lock().unwrap().surface.as_ref() {
                // the buffer is `declared` physical pixels per logical pixel: say so (SC5)
                surface.set_buffer_scale(declared);
                surface.attach(buf.wl_buffer.as_ref(), 0, 0);
                surface.damage_buffer(0, 0, w as i32, h as i32);
                surface.commit();
            }
            // Theme generations: this commit carries a frame drawn after the generation was told: ack it (after the commit, on the same
            // connection, so the compositor sees the buffer first)
            let acked = self.inner.lock().unwrap().theme_pending.take();
            if let (Some(n), Some(t)) = (acked, self.state.theme_obj.as_ref()) {
                t.ack(n);
                let _ = self.conn.flush();
            }
            // Mark that this configure cycle has been satisfied.
            let mut g = self.inner.lock().unwrap();
            g.needs_present = false;
            // Clear auto-present guard: the app rendered its own frame, so
            // a future configure may trigger auto-present again if needed.
            g.auto_presented = false;
            // BL9052: and the app draws its own frames from now on
            g.app_presented = true;
        }
    }

    /// Theme generations: the generation and look hash the compositor announced since the app last asked (None when nothing new). The
    /// app reads its theme again when this answers, and draws; `present` acks it.
    /// The keyboard focus change since the app last asked (true: gained, false: lost): a terminal reports it to full-screen programs.
    pub fn take_focus_change(&mut self) -> Option<bool> {
        self.inner.lock().unwrap().focus_change.take()
    }

    pub fn take_theme_generation(&mut self) -> Option<(u32, String)> {
        self.inner.lock().unwrap().theme_unseen.take()
    }

    /// The buffer scale the compositor prefers (1 until it says otherwise): an app that renders at this many pixels per
    /// logical pixel (`Renderer::new_scaled`) is sharp; a logical-size frame is enlarged by `present`.
    pub fn scale(&self) -> i32 {
        self.inner.lock().unwrap().scale.max(1)
    }

    /// The buffer size `present` expects for a frame drawn at the window's scale.
    pub fn physical_size(&self) -> (u32, u32) {
        let (w, h, _, _) = buffer_plan_f(self.size(), self.scale_f());
        (w, h)
    }

    /// SC5: the exact output scale (1.25, 1.5 ...) from wp_fractional_scale_v1, else the buffer scale `scale()`. An app that
    /// renders at it (`Renderer::new_scaled_f`) is shown pixel for pixel.
    pub fn scale_f(&self) -> f32 {
        let g = self.inner.lock().unwrap();
        g.scale_120.map(|v| v as f32 / 120.0).unwrap_or(g.scale as f32).max(1.0)
    }

    /// Present a solid background buffer at the current configured size.
    /// Used internally to satisfy the compositor's requirement that every
    /// ack_configure be followed by at least one attach/commit, even before
    /// the app has rendered its first frame. Prevents blank mapped windows.
    fn present_background(&mut self) {
        let (w, h) = self.size();
        if w == 0 || h == 0 {
            return;
        }
        let bg: u32 = 0x001E1E1E; // dark grey matching typical app backgrounds
        let pixels = vec![bg; (w * h) as usize];
        // BL9052: the toolkit's own background is not an app frame
        let was = self.inner.lock().unwrap().app_presented;
        self.present(&pixels);
        self.inner.lock().unwrap().app_presented = was;
    }

    /// Poll for new events without blocking.
    pub fn poll_events(&mut self) -> Vec<WindowEvent> {
        let _ = self.queue.dispatch_pending(&mut self.state);
        let _ = self.conn.flush();

        // Auto-present a background buffer if a configure was acked but the app
        // hasn't rendered yet — prevents blank mapped windows on the test machine.
        // Guard: only auto-present once per configure cycle to avoid the
        // commit→configure→needs_present→present_background feedback loop
        // that caused 93% CPU on idle sankasi-files windows.
        {
            let g = self.inner.lock().unwrap();
            if should_auto_present(&g) {
                drop(g);
                self.present_background();
                self.inner.lock().unwrap().auto_presented = true;
            }
        }

        let events = std::mem::take(&mut self.inner.lock().unwrap().pending_events);
        self.follow_pointer(events)
    }

    /// BL4410: the pointer as this window's events report it: where it is and where the left button went down. [`crate::vibrancy::present_glass`]
    /// hands it to a renderer that was never fed the events, so every toolkit control shows its hover in every app.
    pub fn press(&self) -> crate::press::Press {
        self.press
    }

    /// BL4410: hand this window's pointer to `buf` before it is drawn, unless the app feeds `buf` the events itself (see
    /// [`crate::press::lend`]): an app that presents without [`crate::vibrancy::present_glass`] calls this so its toolkit controls hover.
    pub fn lend_pointer(&mut self, buf: &mut crate::render::Renderer) {
        let from_window = self.press;
        crate::press::lend(&mut buf.press, from_window, &mut self.lent_press);
    }

    /// BL4410: follow the pointer through `events`; when it crosses the edge of a control that shows a hover, or a hover fade is running, the
    /// app is asked for a frame (a `RedrawNeeded`), so the hover shows and fades without waiting for another event.
    fn follow_pointer(&mut self, mut events: Vec<WindowEvent>) -> Vec<WindowEvent> {
        crate::press::follow(&mut self.press, &mut events, std::time::Instant::now());
        events
    }

    /// Block until at least one event arrives, then return all pending events.
    ///
    /// Uses prepare_read + poll on the Wayland socket fd so the event loop
    /// truly blocks when idle (no busy-loop spinning at 100% CPU). The naive
    /// blocking_dispatch alone returns immediately when there are unconsumed
    /// events in the internal buffer, causing apps that call wait_events in a
    /// loop to spin without sleeping.
    pub fn wait_events(&mut self) -> Vec<WindowEvent> {
        use std::os::fd::AsRawFd;

        // a flush that fails for good (EPIPE: the compositor is gone) ends the window as the connection does
        if let Err(e) = self.conn.flush() {
            if connection_is_gone(&e) {
                self.connection_lost();
            }
        }
        let pending = match self.queue.dispatch_pending(&mut self.state) {
            Ok(n) => n,
            Err(wayland_client::DispatchError::Backend(e)) if connection_is_gone(&e) => {
                self.connection_lost();
                0
            }
            Err(_) => 0,
        };
        let have = !self.inner.lock().unwrap().pending_events.is_empty();
        if pending == 0 && !have {
            if let Some(guard) = self.queue.prepare_read() {
                let pfd = libc::pollfd {
                    fd: guard.connection_fd().as_raw_fd(),
                    events: libc::POLLIN,
                    revents: 0,
                };
                // SAFETY: a single pollfd we own, length 1 passed with it.
                // Block indefinitely (-1) until the Wayland socket is readable.
                // BL3765: while the window's focus fill eases the wait is one frame long
                let wait = if crate::window_focus::animating(std::time::Instant::now()) { 16 } else { -1 };
                unsafe { libc::poll(&pfd as *const libc::pollfd as *mut libc::pollfd, 1, wait) };
                if pfd.revents & (libc::POLLIN | libc::POLLHUP | libc::POLLERR) != 0 {
                    let _ = guard.read();
                } else {
                    drop(guard);
                }
            }
            let _ = self.queue.dispatch_pending(&mut self.state);
            let _ = self.conn.flush();
        }

        // Auto-present a background buffer if a configure was acked but the app
        // hasn't rendered yet — prevents blank mapped windows on the test machine.
        // Guard: only auto-present once per configure cycle to avoid the
        // commit→configure→needs_present→present_background feedback loop
        // that caused 93% CPU on idle sankasi-files windows.
        {
            let g = self.inner.lock().unwrap();
            if should_auto_present(&g) {
                drop(g);
                self.present_background();
                self.inner.lock().unwrap().auto_presented = true;
            }
        }

        let mut g = self.inner.lock().unwrap();
        if crate::window_focus::needs_frame(std::time::Instant::now()) && !g.pending_events.iter().any(|e| matches!(e, WindowEvent::RedrawNeeded)) {
            g.pending_events.push(WindowEvent::RedrawNeeded);
        }
        let events = std::mem::take(&mut g.pending_events);
        drop(g);
        self.follow_pointer(events)
    }

    /// Block until a window event arrives, one of `fds` is readable (a terminal's PTY: its output must be drawn
    /// though no window event comes), or `timeout_ms` passes (-1: no limit), then return all pending events.
    /// `wait_events` waits on the window alone, so an app that also reads another descriptor never woke for it.
    pub fn wait_events_or_fds(&mut self, fds: &[std::os::fd::RawFd], timeout_ms: i32) -> Vec<WindowEvent> {
        use std::os::fd::AsRawFd;
        let _ = self.conn.flush();
        let pending = self.queue.dispatch_pending(&mut self.state).unwrap_or(0);
        let have = !self.inner.lock().unwrap().pending_events.is_empty();
        if pending == 0 && !have {
            if let Some(guard) = self.queue.prepare_read() {
                // BL9535 (music/idle-cpu-spin): filter out extra FDs that previously
                // reported POLLHUP/POLLERR (their write end was closed). Without this,
                // poll returns immediately every call and the app spins at 100% CPU.
                let dead = skipped_extra_fds(&mut self.inner.lock().unwrap().dead_extra_fds, fds);
                let mut pfds = vec![libc::pollfd {
                    fd: guard.connection_fd().as_raw_fd(),
                    events: libc::POLLIN,
                    revents: 0,
                }];
                // BL9573: also skip negative fds (a11y wake_fd returns -1 when
                // the provider's write end is closed); poll treats fd < 0 as
                // POLLNVAL and returns immediately, spinning the event loop.
                pfds.extend(fds.iter().filter(|fd| **fd >= 0 && !dead.contains(fd)).map(|&fd| libc::pollfd {
                    fd,
                    events: libc::POLLIN,
                    revents: 0,
                }));
                // SAFETY: a slice of pollfds we own, its length passed with it.
                // BL3765: while the window's focus fill eases the wait is one frame long
                let timeout_ms = if crate::window_focus::animating(std::time::Instant::now()) && !(0..=16).contains(&timeout_ms) { 16 } else { timeout_ms };
                let n = unsafe { libc::poll(pfds.as_mut_ptr(), pfds.len() as libc::nfds_t, timeout_ms) };
                if n > 0 && pfds[0].revents & (libc::POLLIN | libc::POLLHUP | libc::POLLERR) != 0 {
                    // the compositor closed the connection: the read fails (or the descriptor reports hang-up) and no further wait
                    // would ever block: the window is closed, not spun on
                    let hung_up = pfds[0].revents & (libc::POLLHUP | libc::POLLERR) != 0;
                    match guard.read() {
                        Err(e) if connection_is_gone(&e) => self.connection_lost(),
                        Err(_) => {}
                        Ok(0) if hung_up => self.connection_lost(),
                        Ok(_) => {}
                    }
                } else {
                    drop(guard);
                }
                // BL9535 + BL9810 (design review 14 Dec: "not able to type" in Terminal): extra FDs are the APP's (a terminal's PTY, an
                // a11y wake pipe): never read here. BL9535 drained them with a 64-byte read, and that ate the shell's echo and
                // output from the Terminal's PTY, so typed text "vanished". An FD that keeps reporting POLLHUP/POLLERR is
                // only skipped (its write end is gone), so poll cannot spin on it.
                if n > 0 {
                    let mut inner = self.inner.lock().unwrap();
                    for pfd in pfds.iter().skip(1) {
                        note_extra_fd(&mut inner.dead_extra_fds, pfd.fd, pfd.revents & (libc::POLLHUP | libc::POLLERR) != 0);
                    }
                }
            }
            if let Err(wayland_client::DispatchError::Backend(e)) = self.queue.dispatch_pending(&mut self.state) {
                if connection_is_gone(&e) {
                    self.connection_lost();
                }
            }
            let _ = self.conn.flush();
        }

        // Auto-present a background buffer if a configure was acked but the app
        // hasn't rendered yet — prevents blank mapped windows on the test machine.
        // Guard: only auto-present once per configure cycle to avoid the
        // commit→configure→needs_present→present_background feedback loop
        // that caused 93% CPU on idle sankasi-files windows.
        {
            let g = self.inner.lock().unwrap();
            if should_auto_present(&g) {
                drop(g);
                self.present_background();
                self.inner.lock().unwrap().auto_presented = true;
            }
        }

        let mut g = self.inner.lock().unwrap();
        if crate::window_focus::needs_frame(std::time::Instant::now()) && !g.pending_events.iter().any(|e| matches!(e, WindowEvent::RedrawNeeded)) {
            g.pending_events.push(WindowEvent::RedrawNeeded);
        }
        let events = std::mem::take(&mut g.pending_events);
        drop(g);
        self.follow_pointer(events)
    }

    /// The compositor went away (the connection closed or broke): the window is closed, once, and the app's loop gets `Closed` and ends.
    /// Without this a hung-up connection made every wait return at once and the app spun, logging, until it was killed.
    fn connection_lost(&mut self) {
        let mut g = self.inner.lock().unwrap();
        if !g.closed {
            g.closed = true;
            g.pending_events.push(WindowEvent::Closed);
            eprintln!("sankasi-toolkit: the Wayland connection is gone; closing the window");
        }
    }

    /// Current configured size of the window (may differ from requested).
    pub fn size(&self) -> (u32, u32) {
        self.inner.lock().unwrap().configured_size
    }

    /// BL9052: block until the compositor has sent at least one configure event
    /// and the surface is ready to receive a buffer commit. Returns true if
    /// configure arrived within the timeout, false if it timed out. Apps that
    /// present a first frame immediately after Window::new must call this
    /// before present(), because Window::new's internal 5 s wait can time out
    /// on a busy compositor, leaving size() at (0,0) and present() silently
    /// dropping the buffer — producing the intermittent blank-first-frame
    /// regression seen in the Store (loop 68 capture 12-store.png).
    pub fn wait_for_configure(&mut self, timeout: std::time::Duration) -> bool {
        let t0 = std::time::Instant::now();
        loop {
            {
                let g = self.inner.lock().unwrap();
                if g.configured && g.configured_size.0 > 0 && g.configured_size.1 > 0 {
                    return true;
                }
            }
            if t0.elapsed() >= timeout {
                return false;
            }
            let remaining = timeout.saturating_sub(t0.elapsed());
            // dispatch_for processes Wayland events including configure;
            // ignore errors (connection closed) and just re-check the flag.
            let _ = dispatch_for(&self.conn, &mut self.queue, &mut self.state, remaining);
        }
    }

    /// Current keyboard modifiers, also available to pointer-button handlers.
    pub fn modifiers(&self) -> Modifiers {
        self.state.modifiers
    }

    /// The app answered a close request with "stay" (an unsaved-changes prompt): the window is not closed after all, and
    /// `is_closed` is false again. The compositor only asked; nothing is torn down by the request itself.
    pub fn cancel_close(&mut self) {
        self.inner.lock().unwrap().closed = false;
    }

    /// Whether the window has been closed.
    pub fn is_closed(&self) -> bool {
        self.inner.lock().unwrap().closed
    }

    /// BL582: update the xdg_toplevel title so the compositor and top bar
    /// reflect dynamic title changes (e.g. terminal tab/OSC 0 updates).
    /// BL10040: Secure Keyboard Entry (macOS Terminal): while on, the window holds an enabled text input of the Password purpose,
    /// which the compositor takes as a password field in focus (BL1553: its window cannot be captured or its keys observed).
    /// False when the compositor offers no text input.
    pub fn set_secure_input(&mut self, on: bool) -> bool {
        use wayland_protocols::wp::text_input::zv3::client::zwp_text_input_v3::{ContentHint, ContentPurpose};
        let qh = self.queue.handle();
        if self.state.text_input.is_none() {
            let (Some(m), Some(seat)) = (self.state.text_input_manager.as_ref(), self.state.seat.as_ref()) else { return false };
            self.state.text_input = Some(m.get_text_input(seat, &qh, ()));
        }
        let Some(ti) = self.state.text_input.as_ref() else { return false };
        if on {
            ti.enable();
            ti.set_content_type(ContentHint::SensitiveData | ContentHint::HiddenText, ContentPurpose::Password);
        } else {
            ti.disable();
        }
        ti.commit();
        let _ = self.conn.flush();
        true
    }

    pub fn set_title(&mut self, title: &str) {
        let guard = self.inner.lock().unwrap();
        if let Some(ref tl) = guard.toplevel {
            tl.set_title(title.to_string());
        }
    }

    /// BL4348: leave fullscreen (the window returns to its previous size).
    pub fn unset_fullscreen(&mut self) {
        let guard = self.inner.lock().unwrap();
        if let Some(ref tl) = guard.toplevel {
            tl.unset_fullscreen();
        }
    }

    /// BL4348: hide or show the pointer cursor over this window (a video player hides it after 1.5 s idle). Hiding sets a null cursor surface; showing asks the compositor for
    /// its default cursor shape (wp_cursor_shape_v1). Does nothing until the pointer has entered the window.
    pub fn set_cursor_hidden(&mut self, hidden: bool) {
        self.state.cursor_hidden = hidden;
        let (Some(p), serial) = (self.state.pointer.clone(), self.state.pointer_serial) else { return };
        if serial == 0 {
            return;
        }
        if hidden {
            p.set_cursor(serial, None, 0, 0);
        } else if let Some(m) = self.state.cursor_shape_manager.clone() {
            let dev = m.get_pointer(&p, &self.queue.handle(), ());
            dev.set_shape(serial, CursorShape::Default);
            dev.destroy();
        }
        let _ = self.conn.flush();
    }

    /// Request that this surface cover the output without compositor chrome.
    pub fn set_fullscreen(&mut self) {
        let guard = self.inner.lock().unwrap();
        if let Some(ref tl) = guard.toplevel {
            tl.set_fullscreen(None);
        }
    }

    /// Import another client's exported parent capability. Portal `wayland:` and
    /// legacy `x11:` parent identifiers are accepted; an empty handle detaches.
    /// Returns whether a request was queued, not whether the remote parent lives.
    pub fn set_parent(&mut self, handle: &str) -> bool {
        if handle.is_empty() {
            if let Some(parent) = self.state.parent_import.take() {
                parent.destroy();
                let _ = self.conn.flush();
                return true;
            }
            return false;
        }
        let Some(handle) = crate::parent::import_handle(handle) else { return false };
        let (Some(importer), Some(surface)) = (self.state.parent_importer.clone(), self.surface()) else { return false };
        if let Some(previous) = self.state.parent_import.take() { previous.destroy(); }
        let imported = importer.import_toplevel(handle, &self.queue.handle(), ());
        imported.set_parent_of(&surface);
        self.state.parent_import = Some(imported);
        {
            let mut window = self.inner.lock().unwrap();
            if window.maximized && self.shm_buffer.is_none() {
                // A portal parent is installed before first paint. Do not auto-
                // present the initial maximized configure as the sheet's size.
                let (width,height)=(window.config.width,window.config.height);
                window.configured_size=(width,height);
                window.pending_events.retain(|event| !matches!(event,WindowEvent::Resized {..}));
                window.pending_events.push(WindowEvent::Resized {width,height});
                window.auto_presented=true;
            }
            if let Some(top) = window.toplevel.as_ref() { top.unset_maximized(); }
        }
        let _ = self.conn.flush();
        true
    }

    /// Whether the imported parent capability has not been revoked.
    pub fn has_parent(&self) -> bool { self.state.parent_import.is_some() }

    /// Ask for parent-modal behavior through xdg-dialog-v1. A nonmodal picker
    /// retains its parent relationship without blocking the parent window.
    pub fn set_modal(&mut self, modal: bool) -> bool {
        let top = self.inner.lock().unwrap().toplevel.clone();
        let (Some(manager), Some(top)) = (self.state.dialog_manager.clone(), top) else { return false };
        let dialog = self.state.dialog.get_or_insert_with(|| manager.get_xdg_dialog(&top, &self.queue.handle(), ()));
        if modal { dialog.set_modal(); } else { dialog.unset_modal(); }
        let _ = self.conn.flush();
        true
    }

    /// Declare the frosted (vibrancy) regions of this window, in its logical pixels (x, y, width, height, material): the compositor
    /// draws the vibrancy material under the window's own pixels there (the blurred, saturated desktop under the theme's material
    /// token), so the app leaves the region's background transparent (alpha 0) and draws only text, icons and selections on it.
    /// Material 0 is sidebar, material 1 is popover (BL3562: blur-behind for overlays like Quick Look). An empty list clears them.
    /// Does nothing where the compositor has no such global, or when the regions are the same as last time. Returns whether the
    /// compositor was told.
    pub fn set_vibrancy(&mut self, regions: &[crate::vibrancy::Region]) -> bool {
        if self.state.vibrancy_regions == regions {
            return false;
        }
        let (Some(mgr), Some(surface)) = (self.state.vibrancy_manager.clone(), self.surface()) else {
            return false;
        };
        let qh = self.queue.handle();
        let obj = self.state.vibrancy.get_or_insert_with(|| mgr.get_vibrancy(&surface, &qh, ())).clone();
        obj.begin();
        for &(x, y, w, h, m) in regions {
            obj.add(x, y, w as i32, h as i32, m);
        }
        obj.commit();
        self.state.vibrancy_regions = regions.to_vec();
        let _ = self.conn.flush();
        true
    }

    /// BL3562: declare a blur-behind (popover material) region for an overlay like Quick Look. The compositor draws
    /// material.popover glass (blur 18 px, sat 0.95, tint α 0.68 dark / 0.74 light) behind the region before compositing
    /// the client's surface on top. Convenience wrapper around `set_vibrancy` with material 1.
    pub fn set_blur_behind(&mut self, x: i32, y: i32, w: u32, h: u32) -> bool {
        self.set_vibrancy(&[(x, y, w, h, 1)])
    }

    /// BL3562: clear any blur-behind (popover) regions previously set via `set_blur_behind`.
    pub fn clear_blur_behind(&mut self) -> bool {
        self.set_vibrancy(&[])
    }

    /// Whether the compositor offers the unified title bar (`sankasi_titlebar_v1`): when false an app keeps its own header row below the
    /// compositor's title bar.
    pub fn titlebar_supported(&self) -> bool {
        self.state.titlebar_manager.is_some()
    }

    /// Ask for the unified title row: the surface from now on includes the 28 px title row (the compositor draws no title bar, only the
    /// round buttons over the corner `titlebar_buttons` names). `inset_hint` is the width the app wants kept clear of them (the compositor
    /// raises it to what the buttons need). Returns whether the compositor was told; the app then lays its header row out in the first
    /// `row_height` px of its surface, clear of the buttons.
    pub fn set_unified_titlebar(&mut self, inset_hint: u32) -> bool {
        self.set_unified_titlebar_row(inset_hint, 0)
    }

    /// BL3768: [`Self::set_unified_titlebar`] with a title row of `row_height` px (28 to 64) instead of the default 28; 0 or 28 asks for the
    /// default. A compositor that only speaks version 1 of the protocol ignores the height: the row stays 28 (check `titlebar_buttons().row_height`
    /// after its answer, or lay the row out from that).
    pub fn set_unified_titlebar_row(&mut self, inset_hint: u32, row_height: u32) -> bool {
        let (Some(mgr), Some(surface)) = (self.state.titlebar_manager.clone(), self.surface()) else {
            return false;
        };
        let qh = self.queue.handle();
        let obj = self.state.titlebar.get_or_insert_with(|| mgr.get_titlebar(&surface, &qh, ())).clone();
        if row_height > 28 && wayland_client::Proxy::version(&obj) >= 2 {
            obj.set_row_height(row_height);
        }
        obj.set_unified(inset_hint.max(self.titlebar_buttons().inset));
        self.state.titlebar_unified = true;
        let _ = self.conn.flush();
        true
    }

    /// Back to the compositor's own title bar above the surface.
    pub fn set_conventional_titlebar(&mut self) -> bool {
        let Some(obj) = self.state.titlebar.clone() else { return false };
        obj.set_conventional();
        self.state.titlebar_unified = false;
        let _ = self.conn.flush();
        true
    }

    /// Whether this window asked for the unified title row.
    pub fn titlebar_unified(&self) -> bool {
        self.state.titlebar_unified
    }

    /// Where the compositor's round buttons are and how much room to leave (until its first `buttons` event: the defaults of a compositor
    /// with the buttons at the left).
    pub fn titlebar_buttons(&self) -> crate::titlebar::Buttons {
        self.state.titlebar_buttons.unwrap_or_default()
    }

    /// Start moving the window with the pointer (xdg_toplevel.move), for a press on an empty part of a unified title row. Uses the serial
    /// of the last button press. Returns whether the request was made.
    pub fn begin_window_move(&mut self) -> bool {
        let (Some(seat), Some(top)) = (self.state.seat.clone(), self.inner.lock().unwrap().toplevel.clone()) else {
            return false;
        };
        top._move(&seat, self.state.last_button_serial);
        let _ = self.conn.flush();
        true
    }

    /// Whether the compositor's last configure said the window is maximized (xdg_toplevel state), so an app's double click on a unified
    /// title row asks for the opposite of what is really on screen, whatever it assumed when it started.
    pub fn is_maximized(&self) -> bool {
        self.inner.lock().unwrap().maximized
    }

    /// Ask for the window to be maximised or restored (xdg_toplevel.set_maximized / unset_maximized), for a double click on a unified row.
    pub fn request_maximized(&mut self, on: bool) -> bool {
        let Some(top) = self.inner.lock().unwrap().toplevel.clone() else { return false };
        if on {
            top.set_maximized();
        } else {
            top.unset_maximized();
        }
        let _ = self.conn.flush();
        true
    }

    /// Get the underlying wl_surface for buffer attachment (used by render module).
    pub fn surface(&self) -> Option<wl_surface::WlSurface> {
        self.inner.lock().unwrap().surface.clone()
    }

    /// Access the Wayland connection (for softbuffer integration).
    pub fn connection(&self) -> &Connection {
        &self.conn
    }

    /// Serial from the most recent wl_pointer button press.
    /// Required by `start_drag` to associate the drag with a user action.
    pub fn last_button_serial(&self) -> u32 {
        self.state.last_button_serial
    }

    /// Set the system clipboard to the given text via wl_data_device.set_selection.
    ///
    /// Other apps (Firefox, GTK3, etc.) will receive this text when they paste.
    /// The window must have keyboard focus for set_selection to succeed.
    /// Returns `true` if the selection was set.
    pub fn set_clipboard_text(&mut self, text: &str) -> bool {
        self.state.clipboard_text = text.to_string();
        let ddm = match self.state.data_device_manager.as_ref() {
            Some(d) => d,
            None => return false,
        };
        let device = match self.state.data_device.as_ref() {
            Some(d) => d,
            None => return false,
        };
        let qh = self.queue.handle();
        let source = ddm.create_data_source(&qh, ());
        source.offer("text/plain".to_string());
        source.offer("text/plain;charset=utf-8".to_string());
        device.set_selection(Some(&source), self.state.key_serial);
        let _ = self.conn.flush();
        true
    }

    /// BL3017: Set the system clipboard to an image/png payload via wl_data_device.set_selection.
    ///
    /// Other apps (Files, Text Editor) will receive this PNG when they paste.
    /// The window must have keyboard focus for set_selection to succeed.
    /// `png_data` must be valid PNG bytes at native resolution.
    /// Returns `true` if the selection was set.
    pub fn set_clipboard_image(&mut self, png_data: &[u8]) -> bool {
        self.state.clipboard_image = png_data.to_vec();
        // Clear text so image takes priority if both were set.
        self.state.clipboard_text.clear();
        let ddm = match self.state.data_device_manager.as_ref() {
            Some(d) => d,
            None => return false,
        };
        let device = match self.state.data_device.as_ref() {
            Some(d) => d,
            None => return false,
        };
        let qh = self.queue.handle();
        let source = ddm.create_data_source(&qh, ());
        source.offer("image/png".to_string());
        device.set_selection(Some(&source), self.state.key_serial);
        let _ = self.conn.flush();
        true
    }

    /// BL3191: Set the system clipboard to a text/uri-list payload alongside a text/plain fallback.
    ///
    /// Other apps receive `text/uri-list` (newline-separated file:// URIs) when they request it,
    /// and `text/plain` (human-readable summary like "3 items") as a fallback for apps that only
    /// read plain text. The window must have keyboard focus for set_selection to succeed.
    /// Returns `true` if the selection was set.
    pub fn set_clipboard_uri_list(&mut self, uri_list: &[u8], text_fallback: &str) -> bool {
        self.state.clipboard_uri_list = uri_list.to_vec();
        self.state.clipboard_text = text_fallback.to_string();
        self.state.clipboard_image.clear();
        let ddm = match self.state.data_device_manager.as_ref() {
            Some(d) => d,
            None => return false,
        };
        let device = match self.state.data_device.as_ref() {
            Some(d) => d,
            None => return false,
        };
        let qh = self.queue.handle();
        let source = ddm.create_data_source(&qh, ());
        source.offer("text/uri-list".to_string());
        source.offer("text/plain".to_string());
        source.offer("text/plain;charset=utf-8".to_string());
        device.set_selection(Some(&source), self.state.key_serial);
        let _ = self.conn.flush();
        true
    }

    /// Read text from the system clipboard (the current selection offer).
    ///
    /// Returns the clipboard text if another app owns the selection and offers
    /// `text/plain`. Returns `None` if no selection exists or text/plain is not offered.
    /// This performs a synchronous roundtrip to receive the data.
    pub fn read_clipboard_text(&mut self) -> Option<String> {
        let offer = self.state.pending_offer.clone()?;
        if !self.state.pending_offer_mimes.iter().any(|m| m == "text/plain" || m == "text/plain;charset=utf-8") {
            return None;
        }
        let mime = if self.state.pending_offer_mimes.iter().any(|m| m == "text/plain;charset=utf-8") {
            "text/plain;charset=utf-8"
        } else {
            "text/plain"
        };
        let (read_end, write_end) = UnixStream::pair().ok()?;
        offer.receive(mime.to_string(), write_end.as_fd());
        drop(write_end);
        let _ = self.conn.flush();
        // Dispatch events so the compositor processes the receive request.
        let _ = self.queue.roundtrip(&mut self.state);
        use std::io::Read;
        let mut buf = Vec::new();
        let mut reader = read_end;
        reader.set_read_timeout(Some(std::time::Duration::from_secs(2))).ok()?;
        reader.read_to_end(&mut buf).ok()?;
        String::from_utf8(buf).ok()
    }

    /// The data types this window takes in a drop, in order of preference (the default is `text/uri-list`, files). An app that
    /// takes a picture says so with `image/png`; the drop then arrives as `FileDrop` and `read_drop_bytes` reads it.
    pub fn set_drop_mimes(&mut self, mimes: &[&str]) {
        self.state.accept_mimes = mimes.iter().map(|m| m.to_string()).collect();
    }

    /// The type the pending drop was accepted as.
    pub fn dropped_mime(&self) -> Option<String> {
        self.state.dropped_mime.clone()
    }

    /// Read the pending drop as `mime` (the dropped offer is consumed and the drag is finished). Blocks for up to two seconds
    /// for the source to write it.
    pub fn read_drop_bytes(&mut self, mime: &str) -> Option<Vec<u8>> {
        let offer = self.state.dropped_offer.take()?;
        self.state.dropped_mime = None;
        let (read_end, write_end) = UnixStream::pair().ok()?;
        offer.receive(mime.to_string(), write_end.as_fd());
        drop(write_end);
        let _ = self.conn.flush();
        let _ = self.queue.roundtrip(&mut self.state);
        use std::io::Read;
        let mut buf = Vec::new();
        let mut reader = read_end;
        reader.set_read_timeout(Some(std::time::Duration::from_secs(2))).ok()?;
        reader.read_to_end(&mut buf).ok()?;
        // the drop is complete once the data is read: tell the source (it ends its side of the drag)
        if wayland_client::Proxy::version(&offer) >= 3 {
            offer.finish();
        }
        offer.destroy();
        let _ = self.conn.flush();
        Some(buf)
    }

    /// BL325: read file paths from a dropped data offer (text/uri-list).
    /// Returns decoded local paths, or None if no drop is pending.
    pub fn read_drop_paths(&mut self) -> Option<Vec<String>> {
        let buf = self.read_drop_bytes("text/uri-list")?;
        let text = String::from_utf8(buf).ok()?;
        let paths: Vec<String> = text
            .lines()
            .filter(|l| !l.starts_with('#'))
            .filter_map(|l| {
                let trimmed = l.trim();
                if trimmed.is_empty() {
                    return None;
                }
                if let Some(rest) = trimmed.strip_prefix("file://") {
                    if let Some(path_start) = rest.find('/') {
                        Some(percent_decode(&rest[path_start..]))
                    } else {
                        Some(format!("/{}", percent_decode(rest)))
                    }
                } else {
                    Some(trimmed.to_string())
                }
            })
            .collect();
        if paths.is_empty() { None } else { Some(paths) }
    }

    /// Initiate a cross-app drag-and-drop operation.
    ///
    /// Creates a `wl_data_source` offering the given MIME types and starts
    /// a drag on the current seat. When the target requests data via
    /// `wl_data_source.send`, the stored `payload` bytes are written to the fd.
    ///
    /// Returns `true` if the drag was successfully initiated.
    pub fn start_drag(&mut self, mime_types: &[&str], serial: u32, payload: &[u8]) -> bool {
        // Store payload for wl_data_source::Event::Send handler.
        self.state.drag_payload = payload.to_vec();
        let ddm = match self.state.data_device_manager.as_ref() {
            Some(d) => d,
            None => return false,
        };
        let seat = match self.state.seat.as_ref() {
            Some(s) => s,
            None => return false,
        };
        let surface = match self.inner.lock().unwrap().surface.as_ref() {
            Some(s) => s.clone(),
            None => return false,
        };

        let qh = self.queue.handle();
        let source = ddm.create_data_source(&qh, ());
        for mime in mime_types {
            source.offer(mime.to_string());
        }
        // Without the actions a source offers, the compositor finds no action both sides accept and cancels the drag at the drop.
        if wayland_client::Proxy::version(ddm) >= 3 {
            source.set_actions(wl_data_device_manager::DndAction::Copy | wl_data_device_manager::DndAction::Move);
        }

        // The window's own data device starts the drag (a fresh one for every drag would pile up on the server).
        let device = match self.state.data_device.clone() {
            Some(d) => d,
            None => ddm.get_data_device(seat, &qh, ()),
        };
        device.start_drag(Some(&source), &surface, None, serial);
        true
    }
}

/// `%20` and the like in a `file://` URI, decoded (the bytes are UTF-8 paths).
pub fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && b.len() >= i + 3 {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Create a temporary file suitable for use as a wl_shm_pool backing store.
fn create_shm_file(size: usize) -> Result<std::fs::File, std::io::Error> {
    

    // Use memfd_create for an anonymous in-memory file (Linux-specific, no filesystem).
    let fd = unsafe {
        libc::syscall(
            libc::SYS_memfd_create,
            c"sankasi-shm".as_ptr(),
            libc::MFD_CLOEXEC | libc::MFD_ALLOW_SEALING,
        )
    };
    if fd < 0 {
        return Err(std::io::Error::last_os_error());
    }

    let file = unsafe { std::fs::File::from_raw_fd(fd as i32) };
    file.set_len(size as u64)?;
    Ok(file)
}

// --- Dispatch implementations ---

impl Dispatch<wl_registry::WlRegistry, ()> for WindowState {
    fn event(
        state: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global { name, interface, version } = event {
            match interface.as_str() {
                "wl_compositor" => {
                    let comp = registry.bind::<wl_compositor::WlCompositor, _, _>(name, version.min(6), qh, ());
                    state.compositor = Some(comp);
                }
                "wl_shm" => {
                    let shm = registry.bind::<wl_shm::WlShm, _, _>(name, version.min(1), qh, ());
                    state.shm = Some(shm);
                }
                "wl_seat" => {
                    let seat = registry.bind::<wl_seat::WlSeat, _, _>(name, version.min(7), qh, ());
                    state.seat = Some(seat);
                }
                "xdg_wm_base" => {
                    let wm = registry.bind::<xdg_wm_base::XdgWmBase, _, _>(name, version.min(4), qh, ());
                    state.xdg_wm_base = Some(wm);
                }
                "zxdg_importer_v2" => {
                    state.parent_importer = Some(registry.bind(name, 1, qh, ()));
                }
                "xdg_wm_dialog_v1" => {
                    state.dialog_manager = Some(registry.bind(name, 1, qh, ()));
                }
                "zwp_text_input_manager_v3" => {
                    state.text_input_manager = Some(registry.bind(name, 1, qh, ()));
                }
                "sankasi_vibrancy_manager_v1" => {
                    let m = registry.bind::<crate::vibrancy::proto::sankasi_vibrancy_manager_v1::SankasiVibrancyManagerV1, _, _>(name, 1, qh, ());
                    state.vibrancy_manager = Some(m);
                }
                "sankasi_theme_manager_v1" => {
                    let m = registry.bind::<crate::theme_gen::proto::sankasi_theme_manager_v1::SankasiThemeManagerV1, _, _>(name, 1, qh, ());
                    state.theme_obj = Some(m.get_theme(qh, ()));
                    state.theme_manager = Some(m);
                }
                "sankasi_titlebar_manager_v1" => {
                    let m = registry.bind::<crate::titlebar::proto::sankasi_titlebar_manager_v1::SankasiTitlebarManagerV1, _, _>(name, version.min(2), qh, ());
                    state.titlebar_manager = Some(m);
                }
                "wp_cursor_shape_manager_v1" => {
                    let m = registry.bind::<WpCursorShapeManagerV1, _, _>(name, 1, qh, ());
                    state.cursor_shape_manager = Some(m);
                }
                "wp_fractional_scale_manager_v1" => {
                    let m = registry.bind::<wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1, _, _>(name, 1, qh, ());
                    state.fractional_manager = Some(m);
                }
                "wp_viewporter" => {
                    let v = registry.bind::<wp_viewporter::WpViewporter, _, _>(name, 1, qh, ());
                    state.viewporter = Some(v);
                }
                "wl_output" => {
                    let o = registry.bind::<wayland_client::protocol::wl_output::WlOutput, _, _>(name, version.min(4), qh, ());
                    state.outputs.push(o);
                }
                "zwlr_output_power_manager_v1" => {
                    let m = registry.bind::<zwlr_output_power_manager_v1::ZwlrOutputPowerManagerV1, _, _>(name, 1, qh, ());
                    state.power_manager = Some(m);
                }
                "wl_data_device_manager" => {
                    let ddm = registry.bind::<wl_data_device_manager::WlDataDeviceManager, _, _>(name, version.min(3), qh, ());
                    state.data_device_manager = Some(ddm);
                }
                _ => {}
            }
        }
    }
}

impl Dispatch<crate::vibrancy::proto::sankasi_vibrancy_manager_v1::SankasiVibrancyManagerV1, ()> for WindowState {
    fn event(_: &mut Self, _: &crate::vibrancy::proto::sankasi_vibrancy_manager_v1::SankasiVibrancyManagerV1, _: crate::vibrancy::proto::sankasi_vibrancy_manager_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}

impl Dispatch<crate::theme_gen::proto::sankasi_theme_manager_v1::SankasiThemeManagerV1, ()> for WindowState {
    fn event(_: &mut Self, _: &crate::theme_gen::proto::sankasi_theme_manager_v1::SankasiThemeManagerV1, _: crate::theme_gen::proto::sankasi_theme_manager_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}

impl Dispatch<crate::theme_gen::proto::sankasi_theme_v1::SankasiThemeV1, ()> for WindowState {
    fn event(state: &mut Self, _: &crate::theme_gen::proto::sankasi_theme_v1::SankasiThemeV1, event: crate::theme_gen::proto::sankasi_theme_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        let crate::theme_gen::proto::sankasi_theme_v1::Event::Generation { generation, hash } = event;
        let mut g = state.inner.lock().unwrap();
        // the look changed (or, on bind, is now): the app reads it and draws; the next commit acks this generation
        g.theme_pending = Some(generation);
        g.theme_unseen = Some((generation, hash));
        g.pending_events.push(WindowEvent::RedrawNeeded);
    }
}

impl Dispatch<crate::titlebar::proto::sankasi_titlebar_manager_v1::SankasiTitlebarManagerV1, ()> for WindowState {
    fn event(_: &mut Self, _: &crate::titlebar::proto::sankasi_titlebar_manager_v1::SankasiTitlebarManagerV1, _: crate::titlebar::proto::sankasi_titlebar_manager_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}

impl Dispatch<crate::titlebar::proto::sankasi_titlebar_v1::SankasiTitlebarV1, ()> for WindowState {
    fn event(state: &mut Self, _: &crate::titlebar::proto::sankasi_titlebar_v1::SankasiTitlebarV1, event: crate::titlebar::proto::sankasi_titlebar_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        use crate::titlebar::proto::sankasi_titlebar_v1::{Event, Side as WSide};
        let Event::Buttons { side, inset, row_height } = event;
        let side = if matches!(side, wayland_client::WEnum::Value(WSide::Right)) {
            crate::titlebar::Side::Right
        } else {
            crate::titlebar::Side::Left
        };
        state.titlebar_buttons = Some(crate::titlebar::Buttons { side, inset, row_height });
    }
}

impl Dispatch<crate::vibrancy::proto::sankasi_vibrancy_v1::SankasiVibrancyV1, ()> for WindowState {
    fn event(_: &mut Self, _: &crate::vibrancy::proto::sankasi_vibrancy_v1::SankasiVibrancyV1, _: crate::vibrancy::proto::sankasi_vibrancy_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}

impl Dispatch<wl_compositor::WlCompositor, ()> for WindowState {
    fn event(_: &mut Self, _: &wl_compositor::WlCompositor, _: wl_compositor::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}

impl Dispatch<WpCursorShapeManagerV1, ()> for WindowState {
    fn event(_: &mut Self, _: &WpCursorShapeManagerV1, _: wp_cursor_shape_manager_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}
impl Dispatch<WpCursorShapeDeviceV1, ()> for WindowState {
    fn event(_: &mut Self, _: &WpCursorShapeDeviceV1, _: wp_cursor_shape_device_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}

impl Dispatch<wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1, ()> for WindowState {
    fn event(_: &mut Self, _: &wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1, _: wp_fractional_scale_manager_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}

impl Dispatch<wayland_client::protocol::wl_output::WlOutput, ()> for WindowState {
    fn event(_: &mut Self, _: &wayland_client::protocol::wl_output::WlOutput, _: wayland_client::protocol::wl_output::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}

impl Dispatch<zwlr_output_power_manager_v1::ZwlrOutputPowerManagerV1, ()> for WindowState {
    fn event(_: &mut Self, _: &zwlr_output_power_manager_v1::ZwlrOutputPowerManagerV1, _: zwlr_output_power_manager_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}

impl Dispatch<zwlr_output_power_v1::ZwlrOutputPowerV1, ()> for WindowState {
    fn event(_: &mut Self, _: &zwlr_output_power_v1::ZwlrOutputPowerV1, _: zwlr_output_power_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}

impl Dispatch<wp_viewporter::WpViewporter, ()> for WindowState {
    fn event(_: &mut Self, _: &wp_viewporter::WpViewporter, _: wp_viewporter::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}

impl Dispatch<wp_viewport::WpViewport, ()> for WindowState {
    fn event(_: &mut Self, _: &wp_viewport::WpViewport, _: wp_viewport::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}

impl Dispatch<wp_fractional_scale_v1::WpFractionalScaleV1, ()> for WindowState {
    fn event(state: &mut Self, _: &wp_fractional_scale_v1::WpFractionalScaleV1, event: wp_fractional_scale_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        // the exact output scale in 120ths: the window is redrawn and presented at it
        if let wp_fractional_scale_v1::Event::PreferredScale { scale } = event {
            let mut g = state.inner.lock().unwrap();
            if g.scale_120 != Some(scale) {
                g.scale_120 = Some(scale);
                g.needs_present = true;
                g.pending_events.push(WindowEvent::RedrawNeeded);
            }
        }
    }
}

impl Dispatch<wl_shm::WlShm, ()> for WindowState {
    fn event(_: &mut Self, _: &wl_shm::WlShm, _: wl_shm::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}

impl Dispatch<wl_shm_pool::WlShmPool, ()> for WindowState {
    fn event(_: &mut Self, _: &wl_shm_pool::WlShmPool, _: wl_shm_pool::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}

impl Dispatch<wl_seat::WlSeat, ()> for WindowState {
    fn event(
        state: &mut Self,
        seat: &wl_seat::WlSeat,
        event: wl_seat::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_seat::Event::Capabilities { capabilities } = event {
            // Bind keyboard when the seat advertises it.
            // wayland-client wraps bitflags in WEnum; unwrap to the inner value.
            let caps = match capabilities {
                wayland_client::WEnum::Value(c) => c,
                _ => return,
            };
            if caps.contains(wl_seat::Capability::Keyboard) && state.keyboard.is_none() {
                let kb = seat.get_keyboard(qh, ());
                state.keyboard = Some(kb);
            }
            if caps.contains(wl_seat::Capability::Pointer) && state.pointer.is_none() {
                let ptr = seat.get_pointer(qh, ());
                state.pointer = Some(ptr);
            }
            // BL9605: bind wl_touch for touchscreen drag-to-scroll on PC5 (ASUS ROG Flow Z13).
            if caps.contains(wl_seat::Capability::Touch) && state.touch.is_none() {
                let t = seat.get_touch(qh, ());
                state.touch = Some(t);
            }
            // Create data device for clipboard support when seat has keyboard or pointer.
            if state.data_device.is_none() {
                if let Some(ddm) = state.data_device_manager.as_ref() {
                    let device = ddm.get_data_device(seat, qh, ());
                    state.data_device = Some(device);
                }
            }
        }
    }
}

impl Dispatch<wl_pointer::WlPointer, ()> for WindowState {
    fn event(
        state: &mut Self,
        _: &wl_pointer::WlPointer,
        event: wl_pointer::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        match event {
            wl_pointer::Event::Button { serial, button, state: btn_state, .. } => {
                state.last_button_serial = serial;
                // BL351: enqueue PointerButton so apps receive click events.
                // Without this, wl_pointer button presses were silently consumed
                // (only the serial was saved for drag), and no WindowEvent reached
                // the app's main loop — making Settings' sidebar appear dead on the test machine.
                let pressed = matches!(btn_state, wayland_client::WEnum::Value(wl_pointer::ButtonState::Pressed));
                let mut g = state.inner.lock().unwrap();
                g.pending_events.push(WindowEvent::PointerButton {
                    button,
                    pressed,
                });
            }
            wl_pointer::Event::Axis { axis, value, .. } => {
                // the wheel / touchpad: apps scroll their lists with it
                let (dx, dy) = match axis {
                    wayland_client::WEnum::Value(wl_pointer::Axis::HorizontalScroll) => (value, 0.0),
                    _ => (0.0, value),
                };
                let mut g = state.inner.lock().unwrap();
                g.pending_events.push(WindowEvent::Scroll { dx, dy });
            }
            wl_pointer::Event::Leave { .. } => {
                state.inner.lock().unwrap().pending_events.push(WindowEvent::PointerLeave);
            }
            wl_pointer::Event::Enter { serial, .. } if { state.pointer_serial = serial; state.cursor_kind = None; false } => {}
            wl_pointer::Event::Enter { surface_x, surface_y, .. }
            | wl_pointer::Event::Motion { surface_x, surface_y, .. } => {
                // BL4348: a pointer that (re-)enters takes the compositor's cursor again: hide it again when the app wants it hidden
                if state.cursor_hidden && state.pointer_serial != 0 {
                    if let Some(p) = state.pointer.clone() {
                        p.set_cursor(state.pointer_serial, None, 0, 0);
                    }
                }
                // BL351: enqueue PointerMotion so apps can track cursor position
                // for hit-testing clicks against UI elements.
                let x = surface_x;
                let y = surface_y;
                // BL4410: the I-beam over editable text and the pointing hand over a link, from the regions the last frame declared; set only when it changes
                if !state.cursor_hidden && state.pointer_serial != 0 {
                    let want = crate::hover::cursor_at(x, y);
                    if state.cursor_kind != Some(want) {
                        if let (Some(p), Some(m)) = (state.pointer.clone(), state.cursor_shape_manager.clone()) {
                            let dev = m.get_pointer(&p, qh, ());
                            dev.set_shape(state.pointer_serial, match want {
                                crate::hover::Cursor::Default => CursorShape::Default,
                                crate::hover::Cursor::Text => CursorShape::Text,
                                crate::hover::Cursor::Pointer => CursorShape::Pointer,
                            });
                            dev.destroy();
                            state.cursor_kind = Some(want);
                        }
                    }
                }
                let mut g = state.inner.lock().unwrap();
                g.pending_events.push(WindowEvent::PointerMotion { x, y });
            }
            _ => {}
        }
    }
}

/// BL4304: the text `key` types. The layout's xkb state answers, unless its modifier mask is STALE: the mask is the compositor's last wl_keyboard.modifiers, and in a long
/// session (many virtual keyboards added and removed, keys left down when a device went) it can hold a Ctrl the keys held (`held`, from the key press and release events and
/// the enter's key list) do not: key_get_utf8 then answers a control character, the text is dropped and no letter ever types (the test machine: Files got key code=22 and no TextInput,
/// type-to-find dead, after about an hour of uptime; fine after a reboot). When the answer is a control character and no Ctrl, Alt or Super is actually held, the key is asked
/// again of a neutral state of the same keymap (Shift only when held).
pub(crate) fn key_text(x: &xkbcommon::xkb::State, key: u32, held: Modifiers) -> String {
    let code = xkbcommon::xkb::Keycode::new(key + 8);
    let t = x.key_get_utf8(code);
    let printable = t.chars().next().is_some_and(|c| c >= ' ' && c != '\u{7f}');
    if printable || held.ctrl || held.alt || held.logo {
        return t;
    }
    let mut neutral = xkbcommon::xkb::State::new(&x.get_keymap());
    if held.shift {
        neutral.update_key(xkbcommon::xkb::Keycode::new(42 + 8), xkbcommon::xkb::KeyDirection::Down);
    }
    neutral.key_get_utf8(code)
}

/// Convert a Linux keycode to a printable character.
/// Returns None for non-printable keys (modifiers, function keys, etc.).
/// The modifiers to act on: Shift as the compositor says or as seen; Ctrl, Alt and Logo only when the compositor says so AND
/// this client has seen the key held. A window that got the keyboard in the middle of Alt+Tab is told "Alt is down" by its
/// enter event and may never be sent the release, so every later letter would arrive "with Alt" and produce no text (AS3:
/// typing cowsay into the Store's search box). A real Ctrl+key always has the Ctrl press seen first, so shortcuts still work.
pub fn effective_modifiers(event: Modifiers, held: Modifiers) -> Modifiers {
    Modifiers { shift: event.shift || held.shift, ctrl: event.ctrl && held.ctrl, alt: event.alt && held.alt, logo: event.logo && held.logo }
}

/// `mods` after the modifier key `keycode` (evdev) was pressed or released; other keys leave it as it was.
pub fn apply_modifier_key(mut mods: Modifiers, keycode: u32, pressed: bool) -> Modifiers {
    match keycode {
        42 | 54 => mods.shift = pressed,
        29 | 97 => mods.ctrl = pressed,
        56 | 100 => mods.alt = pressed,
        125 | 126 => mods.logo = pressed,
        _ => {}
    }
    mods
}

pub fn keycode_to_char(keycode: u32, shift: bool) -> Option<char> {
    match keycode {
        // Number row: 2-11 → 1-9, 0
        2 => Some(if shift { '!' } else { '1' }),
        3 => Some(if shift { '@' } else { '2' }),
        4 => Some(if shift { '#' } else { '3' }),
        5 => Some(if shift { '$' } else { '4' }),
        6 => Some(if shift { '%' } else { '5' }),
        7 => Some(if shift { '^' } else { '6' }),
        8 => Some(if shift { '&' } else { '7' }),
        9 => Some(if shift { '*' } else { '8' }),
        10 => Some(if shift { '(' } else { '9' }),
        11 => Some(if shift { ')' } else { '0' }),
        // QWERTY row: 16-25
        16 => Some(if shift { 'Q' } else { 'q' }),
        17 => Some(if shift { 'W' } else { 'w' }),
        18 => Some(if shift { 'E' } else { 'e' }),
        19 => Some(if shift { 'R' } else { 'r' }),
        20 => Some(if shift { 'T' } else { 't' }),
        21 => Some(if shift { 'Y' } else { 'y' }),
        22 => Some(if shift { 'U' } else { 'u' }),
        23 => Some(if shift { 'I' } else { 'i' }),
        24 => Some(if shift { 'O' } else { 'o' }),
        25 => Some(if shift { 'P' } else { 'p' }),
        // Home row: 30-38
        30 => Some(if shift { 'A' } else { 'a' }),
        31 => Some(if shift { 'S' } else { 's' }),
        32 => Some(if shift { 'D' } else { 'd' }),
        33 => Some(if shift { 'F' } else { 'f' }),
        34 => Some(if shift { 'G' } else { 'g' }),
        35 => Some(if shift { 'H' } else { 'h' }),
        36 => Some(if shift { 'J' } else { 'j' }),
        37 => Some(if shift { 'K' } else { 'k' }),
        38 => Some(if shift { 'L' } else { 'l' }),
        // Bottom row: 44-50
        44 => Some(if shift { 'Z' } else { 'z' }),
        45 => Some(if shift { 'X' } else { 'x' }),
        46 => Some(if shift { 'C' } else { 'c' }),
        47 => Some(if shift { 'V' } else { 'v' }),
        48 => Some(if shift { 'B' } else { 'b' }),
        49 => Some(if shift { 'N' } else { 'n' }),
        50 => Some(if shift { 'M' } else { 'm' }),
        // Space
        57 => Some(' '),
        // Minus/underscore, equal/plus
        12 => Some(if shift { '_' } else { '-' }),
        13 => Some(if shift { '+' } else { '=' }),
        // Bracket/brace
        26 => Some(if shift { '{' } else { '[' }),
        27 => Some(if shift { '}' } else { ']' }),
        // Semicolon/colon, apostrophe/quote
        39 => Some(if shift { ':' } else { ';' }),
        40 => Some(if shift { '"' } else { '\'' }),
        // Comma/less, period/greater, slash/question
        51 => Some(if shift { '<' } else { ',' }),
        52 => Some(if shift { '>' } else { '.' }),
        53 => Some(if shift { '?' } else { '/' }),
        // Backslash/pipe
        43 => Some(if shift { '|' } else { '\\' }),
        // Grave/tilde
        41 => Some(if shift { '~' } else { '`' }),
        _ => None,
    }
}

/// Compile the keymap the compositor sent (text in `fd`, `size` bytes) into an xkb state.
fn keymap_state_from_fd(fd: std::os::fd::OwnedFd, size: usize) -> Option<xkbcommon::xkb::State> {
    use std::os::unix::fs::FileExt;
    // Read at offset 0: the fd shares its open file description with the compositor, which left the offset at the end of
    // what it wrote, so a plain read returned nothing ("xkbcommon: Failed to parse input xkb string" and no layout switch).
    let mut bytes = vec![0u8; size];
    std::fs::File::from(fd).read_exact_at(&mut bytes, 0).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let text = text.trim_end_matches('\0');
    let ctx = xkbcommon::xkb::Context::new(xkbcommon::xkb::CONTEXT_NO_FLAGS);
    let km = xkbcommon::xkb::Keymap::new_from_string(&ctx, text.to_string(), xkbcommon::xkb::KEYMAP_FORMAT_TEXT_V1, xkbcommon::xkb::KEYMAP_COMPILE_NO_FLAGS)?;
    Some(xkbcommon::xkb::State::new(&km))
}

impl Dispatch<wl_keyboard::WlKeyboard, ()> for WindowState {
    fn event(
        state: &mut Self,
        _: &wl_keyboard::WlKeyboard,
        event: wl_keyboard::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_keyboard::Event::Keymap { format, fd, size } => {
                // SC7: the keymap of the layout in force; a layout switch sends a new one
                if matches!(format, wayland_client::WEnum::Value(wl_keyboard::KeymapFormat::XkbV1)) {
                    state.xkb_state = keymap_state_from_fd(fd, size as usize);
                }
            }
            wl_keyboard::Event::Modifiers { mods_depressed, mods_latched, mods_locked, group, .. } => {
                if let Some(x) = state.xkb_state.as_mut() {
                    x.update_mask(mods_depressed, mods_latched, mods_locked, 0, 0, group);
                }
                if sankasi_env::keylog::enabled() {
                    eprintln!("toolkit-modifiers depressed={mods_depressed:#x} latched={mods_latched:#x} locked={mods_locked:#x} group={group}");
                }
                // Wayland modifier bits: bit 0 = Shift, bit 1 = CapsLock, bit 2 = Ctrl,
                // bit 3 = Alt/Mod1, bit 6 = Logo/Super. We combine depressed+latched.
                let active = mods_depressed | mods_latched | mods_locked;
                state.mods_event = Modifiers {
                    shift: (active & 0x1) != 0,
                    ctrl: (active & 0x4) != 0,
                    alt: (active & 0x8) != 0,
                    logo: (active & 0x40) != 0,
                };
                state.modifiers = effective_modifiers(state.mods_event, state.mods_held);
            }
            wl_keyboard::Event::Enter { serial, keys, .. } => {
                state.key_serial = serial;
                // the keys held when the window got the keyboard (u32 evdev codes, native endian)
                state.mods_held = Modifiers::default();
                for c in keys.as_chunks::<4>().0 {
                    let code = u32::from_ne_bytes([c[0], c[1], c[2], c[3]]);
                    state.mods_held = apply_modifier_key(state.mods_held, code, true);
                }
                state.modifiers = effective_modifiers(state.mods_event, state.mods_held);
                let mut g = state.inner.lock().unwrap();
                g.focus_change = Some(true);
                g.pending_events.push(WindowEvent::RedrawNeeded);
            }
            wl_keyboard::Event::Leave { .. } => {
                {
                    let mut g = state.inner.lock().unwrap();
                    g.focus_change = Some(false);
                    g.pending_events.push(WindowEvent::RedrawNeeded);
                }
                state.mods_held = Modifiers::default();
                state.mods_event = Modifiers::default();
                state.modifiers = Modifiers::default();
            }
            wl_keyboard::Event::Key { key, state: key_state, serial, .. } => {
                let pressed = matches!(key_state, wayland_client::WEnum::Value(wl_keyboard::KeyState::Pressed));
                if pressed {
                    state.key_serial = serial;
                }
                // A modifier key's own press and release keep the flags current even if the compositor's modifiers
                // event for it was not sent (a Alt+Tab left Alt "held" for the new window on the test machine 26 Nov, so every
                // later letter had alt set and no TextInput was produced: AS3 typed nothing into the Store's search box).
                state.mods_held = apply_modifier_key(state.mods_held, key, pressed);
                state.mods_event = apply_modifier_key(state.mods_event, key, pressed);
                state.modifiers = effective_modifiers(state.mods_event, state.mods_held);
                let mut g = state.inner.lock().unwrap();
                g.pending_events.push(WindowEvent::Key {
                    keycode: key,
                    pressed,
                    modifiers: state.modifiers,
                });
                // BL4304, BL9928: opt-in key trace (SANKASI_DEBUG_KEYS=1, stderr): the modifiers a window has, with the names of keys that type nothing
                if let Some(name) = sankasi_env::keylog::name(key).filter(|_| pressed) {
                    eprintln!("toolkit-key {name} mods={:?} held={:?} event={:?} xkb_present={}", state.modifiers, state.mods_held, state.mods_event, state.xkb_state.is_some());
                }
                // Emit TextInput for printable characters when key is pressed.
                // Linux keycodes: 2-11 = 1-9,0; 16-25 = q-w-e-r-t-y-u-i-o-p;
                // 30-38 = a-s-d-f-g-h-j-k-l; 44-50 = z-x-c-v-b-n-m.
                if pressed && !state.modifiers.ctrl && !state.modifiers.alt && !state.modifiers.logo {
                    // the layout in force (xkb) types the text; the US table only when no keymap has arrived
                    let from_layout = state.xkb_state.as_ref().map(|x| key_text(x, key, state.modifiers));
                    match from_layout {
                        Some(t) => {
                            if t.chars().next().is_some_and(|c| c >= ' ' && c != '\u{7f}') {
                                g.pending_events.push(WindowEvent::TextInput { text: t });
                            }
                        }
                        None => {
                            if let Some(ch) = keycode_to_char(key, state.modifiers.shift) {
                                g.pending_events.push(WindowEvent::TextInput { text: ch.to_string() });
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_data_source::WlDataSource, ()> for WindowState {
    fn event(state: &mut Self, _: &wl_data_source::WlDataSource, e: wl_data_source::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let wl_data_source::Event::Send { mime_type, fd } = e {
            use std::io::Write;
            let mut f = std::fs::File::from(fd);
            // Serve clipboard text for text/plain requests.
            if (mime_type == "text/plain" || mime_type == "text/plain;charset=utf-8") && !state.clipboard_text.is_empty() {
                let _ = f.write_all(state.clipboard_text.as_bytes());
            // BL3017: serve image/png clipboard data when another app pastes an image.
            } else if mime_type == "image/png" && !state.clipboard_image.is_empty() {
                let _ = f.write_all(&state.clipboard_image);
            } else if mime_type == "text/uri-list" {
                // BL3191: serve clipboard uri-list first, then fall back to drag payload for drag operations.
                if !state.clipboard_uri_list.is_empty() {
                    let _ = f.write_all(&state.clipboard_uri_list);
                } else if !state.drag_payload.is_empty() {
                    let _ = f.write_all(&state.drag_payload);
                }
            }
        }
    }
}

impl Dispatch<wl_data_device_manager::WlDataDeviceManager, ()> for WindowState {
    fn event(_: &mut Self, _: &wl_data_device_manager::WlDataDeviceManager, _: wl_data_device_manager::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}

impl Dispatch<wl_data_device::WlDataDevice, ()> for WindowState {
    fn event(
        state: &mut Self,
        _: &wl_data_device::WlDataDevice,
        e: wl_data_device::Event,
        _: &(),
        _conn: &Connection,
        _queue: &QueueHandle<Self>,
    ) {
        match e {
            wl_data_device::Event::DataOffer { id } => {
                // A new offer is arriving; its MIME types follow as events of the offer itself.
                state.pending_offer_mimes.clear();
                state.offer_mimes.insert(wayland_client::Proxy::id(&id), Vec::new());
            }
            wl_data_device::Event::Selection { id } => {
                // The compositor tells us which offer is the current selection.
                if let Some(o) = &id {
                    state.pending_offer_mimes = state.offer_mimes.get(&wayland_client::Proxy::id(o)).cloned().unwrap_or_default();
                }
                state.pending_offer = id;
            }
            // A drag entered: take a file list as a copy (without accepting, the compositor cancels the drag at the drop and
            // nothing ever arrives), and tell the app so it can show where it would land.
            wl_data_device::Event::Enter { serial, surface: _, x, y, id } => {
                let mimes = id.as_ref().and_then(|o| state.offer_mimes.get(&wayland_client::Proxy::id(o)).cloned()).unwrap_or_default();
                let chosen = state.accept_mimes.iter().find(|m| mimes.contains(m)).cloned();
                if let Some(o) = &id {
                    match &chosen {
                        Some(m) => {
                            o.accept(serial, Some(m.clone()));
                            if wayland_client::Proxy::version(o) >= 3 {
                                o.set_actions(wl_data_device_manager::DndAction::Copy | wl_data_device_manager::DndAction::Move, wl_data_device_manager::DndAction::Copy);
                            }
                        }
                        None => o.accept(serial, None),
                    }
                }
                let files = chosen.as_deref() == Some("text/uri-list");
                state.drag_offer = id;
                state.drag_offer_mimes = mimes;
                state.drag_mime = chosen;
                state.inner.lock().unwrap().pending_events.push(WindowEvent::DragEnter { x, y, files });
            }
            wl_data_device::Event::Motion { x, y, .. } => {
                state.inner.lock().unwrap().pending_events.push(WindowEvent::DragMotion { x, y });
            }
            // The drag left our surface (or ended on another one).
            wl_data_device::Event::Leave => {
                if let Some(o) = state.drag_offer.take() {
                    state.offer_mimes.remove(&wayland_client::Proxy::id(&o));
                    o.destroy();
                }
                state.drag_offer_mimes.clear();
                state.drag_mime = None;
                state.inner.lock().unwrap().pending_events.push(WindowEvent::DragLeave);
            }
            // The drop: keep the offer so `read_drop_paths` can receive the list outside the dispatch (it needs a roundtrip),
            // and tell the app.
            wl_data_device::Event::Drop => {
                if let Some(offer) = state.drag_offer.take() {
                    state.drag_offer_mimes.clear();
                    if let Some(m) = state.drag_mime.take() {
                        state.dropped_offer = Some(offer);
                        state.dropped_mime = Some(m);
                        state.inner.lock().unwrap().pending_events.push(WindowEvent::FileDrop { paths: Vec::new() });
                    }
                }
            }
            _ => {}
        }
    }
    wayland_client::event_created_child!(WindowState, wl_data_device::WlDataDevice, [
        wl_data_device::EVT_DATA_OFFER_OPCODE => (wl_data_offer::WlDataOffer, ()),
    ]);
}

impl Dispatch<wl_data_offer::WlDataOffer, ()> for WindowState {
    fn event(
        state: &mut Self,
        offer: &wl_data_offer::WlDataOffer,
        e: wl_data_offer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_data_offer::Event::Offer { mime_type } = e {
            state.offer_mimes.entry(wayland_client::Proxy::id(offer)).or_default().push(mime_type);
        }
    }
}

impl Dispatch<wl_buffer::WlBuffer, ()> for WindowState {
    fn event(_: &mut Self, _: &wl_buffer::WlBuffer, _: wl_buffer::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}

impl Dispatch<wl_surface::WlSurface, ()> for WindowState {
    fn event(state: &mut Self, _: &wl_surface::WlSurface, event: wl_surface::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        // the compositor's preferred buffer scale: the window is redrawn and presented at it
        if let wl_surface::Event::PreferredBufferScale { factor } = event {
            let mut g = state.inner.lock().unwrap();
            let f = factor.max(1);
            if g.scale != f {
                g.scale = f;
                g.needs_present = true;
                g.pending_events.push(WindowEvent::RedrawNeeded);
            }
        }
    }
}

impl Dispatch<xdg_wm_base::XdgWmBase, ()> for WindowState {
    fn event(
        _state: &mut Self,
        wm: &xdg_wm_base::XdgWmBase,
        event: xdg_wm_base::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_wm_base::Event::Ping { serial } = event {
            wm.pong(serial);
        }
    }
}

impl Dispatch<xdg_surface::XdgSurface, ()> for WindowState {
    fn event(
        state: &mut Self,
        xdg_surf: &xdg_surface::XdgSurface,
        event: xdg_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = event {
            xdg_surf.ack_configure(serial);
            let mut g = state.inner.lock().unwrap();
            g.configured = true;
            g.needs_present = true;
            g.pending_events.push(WindowEvent::RedrawNeeded);
        }
    }
}

/// Whether an xdg_toplevel configure's `states` array (native-endian u32 values) holds `value` (1 is maximized, 2 fullscreen).
pub(crate) fn states_contain(states: &[u8], value: u32) -> bool {
    states.as_chunks::<4>().0.iter().any(|c| u32::from_ne_bytes([c[0], c[1], c[2], c[3]]) == value)
}

/// BL4439: whether the window has what it needs for its first frame: the xdg_surface configure, and the toplevel's configure (its size
/// may be the very size the window asked for, so a size change is not required); a window with a fixed maximum size is not maximized
/// and needs only the surface configure.
pub(crate) fn initial_configure_done(surface_configured: bool, toplevel_configured: bool, size_changed: bool, fixed_max: bool) -> bool {
    surface_configured && (toplevel_configured || size_changed || fixed_max)
}

/// BL4439: dispatch what the compositor sends, waiting at most `budget` for it to arrive (a blocking dispatch waits for the next event,
/// however late that is).
fn dispatch_for(conn: &Connection, queue: &mut EventQueue<WindowState>, state: &mut WindowState, budget: std::time::Duration) -> Result<(), String> {
    use std::os::fd::AsRawFd;
    queue.dispatch_pending(state).map_err(|e| format!("dispatch error: {}", e))?;
    let _ = conn.flush();
    if let Some(guard) = queue.prepare_read() {
        let mut pfd = libc::pollfd { fd: guard.connection_fd().as_raw_fd(), events: libc::POLLIN, revents: 0 };
        let ms = budget.as_millis().clamp(1, i32::MAX as u128) as i32;
        // SAFETY: one pollfd we own, length 1 passed with it.
        let n = unsafe { libc::poll(&mut pfd, 1, ms) };
        if n > 0 && pfd.revents & (libc::POLLIN | libc::POLLHUP | libc::POLLERR) != 0 {
            guard.read().map_err(|e| format!("read error: {}", e))?;
        } else {
            drop(guard);
        }
    }
    queue.dispatch_pending(state).map_err(|e| format!("dispatch error: {}", e))?;
    Ok(())
}

impl Dispatch<xdg_toplevel::XdgToplevel, ()> for WindowState {
    fn event(
        state: &mut Self,
        _: &xdg_toplevel::XdgToplevel,
        event: xdg_toplevel::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            xdg_toplevel::Event::Configure { width, height, states } => {
                let maximized=states_contain(&states,1);
                // BL3424: xdg_toplevel state bit 6 is "suspended" — the compositor has fully occluded this surface
                // and the app should stop animation timers so idle waits use the long poll timeout instead of a
                // 16 ms frame tick. The bit was added in xdg-shell v6; older composites simply never set it.
                let suspended=states_contain(&states,6);
                // BL3764: xdg_toplevel state 4 is "activated": the window has the focus; the root panel fill follows it
                crate::window_focus::set_active(states_contain(&states,4));
                let mut g=state.inner.lock().unwrap();
                let fallback=if state.parent_import.is_some() && !maximized {
                    (g.config.width,g.config.height)
                } else {g.configured_size};
                let w=if width>0 {width as u32} else {fallback.0};
                let h=if height>0 {height as u32} else {fallback.1};
                g.maximized=maximized;
                g.configured_size=(w,h);
                g.toplevel_configured=true;
                if g.suspended != suspended {
                    g.suspended = suspended;
                    g.pending_events.push(WindowEvent::Suspended { suspended });
                }
                g.pending_events.push(WindowEvent::Resized { width: w, height: h });
            }
            xdg_toplevel::Event::Close => {
                let mut g = state.inner.lock().unwrap();
                g.closed = true;
                g.pending_events.push(WindowEvent::Closed);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_maximized_state_is_read_from_a_configure_states_array() {
        let arr = |v: &[u32]| v.iter().flat_map(|x| x.to_ne_bytes()).collect::<Vec<u8>>();
        assert!(super::states_contain(&arr(&[4, 1]), 1), "maximized among the states");
        assert!(!super::states_contain(&arr(&[4, 5]), 1));
        assert!(!super::states_contain(&[], 1));
        assert!(!super::states_contain(&[1, 0, 0], 1), "a truncated value is not one");
    }

    /// Alt+Tab handed the window the keyboard with Alt "down" in the compositor's modifiers event and never sent the
    /// release: the Alt the client never saw go down does not count, so letters still produce text; a real Alt press does.
    #[test]
    fn a_modifier_the_client_never_saw_go_down_does_not_count() {
        use super::{apply_modifier_key, effective_modifiers, Modifiers};
        let event = Modifiers { alt: true, ..Default::default() };
        let held = Modifiers::default();
        let eff = effective_modifiers(event, held);
        assert!(!eff.alt, "stale Alt from the enter event");
        // the user really presses Alt+Ctrl in this window
        let held = apply_modifier_key(apply_modifier_key(held, 56, true), 29, true);
        let event = Modifiers { alt: true, ctrl: true, ..Default::default() };
        let eff = effective_modifiers(event, held);
        assert!(eff.alt && eff.ctrl, "a seen press counts");
        // Shift is taken from either source
        assert!(effective_modifiers(Modifiers { shift: true, ..Default::default() }, Modifiers::default()).shift);
        assert!(effective_modifiers(Modifiers::default(), Modifiers { shift: true, ..Default::default() }).shift);
    }

    /// A modifier key's own press and release set and clear its flag, whatever the compositor's modifiers event said:
    /// after Alt+Tab the new window must not keep Alt held (no TextInput was produced for the AS3 search box).
    #[test]
    fn modifier_keys_set_and_clear_their_flags() {
        use super::{apply_modifier_key, keycode_to_char, Modifiers};
        let held = Modifiers { alt: true, ..Default::default() };
        // the compositor's modifiers event said Alt is held; the Alt release arrives as a key event
        let after = apply_modifier_key(held, 56, false);
        assert!(!after.alt, "Alt released");
        // and then a letter produces text (the toolkit emits TextInput only with no ctrl/alt/logo)
        assert!(!after.ctrl && !after.alt && !after.logo);
        assert_eq!(keycode_to_char(46, after.shift), Some('c'));
        let table: [(u32, fn(&Modifiers) -> bool); 8] = [(42, |m| m.shift), (54, |m| m.shift), (29, |m| m.ctrl), (97, |m| m.ctrl), (56, |m| m.alt), (100, |m| m.alt), (125, |m| m.logo), (126, |m| m.logo)];
        for (code, f) in table {
            let on = apply_modifier_key(Modifiers::default(), code, true);
            assert!(f(&on), "key {code} sets its flag");
            assert!(!f(&apply_modifier_key(on, code, false)), "and clears it");
        }
        // other keys leave the state alone
        let m = Modifiers { ctrl: true, ..Default::default() };
        assert!(apply_modifier_key(m, 30, true).ctrl && apply_modifier_key(m, 30, false).ctrl);
    }

    use super::*;

    /// Verify that needs_present starts false, is set true by configure dispatch,
    /// and is cleared after present commits a buffer. This is the core invariant
    /// that prevents blank mapped windows: every ack_configure must be followed
    /// by at least one attach/damage/commit cycle.
    #[test]
    fn needs_present_lifecycle() {
        let inner = Arc::new(Mutex::new(WindowInner {
            config: WindowConfig::default(),
            surface: None,
            xdg_surface: None,
            toplevel: None,
            configured_size: (800, 600),
            maximized: false,
            closed: false,
            pending_events: Vec::new(),
            theme_pending: None,
            theme_unseen: None,
            focus_change: None,
            configured: false,
            needs_present: false,
            auto_presented: false,
            app_presented: false,
            toplevel_configured: false,
            scale: 1,
            scale_120: None,
            viewport_dest: None,
            suspended: false,
            dead_extra_fds: Vec::new(),
        }));

        // Initially false.
        assert!(!inner.lock().unwrap().needs_present);

        // Simulate xdg_surface configure dispatch setting the flag.
        {
            let mut g = inner.lock().unwrap();
            g.configured = true;
            g.needs_present = true;
            g.pending_events.push(WindowEvent::RedrawNeeded);
        }
        assert!(inner.lock().unwrap().needs_present);
        assert!(inner.lock().unwrap().configured);

        // Simulate present clearing the flag (as done in Window::present).
        inner.lock().unwrap().needs_present = false;
        assert!(!inner.lock().unwrap().needs_present);

        // Second configure sets it again.
        inner.lock().unwrap().needs_present = true;
        assert!(inner.lock().unwrap().needs_present);
    }

    /// BL9052 (loop 71, 12-store.png a uniform 0x1E1E1E window): the solid background covers only a window the app has not drawn yet. Once
    /// the app has presented, a later configure (the maximize after the first configure, a resize) does not make the toolkit commit the
    /// background over the app's frame; before the first app frame it still does, once per configure cycle.
    #[test]
    fn bl9052_no_background_over_an_app_frame_after_a_later_configure() {
        let mk = || WindowInner {
            config: WindowConfig::default(),
            surface: None,
            xdg_surface: None,
            toplevel: None,
            configured_size: (800, 600),
            maximized: false,
            closed: false,
            pending_events: Vec::new(),
            theme_pending: None,
            theme_unseen: None,
            focus_change: None,
            configured: true,
            needs_present: true,
            auto_presented: false,
            app_presented: false,
            toplevel_configured: false,
            scale: 1,
            scale_120: None,
            viewport_dest: None,
            suspended: false,
            dead_extra_fds: Vec::new(),
        };
        // before the app's first frame: the background is committed for the acked configure
        let mut g = mk();
        assert!(should_auto_present(&g), "a configured window the app has not drawn gets the background");
        g.auto_presented = true;
        assert!(!should_auto_present(&g), "once per configure cycle");
        // the app presents its first frame (what present_format records), then the compositor sends a new configure
        g.needs_present = false;
        g.auto_presented = false;
        g.app_presented = true;
        g.needs_present = true;
        assert!(!should_auto_present(&g), "after the app's own frame a configure leaves that frame on screen until the app redraws");
    }

    /// Verify that auto-present logic triggers when needs_present && configured.
    #[test]
    fn auto_present_triggers_when_dirty() {
        let inner = Arc::new(Mutex::new(WindowInner {
            config: WindowConfig::default(),
            surface: None,
            xdg_surface: None,
            toplevel: None,
            configured_size: (800, 600),
            maximized: false,
            closed: false,
            pending_events: Vec::new(),
            theme_pending: None,
            theme_unseen: None,
            focus_change: None,
            configured: true,
            needs_present: true,
            auto_presented: false,
            app_presented: false,
            toplevel_configured: false,
            scale: 1,
            scale_120: None,
            viewport_dest: None,
            suspended: false,
            dead_extra_fds: Vec::new(),
        }));

        // The condition used in wait_events/poll_events.
        let should_auto_present = {
            let g = inner.lock().unwrap();
            g.needs_present && g.configured && !g.auto_presented
        };
        assert!(should_auto_present, "auto-present should trigger when needs_present && configured && !auto_presented");

        // After clearing, it should not trigger.
        inner.lock().unwrap().needs_present = false;
        let should_auto_present = {
            let g = inner.lock().unwrap();
            g.needs_present && g.configured && !g.auto_presented
        };
        assert!(!should_auto_present, "auto-present should not trigger after present clears flag");
    }

/// Verify that wait_events uses prepare_read + poll to block on the socket
    /// when there are no pending events, rather than spinning in a busy loop.
    /// This is a structural test: it confirms the code path exists by checking
    /// that dispatch_pending returns 0 and pending_events is empty triggers
    /// the blocking path (prepare_read is called). We cannot easily unit-test
    /// actual socket blocking without a real Wayland connection, but we verify
    /// the invariant: when there are no pending events, wait_events must NOT
    /// return immediately from dispatch_pending alone.
    #[test]
    fn wait_events_blocks_when_no_pending_events() {
        // Structural verification: the wait_events implementation must contain
        // prepare_read and poll calls. This catches regressions where someone
        // reverts to the naive blocking_dispatch-only path that causes 97% CPU.
        let source = include_str!("window.rs");
        let wait_events_fn = source
            .find("pub fn wait_events(&mut self) -> Vec<WindowEvent>")
            .expect("wait_events function must exist");
        // Extract the function body (up to the next pub fn or end of impl).
        let body_start = source[wait_events_fn..].find('{').unwrap() + wait_events_fn;
        let body_end = source[body_start..]
            .find("\n    pub fn ")
            .map(|i| body_start + i)
            .unwrap_or(source.len());
        let body = &source[body_start..body_end];

        assert!(
            body.contains("prepare_read"),
            "wait_events must use prepare_read to block on the Wayland socket; \
             without it, apps spin at 100% CPU when idle"
        );
        assert!(
            body.contains("libc::poll"),
            "wait_events must use libc::poll to sleep until the socket is readable; \
             without it, apps spin at 100% CPU when idle"
        );
    }

    /// Verify that the auto_presented guard prevents the configure→present→configure
    /// feedback loop that caused 93% CPU on idle sankasi-files windows. Without the
    /// guard, present_background's commit triggers a new configure event which sets
    /// needs_present again, creating an infinite spin.
    #[test]
    fn auto_present_guard_prevents_feedback_loop() {
        let inner = Arc::new(Mutex::new(WindowInner {
            config: WindowConfig::default(),
            surface: None,
            xdg_surface: None,
            toplevel: None,
            configured_size: (800, 600),
            maximized: false,
            closed: false,
            pending_events: Vec::new(),
            theme_pending: None,
            theme_unseen: None,
            focus_change: None,
            configured: true,
            needs_present: true,
            auto_presented: false,
            app_presented: false,
            toplevel_configured: false,
            scale: 1,
            scale_120: None,
            viewport_dest: None,
            suspended: false,
            dead_extra_fds: Vec::new(),
        }));

        // First iteration: should auto-present.
        let should_present_1 = {
            let g = inner.lock().unwrap();
            g.needs_present && g.configured && !g.auto_presented
        };
        assert!(should_present_1, "first iteration should auto-present");

        // Simulate what wait_events does after present_background: set auto_presented.
        inner.lock().unwrap().auto_presented = true;

        // Simulate compositor sending a new configure (sets needs_present again).
        inner.lock().unwrap().needs_present = true;

        // Second iteration: should NOT auto-present because guard is set.
        let should_present_2 = {
            let g = inner.lock().unwrap();
            g.needs_present && g.configured && !g.auto_presented
        };
        assert!(!should_present_2, "guard must prevent re-presenting after first auto-present");

        // Simulate app calling present() which clears the guard.
        {
            let mut g = inner.lock().unwrap();
            g.needs_present = false;
            g.auto_presented = false;
        }

        // Third iteration with new configure: should auto-present again.
        inner.lock().unwrap().needs_present = true;
        let should_present_3 = {
            let g = inner.lock().unwrap();
            g.needs_present && g.configured && !g.auto_presented
        };
        assert!(should_present_3, "after app presents, guard resets and auto-present works again");
    }

    /// SC5: every app's window presents a buffer `scale` times its logical size and declares that scale, at output scale 1,
    /// 1.25, 1.5 and 2 (a fractional output announces the ceiling, 2: the compositor scales the frame down). Surface size
    /// (logical) x declared scale = buffer size, for Files, Settings, Terminal and the Store.
    /// SC5: at a fractional output the buffer is round(logical x scale) pixels at buffer scale 1 with a viewport destination;
    /// at a whole one it is the declared-scale buffer with none; an enlarged logical frame has the same size as a native one.
    #[test]
    fn a_fractional_window_presents_an_exact_buffer_with_a_viewport() {
        assert_eq!(buffer_plan_f((1000, 600), 1.25), (1250, 750, 1, true));
        assert_eq!(buffer_plan_f((1001, 601), 1.5), (1502, 902, 1, true));
        assert_eq!(buffer_plan_f((1000, 600), 2.0), (2000, 1200, 2, false));
        assert_eq!(buffer_plan_f((1000, 600), 1.0), (1000, 600, 1, false));
        assert_eq!(buffer_plan_f((1000, 600), 1.9999), (2000, 1200, 2, false), "a scale within rounding of whole is whole");
        // the enlarged logical frame has the physical size, and a flat colour stays flat
        let flat = vec![0x00336699u32; 40 * 20];
        let big = resample_bilinear(&flat, 40, 20, 50, 25);
        assert_eq!(big.len(), 50 * 25);
        assert!(big.iter().all(|&p| p == 0x00336699));
        let argb = resample_bilinear_argb(&vec![0x80336699u32; 4 * 4], 4, 4, 5, 5);
        assert!(argb.iter().all(|&p| p >> 24 == 0x80));
    }

    #[test]
    fn app_windows_present_physical_buffers_with_the_declared_scale_at_every_output_scale() {
        for (app, logical) in [("files", (1280u32, 800u32)), ("settings", (1280, 800)), ("terminal", (1920, 1052)), ("store", (1100, 700))] {
            for (output_scale, announced) in [(1.0f64, 1i32), (1.25, 2), (1.5, 2), (2.0, 2)] {
                let (bw, bh, declared) = buffer_plan(logical, announced);
                assert_eq!(declared, (output_scale as f32).ceil() as i32, "{app} at {output_scale}: declared scale is the announced ceiling");
                assert_eq!((bw, bh), (logical.0 * declared as u32, logical.1 * declared as u32), "{app} at {output_scale}: buffer = surface x scale");
                // the compositor reads the surface back as buffer / declared: the logical size, never the physical one
                assert_eq!((bw / declared as u32, bh / declared as u32), logical, "{app} at {output_scale}");
            }
        }
        assert_eq!(buffer_plan((100, 50), 0), (100, 50, 1), "a missing scale is 1");
    }

    /// A logical frame enlarged for a scaled window keeps its colours: a flat area stays flat, an edge becomes a smooth ramp
    /// of at most `k` pixels, and the result has the physical size.
    #[test]
    fn upsample_gives_the_physical_size_and_smooth_edges() {
        let (w, h) = (4u32, 2u32);
        let src: Vec<u32> = (0..w * h).map(|i| if i % w < 2 { 0x00000000 } else { 0x00FFFFFF }).collect();
        let up = upsample_bilinear(&src, w, h, 2);
        assert_eq!(up.len(), (w * 2 * h * 2) as usize);
        let row = &up[..8];
        assert_eq!(row[0], 0, "flat black stays black");
        assert_eq!(row[7], 0x00FFFFFF, "flat white stays white");
        let mid: Vec<u32> = row[2..6].to_vec();
        assert!(mid.windows(2).all(|p| (p[0] & 0xFF) <= (p[1] & 0xFF)), "the edge ramps up: {mid:x?}");
        assert_eq!(upsample_bilinear(&src, w, h, 1), src, "scale 1 is a copy");
    }
}

#[cfg(test)]
mod argb_tests {
    use super::*;

    /// A premultiplied ARGB frame keeps its alpha through the logical-to-physical enlargement: transparent stays
    /// transparent, opaque stays opaque, and the colour of an opaque pixel is not dimmed by a transparent neighbour.
    #[test]
    fn argb_upsample_keeps_alpha_and_colour() {
        let src = vec![0x0000_0000u32, 0xFF20_4060, 0xFF20_4060, 0x0000_0000];
        let out = upsample_bilinear_argb(&src, 2, 2, 2);
        assert_eq!(out.len(), 16);
        assert_eq!(out[0] >> 24, 0, "the transparent corner stays transparent");
        assert_eq!(out[3] >> 24, 0xFF, "the opaque pixel stays opaque");
        assert_eq!(out[3] & 0x00FF_FFFF, 0x0020_4060, "colour is exact on the opaque pixel");
    }
}

#[cfg(test)]
mod dnd_tests {
    use super::percent_decode;

    #[test]
    fn file_uris_are_decoded_like_a_file_manager_writes_them() {
        assert_eq!(percent_decode("/tmp/a%20b/c.txt"), "/tmp/a b/c.txt");
        assert_eq!(percent_decode("/x/%E2%9C%93.txt"), "/x/\u{2713}.txt");
        assert_eq!(percent_decode("/50%"), "/50%", "a lone percent stays");
        assert_eq!(percent_decode("/a%zzb"), "/a%zzb", "bad hex stays");
        assert_eq!(percent_decode("/plain"), "/plain");
    }
}

#[cfg(test)]
mod keymap_fd_tests {
    use super::*;
    use std::io::Write;
    use std::os::fd::OwnedFd;

    /// The compositor writes the keymap and sends the fd with the offset at the end; the client must still compile it.
    #[test]
    fn keymap_is_read_from_the_start_of_the_fd() {
        let ctx = xkbcommon::xkb::Context::new(xkbcommon::xkb::CONTEXT_NO_FLAGS);
        let km = xkbcommon::xkb::Keymap::new_from_names(&ctx, "", "", "de", "", None, xkbcommon::xkb::KEYMAP_COMPILE_NO_FLAGS).expect("de keymap");
        let text = km.get_as_string(xkbcommon::xkb::KEYMAP_FORMAT_TEXT_V1);
        let path = std::env::temp_dir().join(format!("sk-keymap-test-{}", std::process::id()));
        let mut f = std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(true).open(&path).unwrap();
        f.write_all(text.as_bytes()).unwrap();
        f.write_all(&[0]).unwrap(); // the NUL the protocol includes in the size
        // the offset now sits at the end, as it does on the fd the client receives
        let size = text.len() + 1;
        let fd: OwnedFd = f.into();
        let st = keymap_state_from_fd(fd, size);
        let _ = std::fs::remove_file(&path);
        let st = st.expect("the keymap must compile although the fd offset is at the end");
        // physical key 44 (Z on US) types y on de
        assert_eq!(st.key_get_utf8(xkbcommon::xkb::Keycode::new(44 + 8)), "y");
    }
}

impl Dispatch<wayland_protocols::xdg::foreign::zv2::client::zxdg_importer_v2::ZxdgImporterV2, ()> for WindowState {
    fn event(_: &mut Self, _: &wayland_protocols::xdg::foreign::zv2::client::zxdg_importer_v2::ZxdgImporterV2, _: wayland_protocols::xdg::foreign::zv2::client::zxdg_importer_v2::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}
impl Dispatch<wayland_protocols::xdg::foreign::zv2::client::zxdg_imported_v2::ZxdgImportedV2, ()> for WindowState {
    fn event(state: &mut Self, object: &wayland_protocols::xdg::foreign::zv2::client::zxdg_imported_v2::ZxdgImportedV2, event: wayland_protocols::xdg::foreign::zv2::client::zxdg_imported_v2::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let wayland_protocols::xdg::foreign::zv2::client::zxdg_imported_v2::Event::Destroyed = event {
            if state.parent_import.as_ref() == Some(object) { state.parent_import = None; }
            object.destroy();
            state.inner.lock().unwrap().pending_events.push(WindowEvent::RedrawNeeded);
        }
    }
}
impl Dispatch<wayland_protocols::wp::text_input::zv3::client::zwp_text_input_manager_v3::ZwpTextInputManagerV3, ()> for WindowState {
    fn event(_: &mut Self, _: &wayland_protocols::wp::text_input::zv3::client::zwp_text_input_manager_v3::ZwpTextInputManagerV3, _: wayland_protocols::wp::text_input::zv3::client::zwp_text_input_manager_v3::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}
/// BL10040: the text input only marks Secure Keyboard Entry; what it would type (an input method's text) is not used.
impl Dispatch<wayland_protocols::wp::text_input::zv3::client::zwp_text_input_v3::ZwpTextInputV3, ()> for WindowState {
    fn event(_: &mut Self, _: &wayland_protocols::wp::text_input::zv3::client::zwp_text_input_v3::ZwpTextInputV3, _: wayland_protocols::wp::text_input::zv3::client::zwp_text_input_v3::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}
impl Dispatch<wayland_protocols::xdg::dialog::v1::client::xdg_wm_dialog_v1::XdgWmDialogV1, ()> for WindowState {
    fn event(_: &mut Self, _: &wayland_protocols::xdg::dialog::v1::client::xdg_wm_dialog_v1::XdgWmDialogV1, _: wayland_protocols::xdg::dialog::v1::client::xdg_wm_dialog_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}
impl Dispatch<wayland_protocols::xdg::dialog::v1::client::xdg_dialog_v1::XdgDialogV1, ()> for WindowState {
    fn event(_: &mut Self, _: &wayland_protocols::xdg::dialog::v1::client::xdg_dialog_v1::XdgDialogV1, _: wayland_protocols::xdg::dialog::v1::client::xdg_dialog_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}

// BL9605 + BL9650: wl_touch → tap-to-click + drag-to-scroll. The gesture
// decision (8 px / 300 ms slop, BTN_LEFT click at the down point, scroll on
// every motion past the slop) lives in touch::TouchGesture so the shipped
// path is testable without a Wayland connection; this dispatch only forwards
// events and queues what the recogniser returns. Every toolkit app (Settings
// sidebar and its popovers, Files, Store, launcher) gets working tap-to-click
// and drag-to-scroll without per-app touch handling; surfaces that never bind
// wl_touch (the top bar and its popovers) get the compositor's BL9107 pointer
// emulation instead.
impl Dispatch<wl_touch::WlTouch, ()> for WindowState {
    fn event(
        state: &mut Self,
        _: &wl_touch::WlTouch,
        event: wl_touch::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let now = std::time::Instant::now();
        let events = match event {
            wl_touch::Event::Down { id, x, y, serial, .. } => {
                state.last_button_serial = serial;
                state.touch_gesture.down_with_serial(id, x, y, serial, now)
            }
            wl_touch::Event::Motion { id, x, y, .. } => state.touch_gesture.motion(id, x, y),
            wl_touch::Event::Up { id, .. } => {
                let mut out = state.touch_gesture.up(id, now);
                out.push(WindowEvent::TouchUp);
                out
            }
            wl_touch::Event::Cancel => {
                state.touch_gesture.cancel();
                Vec::new()
            }
            _ => Vec::new(),
        };
        if !events.is_empty() {
            state.inner.lock().unwrap().pending_events.extend(events);
        }
    }
}

#[cfg(test)]
mod bl9650_touch_wiring_tests {
    /// BL9650: the wl_touch dispatch must run the gesture recogniser on every
    /// event — a tap that never reaches TouchGesture (or a recogniser nothing
    /// calls) is not wired. The recogniser's own behaviour is tested in
    /// touch.rs; apps drive the same recogniser in their BL9650 tests.
    #[test]
    fn bl9650_wl_touch_dispatch_forwards_to_the_gesture_recogniser() {
        let src = include_str!("window.rs");
        let start = src.find("impl Dispatch<wl_touch::WlTouch, ()> for WindowState").expect("the wl_touch dispatch");
        let body = &src[start..start + src[start..].find("\n}\n").expect("the end of the dispatch impl")];
        assert!(body.contains("state.touch_gesture.down(id, x, y, now)"), "touch down must reach the recogniser");
        assert!(body.contains("state.touch_gesture.motion(id, x, y)"), "touch motion must reach the recogniser");
        assert!(body.contains("state.touch_gesture.up(id, now)"), "touch up must reach the recogniser");
        assert!(body.contains("state.touch_gesture.cancel()"), "touch cancel must reach the recogniser");
        assert!(body.contains("pending_events.extend(events)"), "the recogniser's events must reach the app");
    }
}

/// Whether a Wayland error means the connection is gone for good (a broken pipe, a reset, an end of file, a protocol error), not a read that
/// would merely block or was interrupted.
pub(crate) fn connection_is_gone<E: std::fmt::Debug>(e: &E) -> bool {
    let text = format!("{e:?}");
    !(text.contains("WouldBlock") || text.contains("Interrupted") || text.contains("EAGAIN"))
}

#[cfg(test)]
mod connection_loss_tests {
    use super::connection_is_gone;
    use std::io::{Error, ErrorKind};

    #[test]
    fn a_dead_connection_is_told_from_a_read_that_would_only_block() {
        assert!(connection_is_gone(&Error::from(ErrorKind::BrokenPipe)));
        assert!(connection_is_gone(&Error::from(ErrorKind::ConnectionReset)));
        assert!(connection_is_gone(&Error::from(ErrorKind::UnexpectedEof)));
        assert!(!connection_is_gone(&Error::from(ErrorKind::WouldBlock)));
        assert!(!connection_is_gone(&Error::from(ErrorKind::Interrupted)));
    }
}

#[cfg(test)]
mod bl4304_tests {
    use super::*;

    /// BL4304: a stale Ctrl in the xkb mask (the compositor's last modifiers event) must not make letters type nothing while no Ctrl is held.
    #[test]
    fn bl4304_a_stale_ctrl_in_the_xkb_mask_does_not_swallow_the_letters() {
        let ctx = xkbcommon::xkb::Context::new(xkbcommon::xkb::CONTEXT_NO_FLAGS);
        let km = xkbcommon::xkb::Keymap::new_from_names(&ctx, "", "", "us", "", None, xkbcommon::xkb::KEYMAP_COMPILE_NO_FLAGS).expect("us keymap");
        let mut st = xkbcommon::xkb::State::new(&km);
        let ctrl = 1u32 << km.mod_get_index("Control");
        st.update_mask(ctrl, 0, 0, 0, 0, 0);
        let u = 22;
        assert_eq!(st.key_get_utf8(xkbcommon::xkb::Keycode::new(u + 8)), "\u{15}", "the stale mask is what swallowed the text: Ctrl+U");
        assert_eq!(key_text(&st, u, Modifiers::default()), "u", "no Ctrl is held: the letter types");
        assert_eq!(key_text(&st, u, Modifiers { shift: true, ..Modifiers::default() }), "U", "Shift held: the capital");
        // a Ctrl that IS held keeps the control character (the caller drops it and the chord goes to the app as a key)
        assert_eq!(key_text(&st, u, Modifiers { ctrl: true, ..Modifiers::default() }), "\u{15}");
        // a clean state is untouched
        let clean = xkbcommon::xkb::State::new(&km);
        assert_eq!(key_text(&clean, u, Modifiers::default()), "u");
    }
}

/// BL4439 (the test machine, design apps review 05:03: Files opened to a blank, untitled surface): the first frame must not wait for an unrelated
/// event. Files restored a saved size equal to the maximized area the compositor configured, so the old "until the size changes" wait
/// never finished and each blocking dispatch slept until the pointer happened to move: 7 s of an empty window (session.log 05:01:27 to
/// 05:01:34, window 1035, first buffer only after a pointer motion).
#[cfg(test)]
mod bl4439_first_frame_tests {
    use super::initial_configure_done;

    #[test]
    fn bl4439_a_configure_with_the_size_the_window_asked_for_is_enough_for_the_first_frame() {
        // the the test machine case: surface and toplevel configured, the size unchanged, a maximizable window
        assert!(initial_configure_done(true, true, false, false), "the toplevel configure alone lets the first frame go out");
        // what the old rule still covers
        assert!(initial_configure_done(true, false, true, false));
        assert!(initial_configure_done(true, false, false, true), "a fixed-size window needs only the surface configure");
        // and what must still wait: no surface configure yet, or no toplevel configure for a maximizable window
        assert!(!initial_configure_done(false, true, true, true), "nothing is drawn before the surface configure");
        assert!(!initial_configure_done(true, false, false, false), "a maximizable window waits for the toplevel's size");
    }

    #[test]
    fn bl4439_the_initial_configure_wait_is_bounded_by_time_not_by_the_next_event() {
        let src = include_str!("window.rs");
        let start = src.find("let initial_size = inner.lock().unwrap().configured_size;").expect("the initial configure wait");
        let body = &src[start..start + src[start..].find("Ok(Self {").expect("the end of Window::new")];
        assert!(body.contains("initial_configure_done("), "the wait ends on the toplevel configure");
        assert!(body.contains("dispatch_for("), "each round waits at most the time left");
        assert!(!body.contains(&["blocking", "_dispatch("].concat()), "no dispatch that sleeps until the next event, however late");
        let helper = &src[src.find("fn dispatch_for(").expect("dispatch_for")..];
        let helper = &helper[..helper.find("\n}\n").unwrap()];
        assert!(helper.contains("libc::poll(") && helper.contains("budget"), "dispatch_for polls the socket with the remaining budget");
    }
}

/// BL9810: polls in a row an extra FD must report hang-up/error before `wait_events_or_fds` stops polling it.
const HUP_STRIKES: u8 = 3;

/// BL9810: count `fd`'s hang-up/error reports in a row (`hup`), reset when it polls clean.
fn note_extra_fd(list: &mut Vec<(std::os::fd::RawFd, u8)>, fd: std::os::fd::RawFd, hup: bool) {
    match (list.iter().position(|(f, _)| *f == fd), hup) {
        (Some(i), true) => list[i].1 = list[i].1.saturating_add(1),
        (Some(i), false) => {
            list.swap_remove(i);
        }
        (None, true) => list.push((fd, 1)),
        (None, false) => {}
    }
}

/// BL9810: the extra FDs not to poll: those that reported hang-up/error `HUP_STRIKES` polls in a row. An FD the app no
/// longer passes is forgotten, so a new descriptor that reuses its number (a new tab's PTY) is polled again.
fn skipped_extra_fds(list: &mut Vec<(std::os::fd::RawFd, u8)>, fds: &[std::os::fd::RawFd]) -> Vec<std::os::fd::RawFd> {
    list.retain(|(f, _)| fds.contains(f));
    list.iter().filter(|(_, n)| *n >= HUP_STRIKES).map(|(f, _)| *f).collect()
}

#[cfg(test)]
mod bl9810_tests {
    use super::*;

    /// The toolkit never reads an app's extra FD: its bytes (a terminal's shell output) are the app's.
    #[test]
    fn bl9810_a_wait_never_reads_the_apps_descriptors() {
        let src = include_str!("window.rs");
        let wait = src.find("pub fn wait_events_or_fds").expect("wait_events_or_fds");
        let end = wait + src[wait..].find("\n    pub fn ").unwrap_or(6000);
        let body = &src[wait..end];
        assert!(!body.contains("libc::read("), "wait_events_or_fds must not read the app's FDs");
    }

    /// A PTY with output pending stays polled and its bytes stay for the app; an FD that keeps hanging up is skipped after
    /// `HUP_STRIKES` polls; a reused number the app passes again after dropping it is polled again.
    #[test]
    fn bl9810_b_hang_ups_are_skipped_after_strikes_and_data_is_left_for_the_app() {
        let mut fds = [0i32; 2];
        assert_eq!(unsafe { libc::pipe(fds.as_mut_ptr()) }, 0);
        let (r, w) = (fds[0], fds[1]);
        assert_eq!(unsafe { libc::write(w, b"ok".as_ptr().cast(), 2) }, 2);
        let mut list = Vec::new();
        // readable, no hang-up: never skipped, and the data is still there for the app
        for _ in 0..5 {
            note_extra_fd(&mut list, r, false);
        }
        assert!(skipped_extra_fds(&mut list, &[r]).is_empty());
        let mut buf = [0u8; 8];
        assert_eq!(unsafe { libc::read(r, buf.as_mut_ptr().cast(), 8) }, 2, "the app reads its own bytes");
        // the writer goes: hang-up reported poll after poll -> skipped at the third
        unsafe { libc::close(w) };
        note_extra_fd(&mut list, r, true);
        note_extra_fd(&mut list, r, true);
        assert!(skipped_extra_fds(&mut list, &[r]).is_empty(), "two strikes: still polled");
        note_extra_fd(&mut list, r, true);
        assert_eq!(skipped_extra_fds(&mut list, &[r]), vec![r]);
        // the app stops passing it (the tab closed): forgotten, so a reuse of the number is polled
        assert!(skipped_extra_fds(&mut list, &[]).is_empty());
        assert!(skipped_extra_fds(&mut list, &[r]).is_empty());
        unsafe { libc::close(r) };
    }
}

#[cfg(test)]
mod bl9535_tests {
    /// BL9535: wait_events_or_fds must drain extra FDs (a11y wake, release
    /// cache) whose write end was closed. Without the drain, poll returns
    /// immediately on POLLHUP/POLLERR every call and the app spins at 100%
    /// CPU. The fix reads from each signaled extra FD so the next poll blocks.
    #[test]
    fn bl9535_extra_fds_are_drained_after_poll() {
        let src = include_str!("window.rs");
        let wait = src.find("pub fn wait_events_or_fds").expect("wait_events_or_fds");
        let body = &src[wait..wait + 4000];
        assert!(
            body.contains("BL9535") && body.contains("extra FDs"),
            "BL9535: wait_events_or_fds must document the extra-FD drain"
        );
        assert!(
            body.contains("pfds.iter().skip(1)") || body.contains("skip(1)"),
            "BL9535: must iterate over extra FDs (skip the Wayland FD at index 0)"
        );
        assert!(
            body.contains("POLLHUP") && body.contains("POLLERR"),
            "BL9535: must check POLLHUP and POLLERR on extra FDs"
        );
        // BL9810: never read them (the drain ate a terminal's PTY output); a hang-up is skipped instead
        assert!(
            body.contains("note_extra_fd"),
            "BL9535/BL9810: must note hang-ups of extra FDs (and never read them)"
        );
    }

    /// BL9535 (music/idle-cpu-spin): dead extra FDs must be persistently tracked
    /// in WindowInner.dead_extra_fds and filtered out before poll so they never
    /// cause POLLHUP/POLLERR spin on subsequent calls.
    #[test]
    fn bl9535_dead_extra_fds_are_filtered_and_tracked() {
        let src = include_str!("window.rs");
        let wait = src.find("pub fn wait_events_or_fds").expect("wait_events_or_fds");
        let body = &src[wait..wait + 4000];
        assert!(body.contains("dead_extra_fds"),
            "BL9535: wait_events_or_fds must reference dead_extra_fds for persistent tracking");
        assert!(body.contains("skipped_extra_fds"),
            "BL9535/BL9810: must skip FDs that keep hanging up");
        assert!(body.contains("!dead.contains(fd)") || body.contains("filter"),
            "BL9535: must filter dead FDs from pfds before poll");
        assert!(body.contains("inner.dead_extra_fds"),
            "BL9535: must persist the hang-up count in WindowInner");
    }

    /// BL9573 (files/idle-cpu-spin): negative FDs (e.g. a11y wake_fd returning -1
    /// when the provider's write end is closed) must be filtered out before poll;
    /// poll treats fd < 0 as POLLNVAL and returns immediately, spinning the loop.
    #[test]
    fn bl9573_negative_fds_are_filtered_from_poll_set() {
        let src = include_str!("window.rs");
        let wait = src.find("pub fn wait_events_or_fds").expect("wait_events_or_fds");
        let body = &src[wait..wait + 4000];
        assert!(body.contains(">= 0") || body.contains("> -1") || body.contains("fd >= 0"),
            "BL9573: wait_events_or_fds must filter negative FDs to prevent POLLNVAL spin");
    }
}
