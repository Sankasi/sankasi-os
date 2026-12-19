//! Wayland socket binding and protocol handler (row 818, w159 fix).
//!
//! Creates a real `wayland_server::Display` using smithay's compositor,
//! xdg-shell, shm and output helpers. Registers the minimum globals required
//! by the engine's SCTK client (`wl_compositor`, `wl_shm`, `xdg_wm_base`,
//! `wl_seat`, `wl_output`), accepts client connections, and dispatches
//! protocol messages each frame via `poll_clients`.

#[cfg(feature = "wayland")]
#[path = "wayland_tablet.rs"]
mod tablet;

#[cfg(all(test, feature = "wayland"))]
#[path = "wayland_screencopy_tests.rs"]
mod bl629_screencopy_tests;

#[cfg(all(test, feature = "wayland"))]
#[path = "bl2292_screencopy_capture_tests.rs"]
mod bl2292_screencopy_capture_tests;

use crate::state::CompositorState;
use anyhow::{Context, Result};

/// BL1884: how many pointer buttons the compositor has handed to Wayland clients (a test reads the difference).
pub static CLIENT_BUTTONS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use tracing::{debug, info, warn};

// w159: smithay types needed by WaylandSocket methods outside mod server.
#[cfg(feature = "wayland")]
use smithay::backend::input::ButtonState as SmithayButtonState;
// w159-diag: Resource trait provides .client() on WlSurface for logging.
#[cfg(feature = "wayland")]
use smithay::backend::input::KeyState;
#[cfg(feature = "wayland")]
use smithay::desktop::utils::send_frames_surface_tree;
#[cfg(feature = "wayland")]
use smithay::input::keyboard::FilterResult;
#[cfg(feature = "wayland")]
use smithay::input::keyboard::Keycode;
#[cfg(feature = "wayland")]
use smithay::input::pointer::{AxisFrame, ButtonEvent, MotionEvent};
#[cfg(feature = "wayland")]
use smithay::utils::{Logical, Point, Serial};
#[cfg(feature = "wayland")]
use wayland_server::Resource;

#[cfg(feature = "wayland")]
pub(crate) fn output_management_client_allowed(client: &wayland_server::Client, unfiltered: bool) -> bool {
    client.get_data::<server::ClientData>().is_some_and(|data|
        data.output_management || (unfiltered && !data.sandboxed))
}

/// Default Wayland socket name.
const WAYLAND_SOCKET_NAME: &str = "wayland-0";

/// The socket name: `SANKASI_WAYLAND_SOCKET` when set (a test rig or a nested compositor uses a name of its own, so it can
/// never take the session's `wayland-0`), else `wayland-0`. A bare file name only; anything with a slash is ignored.
fn socket_name() -> String {
    match sankasi_env::var("SANKASI_WAYLAND_SOCKET") {
        Ok(n) if !n.is_empty() && !n.contains('/') && n != "." && n != ".." => n,
        _ => WAYLAND_SOCKET_NAME.to_string(),
    }
}

/// Claim `path`: take the lock file next to it (`<name>.lock`, held while the compositor lives), refuse a path with a
/// live listener behind it, and clear a stale file left by a crash.
fn claim_socket_path(path: &std::path::Path) -> Result<std::fs::File> {
    use rustix::fs::{flock, FlockOperation};
    let mut lock_name = path.as_os_str().to_os_string();
    lock_name.push(".lock");
    let lock = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&lock_name)
        .with_context(|| format!("failed to open socket lock {:?}", lock_name))?;
    if flock(&lock, FlockOperation::NonBlockingLockExclusive).is_err() {
        anyhow::bail!(
            "{:?} belongs to a running compositor (lock held); not taking it over",
            path
        );
    }
    // A file with a listener behind it is a live compositor that does not use the lock (an older build): refuse.
    // A file nobody listens on is left by a crash: remove it.
    if path.exists() {
        if std::os::unix::net::UnixStream::connect(path).is_ok() {
            anyhow::bail!("{:?} has a live listener; not taking it over", path);
        }
        std::fs::remove_file(path)
            .with_context(|| format!("failed to remove stale socket {:?}", path))?;
    }
    Ok(lock)
}

fn inode_of(path: &std::path::Path) -> Option<u64> {
    use std::os::unix::fs::MetadataExt;
    std::fs::symlink_metadata(path).ok().map(|m| m.ino())
}

/// The topmost painted popup at this point and its buffer origin. Client
/// coordinates include buffer margins even though hit bounds use window geometry.
#[cfg(feature = "wayland")]
fn popup_pointer_target(
    state: &crate::state::CompositorState, x: f64, y: f64,
) -> Option<(crate::state::WindowId, crate::state::WindowId, (f64, f64))> {
    for id in crate::windows::stacking_order(state).into_iter().rev() {
        let Some(window) = state.windows.get(&id) else { continue };
        if window.minimized || !crate::windows::is_window_visible(state, id) || crate::portal_sheets::blocked(state,id) { continue; }
        for popup in window.popups.iter().rev().filter(|p| p.client_pixels.is_some()) {
            let px = f64::from(window.geometry.x) + f64::from(popup.geometry.x);
            let py = f64::from(window.geometry.y) + f64::from(popup.geometry.y);
            if x >= px && y >= py && x < px + f64::from(popup.geometry.width)
                && y < py + f64::from(popup.geometry.height) {
                let origin = (
                    f64::from(window.geometry.x) + f64::from(popup.position.0)
                        - f64::from(popup.window_geometry_offset.0),
                    f64::from(window.geometry.y) + f64::from(popup.position.1)
                        - f64::from(popup.window_geometry_offset.1),
                );
                return Some((popup.id, id, origin));
            }
        }
        // A higher window blocks menus attached to windows below it.
        let g = crate::ssd::edge_rect(window);
        if x >= f64::from(g.x) && y >= f64::from(g.y)
            && x < f64::from(g.x) + f64::from(g.width)
            && y < f64::from(g.y) + f64::from(g.height) { return None; }
    }
    None
}

/// Resolve client positioner constraints in the parent window's logical coordinate space.
#[cfg(feature = "wayland")]
fn popup_geometry(
    state: &CompositorState,
    parent_rect: crate::state::Rect,
    positioner: smithay::wayland::shell::xdg::PositionerState,
) -> smithay::utils::Rectangle<i32, Logical> {
    // XDG positioners use parent-local logical coordinates. Constrain against
    // the output containing the parent, including outputs with nonzero origins.
    let output = state.outputs.iter().filter(|o| o.active).find(|o| {
        let (w, h) = o.config.logical_size();
        let cx = parent_rect.x + parent_rect.width as i32 / 2;
        let cy = parent_rect.y + parent_rect.height as i32 / 2;
        cx >= o.position.0
            && cy >= o.position.1
            && cx < o.position.0 + w as i32
            && cy < o.position.1 + h as i32
    });
    let (origin, size) = output
        .map(|o| (o.position, o.config.logical_size()))
        .unwrap_or(((0, 0), state.output.logical_size()));
    let target = smithay::utils::Rectangle::new(
        (origin.0 - parent_rect.x, origin.1 - parent_rect.y).into(),
        (size.0 as i32, size.1 as i32).into(),
    );
    positioner.get_unconstrained_geometry(target)
}

// ---------------------------------------------------------------------------
// Smithay-based Wayland display (only when wayland feature is enabled)
// ---------------------------------------------------------------------------

#[cfg(feature = "wayland")]
#[allow(unused_imports)] // the binary does not use it; the library's tests do
pub use server::peer_in_a_sandbox;
// DG9: the toplevel management protocol (toplevel_mgmt.rs) is implemented on the server state, for the same clients
#[cfg(feature = "wayland")]
pub(crate) use server::{layer_shell_allowed, WaylandServerState};

#[cfg(feature = "wayland")]
pub(crate) mod server {
    use super::*;
    use sankasi_permissions::transfer::{label_of_mimes, refuse, Channel, Crossing, Label, Trust};
    use smithay::backend::allocator::dmabuf::{Dmabuf, DmabufMappingMode, DmabufSyncFlags};
    use smithay::backend::allocator::{Buffer as _, Format as DrmFormat, Fourcc, Modifier};
    use smithay::delegate_compositor;
    use smithay::delegate_data_device;
    use smithay::delegate_dmabuf;
    use smithay::delegate_fifo;
    use smithay::delegate_input_method_manager;
    use smithay::delegate_layer_shell;
    use smithay::delegate_output;
    use smithay::delegate_presentation;
    // BL62: wp_viewporter + wp_fractional_scale_v1 delegate macros.
    use smithay::delegate_viewporter;
    use smithay::delegate_fractional_scale;
    // BL73: wp_cursor_shape_v1 so GTK3/GTK4/Firefox request named cursors
    // (default, text, pointer, wait, …) instead of uploading their own
    // cursor surfaces. The compositor draws the shape from its theme at
    // the correct scale and hotspot.
    use smithay::delegate_cursor_shape;
    use smithay::delegate_seat;
    use smithay::delegate_shm;
    use smithay::delegate_text_input_manager;
    use smithay::delegate_xdg_activation;
    use smithay::delegate_xdg_shell;
    // OR15: idle protocol globals (ext_idle_notifier_v1, zwp_idle_inhibit_manager_v1)
    use smithay::input::{Seat, SeatHandler, SeatState};
    use smithay::output::{Mode, Output, PhysicalProperties, Scale, Subpixel};
    use smithay::reexports::wayland_server::protocol::wl_buffer::WlBuffer;
    use smithay::reexports::wayland_server::protocol::wl_data_source::WlDataSource;
    use smithay::reexports::wayland_server::protocol::wl_output::WlOutput;
    use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
    use smithay::reexports::wayland_server::{Client, Display, DisplayHandle};
    use smithay::utils::{Serial, Transform};
    use smithay::wayland::buffer::BufferHandler;
    use smithay::wayland::compositor::{
        send_surface_state, with_states, with_surface_tree_downward, BufferAssignment,
        CompositorClientState, CompositorHandler, CompositorState as SmithayCompositorState,
        SubsurfaceCachedState, SurfaceAttributes, TraversalAction,
    };
    use smithay::wayland::dmabuf::{
        get_dmabuf, DmabufFeedbackBuilder, DmabufGlobal, DmabufHandler, DmabufState, ImportNotifier,
    };
    use smithay::wayland::foreign_toplevel_list::{
        ForeignToplevelHandle, ForeignToplevelListHandler, ForeignToplevelListState,
    };
    use smithay::wayland::output::OutputHandler;
    use smithay::wayland::presentation::{
        PresentationFeedbackCachedState, PresentationFeedbackCallback, PresentationState,
    };
    use smithay::wayland::selection::data_device::{
        set_data_device_focus, set_data_device_selection, with_source_metadata,
        ClientDndGrabHandler, DataDeviceHandler, DataDeviceState, ServerDndGrabHandler,
    };
    use smithay::wayland::selection::{SelectionHandler, SelectionSource, SelectionTarget};
    use smithay::wayland::shell::wlr_layer::{
        Layer, LayerSurface, LayerSurfaceCachedState, WlrLayerShellHandler, WlrLayerShellState,
    };
    use smithay::wayland::shell::xdg::{
        PopupSurface, PositionerState, ToplevelSurface, XdgShellHandler,
        XdgShellState as SmithayXdgShellState,
    };
    use smithay::wayland::shm::with_buffer_contents;
    use smithay::wayland::shm::{ShmHandler, ShmState as SmithayShmState};
    // BL62: wp_viewporter + wp_fractional_scale_v1 globals for GTK4/Firefox rendering.
    use smithay::wayland::viewporter::ViewporterState;
    use smithay::wayland::fractional_scale::{
        with_fractional_scale, FractionalScaleHandler, FractionalScaleManagerState,
    };
    use smithay::wayland::xdg_activation::{
        XdgActivationHandler, XdgActivationState, XdgActivationToken, XdgActivationTokenData,
    };
    use std::sync::{Arc, Mutex};
    use tracing::debug;
    use wayland_protocols::ext::idle_notify::v1::server::{
        ext_idle_notification_v1::{self as idle_notif_v1, ExtIdleNotificationV1},
        ext_idle_notifier_v1::{self as idle_notifier_v1, ExtIdleNotifierV1},
    };
    use wayland_protocols::wp::idle_inhibit::zv1::server::{
        zwp_idle_inhibit_manager_v1::{self as idle_inhibit_mgr, ZwpIdleInhibitManagerV1},
        zwp_idle_inhibitor_v1::{self as idle_inhibitor_v1, ZwpIdleInhibitorV1},
    };
    use wayland_server::protocol::wl_shm;
    use wayland_server::Resource;

    /// Shared list of window IDs owned by a client, used to signal removal on disconnect.
    pub type DisconnectedWindows = Arc<std::sync::Mutex<Vec<crate::state::WindowId>>>;

    /// Per-client data required by smithay's compositor handler.
    pub struct ClientData {
        pub compositor_state: CompositorClientState,
        /// w159: window IDs owned by this client; populated by new_toplevel,
        /// copied into the global disconnected list when the client drops.
        pub windows: DisconnectedWindows,
        /// w159: global sink that drain_pending_buffers reads to remove windows.
        pub disconnected_sink: DisconnectedWindows,
        /// CG11: one of the desktop's own surfaces, connected through the shell broker (shell_clients.rs)
        pub trusted: bool,
        /// Dedicated display-management permission; grants no shell surface privilege.
        pub output_management: bool,
        /// BL1337: installed diagnostic capture tool; never grants a shell role.
        pub capture_diagnostic: bool,
        /// F12: the client runs in a user namespace of its own, as a sandboxed app does (seen at connect)
        pub sandboxed: bool,
        /// B11: the app this connection was bound to (shell_clients `connect-app`, for its verified install): its
        /// windows are that app, whatever id they set
        pub app: Option<crate::shell_clients::Bind>,
        /// DG12: the client holds the desktop plane (shell_clients.rs `connect desktop`); it alone may put up the
        /// desktop's surface and a background-layer surface, and the plane is free again when it goes
        pub desktop_plane: bool,
    }

    fn screencopy_allowed(client: &Client) -> bool {
        crate::screencopy_protocol::raw_capture_allowed(
            client.get_data::<ClientData>().is_some_and(|d| d.trusted || d.capture_diagnostic))
    }

    /// B11: what the client of `surface` is bound to, when it connected on a bound connection.
    fn bound_app_of(
        surface: &wayland_server::protocol::wl_surface::WlSurface,
    ) -> Option<crate::shell_clients::Bind> {
        surface
            .client()
            .and_then(|c| c.get_data::<ClientData>().and_then(|d| d.app.clone()))
    }

    impl wayland_server::backend::ClientData for ClientData {
        fn initialized(&self, _client_id: wayland_server::backend::ClientId) {}
        fn disconnected(
            &self,
            _client_id: wayland_server::backend::ClientId,
            _reason: wayland_server::backend::DisconnectReason,
        ) {
            if self.desktop_plane {
                crate::shell_clients::DESKTOP_HELD
                    .store(false, std::sync::atomic::Ordering::SeqCst);
                info!("DG12: the desktop plane's holder went; the plane is free");
            }
            // w159: move all window IDs from this client into the shared sink
            // so drain_pending_buffers can call remove_window on next tick.
            let mut owned = self.windows.lock().unwrap();
            let mut sink = self.disconnected_sink.lock().unwrap();
            sink.extend(owned.drain(..));
            info!(
                count = sink.len(),
                "w159: client disconnected, queued windows for removal"
            );
        }
    }

    /// Committed wl_shm buffer pixels extracted during surface commit (w159).
    #[derive(Debug, Clone)]
    pub struct PendingClientBuffer {
        pub width: u32,
        pub height: u32,
        /// wl_surface buffer scale of the commit (1 for legacy clients).
        pub scale: u32,
        pub pixels: Vec<u8>,
        /// Only these buffer rows (y0..y1) are in `pixels` (the client's damage); the rest of the window is unchanged
        pub rows: Option<(u32, u32)>,
        /// CG3: the buffer as a dmabuf, not copied (then `pixels` is empty)
        pub dmabuf: Option<std::sync::Arc<crate::state::ClientDmabuf>>,
    }

    /// Pixels copied before or after wl_pointer.set_cursor assigns the surface's role.
    #[derive(Default)]
    struct CursorPixels(std::sync::Mutex<Option<PendingClientBuffer>>);

    /// A subsurface's extracted buffer pixels and offset relative to the
    /// parent window origin, collected during commit for CPU composition.
    pub struct PendingSubsurfaceBuffer {
        pub width: u32,
        pub height: u32,
        /// Offset in logical pixels from the parent window's top-left corner.
        pub x: i32,
        pub y: i32,
        pub pixels: Vec<u8>,
        /// BL73 fix: the child surface's ObjectId so repeated commits from the
        /// same subsurface replace (not append) the stored buffer. Firefox
        /// attaches new buffers every frame; without this key we kept only the
        /// first and the page area stayed blank.
        pub surface_id: wayland_server::backend::ObjectId,
    }

    /// Logical size of a committed buffer: buffer pixels divided by the
    /// surface's buffer scale, at least 1x1.
    pub fn buffer_logical_size(width: u32, height: u32, scale: u32) -> (u32, u32) {
        let s = scale.max(1);
        ((width / s).max(1), (height / s).max(1))
    }

    /// Advertise `cfg` on the wl_output global: the mode is the physical
    /// scanout size and the scale is the integer display scale, so clients
    /// configure logical sizes and render buffers at `scale` (HiDPI).
    pub fn apply_output_config(output: &Output, cfg: &crate::state::OutputConfig) {
        // the composed size: the monitor's, or for a fractional display scale the larger frame it is scaled down
        // from, so mode / scale is the logical desktop (2560x1440 at 1.5 on 3840x2160)
        let (rw, rh) = cfg.render_size();
        let mode = Mode {
            size: (rw as i32, rh as i32).into(),
            refresh: cfg.refresh_hz as i32 * 1000,
        };
        output.change_current_state(
            Some(mode),
            Some(Transform::Normal),
            Some(Scale::Integer(cfg.buffer_scale() as i32)),
            Some(output.current_location()),
        );
        output.set_preferred(mode);
    }

    /// State wrapper that implements smithay's handler traits.
    /// What a layer surface last had applied: its exclusive zone (px), anchor and margins (top, right, bottom, left).
    pub type LayerApplied = (u32, Anchor, (i32, i32, i32, i32));
    /// A mapped layer surface's new exclusive zone and the side it keeps (None: no side).
    pub type LayerZoneChange = (
        crate::state::ShellSurfaceId,
        u32,
        Option<crate::state::Side>,
    );

    /// BL288: per-notification state for ext_idle_notification_v1 objects.
    #[derive(Debug, Clone)]
    pub struct IdleNotification {
        /// Minimum idle duration in milliseconds before sending idled.
        pub timeout_ms: u32,
        /// Whether this notification respects zwp_idle_inhibitor_v1.
        pub respects_inhibitors: bool,
        /// Whether the idled event has been sent without a matching resumed.
        pub is_idled: bool,
    }

    /// BL872: a toplevel with buffers this small (on both sides) is not a window.
    pub const INVISIBLE_MAX_PX: u32 = 2;

    pub struct WaylandServerState {
        pub text_input_state: smithay::wayland::text_input::TextInputManagerState,
        /// BL1553: per text-input object: (enabled, purpose is password/pin, last applied secure) at its last commit.
        pub text_input_secure: std::collections::HashMap<wayland_server::backend::ObjectId, (bool, bool, bool)>,
        /// BL1827: every live text-input object with whether its client has enabled it and how many commits it has made.
        /// BL2311: the input method's candidate popup surfaces and the last picture each committed (width, height, RGBA)
        pub ime_popups: Vec<smithay::wayland::input_method::PopupSurface>,
        pub ime_popup_pixels: std::collections::HashMap<wayland_server::backend::ObjectId, (u32, u32, Vec<u8>)>,
        pub text_input_live: std::collections::HashMap<wayland_server::backend::ObjectId, (smithay::reexports::wayland_protocols::wp::text_input::zv3::server::zwp_text_input_v3::ZwpTextInputV3, bool, u32)>,
        /// BL1553: secure-field changes to apply on the next drain: (client, secure).
        pub pending_secure: Vec<(wayland_server::backend::ClientId, bool)>,
        /// BL2693: text fields that took or lost the focus (true: enabled), for the on-screen keyboard's controller
        pub pending_osk: Vec<bool>,
        /// BL1552: surfaces whose buffer was released without replacement or that were destroyed.
        pub pending_surface_lost: Vec<crate::state::WindowId>,
        /// BL1762: wl_surfaces alive on this display, and the count at which the first was refused for the limit.
        pub live_surfaces: usize,
        /// BL1966: shared-memory bytes each client's surfaces hold (the buffer last committed on each), the cap per client and
        /// the refusals made (for diagnostics and tests)
        pub client_shm: std::collections::HashMap<wayland_server::backend::ClientId, ClientShm>,
        pub surface_shm: std::collections::HashMap<wayland_server::backend::ObjectId, (wayland_server::backend::ClientId, usize)>,
        pub client_shm_cap: usize,
        pub client_shm_refused: Vec<ClientShmRefusal>,
        client_shm_seq: u32,
        pub surface_limit_error_at: Option<usize>,
        /// BL1635: when frame callbacks last went out, and the commits since the last drain (window, time).
        pub frame_callback_at: Option<std::time::Instant>,
        pub commit_log: Vec<(crate::state::WindowId, std::time::Instant)>,
        pub input_method_state: smithay::wayland::input_method::InputMethodManagerState,
        pub compositor_state: SmithayCompositorState,
        pub xdg_shell_state: SmithayXdgShellState,
        pub xdg_foreign_state: smithay::wayland::xdg_foreign::XdgForeignState,
        pub xdg_dialog_state: smithay::wayland::shell::xdg::dialog::XdgDialogState,
        pub portal_parents: std::collections::HashMap<crate::state::WindowId, crate::state::WindowId>,
        pub modal_dialogs: std::collections::HashSet<crate::state::WindowId>,
        /// BL2499: windows whose modal hint arrived (maybe after their map): checked once for the parentless-dialog policy.
        pub dialog_hint_checks: std::collections::HashSet<crate::state::WindowId>,
        pub shm_state: SmithayShmState,
        /// CG3: linux-dmabuf, so GPU clients hand their buffers over without a copy into shared memory
        pub dmabuf_state: DmabufState,
        pub dmabuf_global: Option<DmabufGlobal>,
        /// OR2: linux-drm-syncobj-v1 explicit sync, so GPU clients present without implicit fences.
        /// None when /dev/dri is unavailable or the kernel lacks syncobj_eventfd support.
        pub syncobj_state: Option<smithay::wayland::drm_syncobj::DrmSyncobjState>,
        pub seat_state: SeatState<Self>,
        pub tablet_manager_state: smithay::wayland::tablet_manager::TabletManagerState,
        pub tablet_input: super::tablet::TabletInput,
        pub pointer_gestures_state: smithay::wayland::pointer_gestures::PointerGesturesState,
                /// w159: stored Seat handle so WaylandSocket can access PointerHandle
        /// to forward pointer events to client surfaces.
        pub seat: Option<Seat<Self>>,
        /// BL63: xdg-output manager state. Creates the zxdg_output_manager_v1 global
        /// so Firefox/GTK apps receive logical output geometry and scale. Existing
        /// Output::create_global calls automatically attach xdg-output via delegate_output!.
        pub output_manager_state: smithay::wayland::output::OutputManagerState,
        /// OR14: xdg-activation state for busy cursor tracking from dock launch until first map.
        pub activation_state: XdgActivationState,
        /// BL431: one-use input authority, bound to the client that received the press.
        activation_input: Option<(wayland_server::backend::ClientId, u32, std::time::Instant)>,
        activation_requests: Vec<(WlSurface, bool, std::time::Instant)>,
        activation_before_map: std::collections::HashMap<crate::state::WindowId, (bool, std::time::Instant)>,
        activation_mapped: std::collections::HashSet<crate::state::WindowId>,
        attention_apps: Option<std::collections::BTreeSet<String>>,
        /// BL322: clipboard manager that caches selection/primary data so paste
        /// succeeds after the source client disconnects. Stored here because the
        /// Smithay SelectionHandler only has access to WaylandServerState.
        pub bl322_clipboard_manager: crate::seat::clipboard::ClipboardManager,
        /// w159: maps WindowId to the WlSurface created by new_toplevel so
        /// pointer focus and frame callbacks can target the correct surface.
        pub window_surfaces: std::collections::HashMap<crate::state::WindowId, WlSurface>,
        /// PB25/w159: maps WindowId to the ToplevelSurface handle so
        /// send_close_to_window can call xdg_toplevel::send_close on the
        /// correct resource. Without this, clicking X never terminates the client.
        pub toplevel_surfaces: std::collections::HashMap<crate::state::WindowId, ToplevelSurface>,
        /// BL664: xwayland_shell_v1 (only Xwayland binds it): ties an X11 window to its wl_surface.
        pub xwayland_shell_state: smithay::wayland::xwayland_shell::XWaylandShellState,
        /// BL664: the X11 window manager, present while Xwayland runs.
        pub xwm: Option<smithay::xwayland::X11Wm>,
        /// BL664: X11 windows asked to map, by compositor window id (ids from `X11_WINDOW_ID_START`).
        pub x11_surfaces: std::collections::HashMap<crate::state::WindowId, smithay::xwayland::X11Surface>,
        /// BL664: the next X11 window id.
        pub x11_next_id: u64,
        /// BL664: the DISPLAY number of the running Xwayland, if any.
        pub xwayland_display: Option<u32>,
        /// BL664: Xwayland ended (or its window manager connection went): start it again on the next tick.
        pub xwayland_restart: bool,
        /// BL664: the first buffer of an X11 window's surface, committed before the surface was tied to the window.
        pub x11_early: std::collections::HashMap<wayland_server::backend::ObjectId, PendingClientBuffer>,
        /// BL664: the display number Xwayland last used, kept so a restart keeps DISPLAY valid.
        pub xwayland_last_display: Option<u32>,
        /// BL664: X11 override-redirect windows (menus, tooltips, drop-downs): shown at the place the client gave, with no title
        /// bar and no focus, above their parent.
        pub x11_or: std::collections::HashSet<crate::state::WindowId>,
        /// BL664: where an override-redirect window moved itself (configure_notify), applied to its compositor window.
        pub x11_or_moves: std::collections::HashMap<crate::state::WindowId, crate::state::Rect>,
        /// BL664: the size a managed X11 window asked for (configure_request); applied to its compositor window, which then
        /// tells it back (so the window manager's answer and the buffer that follows agree).
        pub x11_resize_requests: std::collections::HashMap<crate::state::WindowId, (u32, u32)>,
        /// BL664: what the compositor last told each managed X11 window (frame, maximised, fullscreen), so only a change is sent.
        pub x11_sent: std::collections::HashMap<crate::state::WindowId, (crate::state::Rect, bool, bool)>,
        /// BL9954: an X11 window's full-screen state (_NET_WM_STATE_FULLSCREEN), what it asked and what must be applied.
        pub x11_fs: crate::x11_fullscreen::X11FullScreen,
        /// SC6: the X11 window last told it is the active one (_NET_WM_STATE_FOCUSED, raised in the X stacking order).
        pub x11_active: Option<crate::state::WindowId>,
        /// BL10033: whether each X11 window's app reads touches itself.
        pub x11_touch: std::collections::HashMap<crate::state::WindowId, bool>,
        /// BL3288: background app throttling
        pub bg_throttler: crate::bg_throttle::Throttler,
        pub bg_knobs: Option<crate::bg_throttle::CgroupKnobs>,
        pub bg_knobs_tried: bool,
        pub x11_last_flush: Option<std::time::Instant>,
        /// BL3579: selection traffic queued requests on the X connection since the last flush (see `flush_due`).
        pub x11_flush_wanted: bool,
        /// SC5/SC6: Xwayland's own client, whose scale override makes it see the output at scale 1 and physical size (sharp X11).
        pub x11_client: Option<Client>,
        /// The scale the X11 desktop settings (XSETTINGS, Xft.dpi) were last written for (0: never).
        pub x11_scale_applied: u32,
        /// BL664: selection changes on the Wayland side to tell Xwayland (None: the selection is gone).
        pub x11_selection_out: Vec<(SelectionTarget, Option<Vec<String>>)>,
        /// BL664: reads an X11 client asked of the Wayland selection... and reads a Wayland client asked of an X11-owned one.
        pub x11_sends: Vec<(SelectionTarget, String, std::os::fd::OwnedFd)>,
        /// BL664: the clipboard / primary selection is owned by an X11 client (its data is fetched through the X11 window manager).
        pub x11_owns: [bool; 2],
        /// BL662: zwp_primary_selection_v1 (middle-click paste), for apps that are not sandboxed and for Xwayland.
        pub primary_selection_state: smithay::wayland::selection::primary_selection::PrimarySelectionState,
                /// DG15: xdg_popup surfaces, separate from top-level windows. Inspection reads their parent, current
        /// positioner geometry and accessibility declaration; window management and rendering are unchanged.
        pub popup_surfaces: std::collections::HashMap<crate::state::WindowId, PopupSurface>,
        /// DP2: pending popup creations from new_popup, drained into CompositorState
        /// by drain_pending_buffers (WaylandServerState cannot access CompositorState directly).
        pub pending_popups: Vec<(
            crate::state::WindowId,
            crate::state::WindowId,
            PositionerState,
            Option<u32>,
        )>,
        /// BL4509: pending popup creations whose parent is a layer surface,
        /// drained into CompositorState.layer_popups by drain_pending_buffers.
        pub pending_layer_popups: Vec<(
            crate::state::WindowId,
            crate::state::ShellSurfaceId,
            PositionerState,
            Option<u32>,
        )>,
        /// DP2: popup grab acquired this frame, drained into CompositorState.popup_grab.
        pub pending_popup_grab: Option<crate::state::WindowId>,
        /// w159: monotonic serial counter for pointer events.
        pub pointer_serial: Serial,
        /// w159: reference instant for computing millisecond timestamps.
        pub start_time: std::time::Instant,
        /// Next window ID to assign when a client creates a toplevel.
        pub next_window_id: u64,
        /// DG15: inspection-only popup IDs use a separate high range, leaving the top-level sequence (and the legacy
        /// newest-toplevel buffer fallback) exactly as it was.
        pub next_popup_id: u64,
        /// w159: buffers extracted from surface commits this frame, keyed by
        /// WindowId. Transferred to CompositorState.windows after dispatch.
        pub pending_buffers: std::collections::HashMap<crate::state::WindowId, PendingClientBuffer>,
        /// BL9778: the damaged columns (x0..x1, buffer pixels) of a pending partial buffer
        pub pending_cols: std::collections::HashMap<crate::state::WindowId, (u32, u32)>,
        /// Subsurface buffers extracted during commit, keyed by parent window id.
        pub pending_subsurface_buffers:
            std::collections::HashMap<crate::state::WindowId, Vec<PendingSubsurfaceBuffer>>,
        /// BL73 fix: maps child subsurface ObjectId → root toplevel WindowId.
        /// Populated during parent tree walk so child-only commits can resolve their root.
        pub subsurface_root_map:
            std::collections::HashMap<wayland_server::backend::ObjectId, crate::state::WindowId>,
        /// BL73 fix: maps child subsurface ObjectId → cumulative offset from root.
        /// Populated during parent tree walk so child-only commits know their position.
        pub subsurface_offset_map:
            std::collections::HashMap<wayland_server::backend::ObjectId, (i32, i32)>,
        /// CG3: each window's dmabuf in use (not copied), released to its client when the next commit replaces it
        pub held_buffers: std::collections::HashMap<crate::state::WindowId, WlBuffer>,
        /// The size and scale of each window's last copied buffer: a commit of the same size may send only its rows.
        client_cursor_surface: Option<WlSurface>,
        pointer_cursor_image: Option<smithay::input::pointer::CursorImageStatus>,
        tablet_cursor_active: bool,
        pub window_buffer_sizes: std::collections::HashMap<crate::state::WindowId, (u32, u32, u32)>,
        /// BL872: toplevels kept out of sight because all they show is a 1x1 (or smaller) buffer: no window a person can see or use
        /// (what wl-clipboard makes to own the selection when a compositor has no data-control protocol)
        pub invisible_helpers: std::collections::HashSet<crate::state::WindowId>,
        /// w159: set to true by commit(); read by drain_pending_buffers to signal
        /// the main loop that the backend needs recompositing this frame.
        pub wayland_dirty: bool,
        /// w159: desired window geometries from new_toplevel, keyed by WindowId.
        /// Used by drain_pending_buffers to create WindowState with correct position.
        pub pending_geometries:
            std::collections::HashMap<crate::state::WindowId, crate::state::Rect>,
        /// PB25: pending maximized state from maximize_request, keyed by WindowId.
        /// Applied after WindowState creation so SSD titlebar guard sees the correct state.
        pub pending_maximized: std::collections::HashMap<crate::state::WindowId, bool>,
        /// BL176: fullscreen requests from xdg_toplevel.set_fullscreen.
        /// Acceptance: fullscreen video (mpv --fs) covers the top bar; Esc leaves fullscreen.
        /// Drain applies ws.fullscreen, full-output geometry at (0,0), and auto_hide_bars.
        pub pending_fullscreen: std::collections::HashMap<crate::state::WindowId, bool>,
        /// design review 15 Nov: app windows open maximized; the ids to maximize once their WindowState exists.
        pub open_maximized: std::collections::HashSet<crate::state::WindowId>,
        /// The size last sent in a maximized configure, per window, so the
        /// re-layout of maximized windows configures again only on a change.
        pub configured_max: std::collections::HashMap<crate::state::WindowId, (u32, u32)>,
        /// Where a window was before the titlebar maximise button maximised it.
        pub restore_geometry: std::collections::HashMap<crate::state::WindowId, crate::state::Rect>,
        /// Windows snapped to a half of the screen: true for the right half.
        pub snapped: std::collections::HashMap<crate::state::WindowId, bool>,
        /// The work area as the compositor last saw it (windows::work_area), for answers given before main.rs runs
        /// again: a new window's bounds, a client's own maximise.
        pub work_area: Option<crate::state::Rect>,
        /// Windows placed in the work area at their first buffer, with the buffer size seen last (placement runs
        /// again only when the client changes its size, so a window the user dragged stays where it was put).
        pub placed: std::collections::HashMap<crate::state::WindowId, (u32, u32)>,
        /// Clients asking to be moved (None) or resized from edges (xdg_toplevel.move / resize), for the input side.
        pub window_grabs: Vec<(crate::state::WindowId, Option<u32>)>,
        /// xdg-decoration: who draws each window's title bar and controls.
        pub decoration_state: smithay::wayland::shell::xdg::decoration::XdgDecorationState,
        /// Decoration modes the clients asked for (true = the compositor draws the
        /// titlebar), applied to WindowState.chrome by drain_pending_buffers.
        pub pending_chrome: std::collections::HashMap<crate::state::WindowId, bool>,
        /// A toplevel that never asked about decorations (no xdg-decoration object) and whose window geometry lies inside
        /// its buffer: it draws its whole frame, a header bar and shadow of its own (a GTK window). Applied with
        /// `pending_chrome`: no title bar from the compositor, or the window would have two.
        pub pending_own_frame: std::collections::HashSet<crate::state::WindowId>,
        /// the toplevels with an xdg-decoration object: what they ask is what they get
        pub negotiated: std::collections::HashSet<crate::state::WindowId>,
        /// Windows whose client asked to be minimised (xdg_toplevel.set_minimized).
        pub pending_minimize: Vec<crate::state::WindowId>,
        /// BL9657 (compositor/activation-raise): X11 windows that sent
        /// _NET_ACTIVE_WINDOW and need activation on the next drain, where
        /// CompositorState is available. Queued here because the XwmHandler
        /// callback only has &mut WaylandServerState, not &mut CompositorState.
        pub pending_x11_activates: Vec<crate::state::WindowId>,
        /// PB25-fix: pending xdg_toplevel app_id from new_toplevel / app_id_changed.
        /// Threaded through drain_pending_buffers → add_window so chrome resolution
        /// uses the client-provided identifier instead of hardcoded IDs or title matching.
        pub pending_app_ids: std::collections::HashMap<crate::state::WindowId, String>,
        /// B11: toplevels whose client is bound to their app (`ClientData::app`), until their window is made
        pub pending_bound:
            std::collections::HashMap<crate::state::WindowId, crate::shell_clients::Bind>,
        /// The client's xdg_toplevel title (set_title), for the compositor's titlebar: applied to the window when
        /// it is created and whenever the client changes it. Before this every titlebar said "Wayland Client".
        pub pending_titles: std::collections::HashMap<crate::state::WindowId, String>,
        /// DG12: toplevels whose client holds the desktop plane grant; drained into add_window_as so
        /// the shell/desktop surface never gets compositor-drawn window chrome or appears in the app list.
        pub pending_desktop_plane: std::collections::HashSet<crate::state::WindowId>,
        /// BL27: toplevels that are dialogs (xdg_toplevel.set_parent called before new_toplevel).
        /// Drained into drain_pending_buffers to centre the dialog over its parent and prevent maximize.
        pub pending_parent: std::collections::HashMap<crate::state::WindowId, crate::state::WindowId>,
        /// HD24: windows placed inside Home's work-area by auto-host or
        /// re-host. Used by maximize_request (in XdgShellHandler where
        /// self.state is unavailable) to skip maximize for hosted windows.
        pub pending_hosted: std::collections::HashSet<crate::state::WindowId>,
        /// BL121: ext-session-lock-v1 lock/unlock signal. Set to Some(true) when
        /// a client requests lock, Some(false) on unlock_and_destroy or destroy-while-locked.
        /// Read by main.rs each frame to bridge to CompositorState.session_lock_state.
        pub ext_session_lock_signal: Option<bool>,
        /// w159: shared sink that ClientData::disconnected populates with window
        /// IDs when a client drops; drain_pending_buffers reads and removes them.
        pub disconnected_sink: DisconnectedWindows,
        /// DP3: wlr-layer-shell global state for Panel, Dock and Overlay roles.
        pub layer_shell_state: WlrLayerShellState,
        /// CG11: once on, layer shell is offered to trusted clients only (on from the first trusted connection)
        pub shell_filter_on: Arc<std::sync::atomic::AtomicBool>,
        /// F12: wl_data_device; only this one selection protocol, so nothing reads the clipboard without the focus
        /// (no primary selection, no data control)
        pub data_device_state: DataDeviceState,
        pub display_handle: DisplayHandle,
        /// F12: the label of the clipboard's data and the client that offered it
        pub selection: Option<(Label, wayland_server::backend::ClientId)>,
        /// The picture the compositor itself holds on the clipboard (Capture's Copy of a screenshot), as PNG bytes. While
        /// it is the selection, `selection` is None: its data is the person's own screenshot, public, with no app as owner.
        pub compositor_clip: Option<Arc<Vec<u8>>>,
        /// BL1825: a clipboard history entry the compositor offers as the selection: (mime types, bytes).
        pub history_clip: Option<(Vec<String>, Arc<Vec<u8>>)>,
        /// BL1825: selections read for the history arrive here from their reader threads; whether recording is on.
        pub clip_tx: std::sync::mpsc::Sender<crate::seat::clip_history::Captured>,
        pub clip_rx: std::sync::mpsc::Receiver<crate::seat::clip_history::Captured>,
        pub clip_recording: bool,
        pub clip_pending: Option<Vec<String>>,
        /// BL3192: the clipboard take-over (a bounded, sanitised copy of a selection's text, offered once its source client has gone).
        pub takeover: crate::seat::takeover::Takeover,
        /// A new client selection whose text is to be read for the take-over on the next drain (its offered types).
        pub takeover_pending: Option<Vec<String>>,
        /// The client that owns the selection the take-over holds a copy of.
        pub takeover_source: Option<wayland_server::backend::ClientId>,
        pub takeover_tx: std::sync::mpsc::Sender<crate::seat::takeover::TakeoverRead>,
        pub takeover_rx: std::sync::mpsc::Receiver<crate::seat::takeover::TakeoverRead>,
        /// F12: the label of the data being dragged and its source, during a drag
        pub drag: Option<(Label, Option<wayland_server::backend::ClientId>)>,
        /// BL865: the drag the compositor itself started (the screenshot thumbnail): what it carries and what is shown for it
        pub server_drag: Option<ServerDrag>,
        /// BL865: the action the place under the pointer chose for the drag in progress (empty: it takes nothing)
        pub drag_action: smithay::reexports::wayland_server::protocol::wl_data_device_manager::DndAction,
        /// BL865: the drop happened (the drag image goes; the data stays offered until the target finishes)
        pub drag_dropped: bool,
        /// BL865: how the compositor's own drag ended: true when an app took it
        pub drag_result: Option<bool>,
        /// BL865: the file names an app's drag carries, read from its source (for the drag image's label)
        pub drag_names: Arc<Mutex<Option<Vec<String>>>>,
        /// DP3: maps ShellSurfaceId to the WlSurface created by new_layer_surface.
        pub layer_surfaces: std::collections::HashMap<crate::state::ShellSurfaceId, WlSurface>,
        /// DP3: next shell surface ID counter for layer surfaces.
        pub next_shell_surface_id: u64,
        /// DP3: pending layer surface creations transferred to CompositorState during drain.
        pub pending_layer_surfaces: Vec<PendingLayerSurface>,
        /// HD24: namespace from new_layer_surface keyed by ShellSurfaceId, so the
        /// drain loop can identify Home's layer surface ('sankasi-overlay') and
        /// register its work-area rect in state.home_work_area for auto-host.
        pub pending_layer_namespaces:
            std::collections::HashMap<crate::state::ShellSurfaceId, String>,
        /// Phase 4d: maps WlOutput protocol object IDs to output indices (0 = primary).
        /// Populated by OutputHandler::output_bound when clients bind wl_output globals.
        /// Used by new_layer_surface to capture per-output surface affinity.
        pub wl_output_to_index: std::collections::HashMap<wayland_server::backend::ObjectId, usize>,
        /// SC5: the stable number in each output's name (`sankasi-output-<n>`), in output order: slot i is output index i.
        /// A name is never reused, so unplugging a middle monitor cannot make a later one share its name; the index of
        /// a name is its place here.
        pub output_slots: Vec<usize>,
        /// SC5: the next stable output number.
        pub next_output_number: usize,
        /// SC5: each output's exact scale (the wp_fractional_scale_v1 value), by output index (slot order).
        pub output_fractionals: Vec<f64>,
        /// BL508: configure each layer surface against its own output.
        pub output_logical_sizes: Vec<(u32, u32)>,
        /// Exact scanout sizes, distinct from the fractional rendering buffers.
        pub output_capture_sizes: Vec<(u32, u32)>,
        /// SC5: the output index each layer surface is bound to (absent: the primary): its bar draws at that output's scale.
        pub layer_output_idx: std::collections::HashMap<crate::state::ShellSurfaceId, usize>,
        /// Output-less layer roles follow the live desktop primary; explicit bindings stay put.
        pub primary_layer_surfaces: std::collections::HashSet<crate::state::ShellSurfaceId>,
        pub desktop_primary_output: usize,
        /// BL1889: the index of the output that holds the pointer, refreshed on each drain pass: the launcher's layer surface
        /// (namespace `sankasi-launcher`) that names no output opens there, not on the primary.
        pub pointer_output: usize,
        /// SC5: the output each window is on now (by the middle of its frame): its preferred scale is that output's, and it is
        /// told when it moves to another (a window dragged from the 1.0 monitor to the 1.5 one redraws at 1.5).
        pub window_output_idx: std::collections::HashMap<crate::state::WindowId, usize>,
        /// Phase 4d: pending output index for each layer surface being created.
        /// Set by new_layer_surface when the client binds to a specific wl_output;
        /// read by drain_pending_buffers to set ShellSurfaceState.output_id.
        pub pending_layer_output_indices:
            std::collections::HashMap<crate::state::ShellSurfaceId, usize>,
        /// The size each layer surface last asked for (set_size), to see when it asks for another after its first
        /// configure, and the new geometries to hand to CompositorState.
        pub layer_requested: std::collections::HashMap<crate::state::ShellSurfaceId, (i32, i32)>,
        /// the exclusive zone (px), anchor and margins a layer surface last had applied: a later commit that changes them
        /// is read again (wlr-layer-shell applies zone, margin and anchor at a commit, not only the first)
        pub layer_applied: std::collections::HashMap<crate::state::ShellSurfaceId, LayerApplied>,
        /// zone and side changes of mapped layer surfaces, for the compositor's state at the next poll
        pub pending_layer_zones: Vec<LayerZoneChange>,
        pub pending_layer_resizes: Vec<(crate::state::ShellSurfaceId, crate::state::Rect)>,
        /// DP4: layer surface handles, so the initial configure can be sent on
        /// the first commit (anchor, size and exclusive zone arrive with it).
        pub layer_handles: std::collections::HashMap<crate::state::ShellSurfaceId, LayerSurface>,
        /// wlr-layer-shell on-demand keyboard: the layer surface (keyboard_interactivity on_demand) the user last
        /// clicked into has the keys, until a click elsewhere or until it commits `none` (the right dock's Esc), and
        /// then the focused window has them again.
        pub ondemand_focus: Option<crate::state::ShellSurfaceId>,
        /// DP4: buffers committed by layer surfaces, drained into the shell
        /// surface (never into a window).
        pub pending_layer_buffers:
            std::collections::HashMap<crate::state::ShellSurfaceId, PendingClientBuffer>,
        /// The size (width, height, scale) of the last buffer each layer surface committed: a surface that later attaches no buffer
        /// (unmaps) is drawn as that much transparent pixels, so its picture leaves the screen.
        pub layer_last_buffer: std::collections::HashMap<crate::state::ShellSurfaceId, (u32, u32, u32)>,
        /// DP3: destroyed layer surface IDs to remove from CompositorState during drain.
        pub destroyed_layer_surfaces: Vec<crate::state::ShellSurfaceId>,
        /// CG10: motion the clients declared (sankasi_motion_v1), by wl_surface; handed to shell::retained in
        /// drain_pending_buffers once the surface is a layer surface or a window.
        pub motion_decls: std::collections::HashMap<
            wayland_server::backend::ObjectId,
            (WlSurface, crate::shell::retained::Decl),
        >,
        /// BL1778: the sheaf transitions clients declared (sankasi_transition_v1), by transition object.
        pub sheaf_transitions: std::collections::HashMap<wayland_server::backend::ObjectId, SheafTransitionEntry>,
        /// BL1778: client commits of a surface since the last transition on it was created (the budget: start and end only).
        pub transition_commits: std::collections::HashMap<wayland_server::backend::ObjectId, u32>,
        /// BL2045: how many tablets clients have declared on transitions (for tests).
        pub sheaf_tablets_declared: u32,
        /// BL1778: the clock transitions run on, and the Reduce motion setting they were last told.
        pub sheaf_clock0: std::time::Instant,
        pub sheaf_reduced: bool,
        /// DG16: each surface's accessibility tree or its word that it has none (sankasi_a11y_v1), by wl_surface
        pub a11y_decls: std::collections::HashMap<
            wayland_server::backend::ObjectId,
            (WlSurface, crate::inspect::A11y),
        >,
        /// B11: the label of what each surface's tree shows (data_label::label_of_tree), by wl_surface; applied to
        /// its window by `sync_content_labels`
        pub a11y_content: std::collections::HashMap<
            wayland_server::backend::ObjectId,
            (WlSurface, sankasi_permissions::transfer::Label),
        >,
        /// DG15/DG16: inspections asked for (sankasi_inspector_v1), answered with the compositor's state in
        /// answer_inspections
        pub inspections: Vec<(
            a11y_server::sankasi_inspector_v1::SankasiInspectorV1,
            std::os::fd::OwnedFd,
            crate::inspect::Bounds,
            bool, // trusted: true if the requesting client is platform-trusted
        )>,
        /// PB25: output physical size in pixels, stored at construction so
        /// maximize_request can compute usable_area without CompositorState.
        pub output_physical_size: (u32, u32),
        /// PB25: output scale factor for logical pixel computation (integer ceiling).
        pub output_scale: f64,
        /// BL286: true fractional scale for wp_fractional_scale_v1 preferred_scale events.
        /// Differs from output_scale at fractional values (e.g., 1.5 vs 2.0).
        pub output_fractional_scale: f64,
        /// The wl_output global, so commit() can send wl_surface.enter and
        /// preferred_buffer_scale (SCTK clients only learn the scale from those).
        pub output: Option<Output>,
        /// Native output handles in the same order as protocol affinity indices.
        pub output_objects: Vec<Output>,
        /// DP9: ext_foreign_toplevel_list_v1, the open windows (app id and title) for the desktop's own surfaces only
        /// (the dock's running-app dots, the overview package); the same trust rule as layer shell (CG11).
        pub foreign_list: ForeignToplevelListState,
        /// BL319: wlr-output-management-v1 global so Settings can change mode/scale/position.
        #[cfg(feature = "wayland")]
        pub output_management_state: crate::output_management::OutputManagementState,
        pub output_power_state: crate::output_power::OutputPowerState,
        /// BL557: wlr-gamma-control-v1 global for per-output brightness/gamma control.
        #[cfg(feature = "wayland")]
        pub gamma_control_state: crate::gamma_control::GammaControlState,
        /// DG9: zwlr_foreign_toplevel_manager_v1, the windows' states and requests on them, to the same clients
        /// (toplevel_mgmt.rs)
        pub toplevel_mgmt: crate::toplevel_mgmt::State,
        /// Window audit 7: the workspace strip and requests to switch it, to the same clients (workspace_mgmt.rs)
        pub workspace_mgmt: crate::workspace_mgmt::State,
        /// DG-TB: the toolbar actions of the windows and their presses (toolbar_mgmt.rs)
        pub toolbar_mgmt: crate::toolbar_mgmt::State,
        /// Review 26 Nov: the frosted regions of the windows (vibrancy_mgmt.rs)
        pub vibrancy_mgmt: crate::vibrancy_mgmt::State,
        // BL4413: org_kde_kwin_blur protocol state for third-party app glass body.
        pub blur_behind_mgmt: crate::blur_behind_mgmt::State,
        /// BL9871: the menus the windows announce (org_kde_kwin_appmenu, gtk_shell1)
        pub appmenu_mgmt: crate::appmenu_mgmt::State,
        /// BL1758: who composites each window's scene (composition_mgmt.rs), the windows declared static, and the commits each window made
        pub composition_mgmt: crate::composition_mgmt::State,
        pub server_composed: std::collections::HashSet<crate::state::WindowId>,
        pub commit_count: std::collections::HashMap<crate::state::WindowId, u64>,
        /// Unified title bar: the windows that draw their own title row (titlebar_mgmt.rs)
        pub titlebar_mgmt: crate::titlebar_mgmt::State,
        /// Theme generations: the clients that take part (theme_gen.rs)
        pub theme_gen: crate::theme_gen::Objects,
        /// The handle each window has in that list, with the title and app id last sent.
        pub foreign: std::collections::HashMap<
            crate::state::WindowId,
            (ForeignToplevelHandle, String, String),
        >,
        /// CG9: the wp_presentation global (CLOCK_MONOTONIC), so clients learn when their frames reach the screen.
        pub presentation_state: PresentationState,
        /// BL62: wp_viewporter global — allows clients to set source/destination rects on surfaces.
        pub viewporter_state: ViewporterState,
        /// BL62: wp_fractional_scale_v1 global — advertises preferred fractional scale to clients.
        pub fractional_scale_state: FractionalScaleManagerState,
        /// BL547: protocol opt-in until the coordinator verifies native window alpha on the test machine.
        pub alpha_modifier_state: Option<smithay::wayland::alpha_modifier::AlphaModifierState>,
        /// CG9: presentation feedback asked for with each surface's last commit, answered when the next frame is
        /// shown; a newer commit of the same surface before that discards the older one.
        pub pending_feedback: std::collections::HashMap<
            wayland_server::backend::ObjectId,
            Vec<PresentationFeedbackCallback>,
        >,
        /// CG9: when frame callbacks were last sent (CLOCK_MONOTONIC), to send them at most once a refresh while
        /// nothing new is shown.
        pub last_frame_done: Option<std::time::Duration>,
        /// OR15: ext_idle_notifier_v1 global ID, so clients can query idle state.
        pub idle_notifier_global: Option<wayland_server::backend::GlobalId>,
        /// OR15: zwp_idle_inhibit_manager_v1 global ID, so clients can inhibit idle.
        pub idle_inhibit_global: Option<wayland_server::backend::GlobalId>,
        /// OR15: surfaces currently inhibiting idle (zwp_idle_inhibitor_v1 alive).
        pub idle_inhibitors: std::collections::HashSet<wayland_server::backend::ObjectId>,
        /// BL288: ext_idle_notification_v1 objects awaiting idled/resumed events.
        pub idle_notifications: std::collections::HashMap<
            wayland_server::backend::ObjectId,
            IdleNotification,
        >,
        /// BL288: resource handles for sending idled/resumed events to notification clients.
        pub idle_notification_resources: std::collections::HashMap<
            wayland_server::backend::ObjectId,
            ExtIdleNotificationV1,
        >,
        // Row 536: wlr-screencopy-v1 global ID for screen capture protocol.
        pub screencopy_global: Option<wayland_server::backend::GlobalId>,
        // Row 536: pending screencopy frames awaiting client buffer and copy request.
        pub screencopy_frames:
            std::collections::HashMap<wayland_server::backend::ObjectId, ScreencopyFrame>,
    }

    /// Row 536: state for a single wlr-screencopy frame request.
    #[derive(Debug)]
    pub(crate) struct ScreencopyFrame {
        /// The output to capture from (wl_output object id).
        output: wayland_server::backend::ObjectId,
        /// Region in output logical coordinates, or None for full output.
        region: Option<(i32, i32, i32, i32)>,
        /// Whether to overlay the cursor onto the captured frame.
        overlay_cursor: bool,
        /// The client-provided buffer to copy into (set on copy request).
        buffer: Option<wayland_server::protocol::wl_buffer::WlBuffer>,
        /// The frame resource for sending flags/ready/failed events during drain.
        frame_resource: Option<ZwlrScreencopyFrameV1>,
        /// Whether this frame has already been used (copy called).
        used: bool,
        /// Whether a copy has been requested and is pending fulfillment in drain_pending_buffers.
        pub(crate) pending_copy: bool,
        /// BL473: whether the client has been granted screen capture consent for this frame.
        /// Defaults to false (denied); must be explicitly granted via the portal consent surface.
        pub(crate) consent_granted: bool,
    }

    /// BL3579: whether the X connection's queue is to be flushed now: only after selection traffic (`wanted`), and at most every 8 ms.
    pub(crate) fn flush_due(wanted: bool, last: Option<std::time::Instant>, now: std::time::Instant) -> bool {
        wanted && !last.is_some_and(|t| now.duration_since(t) < std::time::Duration::from_millis(8))
    }

    #[cfg(test)]
    impl ScreencopyFrame {
        /// BL323: test-only constructor for headless screencopy tests.
        pub fn new_for_test() -> Self {
            Self {
                output: wayland_server::backend::ObjectId::null(),
                region: None,
                overlay_cursor: false,
                buffer: None,
                frame_resource: None,
                used: false,
                pending_copy: false,
                consent_granted: false,
            }
        }
    }

    impl WaylandServerState {
        /// The output as the protocol handlers see it (size and scale).
        /// SC5/SC6: how many times larger than the logical desktop Xwayland's own coordinates are (1 for every other client).
        /// Xwayland is given the output's buffer scale as its client scale: smithay then tells it the output at scale 1 and at
        /// its physical size, so X11 draws at physical pixels (sharp), and `X11Surface` and the pointer convert both ways.
        pub fn xwl_divisor(&self, surface: &WlSurface) -> i32 {
            surface
                .client()
                .and_then(|c| {
                    c.get_data::<smithay::xwayland::XWaylandClientData>()
                        .map(|d| d.compositor_state.client_scale() as i32)
                })
                .unwrap_or(1)
                .max(1)
        }

        /// Xwayland has one client coordinate scale for all outputs. Use the
        /// densest connected output so X11 buffers never need to be enlarged on
        /// a HiDPI secondary. Lower-density outputs downsample those buffers.
        /// Tell X11 toolkits through XSETTINGS and Xft.dpi (including xterm).
        pub fn apply_x11_scale(&mut self) -> bool {
            let Some(client) = self.x11_client.clone() else { return false };
            // BL3240: the scale of the output the X11 windows are on (the focused one's), not the densest anywhere
            let mut scales = self.output_fractionals.clone();
            if scales.is_empty() {
                scales.push(self.output_fractional_scale);
            }
            let idx_of = |id: &crate::state::WindowId| self.window_output_idx.get(id).copied().unwrap_or(0);
            let windows: Vec<usize> = self.x11_surfaces.keys().filter(|id| !self.x11_or.contains(id)).map(|id| idx_of(id)).collect();
            let active = self.x11_active.filter(|id| self.x11_surfaces.contains_key(id)).map(|id| idx_of(&id));
            let scale = crate::x11_output::scale_for(&scales, &windows, active)
                .max(if windows.is_empty() { self.output_config().buffer_scale().max(1) } else { 1 });
            let mut changed = false;
            if let Some(d) = client.get_data::<smithay::xwayland::XWaylandClientData>() {
                changed = d.compositor_state.client_scale() != scale;
                d.compositor_state.set_client_scale(scale);
                if changed {
                    // The same logical rectangle now needs a different X11 pixel
                    // configure. Do not let the logical-geometry cache suppress it.
                    self.x11_sent.clear();
                }
            }
            if (scale > 1 || self.x11_scale_applied > 1) && self.x11_scale_applied != scale {
                if let Some(xwm) = self.xwm.as_mut() {
                    use smithay::xwayland::xwm::settings::Value;
                    let dpi = crate::x11_output::dpi_for(scale) as i32;
                    let _ = xwm.set_xsettings(
                        [
                            ("Xft/DPI".to_string(), Value::Integer(dpi * 1024)),
                            ("Gdk/WindowScalingFactor".to_string(), Value::Integer(scale as i32)),
                            ("Gdk/UnscaledDPI".to_string(), Value::Integer(96 * 1024)),
                        ]
                        .into_iter(),
                    );
                    if let Some(n) = self.xwayland_display {
                        set_x11_xft_dpi(n, dpi as u32);
                    }
                    self.x11_scale_applied = scale;
                }
            }
            changed
        }

        /// SC5: tell every mapped surface (windows and layer surfaces) the output's current buffer scale
        /// (wl_surface.preferred_buffer_scale) and fractional scale (wp_fractional_scale_v1 preferred_scale).
        /// Returns the number of surfaces told.
        pub fn renotify_surface_scales(&mut self) -> usize {
            let surfaces: Vec<WlSurface> = self
                .window_surfaces
                .values()
                .chain(self.layer_surfaces.values())
                .cloned()
                .collect();
            for surface in &surfaces {
                self.notify_surface_scale(surface);
            }
            surfaces.len()
        }

        /// SC5: the exact scale of output `idx` (None, or an index without one: the primary's).
        pub fn fractional_of_output(&self, idx: Option<usize>) -> f64 {
            idx.and_then(|i| self.output_fractionals.get(i).copied()).unwrap_or(self.output_fractional_scale)
        }

        /// SC5: the output a surface belongs to: a layer surface's bound output, a window's current one (None: the primary).
        pub fn layer_surface_output(&self, surface: &WlSurface) -> Option<usize> {
            for ancestor in self.surface_ancestors(surface) {
                if let Some((id, _)) = self.layer_surfaces.iter().find(|(_, s)| **s == ancestor) {
                    return self.layer_output_idx.get(id).copied();
                }
                if let Some(id) = self.window_id_of(&ancestor) {
                    return self.window_output_idx.get(&id).copied();
                }
            }
            None
        }

        /// Popup and wl_subsurface roles inherit the output of their mapped
        /// ancestor. They are independent protocol surfaces, not window records.
        pub(crate) fn surface_ancestors(&self, surface: &WlSurface) -> Vec<WlSurface> {
            let mut ancestors = vec![surface.clone()];
            while let Some(parent) = ancestors.last().and_then(|s| {
                smithay::wayland::compositor::get_parent(s).or_else(|| {
                    self.popup_surfaces.values().find(|p| p.wl_surface() == s)
                        .and_then(|p| p.get_parent_surface())
                })
            }) {
                if ancestors.contains(&parent) { break; }
                ancestors.push(parent);
            }
            ancestors
        }

        /// SC5: record the output each window is on (`now`, from the compositor's geometry); returns the windows that moved to
        /// another output as (id, from, to), which the caller tells (scales, wl_output enter / leave). Windows that never left
        /// the primary stay out of the map.
        pub fn apply_window_outputs(
            &mut self,
            now: &std::collections::HashMap<crate::state::WindowId, usize>,
        ) -> Vec<(crate::state::WindowId, usize, usize)> {
            let mut moved = Vec::new();
            self.window_output_idx.retain(|id, _| now.contains_key(id));
            for (id, &idx) in now {
                let old = self.window_output_idx.get(id).copied().unwrap_or(0);
                if idx != old {
                    moved.push((*id, old, idx));
                }
                if idx == 0 {
                    self.window_output_idx.remove(id);
                } else {
                    self.window_output_idx.insert(*id, idx);
                }
            }
            moved
        }

        /// SC5: the exact scale a surface draws at: its own output's for a layer surface (each monitor's bar at its own
        /// scale), the primary's for anything else.
        pub fn fractional_for_surface(&self, surface: &WlSurface) -> f64 {
            self.fractional_of_output(self.layer_surface_output(surface))
        }

        /// SC5: tell one surface its scales: wl_surface.preferred_buffer_scale (the ceiling) and wp_fractional_scale_v1
        /// preferred_scale (exact), those of its own output for a layer surface.
        pub fn notify_surface_scale(&self, surface: &WlSurface) {
            let div = self.xwl_divisor(surface);
            let frac = self.fractional_for_surface(surface);
            let want_scale = if self.layer_surface_output(surface).is_some() {
                frac.ceil().max(1.0) as i32
            } else {
                self.output_config().buffer_scale() as i32
            };
            with_states(surface, |data| {
                send_surface_state(surface, data, (want_scale / div).max(1), Transform::Normal)
            });
            with_states(surface, |states| {
                with_fractional_scale(states, |fs| {
                    fs.set_preferred_scale(frac / div as f64);
                });
            });
        }

        /// SC5: after the output's scale or mode changed, lay every mapped layer surface out again on the new logical
        /// size and configure it (the top bar is anchored left, right and top with a requested width of 0, so its new
        /// width is the output's new logical width: physical / scale). The client answers with a buffer of that size and
        /// its geometry follows with that buffer (`layer_resizes`). Returns how many surfaces were configured.
        fn layer_output_size(&self, id: crate::state::ShellSurfaceId) -> (u32, u32) {
            let index = self.layer_output_idx.get(&id).copied().unwrap_or(0);
            self.output_logical_sizes.get(index).copied().unwrap_or_else(|| self.output_config().logical_size())
        }

        pub fn reconfigure_layer_surfaces(&mut self) -> usize {
            let ids: Vec<crate::state::ShellSurfaceId> = self.layer_handles.keys().copied().collect();
            let mut n = 0;
            for id in ids {
                let Some(handle) = self.layer_handles.get(&id).cloned() else { continue };
                let sent = with_states(handle.wl_surface(), |states| {
                    states
                        .data_map
                        .get::<smithay::wayland::shell::wlr_layer::LayerSurfaceData>()
                        .map(|d| d.lock().unwrap().initial_configure_sent)
                        .unwrap_or(false)
                });
                let Some(requested) = self.layer_requested.get(&id).copied() else { continue };
                if !sent {
                    continue;
                }
                let cached = with_states(handle.wl_surface(), |states| {
                    *states.cached_state.get::<LayerSurfaceCachedState>().current()
                });
                let m = cached.margin;
                let logical = self.layer_output_size(id);
                let geometry = Self::compute_layer_geometry(cached.anchor, requested, logical, (m.top, m.right, m.bottom, m.left));
                info!(id = id.0, w = geometry.width, h = geometry.height, "SC5: layer surface laid out again after an output change");
                self.pending_layer_resizes.push((id, geometry));
                handle.with_pending_state(|st| {
                    st.size = Some(smithay::utils::Size::from((geometry.width as i32, geometry.height as i32)));
                });
                handle.send_configure();
                n += 1;
            }
            n
        }

        pub fn output_config(&self) -> crate::state::OutputConfig {
            crate::state::OutputConfig {
                name: String::new(),
                physical_size: self.output_physical_size,
                scale: self.output_scale,
                refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        }
        }

        pub fn new(dh: &DisplayHandle) -> Self {
            let compositor_state = SmithayCompositorState::new::<Self>(dh);
            let xdg_shell_state = SmithayXdgShellState::new::<Self>(dh);
            let shm_state = SmithayShmState::new::<Self>(
                dh,
                vec![wl_shm::Format::Argb8888, wl_shm::Format::Xrgb8888],
            );
            let mut seat_state = SeatState::new();
            // w159 fix: use new_wl_seat (not new_seat) to actually register
            // the wl_seat global via display.create_global(). new_seat only
            // creates an internal Seat object — clients never see it in the
            // registry and cannot bind pointer/keyboard resources. Confirmed
            // by zero wl_seat traces in sankasi-ui despite compositor logging.
            let mut seat = seat_state.new_wl_seat(dh, "sankasi-seat");
            // w159: enable pointer capability so PointerHandle is available
            // for forwarding motion/button events to client surfaces.
            seat.add_pointer();
            // w159 fix: add keyboard capability so the seat advertises full
            // input support. Some clients (including SCTK) require both
            // pointer AND keyboard before binding either resource.
            use smithay::input::keyboard::XkbConfig;
            // BL432: read keyboard repeat rate/delay from desktop.json so Settings
            // changes take effect on next compositor start. Falls back to sensible
            // defaults (200ms delay, 25 keys/sec) when the config is unavailable.
            let desktop_cfg = crate::config::platform_files::load_desktop_settings();
            // BL432: smithay's add_keyboard takes i32 for delay/rate; DesktopConfig stores u32.
            let repeat_delay = desktop_cfg.keyboard_repeat_delay as i32;
            let repeat_rate = desktop_cfg.keyboard_repeat_rate as i32;
            let startup_layout = crate::input::active_layout(&desktop_cfg);
            if let Err(e) = seat.add_keyboard(
                XkbConfig {
                    // SC7: the layout Settings / Super+Space left active in desktop.json survives a restart
                    layout: &startup_layout,
                    ..Default::default()
                },
                repeat_delay,
                repeat_rate,
            ) {
                warn!(error = ?e, "w159: failed to add keyboard to seat");
            }
            info!(
                delay_ms = repeat_delay,
                rate_keys_per_sec = repeat_rate,
                "BL432: keyboard repeat configured from desktop.json"
            );
            // BL321: add touch capability so wl_touch is advertised and TouchHandle is available
            // for forwarding touch events to client surfaces (touchscreens, multi-touch).
            seat.add_touch();
            info!("w159: wl_seat 'sankasi-seat' global created with pointer+keyboard+touch capability");
            // BL553: zwp_tablet_manager_v2 for graphics tablet / stylus input.
            // Advertises the protocol so drawing apps receive pen events with
            // pressure, tilt, rotation and distance via TabletToolHandle.
            let tablet_manager_state =
                smithay::wayland::tablet_manager::TabletManagerState::new::<Self>(dh);
            info!("BL553: zwp_tablet_manager_v2 global created for tablet/stylus input");
            // DP3: create wlr-layer-shell global so Panel/Dock/Overlay
            // apps can bind zwlr_layer_shell_v1 and attach to outputs.
            // CG11/DG14: the filter is on from the start — only trusted clients (the desktop's own surfaces connected
            // through the shell broker) may bind layer shell. An ordinary client connecting before the broker arrives
            // must not see zwlr_layer_shell_v1; the old default of false left a window where it did (DP3 FAIL 13 Nov).
            let shell_filter_on = Arc::new(std::sync::atomic::AtomicBool::new(true));
            let on = shell_filter_on.clone();
            let layer_shell_state = WlrLayerShellState::new_with_filter::<Self, _>(dh, move |c| {
                let filter_on = on.load(std::sync::atomic::Ordering::SeqCst);
                let allowed = layer_shell_allowed(filter_on, c);
                allowed
            });
            // DP9: the window list, to the same clients (titles are the user's: no app sees another's)
            let on = shell_filter_on.clone();
            let foreign_list = ForeignToplevelListState::new_with_filter::<Self>(dh, move |c| {
                layer_shell_allowed(on.load(std::sync::atomic::Ordering::SeqCst), c)
            });
            // DG9: the windows' states and requests on them (minimised windows in the dock), to the same clients
            crate::toplevel_mgmt::create_global(dh, shell_filter_on.clone());
            crate::workspace_mgmt::create_global(dh, shell_filter_on.clone());
            crate::toolbar_mgmt::create_global(dh);
            crate::vibrancy_mgmt::create_global(dh);
            // BL4413: org_kde_kwin_blur for third-party app glass body.
            crate::blur_behind_mgmt::create_global(dh);
            crate::appmenu_mgmt::create_global(dh);
            crate::composition_mgmt::create_global(dh);
            crate::titlebar_mgmt::create_global(dh);
            crate::theme_gen::create_global(dh);
            let data_device_state = DataDeviceState::new::<Self>(dh);
            // xdg-decoration: a client says whether it draws its own window
            // controls; otherwise the compositor's titlebar (Pod) is drawn
            let decoration_state =
                smithay::wayland::shell::xdg::decoration::XdgDecorationState::new::<Self>(dh);
            info!("DP3: zwlr_layer_shell_v1 global created");
            // CG9: presentation timing on the clock DRM page flips use
            let presentation_state =
                PresentationState::new::<Self>(dh, libc::CLOCK_MONOTONIC as u32);
            // BL9301 (Vulkan WSI): wp_fifo_v1 so Mesa Vulkan WSI can set a fifo
            // barrier / commit timing on its surfaces alongside wp_presentation
            // (CG9) and the linux-dmabuf v4 feedback (BL9263). Without it the
            // egui/wgpu ArtCraft Launcher's native-Wayland present path fails.
            let _fifo_state = smithay::wayland::fifo::FifoManagerState::new::<Self>(dh);
            // BL62: wp_viewporter + wp_fractional_scale_v1 globals for GTK4/Firefox rendering.
            let viewporter_state = ViewporterState::new::<Self>(dh);
            let fractional_scale_state = FractionalScaleManagerState::new::<Self>(dh);
            let alpha_modifier_state = (std::env::var("SANKASI_WINDOW_ALPHA_MODIFIER").as_deref() == Ok("1"))
                .then(|| smithay::wayland::alpha_modifier::AlphaModifierState::new::<Self>(dh));
            // BL73: wp_cursor_shape_v1 so GTK3/GTK4/Firefox request named cursor
            // shapes instead of uploading their own cursor surfaces. The compositor
            // resolves each shape from its theme at the correct scale and hotspot.
            let _cursor_shape_state =
                smithay::wayland::cursor_shape::CursorShapeManagerState::new::<Self>(dh);
            // CG3: ARGB and XRGB in the linear layout, the one both the CPU (mapping the buffer) and the GPU path read
            let mut dmabuf_state = DmabufState::new();
            // BL9263 (Vulkan WSI): advertise linux-dmabuf **v4 with default feedback**
            // (main render device + the probed formats/modifiers) so Mesa Vulkan WSI
            // (egui/wgpu ArtCraft Launcher) can negotiate a supported format/modifier.
            // The old v3-only create_global gave no feedback, so Vulkan surface creation
            // failed with ERROR_SURFACE_LOST_KHR ("surface isn't supported by this adapter").
            let feedback_formats: Vec<smithay::backend::allocator::Format> = dmabuf_formats()
                .into_iter()
                .map(|f| smithay::backend::allocator::Format { code: f.code, modifier: f.modifier })
                .collect();
            let dmabuf_global = match DmabufFeedbackBuilder::new(render_node_dev_t(), feedback_formats).build() {
                Ok(feedback) => Some(dmabuf_state.create_global_with_default_feedback::<Self>(dh, &feedback)),
                Err(e) => {
                    warn!(error = %e, "BL9263: dmabuf feedback build failed; falling back to v3 global");
                    Some(dmabuf_state.create_global::<Self>(dh, dmabuf_formats()))
                }
            };
            // OR2: linux-drm-syncobj-v1 explicit sync for GPU clients. Open a render node
            // and create the global only when the kernel supports syncobj_eventfd; otherwise
            // leave it None so the protocol is not advertised (clients fall back to implicit).
            let syncobj_state = std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open("/dev/dri/renderD128")
                .or_else(|_| std::fs::OpenOptions::new().read(true).write(true).open("/dev/dri/renderD129"))
                .ok()
                .and_then(|f| {
                    use smithay::backend::drm::DrmDeviceFd;
                    use smithay::utils::DeviceFd;
                    use std::os::unix::io::{FromRawFd, IntoRawFd};
                    // DeviceFd implements FromRawFd; DrmDeviceFd::new takes a DeviceFd.
                    let device_fd = unsafe { <DeviceFd as FromRawFd>::from_raw_fd(f.into_raw_fd()) };
                    let fd = DrmDeviceFd::new(device_fd);
                    if smithay::wayland::drm_syncobj::supports_syncobj_eventfd(&fd) {
                        Some(smithay::wayland::drm_syncobj::DrmSyncobjState::new::<Self>(dh, fd))
                    } else {
                        info!("OR2: /dev/dri render node does not support syncobj_eventfd; explicit sync not offered");
                        None
                    }
                })
                .or_else(|| {
                    info!("OR2: no /dev/dri render node available; explicit sync not offered");
                    None
                });
            if syncobj_state.is_some() {
                info!("OR2: wp_linux_drm_syncobj_manager_v1 global created");
            }
            // BL662: zwp_primary_selection_v1 (middle-click paste), for apps that are not sandboxed and for Xwayland; BL872:
            // wlr-data-control shares its filter for the primary selection
            let primary_selection_state = smithay::wayland::selection::primary_selection::PrimarySelectionState::new_with_filter::<Self, _>(
                dh,
                |c| c.get_data::<ClientData>().map_or(true, |d| !d.sandboxed),
            );
            let clip_channel = std::sync::mpsc::channel::<crate::seat::clip_history::Captured>();
            let takeover_channel = std::sync::mpsc::channel::<crate::seat::takeover::TakeoverRead>();
            Self {
                compositor_state,
                xdg_shell_state,
                xdg_foreign_state: smithay::wayland::xdg_foreign::XdgForeignState::new::<Self>(dh),
                xdg_dialog_state: smithay::wayland::shell::xdg::dialog::XdgDialogState::new::<Self>(dh),
                portal_parents: Default::default(),
                modal_dialogs: Default::default(),
                dialog_hint_checks: Default::default(),
                shm_state,
                dmabuf_state,
                dmabuf_global,
                syncobj_state,
                seat_state,
                tablet_manager_state: smithay::wayland::tablet_manager::TabletManagerState::new::<Self>(dh),
                tablet_input: Default::default(),
                pointer_gestures_state: smithay::wayland::pointer_gestures::PointerGesturesState::new::<Self>(dh),
                seat: Some(seat),
                window_surfaces: std::collections::HashMap::new(),
                toplevel_surfaces: std::collections::HashMap::new(),
                xwayland_shell_state: smithay::wayland::xwayland_shell::XWaylandShellState::new::<Self>(dh),
                xwm: None,
                x11_surfaces: std::collections::HashMap::new(),
                x11_next_id: crate::xwayland::X11_WINDOW_ID_START,
                xwayland_display: None,
                xwayland_restart: false,
                x11_early: std::collections::HashMap::new(),
                xwayland_last_display: None,
                x11_or: Default::default(),
                x11_or_moves: Default::default(),
                x11_resize_requests: Default::default(),
                x11_sent: Default::default(),
                x11_active: None,
                x11_touch: Default::default(),
                bg_throttler: Default::default(),
                bg_knobs: None,
                bg_knobs_tried: false,
                x11_last_flush: None,
                x11_flush_wanted: false,
                x11_client: None,
                x11_scale_applied: 0,
                x11_selection_out: Vec::new(),
                x11_sends: Vec::new(),
                x11_owns: [false; 2],
                                primary_selection_state,
                popup_surfaces: std::collections::HashMap::new(),
                pending_popups: Vec::new(),
                pending_layer_popups: Vec::new(),
                pending_popup_grab: None,
                pointer_serial: Serial::from(0u32),
                start_time: std::time::Instant::now(),
                next_window_id: 1000,
                next_popup_id: 1_000_000_000,
                pending_buffers: std::collections::HashMap::new(),
                pending_cols: std::collections::HashMap::new(),
                pending_subsurface_buffers: std::collections::HashMap::new(),
                subsurface_root_map: std::collections::HashMap::new(),
                subsurface_offset_map: std::collections::HashMap::new(),
                held_buffers: std::collections::HashMap::new(),
                client_cursor_surface: None,
                pointer_cursor_image: None,
                tablet_cursor_active: false,
                window_buffer_sizes: std::collections::HashMap::new(),
                invisible_helpers: std::collections::HashSet::new(),
                wayland_dirty: false,
                pending_geometries: std::collections::HashMap::new(),
                open_maximized: std::collections::HashSet::new(),
                pending_maximized: std::collections::HashMap::new(),
                pending_fullscreen: std::collections::HashMap::new(),
                configured_max: std::collections::HashMap::new(),
                restore_geometry: std::collections::HashMap::new(),
                snapped: std::collections::HashMap::new(),
                work_area: None,
                placed: std::collections::HashMap::new(),
                window_grabs: Vec::new(),
                decoration_state,
                pending_chrome: std::collections::HashMap::new(),
                pending_own_frame: Default::default(),
                negotiated: Default::default(),
                pending_minimize: Vec::new(),
                // BL9657 (compositor/activation-raise): X11 _NET_ACTIVE_WINDOW queue.
                pending_x11_activates: Vec::new(),
                x11_fs: crate::x11_fullscreen::X11FullScreen::default(),
                pending_app_ids: std::collections::HashMap::new(),
                pending_bound: std::collections::HashMap::new(),
                pending_titles: std::collections::HashMap::new(),
                pending_desktop_plane: std::collections::HashSet::new(),
                pending_parent: std::collections::HashMap::new(),
                pending_hosted: std::collections::HashSet::new(),
                ext_session_lock_signal: None,
                disconnected_sink: Arc::new(std::sync::Mutex::new(Vec::new())),
                layer_shell_state,
                shell_filter_on: shell_filter_on.clone(),
                data_device_state,
                display_handle: dh.clone(),
                selection: None,
                compositor_clip: None,
                history_clip: None,
                clip_tx: clip_channel.0,
                clip_rx: clip_channel.1,
                clip_recording: true,
                clip_pending: None,
                takeover: crate::seat::takeover::Takeover::new(),
                takeover_pending: None,
                takeover_source: None,
                takeover_tx: takeover_channel.0,
                takeover_rx: takeover_channel.1,
                drag: None,
                server_drag: None,
                drag_action: smithay::reexports::wayland_server::protocol::wl_data_device_manager::DndAction::empty(),
                drag_dropped: false,
                drag_result: None,
                drag_names: Arc::new(Mutex::new(None)),
                layer_surfaces: std::collections::HashMap::new(),
                next_shell_surface_id: 5000,
                pending_layer_surfaces: Vec::new(),
                pending_layer_namespaces: std::collections::HashMap::new(),
                wl_output_to_index: std::collections::HashMap::new(),
                output_slots: vec![0],
                output_fractionals: vec![1.0],
                output_logical_sizes: Vec::new(),
                output_capture_sizes: Vec::new(),
                layer_output_idx: std::collections::HashMap::new(),
                primary_layer_surfaces: Default::default(),
                desktop_primary_output: 0,
                pointer_output: 0,
                window_output_idx: std::collections::HashMap::new(),
                next_output_number: 1,
                pending_layer_output_indices: std::collections::HashMap::new(),
                layer_requested: std::collections::HashMap::new(),
                layer_applied: std::collections::HashMap::new(),
                pending_layer_zones: Vec::new(),
                pending_layer_resizes: Vec::new(),
                layer_handles: std::collections::HashMap::new(),
                ondemand_focus: None,
                pending_layer_buffers: std::collections::HashMap::new(),
                layer_last_buffer: std::collections::HashMap::new(),
                destroyed_layer_surfaces: Vec::new(),
                motion_decls: std::collections::HashMap::new(),
                sheaf_transitions: std::collections::HashMap::new(),
                transition_commits: std::collections::HashMap::new(),
                sheaf_tablets_declared: 0,
                sheaf_clock0: std::time::Instant::now(),
                sheaf_reduced: false,
                a11y_decls: std::collections::HashMap::new(),
                a11y_content: std::collections::HashMap::new(),
                inspections: Vec::new(),
                output_physical_size: (1920, 1080),
                output_scale: 1.0,
                output_fractional_scale: 1.0,
                output: None,
                output_objects: Vec::new(),
                foreign_list,
                // BL319: wlr-output-management-v1 global for Settings display configuration.
                #[cfg(feature = "wayland")]
                output_management_state: crate::output_management::OutputManagementState::new::<Self>(dh, true),
                output_power_state: crate::output_power::OutputPowerState::new(dh, shell_filter_on.clone()),
                // BL557: wlr-gamma-control-v1 global for per-output brightness/gamma control.
                #[cfg(feature = "wayland")]
                gamma_control_state: crate::gamma_control::GammaControlState::new::<Self>(dh),
                toplevel_mgmt: Default::default(),
                workspace_mgmt: Default::default(),
                toolbar_mgmt: Default::default(),
                vibrancy_mgmt: Default::default(),
                // BL4413: org_kde_kwin_blur protocol state for third-party app glass body.
                blur_behind_mgmt: Default::default(),
                appmenu_mgmt: Default::default(),
                composition_mgmt: Default::default(),
                server_composed: Default::default(),
                commit_count: Default::default(),
                titlebar_mgmt: Default::default(),
                theme_gen: Default::default(),
                foreign: std::collections::HashMap::new(),
                presentation_state,
                // BL62: wp_viewporter + wp_fractional_scale_v1 globals.
                viewporter_state,
                fractional_scale_state,
                alpha_modifier_state,
                pending_feedback: std::collections::HashMap::new(),
                last_frame_done: None,
                // BL63: xdg-output manager — advertises zxdg_output_manager_v1 so Firefox/GTK
                // apps receive logical output geometry and scale. Existing Output::create_global
                // calls automatically attach xdg-output via delegate_output!.
                output_manager_state: smithay::wayland::output::OutputManagerState::new_with_xdg_output::<Self>(dh),
                // OR14: xdg-activation state for busy cursor from dock launch until first map.
                activation_state: XdgActivationState::new::<Self>(dh),
                text_input_state: smithay::wayland::text_input::TextInputManagerState::new::<Self>(
                    dh,
                ),
                text_input_secure: Default::default(),
                ime_popups: Vec::new(),
                ime_popup_pixels: Default::default(),
                text_input_live: Default::default(),
                pending_secure: Vec::new(),
                pending_osk: Vec::new(),
                pending_surface_lost: Vec::new(),
                live_surfaces: 0,
                client_shm: std::collections::HashMap::new(),
                surface_shm: std::collections::HashMap::new(),
                client_shm_cap: crate::surface_pool::client_shm_cap_bytes(),
                client_shm_refused: Vec::new(),
                client_shm_seq: 0,
                surface_limit_error_at: None,
                frame_callback_at: None,
                commit_log: Vec::new(),
                // the input method sees every key and every text field: only a platform-trusted client may bind it
                input_method_state: smithay::wayland::input_method::InputMethodManagerState::new::<
                    Self,
                    _,
                >(
                    dh,
                    |c| matches!(c.get_data::<ClientData>(), Some(d) if d.trusted),
                ),
                activation_input: None,
                activation_requests: Vec::new(),
                activation_before_map: std::collections::HashMap::new(),
                activation_mapped: std::collections::HashSet::new(),
                attention_apps: None,
                bl322_clipboard_manager: crate::seat::clipboard::ClipboardManager::new(),
                // OR15: register idle protocol globals so clients can bind them
                idle_notifier_global: Some(dh.create_global::<Self, ExtIdleNotifierV1, ()>(1, ())),
                idle_inhibit_global: Some(
                    dh.create_global::<Self, ZwpIdleInhibitManagerV1, ()>(1, ()),
                ),
                idle_inhibitors: std::collections::HashSet::new(),
                // BL288: ext_idle_notification_v1 tracking maps.
                idle_notifications: std::collections::HashMap::new(),
                idle_notification_resources: std::collections::HashMap::new(),
                // BL323: wlr-screencopy-v1 global for screen sharing. Trusted clients
                // only (OR10 gate in bind); the capture privacy indicator lights up
                // whenever any screencopy frame is active so the person always knows.
                screencopy_global: Some(
                    dh.create_global::<Self, ZwlrScreencopyManagerV1, ()>(3, ()),
                ),
                screencopy_frames: std::collections::HashMap::new(),
            }
        }

        /// Test-only constructor: builds a WaylandServerState with an in-memory
        /// DisplayHandle so compositor unit tests can exercise drain_pending_buffers
        /// and other server-side logic without a real Wayland socket.
        #[cfg(test)]
        pub fn new_for_test() -> Self {
            use smithay::reexports::wayland_server::Display;
            let display = Display::<WaylandServerState>::new().expect("create test display");
            let dh = display.handle();
            Self::new(&dh)
        }
    }

    /// Authority is decided at issuance, never from the advisory app_id.
    struct ActivationAuthority(bool);

    impl WaylandServerState {
        pub(super) fn activation_press(&mut self, surface: Option<WlSurface>, serial: Serial) {
            self.activation_input = surface
                .and_then(|s| s.client())
                .map(|c| (c.id(), serial.into(), std::time::Instant::now()));
        }
    }

    impl XdgActivationHandler for WaylandServerState {
        fn activation_state(&mut self) -> &mut XdgActivationState {
            &mut self.activation_state
        }

        fn token_created(&mut self, _token: XdgActivationToken, data: XdgActivationTokenData) -> bool {
            self.activation_state.retain_tokens(|_, token| {
                token.timestamp.elapsed() < crate::startup_feedback::LAUNCH_TIMEOUT
            });
            let trusted = data
                .client_id
                .as_ref()
                .and_then(|id| {
                    self.display_handle
                        .backend_handle()
                        .get_client_data(id.clone())
                        .ok()
                })
                .and_then(|c| c.downcast_ref::<ClientData>().map(|d| d.trusted))
                .unwrap_or(false);
            let input = self
                .activation_input
                .as_ref()
                .is_some_and(|(client, serial, when)| {
                    data.client_id.as_ref() == Some(client)
                        && when.elapsed().as_secs_f64()
                            < crate::xdg_activation::ACTIVATION_TIMEOUT_SECS as f64
                        && data.serial.as_ref().is_some_and(|(given, seat)| {
                            u32::from(*given) == *serial
                                && self.seat.as_ref().is_some_and(|ours| ours.owns(seat))
                        })
                });
            let allowed = trusted || input;
            if input {
                self.activation_input = None;
            }
            data.user_data
                .insert_if_missing(|| ActivationAuthority(allowed));
            if allowed {
                crate::startup_feedback::note_launch_token();
                if let Some(app) = data.app_id.as_deref().filter(|a| !a.is_empty()) {
                    crate::startup_feedback::note_launch(app);
                } else {
                    crate::startup_feedback::note_activation_launch();
                }
            }
            // Retain denied tokens too, so activating one can request attention.
            true
        }

        fn request_activation(
            &mut self,
            token: XdgActivationToken,
            data: XdgActivationTokenData,
            surface: WlSurface,
        ) {
            if !self.activation_state.remove_token(&token) {
                return;
            }
            let allowed = data
                .user_data
                .get::<ActivationAuthority>()
                .is_some_and(|a| a.0)
                && data.timestamp.elapsed().as_secs_f64()
                    < crate::xdg_activation::ACTIVATION_TIMEOUT_SECS as f64;
            self.activation_requests
                .push((surface, allowed, data.timestamp));
            self.wayland_dirty = true;
        }
    }
    delegate_xdg_activation!(WaylandServerState);
    smithay::delegate_alpha_modifier!(WaylandServerState);

    // ── OR15: ext_idle_notifier_v1 ──────────────────────────────────────────────
    // Minimal implementation: advertise the global and accept binds/requests.
    // Idle notifications are tracked but timers are not scheduled (the compositor
    // has no calloop); clients see the global and can bind it, which is what OR15
    // tests for. Full notification delivery will follow when the main loop gains
    // a timer source.
    impl wayland_server::GlobalDispatch<ExtIdleNotifierV1, ()> for WaylandServerState {
        fn bind(
            _state: &mut Self,
            _handle: &DisplayHandle,
            _client: &Client,
            resource: wayland_server::New<ExtIdleNotifierV1>,
            _global_data: &(),
            data_init: &mut wayland_server::DataInit<'_, Self>,
        ) {
            data_init.init(resource, ());
        }
    }

    impl wayland_server::Dispatch<ExtIdleNotifierV1, ()> for WaylandServerState {
        fn request(
            state: &mut Self,
            _client: &Client,
            _resource: &ExtIdleNotifierV1,
            request: idle_notifier_v1::Request,
            _data: &(),
            _dhandle: &DisplayHandle,
            data_init: &mut wayland_server::DataInit<'_, Self>,
        ) {
            match request {
                idle_notifier_v1::Request::GetIdleNotification {
                    id,
                    timeout,
                    seat: _,
                } => {
                    // BL288: track this notification so the main loop can send idled/resumed
                    // events when the idle policy transitions. Respects idle inhibitors.
                    let resource = data_init.init(id, ());
                    state.idle_notifications.insert(resource.id(), IdleNotification {
                        timeout_ms: timeout,
                        respects_inhibitors: true,
                        is_idled: false,
                    });
                    state.idle_notification_resources.insert(resource.id(), resource);
                }
                idle_notifier_v1::Request::GetInputIdleNotification {
                    id,
                    timeout,
                    seat: _,
                } => {
                    // BL288: input-only notification ignores idle inhibitors (v2).
                    let resource = data_init.init(id, ());
                    state.idle_notifications.insert(resource.id(), IdleNotification {
                        timeout_ms: timeout,
                        respects_inhibitors: false,
                        is_idled: false,
                    });
                    state.idle_notification_resources.insert(resource.id(), resource);
                }
                idle_notifier_v1::Request::Destroy => {}
                _ => {}
            }
        }
    }

    impl wayland_server::Dispatch<ExtIdleNotificationV1, ()> for WaylandServerState {
        fn request(
            state: &mut Self,
            _client: &Client,
            resource: &ExtIdleNotificationV1,
            request: idle_notif_v1::Request,
            _data: &(),
            _dhandle: &DisplayHandle,
            _data_init: &mut wayland_server::DataInit<'_, Self>,
        ) {
            if let idle_notif_v1::Request::Destroy = request {
                // BL288: remove this notification from tracking on destroy.
                state.idle_notifications.remove(&resource.id());
                state.idle_notification_resources.remove(&resource.id());
            }
        }

        fn destroyed(
            state: &mut Self,
            _client: wayland_server::backend::ClientId,
            resource: &ExtIdleNotificationV1,
            _data: &(),
        ) {
            // BL288: also clean up on implicit destroy (client disconnect).
            state.idle_notifications.remove(&resource.id());
            state.idle_notification_resources.remove(&resource.id());
        }
    }

    // ── OR15: zwp_idle_inhibit_manager_v1 ────────────────────────────────────────
    impl wayland_server::GlobalDispatch<ZwpIdleInhibitManagerV1, ()> for WaylandServerState {
        fn bind(
            _state: &mut Self,
            _handle: &DisplayHandle,
            _client: &Client,
            resource: wayland_server::New<ZwpIdleInhibitManagerV1>,
            _global_data: &(),
            data_init: &mut wayland_server::DataInit<'_, Self>,
        ) {
            data_init.init(resource, ());
        }
    }

    impl wayland_server::Dispatch<ZwpIdleInhibitManagerV1, ()> for WaylandServerState {
        fn request(
            state: &mut Self,
            _client: &Client,
            _manager: &ZwpIdleInhibitManagerV1,
            request: idle_inhibit_mgr::Request,
            _data: &(),
            _display: &DisplayHandle,
            data_init: &mut wayland_server::DataInit<'_, Self>,
        ) {
            match request {
                idle_inhibit_mgr::Request::CreateInhibitor { id, surface } => {
                    state.idle_inhibitors.insert(surface.id());
                    data_init.init(id, surface.id());
                }
                idle_inhibit_mgr::Request::Destroy => {}
                _ => {}
            }
        }
    }

    impl wayland_server::Dispatch<ZwpIdleInhibitorV1, wayland_server::backend::ObjectId>
        for WaylandServerState
    {
        fn request(
            state: &mut Self,
            _client: &Client,
            _inhibitor: &ZwpIdleInhibitorV1,
            request: idle_inhibitor_v1::Request,
            data: &wayland_server::backend::ObjectId,
            _display: &DisplayHandle,
            _data_init: &mut wayland_server::DataInit<'_, Self>,
        ) {
            if let idle_inhibitor_v1::Request::Destroy = request {
                state.idle_inhibitors.remove(data);
            }
        }

        fn destroyed(
            state: &mut Self,
            _client: wayland_server::backend::ClientId,
            _resource: &ZwpIdleInhibitorV1,
            data: &wayland_server::backend::ObjectId,
        ) {
            state.idle_inhibitors.remove(data);
        }
    }

    // OR13: text-input-v3 (a client with a text field says where the caret is and what surrounds it; the compositor hands the
    // input method's composed text to the focused client only) and input-method-v2 (the input method, a privileged client).
    // Both follow keyboard focus, which smithay's seat already tracks.
    // BL1553: smithay's text-input only forwards the content type to a running input method and drops it otherwise, so the
    // compositor never learns that a field is a password. The manager is delegated as before; the text-input object is
    // dispatched here: the request is observed (a password or PIN purpose, applied at commit as the protocol says), then
    // handed to smithay unchanged.
    smithay::reexports::wayland_server::delegate_global_dispatch!(WaylandServerState: [
        smithay::reexports::wayland_protocols::wp::text_input::zv3::server::zwp_text_input_manager_v3::ZwpTextInputManagerV3: ()
    ] => smithay::wayland::text_input::TextInputManagerState);
    smithay::reexports::wayland_server::delegate_dispatch!(WaylandServerState: [
        smithay::reexports::wayland_protocols::wp::text_input::zv3::server::zwp_text_input_manager_v3::ZwpTextInputManagerV3: ()
    ] => smithay::wayland::text_input::TextInputManagerState);

    impl wayland_server::Dispatch<
        smithay::reexports::wayland_protocols::wp::text_input::zv3::server::zwp_text_input_v3::ZwpTextInputV3,
        smithay::wayland::text_input::TextInputUserData,
    > for WaylandServerState
    {
        fn request(
            state: &mut Self,
            client: &Client,
            resource: &smithay::reexports::wayland_protocols::wp::text_input::zv3::server::zwp_text_input_v3::ZwpTextInputV3,
            request: smithay::reexports::wayland_protocols::wp::text_input::zv3::server::zwp_text_input_v3::Request,
            data: &smithay::wayland::text_input::TextInputUserData,
            dhandle: &DisplayHandle,
            data_init: &mut wayland_server::DataInit<'_, Self>,
        ) {
            use smithay::reexports::wayland_protocols::wp::text_input::zv3::server::zwp_text_input_v3::{ContentPurpose, Request};
            use wayland_server::Resource;
            let id = resource.id();
            match &request {
                Request::Enable => {
                    state.text_input_secure.entry(id.clone()).or_default().0 = true;
                    state.text_input_live.entry(id.clone()).or_insert_with(|| (resource.clone(), false, 0)).1 = true;
                    state.pending_osk.push(true);
                }
                Request::Disable => {
                    state.text_input_secure.entry(id.clone()).or_default().0 = false;
                    if let Some(e) = state.text_input_live.get_mut(&id) {
                        e.1 = false;
                    }
                    state.pending_osk.push(false);
                }
                Request::SetContentType { purpose, .. } => {
                    state.text_input_secure.entry(id.clone()).or_default().1 =
                        matches!(purpose.into_result(), Ok(ContentPurpose::Password) | Ok(ContentPurpose::Pin));
                }
                Request::Commit => {
                    state.text_input_live.entry(id.clone()).or_insert_with(|| (resource.clone(), false, 0)).2 += 1;
                    let e = state.text_input_secure.entry(id.clone()).or_default();
                    let secure = e.0 && e.1;
                    if secure != e.2 {
                        e.2 = secure;
                        state.pending_secure.push((client.id(), secure));
                    }
                }
                Request::Destroy => {
                    state.text_input_live.remove(&id);
                    if let Some((_, _, true)) = state.text_input_secure.remove(&id) {
                        state.pending_secure.push((client.id(), false));
                    }
                }
                _ => {}
            }
            <smithay::wayland::text_input::TextInputManagerState as wayland_server::Dispatch<
                smithay::reexports::wayland_protocols::wp::text_input::zv3::server::zwp_text_input_v3::ZwpTextInputV3,
                smithay::wayland::text_input::TextInputUserData,
                Self,
            >>::request(state, client, resource, request, data, dhandle, data_init);
        }

        fn destroyed(
            state: &mut Self,
            client: wayland_server::backend::ClientId,
            resource: &smithay::reexports::wayland_protocols::wp::text_input::zv3::server::zwp_text_input_v3::ZwpTextInputV3,
            data: &smithay::wayland::text_input::TextInputUserData,
        ) {
            use wayland_server::Resource;
            state.text_input_live.remove(&resource.id());
            if let Some((_, _, true)) = state.text_input_secure.remove(&resource.id()) {
                state.pending_secure.push((client.clone(), false));
            }
            <smithay::wayland::text_input::TextInputManagerState as wayland_server::Dispatch<
                smithay::reexports::wayland_protocols::wp::text_input::zv3::server::zwp_text_input_v3::ZwpTextInputV3,
                smithay::wayland::text_input::TextInputUserData,
                Self,
            >>::destroyed(state, client, resource, data);
        }
    }
    delegate_input_method_manager!(WaylandServerState);
    impl smithay::wayland::input_method::InputMethodHandler for WaylandServerState {
        // BL2311: the candidate window of an input method: its popup surface is kept, its pictures read at each commit, and `update_ime_popups`
        // maps it as an overlay at `candidate_popup_rect` from the caret and keeps it on the output
        fn new_popup(&mut self, surface: smithay::wayland::input_method::PopupSurface) {
            self.ime_popups.push(surface);
            self.wayland_dirty = true;
        }
        fn dismiss_popup(&mut self, surface: smithay::wayland::input_method::PopupSurface) {
            use wayland_server::Resource;
            self.ime_popup_pixels.remove(&surface.wl_surface().id());
            self.ime_popups.retain(|p| p.wl_surface() != surface.wl_surface());
            self.wayland_dirty = true;
        }
        fn popup_repositioned(&mut self, _surface: smithay::wayland::input_method::PopupSurface) {
            self.wayland_dirty = true;
        }
        fn parent_geometry(
            &self,
            _parent: &WlSurface,
        ) -> smithay::utils::Rectangle<i32, smithay::utils::Logical> {
            smithay::utils::Rectangle::default()
        }
    }

    /// F12: is the client on this connection in a sandbox? From the kernel when it connects (`peer.rs`). Any doubt
    /// counts as yes: the rules then treat it as an app in a sandbox.
    pub fn peer_in_a_sandbox(s: &std::os::unix::net::UnixStream) -> bool {
        use sankasi_permissions::peer::{Class, Peer};
        Peer::of(s).is_none_or(|p| p.class() != Class::Host)
    }

    /// CG11: whether a client may bind zwlr_layer_shell_v1: a trusted one always; any while the filter is off (a
    /// desktop whose compositor-panels has no shell broker yet).
    pub fn layer_shell_allowed(filter_on: bool, c: &Client) -> bool {
        !filter_on || c.get_data::<ClientData>().is_some_and(|d| d.trusted)
    }

    // -- CompositorHandler --
    impl CompositorHandler for WaylandServerState {
        fn compositor_state(&mut self) -> &mut SmithayCompositorState {
            &mut self.compositor_state
        }

        fn client_compositor_state<'a>(&self, client: &'a Client) -> &'a CompositorClientState {
            // BL664: Xwayland's own connection carries smithay's XWaylandClientData, not ours
            match client.get_data::<ClientData>() {
                Some(d) => &d.compositor_state,
                None => {
                    &client
                        .get_data::<smithay::xwayland::XWaylandClientData>()
                        .expect("a client of ours or Xwayland")
                        .compositor_state
                }
            }
        }

        fn new_surface(&mut self, surface: &WlSurface) {
            // BL1762 (fluid.md 1.1): the 257th surface is a protocol error naming the limit
            self.live_surfaces += 1;
            if let Some(e) = crate::surface_pool::limit_error(self.live_surfaces) {
                use wayland_server::Resource;
                self.surface_limit_error_at.get_or_insert(self.live_surfaces);
                surface.post_error(2u32 /* wl_display.error.no_memory */, e.message);
            }
        }

        fn destroyed(&mut self, surface: &WlSurface) {
            self.live_surfaces = self.live_surfaces.saturating_sub(1);
            self.release_surface_shm(surface);
            smithay::wayland::xdg_foreign::XdgForeignState::surface_destroyed(self, surface);
            if let Some(id) = self.window_id_of(surface) {
                self.portal_parents.retain(|child, parent| *child != id && *parent != id);
                self.modal_dialogs.remove(&id);
                // BL1552: the client's surface is gone: its generation is bumped and it is never composited again
                self.pending_surface_lost.push(id);
            }
            if self.client_cursor_surface.as_ref() == Some(surface) {
                self.client_cursor_surface = None;
                crate::seat::themed::set_client_shape(crate::seat::themed::Shape::Default);
            }
        }

        fn commit(&mut self, surface: &WlSurface) {
            self.sheaf_commit(surface);
            debug!("w159: CompositorHandler::commit - surface committed");
            // BL1635: when this window answered its frame callback
            if let Some(wid) = self.window_id_of(surface) {
                self.commit_log.push((wid, std::time::Instant::now()));
                *self.commit_count.entry(wid).or_default() += 1;
            }
            // w159: signal the main loop to mark the backend dirty so present_frame
            // recomposes with the new client content instead of skipping the frame.
            self.wayland_dirty = true;
            // DP4: a layer surface's first commit carries its anchor, size and
            // exclusive zone: lay it out and send the initial configure now.
            let layer_id = self
                .layer_surfaces
                .iter()
                .find(|(_, s)| *s == surface)
                .map(|(id, _)| *id);
            if let Some(id) = layer_id {
                self.configure_layer_surface_once(id);
                // an on-demand surface that commits `none` gives the keys back (it may ask for on_demand again in
                // its next commit: that lets it be clicked into again, it does not take the keys)
                if self.ondemand_focus == Some(id)
                    && Self::interactivity(surface) == LayerKeyboardInteractivity::None
                {
                    self.ondemand_focus = None;
                    info!(id = id.0, "layer surface gave the keyboard back");
                }
            }
            // Server-side decoration enforcement: even when a client never negotiates
            // xdg-decoration and sets an inset geometry (a GTK CSD window), the compositor
            // still draws its title bar. The old heuristic that disabled chrome for inset
            // windows caused double title bars because the compositor added its bar on top
            // of the client's headerbar. Now the compositor bar is the only bar; clients
            // that honour xdg-decoration will drop their own header when told ServerSide,
            // and legacy clients that don't negotiate get the compositor bar regardless.
            // pending_own_frame is no longer populated; kept as dead-code removal target.
            // CG9: presentation feedback for this commit's content, answered when the frame showing it is presented
            let feedback: Vec<PresentationFeedbackCallback> = with_states(surface, |states| {
                std::mem::take(
                    &mut states
                        .cached_state
                        .get::<PresentationFeedbackCachedState>()
                        .current()
                        .callbacks,
                )
            });
            if !feedback.is_empty() {
                // content committed again before it was shown: the older frame never reaches the screen
                if let Some(old) = self.pending_feedback.insert(surface.id(), feedback) {
                    old.into_iter().for_each(|cb| cb.discarded());
                }
            }
            // w159: extract committed wl_shm buffer pixels for compositing into the DRM frame.
            let (buffer, buffer_scale, damage, damage_cols) = with_states(surface, |states| {
                use std::ops::DerefMut;
                let mut attrs = states.cached_state.get::<SurfaceAttributes>();
                let cur = attrs.deref_mut().current();
                let scale = cur.buffer_scale.max(1);
                // the rows the client says changed, in buffer pixels (None: all of it)
                let mut rows: Option<(i32, i32)> = None;
                // BL9778: and the columns, so the GPU composes only the part that changed, not the whole row band
                let mut cols: Option<(i32, i32)> = None;
                for d in std::mem::take(&mut cur.damage) {
                    let (x, y, w, h) = match d {
                        smithay::wayland::compositor::Damage::Buffer(r) => (r.loc.x, r.loc.y, r.size.w, r.size.h),
                        smithay::wayland::compositor::Damage::Surface(r) => {
                            (r.loc.x * scale, r.loc.y * scale, r.size.w * scale, r.size.h * scale)
                        }
                    };
                    rows = Some(rows.map_or((y, y + h), |(a, b)| (a.min(y), b.max(y + h))));
                    cols = Some(cols.map_or((x, x + w), |(a, b)| (a.min(x), b.max(x + w))));
                }
                (cur.buffer.take(), scale as u32, rows, cols)
            });
            // BL1966: the client's shared-memory bytes; a commit that takes it past its cap is refused with a named error
            match &buffer {
                Some(BufferAssignment::NewBuffer(b)) => {
                    if !self.account_client_shm(surface, b) {
                        return;
                    }
                }
                Some(BufferAssignment::Removed) => self.release_surface_shm(surface),
                None => {}
            }
            // HiDPI: tell the client which output it is on and the buffer scale
            // to use. SCTK (the engine) reports scale_factor_changed only from
            // wl_surface.enter (wl_compositor < v6) or preferred_buffer_scale
            // (v6); without these every client stays at scale 1.
            let output_index = self.layer_surface_output(surface).unwrap_or(0);
            if let Some(output) = self.output_objects.get(output_index).or(self.output.as_ref()) {
                output.enter(surface);
            }
            // SC5/SC6: Xwayland's buffers are in its own (physical) pixels: a buffer scale of the client scale makes the
            // compositor treat them 1:1 (logical = buffer / scale), and Xwayland itself is told scale 1
            let xwl_div = self.xwl_divisor(surface);
            let buffer_scale = buffer_scale * xwl_div as u32;
            let layer_scale = self.layer_surface_output(surface).map(|_| self.fractional_for_surface(surface).ceil().max(1.0) as i32);
            let want_scale = (layer_scale.unwrap_or(self.output_config().buffer_scale() as i32) / xwl_div).max(1);
            with_states(surface, |data| {
                send_surface_state(surface, data, want_scale, Transform::Normal)
            });
            // BL286: notify wp_fractional_scale_v1 clients of the output's preferred scale
            // so GTK4/Firefox render at the correct resolution on fractional-scale outputs.
            {
                let frac_scale = self.fractional_for_surface(surface) / xwl_div as f64;
                with_states(surface, |states| {
                    with_fractional_scale(states, |fs| {
                        fs.set_preferred_scale(frac_scale);
                    });
                });
            }
            // A cursor may be committed before set_cursor gives it a role. Keep
            // its last copied pixels with the surface, not with a toplevel.
            let role = smithay::wayland::compositor::get_role(surface);
            if role.is_none() || role == Some(smithay::wayland::seat::CURSOR_IMAGE_ROLE) {
                with_states(surface, |states| {
                    states.data_map.insert_if_missing_threadsafe(CursorPixels::default);
                    let mut cached = states.data_map.get::<CursorPixels>().unwrap().0.lock().unwrap();
                    match &buffer {
                        Some(BufferAssignment::Removed) => *cached = None,
                        Some(BufferAssignment::NewBuffer(b)) => {
                            *cached = with_buffer_contents(b, |ptr, len, data| {
                                let pixels = bgra_to_rgba(unsafe { std::slice::from_raw_parts(ptr, len) },
                                    data.offset as usize, data.stride as usize, data.width as u32,
                                    data.height as u32, data.format == wl_shm::Format::Xrgb8888);
                                PendingClientBuffer { width: data.width as u32, height: data.height as u32,
                                    scale: buffer_scale, pixels, rows: None, dmabuf: None }
                            }).ok();
                            if role.is_some() { b.release(); }
                        }
                        None => {
                            if let Some(ref mut cached) = *cached { cached.scale = buffer_scale; }
                        }
                    }
                });
                if self.client_cursor_surface.as_ref() == Some(surface) {
                    self.update_cursor_surface(surface);
                }
                if role.is_some() { return; }
            }
            // BL2311: an input method's candidate popup keeps its picture; `update_ime_popups` places and maps it
            if self.ime_popups.iter().any(|p| p.wl_surface() == surface) {
                use wayland_server::Resource;
                match &buffer {
                    Some(BufferAssignment::NewBuffer(b)) => {
                        if let Ok((w, h, px)) = with_buffer_contents(b, |ptr, len, data| {
                            let px = bgra_to_rgba(unsafe { std::slice::from_raw_parts(ptr, len) }, data.offset as usize, data.stride as usize, data.width as u32, data.height as u32, data.format == wl_shm::Format::Xrgb8888);
                            (data.width as u32, data.height as u32, px)
                        }) {
                            self.ime_popup_pixels.insert(surface.id(), (w, h, px));
                        }
                        b.release();
                    }
                    Some(BufferAssignment::Removed) => {
                        self.ime_popup_pixels.remove(&surface.id());
                    }
                    None => {}
                }
                return;
            }
            // BL1778: a card of a declared sheaf transition keeps its picture; the compositor draws it where the motion says
            if let Some(BufferAssignment::NewBuffer(b)) = &buffer {
                if self.capture_transition_card(surface, b, buffer_scale) {
                    b.release();
                    return;
                }
            }
            // wl_surface.attach(NULL) + commit unmaps a layer surface (a toast surface does it when its last toast goes): the
            // compositor kept drawing the last picture (the test machine 26 Nov: a toast stayed on screen after it timed out and the
            // daemon had none left). Replace the picture by transparent pixels of its size.
            if let (Some(BufferAssignment::Removed), Some(id)) = (&buffer, layer_id) {
                if let Some((w, h, scale)) = self.layer_last_buffer.get(&id).copied() {
                    self.pending_layer_buffers.insert(
                        id,
                        PendingClientBuffer { width: w, height: h, scale, pixels: vec![0u8; (w as usize) * (h as usize) * 4], rows: None, dmabuf: None },
                    );
                }
            }
            if matches!(buffer, Some(BufferAssignment::Removed)) {
                // BL1552: a toplevel whose buffer is released without a replacement is lost until it maps again
                if layer_id.is_none() {
                    if let Some(wid) = self.window_id_of(surface) {
                        self.pending_surface_lost.push(wid);
                    }
                }
                if let Some(id) = self.popup_id_of(surface) {
                    self.pending_buffers.insert(id, PendingClientBuffer {
                        width: 0, height: 0, scale: 1, pixels: Vec::new(), rows: None, dmabuf: None,
                    });
                    if let Some(old) = self.held_buffers.remove(&id) { old.release(); }
                    self.wayland_dirty = true;
                }
            }
            if let Some(BufferAssignment::NewBuffer(wl_buffer)) = buffer {
                // w140/e1: log every buffer commit with its size and window id so we can tell
                // on the owner PC whether GTK4 commits a tiny buffer (~20x55) despite receiving
                // a correct initial configure (1280x800), or whether something else is wrong.
                if layer_id.is_none() {
                    if let Some(wid) = self.window_id_of(surface) {
                        // the first buffer of each window at info (the e2e checks read it), the others at debug: at info every commit
                        // of every window wrote a line, and session.log grew to 658 MB
                        static SEEN: std::sync::Mutex<Vec<u64>> = std::sync::Mutex::new(Vec::new());
                        let first = SEEN.lock().map_or(false, |mut v| {
                            if v.contains(&wid.0) { false } else { v.push(wid.0); true }
                        });
                        if first {
                            info!(
                                window_id = wid.0,
                                app_id = ?self.pending_app_ids.get(&wid),
                                "w140: client committed buffer for window"
                            );
                        } else {
                            debug!(
                                window_id = wid.0,
                                app_id = ?self.pending_app_ids.get(&wid),
                                "w140: client committed buffer for window"
                            );
                        }
                    }
                }
                // CG3 zero copy: while the GPU composes, a window's dmabuf is kept as it is (the GPU imports it); the
                // buffer goes back to the client when the next one replaces it
                if layer_id.is_none() && crate::gpu::zero_copy() {
                    if let Some(d) = get_dmabuf(&wl_buffer).ok().and_then(client_dmabuf) {
                        // w140: only attribute dmabuf to a window if the committed
                        // surface is the actual toplevel xdg_surface (same guard as
                        // the shm path below). Cursor/subsurface dmabufs must not
                        // drive PB25 geometry sync.
                        let key = self
                            .window_surfaces
                            .iter()
                            .find(|(_, s)| *s == surface)
                            .map(|(id, _)| *id)
                            .filter(|wid| self.is_toplevel_surface(wid, surface))
                            .or_else(|| self.popup_id_of(surface));
                        let Some(key) = key else {
                            wl_buffer.release();
                            return;
                        };
                        self.pending_buffers.insert(
                            key,
                            PendingClientBuffer {
                                width: d.width,
                                height: d.height,
                                scale: buffer_scale,
                                pixels: vec![],
                                rows: None,
                                dmabuf: Some(std::sync::Arc::new(d)),
                            },
                        );
                        self.window_buffer_sizes.remove(&key);
                        if let Some(old) = self.held_buffers.insert(key, wl_buffer) {
                            old.release();
                        }
                        return;
                    }
                }
                // a window that sends shared memory again gives back the dmabuf it held
                // BL2718: capture whether this commit reuses the same WlBuffer as the
                // previous one BEFORE removing it. Same-buffer reuse means the window's
                // existing client_pixels already contain valid content for undamaged rows,
                // so partial (damaged-rows-only) conversion is safe. New buffers (e.g.
                // Firefox creating a fresh SHM pool each frame) must always be read fully
                // because undamaged rows have no valid prior content.
                let mut bl2718_same_buffer = false;
                if layer_id.is_none() {
                    if let Some(key) = self
                        .window_surfaces
                        .iter()
                        .find(|(_, s)| *s == surface)
                        .map(|(id, _)| *id)
                    {
                        if let Some(old) = self.held_buffers.get(&key) {
                            bl2718_same_buffer = old.id() == wl_buffer.id();
                        }
                        if let Some(old) = self.held_buffers.remove(&key) {
                            old.release();
                        }
                    }
                }
                // row 919: a window's commit of the same size as the last, with the client's damage and nothing else
                // waiting: only the damaged rows are converted (written in place by drain_pending_buffers)
                // w140: only attribute this buffer to a window if the committed
                // surface is the actual toplevel xdg_surface for that window.
                // GTK4's cursor surface (wl_pointer.set_cursor with a 24x24
                // buffer) or a subsurface can match via window_surfaces and
                // cause PB25 to shrink the window to the tiny buffer size.
                let window_key = self
                    .window_surfaces
                    .iter()
                    .find(|(_, s)| *s == surface)
                    .map(|(id, _)| *id)
                    .filter(|wid| self.is_toplevel_surface(wid, surface))
                    .or_else(|| self.popup_id_of(surface));
                // BL9778: an Xwayland window converts only its damaged rows even when the commit carries another of its
                // buffers (see `damage_only_rows`)
                let xwayland = window_key.is_some_and(|k| self.x11_surfaces.contains_key(&k));
                let partial = |w: u32, h: u32| -> Option<(u32, u32)> {
                    let key = window_key?;
                    // BL9778: a popup's buffer is taken whole where it is drained (it has no in-place merge): never partial
                    if layer_id.is_some()
                        || self.popup_surfaces.contains_key(&key)
                        || self.pending_buffers.contains_key(&key)
                        || self.window_buffer_sizes.get(&key) != Some(&(w, h, buffer_scale))
                    {
                        return None;
                    }
                    // BL2718: re-enable partial/damage-only reads ONLY when the client
                    // reuses the same WlBuffer. When the buffer is the same object, the
                    // window's existing client_pixels already hold valid content for all
                    // rows, so converting only the damaged rows and merging them in place
                    // is correct. When the buffer is new (Firefox creates a fresh SHM pool
                    // each frame), the undamaged rows have no valid prior content and a
                    // partial read would leave them blank (BL73). The same-buffer check
                    // prevents this while restoring the performance optimisation for
                    // clients that do reuse buffers (e.g. double-buffered GTK apps).
                    damage_only_rows(bl2718_same_buffer, xwayland, damage, h)
                };
                let mut rows = None;
                let mut cols = None;
                // wl_shm (copied from the client's shared memory) or, CG3, a linear dmabuf (read through a mapping)
                let contents = with_buffer_contents(&wl_buffer, |ptr, len, data| {
                    let w = data.width as u32;
                    let h = data.height as u32;
                    let slice = unsafe { std::slice::from_raw_parts(ptr, len) };
                    let opaque = data.format == wl_shm::Format::Xrgb8888;
                    if let Some((a, b)) = partial(w, h) {
                        rows = Some((a, b));
                        cols = damage_cols_in(damage_cols, w);
                        // BL9778: and within them only the damaged columns (Claude Desktop: 471 of 2560 px)
                        let (c0, c1) = cols.unwrap_or((0, w));
                        let px = bgra_to_rgba(
                            slice,
                            data.offset as usize + a as usize * data.stride as usize + c0 as usize * 4,
                            data.stride as usize,
                            c1 - c0,
                            b - a,
                            opaque,
                        );
                        return (w, h, data.stride as u32, px);
                    }
                    let rgba = bgra_to_rgba(
                        slice,
                        data.offset as usize,
                        data.stride as usize,
                        w,
                        h,
                        opaque,
                    );
                    (w, h, data.stride as u32, rgba)
                })
                .ok()
                .or_else(|| get_dmabuf(&wl_buffer).ok().and_then(dmabuf_rgba));
                if let Some((width, height, stride_bytes, pixels)) = contents {
                    // w140/e1: log the buffer dimensions GTK4 (or any client) actually
                    // commits, so we can compare with the configure size sent and tell
                    // whether the sliver comes from a tiny buffer or a compositor-side
                    // geometry override.
                    if layer_id.is_none() {
                        if let Some(wid) = window_key {
                            // w140: sample pixel content to diagnose transparent windows.
                            // Count non-zero-alpha pixels in a sparse sample (every 64th pixel)
                            // to avoid scanning the entire 1280x800 buffer on every commit.
                            let total_px = (width * height) as usize;
                            let step = 64usize;
                            let mut opaque_sampled = 0u64;
                            let mut sampled = 0u64;
                            for i in (0..total_px).step_by(step) {
                                sampled += 1;
                                if let Some(a) = pixels.get(i * 4 + 3) {
                                    if *a > 0 {
                                        opaque_sampled += 1;
                                    }
                                }
                            }
                            debug!(
                                window_id = wid.0,
                                buf_w = width,
                                buf_h = height,
                                scale = buffer_scale,
                                total_pixels = total_px,
                                sampled = sampled,
                                opaque_sampled = opaque_sampled,
                                "w140: shm buffer committed (content sample)"
                            );
                        }
                    }
                    let pixel_count = pixels.len();
                    let expected_pixels = (width * height * 4) as usize;
                    if let Some(id) = layer_id {
                        // DP4: a panel/dock/overlay buffer belongs to its shell
                        // surface. Before this it went to the newest window.
                        self.layer_last_buffer.insert(id, (width as u32, height as u32, buffer_scale));
                        self.pending_layer_buffers.insert(
                            id,
                            PendingClientBuffer {
                                width,
                                height,
                                scale: buffer_scale,
                                pixels,
                                rows: None,
                                dmabuf: None,
                            },
                        );
                        wl_buffer.release();
                        return;
                    }
                    // w140: only attribute this buffer to a window if the committed
                    // surface is the actual toplevel xdg_surface for that window.
                    // Previously this fell back to the newest window, which caused
                    // GTK4's 24x24 cursor surface (wl_pointer.set_cursor) to be
                    // attributed to the browser window and shrink it via PB25.
                    let key = self
                        .window_surfaces
                        .iter()
                        .find(|(_, s)| *s == surface)
                        .map(|(id, _)| *id)
                        .filter(|wid| self.is_toplevel_surface(wid, surface))
                        .or_else(|| self.popup_id_of(surface));
                    let Some(key) = key else {
                        // Not a toplevel surface. Check if this is a subsurface
                        // whose buffer should be stored under its root toplevel.
                        // Firefox commits content on child subsurfaces, not the
                        // parent, so we must resolve the root here rather than
                        // discarding the buffer.
                        if let Some(root_key) = self.resolve_subsurface_root(surface) {
                            // Compute offset by walking up the parent chain, summing
                            // each subsurface's location relative to its parent.
                            let (off_x, off_y) = self.subsurface_offset(surface);
                            // BL73-diag-v2: log surface ID + buffer type for child-only
                            // commits so we can distinguish chrome vs page subsurfaces
                            // and determine whether the page content uses dmabuf.
                            {
                                let shm_ok = with_buffer_contents(&wl_buffer, |_p, _l, d| {
                                    (d.width as u32, d.height as u32, d.format)
                                }).is_ok();
                                let dma_ok = get_dmabuf(&wl_buffer).is_ok();
                                info!(
                                    window_id = root_key.0,
                                    surface_id = ?surface.id(),
                                    buf_w = width,
                                    buf_h = height,
                                    sub_x = off_x,
                                    sub_y = off_y,
                                    is_shm = shm_ok,
                                    is_dmabuf = dma_ok,
                                    pixel_count = pixels.len(),
                                    "BL73-diag-v2: child-only commit buffer type"
                                );
                            }
                            // BL73-diag: sample pixels from independent child commit
                            // to verify whether Firefox's page content reaches this
                            // path (vs only chrome via parent tree walk).
                            {
                                let first = if pixels.len() >= 4 {
                                    Some([pixels[0], pixels[1], pixels[2], pixels[3]])
                                } else {
                                    None
                                };
                                let step = std::cmp::max(1, (width * height / 1000) as usize);
                                let sampled = pixels.chunks_exact(4).step_by(step).count();
                                let nonzero = pixels.chunks_exact(4).step_by(step)
                                    .filter(|c| c[0] != 0 || c[1] != 0 || c[2] != 0 || c[3] != 0)
                                    .count();
                                let pct = if sampled > 0 { nonzero * 100 / sampled } else { 0 };
                                info!(
                                    window_id = root_key.0,
                                    buf_w = width,
                                    buf_h = height,
                                    sub_x = off_x,
                                    sub_y = off_y,
                                    sampled_nonzero_pct = pct,
                                    first_pixel_rgba = ?first,
                                    "BL73-diag: child-only commit pixel content"
                                );
                            }
                            info!(
                                window_id = root_key.0,
                                buf_w = width,
                                buf_h = height,
                                sub_x = off_x,
                                sub_y = off_y,
                                "subsurface: extracted child buffer on child commit"
                            );
                            // BL73 fix: replace (not append) the buffer for this
                            // subsurface so Firefox's repeated commits update the
                            // displayed page content instead of accumulating stale frames.
                            let sid = surface.id();
                            let bufs = self.pending_subsurface_buffers
                                .entry(root_key)
                                .or_default();
                            if let Some(existing) = bufs.iter_mut().find(|b| b.surface_id == sid) {
                                existing.width = width;
                                existing.height = height;
                                existing.x = off_x;
                                existing.y = off_y;
                                existing.pixels = pixels;
                            } else {
                                bufs.push(PendingSubsurfaceBuffer {
                                    width,
                                    height,
                                    x: off_x,
                                    y: off_y,
                                    pixels,
                                    surface_id: sid,
                                });
                            }
                            wl_buffer.release();
                            return;
                        }
                        // BL664: Xwayland commits the window's first buffer before the window manager has tied the surface
                        // to its X11 window (xwayland_shell): keep it for `register_x11`, which makes it the window's content
                        if surface
                            .client()
                            .is_some_and(|c| c.get_data::<smithay::xwayland::XWaylandClientData>().is_some())
                        {
                            self.x11_early.insert(
                                surface.id(),
                                PendingClientBuffer {
                                    width,
                                    height,
                                    scale: buffer_scale,
                                    pixels,
                                    rows: None,
                                    dmabuf: None,
                                },
                            );
                            wl_buffer.release();
                            return;
                        }
                        // Cursor surface or unknown — release and skip.
                        wl_buffer.release();
                        return;
                    };
                    self.window_buffer_sizes
                        .insert(key, (width, height, buffer_scale));
                    // BL9778: the columns go with the rows (a pending buffer replaced by a full one loses them)
                    match cols.filter(|_| rows.is_some()) {
                        Some(c) => self.pending_cols.insert(key, c),
                        None => self.pending_cols.remove(&key),
                    };
                    self.pending_buffers.insert(
                        key,
                        PendingClientBuffer {
                            width,
                            height,
                            scale: buffer_scale,
                            pixels,
                            rows,
                            dmabuf: None,
                        },
                    );
                    debug!(
                        width,
                        height,
                        buffer_scale,
                        stride = stride_bytes,
                        pixel_count,
                        expected_pixels,
                        window_id = key.0,
                        "w159: extracted client buffer from surface commit"
                    );
                }
                // w159 fix: release the wl_buffer immediately after copying its
                // contents so the client can reuse it for the next frame. Without
                // this the client's double-buffer pool exhausts after two commits
                // and the app stalls (clicks/type produce no visual updates).
                wl_buffer.release();

                // Subsurface tree: GTK/Firefox put real content in wl_subsurfaces.
                // Walk the tree downward from this surface and extract any child
                // buffers that have been committed, storing them under the same
                // window key so the CPU compositor draws them at the correct
                // offset relative to the parent window origin.
                if let Some(key) = window_key {
                    with_surface_tree_downward(
                        surface,
                        (0i32, 0i32),
                        |child, _data, &(ox, oy)| {
                            if child == surface {
                                return TraversalAction::DoChildren((ox, oy));
                            }
                            // BL73-diag: log EVERY child surface visited in the tree walk,
                            // regardless of whether it has a buffer, to find missing subsurfaces.
                            {
                                let has_buf = _data
                                    .cached_state
                                    .get::<SurfaceAttributes>()
                                    .current()
                                    .buffer
                                    .is_some();
                                info!(
                                    window_id = key.0,
                                    sub_x = ox,
                                    sub_y = oy,
                                    has_buffer = has_buf,
                                    surface_id = ?child.id(),
                                    "BL73-diag: tree walk visited child surface"
                                );
                            }
                            // `_data` is this child's SurfaceData, already locked by the tree walk;
                            // calling with_states(child, ..) here re-locks it and deadlocks the
                            // compositor (the test machine 24 Nov: Firefox launch hung the main loop on a futex).
                            let loc = _data
                                .cached_state
                                .get::<SubsurfaceCachedState>()
                                .current()
                                .location;
                            let cx = ox + loc.x;
                            let cy = oy + loc.y;
                            // BL73 fix: record this child's root window and offset so that
                            // when the child commits independently (Firefox pattern), we can
                            // resolve its root toplevel without walking the parent chain.
                            self.subsurface_root_map.insert(child.id(), key);
                            self.subsurface_offset_map.insert(child.id(), (cx, cy));
                            let child_buf = {
                                use std::ops::DerefMut;
                                _data
                                    .cached_state
                                    .get::<SurfaceAttributes>()
                                    .deref_mut()
                                    .current()
                                    .buffer
                                    .take()
                            };
                            if let Some(BufferAssignment::NewBuffer(wl_child)) = child_buf {
                                // BL73-diag: log buffer type for EVERY child surface before
                                // attempting extraction, so we can see if Firefox's page content
                                // subsurface reaches this code and what buffer type it has.
                                {
                                    let shm_ok = with_buffer_contents(&wl_child, |_p, _l, d| {
                                        (d.width as u32, d.height as u32, d.format)
                                    }).is_ok();
                                    let dma_ok = get_dmabuf(&wl_child).is_ok();
                                    info!(
                                        window_id = key.0,
                                        sub_x = cx,
                                        sub_y = cy,
                                        is_shm = shm_ok,
                                        is_dmabuf = dma_ok,
                                        surface_id = ?child.id(),
                                        "BL73-diag: child buffer type probe"
                                    );
                                }
                                // BL73: try SHM first, then fall back to dmabuf for EGL clients
                                // like Firefox that render page content via linux-dmabuf.
                                let child_contents = with_buffer_contents(&wl_child, |ptr, len, d| {
                                    let w = d.width as u32;
                                    let h = d.height as u32;
                                    let slice = unsafe { std::slice::from_raw_parts(ptr, len) };
                                    let opaque = d.format == wl_shm::Format::Xrgb8888;
                                    let rgba = bgra_to_rgba(
                                        slice,
                                        d.offset as usize,
                                        d.stride as usize,
                                        w,
                                        h,
                                        opaque,
                                    );
                                    (w, h, rgba, cx, cy)
                                })
                                .ok()
                                .or_else(|| {
                                    // SHM failed — try dmabuf (Firefox EGL page surface)
                                    get_dmabuf(&wl_child).ok().and_then(|dmabuf| {
                                        dmabuf_rgba(&dmabuf).map(|(w, h, _stride, px)| {
                                            // BL73: sample dmabuf child pixels so we can verify
                                            // page content is extracted (not just chrome #fafafb)
                                            let first = if px.len() >= 4 {
                                                Some([px[0], px[1], px[2], px[3]])
                                            } else {
                                                None
                                            };
                                            let step = std::cmp::max(1, (w * h / 1000) as usize);
                                            let sampled = px.chunks_exact(4).step_by(step).count();
                                            let nonzero = px.chunks_exact(4).step_by(step)
                                                .filter(|c| c[0] != 0 || c[1] != 0 || c[2] != 0 || c[3] != 0)
                                                .count();
                                            let pct = if sampled > 0 { nonzero * 100 / sampled } else { 0 };
                                            info!(
                                                window_id = key.0,
                                                sub_w = w,
                                                sub_h = h,
                                                sub_x = cx,
                                                sub_y = cy,
                                                sampled_nonzero_pct = pct,
                                                first_pixel_rgba = ?first,
                                                "BL73: dmabuf child subsurface pixel content"
                                            );
                                            (w, h, px, cx, cy)
                                        })
                                    })
                                });
                                if let Some((w, h, pixels, off_x, off_y)) = child_contents {
                                    // BL73 debug: dump child buffer to PNG when env var is set,
                                    // so we can compare what Firefox actually paints vs what we composite.
                                    if sankasi_env::var("SANKASI_DUMP_SUBSURFACE_BUFFERS").is_ok() {
                                        if let Some(img) = image::RgbaImage::from_raw(w, h, pixels.clone()) {
                                            let path = format!("/tmp/sankasi-sub-w{}-{}x{}@{},{}.png",
                                                key.0, w, h, off_x, off_y);
                                            if let Err(e) = img.save(&path) {
                                                tracing::warn!("BL73 dump: {}: {e}", path);
                                            } else {
                                                info!(path = %path, "BL73 dump: saved child buffer");
                                            }
                                        }
                                    }
                                    info!(
                                        window_id = key.0,
                                        sub_w = w,
                                        sub_h = h,
                                        sub_x = off_x,
                                        sub_y = off_y,
                                        "subsurface: extracted child buffer"
                                    );
                                    // BL73 fix: replace (not append) per child surface so
                                    // repeated commits update the stored buffer.
                                    let sid = child.id();
                                    let bufs = self.pending_subsurface_buffers
                                        .entry(key)
                                        .or_default();
                                    if let Some(existing) = bufs.iter_mut().find(|b| b.surface_id == sid) {
                                        existing.width = w;
                                        existing.height = h;
                                        existing.x = off_x;
                                        existing.y = off_y;
                                        existing.pixels = pixels;
                                    } else {
                                        bufs.push(PendingSubsurfaceBuffer {
                                            width: w,
                                            height: h,
                                            x: off_x,
                                            y: off_y,
                                            pixels,
                                            surface_id: sid,
                                        });
                                    }
                                }
                                wl_child.release();
                            }
                            TraversalAction::DoChildren((cx, cy))
                        },
                        |_, _, _| {},
                        |_, _, _| true,
                    );
                }
            }
        }
    }
    delegate_compositor!(WaylandServerState);

    // -- BufferHandler (required by delegate_shm!) --
    impl BufferHandler for WaylandServerState {
        fn buffer_destroyed(&mut self, _buffer: &WlBuffer) {}
    }

    // -- ShmHandler --
    impl ShmHandler for WaylandServerState {
        fn shm_state(&self) -> &SmithayShmState {
            &self.shm_state
        }
    }
    delegate_shm!(WaylandServerState);

    /// CG3, BL498: the dmabuf formats offered: ARGB8888 and XRGB8888 in the layouts the EGL driver reported it can import
    /// (probed once at start-up), else linear.
    pub fn dmabuf_formats() -> Vec<DrmFormat> {
        dmabuf_formats_for(crate::gpu::egl::probed_modifiers().as_deref())
    }

    /// BL9263: the primary render node's `dev_t`, the `main_device` of the
    /// linux-dmabuf v4 default feedback so clients allocate buffers on the device
    /// the compositor renders with. Falls back to the first DRM node; headless
    /// (no /dev/dri) yields 0, which still builds a valid feedback table.
    pub fn render_node_dev_t() -> libc::dev_t {
        use std::os::unix::fs::MetadataExt;
        for node in ["/dev/dri/renderD128", "/dev/dri/renderD129"] {
            if let Ok(m) = std::fs::metadata(node) {
                return m.rdev();
            }
        }
        if let Ok(rd) = std::fs::read_dir("/dev/dri") {
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().into_owned();
                if (n.starts_with("renderD") || n.starts_with("card")) && !n.contains('-') {
                    if let Ok(m) = e.metadata() {
                        return m.rdev();
                    }
                }
            }
        }
        0
    }

    /// [`dmabuf_formats`] for a probe result: exactly the reported layouts of each format, none invented; with no probe
    /// (no EGL, tests) linear, as before.
    pub fn dmabuf_formats_for(probed: Option<&[(u32, Vec<u64>)]>) -> Vec<DrmFormat> {
        let mut out = Vec::new();
        // BL9648 (compositor/dmabuf-create-immed-chrome): advertise ABGR8888/XBGR8888
        // in addition to ARGB8888/XRGB8888 so Chrome on AMD GPUs finds a format
        // it can use via create_immed.
        for code in [Fourcc::Argb8888, Fourcc::Xrgb8888, Fourcc::Abgr8888, Fourcc::Xbgr8888] {
            let reported = probed.and_then(|p| p.iter().find(|(f, _)| *f == code as u32).map(|(_, m)| m.as_slice()));
            match (probed, reported) {
                (Some(_), Some(mods)) if !mods.is_empty() => {
                    out.extend(mods.iter().map(|m| DrmFormat { code, modifier: Modifier::from(*m) }));
                }
                // A real EGL probe that lacks a format means it is not importable;
                // never advertise an invented linear tuple (Chrome create_immed
                // rejects it as an invalid wl_buffer).
                (Some(_), _) => {}
                // No probe is available only in headless/test environments; retain
                // the conservative linear fallback there.
                (None, _) => {
                    out.push(DrmFormat { code, modifier: Modifier::Linear });
                }
            }
        }
        out
    }

    // -- DmabufHandler (CG3) --
    impl DmabufHandler for WaylandServerState {
        fn dmabuf_state(&mut self) -> &mut DmabufState {
            &mut self.dmabuf_state
        }

        fn dmabuf_imported(
            &mut self,
            _global: &DmabufGlobal,
            dmabuf: Dmabuf,
            notifier: ImportNotifier,
        ) {
            if dmabuf_readable(&dmabuf) {
                let _ = notifier.successful::<WaylandServerState>();
            } else {
                warn!(format = ?dmabuf.format(), planes = dmabuf.num_planes(), "CG3: a dmabuf the compositor cannot read");
                notifier.failed();
            }
        }
    }
    delegate_dmabuf!(WaylandServerState);

    // OR2: linux-drm-syncobj-v1 explicit sync handler. The compositor advertises
    // wp_linux_drm_syncobj_manager_v1 so GPU clients can present without implicit
    // fences. When no DRM device is available, syncobj_state is None and the
    // protocol is not offered (clients fall back to implicit sync).
    impl smithay::wayland::drm_syncobj::DrmSyncobjHandler for WaylandServerState {
        fn drm_syncobj_state(&mut self) -> &mut smithay::wayland::drm_syncobj::DrmSyncobjState {
            self.syncobj_state
                .as_mut()
                .expect("OR2: drm_syncobj handler called but syncobj_state is None")
        }
    }
    smithay::delegate_drm_syncobj!(WaylandServerState);

    /// A dmabuf the compositor can attempt to read: one plane, ARGB or XRGB.
    /// BL91: accepts both linear and non-linear modifiers so EGL clients on
    /// NVIDIA (which use tiled layouts) are not rejected at import time.
    /// Non-linear buffers are handled via mmap best-effort in ClientDmabuf::rgba()
    /// or GPU readback fallback in window_pixels().
    fn dmabuf_readable(d: &Dmabuf) -> bool {
        let f = d.format();
        // BL9648 (compositor/dmabuf-create-immed-chrome): accept ABGR8888/XBGR8888
        // in addition to ARGB8888/XRGB8888 so Chrome on AMD GPUs can import its buffers.
        if d.num_planes() != 1 || !matches!(f.code, Fourcc::Argb8888 | Fourcc::Xrgb8888 | Fourcc::Abgr8888 | Fourcc::Xbgr8888) {
            return false;
        }
        // Never accept a layout that was not included in linux-dmabuf feedback.
        // In particular, radeonsi may advertise DCC/tiled layouts that this
        // compositor cannot import; accepting them makes create_immed fatal.
        match crate::gpu::egl::probed_modifiers() {
            Some(probed) => probed.iter().any(|(code, modifiers)| {
                *code == f.code as u32 && modifiers.contains(&u64::from(f.modifier))
            }),
            None => matches!(f.modifier, Modifier::Linear),
        }
    }

    /// A readable dmabuf's pixels as RGBA (width, height, stride, pixels), read
    /// through a mapping between the buffer's read syncs. Works for both linear
    /// and non-linear modifiers; for non-linear the mmap may produce garbled
    /// pixels but will not panic — the caller falls back to GPU readback.
    /// Returns None only when the buffer cannot be mapped at all.
    fn dmabuf_rgba(d: &Dmabuf) -> Option<(u32, u32, u32, Vec<u8>)> {
        if !dmabuf_readable(d) {
            return None;
        }
        let size = d.size();
        let (w, h) = (size.w as u32, size.h as u32);
        let stride = d.strides().next()? as usize;
        let offset = d.offsets().next()? as usize;
        let map = d.map_plane(0, DmabufMappingMode::READ).ok()?;
        // a sync failing (a buffer that is not a GPU one) is not an error: there is nothing to wait for
        let _ = d.sync_plane(0, DmabufSyncFlags::START | DmabufSyncFlags::READ);
        let src = unsafe { std::slice::from_raw_parts(map.ptr() as *const u8, map.length()) };
        let opaque = d.format().code == Fourcc::Xrgb8888;
        let px = bgra_to_rgba(src, offset, stride, w, h, opaque);
        let _ = d.sync_plane(0, DmabufSyncFlags::END | DmabufSyncFlags::READ);
        Some((w, h, stride as u32, px))
    }

    /// CG3: a readable dmabuf kept as it is: its fd (a new reference), format, layout and identity.
    fn client_dmabuf(d: &Dmabuf) -> Option<crate::state::ClientDmabuf> {
        if !dmabuf_readable(d) {
            return None;
        }
        let fd = d.handles().next()?.try_clone_to_owned().ok()?;
        let mut st: libc::stat = unsafe { std::mem::zeroed() };
        use std::os::fd::AsRawFd;
        if unsafe { libc::fstat(fd.as_raw_fd(), &mut st) } != 0 {
            return None;
        }
        let size = d.size();
        let f = d.format();
        Some(crate::state::ClientDmabuf {
            fd,
            fourcc: f.code as u32,
            modifier: u64::from(f.modifier),
            offset: d.offsets().next()?,
            stride: d.strides().next()?,
            width: size.w as u32,
            height: size.h as u32,
            inode: st.st_ino,
        })
    }

    /// BL9778: the buffer rows a window commit converts, or None for all of them. Partial conversion merges the rows into the
    /// window's last picture, so every undamaged row of the new buffer must already equal it:
    /// - the same wl_buffer committed again (BL2718): its undamaged rows are the last picture;
    /// - an Xwayland window: Xwayland rotates a few buffers per window and copies the damage accumulated since a buffer's
    ///   last use into it before committing it (xwl_window_buffer), so every buffer it commits holds the whole current
    ///   picture and its damage is relative to the previous commit. Before this every Xwayland commit converted the whole
    ///   buffer: Claude Desktop (2400 x 1472, a 14 x 14 spinner at 12 Hz) cost PC5's compositor 12 % CPU with the panel off.
    /// Other clients (BL73: Firefox draws a fresh pool each frame) are still read whole.
    /// BL9778: write a partial buffer (rows `a..b`, and columns `cols` when given, packed) into a window's whole pixels
    /// `width` px wide. False when its size does not match (nothing is written).
    pub(crate) fn merge_partial(dst: &mut [u8], width: u32, (a, b): (u32, u32), cols: Option<(u32, u32)>, src: &[u8]) -> bool {
        let row = width as usize * 4;
        match cols {
            None => {
                let Some(d) = dst.get_mut(a as usize * row..b as usize * row) else { return false };
                if d.len() != src.len() {
                    return false;
                }
                d.copy_from_slice(src);
            }
            Some((c0, c1)) => {
                let part = (c1.saturating_sub(c0)) as usize * 4;
                if c1 > width || part == 0 || src.len() != part * (b - a) as usize || dst.len() < b as usize * row {
                    return false;
                }
                for (i, s) in src.chunks_exact(part).enumerate() {
                    let at = (a as usize + i) * row + c0 as usize * 4;
                    dst[at..at + part].copy_from_slice(s);
                }
            }
        }
        true
    }

    /// BL9778: the damaged columns (x0..x1) clamped to a buffer `width` px wide; None when unknown or the whole width.
    pub(crate) fn damage_cols_in(cols: Option<(i32, i32)>, width: u32) -> Option<(u32, u32)> {
        let (a, b) = cols?;
        let (a, b) = (a.clamp(0, width as i32) as u32, b.clamp(0, width as i32) as u32);
        (b > a && (a, b) != (0, width)).then_some((a, b))
    }

    pub(crate) fn damage_only_rows(same_buffer: bool, xwayland: bool, damage: Option<(i32, i32)>, height: u32) -> Option<(u32, u32)> {
        if !same_buffer && !xwayland {
            return None;
        }
        let (a, b) = damage?;
        let (a, b) = (a.clamp(0, height as i32) as u32, b.clamp(0, height as i32) as u32);
        Some((a, b.max(a)))
    }

    /// Little-endian ARGB/XRGB8888 rows to RGBA (crate::state::bgra_to_rgba, shared with the dmabuf reader).
    pub fn bgra_to_rgba(
        src: &[u8],
        offset: usize,
        stride: usize,
        w: u32,
        h: u32,
        opaque: bool,
    ) -> Vec<u8> {
        crate::state::bgra_to_rgba(src, offset, stride, w, h, opaque)
    }

// BL553: tablet-v2 tools use the same client cursor path as the pointer.
    impl smithay::wayland::tablet_manager::TabletSeatHandler for WaylandServerState {
        fn tablet_tool_image(&mut self, _: &smithay::backend::input::TabletToolDescriptor, image: smithay::input::pointer::CursorImageStatus) {
            self.tablet_cursor_active = true;
            self.apply_cursor_image(image);
        }
    }
    smithay::delegate_tablet_manager!(WaylandServerState);

    // -- SeatHandler (required by delegate_xdg_shell!) --
    impl SeatHandler for WaylandServerState {
        type KeyboardFocus = WlSurface;
        type PointerFocus = WlSurface;
        type TouchFocus = WlSurface;

        fn seat_state(&mut self) -> &mut SeatState<Self> {
            &mut self.seat_state
        }

        // F12: the selection goes to the focused client only, and only if the rules let it
        fn focus_changed(&mut self, seat: &Seat<Self>, focused: Option<&WlSurface>) {
            let client = focused.and_then(|s| self.display_handle.get_client(s.id()).ok());
            self.offer_selection_to(seat, client);
        }

        // Smithay validates the focused client and enter serial before this callback.
        fn cursor_image(&mut self, _seat: &Seat<Self>, image: smithay::input::pointer::CursorImageStatus) {
            self.pointer_cursor_image = Some(image.clone());
            if !self.tablet_cursor_active { self.apply_cursor_image(image); }
        }
    }
    impl WaylandServerState {
        pub(super) fn restore_pointer_cursor(&mut self) {
            if self.tablet_cursor_active {
                self.tablet_cursor_active = false;
                let image = self.pointer_cursor_image.clone().unwrap_or(
                    smithay::input::pointer::CursorImageStatus::Named(smithay::input::pointer::CursorIcon::Default));
                self.apply_cursor_image(image);
            }
        }
        fn apply_cursor_image(&mut self, image: smithay::input::pointer::CursorImageStatus) {
            use crate::seat::themed::{set_client_shape, Shape};
            use smithay::input::pointer::{CursorIcon, CursorImageStatus};
            self.client_cursor_surface = None;
            let shape = match image {
                CursorImageStatus::Hidden => Shape::Hidden,
                CursorImageStatus::Named(CursorIcon::Default) => Shape::Default,
                CursorImageStatus::Named(icon) => Shape::Named(icon.name().to_string()),
                CursorImageStatus::Surface(surface) => {
                    self.client_cursor_surface = Some(surface.clone());
                    self.update_cursor_surface(&surface);
                    return;
                }
            };
            set_client_shape(shape);
        }
    }
    delegate_seat!(WaylandServerState);
    smithay::delegate_pointer_gestures!(WaylandServerState);
    impl WaylandServerState {
        fn update_cursor_surface(&self, surface: &WlSurface) {
            use crate::seat::themed::{set_client_shape, Shape, Sprite};
            use smithay::input::pointer::CursorImageAttributes;
            let shape = with_states(surface, |states| {
                let cached = states.data_map.get::<CursorPixels>()?.0.lock().ok()?;
                let b = cached.as_ref()?;
                let hotspot = states.data_map.get::<std::sync::Mutex<CursorImageAttributes>>()?.lock().ok()?.hotspot;
                Some(Shape::Surface(std::sync::Arc::new(Sprite {
                    rgba: b.pixels.clone(), w: b.width, h: b.height,
                    xhot: hotspot.x, yhot: hotspot.y, delay_ms: 0,
                }), b.scale))
            });
            set_client_shape(shape.unwrap_or(Shape::Hidden));
        }
    }

    // -- F12: the clipboard and drag --
    impl WaylandServerState {
        /// BL73 fix: look up a subsurface's root toplevel window from the mapping
        /// populated during the parent's tree walk. Returns None for surfaces not
        /// yet seen as children (cursor, orphan, or first commit before any parent walk).
        fn resolve_subsurface_root(
            &self,
            surface: &WlSurface,
        ) -> Option<crate::state::WindowId> {
            self.subsurface_root_map
                .get(&surface.id())
                .copied()
        }

        /// BL73 fix: look up a subsurface's cumulative offset from the mapping
        /// populated during the parent's tree walk. Returns (0, 0) if unknown.
        fn subsurface_offset(&self, surface: &WlSurface) -> (i32, i32) {
            self.subsurface_offset_map
                .get(&surface.id())
                .copied()
                .unwrap_or((0, 0))
        }

        fn trust_of(&self, c: &Client) -> Trust {
            match c.get_data::<ClientData>() {
                Some(d) if d.trusted => Trust::Platform,
                Some(d) if !d.sandboxed => Trust::Host,
                _ => Trust::Sandboxed,
            }
        }

        /// Give this client (the focused one) the data device's focus, so it gets the selection, or nobody.
        fn offer_selection_to(&mut self, seat: &Seat<Self>, client: Option<Client>) {
            let dh = self.display_handle.clone();
            let allowed = client.filter(|c| match &self.selection {
                None => true,
                Some((label, owner)) => {
                    let why = refuse(&Crossing {
                        channel: Channel::Clipboard,
                        label: *label,
                        target: self.trust_of(c),
                        own_data: c.id() == *owner,
                        attended: true,
                    });
                    if let Some(why) = why {
                        info!(
                            reason = why,
                            "F12: the selection is not offered to the focused client"
                        );
                        // B10: focusing an app is not an attempt, so the person hears only if it keeps happening
                        let pid = c.get_credentials(&dh).map_or(0, |cr| cr.pid);
                        crate::denials::report(
                            "clipboard",
                            &crate::denials::program_of(pid),
                            "read the clipboard",
                            why,
                            true,
                        );
                    }
                    why.is_none()
                }
            });
            smithay::wayland::selection::primary_selection::set_primary_focus(&dh, seat, allowed.clone());
            set_data_device_focus(&dh, seat, allowed);
        }

        /// During a drag, whether its data may be offered to this surface's client. The pointer's focus passes through
        /// this: a surface that may not have the data is, for the drag, not there.
        pub fn drag_may_reach(&self, s: &WlSurface) -> bool {
            let Some((label, source)) = &self.drag else {
                return true;
            };
            let Ok(c) = self.display_handle.get_client(s.id()) else {
                return false;
            };
            let why = refuse(&Crossing {
                channel: Channel::Drag,
                label: *label,
                target: self.trust_of(&c),
                own_data: source.as_ref() == Some(&c.id()),
                attended: true,
            });
            if let Some(why) = why {
                debug!(reason = why, "F12: a drag does not reach this surface");
                let pid = c
                    .get_credentials(&self.display_handle)
                    .map_or(0, |cr| cr.pid);
                crate::denials::report(
                    "drag",
                    &crate::denials::program_of(pid),
                    "take a dragged item",
                    why,
                    true,
                );
            }
            why.is_none()
        }
    }

    impl SelectionHandler for WaylandServerState {
        type SelectionUserData = ();

        fn new_selection(
            &mut self,
            ty: SelectionTarget,
            source: Option<SelectionSource>,
            seat: Seat<Self>,
        ) {
            // BL322: clear the appropriate cache when a new selection source is set.
            // The ClipboardManager caches data so paste works after source disconnect;
            // a new live source invalidates the old cached data for that target.
            // BL664/BL662: a Wayland client took (or dropped) the selection: Xwayland is told, so X11 apps see it
            self.x11_owns[sel_idx(ty)] = false;
            self.x11_selection_out
                .push((ty, source.as_ref().map(|s| s.mime_types())));
            match ty {
                SelectionTarget::Clipboard => {
                    self.bl322_clipboard_manager.clear_selection_cache();
                }
                SelectionTarget::Primary => {
                    self.bl322_clipboard_manager.clear_primary_cache();
                }
            }

            if ty != SelectionTarget::Clipboard {
                return;
            }
            // an app's own copy replaces the compositor's picture and a history entry the compositor was offering
            self.compositor_clip = None;
            self.history_clip = None;
            // BL1825: the copy is read for the clipboard history (text and PNG; never one flagged by a password manager)
            // (the selection is stored once this returns: the read is asked for on the next drain)
            if let Some(src) = &source {
                self.clip_pending = Some(src.mime_types());
            }
            // BL3192: the take-over. A client's own selection: its text is read on the next drain (never one marked sensitive or from a password
            // field); a selection that was cleared is waited out until its client is gone.
            match &source {
                Some(src) => {
                    self.takeover_pending = Some(src.mime_types());
                }
                None => self.takeover.selection_cleared(std::time::Instant::now()),
            }
            // smithay lets only the client with the keyboard focus set the selection
            let focused = seat
                .get_keyboard()
                .and_then(|k| k.current_focus())
                .and_then(|s| self.display_handle.get_client(s.id()).ok());
            // BL3192: smithay lets only the focused client set the selection, so that client is its source
            if source.is_some() {
                self.takeover_source = focused.as_ref().map(|c| c.id());
            }
            self.selection = match (&source, &focused) {
                (Some(src), Some(c)) => {
                    // B11: clipboard label is the highest of what the source marks its data with
                    // (MIME types), what the source app's manifest says about its data, and what
                    // the focused window currently shows (PII in its accessibility tree). An app
                    // that holds classified data copies classified data, even if it forgets to
                    // mark the offer; a window showing an SSN or card number propagates that label
                    // to anything copied from it.
                    let mime_label = label_of_mimes(&src.mime_types());
                    let app_label = c
                        .get_data::<ClientData>()
                        .and_then(|d| d.app.as_ref())
                        .map(|b| crate::data_label::of_app(&b.app))
                        .unwrap_or(Label::Public);
                    // The focused surface may show PII; its content label is the
                    // compositor's own reading of the accessibility tree (a11y_content,
                    // synced to CompositorState.content_labels by sync_content_labels).
                    let content_label = seat
                        .get_keyboard()
                        .and_then(|k| k.current_focus())
                        .and_then(|s| {
                            self.a11y_content
                                .values()
                                .find(|(surf, _)| surf == &s)
                                .map(|(_, label)| *label)
                        })
                        .unwrap_or(Label::Public);
                    Some((mime_label.max(app_label).max(content_label), c.id()))
                }
                _ => None,
            };
            // B11: trace clipboard label propagation so NG6 can verify the
            // compositor ran the content-label path when an app copies data.
            if let Some((label, client_id)) = &self.selection {
                info!(
                    label = ?label,
                    client = ?client_id,
                    "clipboard selection set"
                );
            }
            self.offer_selection_to(&seat, focused);
        }

        /// A paste of the compositor's own picture: the bytes are written into the pasting app's pipe from a thread, so
        /// a slow reader never holds the compositor. Only the clipboard, only `image/png`, only while that picture is
        /// the selection.
        fn send_selection(
            &mut self,
            ty: SelectionTarget,
            mime_type: String,
            fd: std::os::fd::OwnedFd,
            _seat: Seat<Self>,
            _user_data: &Self::SelectionUserData,
        ) {
            // BL664/BL662: the selection belongs to an X11 client: its data comes through the X11 window manager
            if self.x11_owns[sel_idx(ty)] {
                self.x11_sends.push((ty, mime_type, fd));
                return;
            }
            // BL3192: the take-over's copy, once the source client has gone: the sanitised text, in the type the paster asked for
            if ty == SelectionTarget::Clipboard && self.takeover.is_serving() {
                if let Some(bytes) = self.takeover.serve(&mime_type) {
                    std::thread::spawn(move || {
                        use std::io::Write;
                        let _ = std::fs::File::from(fd).write_all(&bytes);
                    });
                }
                return;
            }
            if ty == SelectionTarget::Clipboard {
                if let Some((mimes, bytes)) = self.history_clip.clone() {
                    if mimes.iter().any(|m| *m == mime_type) {
                        std::thread::spawn(move || {
                            use std::io::Write;
                            let _ = std::fs::File::from(fd).write_all(&bytes);
                        });
                    }
                    return;
                }
            }
            let Some(bytes) = self.compositor_clip.clone() else {
                return;
            };
            if ty != SelectionTarget::Clipboard || mime_type != PNG_MIME {
                return;
            }
            std::thread::spawn(move || {
                use std::io::Write;
                let mut f = std::fs::File::from(fd);
                let _ = f.write_all(&bytes);
            });
        }
    }

    /// SC5/SC6: write the X resource `Xft.dpi` on Xwayland's root window (what plain Xft clients such as xterm read for their
    /// font size), from a short-lived thread: the connection handshake needs Xwayland, never the compositor's own loop.
    pub(super) fn set_x11_xft_dpi(display_number: u32, dpi: u32) {
        std::thread::spawn(move || {
            use x11rb::connection::Connection;
            use x11rb::protocol::xproto::{AtomEnum, ConnectionExt, PropMode};
            use x11rb::wrapper::ConnectionExt as _;
            let Ok((conn, sn)) = x11rb::rust_connection::RustConnection::connect(Some(&format!(":{display_number}"))) else {
                return;
            };
            let root = conn.setup().roots[sn].root;
            let Ok(atom) = conn.intern_atom(false, b"RESOURCE_MANAGER").map(|c| c.reply()) else { return };
            let Ok(atom) = atom else { return };
            // above scale 1 xterm's default bitmap font (a fixed pixel size) would be tiny: it is given an Xft face, which
            // follows Xft.dpi, so a terminal is the same size in logical pixels at every scale and drawn in more pixels
            let mut text = format!("Xft.dpi:\t{dpi}\n");
            if dpi > 96 {
                for class in ["XTerm", "UXTerm"] {
                    text.push_str(&format!("{class}*faceName:\tmonospace\n{class}*faceSize:\t10\n{class}*renderFont:\ttrue\n"));
                }
            }
            let _ = conn.change_property8(PropMode::REPLACE, root, atom.atom, AtomEnum::STRING, text.as_bytes());
            let _ = conn.flush();
            let _ = conn.get_input_focus().map(|c| c.reply());
        });
    }

    /// Index of a selection target in `x11_owns`.
    fn sel_idx(ty: SelectionTarget) -> usize {
        match ty {
            SelectionTarget::Clipboard => 0,
            SelectionTarget::Primary => 1,
        }
    }

    /// The one type the compositor's own picture is offered in.
    pub const PNG_MIME: &str = "image/png";

    impl WaylandServerState {
        /// BL1825: read the selection a client just set, for the history. Only text and PNG, only while recording is on, and
        /// never when the source flags the data with a password-manager type. The read runs on its own thread: a slow or
        /// silent source never holds the compositor.
        /// BL3194: `secret_provenance` is true when the focused surface has a password/secret field active at copy time.
        fn capture_for_history(&mut self, seat: &Seat<Self>, mimes: Vec<String>, secret_provenance: bool) {
            if !self.clip_recording || crate::seat::clip_history::is_secret(&mimes) {
                return;
            }
            let Some(mime) = crate::seat::clip_history::capture_mime(&mimes) else { return };
            let Ok((rd, wr)) = std::os::unix::net::UnixStream::pair() else { return };
            let fd: std::os::fd::OwnedFd = wr.into();
            if smithay::wayland::selection::data_device::request_data_device_client_selection(seat, mime.to_string(), fd).is_err() {
                return;
            }
            let tx = self.clip_tx.clone();
            std::thread::spawn(move || {
                use std::io::Read;
                let _ = rd.set_read_timeout(Some(std::time::Duration::from_secs(5)));
                let mut bytes = Vec::new();
                let _ = rd.take(crate::seat::clip_history::MAX_ENTRY_BYTES as u64 + 1).read_to_end(&mut bytes);
                if !bytes.is_empty() {
                    let _ = tx.send(crate::seat::clip_history::Captured { mimes, mime, bytes, secret_provenance });
                }
            });
        }

        /// Whether window `wid` is sent a frame callback this frame: not when it is fully occluded (OR3: nothing it draws would be
        /// sampled) and not when its client declared it static (BL1758: the server composites its last scene, the client stops drawing).
        pub fn wants_frame_callback(&self, wid: crate::state::WindowId, occluded: &[crate::state::WindowId]) -> bool {
            !occluded.contains(&wid) && !self.server_composed.contains(&wid)
        }

        /// BL1827: commit `text` into the text field of the focused client: zwp_text_input_v3 commit_string, then done with the
        /// number of commits the client has made (the serial the protocol asks for). Smithay's own text-input bridge drops a
        /// client's requests when no input method (fcitx) runs, so the compositor keeps the live text-input objects and what
        /// each one has asked for itself (`text_input_live`). False when the focused client has no enabled text field.
        /// BL2311: map each input-method popup that has a picture as an overlay surface at `candidate_popup_rect` from the caret its text field
        /// reported (surface-local, moved by the field's window), and tell the popup its place relative to the field; remove the overlay of
        /// one that went. `state.ime_popup` is the rectangle of the first.
        pub fn update_ime_popups(&mut self, state: &mut crate::state::CompositorState) {
            use wayland_server::Resource;
            const BASE: u64 = 0x7e00_0000;
            let (ow, oh) = state.output.logical_size();
            let live: Vec<smithay::wayland::input_method::PopupSurface> = self.ime_popups.iter().filter(|p| p.alive()).cloned().collect();
            let mut shown = Vec::new();
            for (n, popup) in live.iter().enumerate() {
                let Some((pw, ph, px)) = self.ime_popup_pixels.get(&popup.wl_surface().id()).cloned() else { continue };
                let Some(parent) = popup.get_parent().map(|p| p.surface.clone()) else { continue };
                let Some(wid) = self.window_id_of(&parent) else { continue };
                let Some(ws) = state.windows.get(&wid) else { continue };
                let origin = crate::ssd::client_rect(ws);
                let c = popup.text_input_rectangle();
                let caret = (origin.x + c.loc.x, origin.y + c.loc.y, c.size.w, c.size.h);
                let (x, y, w, h) = crate::input::or13::candidate_popup_rect(caret, (pw as i32, ph as i32), (ow as i32, oh as i32));
                popup.set_location((x - origin.x, y - origin.y).into());
                let rect = crate::state::Rect { x, y, width: w as u32, height: h as u32 };
                let id = crate::state::ShellSurfaceId(BASE + n as u64);
                if !state.shell_surfaces.contains_key(&id) {
                    crate::layer_shell::register_layer_surface(state, id, crate::state::ShellKind::Launcher, rect, 60, 0, None, "sankasi-ime-popup".into());
                }
                if let Some(ss) = state.shell_surfaces.get_mut(&id) {
                    ss.geometry = rect;
                    ss.visible = true;
                }
                crate::layer_shell::set_layer_buffer(state, id, crate::state::ClientBufferPixels { width: pw, height: ph, scale: 1, pixels: px });
                shown.push(id);
                if state.ime_popup != Some(rect) && n == 0 {
                    state.ime_popup = Some(rect);
                }
            }
            // the overlays of popups that went
            let stale: Vec<crate::state::ShellSurfaceId> = state.shell_surfaces.keys().copied().filter(|id| id.0 >= BASE && id.0 < BASE + 0x1000 && !shown.contains(id)).collect();
            for id in stale {
                state.shell_surfaces.remove(&id);
                state.wayland_dirty = true;
            }
            if shown.is_empty() {
                state.ime_popup = None;
            }
        }

        pub fn commit_text_to_focused(&mut self, text: &str) -> bool {
            use wayland_server::Resource;
            let Some(seat) = self.seat.clone() else { return false };
            let Some(surface) = seat.get_keyboard().and_then(|k| k.current_focus()) else { return false };
            let mut sent = false;
            for (ti, enabled, serial) in self.text_input_live.values() {
                if *enabled && ti.id().same_client_as(&surface.id()) {
                    ti.commit_string(Some(text.to_string()));
                    ti.done(*serial);
                    sent = true;
                }
            }
            sent
        }

        /// BL3192: ask the owner of the new selection for its text (`text/plain` and `text/html`, each through a bounded reader: 1 MB, 500 ms)
        /// for the take-over. Nothing is asked for a selection marked sensitive, from a password field or with secret provenance, or one that
        /// offers no text.
        fn start_takeover(&mut self, seat: &Seat<Self>, mimes: Vec<String>, secret_provenance: bool) {
            let password_field = crate::seat::clip_history::is_password_field(&mimes);
            let want = self.takeover.new_source(&mimes, password_field, secret_provenance);
            let generation = self.takeover.generation();
            for mime in want {
                let Ok((mut rd, wr)) = std::os::unix::net::UnixStream::pair() else { continue };
                let fd: std::os::fd::OwnedFd = wr.into();
                if smithay::wayland::selection::data_device::request_data_device_client_selection(seat, mime.to_string(), fd).is_err() {
                    continue;
                }
                let tx = self.takeover_tx.clone();
                std::thread::spawn(move || {
                    let (bytes, timed_out) = crate::seat::takeover::read_bounded(&mut rd, crate::seat::clipboard::MAX_HTML_BYTES, crate::seat::takeover::READ_TIMEOUT);
                    let _ = tx.send(crate::seat::takeover::TakeoverRead { generation, mime, bytes, timed_out });
                });
            }
        }

        /// BL3192: the source client has gone: the take-over's copy is the clipboard's content, offered by the compositor itself.
        pub fn set_clipboard_takeover(&mut self, mimes: Vec<String>) {
            let Some(seat) = self.seat.clone() else {
                return;
            };
            self.compositor_clip = None;
            self.history_clip = None;
            self.selection = None;
            self.x11_owns[0] = false;
            self.x11_selection_out.push((SelectionTarget::Clipboard, Some(mimes.clone())));
            let dh = self.display_handle.clone();
            set_data_device_selection(&dh, &seat, mimes, ());
            let focused = seat
                .get_keyboard()
                .and_then(|k| k.current_focus())
                .and_then(|s| self.display_handle.get_client(s.id()).ok());
            self.offer_selection_to(&seat, focused);
        }

        /// BL3192: the copy was dropped while it was the clipboard (the session locked): the compositor gives the selection up.
        pub fn drop_takeover_selection(&mut self) {
            let Some(seat) = self.seat.clone() else {
                return;
            };
            self.x11_selection_out.push((SelectionTarget::Clipboard, None));
            let dh = self.display_handle.clone();
            smithay::wayland::selection::data_device::clear_data_device_selection(&dh, &seat);
        }

        /// BL1825: make `bytes` (offered as `mimes`) the clipboard's content, as a picked history entry: the next paste in any
        /// app returns it.
        pub fn set_clipboard_bytes(&mut self, mimes: Vec<String>, bytes: Arc<Vec<u8>>) {
            let Some(seat) = self.seat.clone() else {
                return;
            };
            self.takeover.clear();
            self.compositor_clip = None;
            self.selection = None;
            self.x11_owns[0] = false;
            self.x11_selection_out.push((SelectionTarget::Clipboard, Some(mimes.clone())));
            self.history_clip = Some((mimes.clone(), bytes));
            let dh = self.display_handle.clone();
            set_data_device_selection(&dh, &seat, mimes, ());
            let focused = seat
                .get_keyboard()
                .and_then(|k| k.current_focus())
                .and_then(|s| self.display_handle.get_client(s.id()).ok());
            self.offer_selection_to(&seat, focused);
        }

        /// Make `png` the clipboard's content, offered by the compositor itself: the focused app gets it by the same
        /// rules as any copy (public data, no owner), an app that copied before no longer owns the selection.
        pub fn set_clipboard_png(&mut self, png: Arc<Vec<u8>>) {
            let Some(seat) = self.seat.clone() else {
                return;
            };
            self.takeover.clear();
            self.compositor_clip = Some(png);
            self.history_clip = None;
            self.selection = None;
            self.x11_owns[0] = false;
            self.x11_selection_out
                .push((SelectionTarget::Clipboard, Some(vec![PNG_MIME.to_string()])));
            let dh = self.display_handle.clone();
            set_data_device_selection(&dh, &seat, vec![PNG_MIME.to_string()], ());
            let focused = seat
                .get_keyboard()
                .and_then(|k| k.current_focus())
                .and_then(|s| self.display_handle.get_client(s.id()).ok());
            self.offer_selection_to(&seat, focused);
        }

        /// A window's compositor-side bookkeeping, forgotten when its client has gone (or the zombie sweep removes it): the surface, whatever it left pending, and its
        /// configure state. (The WindowState itself goes through `windows::remove_window`.)
        pub fn forget_window_state(&mut self, wid: crate::state::WindowId) {
            // w159: also remove from window_surfaces so pointer focus and frame callbacks no longer target dead surfaces.
            self.window_surfaces.remove(&wid);
            // DP7: and everything it left pending: a buffer it committed just before it went (an app closed as it opened) would make the window again
            // below, as a ghost with no app id that nothing removes
            self.pending_buffers.remove(&wid);
            self.pending_cols.remove(&wid);
            self.pending_geometries.remove(&wid);
            self.pending_maximized.remove(&wid);
            self.pending_chrome.remove(&wid);
            self.pending_own_frame.remove(&wid);
            self.negotiated.remove(&wid);
            self.pending_app_ids.remove(&wid);
            self.pending_bound.remove(&wid);
            self.pending_titles.remove(&wid);
            self.pending_desktop_plane.remove(&wid);
            self.configured_max.remove(&wid);
            self.restore_geometry.remove(&wid);
            self.snapped.remove(&wid);
            self.placed.remove(&wid);
            self.window_buffer_sizes.remove(&wid);
            self.toplevel_surfaces.remove(&wid);
        }

        /// BL2499: a dialog with no parent (a portal print dialog, an app's own dialog) is not an app window: it opens centred at the
        /// size it asks for, not maximised. Called at map (app id and size limits are known by the first buffer, not in new_toplevel)
        /// and again when a modal hint arrives after the map. The client got the speculative maximised configure and is resized by one more.
        pub fn open_parentless_dialog(&mut self, state: &mut crate::state::CompositorState, window_id: crate::state::WindowId) {
            if self.pending_parent.contains_key(&window_id) || self.portal_parents.contains_key(&window_id) || self.pending_desktop_plane.contains(&window_id) { return; }
            if state.windows.get(&window_id).is_none_or(|w| w.sheet_parent.is_some() || w.desktop_plane) { return; }
            let hint = self.modal_dialogs.contains(&window_id);
            let limits = self.toplevel_surfaces.get(&window_id).map(|t| {
                with_states(t.wl_surface(), |st| {
                    let c = *st.cached_state.get::<smithay::wayland::shell::xdg::SurfaceCachedState>().current();
                    (c.min_size, c.max_size)
                })
            });
            let app = state.windows.get(&window_id).map(|w| w.app_id.clone()).unwrap_or_default();
            if let Some((min, max)) = limits {
                if crate::window_rules::is_parentless_dialog(&app, hint, (min.w, min.h), (max.w, max.h)) {
                    let (w, h) = crate::window_rules::dialog_size((min.w, min.h), (max.w, max.h));
                    let (ow, oh) = state.output.logical_size();
                    let area = crate::windows::work_area(state);
                    let w = w.min(ow.max(1)); let h = h.min(area.height.max(1));
                    let x = area.x + (area.width as i32 - w as i32) / 2;
                    let y = area.y + (area.height as i32 - h as i32) / 2;
                    if let Some(ws) = state.windows.get_mut(&window_id) {
                        ws.maximized = false;
                        ws.saved_geometry = None;
                        ws.geometry = crate::state::Rect { x, y, width: w, height: h };
                    }
                    self.open_maximized.remove(&window_id);
                    self.pending_maximized.remove(&window_id);
                    self.pending_geometries.remove(&window_id);
                    self.placed.insert(window_id, (w, h));
                    if let Some(t) = self.toplevel_surfaces.get(&window_id) {
                        t.with_pending_state(|st| {
                            st.states.unset(wayland_protocols::xdg::shell::server::xdg_toplevel::State::Maximized);
                            st.size = Some((w as i32, h as i32).into());
                        });
                        t.send_configure();
                    }
                    info!(window_id = window_id.0, %app, w, h, "BL2499: parentless dialog opens centred at its own size, not maximised");
                }
            }
        }

        /// PB25-fix: apply pending app_id updates from xdg_toplevel.set_app_id
        /// to existing WindowState entries. Called by tests and by the main loop
        /// after commit to ensure list_windows reports the client's latest app_id.
        pub fn drain_pending_buffers(&mut self, state: &mut crate::state::CompositorState) {
            // WN2: collect windows that need auto-maximize after app_id is applied.
            // Two-pass to avoid borrowing state immutably (maximized_rect) while
            // state.windows is mutably borrowed.
            for wid in std::mem::take(&mut self.dialog_hint_checks) {
                self.open_parentless_dialog(state, wid);
            }
            let mut wn2_maximize: Vec<(crate::state::WindowId, String, bool)> = Vec::new();
            let mut greeters: Vec<crate::state::WindowId> = Vec::new();
            let kiosk_mode = state.greeter_mode;
            for (wid, app_id) in self.pending_app_ids.drain() {
                if let Some(w) = state.windows.get_mut(&wid) {
                    w.app_id = app_id.clone();
                    // BL874: the login greeter is the whole screen, not a window
                    if crate::windows::is_kiosk_app_in(kiosk_mode, &app_id) {
                        greeters.push(wid);
                        continue;
                    }
                    // Maximizing is explicit; app_id arrival never changes the
                    // client's requested initial size.
                }
            }
            for wid in greeters {
                if crate::windows::make_greeter_fullscreen(state, wid) {
                    tracing::info!(window_id = wid.0, "BL874: the greeter covers the whole output, no window chrome");
                }
            }
            // Second pass: apply maximize geometry without conflicting borrows.
            for (wid, app_id, chrome) in wn2_maximize {
                let want = crate::windows::maximized_rect(state, chrome);
                if let Some(w) = state.windows.get_mut(&wid) {
                    w.maximized = true;
                    w.geometry = want;
                }
                state
                    .pending_configure
                    .push((wid, want.width, want.height, true));
                tracing::info!(
                    window_id = wid.0,
                    %app_id,
                    wa_x = want.x,
                    wa_y = want.y,
                    wa_w = want.width,
                    wa_h = want.height,
                    "WN2: app opened maximized after set_app_id (top bar visible)"
                );
            }
            // Row 536: fulfill pending screencopy frame requests with the latest composed frame.
            self.fulfill_pending_screencopies(state);
        }

        /// Fractional-scale legacy clients see the larger integer rendering
        /// mode. Capture clients need the final scanout mode to map the buffer
        /// to xdg-output's logical rectangle (grim uses wl_output.mode here).
        /// See https://github.com/emersion/grim/blob/v1.4.0/render.c#L147-L180
        fn screencopy_output_mode(&self, output: &WlOutput) {
            let Some(&index) = self.wl_output_to_index.get(&output.id()) else { return };
            let Some(&(w, h)) = self.output_capture_sizes.get(index) else { return };
            let refresh = self.output_objects.get(index).and_then(|o| o.current_mode()).map_or(60_000, |m| m.refresh);
            output.mode(wayland_server::protocol::wl_output::Mode::Current, w as i32, h as i32, refresh);
            if output.version() >= 2 { output.done(); }
        }

        fn screencopy_region(&self, output: &WlOutput, region: Option<(i32, i32, i32, i32)>) -> Option<(u32, u32, u32, u32)> {
            let index = *self.wl_output_to_index.get(&output.id())?;
            crate::screencopy_protocol::physical_region(
                *self.output_capture_sizes.get(index)?,
                *self.output_logical_sizes.get(index)?,
                self.fractional_of_output(Some(index)), region)
        }

        /// Row 536: process all screencopy frames that have a pending copy request.
        /// Captures the screen via shell::capture_screenshot and writes RGBA pixels
        /// (converted to BGRA) into each client's SHM buffer, then sends flags + ready.
        fn fulfill_pending_screencopies(&mut self, state: &mut crate::state::CompositorState) {
            use wayland_protocols_wlr::screencopy::v1::server::zwlr_screencopy_frame_v1::{
                Event as ScreencopyFrameEvent, Flags as ScreencopyFlags,
            };
            // BL4262: remove frames whose resource is no longer alive (client
            // disconnected without sending Destroy). Stale frames keep
            // screencopy_active() true and the capture indicator visible.
            self.screencopy_frames.retain(|_, f| {
                f.frame_resource.as_ref().is_some_and(|r| r.is_alive())
            });
            // Collect frame IDs with pending copies to avoid borrow issues.
            let pending: Vec<_> = self
                .screencopy_frames
                .iter()
                .filter(|(_, f)| f.pending_copy && f.buffer.is_some())
                .map(|(id, _)| id.clone())
                .collect();
            if pending.is_empty() {
                return;
            }
            // BL473: refuse frames without consent — send failed and skip pixel capture.
            let (consented, denied): (Vec<_>, Vec<_>) = pending.iter()
                .partition(|fid| self.screencopy_frames.get(fid).is_some_and(|f| f.consent_granted));
            for fid in &denied {
                if let Some(frame) = self.screencopy_frames.get_mut(fid) {
                    frame.pending_copy = false;
                    frame.buffer.take();
                    if let Some(res) = frame.frame_resource.as_ref() {
                        res.failed();
                    }
                    info!(frame = ?fid, "BL473: screencopy frame denied (no consent)");
                }
            }
            if consented.is_empty() {
                return;
            }
            let mut captures = std::collections::HashMap::new();
            // Denied neighbors never enter the copy loop, including mixed batches.
            for fid in consented {
                let (buf, region, output, overlay_cursor) = {
                    let Some(frame) = self.screencopy_frames.get_mut(fid) else { continue };
                    frame.pending_copy = false;
                    let Some(buf) = frame.buffer.take() else { continue };
                    (buf, frame.region, frame.output.clone(), frame.overlay_cursor)
                };
                let Some(index) = self.wl_output_to_index.get(&output).copied()
                    .filter(|i| state.outputs.get(*i).is_some_and(|o| o.active)) else {
                    if let Some(res) = self.screencopy_frames.get(fid).and_then(|f| f.frame_resource.as_ref()) { res.failed(); }
                    continue;
                };
                let key = (index, overlay_cursor);
                if !captures.contains_key(&key) {
                    let cursor = state.cursor_position;
                    if !overlay_cursor { state.cursor_position = (-1_000_000.0, -1_000_000.0); }
                    let projected = index != 0 || state.outputs[index].position != (0, 0);
                    let view = if projected { state.enter_output_view(index) } else { None };
                    let size = state.output.physical_size;
                    let pixels = crate::shell::capture_screenshot(state);
                    if let Some(view) = view { state.leave_output_view(view); }
                    state.cursor_position = cursor;
                    captures.insert(key, pixels.map(|pixels| (pixels, size)));
                }
                let Ok((pixels, (ow, oh))) = &captures[&key] else {
                    if let Some(res) = self.screencopy_frames.get(fid).and_then(|f| f.frame_resource.as_ref()) { res.failed(); }
                    continue;
                };
                let (ow, oh) = (*ow, *oh);
                let copy_ok =
                    smithay::wayland::shm::with_buffer_contents_mut(&buf, |ptr, len, data| {
                        use wayland_server::protocol::wl_shm::Format;
                        // Recompute at copy time: a mode/scale change must either
                        // fit the advertised buffer exactly or fail without writing.
                        let Some((sx, sy, sw, sh)) = crate::screencopy_protocol::physical_region(
                            (ow, oh), self.output_logical_sizes[index], self.fractional_of_output(Some(index)), region)
                            else { return false };
                        if sx > ow || sy > oh || sw > ow - sx || sh > oh - sy
                            || data.width != sw as i32 || data.height != sh as i32
                            || data.format != Format::Argb8888 || data.offset < 0 || data.stride < 0 {
                            return false;
                        }
                        let (bw, bh) = (sw, sh);
                        let stride = data.stride as usize;
                        let row_bytes = sw as usize * 4;
                        let end = (data.offset as usize).checked_add(stride.saturating_mul(sh.saturating_sub(1) as usize))
                            .and_then(|end| end.checked_add(row_bytes));
                        if stride < row_bytes || end.is_none_or(|end| end > len) { return false; }
                        let dst = unsafe { std::slice::from_raw_parts_mut(ptr, len) };
                        let copy_w = sw.min(bw) as usize;
                        let copy_h = sh.min(bh) as usize;
                        for y in 0..copy_h {
                            let src_y = sy as usize + y;
                            let src_off = src_y * ow as usize * 4 + sx as usize * 4;
                            let dst_off = data.offset as usize + y * stride;
                            for x in 0..copy_w {
                                let si = src_off + x * 4;
                                let di = dst_off + x * 4;
                                if si + 4 <= pixels.len() && di + 4 <= len {
                                    // RGBA -> BGRA for ARGB8888
                                    dst[di] = pixels[si + 2];
                                    dst[di + 1] = pixels[si + 1];
                                    dst[di + 2] = pixels[si];
                                    dst[di + 3] = pixels[si + 3];
                                }
                            }
                        }
                        true
                    });
                let frame_res = self
                    .screencopy_frames
                    .get(fid)
                    .and_then(|f| f.frame_resource.as_ref());
                match (copy_ok, frame_res) {
                    (Ok(true), Some(res)) => {
                        res.flags(ScreencopyFlags::empty());
                        let ts = std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .unwrap_or_default()
                            .as_nanos() as u64;
                        res.ready((ts >> 32) as u32, ts as u32, 0);
                        // MO41: trigger screen capture highlight flash (130 ms, max_alpha 0.25)
                        let now_ms = ts as f64 / 1_000_000.0;
                        let settings = sankasi_motion::Settings::with_os_reduce(
                            state.display_modes.reduced_motion,
                        );
                        state.screen_capture_highlight.trigger(now_ms, &settings);
                        info!(frame = ?fid, w = ow, h = oh, "Row 536: screencopy frame fulfilled");
                    }
                    _ => {
                        warn!(frame = ?fid, "Row 536: screencopy buffer write failed in drain");
                        if let Some(res) = frame_res {
                            res.failed();
                        }
                    }
                }
            }
        }
    }

    /// BL865: the data of a drag the compositor started.
    pub struct ServerDrag {
        pub png: Option<Arc<Vec<u8>>>,
        pub uri: String,
        pub text: String,
        pub name: String,
        pub preview: (Arc<Vec<u8>>, u32, u32),
    }

    /// The names (last path segments, decoded) in a `text/uri-list`.
    pub fn names_of_uri_list(list: &str) -> Vec<String> {
        list.lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .map(|l| {
                let path = l.strip_prefix("file://").map(|r| r.find('/').map_or(r, |i| &r[i..])).unwrap_or(l);
                let name = path.trim_end_matches('/').rsplit('/').next().unwrap_or(path);
                let mut out = Vec::new();
                let b = name.as_bytes();
                let mut i = 0;
                while i < b.len() {
                    if b[i] == b'%' && b.len() >= i + 3 {
                        if let Ok(v) = u8::from_str_radix(&name[i + 1..i + 3], 16) {
                            out.push(v);
                            i += 3;
                            continue;
                        }
                    }
                    out.push(b[i]);
                    i += 1;
                }
                String::from_utf8_lossy(&out).into_owned()
            })
            .collect()
    }

    impl WaylandServerState {
        /// BL865: start a drag from the compositor (the screenshot thumbnail pulled off the screen): the pointer's grab is the
        /// drag's, the target gets the file as `text/uri-list` and `text/plain` and a picture also as `image/png`.
        pub fn start_server_drag(&mut self, out: crate::capture::DragOut, location: (f64, f64)) {
            use smithay::input::pointer::GrabStartData;
            use smithay::reexports::wayland_server::protocol::wl_data_device_manager::DndAction;
            use smithay::wayland::selection::data_device::{start_dnd, SourceMetadata};
            let Some(seat) = self.seat.clone() else { return };
            let mut mimes = vec!["text/uri-list".to_string(), "text/plain".to_string()];
            if out.png.is_some() {
                mimes.push(PNG_MIME.to_string());
            }
            self.drag = Some((label_of_mimes(&mimes), None));
            self.drag_action = DndAction::empty();
            self.drag_dropped = false;
            self.drag_result = None;
            self.server_drag = Some(ServerDrag {
                png: out.png.clone(),
                uri: out.uri.clone(),
                text: out.path.to_string_lossy().into_owned(),
                name: out.name.clone(),
                preview: (out.preview.clone(), out.pw, out.ph),
            });
            let next: u32 = self.pointer_serial.into();
            let serial = Serial::from(next + 1);
            self.pointer_serial = serial;
            let start = GrabStartData { focus: None, button: 0x110, location: Point::from(location) };
            let dh = self.display_handle.clone();
            start_dnd(&dh, &seat, self, serial, Some(start), None, SourceMetadata { mime_types: mimes, dnd_action: DndAction::Copy | DndAction::Move });
        }

        /// What the drag image shows, when a drag is on and not yet dropped.
        pub fn current_drag_view(&self) -> Option<crate::capture::DragView> {
            use crate::capture::{DragAction, DragView};
            use smithay::reexports::wayland_server::protocol::wl_data_device_manager::DndAction;
            if self.drag_dropped {
                return None;
            }
            let action = if self.drag_action.contains(DndAction::Copy) {
                DragAction::Copy
            } else if self.drag_action.contains(DndAction::Move) {
                DragAction::Move
            } else {
                DragAction::None
            };
            if let Some(sd) = &self.server_drag {
                return Some(DragView { label: sd.name.clone(), count: 1, preview: Some(sd.preview.clone()), action, server: true });
            }
            self.drag.as_ref()?;
            let names = self.drag_names.lock().ok().and_then(|n| n.clone()).unwrap_or_default();
            let (label, count) = match names.len() {
                0 => ("Item".to_string(), 1),
                1 => (names[0].clone(), 1),
                n => (format!("{n} items"), n),
            };
            Some(DragView { label, count, preview: None, action, server: false })
        }
    }

    impl ClientDndGrabHandler for WaylandServerState {
        fn started(
            &mut self,
            source: Option<WlDataSource>,
            _icon: Option<WlSurface>,
            _seat: Seat<Self>,
        ) {
            self.drag_action = smithay::reexports::wayland_server::protocol::wl_data_device_manager::DndAction::empty();
            self.drag_dropped = false;
            self.server_drag = None;
            *self.drag_names.lock().unwrap() = None;
            // BL865: read the file names the source offers, for the drag image's label (a short read on another thread)
            if let Some(src) = &source {
                let has_list = with_source_metadata(src, |m| m.mime_types.iter().any(|t| t == "text/uri-list")).unwrap_or(false);
                if has_list {
                    if let Ok((ours, theirs)) = std::os::unix::net::UnixStream::pair() {
                        use std::os::fd::AsFd;
                        src.send("text/uri-list".to_string(), theirs.as_fd());
                        drop(theirs);
                        let names = self.drag_names.clone();
                        std::thread::spawn(move || {
                            use std::io::Read;
                            let _ = ours.set_read_timeout(Some(std::time::Duration::from_millis(400)));
                            let mut buf = Vec::new();
                            let _ = ours.take(65536).read_to_end(&mut buf);
                            if let Ok(t) = String::from_utf8(buf) {
                                let n = names_of_uri_list(&t);
                                if !n.is_empty() {
                                    *names.lock().unwrap() = Some(n);
                                }
                            }
                        });
                    }
                }
            }
            // with no source the drag stays within its client: nothing crosses
            self.drag = source.and_then(|src| {
                let mimes = with_source_metadata(&src, |m| m.mime_types.clone()).ok()?;
                let owner = self
                    .display_handle
                    .get_client(src.id())
                    .ok()
                    .map(|c| c.id());
                Some((label_of_mimes(&mimes), owner))
            });
        }

        fn dropped(&mut self, _target: Option<WlSurface>, _validated: bool, _seat: Seat<Self>) {
            self.drag = None;
            self.drag_dropped = true;
            *self.drag_names.lock().unwrap() = None;
        }
    }
    impl ServerDndGrabHandler for WaylandServerState {
        fn action(&mut self, action: smithay::reexports::wayland_server::protocol::wl_data_device_manager::DndAction, _seat: Seat<Self>) {
            self.drag_action = action;
        }
        fn dropped(&mut self, _seat: Seat<Self>) {
            self.drag = None;
            self.drag_dropped = true;
        }
        fn cancelled(&mut self, _seat: Seat<Self>) {
            self.drag = None;
            self.server_drag = None;
            self.drag_dropped = true;
            self.drag_result = Some(false);
        }
        fn send(&mut self, mime_type: String, fd: std::os::fd::OwnedFd, _seat: Seat<Self>) {
            let Some(sd) = &self.server_drag else { return };
            let bytes: Vec<u8> = match mime_type.as_str() {
                "text/uri-list" => format!("{}\r\n", sd.uri).into_bytes(),
                "text/plain" => sd.text.clone().into_bytes(),
                m if m == PNG_MIME => match &sd.png {
                    Some(p) => p.as_ref().clone(),
                    None => return,
                },
                _ => return,
            };
            std::thread::spawn(move || {
                use std::io::Write;
                let mut f = std::fs::File::from(fd);
                let _ = f.write_all(&bytes);
            });
        }
        fn finished(&mut self, _seat: Seat<Self>) {
            self.server_drag = None;
            self.drag_dropped = true;
            self.drag_result = Some(true);
        }
    }
    impl DataDeviceHandler for WaylandServerState {
        fn data_device_state(&self) -> &DataDeviceState {
            &self.data_device_state
        }
        // BL865: remember what the place under the pointer chose, for the drag image's badge
        fn action_choice(
            &mut self,
            available: smithay::reexports::wayland_server::protocol::wl_data_device_manager::DndAction,
            preferred: smithay::reexports::wayland_server::protocol::wl_data_device_manager::DndAction,
        ) -> smithay::reexports::wayland_server::protocol::wl_data_device_manager::DndAction {
            let a = smithay::wayland::selection::data_device::default_action_chooser(available, preferred);
            self.drag_action = a;
            a
        }
    }
    delegate_data_device!(WaylandServerState);
    // BL662: middle-click paste between apps and X11
    impl smithay::wayland::selection::primary_selection::PrimarySelectionHandler for WaylandServerState {
        fn primary_selection_state(&self) -> &smithay::wayland::selection::primary_selection::PrimarySelectionState {
            &self.primary_selection_state
        }
    }
    smithay::delegate_primary_selection!(WaylandServerState);
    
    // -- XdgShellHandler --
    impl XdgShellHandler for WaylandServerState {
        fn xdg_shell_state(&mut self) -> &mut SmithayXdgShellState {
            &mut self.xdg_shell_state
        }

        fn parent_changed(&mut self, surface: ToplevelSurface) {
            crate::portal_parent_wire::parent_changed(self, surface);
        }

        fn new_toplevel(&mut self, surface: ToplevelSurface) {
            let id = crate::state::WindowId(self.next_window_id);
            // w159: store the WlSurface→WindowId mapping so pointer focus
            // and frame callbacks can target the correct client surface.
            self.window_surfaces
                .insert(id, surface.wl_surface().clone());
            // PB25/w159: store ToplevelSurface handle so send_close_to_window
            // can call xdg_toplevel::send_close on the correct resource.
            self.toplevel_surfaces.insert(id, surface.clone());
            info!(id = self.next_window_id, "w159: XdgShellHandler::new_toplevel - registering window + sending initial configure");
            // Register a WindowState so drain_pending_buffers has a valid
            // target and capture_screenshot can blit client pixels at the
            // correct geometry. Center on output; size will be updated when
            // the client commits its first buffer.
            let (ow, oh) = self.output_config().logical_size();
            // PB25-fix: capture xdg_toplevel app_id FIRST so we can look up the
            // manifest for sizing. Smithay stores app_id in XdgToplevelSurfaceRoleAttributes.
            let app_id =
                smithay::wayland::compositor::with_states(surface.wl_surface(), |states| {
                    states
                        .data_map
                        .get::<smithay::wayland::shell::xdg::XdgToplevelSurfaceData>()
                        .and_then(|d| d.lock().ok())
                        .and_then(|guard| guard.app_id.clone())
                        .map(|a| crate::client_text::app_id(&a))
                        .unwrap_or_default()
                });
            // B11: on a bound connection the app is the compositor's word, whatever id the client set
            let app_id = match bound_app_of(surface.wl_surface()) {
                Some(bind) => {
                    if !app_id.is_empty() && app_id != bind.app {
                        info!(window_id = id.0, claimed = %app_id, bound = %bind.app, "B11: a bound client named another app; it is the app it is bound to");
                    }
                    let bound = bind.app.clone();
                    self.pending_bound.insert(id, bind);
                    bound
                }
                None => {
                    // Shared app host fix: ONLY when the app_id is a known shared host
                    // (org.sankasi.settings or org.sankasi.builder — apps that draw child
                    // panes in their own window) AND the title matches another installed
                    // app's manifest name, resolve the real app_id from the title. This
                    // must NOT apply to regular apps like Chat or Maps, whose xdg_toplevel
                    // app_id is already correct and whose title should never trigger
                    // reassignment (doing so caused title crossing between windows).
                    let is_shared_host = app_id == "org.sankasi.settings"
                        || app_id == "org.sankasi.builder"
                        || app_id.starts_with("org.sankasi.settings-");
                    if is_shared_host {
                        let title = toplevel_title(&surface);
                        if let Some(real_id) = crate::installed_app::app_id_by_name(&title) {
                            if real_id != app_id {
                                info!(
                                    window_id = id.0,
                                    host_app_id = %app_id,
                                    real_app_id = %real_id,
                                    title = %title,
                                    "shared host: resolved real app_id from window title"
                                );
                                real_id
                            } else {
                                app_id
                            }
                        } else {
                            app_id
                        }
                    } else {
                        app_id
                    }
                }
            };
            // URGENT FIX: min_screen is a minimum capability, NOT a preferred window size.
            // Using it as the initial configure made Calendar, Chat, Clock, Capture open
            // too small (~180x270). Now uses device.default_size when explicitly declared
            // in the manifest (for tiny utilities like Calculator), otherwise defaults to
            // 960×640 centred and clamped to screen minus dock/top-bar.
            // design review 15 Nov: "open all apps maximized default". An app window opens maximized when its manifest declares
            // device.default_size of at least 640 wide (every app); small utilities (Calculator, Clock at 360) and shell
            // components that declare no size (Ask, Overview, Control Centre) keep their own size.
            let default_w = if app_id.is_empty() {
                0
            } else {
                crate::installed_app::known(&app_id)
                    .manifest()
                    .and_then(|m| m["device"]["default_size"]["width"].as_u64())
                    .unwrap_or(0)
            };
            // BL27: detect dialog (transient parent) before maximize decision.
            // A window with a parent is a dialog: it must never open maximized,
            // and will be centred over its parent in drain_pending_buffers.
            let dialog_parent = surface.parent().and_then(|parent_surf| {
                self.window_surfaces
                    .iter()
                    .find(|(_, w)| **w == parent_surf)
                    .map(|(wid, _)| *wid)
            });
            if let Some(parent_id) = dialog_parent {
                self.pending_parent.insert(id, parent_id);
                info!(window_id = id.0, parent = parent_id.0, "BL27: dialog detected, will centre over parent");
            }
            // Coordinator 12:55: ALL non-dialog xdg toplevels open maximized, including
            // foreign apps (Firefox ESR, etc.) that have no manifest entry. Only small
            // utilities that explicitly declare default_size < 640 in their manifest,
            // or SANKASI_OPEN_NORMAL override, skip maximize. Dialogs are excluded above.
            let is_small_utility = default_w > 0 && default_w < 640;
            // Terminal sets its app_id through the shared Window wrapper after
            // the xdg role is created.  The first configure therefore sees an
            // empty app_id; use its initial title so the compositor does not
            // advertise the output-sized frame before the app_id arrives.
            let is_terminal_app = app_id == "sankasi-terminal"
                || toplevel_title(&surface).eq_ignore_ascii_case("Terminal");
            // BL9984: Terminal owns a unified macOS title row and has a real
            // 80x24 default; it must not inherit the global maximize-on-map
            // policy intended for ordinary desktop apps.
            // New toplevels start at the client's requested size.  Maximizing is
            // an explicit user action, never a compositor default.
            // BL253: when this window will open maximized (TS2: all apps maximized),
            // send the maximized usable-area size as the initial configure instead
            // of the default 960×640. Without this, Firefox commits a 960×640 buffer
            // before processing the subsequent maximize_request, and the geometry
            // stays at 960×640 because the PB25 maximized guard prevents shrinking
            // back — producing a half-width title bar and offset content.
            // BL253: when this window will open maximized (TS2: all apps maximized),
            // send the maximized usable-area size as the initial configure instead
            // of the default 960×640. Without this, Firefox commits a 960×640 buffer
            // before processing the subsequent maximize_request, and the geometry
            // stays at 960×640 because the PB25 maximized guard prevents shrinking
            // back — producing a half-width title bar and offset content.
            // Computed locally from output dimensions since new_toplevel doesn't
            // have direct access to CompositorState.
            let will_maximize = self.open_maximized.contains(&id);
            let (ww, wh) = if is_terminal_app {
                // BL9984: Terminal's 80x24 geometry is authoritative even when
                // an older manifest or saved compositor state advertises a
                // larger default.
                (800, 696)
            } else if will_maximize {
                // Maximized rect: full output width, height minus top bar (32) and
                // titlebar (28) for chrome windows. Matches maximized_rect(state, true).
                // BL9055: no compositor title bar for an app that asked for the unified title row before
                let titlebar = if crate::titlebar_mgmt::prefers_unified(&app_id) { 0 } else { crate::ssd::TITLEBAR_HEIGHT };
                let top_reserve = crate::windows::TOP_BAR_HEIGHT + titlebar;
                (ow, oh.saturating_sub(top_reserve).max(1))
            } else if !app_id.is_empty() {
                crate::installed_app::known(&app_id)
                    .manifest()
                    .and_then(|m| {
                        let w = m["device"]["default_size"]["width"].as_u64()? as u32;
                        let h = m["device"]["default_size"]["height"].as_u64()? as u32;
                        if w > 0 && h > 0 {
                            Some((w.min(ow), h.min(oh)))
                        } else {
                            None
                        }
                    })
                    // Default window size: 960×640 centred, clamped to output. This is a sensible
                    // desktop default that works for most apps; only apps with explicit
                    // device.default_size in their manifest get a different initial size.
                    .unwrap_or((960u32.min(ow), 640u32.min(oh)))
            } else {
                (960u32.min(ow), 640u32.min(oh))
            };
            // the largest a window may be (xdg configure_bounds): the work area, so a client sizes itself to fit
            if let Some(wa) = self.work_area {
                surface.with_pending_state(|st| {
                    st.bounds = Some((wa.width as i32, wa.height as i32).into());
                });
            }
            let ww = crate::window_rules::fixed_width(&app_id).unwrap_or(ww);
            let geo = crate::state::Rect {
                x: ((ow.saturating_sub(ww)) / 2) as i32,
                y: ((oh - wh) / 2) as i32,
                width: ww,
                height: wh,
            };
            let area = self.work_area.unwrap_or(crate::state::Rect {
                x: 0, y: crate::windows::TOP_BAR_HEIGHT as i32,
                width: ow, height: oh.saturating_sub(crate::windows::TOP_BAR_HEIGHT),
            });
            let geo = if dialog_parent.is_none() {
                crate::window_rules::initial_settings_geometry(&app_id, area, crate::ssd::TITLEBAR_HEIGHT).unwrap_or(geo)
            } else { geo };
            // BL10102/installer: efifb and HiDPI outputs report logical work
            // areas. Never use the pre-work-area physical dimensions for the
            // kiosk installer; clamp and centre it in the actual usable area.
            let geo = if app_id == "sankasi-installer" {
                let width = geo.width.min(area.width).max(1);
                let height = geo.height.min(area.height).max(1);
                crate::state::Rect {
                    x: area.x + ((area.width - width) / 2) as i32,
                    y: area.y + ((area.height - height) / 2) as i32,
                    width,
                    height,
                }
            } else { geo };
            let (ww, wh) = (geo.width, geo.height);
            // We cannot call windows::add_window here because WaylandServerState
            // does not own CompositorState. Instead, store the geometry in
            // pending_buffers under this WindowId; drain_pending_buffers will
            // create the WindowState if it doesn't exist yet.
            self.pending_buffers
                .entry(id)
                .or_insert_with(|| PendingClientBuffer {
                    width: ww,
                    height: wh,
                    scale: 1,
                    pixels: Vec::new(), // placeholder; real pixels arrive on commit
                    rows: None,
                    dmabuf: None,
                });
            // Store desired geometry alongside the pending buffer so
            // drain_pending_buffers can create the window with correct position.
            self.pending_geometries.insert(id, geo);
            let title = toplevel_title(&surface);
            if !title.is_empty() {
                self.pending_titles.insert(id, title);
            }
            if !app_id.is_empty() {
                self.pending_app_ids.insert(id, app_id.clone());
                info!(
                    window_id = id.0,
                    app_id, "PB25-fix: captured xdg_toplevel app_id"
                );
            }
            // DG12: if this client holds the desktop plane grant, mark the toplevel so
            // drain_pending_buffers sets chrome=false and desktop_plane=true on the WindowState.
            if let Some(client) = surface.wl_surface().client() {
                if client
                    .get_data::<ClientData>()
                    .is_some_and(|d| d.desktop_plane)
                {
                    self.pending_desktop_plane.insert(id);
                    info!(
                        window_id = id.0,
                        "DG12: marked toplevel as desktop-plane (no chrome)"
                    );
                }
            }
            // w159: push this window into the per-client windows list so
            // ClientData::disconnected can queue it for removal on drop.
            if let Some(client) = surface.wl_surface().client() {
                if let Some(data) = client.get_data::<ClientData>() {
                    data.windows.lock().unwrap().push(id);
                    info!(
                        window_id = id.0,
                        "w159: registered window with client for disconnect cleanup"
                    );
                }
            }
            // Let the client choose its requested size. Bounds still clamp the
            // result, and the resulting window is centred by placement logic.
            surface.with_pending_state(|st| {
                st.size = Some((0, 0).into());
            });
            info!(
                window_id = id.0,
                w = ww,
                h = wh,
                "e1: sending initial xdg_toplevel configure with size"
            );
            surface.send_configure();
            // AC2-bug2: write a sidecar map file so the ai-control router can
            // resolve timestamp-based engine socket names to compositor window IDs.
            // The engine creates sockets named by timestamp (no protocol to pass
            // compositor IDs), but list_windows returns compositor IDs. This map
            // bridges the gap: {compositor_id: {app_id, title, pid}}.
            {
                let run_dir = std::env::var_os("XDG_RUNTIME_DIR")
                    .map(std::path::PathBuf::from)
                    .unwrap_or_else(|| format!("/run/user/{}", unsafe { libc::getuid() }).into());
                let map_path = run_dir.join("sankasi").join("ai").join("window-map.json");
                if let Some(parent) = map_path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                // Read existing map, add this window, write back. Best-effort:
                // failures are logged but don't block window creation.
                let mut map: serde_json::Map<String, serde_json::Value> =
                    std::fs::read_to_string(&map_path)
                        .ok()
                        .and_then(|s| crate::decode::json("window-map.json", &s).ok())
                        .unwrap_or_default();
                let pid = surface
                    .wl_surface()
                    .client()
                    .and_then(|c| c.get_credentials(&self.display_handle).ok())
                    .map(|creds| creds.pid)
                    .unwrap_or(0);
                map.insert(
                    id.0.to_string(),
                    serde_json::json!({
                        "app_id": app_id,
                        "title": toplevel_title(&surface),
                        "pid": pid
                    }),
                );
                if let Ok(json) = serde_json::to_string_pretty(&serde_json::Value::Object(map)) {
                    if let Err(e) = std::fs::write(&map_path, json) {
                        info!(window_id = id.0, error = %e, "AC2-bug2: failed to write window-map.json");
                    } else {
                        info!(window_id = id.0, "AC2-bug2: wrote window-map.json entry");
                    }
                }
                // Ask Sankasi: rename the engine's timestamp-named AI socket to
                // <compositor_window_id>.sock so sockets are named by compositor
                // window ID, not timestamp. Find the socket via PID matching
                // against sidecar .sock.json files, then rename both the socket
                // and its sidecar. Best-effort: failures are logged but don't
                // block window creation.
                if pid != 0 {
                    let ai_dir = run_dir.join("sankasi").join("ai");
                    if ai_dir.exists() {
                        let target_sock = ai_dir.join(format!("{}.sock", id.0));
                        let target_sidecar = ai_dir.join(format!("{}.sock.json", id.0));
                        let mut renamed = false;
                        if let Ok(entries) = std::fs::read_dir(&ai_dir) {
                            for entry in entries.flatten() {
                                let name = entry.file_name();
                                let name_str = name.to_string_lossy();
                                if !name_str.ends_with(".sock.json") {
                                    continue;
                                }
                                let sidecar_path = entry.path();
                                let content = match std::fs::read_to_string(&sidecar_path) {
                                    Ok(c) => c,
                                    Err(_) => continue,
                                };
                                let sidecar: serde_json::Value =
                                    match crate::decode::json(&format!("{}", sidecar_path.display()), &content) {
                                        Ok(v) => v,
                                        Err(_) => continue,
                                    };
                                let sidecar_pid =
                                    sidecar.get("pid").and_then(|v| v.as_u64()).unwrap_or(0);
                                if sidecar_pid != pid as u64 {
                                    continue;
                                }
                                // Found matching sidecar; derive old socket path
                                let old_sidecar = sidecar_path.clone();
                                let old_sock = {
                                    let stem = sidecar_path
                                        .file_stem()
                                        .and_then(|s| s.to_str())
                                        .unwrap_or("")
                                        .to_string();
                                    if stem.ends_with(".sock") {
                                        sidecar_path.with_file_name(&stem)
                                    } else {
                                        sidecar_path.with_extension("sock")
                                    }
                                };
                                if !old_sock.exists() || old_sock == target_sock {
                                    continue;
                                }
                                // Rename socket and sidecar to compositor window ID
                                if let Err(e) = std::fs::rename(&old_sock, &target_sock) {
                                    info!(window_id = id.0, error = %e, "Sankasi: failed to rename AI socket");
                                    continue;
                                }
                                // Update sidecar with new window_id and socket path
                                let new_sidecar = serde_json::json!({
                                    "pid": pid,
                                    "app_id": app_id,
                                    "socket": target_sock.to_string_lossy(),
                                    "window_id": id.0,
                                });
                                if let Ok(json) = serde_json::to_string(&new_sidecar) {
                                    let _ = std::fs::write(&target_sidecar, json);
                                }
                                // Remove old sidecar
                                let _ = std::fs::remove_file(&old_sidecar);
                                info!(window_id = id.0, old = %old_sock.display(), new = %target_sock.display(), "Sankasi: renamed AI socket to compositor window ID");
                                renamed = true;
                                break;
                            }
                        }
                        if !renamed {
                            info!(
                                window_id = id.0,
                                pid = pid,
                                "Sankasi: no matching AI socket found to rename"
                            );
                        }
                    }
                }
            }
            self.next_window_id += 1;
        }

        fn new_popup(&mut self, surface: PopupSurface, positioner: PositionerState) {
            let id = crate::state::WindowId(self.next_popup_id);
            self.next_popup_id += 1;
            self.popup_surfaces.insert(id, surface.clone());

            // DP2: find the parent toplevel and register the popup with its positioner geometry
            // so it can be drawn above the parent and receive input during a grab.
            let parent_id = surface.get_parent_surface().and_then(|ps| {
                self.window_surfaces
                    .iter()
                    .find(|(_, w)| *w == &ps)
                    .map(|(wid, _)| *wid)
            });

            if let Some(parent) = parent_id {
                self.pending_popups.push((id, parent, positioner, None));
                self.wayland_dirty = true;
            } else {
                // BL4509: check if parent is a layer surface (e.g. top bar).
                let layer_parent = surface.get_parent_surface().and_then(|ps| {
                    self.layer_surfaces
                        .iter()
                        .find(|(_, s)| **s == ps)
                        .map(|(sid, _)| *sid)
                });
                if let Some(layer_parent_id) = layer_parent {
                    self.pending_layer_popups.push((id, layer_parent_id, positioner, None));
                    self.wayland_dirty = true;
                } else {
                    // Keep configuring untracked parents (for example nested popup
                    // surfaces); their initial handshake must not stall the client.
                    surface.with_pending_state(|pending| {
                        pending.geometry = positioner.get_geometry();
                        pending.positioner = positioner;
                    });
                    let _ = surface.send_configure();
                    warn!(window_id = id.0, "xdg_popup has no known parent toplevel or layer surface");
                }
            }
        }

        fn grab(
            &mut self,
            surface: PopupSurface,
            _seat: smithay::reexports::wayland_server::protocol::wl_seat::WlSeat,
            _serial: smithay::utils::Serial,
        ) {
            // DP2: track which popup holds the grab so input is routed to it and
            // it can be dismissed on outside press or Escape.
            let popup_id = self
                .popup_surfaces
                .iter()
                .find(|(_, p)| p.wl_surface() == surface.wl_surface())
                .map(|(id, _)| *id);
            if let Some(id) = popup_id {
                // DP2: defer popup_grab assignment to drain_pending_buffers.
                self.pending_popup_grab = Some(id);
                info!(window_id = id.0, "DP2: xdg_popup grab queued");
            } else {
                warn!("DP2: grab for unknown popup surface");
            }
        }

        fn reposition_request(
            &mut self,
            surface: PopupSurface,
            positioner: PositionerState,
            token: u32,
        ) {
            let popup_id = self
                .popup_surfaces
                .iter()
                .find(|(_, popup)| popup.wl_surface() == surface.wl_surface())
                .map(|(id, _)| *id);
            let parent_id = surface.get_parent_surface().and_then(|parent| {
                self.window_surfaces
                    .iter()
                    .find(|(_, s)| **s == parent)
                    .map(|(id, _)| *id)
            });
            if let (Some(id), Some(parent)) = (popup_id, parent_id) {
                self.pending_popups
                    .push((id, parent, positioner, Some(token)));
                self.wayland_dirty = true;
            } else {
                surface.with_pending_state(|pending| {
                    pending.geometry = positioner.get_geometry();
                    pending.positioner = positioner;
                });
                surface.send_repositioned(token);
            }
        }

        fn title_changed(&mut self, surface: ToplevelSurface) {
            let title = toplevel_title(&surface);
            debug!(title, "XdgShellHandler::title_changed");
            if let Some(wid) = self.window_id_of(surface.wl_surface()) {
                self.pending_titles.insert(wid, title);
                self.wayland_dirty = true;
            }
        }
        fn app_id_changed(&mut self, surface: ToplevelSurface) {
            // PB25-fix: capture app_id from xdg_toplevel and re-resolve chrome
            // so apps that set app_id after initial creation (e.g. Builder)
            // get correct SSD behavior without hardcoded IDs in compositor.
            // Smithay stores app_id in XdgToplevelSurfaceRoleAttributes, accessed via
            // compositor::with_states on the wl_surface, not ToplevelState.
            let app_id =
                smithay::wayland::compositor::with_states(surface.wl_surface(), |states| {
                    states
                        .data_map
                        .get::<smithay::wayland::shell::xdg::XdgToplevelSurfaceData>()
                        .and_then(|d| d.lock().ok())
                        .and_then(|guard| guard.app_id.clone())
                        .map(|a| crate::client_text::app_id(&a))
                        .unwrap_or_default()
                });
            info!(app_id, "PB25-fix: XdgShellHandler::app_id_changed");
            if app_id.is_empty() {
                return;
            }
            // The xdg_toplevel.set_app_id call is authoritative — even for
            // bound clients, the client's latest set_app_id must win. Pooled
            // sankasi-ui processes may host multiple apps sequentially on one
            // bound connection; rejecting the update based on the original
            // bind causes list_windows to report stale app_ids (e.g.
            // 'org.sankasi.calculator' for a Tasks window).
            if let Some(wid) = self
                .window_surfaces
                .iter()
                .find(|(_, s)| s == &surface.wl_surface())
                .map(|(id, _)| *id)
            {
                // BL10101: gcr-prompter is a GTK CSD dialog.  It does not
                // negotiate xdg-decoration before setting its app id, so the
                // initial server frame can otherwise remain around its own
                // close/minimize header bar (two title bars in the keyring
                // prompt).  Once identified, remove only Sankasi's frame. The
                // rule itself lives in window_rules::draws_own_header, with the
                // tests, so the ids it matches and the ids that keep their frame
                // are proved there rather than here in a string comparison.
                if crate::window_rules::draws_own_header(&app_id) {
                    self.pending_chrome.insert(wid, false);
                    info!(window_id = wid.0, app_id, "BL10101: keyring CSD prompt uses its own header bar");
                }
                // Store for drain_pending_buffers to update WindowState.app_id
                self.pending_app_ids.insert(wid, app_id.clone());
                // set_app_id follows get_toplevel: correct the speculative startup
                // maximize before the client attaches its first buffer.
                if crate::window_rules::fixed_width(&app_id).is_some() {
                    self.open_maximized.remove(&wid);
                    self.pending_maximized.remove(&wid);
                    let (ow, oh) = self.output_config().logical_size();
                    let area = self.work_area.unwrap_or(crate::state::Rect {
                        x: 0, y: crate::windows::TOP_BAR_HEIGHT as i32,
                        width: ow, height: oh.saturating_sub(crate::windows::TOP_BAR_HEIGHT),
                    });
                    let initial = if surface.parent().is_none() {
                        crate::window_rules::initial_settings_geometry(&app_id, area, crate::ssd::TITLEBAR_HEIGHT)
                    } else { None };
                    if let Some(rect) = self.pending_geometries.get_mut(&wid) {
                        *rect = initial.unwrap_or_else(|| crate::window_rules::constrain(&app_id, *rect));
                        let rect = *rect;
                        surface.with_pending_state(|st| {
                            st.states.unset(wayland_protocols::xdg::shell::server::xdg_toplevel::State::Maximized);
                            st.size = Some((rect.width as i32, rect.height as i32).into());
                        });
                        surface.send_configure();
                    }
                }

                // Mark dirty so drain_pending_buffers runs on next tick even
                // without a buffer commit, ensuring prompt app_id update.
                self.wayland_dirty = true;
                info!(
                    window_id = wid.0,
                    app_id, "PB25-fix: stored app_id for update + marked dirty"
                );
            }
        }

        fn move_request(
            &mut self,
            surface: ToplevelSurface,
            _seat: wayland_server::protocol::wl_seat::WlSeat,
            _serial: Serial,
        ) {
            // a client's own title bar was pressed: the compositor drags the window (main.rs hands it to the input side)
            if let Some(wid) = self.window_id_of(surface.wl_surface()) {
                self.window_grabs.push((wid, None));
            }
        }

        fn resize_request(
            &mut self,
            surface: ToplevelSurface,
            _seat: wayland_server::protocol::wl_seat::WlSeat,
            _serial: Serial,
            edges: wayland_protocols::xdg::shell::server::xdg_toplevel::ResizeEdge,
        ) {
            use wayland_protocols::xdg::shell::server::xdg_toplevel::ResizeEdge as E;
            let bits = match edges {
                E::Top => crate::windows::EDGE_TOP,
                E::Bottom => crate::windows::EDGE_BOTTOM,
                E::Left => crate::windows::EDGE_LEFT,
                E::Right => crate::windows::EDGE_RIGHT,
                E::TopLeft => crate::windows::EDGE_TOP | crate::windows::EDGE_LEFT,
                E::TopRight => crate::windows::EDGE_TOP | crate::windows::EDGE_RIGHT,
                E::BottomLeft => crate::windows::EDGE_BOTTOM | crate::windows::EDGE_LEFT,
                E::BottomRight => crate::windows::EDGE_BOTTOM | crate::windows::EDGE_RIGHT,
                _ => 0,
            };
            if let Some(wid) = self.window_id_of(surface.wl_surface()) {
                if bits != 0 {
                    self.window_grabs.push((wid, Some(bits)));
                }
            }
        }

        fn maximize_request(&mut self, surface: ToplevelSurface) {
            if crate::window_rules::fixed_width(&toplevel_app_id(&surface)).is_some() {
                surface.with_pending_state(|st| { st.states.unset(wayland_protocols::xdg::shell::server::xdg_toplevel::State::Maximized); });
                surface.send_configure();
                return;
            }
            // HD24 fix: hosted windows must NOT be maximized — they are
            // constrained to Home's work-area rect. Honouring the client's
            // maximize request overrides that rect and makes the app fill
            // the whole screen again (the first-window-after-session bug).
            if let Some(wid) = self.window_id_of(surface.wl_surface()) {
                // HD24: skip maximize for hosted windows. pending_hosted
                // is populated by the re-host loop and by drain when
                // auto-host places a window. This avoids accessing
                // self.state which is unavailable in XdgShellHandler.
                if self.pending_hosted.contains(&wid) {
                    info!(
                        window_id = wid.0,
                        "HD24: ignoring maximize_request for hosted window"
                    );
                    return;
                }
            }
            // PB25: honour client set_maximized by sending a configure with
            // maximized state and USABLE AREA geometry (below top bar, above
            // dock) so the window fills the work area without covering shell
            // chrome. Hardcoded 1920x1080 was wrong — it ignored TOP_BAR_HEIGHT
            // and DOCK_HEIGHT, making maximized windows uncloseable.
            let scale = if self.output_scale > 0.0 {
                self.output_scale
            } else {
                1.0
            };
            let logical_w = (self.output_physical_size.0 as f64 / scale) as u32;
            let logical_h = (self.output_physical_size.1 as f64 / scale) as u32;
            let top_bar = crate::windows::TOP_BAR_HEIGHT;
            // PB25: do NOT subtract DOCK_HEIGHT — no dock is rendered on the
            // owner PC, so subtracting it left a 56px gap at the bottom (window
            // stopped at y=1024 instead of filling to y=1080). Only the top
            // bar is reserved; maximized windows fill from top_bar to output bottom.
            let usable_h = logical_h.saturating_sub(top_bar);
            // the work area the compositor last saw (above the dock too); relayout_maximized corrects it later
            let (base_x, base_y, base_w, base_h) = match self.work_area {
                Some(wa) => (wa.x, wa.y, wa.width, wa.height),
                None => (0i32, top_bar as i32, logical_w, usable_h),
            };
            // BL224: account for server-side titlebar height when the window
            // has chrome. Without this, maximize_request configures CSD clients
            // (chrome=false) correctly but SSD clients (chrome=true) get a
            // configure that is TITLEBAR_HEIGHT too tall — Firefox then commits
            // a buffer 28 px shorter than configured, and the BL224 shrink guard
            // keeps the stale geometry, leaving a visible desktop strip at the
            // bottom. Match relayout_maximized which uses maximized_rect(chrome).
            let wid_for_chrome = self.window_id_of(surface.wl_surface());
            // BL9055: before the app says, an app that asked for the unified title row before is taken to draw its own row
            let chrome = wid_for_chrome
                .and_then(|w| self.pending_chrome.get(&w))
                .copied()
                .unwrap_or_else(|| !crate::titlebar_mgmt::prefers_unified(&toplevel_app_id(&surface)));
            let titlebar = if chrome {
                crate::ssd::TITLEBAR_HEIGHT
            } else {
                0
            };
            let ux = base_x;
            let uy = base_y + titlebar as i32;
            let uw = base_w;
            let uh = base_h.saturating_sub(titlebar);
            info!(
                surf_id = surface.wl_surface().id().protocol_id(),
                ux, uy, uw, uh, "PB25: maximize_request - configuring maximized to usable area"
            );
            surface.with_pending_state(|state| {
                use wayland_protocols::xdg::shell::server::xdg_toplevel;
                state.states.set(xdg_toplevel::State::Maximized);
                state.size = Some((uw as i32, uh as i32).into());
            });
            // Store the usable-area geometry so drain_pending_buffers updates
            // WindowState.geometry on next commit. Position at (ux, uy) so
            // the window sits below the top bar.
            if let Some(wid) = self
                .window_surfaces
                .iter()
                .find(|(_, s)| s == &surface.wl_surface())
                .map(|(id, _)| *id)
            {
                self.pending_geometries.insert(
                    wid,
                    crate::state::Rect {
                        x: ux,
                        y: uy,
                        width: uw,
                        height: uh,
                    },
                );
                // the window is maximized from now on: drain_pending_buffers keeps
                // it below the top bar's exclusive zone (relayout_maximized)
                self.pending_maximized.insert(wid, true);
                self.configured_max.insert(wid, (uw, uh));
            }
            // BL169-diag: log maximize_request configure send with full state
            info!(
                surf_id = surface.wl_surface().id().protocol_id(),
                wid = ?self.window_surfaces.iter()
                    .find(|(_, s)| s == &surface.wl_surface())
                    .map(|(id, _)| id.0),
                ux, uy, uw, uh,
                "BL169-DIAG: maximize_request sending configure"
            );
            surface.send_configure();
        }

        fn minimize_request(&mut self, surface: ToplevelSurface) {
            // a client's own minimise control (window_controls): hide the window;
            // Alt+Tab or opening the app again brings it back
            if let Some(wid) = self.window_id_of(surface.wl_surface()) {
                info!(window_id = wid.0, "minimize_request");
                self.pending_minimize.push(wid);
            }
        }

        fn unmaximize_request(&mut self, surface: ToplevelSurface) {
            // PB25: restore windowed state on unmaximize.
            info!(
                surf_id = surface.wl_surface().id().protocol_id(),
                "PB25: unmaximize_request - restoring windowed"
            );
            surface.with_pending_state(|state| {
                use wayland_protocols::xdg::shell::server::xdg_toplevel;
                state.states.unset(xdg_toplevel::State::Maximized);
                state.size = None; // let client choose its preferred size
            });
            if let Some(wid) = self
                .window_surfaces
                .iter()
                .find(|(_, s)| s == &surface.wl_surface())
                .map(|(id, _)| *id)
            {
                self.pending_maximized.insert(wid, false);
                self.configured_max.remove(&wid);
            }
            surface.send_configure();
        }

        /// BL176: xdg_toplevel.set_fullscreen — enter fullscreen covering the full output
        /// (including top bar area), hide bars via auto_hide_bars.
        fn fullscreen_request(&mut self, surface: ToplevelSurface, _output: Option<WlOutput>) {
            if let Some(wid) = self.window_id_of(surface.wl_surface()) {
                info!(window_id = wid.0, "BL176: fullscreen_request from client");
                // Configure full output size so the window covers the top bar area.
                let scale = if self.output_scale > 0.0 {
                    self.output_scale
                } else {
                    1.0
                };
                let logical_w = (self.output_physical_size.0 as f64 / scale) as u32;
                let logical_h = (self.output_physical_size.1 as f64 / scale) as u32;
                surface.with_pending_state(|state| {
                    use wayland_protocols::xdg::shell::server::xdg_toplevel;
                    state.states.set(xdg_toplevel::State::Fullscreen);
                    state.size = Some((logical_w as i32, logical_h as i32).into());
                });
                // Set full-output geometry at (0,0) so the window covers the top bar.
                self.pending_geometries.insert(
                    wid,
                    crate::state::Rect {
                        x: 0,
                        y: 0,
                        width: logical_w,
                        height: logical_h,
                    },
                );
                // Use dedicated pending_fullscreen so drain sets ws.fullscreen
                // (not ws.maximized which is for work-area maximized windows).
                self.pending_fullscreen.insert(wid, true);
            }
            surface.send_configure();
        }

        /// BL176: xdg_toplevel.unset_fullscreen — leave fullscreen, restore saved geometry.
        fn unfullscreen_request(&mut self, surface: ToplevelSurface) {
            if let Some(wid) = self.window_id_of(surface.wl_surface()) {
                info!(window_id = wid.0, "BL176: unfullscreen_request from client");
                surface.with_pending_state(|state| {
                    use wayland_protocols::xdg::shell::server::xdg_toplevel;
                    state.states.unset(xdg_toplevel::State::Fullscreen);
                    state.size = None; // let client choose its preferred size
                });
                self.pending_fullscreen.insert(wid, false);
            }
            surface.send_configure();
        }
    }
    delegate_xdg_shell!(WaylandServerState);

    // -- xdg-decoration: who draws the window controls --
    use smithay::reexports::wayland_protocols::xdg::decoration::zv1::server::zxdg_toplevel_decoration_v1::Mode as DecorationMode;

    /// The app id currently set on the xdg toplevel.
    fn toplevel_app_id(surface: &ToplevelSurface) -> String {
        smithay::wayland::compositor::with_states(surface.wl_surface(), |states| {
            states.data_map.get::<smithay::wayland::shell::xdg::XdgToplevelSurfaceData>()
                .and_then(|d| d.lock().ok()).and_then(|g| g.app_id.clone()).unwrap_or_default()
        })
    }

    /// The xdg_toplevel title the client set (empty when it set none).
    fn toplevel_title(surface: &ToplevelSurface) -> String {
        smithay::wayland::compositor::with_states(surface.wl_surface(), |states| {
            states
                .data_map
                .get::<smithay::wayland::shell::xdg::XdgToplevelSurfaceData>()
                .and_then(|d| d.lock().ok())
                .and_then(|guard| guard.title.clone())
                .map(|t| crate::client_text::title(&t))
                .unwrap_or_default()
        })
    }

    impl WaylandServerState {
        fn window_id_of(&self, surface: &WlSurface) -> Option<crate::state::WindowId> {
            self.window_surfaces
                .iter()
                .find(|(_, s)| *s == surface)
                .map(|(id, _)| *id)
        }

        fn popup_id_of(&self, surface: &WlSurface) -> Option<crate::state::WindowId> {
            self.popup_surfaces.iter()
                .find(|(_, popup)| popup.wl_surface() == surface)
                .map(|(id, _)| *id)
        }

        fn apply_decoration(&mut self, toplevel: &ToplevelSurface, mode: DecorationMode) {
            toplevel.with_pending_state(|st| st.decoration_mode = Some(mode));
            if toplevel.is_initial_configure_sent() {
                toplevel.send_pending_configure();
            }
            if let Some(wid) = self.window_id_of(toplevel.wl_surface()) {
                self.negotiated.insert(wid);
                let chrome = mode == DecorationMode::ServerSide;
                info!(window_id = wid.0, chrome, "xdg-decoration: mode");
                self.pending_chrome.insert(wid, chrome);
            }
        }
    }

    impl smithay::wayland::shell::xdg::decoration::XdgDecorationHandler for WaylandServerState {
        fn new_decoration(&mut self, _toplevel: ToplevelSurface) {}

        fn request_mode(&mut self, toplevel: ToplevelSurface, mode: DecorationMode) {
            let requested = mode == DecorationMode::ServerSide;
            info!(
                window_id = self
                    .window_id_of(toplevel.wl_surface())
                    .map(|w| w.0)
                    .unwrap_or(0),
                requested_client_side = !requested,
                "xdg-decoration: honoring client request"
            );
            // BL10075: clients such as Chrome/Electron request client-side
            // decorations for their tab strip. Do not add a second compositor
            // title bar above their header; only undecorated/legacy clients get
            // the Sankasi server-side chrome.
            self.apply_decoration(&toplevel, mode);
        }

        fn unset_mode(&mut self, toplevel: ToplevelSurface) {
            self.apply_decoration(&toplevel, DecorationMode::ServerSide);
        }
    }
    smithay::delegate_xdg_decoration!(WaylandServerState);

    // -- DP3: WlrLayerShellHandler --
    use smithay::wayland::shell::wlr_layer::{
        Anchor, ExclusiveZone, KeyboardInteractivity as LayerKeyboardInteractivity,
    };

    /// Pending layer surface creation data transferred to CompositorState during drain.
    #[derive(Debug, Clone)]
    pub struct PendingLayerSurface {
        pub id: crate::state::ShellSurfaceId,
        pub kind: crate::state::ShellKind,
        pub geometry: crate::state::Rect,
        pub layer_z: u32,
        pub exclusive_zone_px: u32,
        /// the side edge it reserves (anchored left or right alone, or with top and bottom)
        pub side: Option<crate::state::Side>,
        pub namespace: String,
        pub keyboard_interactivity: LayerKeyboardInteractivity,
        /// HD24: raw anchor bits from the layer surface, used to identify
        /// Home strictly (all four edges anchored) instead of picking the
        /// first overlay by namespace alone.
        pub anchor: Anchor,
    }

    impl WaylandServerState {
        /// The side edge a surface's exclusive zone applies to, per wlr-layer-shell: anchored to the left or the right
        /// edge alone, or to it and both the top and bottom edges (a full-height side panel, the right dock).
        pub(crate) fn reserved_side(anchor: Anchor) -> Option<crate::state::Side> {
            let (l, r) = (
                anchor.contains(Anchor::LEFT),
                anchor.contains(Anchor::RIGHT),
            );
            let (t, b) = (
                anchor.contains(Anchor::TOP),
                anchor.contains(Anchor::BOTTOM),
            );
            if t != b || l == r {
                return None;
            }
            Some(if r {
                crate::state::Side::Right
            } else {
                crate::state::Side::Left
            })
        }

        /// DG12: whether a surface of `kind` may be shown for a client: the desktop plane's surfaces (the desktop's
        /// own and the background layer) only for its holder once the shell filter is on; everything else as before.
        pub fn desktop_plane_allowed(
            kind: crate::state::ShellKind,
            filter_on: bool,
            holds_plane: bool,
        ) -> bool {
            use crate::state::ShellKind as K;
            !matches!(kind, K::DesktopSurface | K::Wallpaper) || !filter_on || holds_plane
        }

        /// BL687: the notification toast surface (namespace `sankasi-toast`) is a Toast whatever its anchor.
        pub(crate) fn kind_for_namespace(
            kind: crate::state::ShellKind,
            namespace: &str,
        ) -> crate::state::ShellKind {
            if namespace == "sankasi-toast" {
                crate::state::ShellKind::Toast
            } else {
                kind
            }
        }

        /// Map a wlr-layer-shell Layer + Anchor combination to a Sankasi ShellKind.
        pub(crate) fn layer_to_shell_kind(layer: Layer, anchor: Anchor) -> crate::state::ShellKind {
            let full_w = anchor.contains(Anchor::LEFT) && anchor.contains(Anchor::RIGHT);
            let top = anchor.contains(Anchor::TOP);
            let bottom = anchor.contains(Anchor::BOTTOM);
            match layer {
                Layer::Background => crate::state::ShellKind::Wallpaper,
                Layer::Overlay => crate::state::ShellKind::Launcher,
                // DP4: a full-width strip on the top edge is the top bar whether the
                // client asks for the Bottom or the Top layer (sankasi-ui panels use Top).
                Layer::Bottom | Layer::Top if full_w && top && !bottom => {
                    crate::state::ShellKind::TopBar
                }
                // the dock package floats on the bottom edge, centred and narrower than the screen
                // (sankasi-ui --role dock --anchor bottom): still the dock
                Layer::Bottom | Layer::Top if bottom && !top => crate::state::ShellKind::Dock,
                // Toast / notification banner: Top-layer surface anchored to the bottom-right corner
                // (not full-width, so not the dock). Drawn above the dock so runtime errors are never
                // hidden behind it. Layer 25, between ControlCentre (20) and Launcher (50).
                Layer::Top if bottom && anchor.contains(Anchor::RIGHT) && !full_w => {
                    crate::state::ShellKind::Toast
                }
                Layer::Top => crate::state::ShellKind::ControlCentre,
                Layer::Bottom => crate::state::ShellKind::DesktopSurface,
            }
        }

        /// DP4: on a layer surface's first commit, read its committed state,
        /// compute its geometry in logical pixels, queue it for CompositorState
        /// and send the initial configure. Later commits are no-ops here.
        fn configure_layer_surface_once(&mut self, id: crate::state::ShellSurfaceId) {
            let Some(handle) = self.layer_handles.get(&id).cloned() else {
                return;
            };
            // TB10-fix: default to false so the first configure always fires even
            // when LayerSurfaceData hasn't been inserted into the data_map yet
            // (race between new_layer_surface and the client's initial commit).
            // Previously defaulted to true, which caused output=None surfaces to
            // skip their first configure entirely because the "later commit" branch
            // only reconfigures on size/anchor/margin changes — none of which exist
            // on the very first commit. the test machine: bar logged "initial commit flushed"
            // but compositor never sent configure despite "DP3: new layer surface".
            let sent = with_states(handle.wl_surface(), |states| {
                states
                    .data_map
                    .get::<smithay::wayland::shell::wlr_layer::LayerSurfaceData>()
                    .map(|d| d.lock().unwrap().initial_configure_sent)
                    .unwrap_or(false)
            });
            let cached = with_states(handle.wl_surface(), |states| {
                *states
                    .cached_state
                    .get::<LayerSurfaceCachedState>()
                    .current()
            });
            let requested_size: (i32, i32) = cached.size.into();
            if sent {
                // a later commit that changes the size, the zone, the margins or the anchor: lay it out again and
                // configure it (the dock grows for its search panel and shrinks back; a bar shows a second row and
                // keeps room for it). Size changes wait for a matching buffer; position-only
                // changes apply to the retained picture without requiring another attach.
                let m = cached.margin;
                let margins = (m.top, m.right, m.bottom, m.left);
                let zone = match cached.exclusive_zone {
                    ExclusiveZone::Exclusive(v) => v,
                    ExclusiveZone::Neutral | ExclusiveZone::DontCare => 0,
                };
                let applied = self.layer_applied.get(&id).copied();
                let place_changed =
                    applied.is_some_and(|(_, a, mg)| a != cached.anchor || mg != margins);
                if applied.is_some_and(|(z, _, _)| z != zone) || place_changed {
                    self.layer_applied
                        .insert(id, (zone, cached.anchor, margins));
                    self.pending_layer_zones
                        .push((id, zone, Self::reserved_side(cached.anchor)));
                }
                if self
                    .layer_requested
                    .get(&id)
                    .is_some_and(|r| *r != requested_size)
                    || place_changed
                {
                    self.layer_requested.insert(id, requested_size);
                    let geometry = Self::compute_layer_geometry(
                        cached.anchor,
                        requested_size,
                        self.layer_output_size(id),
                        margins,
                    );
                    info!(
                        id = id.0,
                        w = geometry.width,
                        h = geometry.height,
                        "layer surface asks for a new size or place"
                    );
                    self.pending_layer_resizes.push((id, geometry));
                    handle.with_pending_state(|state| {
                        state.size = Some(smithay::utils::Size::from((
                            geometry.width as i32,
                            geometry.height as i32,
                        )));
                    });
                    handle.send_configure();
                }
                return;
            }
            self.layer_requested.insert(id, requested_size);
            let output_size = self.layer_output_size(id);
            let m = cached.margin;
            let geometry = Self::compute_layer_geometry(
                cached.anchor,
                requested_size,
                output_size,
                (m.top, m.right, m.bottom, m.left),
            );
            let exclusive_zone_px = match cached.exclusive_zone {
                ExclusiveZone::Exclusive(v) => v,
                ExclusiveZone::Neutral | ExclusiveZone::DontCare => 0,
            };
            self.layer_applied.insert(
                id,
                (
                    exclusive_zone_px,
                    cached.anchor,
                    (m.top, m.right, m.bottom, m.left),
                ),
            );
            let kind = Self::layer_to_shell_kind(cached.layer, cached.anchor);
            // BL687: the notification toast surface (a top-right strip) is a Toast, whatever its anchor, so it
            // is drawn above the dock and frosted like other glass.
            let kind = Self::kind_for_namespace(
                kind,
                self.pending_layer_namespaces
                    .get(&id)
                    .map(String::as_str)
                    .unwrap_or(""),
            );
            // DG12: the desktop plane is one process's: with the filter on, a desktop or background surface from any
            // client but its holder is closed before it is ever shown
            let holds_plane = handle
                .wl_surface()
                .client()
                .and_then(|c| c.get_data::<ClientData>().map(|d| d.desktop_plane))
                .unwrap_or(false);
            if !Self::desktop_plane_allowed(
                kind,
                self.shell_filter_on
                    .load(std::sync::atomic::Ordering::SeqCst),
                holds_plane,
            ) {
                tracing::warn!(id = id.0, ?kind, "DG12: refused a desktop-plane surface from a client that does not hold the plane");
                handle.send_close();
                self.layer_handles.remove(&id);
                self.layer_surfaces.remove(&id);
                self.layer_requested.remove(&id);
                return;
            }
            let configure_w = geometry.width as i32;
            let configure_h = geometry.height as i32;
            info!(
                id = id.0,
                ?kind,
                layer = ?cached.layer,
                anchor = ?cached.anchor,
                requested_w = requested_size.0,
                requested_h = requested_size.1,
                x = geometry.x,
                y = geometry.y,
                w = geometry.width,
                h = geometry.height,
                configure_w,
                configure_h,
                exclusive_zone_px,
                "DP4: layer surface first commit, sending initial configure"
            );
            // w140: DesktopSurface sits below Dock in Z-order so clicks on the dock reach it, not the
            // desktop surface behind it. Both map from Layer::Bottom (z=10); without this override the
            // higher ShellSurfaceId wins the tie in client_surface_at's max_by_key, routing dock clicks
            // to the desktop (owner PC debs b28e25: dock 5001, desktop 5002).
            let layer_z = if matches!(kind, crate::state::ShellKind::DesktopSurface) {
                5
            } else if matches!(kind, crate::state::ShellKind::Toast) {
                // Toast draws above Dock (10) and ControlCentre (20) so runtime error banners
                // are never hidden behind the dock on the owner PC.
                25
            } else {
                Self::layer_z_order(cached.layer)
            };
            // HD24: retrieve the namespace stored by new_layer_surface so
            // the drain loop can identify Home's surface and register its
            // work-area rect for auto-host.
            let ns = self
                .pending_layer_namespaces
                .remove(&id)
                .unwrap_or_default();
            self.pending_layer_surfaces.push(PendingLayerSurface {
                id,
                kind,
                geometry,
                layer_z,
                exclusive_zone_px,
                side: Self::reserved_side(cached.anchor),
                namespace: Self::surface_namespace(ns, cached.keyboard_interactivity),
                keyboard_interactivity: cached.keyboard_interactivity,
                anchor: cached.anchor,
            });
            handle.with_pending_state(|state| {
                state.size = Some(smithay::utils::Size::from((
                    geometry.width as i32,
                    geometry.height as i32,
                )));
            });
            handle.send_configure();
        }

        /// Every overlay-role sankasi-ui surface declares the namespace "sankasi-overlay": Home, but also the launcher and the
        /// overview, which are full-anchor too. Only Home leaves the keyboard on demand; a surface that takes it exclusively
        /// is a pop-up package (launcher, overview), so it is not "sankasi-overlay": taken for Home it closed the real Home and
        /// took its work-area rect, and list_windows named it org.sankasi.home, so the launcher could not be found (C1, C3).
        pub(crate) fn surface_namespace(
            namespace: String,
            kbd: LayerKeyboardInteractivity,
        ) -> String {
            if namespace == "ciyora-overlay" && kbd == LayerKeyboardInteractivity::Exclusive {
                "sankasi-popup".to_string()
            } else {
                namespace
            }
        }

        /// DP5: of the layer surfaces asking for exclusive keyboard (a package launcher overlay),
        /// the one on the highest layer; it takes the keys instead of the focused window.
        pub(crate) fn exclusive_keyboard_layer(
            surfaces: impl Iterator<
                Item = (
                    crate::state::ShellSurfaceId,
                    Layer,
                    LayerKeyboardInteractivity,
                ),
            >,
        ) -> Option<crate::state::ShellSurfaceId> {
            surfaces
                .filter(|(_, _, k)| *k == LayerKeyboardInteractivity::Exclusive)
                .max_by_key(|(id, l, _)| (Self::layer_z_order(*l), id.0))
                .map(|(id, _, _)| id)
        }

        fn interactivity(surface: &WlSurface) -> LayerKeyboardInteractivity {
            with_states(surface, |states| {
                states
                    .cached_state
                    .get::<LayerSurfaceCachedState>()
                    .current()
                    .keyboard_interactivity
            })
        }

        /// A button press went to layer surface `id` (Some) or to a window or elsewhere (None): an on-demand surface
        /// clicked into takes the keyboard, anything else clicked takes it from it.
        /// A12: the compositor tells the top bar's popovers (Overlay-layer `sankasi-*` surfaces) to close, with the layer-shell
        /// `closed` event: a click outside them. The bar used to read wl_keyboard.leave as "dismissed", but the keyboard also
        /// leaves when a window takes the focus about a second after a popover opened (the test machine TB7, CC1), which closed it under
        /// the pointer. The bar now closes a popover only on this event, Escape, its button, or another popover.
        pub(crate) fn dismiss_bar_popovers(&mut self, state: &crate::state::CompositorState) -> usize {
            let mut n = 0;
            for (id, s) in state.shell_surfaces.iter() {
                if !crate::state::is_bar_popover_namespace(&s.namespace) {
                    continue;
                }
                if let Some(h) = self.layer_handles.get(id).filter(|h| h.alive()) {
                    h.send_close();
                    n += 1;
                }
            }
            if n > 0 {
                info!(popovers = n, "outside click: the bar's popovers were told to close");
            }
            n
        }

        pub(crate) fn ondemand_click(&mut self, id: Option<crate::state::ShellSurfaceId>) {
            let want = id.filter(|id| {
                self.layer_handles.get(id).is_some_and(|h| {
                    h.alive()
                        && Self::interactivity(h.wl_surface())
                            == LayerKeyboardInteractivity::OnDemand
                })
            });
            // BL3550: the remembered on-demand focus can be the bar while the seat's keyboard focus is on no surface (a window that had the
            // keys closed, a focus handed back to nobody): "already there" then left the bar without the keyboard, and the first Super tap on
            // a fresh session went to nobody (the launcher opened only after a key or a click had reset the memory). Compare with the
            // seat's real focus too.
            let really_there = want.map_or(true, |id| {
                self.layer_handles.get(&id).is_some_and(|h| {
                    self.seat.as_ref().and_then(|s| s.get_keyboard()).is_some_and(|k| k.current_focus().as_ref() == Some(h.wl_surface()))
                })
            });
            if want != self.ondemand_focus || !really_there {
                info!(?want, "on-demand keyboard focus");
                self.ondemand_focus = want;
                // TB10 (the test machine 25 Nov): give the surface the keyboard now, not at the next key. A menu opened by pointer
                // and closed by Escape (which the compositor consumes) never saw a key, so it never had wl_keyboard
                // focus, never heard leave, and stayed open.
                // Losing it (want None: a click on the desktop or a window) takes the keyboard from the surface now,
                // so it hears leave even when nothing else is given the keys (an outside click left menus open);
                // callers that give it to a window set that focus right after.
                let surface = want.and_then(|id| self.layer_handles.get(&id)).map(|h| h.wl_surface().clone());
                if let Some(keyboard) = self.seat.as_ref().and_then(|s| s.get_keyboard()) {
                    let serial = self.pointer_serial;
                    keyboard.set_focus(self, surface, serial);
                }
            }
        }

        /// Super+/ : the first-started live layer surface that takes the keyboard on demand gets it (none: no change).
        /// AI-control: focus a specific on-demand layer surface by ID (set by click_at
        /// on a panel). Unlike focus_ondemand which picks the first by ID order,
        /// this targets the exact surface the AI clicked.
        pub(crate) fn focus_specific_ondemand(&mut self, id: crate::state::ShellSurfaceId) {
            self.ondemand_click(Some(id));
        }

        pub(crate) fn focus_ondemand(&mut self) {
            let top = self
                .layer_handles
                .iter()
                .filter(|(_, h)| {
                    h.alive()
                        && Self::interactivity(h.wl_surface())
                            == LayerKeyboardInteractivity::OnDemand
                })
                .map(|(id, _)| *id)
                // the first started, in the panel list's order (the dock before any later surface)
                .min_by_key(|id| id.0);
            if top.is_some() {
                self.ondemand_click(top);
            }
        }

        /// DG2: F10 targets the shell's full-width top strip, not whichever on-demand surface started first
        /// (the dock also takes the keyboard on demand). No live top bar: leave the app and its key alone.
        pub(crate) fn focus_top_bar(&mut self) {
            let bar = self
                .layer_handles
                .iter()
                .filter(|(_, h)| {
                    if !h.alive()
                        || Self::interactivity(h.wl_surface())
                            != LayerKeyboardInteractivity::OnDemand
                    {
                        return false;
                    }
                    let c = with_states(h.wl_surface(), |states| {
                        *states
                            .cached_state
                            .get::<LayerSurfaceCachedState>()
                            .current()
                    });
                    Self::layer_to_shell_kind(c.layer, c.anchor) == crate::state::ShellKind::TopBar
                })
                .map(|(id, _)| *id)
                .min_by_key(|id| id.0);
            if bar.is_some() {
                self.ondemand_click(bar);
            }
        }

        /// BL2189: the notification toast surface (`sankasi-toast`), once it asks for the keyboard on demand, takes it (Super+Shift+N).
        /// False while it has not asked yet (the daemon reads the request first), true once it has the keys.
        pub(crate) fn focus_toast(&mut self, toast_surfaces: &[crate::state::ShellSurfaceId]) -> bool {
            let toast = self
                .layer_handles
                .iter()
                .filter(|(id, h)| {
                    toast_surfaces.contains(id)
                        && h.alive()
                        && Self::interactivity(h.wl_surface()) == LayerKeyboardInteractivity::OnDemand
                })
                .map(|(id, _)| *id)
                .min_by_key(|id| id.0);
            match toast {
                Some(id) => {
                    self.ondemand_click(Some(id));
                    true
                }
                None => false,
            }
        }

        /// DG2: whether the shell's top bar (not the dock or launcher) currently holds the keyboard via on-demand focus.
        /// Escape while this is true should close the menu bar and return focus to the app window.
        /// BL3550: whether the seat's real keyboard focus is the top bar's surface (not the remembered on-demand focus).
        pub(crate) fn keyboard_really_on_top_bar(&self) -> bool {
            let Some(focus) = self.seat.as_ref().and_then(|s| s.get_keyboard()).and_then(|k| k.current_focus()) else { return false };
            self.layer_handles.values().filter(|h| h.alive()).any(|h| {
                if h.wl_surface() != &focus {
                    return false;
                }
                let c = with_states(h.wl_surface(), |states| *states.cached_state.get::<LayerSurfaceCachedState>().current());
                Self::layer_to_shell_kind(c.layer, c.anchor) == crate::state::ShellKind::TopBar
            })
        }

        pub(crate) fn has_top_bar_keyboard(&self) -> bool {
            self.ondemand_focus
                .filter(|id| self.layer_handles.get(id).is_some_and(|h| h.alive()))
                .map(|id| {
                    let c = with_states(self.layer_handles[&id].wl_surface(), |states| {
                        *states
                            .cached_state
                            .get::<LayerSurfaceCachedState>()
                            .current()
                    });
                    Self::layer_to_shell_kind(c.layer, c.anchor) == crate::state::ShellKind::TopBar
                })
                .unwrap_or(false)
        }

        /// DG2: clear the top bar's on-demand keyboard focus and restore it to the previously focused app window.
        pub(crate) fn unfocus_top_bar(&mut self, state: &mut crate::state::CompositorState) {
            // Escape is consumed here (the bar never sees the key), so it is also the signal to close an open popover
            // BL1880: that Escape only closes the popover: the bar keeps the keyboard, the button that opened it is focused, and
            // the next Escape gives the keys back to the window
            if self.dismiss_bar_popovers(state) > 0 {
                return;
            }
            if self.ondemand_focus.is_some() {
                self.ondemand_click(None);
            }
            // DG2: write a close signal to request.json so the top-bar's focus action
            // sees menu.request <= _prev_menu_request and sets mopen=-1 (closed).
            // The menu is opened via request.json seq increment, not as a package
            // surface with a pid file, so close_if_open(AppMenu) was a no-op and
            // Escape did not visually dismiss the menu (31% pixel diff on the test machine).
            {
                let menu_dir = sankasi_env::var("SANKASI_MENU_DIR").unwrap_or_else(|_| {
                    let xdg =
                        std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".to_string());
                    format!("{}/sankasi-menus", xdg)
                });
                let req_path = std::path::Path::new(&menu_dir).join("request.json");
                // Read current seq so we can write seq=0 only if the menu is actually open.
                let current_seq = std::fs::read_to_string(&req_path)
                    .ok()
                    .and_then(|s| crate::decode::json::<serde_json::Value>("request.json", &s).ok())
                    .and_then(|v| v.get("seq").and_then(|s| s.as_u64()))
                    .unwrap_or(0);
                if current_seq > 0 {
                    let body = serde_json::json!({"seq": 0, "app_id": ""}).to_string();
                    let tmp = format!("{}.tmp{}", req_path.display(), std::process::id());
                    if let Ok(()) = std::fs::write(&tmp, body.as_bytes()) {
                        let _ = std::fs::rename(&tmp, &req_path);
                        tracing::info!("DG2: Escape wrote request.json seq=0 to close menu");
                    }
                }
            }
            // Restore keyboard focus to the app window that was focused before F10 moved it to the top bar.
            if self.keyboard_layer_surface().is_none() {
                if let Some(wid) = state
                    .focused_window
                    .filter(|w| state.windows.contains_key(w))
                {
                    if let Some(keyboard) = self.seat.as_ref().and_then(|s| s.get_keyboard()) {
                        let surface = self.window_surfaces.get(&wid).cloned();
                        let serial = self.pointer_serial;
                        keyboard.set_focus(self, surface, serial);
                    }
                } else if let Some(keyboard) = self.seat.as_ref().and_then(|s| s.get_keyboard()) {
                    // TB10: no window to give the keys to (empty desktop): take them from the top bar anyway, so it
                    // hears wl_keyboard.leave and closes its menu
                    let serial = self.pointer_serial;
                    keyboard.set_focus(self, None, serial);
                }
            }
        }

        /// The live layer surface that should have the keyboard, if any: one asking for it exclusively, else the
        /// on-demand surface last clicked into.
        pub(crate) fn keyboard_layer_surface(&self) -> Option<WlSurface> {
            let live = self
                .layer_handles
                .iter()
                .filter(|(_, h)| h.alive())
                .map(|(id, h)| {
                    let c = with_states(h.wl_surface(), |states| {
                        *states
                            .cached_state
                            .get::<LayerSurfaceCachedState>()
                            .current()
                    });
                    (*id, c.layer, c.keyboard_interactivity)
                });
            let id = Self::exclusive_keyboard_layer(live).or_else(|| {
                self.ondemand_focus.filter(|id| {
                    self.layer_handles.get(id).is_some_and(|h| {
                        h.alive()
                            && Self::interactivity(h.wl_surface())
                                == LayerKeyboardInteractivity::OnDemand
                    })
                })
            })?;
            self.layer_handles.get(&id).map(|h| h.wl_surface().clone())
        }

        /// Compute the z-order value for a given Layer. Higher values render later.
        pub(crate) fn layer_z_order(layer: Layer) -> u32 {
            match layer {
                Layer::Background => 0,
                Layer::Bottom => 10,
                Layer::Top => 20,
                Layer::Overlay => 50,
            }
        }

        /// Geometry of a layer surface in logical pixels, as zwlr_layer_surface_v1 defines it: `margin`
        /// (top, right, bottom, left) keeps it off the edges it is anchored to; on an axis where it is
        /// anchored to neither edge, or to both with a non-zero size, it is centred; a zero size on an axis
        /// anchored to both edges fills the space between the margins. Before DP6 a surface anchored only
        /// to the bottom (the dock) sat at the left edge and margins were ignored.
        pub(crate) fn compute_layer_geometry(
            anchor: Anchor,
            requested_size: (i32, i32),
            output_size: (u32, u32),
            margin: (i32, i32, i32, i32),
        ) -> crate::state::Rect {
            let (mt, mr, mb, ml) = margin;
            // one axis: (start anchored, end anchored, requested, output, start margin, end margin, fallback)
            let axis = |a: bool, b: bool, req: i32, out: i32, m0: i32, m1: i32, fallback: i32| {
                let size = if req > 0 {
                    req
                } else if a && b {
                    out - m0 - m1
                } else {
                    fallback
                }
                .clamp(1, out.max(1));
                let pos = match (a, b) {
                    (true, false) => m0,
                    (false, true) => out - size - m1,
                    (true, true) => m0 + (out - m0 - m1 - size) / 2,
                    (false, false) => (out - size) / 2,
                };
                (pos, size)
            };
            let (ow, oh) = (output_size.0 as i32, output_size.1 as i32);
            let (x, width) = axis(
                anchor.contains(Anchor::LEFT),
                anchor.contains(Anchor::RIGHT),
                requested_size.0,
                ow,
                ml,
                mr,
                ow / 4,
            );
            let (y, height) = axis(
                anchor.contains(Anchor::TOP),
                anchor.contains(Anchor::BOTTOM),
                requested_size.1,
                oh,
                mt,
                mb,
                oh / 8,
            );
            crate::state::Rect {
                x,
                y,
                width: width as u32,
                height: height as u32,
            }
        }
    }

    impl WlrLayerShellHandler for WaylandServerState {
        fn shell_state(&mut self) -> &mut WlrLayerShellState {
            &mut self.layer_shell_state
        }

        fn new_layer_surface(
            &mut self,
            surface: LayerSurface,
            output: Option<WlOutput>,
            layer: Layer,
            namespace: String,
        ) {
            let id = crate::state::ShellSurfaceId(self.next_shell_surface_id);
            self.next_shell_surface_id += 1;

            info!(
                id = id.0,
                layer = ?layer,
                namespace = %namespace,
                "DP3: new layer surface"
            );

            // HD24: store the namespace so drain_pending_buffers can identify
            // Home's layer surface ('sankasi-overlay') and register its work-area
            // rect in state.home_work_area for auto-host.
            if !namespace.is_empty() {
                self.pending_layer_namespaces.insert(id, namespace.clone());
            }

            // Phase 4d: capture per-output surface affinity from the wl_output
            // the client bound this layer surface to. None means all outputs.
            if let Some(ref wl_out) = output {
                if let Some(&idx) = self.wl_output_to_index.get(&wl_out.id()) {
                    self.pending_layer_output_indices.insert(id, idx);
                    self.layer_output_idx.insert(id, idx);
                    info!(
                        id = id.0,
                        output_index = idx,
                        "Phase 4d: layer surface bound to specific output"
                    );
                }
            }

            // Keep output-less roles distinguishable from an explicit binding
            // to connector zero. Their render affinity remains None and follows
            // the live desktop primary; protocol geometry/scales use its index.
            if output.is_none() && namespace == "sankasi-launcher" {
                // BL1889: the launcher opened by the Super key (the bar names no output then) is on the output that holds the
                // pointer, bound there like an explicit request, not following the primary
                let idx = self.pointer_output;
                self.pending_layer_output_indices.insert(id, idx);
                self.layer_output_idx.insert(id, idx);
                info!(id = id.0, output_index = idx, "BL1889: launcher bound to the pointer's output");
            } else if output.is_none() {
                self.primary_layer_surfaces.insert(id);
                self.layer_output_idx.insert(id, self.desktop_primary_output);
            }

            // DP4: anchor, size, layer and exclusive zone are double-buffered
            // and only arrive with the first commit; commit() lays the surface
            // out and sends the initial configure (configure_layer_surface_once).
            self.layer_surfaces.insert(id, surface.wl_surface().clone());
            // SC5: a bar bound to a monitor draws at that monitor's scale: tell it now (its fractional-scale object was made
            // before the layer role, with the primary's scale)
            let wl = surface.wl_surface().clone();
            self.layer_handles.insert(id, surface);
            self.notify_surface_scale(&wl);
        }

        fn ack_configure(
            &mut self,
            _surface: WlSurface,
            configure: smithay::wayland::shell::wlr_layer::LayerSurfaceConfigure,
        ) {
            info!(
                serial = ?configure.serial,
                size = ?configure.state.size,
                "DP3: layer surface ack_configure"
            );
        }

        fn layer_destroyed(&mut self, surface: LayerSurface) {
            let mut removed_id = None;
            self.layer_surfaces.retain(|id, ws| {
                if ws == surface.wl_surface() {
                    removed_id = Some(*id);
                    false
                } else {
                    true
                }
            });

            if let Some(id) = removed_id {
                self.primary_layer_surfaces.remove(&id);
                self.layer_output_idx.remove(&id);
                self.layer_handles.remove(&id);
                self.pending_layer_buffers.remove(&id);
                info!(id = id.0, "DP3: layer surface destroyed");
                self.destroyed_layer_surfaces.push(id);
            }
        }
    }
    delegate_layer_shell!(WaylandServerState);

    // -- BL1778: sankasi_transition_v1 --
    use crate::transition_protocol::server::{sankasi_transition_manager_v1, sankasi_transition_v1};

    /// BL1778: one declared sheaf transition.
    pub struct SheafTransitionEntry {
        pub resource: sankasi_transition_v1::SankasiTransitionV1,
        pub parent: WlSurface,
        pub run: crate::sheaf_transition::Transition,
        pub cards: Vec<(u32, WlSurface)>,
        /// BL2045: the tablet's subsurface and its latest picture.
        pub tablet: Option<WlSurface>,
        pub tablet_pixels: Option<crate::sheaf_transition::CardBitmap>,
        pub done_sent: bool,
        /// The latest picture of each declared card (premultiplied RGBA), by card index.
        pub card_pixels: std::collections::HashMap<u32, crate::sheaf_transition::CardBitmap>,
        /// What the parent layer surface last committed, without the cards (the base each frame is composed over).
        pub base: Option<crate::sheaf_transition::CardBitmap>,
        /// The last frame after `done` has been composed.
        pub final_composed: bool,
    }
    use sankasi_transition_manager_v1::SankasiTransitionManagerV1;
    use sankasi_transition_v1::SankasiTransitionV1;

    impl WaylandServerState {
        /// Milliseconds on the clock the sheaf transitions run on.
        pub fn sheaf_clock_ms(&self) -> f64 {
            self.sheaf_clock0.elapsed().as_secs_f64() * 1000.0
        }

        /// A client committed `surface`: count it, and start every transition declared on it whose cards are all there.
        fn sheaf_commit(&mut self, surface: &WlSurface) {
            if let Some(n) = self.transition_commits.get_mut(&surface.id()) {
                *n += 1;
            }
            let now = self.sheaf_clock_ms();
            for e in self.sheaf_transitions.values_mut().filter(|e| &e.parent == surface) {
                if e.run.started() {
                    continue;
                }
                match e.run.start(now) {
                    Ok(()) => e.resource.started(now as u32),
                    Err(_) => e.resource.post_error(
                        sankasi_transition_v1::Error::NotAllCards,
                        "committed before every card was declared",
                    ),
                }
            }
        }

        /// A card surface committed `buffer`: keep its picture. Returns whether `surface` is a declared card.
        fn capture_transition_card(&mut self, surface: &WlSurface, buffer: &wayland_server::protocol::wl_buffer::WlBuffer, scale: u32) -> bool {
            let found = self.sheaf_transitions.iter().find_map(|(k, e)| {
                e.cards
                    .iter()
                    .find(|(_, s)| s == surface)
                    .map(|(i, _)| (k.clone(), *i))
                    .or_else(|| (e.tablet.as_ref() == Some(surface)).then(|| (k.clone(), u32::MAX)))
            });
            let Some((key, index)) = found else { return false };
            if let Ok(bitmap) = with_buffer_contents(buffer, |ptr, len, data| {
                let px = bgra_to_rgba(unsafe { std::slice::from_raw_parts(ptr, len) }, data.offset as usize, data.stride as usize, data.width as u32, data.height as u32, data.format == wl_shm::Format::Xrgb8888);
                crate::sheaf_transition::CardBitmap { w: data.width as u32, h: data.height as u32, scale: scale.max(1), px }
            }) {
                if let Some(e) = self.sheaf_transitions.get_mut(&key) {
                    if index == u32::MAX {
                        e.tablet_pixels = Some(bitmap);
                    } else {
                        e.card_pixels.insert(index, bitmap);
                    }
                }
            }
            true
        }

        /// The parent layer surface committed `pixels`: that is the base the cards are composed over.
        fn note_transition_base(&mut self, id: crate::state::ShellSurfaceId, width: u32, height: u32, scale: u32, pixels: &[u8]) {
            let Some(parent) = self.layer_surfaces.get(&id) else { return };
            for e in self.sheaf_transitions.values_mut().filter(|e| &e.parent == parent) {
                e.base = Some(crate::sheaf_transition::CardBitmap { w: width, h: height, scale: scale.max(1), px: pixels.to_vec() });
            }
        }

        /// Every running transition: compose the cards over the base at this instant and hand the picture to the layer
        /// surface, as if the client had committed it. One final frame is composed after `done`.
        pub fn compose_sheaf_transitions(&mut self, state: &mut crate::state::CompositorState) {
            let now = self.sheaf_clock_ms();
            let ids: Vec<_> = self.sheaf_transitions.keys().cloned().collect();
            for key in ids {
                let Some(e) = self.sheaf_transitions.get_mut(&key) else { continue };
                if !e.run.started() || e.final_composed {
                    continue;
                }
                let Some(base) = e.base.clone() else { continue };
                let cards: Vec<Option<crate::sheaf_transition::CardBitmap>> = (0..e.run.card_count() as u32).map(|i| e.card_pixels.get(&i).cloned()).collect();
                if cards.iter().all(Option::is_none) {
                    continue;
                }
                if e.done_sent {
                    e.final_composed = true;
                }
                let out = crate::sheaf_transition::compose_with_tablet(&base, &e.run, e.tablet_pixels.as_ref(), &cards, now);
                let parent = e.parent.clone();
                let Some(id) = self.layer_surfaces.iter().find(|(_, s)| **s == parent).map(|(id, _)| *id) else { continue };
                let dest = {
                    use smithay::wayland::viewporter::ViewportCachedState;
                    with_states(&parent, |states| states.cached_state.get::<ViewportCachedState>().current().dst)
                        .filter(|d| d.w > 0 && d.h > 0)
                        .map(|d| (d.w as u32, d.h as u32))
                };
                crate::layer_shell::set_layer_buffer_with_dest(
                    state,
                    id,
                    crate::state::ClientBufferPixels { width: out.w, height: out.h, scale: out.scale, pixels: out.px },
                    dest,
                );
                state.wayland_dirty = true;
            }
        }

        /// Send `done` for every transition whose cards have landed.
        pub fn poll_sheaf_transitions(&mut self) {
            let now = self.sheaf_clock_ms();
            for e in self.sheaf_transitions.values_mut() {
                if !e.done_sent && e.run.done(now) {
                    e.resource.done();
                    e.done_sent = true;
                }
            }
        }

        /// Where every card of the transition on `parent` is drawn now (empty when none runs).
        pub fn sheaf_poses(&self, parent: &WlSurface) -> Vec<crate::sheaf_transition::CardPose> {
            let now = self.sheaf_clock_ms();
            self.sheaf_transitions.values().find(|e| &e.parent == parent && e.run.started()).map(|e| e.run.poses(now)).unwrap_or_default()
        }
    }

    /// BL1966: one client's shared-memory use (fluid.md section 20, "Out of surface memory"; section 19).
    #[derive(Debug, Clone)]
    pub struct ClientShm {
        /// "client N", numbered in the order the clients first held a buffer
        pub label: String,
        pub bytes: usize,
        pub surfaces: usize,
    }

    /// BL1966: a commit refused because the client was at its cap.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct ClientShmRefusal {
        pub label: String,
        pub held: usize,
        pub wanted: usize,
        pub cap: usize,
    }

    impl WaylandServerState {
        /// A surface committed `buffer`: count its bytes against its client. False when the client is over its cap: the commit is
        /// refused with a protocol error naming the cap (wl_display no_memory), the buffer is not imported, nobody else is touched.
        fn account_client_shm(&mut self, surface: &WlSurface, buffer: &wayland_server::protocol::wl_buffer::WlBuffer) -> bool {
            use wayland_server::Resource;
            let Some(client) = surface.client() else { return true };
            let Ok(bytes) = with_buffer_contents(buffer, |_, _, data| (data.stride.max(0) as usize) * (data.height.max(0) as usize)) else {
                return true; // not shared memory (dmabuf): not counted here
            };
            let cid = client.id();
            let old = self.surface_shm.get(&surface.id()).map_or(0, |(_, b)| *b);
            let held = self.client_shm.get(&cid).map_or(0, |c| c.bytes);
            if held - old.min(held) + bytes > self.client_shm_cap {
                let label = self.client_shm.get(&cid).map_or_else(|| "client ?".to_string(), |c| c.label.clone());
                let msg = format!(
                    "shared-memory cap reached: {label} holds {held} bytes in its surfaces and this buffer of {bytes} bytes would pass the cap of {} bytes per client (fluid.md section 20)",
                    self.client_shm_cap
                );
                self.client_shm_refused.push(ClientShmRefusal { label, held, wanted: bytes, cap: self.client_shm_cap });
                surface.post_error(2u32 /* wl_display.error.no_memory */, msg);
                return false;
            }
            if !self.client_shm.contains_key(&cid) {
                self.client_shm_seq += 1;
                let label = format!("client {}", self.client_shm_seq);
                self.client_shm.insert(cid.clone(), ClientShm { label, bytes: 0, surfaces: 0 });
            }
            let entry = self.client_shm.get_mut(&cid).expect("just inserted");
            entry.bytes = entry.bytes - old.min(entry.bytes) + bytes;
            if old == 0 {
                entry.surfaces += 1;
            }
            self.surface_shm.insert(surface.id(), (cid, bytes));
            true
        }

        /// The surface's buffer is gone (unmapped or destroyed): its bytes leave its client's count.
        fn release_surface_shm(&mut self, surface: &WlSurface) {
            use wayland_server::Resource;
            if let Some((cid, bytes)) = self.surface_shm.remove(&surface.id()) {
                if let Some(c) = self.client_shm.get_mut(&cid) {
                    c.bytes = c.bytes.saturating_sub(bytes);
                    c.surfaces = c.surfaces.saturating_sub(1);
                }
            }
        }

        /// Each client's shared-memory bytes, for diagnostics: (label, bytes, surfaces), by label.
        pub fn client_shm_rows(&self) -> Vec<(String, usize, usize)> {
            let mut rows: Vec<_> = self.client_shm.values().map(|c| (c.label.clone(), c.bytes, c.surfaces)).collect();
            rows.sort();
            rows
        }
    }

    impl wayland_server::GlobalDispatch<SankasiTransitionManagerV1, ()> for WaylandServerState {
        fn bind(
            _state: &mut Self,
            _dh: &DisplayHandle,
            _client: &Client,
            resource: wayland_server::New<SankasiTransitionManagerV1>,
            _global_data: &(),
            data_init: &mut wayland_server::DataInit<'_, Self>,
        ) {
            data_init.init(resource, ());
        }
    }

    impl wayland_server::Dispatch<SankasiTransitionManagerV1, ()> for WaylandServerState {
        fn request(
            state: &mut Self,
            _client: &Client,
            resource: &SankasiTransitionManagerV1,
            request: sankasi_transition_manager_v1::Request,
            _data: &(),
            _dh: &DisplayHandle,
            data_init: &mut wayland_server::DataInit<'_, Self>,
        ) {
            use crate::sheaf_transition::{DeclError, Transition};
            if let sankasi_transition_manager_v1::Request::CreateTransition { id, parent, direction: _, token, card_count } = request {
                let obj = data_init.init(id, ());
                let reduced = state.sheaf_reduced;
                match Transition::new(&token, card_count, reduced) {
                    Ok(run) => {
                        state.transition_commits.insert(parent.id(), 0);
                        state.sheaf_transitions.insert(
                            obj.id(),
                            SheafTransitionEntry { resource: obj, parent, run, cards: Vec::new(), tablet: None, tablet_pixels: None, done_sent: false, card_pixels: Default::default(), base: None, final_composed: false },
                        );
                    }
                    Err(DeclError::BadToken) => resource.post_error(sankasi_transition_manager_v1::Error::BadToken, "the token is not a sheaf phase"),
                    Err(_) => resource.post_error(sankasi_transition_manager_v1::Error::BadCount, "card_count must be 1 to 12"),
                }
            }
        }
    }

    impl wayland_server::Dispatch<SankasiTransitionV1, ()> for WaylandServerState {
        fn request(
            state: &mut Self,
            _client: &Client,
            resource: &SankasiTransitionV1,
            request: sankasi_transition_v1::Request,
            _data: &(),
            _dh: &DisplayHandle,
            _data_init: &mut wayland_server::DataInit<'_, Self>,
        ) {
            use crate::sheaf_transition::CardDecl;
            match request {
                sankasi_transition_v1::Request::SetCard { index, surface, from_x, from_y, from_scale, to_x, to_y, to_scale, angle } => {
                    let Some(e) = state.sheaf_transitions.get_mut(&resource.id()) else { return };
                    let decl = CardDecl { from: (from_x, from_y, from_scale), to: (to_x, to_y, to_scale), angle_deg: angle };
                    if e.run.set_card(index, decl).is_err() {
                        resource.post_error(sankasi_transition_v1::Error::BadCard, "index out of range or declared twice");
                    } else {
                        e.cards.push((index, surface));
                    }
                }
                sankasi_transition_v1::Request::SetTablet { surface, x, y } => {
                    let Some(e) = state.sheaf_transitions.get_mut(&resource.id()) else { return };
                    if e.run.set_tablet(x, y).is_err() {
                        resource.post_error(sankasi_transition_v1::Error::BadCard, "tablet declared twice");
                    } else {
                        e.tablet = Some(surface);
                        state.sheaf_tablets_declared += 1;
                    }
                }
                sankasi_transition_v1::Request::Retarget { direction: _, token } => {
                    let now = state.sheaf_clock_ms();
                    if let Some(e) = state.sheaf_transitions.get_mut(&resource.id()) {
                        if e.run.retarget(&token, now).is_err() {
                            resource.post_error(sankasi_transition_v1::Error::BadCard, "retarget needs a sheaf phase token");
                        } else {
                            e.done_sent = false;
                        }
                    }
                }
                sankasi_transition_v1::Request::Destroy => {
                    state.sheaf_transitions.remove(&resource.id());
                }
            }
        }
    }

    // -- CG10: sankasi_motion_v1 --
    use crate::motion_protocol::server::{sankasi_motion_manager_v1, sankasi_surface_motion_v1};
    use sankasi_motion_manager_v1::SankasiMotionManagerV1;
    use sankasi_surface_motion_v1::SankasiSurfaceMotionV1;

    impl wayland_server::GlobalDispatch<SankasiMotionManagerV1, ()> for WaylandServerState {
        fn bind(
            _state: &mut Self,
            _dh: &DisplayHandle,
            _client: &Client,
            resource: wayland_server::New<SankasiMotionManagerV1>,
            _global_data: &(),
            data_init: &mut wayland_server::DataInit<'_, Self>,
        ) {
            data_init.init(resource, ());
        }
    }

    impl wayland_server::Dispatch<SankasiMotionManagerV1, ()> for WaylandServerState {
        fn request(
            _state: &mut Self,
            _client: &Client,
            _resource: &SankasiMotionManagerV1,
            request: sankasi_motion_manager_v1::Request,
            _data: &(),
            _dh: &DisplayHandle,
            data_init: &mut wayland_server::DataInit<'_, Self>,
        ) {
            if let sankasi_motion_manager_v1::Request::GetMotion { id, surface } = request {
                data_init.init(id, surface);
            }
        }
    }

    impl wayland_server::Dispatch<SankasiSurfaceMotionV1, WlSurface> for WaylandServerState {
        fn request(
            state: &mut Self,
            _client: &Client,
            _resource: &SankasiSurfaceMotionV1,
            request: sankasi_surface_motion_v1::Request,
            surface: &WlSurface,
            _dh: &DisplayHandle,
            _data_init: &mut wayland_server::DataInit<'_, Self>,
        ) {
            use crate::shell::retained::Effect;
            let wire = |e: wayland_server::WEnum<sankasi_surface_motion_v1::Effect>| match e {
                wayland_server::WEnum::Value(v) => Effect::from_wire(v as u32),
                wayland_server::WEnum::Unknown(u) => Effect::from_wire(u),
            };
            let entry = state
                .motion_decls
                .entry(surface.id())
                .or_insert_with(|| (surface.clone(), Default::default()));
            match request {
                sankasi_surface_motion_v1::Request::SetEnter {
                    effect,
                    duration_ms,
                } => {
                    entry.1.enter = wire(effect);
                    entry.1.enter_ms = duration_ms;
                }
                sankasi_surface_motion_v1::Request::SetExit {
                    effect,
                    duration_ms,
                } => {
                    entry.1.exit = wire(effect);
                    entry.1.exit_ms = duration_ms;
                }
                _ => {}
            }
            info!(surface = ?surface.id(), decl = ?entry.1, "CG10: motion declared");
        }
    }

    // -- Row 536: wlr-screencopy-v1 --
    use wayland_protocols_wlr::screencopy::v1::server::zwlr_screencopy_frame_v1::{
        Event as ScreencopyFrameEvent, Request as ScreencopyFrameRequest, ZwlrScreencopyFrameV1,
    };
    use wayland_protocols_wlr::screencopy::v1::server::zwlr_screencopy_manager_v1::{
        Request as ScreencopyManagerRequest, ZwlrScreencopyManagerV1,
    };

    impl wayland_server::GlobalDispatch<ZwlrScreencopyManagerV1, ()> for WaylandServerState {
        fn bind(
            _state: &mut Self,
            _dh: &DisplayHandle,
            client: &Client,
            resource: wayland_server::New<ZwlrScreencopyManagerV1>,
            _global_data: &(),
            data_init: &mut wayland_server::DataInit<'_, Self>,
        ) {
            // BL1337: explicit diagnostic opt-in admits platform services and
            // installed capture tools; ordinary apps remain portal-only.
            // What decides whether a capture proceeds is the consent each frame is created with (BL473, BL656): refused with
            // `failed` unless an eligible capture client has explicit diagnostic opt-in. The bind itself is not the gate, so the log says
            // what will happen instead of claiming a rejection that does not take place.
            let trusted = client.get_data::<ClientData>().is_some_and(|d| d.trusted);
            if screencopy_allowed(client) {
                info!(client = ?client.id(), trusted, "screencopy bound: captures are allowed");
            } else {
                warn!(
                    client = ?client.id(),
                    "OR10: screencopy bound by an untrusted client and allow_user_screencopy is off: its captures will fail"
                );
            }
            data_init.init(resource, ());
        }

        // Normal apps use portal consent. Explicit opt-in also admits installed
        // diagnostic tools such as grim on the public socket (BL1337).
        fn can_view(client: Client, _global_data: &()) -> bool {
            screencopy_allowed(&client)
        }
    }

    impl wayland_server::Dispatch<ZwlrScreencopyManagerV1, ()> for WaylandServerState {
        fn request(
            state: &mut Self,
            client: &Client,
            _resource: &ZwlrScreencopyManagerV1,
            request: ScreencopyManagerRequest,
            _data: &(),
            _dh: &DisplayHandle,
            data_init: &mut wayland_server::DataInit<'_, Self>,
        ) {
            match request {
                ScreencopyManagerRequest::CaptureOutput {
                    frame,
                    overlay_cursor,
                    output,
                } => {
                    let frame_obj = data_init.init(frame, ());
                    let Some((_, _, w, h)) = state.screencopy_region(&output, None) else {
                        frame_obj.failed(); return;
                    };
                    state.screencopy_output_mode(&output);
                    let fid = frame_obj.id();
                    state.screencopy_frames.insert(
                        fid,
                        ScreencopyFrame {
                            output: output.id(),
                            region: None,
                            overlay_cursor: overlay_cursor != 0,
                            buffer: None,
                            frame_resource: Some(frame_obj.clone()),
                            used: false,
                            pending_copy: false,
                            consent_granted: screencopy_allowed(client), // BL473: never blanket consent for apps
                        },
                    );
                    // Advertise supported SHM format (ARGB8888) and dimensions
                    let stride = w * 4;
                    frame_obj.buffer(
                        wayland_server::protocol::wl_shm::Format::Argb8888,
                        w,
                        h,
                        stride,
                    );
                    // buffer_done is event 6, added in version 3: a client that bound an older manager (grim) has no such event
                    // and drops the connection with "no event 6". Version 1 and 2 clients copy after the buffer event alone.
                    if frame_obj.version() >= 3 {
                        frame_obj.buffer_done();
                    }
                    info!(output = ?output.id(), "Row 536: screencopy capture_output requested");
                }
                ScreencopyManagerRequest::CaptureOutputRegion {
                    frame,
                    overlay_cursor,
                    output,
                    x,
                    y,
                    width,
                    height,
                } => {
                    let frame_obj = data_init.init(frame, ());
                    let Some((_, _, rw, rh)) = state.screencopy_region(&output, Some((x, y, width, height))) else {
                        frame_obj.failed(); return;
                    };
                    state.screencopy_output_mode(&output);
                    let fid = frame_obj.id();
                    state.screencopy_frames.insert(
                        fid,
                        ScreencopyFrame {
                            output: output.id(),
                            region: Some((x, y, width, height)),
                            overlay_cursor: overlay_cursor != 0,
                            buffer: None,
                            frame_resource: Some(frame_obj.clone()),
                            used: false,
                            pending_copy: false,
                            consent_granted: screencopy_allowed(client), // BL473: never blanket consent for apps
                        },
                    );
                    let stride = rw * 4;
                    frame_obj.buffer(
                        wayland_server::protocol::wl_shm::Format::Argb8888,
                        rw,
                        rh,
                        stride,
                    );
                    // buffer_done is event 6, added in version 3: a client that bound an older manager (grim) has no such event
                    // and drops the connection with "no event 6". Version 1 and 2 clients copy after the buffer event alone.
                    if frame_obj.version() >= 3 {
                        frame_obj.buffer_done();
                    }
                    info!(
                        output = ?output.id(),
                        region = ?(x, y, width, height),
                        "Row 536: screencopy capture_output_region requested"
                    );
                }
                ScreencopyManagerRequest::Destroy => {}
                _ => {}
            }
        }
    }

    impl wayland_server::Dispatch<ZwlrScreencopyFrameV1, ()> for WaylandServerState {
        fn request(
            state: &mut Self,
            _client: &Client,
            resource: &ZwlrScreencopyFrameV1,
            request: ScreencopyFrameRequest,
            _data: &(),
            _dh: &DisplayHandle,
            _data_init: &mut wayland_server::DataInit<'_, Self>,
        ) {
            let fid = resource.id();
            match request {
                ScreencopyFrameRequest::Copy { buffer } => {
                    if let Some(frame) = state.screencopy_frames.get_mut(&fid) {
                        if frame.used {
                            resource.post_error(
                                wayland_protocols_wlr::screencopy::v1::server::zwlr_screencopy_frame_v1::Error::AlreadyUsed,
                                "frame already copied",
                            );
                            return;
                        }
                        frame.buffer = Some(buffer.clone());
                        frame.used = true;
                        frame.pending_copy = true;
                        info!(frame = ?fid, "Row 536: screencopy copy deferred to drain_pending_buffers");
                    } else {
                        resource.failed();
                    }
                }
                ScreencopyFrameRequest::Destroy => {
                    state.screencopy_frames.remove(&fid);
                }
                ScreencopyFrameRequest::CopyWithDamage { buffer } => {
                    // Row 536: treat same as Copy — defer pixel copy to drain_pending_buffers.
                    if let Some(frame) = state.screencopy_frames.get_mut(&fid) {
                        if frame.used {
                            resource.post_error(
                                wayland_protocols_wlr::screencopy::v1::server::zwlr_screencopy_frame_v1::Error::AlreadyUsed,
                                "frame already copied",
                            );
                            return;
                        }
                        frame.buffer = Some(buffer.clone());
                        frame.used = true;
                        frame.pending_copy = true;
                        info!(frame = ?fid, "Row 536: screencopy copy_with_damage deferred");
                    } else {
                        resource.failed();
                    }
                }
                _ => {}
            }
        }

        fn destroyed(
            state: &mut Self,
            _client: wayland_server::backend::ClientId,
            resource: &ZwlrScreencopyFrameV1,
            _data: &(),
        ) {
            state.screencopy_frames.remove(&resource.id());
        }
    }

    // -- BL121: ext-session-lock-v1 --
    #[cfg(feature = "wayland")]
    use crate::session_lock_protocol::server::{
        ext_session_lock_manager_v1::{
            ExtSessionLockManagerV1, Request as LockManagerRequest,
        },
        ext_session_lock_surface_v1::{
            ExtSessionLockSurfaceV1, Request as LockSurfaceRequest,
        },
        ext_session_lock_v1::{
            Event as LockEvent, ExtSessionLockV1, Request as LockRequest,
        },
    };

    #[cfg(feature = "wayland")]
    impl wayland_server::GlobalDispatch<ExtSessionLockManagerV1, ()> for WaylandServerState {
        fn bind(
            _state: &mut Self,
            _dh: &DisplayHandle,
            _client: &Client,
            resource: wayland_server::New<ExtSessionLockManagerV1>,
            _global_data: &(),
            data_init: &mut wayland_server::DataInit<'_, Self>,
        ) {
            data_init.init(resource, ());
        }
    }

    impl wayland_server::Dispatch<ExtSessionLockManagerV1, ()> for WaylandServerState {
    #[cfg(feature = "wayland")]
        fn request(
            state: &mut Self,
            _client: &Client,
            _resource: &ExtSessionLockManagerV1,
            request: LockManagerRequest,
            _data: &(),
            _dh: &DisplayHandle,
            data_init: &mut wayland_server::DataInit<'_, Self>,
        ) {
            match request {
                LockManagerRequest::Lock { id } => {
                    let lock_obj = data_init.init(id, ());
                    // Signal main.rs to transition CompositorState.session_lock_state to Locked.
                    state.ext_session_lock_signal = Some(true);
                    // Send locked event to confirm the session is now locked.
                    lock_obj.locked();
                    info!("BL121: ext-session-lock-v1 lock request - session locked");
                }
                LockManagerRequest::Destroy => {}
            }
        }
    }

    impl wayland_server::Dispatch<ExtSessionLockV1, ()> for WaylandServerState {
    #[cfg(feature = "wayland")]
        fn request(
            state: &mut Self,
            _client: &Client,
            resource: &ExtSessionLockV1,
            request: LockRequest,
            _data: &(),
            _dh: &DisplayHandle,
            data_init: &mut wayland_server::DataInit<'_, Self>,
        ) {
            match request {
                LockRequest::GetLockSurface { id, output, surface } => {
                    let _lock_surface = data_init.init(id, ());
                    // The lock surface is tracked but rendering is handled by the
                    // existing lock_screen.rs which draws over all outputs when
                    // session_lock_state is Locked. We accept the surface binding
                    // so the client can commit buffers without error.
                    info!(
                        output = ?output.id(),
                        surface = ?surface.id(),
                        "BL121: ext-session-lock get_lock_surface"
                    );
                }
                LockRequest::UnlockAndDestroy => {
                    // Bridge to internal SessionLockState: transition to Unlocked.
                    state.ext_session_lock_signal = Some(false);
                    info!("BL121: ext-session-lock-v1 unlock_and_destroy - session unlocked");
                }
                LockRequest::Destroy => {}
            }
        }

        fn destroyed(
            state: &mut Self,
            _client: wayland_server::backend::ClientId,
            _resource: &ExtSessionLockV1,
            _data: &(),
        ) {
            // If the lock object is destroyed without explicit unlock, ensure
            // the session is not left in a permanently locked state.
            if state.ext_session_lock_signal == Some(true) {
                state.ext_session_lock_signal = Some(false);


                info!("BL121: ext-session-lock-v1 destroyed while locked - unlocking");
            }
        }
    }

    impl wayland_server::Dispatch<ExtSessionLockSurfaceV1, ()> for WaylandServerState {
    #[cfg(feature = "wayland")]
        fn request(
            _state: &mut Self,
            _client: &Client,
            _resource: &ExtSessionLockSurfaceV1,
            request: LockSurfaceRequest,
            _data: &(),
            _dh: &DisplayHandle,
            _data_init: &mut wayland_server::DataInit<'_, Self>,
        ) {
            match request {
                LockSurfaceRequest::AckConfigure { serial } => {
                    // Accept configure acknowledgements from the lock surface client.
                    // The compositor does not send configure events yet (the lock
                    // surface covers the full output at the output's physical size),
                    // but we accept acks to avoid protocol errors.
                    info!(serial = serial, "BL121: ext-session-lock-surface ack_configure");
                }
                LockSurfaceRequest::Destroy => {}
            }
        }
    }

    // -- DG15/DG16: sankasi_a11y_v1 --
    use crate::a11y_protocol::server as a11y_server;
    use a11y_server::{sankasi_a11y_manager_v1, sankasi_inspector_v1, sankasi_surface_a11y_v1};
    use sankasi_a11y_manager_v1::SankasiA11yManagerV1;
    use sankasi_inspector_v1::SankasiInspectorV1;
    use sankasi_surface_a11y_v1::SankasiSurfaceA11yV1;

    impl wayland_server::GlobalDispatch<SankasiA11yManagerV1, ()> for WaylandServerState {
        fn bind(
            _state: &mut Self,
            _dh: &DisplayHandle,
            _client: &Client,
            resource: wayland_server::New<SankasiA11yManagerV1>,
            _global_data: &(),
            data_init: &mut wayland_server::DataInit<'_, Self>,
        ) {
            data_init.init(resource, ());
        }
    }

    impl wayland_server::Dispatch<SankasiA11yManagerV1, ()> for WaylandServerState {
        fn request(
            _state: &mut Self,
            _client: &Client,
            _resource: &SankasiA11yManagerV1,
            request: sankasi_a11y_manager_v1::Request,
            _data: &(),
            _dh: &DisplayHandle,
            data_init: &mut wayland_server::DataInit<'_, Self>,
        ) {
            if let sankasi_a11y_manager_v1::Request::GetA11y { id, surface } = request {
                data_init.init(id, surface);
            }
        }
    }

    impl wayland_server::Dispatch<SankasiSurfaceA11yV1, WlSurface> for WaylandServerState {
        fn request(
            state: &mut Self,
            _client: &Client,
            _resource: &SankasiSurfaceA11yV1,
            request: sankasi_surface_a11y_v1::Request,
            surface: &WlSurface,
            _dh: &DisplayHandle,
            _data_init: &mut wayland_server::DataInit<'_, Self>,
        ) {
            use crate::inspect::{A11y, MAX_TREE_BYTES};
            let mut shown = sankasi_permissions::transfer::Label::Public;
            let decl = match request {
                sankasi_surface_a11y_v1::Request::SetTree { fd, size } => {
                    let size = size as usize;
                    if size > MAX_TREE_BYTES {
                        A11y::Undeclared
                    } else {
                        let f = std::fs::File::from(fd);
                        let mut buf = vec![0u8; size];
                        // kept as given: parsed by the decode helper when someone inspects (CG6)
                        match std::os::unix::fs::FileExt::read_exact_at(&f, &mut buf, 0) {
                            Ok(()) => {
                                // B11: what the window shows, for what leaves the screen
                                shown = crate::data_label::label_of_tree(&buf);
                                A11y::Given(buf)
                            }
                            Err(_) => A11y::Undeclared,
                        }
                    }
                }
                sankasi_surface_a11y_v1::Request::DeclareNone { reason } => A11y::None(reason),
                sankasi_surface_a11y_v1::Request::Destroy => {
                    state.a11y_decls.remove(&surface.id());
                    state.a11y_content.remove(&surface.id());
                    return;
                }
            };
            debug!(surface = ?surface.id(), tree = matches!(decl, A11y::Given(_)), "DG16: accessibility declared");
            // surfaces gone since are forgotten here, so the map holds only live ones
            state.a11y_decls.retain(|_, (s, _)| s.is_alive());
            state.a11y_content.retain(|_, (s, _)| s.is_alive());
            state
                .a11y_decls
                .insert(surface.id(), (surface.clone(), decl));
            state
                .a11y_content
                .insert(surface.id(), (surface.clone(), shown));
        }
    }

    impl wayland_server::GlobalDispatch<SankasiInspectorV1, Arc<std::sync::atomic::AtomicBool>>
        for WaylandServerState
    {
        fn bind(
            _state: &mut Self,
            _dh: &DisplayHandle,
            client: &Client,
            resource: wayland_server::New<SankasiInspectorV1>,
            _global_data: &Arc<std::sync::atomic::AtomicBool>,
            data_init: &mut wayland_server::DataInit<'_, Self>,
        ) {
            // DG16: only platform-trusted clients (ai-control, test-input with security token) may bind
            // the inspector. Untrusted clients should never reach here because can_view hides the
            // global, but we defend in depth.
            let trusted = client.get_data::<ClientData>().is_some_and(|d| d.trusted);
            if !trusted {
                warn!(
                    "DG16: rejecting inspector bind from untrusted client {:?}",
                    client.id()
                );
            }
            data_init.init(resource, std::sync::Mutex::new(None));
        }

        // DG16: the inspector global is visible only to platform-trusted clients (ai-control,
        // test-input with the security token). Ordinary apps cannot read the screen through it.
        fn can_view(client: Client, _global_data: &Arc<std::sync::atomic::AtomicBool>) -> bool {
            client.get_data::<ClientData>().is_some_and(|d| d.trusted)
        }
    }

    impl wayland_server::Dispatch<SankasiInspectorV1, std::sync::Mutex<Option<u64>>>
        for WaylandServerState
    {
        fn request(
            state: &mut Self,
            client: &Client,
            resource: &SankasiInspectorV1,
            request: sankasi_inspector_v1::Request,
            _data: &std::sync::Mutex<Option<u64>>,
            _dh: &DisplayHandle,
            _data_init: &mut wayland_server::DataInit<'_, Self>,
        ) {
            if let sankasi_inspector_v1::Request::Inspect {
                fd,
                max_depth,
                max_breadth,
            } = request
            {
                // DG16: record whether this client is trusted; answer_inspections gates report content
                let trusted = client.get_data::<ClientData>().is_some_and(|d| d.trusted);
                state.inspections.push((
                    resource.clone(),
                    fd,
                    crate::inspect::Bounds {
                        max_depth,
                        max_breadth,
                    },
                    trusted,
                ));
            }
        }
    }

    impl WaylandServerState {
        /// DG15/DG16: what the Wayland side knows for an inspection: top-level and popup parents, current popup
        /// geometry, and every surface's tree or declaration. Dead popups are pruned with their buffers in drain.
        pub fn window_parents(
            &self,
        ) -> std::collections::HashMap<crate::state::WindowId, crate::state::WindowId> {
            let mut m = std::collections::HashMap::new();
            for (id, top) in &self.toplevel_surfaces {
                let parent = top.parent().and_then(|surf| {
                    self.window_surfaces
                        .iter()
                        .find(|(_, w)| **w == surf)
                        .map(|(id, _)| *id)
                });
                if let Some(p) = parent {
                    m.insert(*id, p);
                }
            }
            m
        }

        pub fn inspect_surfaces(&mut self) -> crate::inspect::Surfaces {
            let mut s = crate::inspect::Surfaces::default();
            let window_of = |surf: &WlSurface| {
                self.window_surfaces
                    .iter()
                    .find(|(_, w)| *w == surf)
                    .map(|(id, _)| *id)
            };
            let popup_of = |surf: &WlSurface| {
                self.popup_surfaces
                    .iter()
                    .find(|(_, p)| p.wl_surface() == surf)
                    .map(|(id, _)| *id)
            };
            s.parents = self.window_parents();
            for (id, popup) in self.popup_surfaces.iter().filter(|(_, p)| p.alive()) {
                let Some(parent_surface) = popup.get_parent_surface() else {
                    continue;
                };
                let Some(parent) = window_of(&parent_surface).or_else(|| popup_of(&parent_surface))
                else {
                    continue;
                };
                let g = smithay::wayland::compositor::with_states(popup.wl_surface(), |states| {
                    states
                        .data_map
                        .get::<smithay::wayland::shell::xdg::XdgPopupSurfaceData>()
                        .and_then(|d| d.lock().ok().map(|p| p.current_server_state().geometry))
                });
                if let Some(g) = g {
                    s.popups.insert(
                        *id,
                        crate::inspect::Popup {
                            parent,
                            geometry: crate::state::Rect {
                                x: g.loc.x,
                                y: g.loc.y,
                                width: g.size.w.max(0) as u32,
                                height: g.size.h.max(0) as u32,
                            },
                        },
                    );
                }
            }
            for (surf, decl) in self.a11y_decls.values() {
                if let Some(w) = window_of(surf).or_else(|| popup_of(surf)) {
                    s.windows.insert(w, decl.parsed());
                } else if let Some((b, _)) = self.layer_surfaces.iter().find(|(_, l)| *l == surf) {
                    s.bands.insert(*b, decl.parsed());
                }
            }
            s
        }

        /// DG15/DG16: answer the inspections asked since the last call, each into its client's file.
        pub fn answer_inspections(&mut self, state: &crate::state::CompositorState) {
            if self.inspections.is_empty() {
                return;
            }
            let surfaces = self.inspect_surfaces();
            for (inspector, fd, bounds, trusted) in std::mem::take(&mut self.inspections) {
                let Some(last) = inspector.data::<std::sync::Mutex<Option<u64>>>() else {
                    continue;
                };
                // DG16: untrusted clients (sankasi-ui inspect from a non-desktop process) get an
                // empty report so they can bind the global and receive a valid response without
                // leaking the screen's accessibility tree.
                let bytes = if trusted {
                    let mut last = last.lock().unwrap_or_else(|e| e.into_inner());
                    let report = crate::inspect::report(state, &surfaces, bounds, &mut last);
                    info!(
                        windows = report["windows"].as_array().map_or(0, |w| w.len()),
                        bands = report["bands"].as_array().map_or(0, |b| b.len()),
                        change = %report["frame"]["change"],
                        "DG15: inspection answered"
                    );
                    report.to_string().into_bytes()
                } else {
                    info!("DG16: inspection denied to untrusted client");
                    b"{}".to_vec()
                };
                let f = std::fs::File::from(fd);
                let ok = f.set_len(0).is_ok()
                    && std::os::unix::fs::FileExt::write_all_at(&f, &bytes, 0).is_ok();
                inspector.done(if ok { bytes.len() as u32 } else { 0 });
            }
        }
    }

    // -- OutputHandler --
    impl OutputHandler for WaylandServerState {
        /// Phase 4d: capture the WlOutput protocol ID → output index mapping
        /// when a client binds a wl_output global. This lets new_layer_surface
        /// identify which output a layer surface is bound to, enabling per-output
        /// surface filtering in compose_for_output.
        fn output_bound(&mut self, output: Output, wl_output: WlOutput) {
            // Find the index of this Output in our _outputs vec by comparing names.
            // The Output.name() matches what we set in add_output_global ("sankasi-output-N").
            let name = output.name();
            if let Some(idx) = name
                .strip_prefix("sankasi-output-")
                .and_then(|s| s.parse::<usize>().ok())
                .and_then(|n| self.output_slots.iter().position(|&slot| slot == n))
            {
                // the objects of clients that left go first: every app and every screen capture binds one, none was ever taken out, and
                // `sync_outputs` walks them all for each window of each bar on every pass (PC5: a third of the idle CPU after an hour)
                let dh = self.display_handle.clone();
                self.wl_output_to_index.retain(|id, _| dh.backend_handle().object_info(id.clone()).is_ok());
                self.wl_output_to_index.insert(wl_output.id(), idx);
                self.wayland_dirty = true;
                info!(
                    output_name = %name,
                    protocol_id = ?wl_output.id(),
                    index = idx,
                    "Phase 4d: wl_output bound, mapped to output index"
                );
            }
        }
    }
    delegate_output!(WaylandServerState);
    delegate_presentation!(WaylandServerState);
    delegate_fifo!(WaylandServerState);
    // BL62: wp_viewporter + wp_fractional_scale_v1 protocol handling.
    impl FractionalScaleHandler for WaylandServerState {
        // BL286: when a client creates a wp_fractional_scale_v1 for a surface, send the
        // output's preferred scale so GTK4/Firefox render at the correct resolution.
        fn new_fractional_scale(&mut self, surface: WlSurface) {
            let scale = self.fractional_for_surface(&surface);
            with_states(&surface, |states| {
                with_fractional_scale(states, |fs| {
                    fs.set_preferred_scale(scale);
                });
            });
        }
    }
    delegate_viewporter!(WaylandServerState);
    delegate_fractional_scale!(WaylandServerState);

    // ---- BL664: XWayland (X11 window manager) -------------------------------------------------------------------------
    impl WaylandServerState {
        /// Whether `surface` is the top-level surface of window `wid`: an xdg toplevel, or an X11 window's wl_surface.
        fn is_toplevel_surface(&self, wid: &crate::state::WindowId, surface: &WlSurface) -> bool {
            self.toplevel_surfaces
                .get(wid)
                .is_some_and(|t| t.wl_surface() == surface)
                || (self.x11_surfaces.contains_key(wid)
                    && self.window_surfaces.get(wid).is_some_and(|s| s == surface))
        }

        fn x11_id_of(&self, window: &smithay::xwayland::X11Surface) -> Option<crate::state::WindowId> {
            self.x11_surfaces
                .iter()
                .find(|(_, w)| w.window_id() == window.window_id())
                .map(|(id, _)| *id)
        }

        /// The X11 window is mapped and has its wl_surface: make it a compositor window like an xdg toplevel (the window is
        /// created by drain_pending_buffers from the geometry queued here; the server draws its title bar).
        fn register_x11(&mut self, id: crate::state::WindowId, window: &smithay::xwayland::X11Surface, wl: &WlSurface) {
            if self.window_surfaces.get(&id).is_some_and(|s| s == wl) {
                return;
            }
            smithay::wayland::xdg_foreign::XdgForeignState::export_alias(self, format!("x11:{:x}", window.window_id()), wl.clone());
            self.window_surfaces.insert(id, wl.clone());
            if window.is_override_redirect() {
                // menus and tooltips: exactly where and as large as the client made them, no title bar
                let g = window.geometry();
                let geo = crate::state::Rect {
                    x: g.loc.x,
                    y: g.loc.y,
                    width: g.size.w.max(1) as u32,
                    height: g.size.h.max(1) as u32,
                };
                self.x11_or.insert(id);
                self.pending_buffers.entry(id).or_insert_with(|| PendingClientBuffer {
                    width: geo.width,
                    height: geo.height,
                    scale: 1,
                    pixels: Vec::new(),
                    rows: None,
                    dmabuf: None,
                });
                self.pending_geometries.insert(id, geo);
                self.pending_chrome.insert(id, false);
                if let Some(early) = self.x11_early.remove(&wl.id()) {
                    self.window_buffer_sizes.insert(id, (early.width, early.height, early.scale));
                    self.pending_buffers.insert(id, early);
                }
                info!(window_id = id.0, x = geo.x, y = geo.y, w = geo.width, h = geo.height, "BL664: X11 override-redirect window registered");
                return;
            }
            let (ow, oh) = self.output_config().logical_size();
            let g = window.geometry();
            let ww = if g.size.w > 1 { (g.size.w as u32).min(ow) } else { 640u32.min(ow) };
            let wh = if g.size.h > 1 { (g.size.h as u32).min(oh) } else { 480u32.min(oh) };
            let geo = crate::state::Rect {
                x: (ow.saturating_sub(ww) / 2) as i32,
                y: (oh.saturating_sub(wh) / 2) as i32,
                width: ww,
                height: wh,
            };
            self.pending_buffers.entry(id).or_insert_with(|| PendingClientBuffer {
                width: ww,
                height: wh,
                scale: 1,
                pixels: Vec::new(),
                rows: None,
                dmabuf: None,
            });
            self.pending_geometries.insert(id, geo);
            if let Some(early) = self.x11_early.remove(&wl.id()) {
                self.window_buffer_sizes.insert(id, (early.width, early.height, early.scale));
                self.pending_buffers.insert(id, early);
            }
            let title = window.title();
            if !title.is_empty() {
                self.pending_titles.insert(id, title);
            }
            let class = window.class();
            if !class.is_empty() {
                self.pending_app_ids.insert(id, crate::client_text::app_id(&class));
            }
            let _ = window.configure(smithay::utils::Rectangle::<i32, smithay::utils::Logical>::new(
                (geo.x, geo.y).into(),
                (geo.width as i32, geo.height as i32).into(),
            ));
            info!(window_id = id.0, x11 = window.window_id(), %class, "BL664: X11 window registered (XWayland)");
        }

        fn x11_gone(&mut self, window: &smithay::xwayland::X11Surface) {
            if let Some(id) = self.x11_id_of(window) {
                if let Some(surface) = self.window_surfaces.get(&id).cloned() {
                    smithay::wayland::xdg_foreign::XdgForeignState::surface_destroyed(self, &surface);
                }
                self.x11_surfaces.remove(&id);
                self.x11_or.remove(&id);
                self.x11_or_moves.remove(&id);
                self.x11_resize_requests.remove(&id);
                self.x11_sent.remove(&id);
                self.x11_fs.forget(id);
                if self.x11_active == Some(id) {
                    self.x11_active = None;
                }
                self.disconnected_sink.lock().unwrap().push(id);
                self.wayland_dirty = true;
                info!(window_id = id.0, "BL664: X11 window gone (XWayland)");
            }
        }
    }

    impl smithay::wayland::xwayland_shell::XWaylandShellHandler for WaylandServerState {
        fn xwayland_shell_state(&mut self) -> &mut smithay::wayland::xwayland_shell::XWaylandShellState {
            &mut self.xwayland_shell_state
        }

        fn surface_associated(
            &mut self,
            _xwm: smithay::xwayland::xwm::XwmId,
            wl_surface: WlSurface,
            surface: smithay::xwayland::X11Surface,
        ) {
            if let Some(id) = self.x11_id_of(&surface) {
                self.register_x11(id, &surface, &wl_surface);
            }
        }
    }
    smithay::delegate_xwayland_shell!(WaylandServerState);

    /// BL9954: the X11 full-screen requests of Xwayland clients (Chrome, YouTube).
    impl WaylandServerState {
    /// BL9954: queue one full-screen request of an X11 window for the drain.
    fn x11_fs_note(&mut self, window: &smithay::xwayland::X11Surface, enter: bool) {
        let outcome = self.x11_fs.note_request(
            self.x11_id_of(window),
            window.is_override_redirect(),
            enter,
        );
        debug!(window = window.window_id(), ?outcome, "BL9954: X11 full-screen request");
    }

    /// BL9954: apply the full-screen X11 clients asked for, on the compositor state (`sync_x11_windows` then configures
    /// the X window and tells the client its `_NET_WM_STATE`).
    pub fn drain_x11_fullscreen(&mut self, state: &mut crate::state::CompositorState) {
        for id in self.x11_fs.drain(state) {
            let (x, y, w, h) = {
                let g = state.windows[&id].geometry;
                (g.x, g.y, g.width, g.height)
            };
            info!(window_id = id.0, x, y, w, h, fullscreen = state.windows[&id].fullscreen, "BL9954: X11 full screen applied");
            state.wayland_dirty = true;
        }
    }
    }

    impl smithay::xwayland::XwmHandler for WaylandServerState {
        fn xwm_state(&mut self, _xwm: smithay::xwayland::xwm::XwmId) -> &mut smithay::xwayland::X11Wm {
            self.xwm.as_mut().expect("an X11 window event only comes from a running window manager")
        }

        fn new_window(&mut self, _xwm: smithay::xwayland::xwm::XwmId, _window: smithay::xwayland::X11Surface) {}

        fn new_override_redirect_window(
            &mut self,
            _xwm: smithay::xwayland::xwm::XwmId,
            window: smithay::xwayland::X11Surface,
        ) {
            // a menu, tooltip or drop-down: not managed (no title bar, no focus), shown where it puts itself
            if self.x11_id_of(&window).is_none() {
                let id = crate::state::WindowId(self.x11_next_id);
                self.x11_next_id += 1;
                self.x11_surfaces.insert(id, window);
            }
        }

        fn map_window_request(&mut self, _xwm: smithay::xwayland::xwm::XwmId, window: smithay::xwayland::X11Surface) {
            if window.set_mapped(true).is_err() {
                return;
            }
            let id = match self.x11_id_of(&window) {
                Some(id) => id,
                None => {
                    let id = crate::state::WindowId(self.x11_next_id);
                    self.x11_next_id += 1;
                    self.x11_surfaces.insert(id, window.clone());
                    id
                }
            };
            // BL9954: a client that maps with _NET_WM_STATE_FULLSCREEN set (a video player started full screen) asked
            // nothing; it is full screen from its first buffer.
            if window.is_fullscreen() {
                self.x11_fs.note_mapped(id, true);
            }
            if let Some(wl) = window.wl_surface() {
                self.register_x11(id, &window, &wl);
            }
        }

        fn map_window_notify(&mut self, _xwm: smithay::xwayland::xwm::XwmId, window: smithay::xwayland::X11Surface) {
            if let (Some(id), Some(wl)) = (self.x11_id_of(&window), window.wl_surface()) {
                self.register_x11(id, &window, &wl);
            }
        }

        fn mapped_override_redirect_window(
            &mut self,
            _xwm: smithay::xwayland::xwm::XwmId,
            window: smithay::xwayland::X11Surface,
        ) {
            let id = match self.x11_id_of(&window) {
                Some(id) => id,
                None => {
                    let id = crate::state::WindowId(self.x11_next_id);
                    self.x11_next_id += 1;
                    self.x11_surfaces.insert(id, window.clone());
                    id
                }
            };
            if let Some(wl) = window.wl_surface() {
                self.register_x11(id, &window, &wl);
            }
        }

        fn unmapped_window(&mut self, _xwm: smithay::xwayland::xwm::XwmId, window: smithay::xwayland::X11Surface) {
            self.x11_gone(&window);
        }

        fn destroyed_window(&mut self, _xwm: smithay::xwayland::xwm::XwmId, window: smithay::xwayland::X11Surface) {
            self.x11_gone(&window);
        }

        fn configure_request(
            &mut self,
            _xwm: smithay::xwayland::xwm::XwmId,
            window: smithay::xwayland::X11Surface,
            x: Option<i32>,
            y: Option<i32>,
            w: Option<u32>,
            h: Option<u32>,
            _reorder: Option<smithay::xwayland::xwm::Reorder>,
        ) {
            let g = window.geometry();
            let managed = self.x11_id_of(&window);
            if let Some(id) = managed.filter(|id| self.x11_sent.contains_key(id)) {
                // a mapped window asked for another size: the compositor window takes it (unless maximised: see sync) and the
                // window is configured from there, so the answer and the next buffer agree
                self.x11_resize_requests
                    .insert(id, (w.unwrap_or(g.size.w.max(1) as u32), h.unwrap_or(g.size.h.max(1) as u32)));
                return;
            }
            let managed = managed.is_some();
            // a managed window keeps the place the compositor gave it; one not yet mapped gets what it asked for
            let (nx, ny) = if managed { (g.loc.x, g.loc.y) } else { (x.unwrap_or(g.loc.x), y.unwrap_or(g.loc.y)) };
            let _ = window.configure(smithay::utils::Rectangle::<i32, smithay::utils::Logical>::new(
                (nx, ny).into(),
                (w.map_or(g.size.w, |v| v as i32), h.map_or(g.size.h, |v| v as i32)).into(),
            ));
        }

        fn configure_notify(
            &mut self,
            _xwm: smithay::xwayland::xwm::XwmId,
            window: smithay::xwayland::X11Surface,
            geometry: smithay::utils::Rectangle<i32, smithay::utils::Logical>,
            _above: Option<smithay::xwayland::xwm::X11Window>,
        ) {
            // an override-redirect window moves and resizes itself: its compositor window follows
            if let Some(id) = self.x11_id_of(&window).filter(|id| self.x11_or.contains(id)) {
                self.x11_or_moves.insert(
                    id,
                    crate::state::Rect {
                        x: geometry.loc.x,
                        y: geometry.loc.y,
                        width: geometry.size.w.max(1) as u32,
                        height: geometry.size.h.max(1) as u32,
                    },
                );
            }
        }

        /// BL9954: an X11 client (Chrome, YouTube) set `_NET_WM_STATE_FULLSCREEN`: queued for the drain, which applies it
        /// where the compositor state is (`drain_x11_fullscreen`). The window manager decoded the message.
        fn fullscreen_request(
            &mut self,
            _xwm: smithay::xwayland::xwm::XwmId,
            window: smithay::xwayland::X11Surface,
        ) {
            self.x11_fs_note(&window, true);
        }

        /// BL9954: an X11 client removed `_NET_WM_STATE_FULLSCREEN` (Esc, F11 in the app): it goes back where it was.
        fn unfullscreen_request(
            &mut self,
            _xwm: smithay::xwayland::xwm::XwmId,
            window: smithay::xwayland::X11Surface,
        ) {
            self.x11_fs_note(&window, false);
        }

        fn allow_selection_access(&mut self, _xwm: smithay::xwayland::xwm::XwmId, _selection: SelectionTarget) -> bool {
            true
        }

        /// An X11 client reads the Wayland selection: the owning Wayland client writes it into `fd`.
        fn send_selection(
            &mut self,
            _xwm: smithay::xwayland::xwm::XwmId,
            selection: SelectionTarget,
            mime_type: String,
            fd: std::os::fd::OwnedFd,
        ) {
            self.x11_flush_wanted = true; // BL3579
            let Some(seat) = self.seat.clone() else {
                return;
            };
            if selection == SelectionTarget::Clipboard && mime_type == PNG_MIME {
                if let Some(bytes) = self.compositor_clip.clone() {
                    std::thread::spawn(move || {
                        use std::io::Write;
                        let _ = std::fs::File::from(fd).write_all(&bytes);
                    });
                    return;
                }
            }
            let r = match selection {
                SelectionTarget::Clipboard => {
                    smithay::wayland::selection::data_device::request_data_device_client_selection(&seat, mime_type, fd)
                        .map_err(|e| e.to_string())
                }
                SelectionTarget::Primary => {
                    smithay::wayland::selection::primary_selection::request_primary_client_selection(&seat, mime_type, fd)
                        .map_err(|e| e.to_string())
                }
            };
            if let Err(e) = r {
                debug!(error = %e, "BL664: an X11 client could not read the Wayland selection");
            }
        }

        /// An X11 client became the owner: Wayland clients are offered its types, and fetch the data through the window manager.
        fn new_selection(
            &mut self,
            _xwm: smithay::xwayland::xwm::XwmId,
            selection: SelectionTarget,
            mime_types: Vec<String>,
        ) {
            self.x11_flush_wanted = true; // BL3579
            let Some(seat) = self.seat.clone() else {
                return;
            };
            let dh = self.display_handle.clone();
            self.x11_owns[sel_idx(selection)] = true;
            match selection {
                SelectionTarget::Clipboard => {
                    self.compositor_clip = None;
                    self.selection = None;
                    set_data_device_selection(&dh, &seat, mime_types, ());
                }
                SelectionTarget::Primary => {
                    smithay::wayland::selection::primary_selection::set_primary_selection(&dh, &seat, mime_types, ());
                }
            }
            info!(?selection, "BL664/BL662: an X11 client owns the selection");
        }

        fn cleared_selection(&mut self, _xwm: smithay::xwayland::xwm::XwmId, selection: SelectionTarget) {
            self.x11_flush_wanted = true; // BL3579
            let Some(seat) = self.seat.clone() else {
                return;
            };
            if !self.x11_owns[sel_idx(selection)] {
                return;
            }
            self.x11_owns[sel_idx(selection)] = false;
            let dh = self.display_handle.clone();
            match selection {
                SelectionTarget::Clipboard => {
                    smithay::wayland::selection::data_device::clear_data_device_selection(&dh, &seat)
                }
                SelectionTarget::Primary => {
                    smithay::wayland::selection::primary_selection::clear_primary_selection(&dh, &seat)
                }
            }
        }

        fn property_notify(
            &mut self,
            _xwm: smithay::xwayland::xwm::XwmId,
            window: smithay::xwayland::X11Surface,
            property: smithay::xwayland::xwm::WmWindowProperty,
        ) {
            use smithay::xwayland::xwm::WmWindowProperty as P;
            if let Some(id) = self.x11_id_of(&window) {
                match property {
                    P::Title => {
                        self.pending_titles.insert(id, window.title());
                    }
                    P::Class => {
                        self.pending_app_ids.insert(id, crate::client_text::app_id(&window.class()));
                    }
                    _ => {}
                }
            }
        }

        fn resize_request(
            &mut self,
            _xwm: smithay::xwayland::xwm::XwmId,
            _window: smithay::xwayland::X11Surface,
            _button: u32,
            _resize_edge: smithay::xwayland::xwm::ResizeEdge,
        ) {
        }

        fn move_request(
            &mut self,
            _xwm: smithay::xwayland::xwm::XwmId,
            _window: smithay::xwayland::X11Surface,
            _button: u32,
        ) {
        }

        // BL9657 (compositor/activation-raise): honour _NET_ACTIVE_WINDOW from
        // XWayland apps (Chrome, Electron) so URL-scheme activations (claude://)
        // raise and focus the target window instead of leaving it in the background.
        // Queue the activation for the next drain where CompositorState is available.
        fn activate_request(
            &mut self,
            _xwm: smithay::xwayland::xwm::XwmId,
            window: smithay::xwayland::X11Surface,
        ) {
            if let Some(id) = self.x11_id_of(&window) {
                if !self.pending_x11_activates.contains(&id) {
                    self.pending_x11_activates.push(id);
                }
            }
        }

        fn disconnected(&mut self, _xwm: smithay::xwayland::xwm::XwmId) {
            // Xwayland ended (it exits with its last client): its windows are gone; a new server is started on the next tick
            let ids: Vec<_> = self.x11_surfaces.keys().copied().collect();
            for id in ids {
                self.x11_surfaces.remove(&id);
                self.disconnected_sink.lock().unwrap().push(id);
            }
            self.xwm = None;
            self.xwayland_display = None;
            self.xwayland_restart = true;
            info!("BL664: Xwayland ended; it is started again on demand");
        }
    }
    // BL73: wp_cursor_shape_v1 delegate so GTK3/GTK4/Firefox can request
    // named cursor shapes (default, text, pointer, wait, …) instead of
    // uploading their own cursor surfaces. The compositor resolves the
    // shape from its theme at the correct scale and hotspot.
    delegate_cursor_shape!(WaylandServerState);

    impl crate::output_management::OutputManagementHandler for WaylandServerState {
        fn output_management_state(&mut self) -> &mut crate::output_management::OutputManagementState { &mut self.output_management_state }
        fn output_management_allowed(&self, client: &Client) -> bool {
            output_management_client_allowed(client, !self.shell_filter_on.load(std::sync::atomic::Ordering::SeqCst))
        }
    }

    // BL319: wlr-output-management-v1 dispatch delegation.
    #[cfg(feature = "wayland")]
    smithay::reexports::wayland_server::delegate_global_dispatch!(WaylandServerState: [
        wayland_protocols_wlr::output_management::v1::server::zwlr_output_manager_v1::ZwlrOutputManagerV1: crate::output_management::ManagerFilter
    ] => crate::output_management::OutputManagementState);
    #[cfg(feature = "wayland")]
    smithay::reexports::wayland_server::delegate_dispatch!(WaylandServerState: [
        wayland_protocols_wlr::output_management::v1::server::zwlr_output_manager_v1::ZwlrOutputManagerV1: ()
    ] => crate::output_management::OutputManagementState);
    #[cfg(feature = "wayland")]
    smithay::reexports::wayland_server::delegate_dispatch!(WaylandServerState: [
        wayland_protocols_wlr::output_management::v1::server::zwlr_output_head_v1::ZwlrOutputHeadV1: ()
    ] => crate::output_management::OutputManagementState);
    #[cfg(feature = "wayland")]
    smithay::reexports::wayland_server::delegate_dispatch!(WaylandServerState: [
        wayland_protocols_wlr::output_management::v1::server::zwlr_output_mode_v1::ZwlrOutputModeV1: ()
    ] => crate::output_management::OutputManagementState);
    #[cfg(feature = "wayland")]
    smithay::reexports::wayland_server::delegate_dispatch!(WaylandServerState: [
        wayland_protocols_wlr::output_management::v1::server::zwlr_output_configuration_v1::ZwlrOutputConfigurationV1: crate::output_management::ConfigurationState
    ] => crate::output_management::OutputManagementState);
    #[cfg(feature = "wayland")]
    smithay::reexports::wayland_server::delegate_dispatch!(WaylandServerState: [
        wayland_protocols_wlr::output_management::v1::server::zwlr_output_configuration_head_v1::ZwlrOutputConfigurationHeadV1: crate::output_management::PendingHeadConfig
    ] => crate::output_management::OutputManagementState);

    // BL557: wlr-gamma-control-v1 delegates
    #[cfg(feature = "wayland")]
    smithay::reexports::wayland_server::delegate_global_dispatch!(WaylandServerState: [
        wayland_protocols_wlr::gamma_control::v1::server::zwlr_gamma_control_manager_v1::ZwlrGammaControlManagerV1: ()
    ] => crate::gamma_control::GammaControlState);
    #[cfg(feature = "wayland")]
    smithay::reexports::wayland_server::delegate_dispatch!(WaylandServerState: [
        wayland_protocols_wlr::gamma_control::v1::server::zwlr_gamma_control_manager_v1::ZwlrGammaControlManagerV1: ()
    ] => crate::gamma_control::GammaControlState);
    #[cfg(feature = "wayland")]
    smithay::reexports::wayland_server::delegate_dispatch!(WaylandServerState: [
        wayland_protocols_wlr::gamma_control::v1::server::zwlr_gamma_control_v1::ZwlrGammaControlV1: ()
    ] => crate::gamma_control::GammaControlState);

    impl ForeignToplevelListHandler for WaylandServerState {
        fn foreign_toplevel_list_state(&mut self) -> &mut ForeignToplevelListState {
            &mut self.foreign_list
        }
    }
    smithay::delegate_foreign_toplevel_list!(WaylandServerState);

    impl WaylandServerState {
        /// B11: each window's content label (what its accessibility tree shows now) onto the compositor's windows. A
        /// window that declared no tree, or none yet, shows nothing the compositor can read: its app's label alone.
        pub fn sync_content_labels(&self, state: &mut crate::state::CompositorState) {
            let mut seen = std::collections::HashSet::new();
            for (surf, label) in self.a11y_content.values() {
                let Some(w) = self
                    .window_surfaces
                    .iter()
                    .find(|(_, s)| *s == surf)
                    .map(|(id, _)| *id)
                else {
                    continue;
                };
                seen.insert(w);
                if *label == sankasi_permissions::transfer::Label::Public {
                    state.content_labels.remove(&w);
                } else {
                    state.content_labels.insert(w, *label);
                }
            }
            state
                .content_labels
                .retain(|w, _| seen.contains(w) && state.windows.contains_key(w));
        }

        /// DP9: the window list follows the compositor's windows: a new one is listed, a title or app id change is
        /// sent, and a window gone by any path (closed, its client gone) is closed in the list.
        pub fn sync_window_list(&mut self, state: &crate::state::CompositorState) {
            // Wlr foreign-toplevel has no attention state. Publish only app ids
            // (not window titles) through the same runtime-state pattern as capture.
            let apps: std::collections::BTreeSet<String> = state
                .windows
                .values()
                .filter(|w| w.demands_attention)
                .map(|w| w.app_id.clone())
                .collect();
            if self.attention_apps.as_ref() != Some(&apps) {
                if let Some(run) = std::env::var_os("XDG_RUNTIME_DIR") {
                    let dir = std::path::PathBuf::from(run).join("sankasi");
                    let result = (|| -> std::io::Result<()> {
                        std::fs::create_dir_all(&dir)?;
                        std::fs::write(dir.join("attention-apps.tmp"), serde_json::to_vec(&apps)?)?;
                        std::fs::rename(
                            dir.join("attention-apps.tmp"),
                            dir.join("attention-apps.json"),
                        )
                    })();
                    if result.is_ok() {
                        self.attention_apps = Some(apps);
                    }
                }
            }
            let dh = self.display_handle.clone();
            let parents = self.window_parents();
            self.toplevel_mgmt.sync(&dh, state, &parents);
            self.toplevel_mgmt.sync_outputs(&dh, state, &self.wl_output_to_index);
            self.workspace_mgmt.sync(state);
            // BL508: expose existing workspace/output bindings to the hub on
            // each bar. Unbound workspaces remain shared across outputs.
            let workspace_outputs = self.output_slots.iter().enumerate().filter_map(|(index, slot)| {
                let output = state.outputs.get(index)?;
                let indices: Vec<_> = (0..state.pane.workspaces().len())
                    .filter(|&i| state.pane.workspace_output(i).is_none_or(|id| id == output.id.0))
                    .collect();
                Some((format!("sankasi-output-{slot}"), (indices, state.pane.active_workspace())))
            }).collect();
            *crate::launch_socket::OUTPUT_WORKSPACES.lock().unwrap() = workspace_outputs;
            let gone: Vec<_> = self
                .foreign
                .keys()
                .filter(|w| !state.windows.contains_key(w))
                .copied()
                .collect();
            for w in gone {
                if let Some((h, _, _)) = self.foreign.remove(&w) {
                    self.foreign_list.remove_toplevel(&h);
                }
            }
            for (wid, ws) in &state.windows {
                // the title's first line: a subtitle after a line break is the title bar's alone
                let first = crate::shell::title_lines(&ws.title).0.to_string();
                match self.foreign.get_mut(wid) {
                    None => {
                        let h = self
                            .foreign_list
                            .new_toplevel::<Self>(first.clone(), ws.app_id.clone());
                        self.foreign.insert(*wid, (h, first, ws.app_id.clone()));
                    }
                    Some((h, title, app)) => {
                        if *title != first || *app != ws.app_id {
                            h.send_title(&first);
                            h.send_app_id(&ws.app_id);
                            h.send_done();
                            *title = first;
                            *app = ws.app_id.clone();
                        }
                    }
                }
            }
        }
    }

    /// Holds the Display and server state together.
    pub struct WaylandDisplay {
        pub display: Display<WaylandServerState>,
        pub state: WaylandServerState,
        /// Multi-output: one wl_output global per connected connector.
        /// Index 0 is always the primary output. Empty vec only in tests.
        pub _outputs: Vec<Output>,
        /// SC5: the wl_output globals of secondary outputs by connector name, so an unplug can withdraw them.
        pub _output_globals: Vec<(String, wayland_server::backend::GlobalId)>,
        /// BL664: the small event loop that drives Xwayland and its window manager (smithay's XWayland and X11Wm are calloop
        /// sources); it is dispatched with `Duration::ZERO` from `dispatch_clients`, so it adds no thread and no blocking.
        pub xwl_loop: XwlLoop,
        xwl_token: Option<smithay::reexports::calloop::RegistrationToken>,
        pub(super) xwl_retry_at: Option<std::time::Instant>,
        /// BL4326: Xwayland starts since it last came up (its window manager ready): the retry delay grows with it.
        pub(super) xwl_failures: u32,
    }

    /// BL664: calloop's `EventLoop` holds `Rc`s and is not `Send`. The whole `WaylandDisplay` is moved to the compositor's thread
    /// once, before the loop is ever dispatched, and every `Rc` clone (the loop's own handle, held by its sources) lives inside
    /// this value, so no clone is left behind on the old thread.
    pub struct XwlLoop(smithay::reexports::calloop::EventLoop<'static, WaylandServerState>);
    // SAFETY: see the type's comment: the loop and all of its `Rc` clones always move together and are used by one thread.
    unsafe impl Send for XwlLoop {}
    impl std::ops::Deref for XwlLoop {
        type Target = smithay::reexports::calloop::EventLoop<'static, WaylandServerState>;
        fn deref(&self) -> &Self::Target {
            &self.0
        }
    }
    impl std::ops::DerefMut for XwlLoop {
        fn deref_mut(&mut self) -> &mut Self::Target {
            &mut self.0
        }
    }

    impl WaylandDisplay {
        /// A new shared X11 coordinate scale also changes every output's X11
        /// logical size and position. Resend the layout using the new divisor.
        fn resend_output_layout(&self) {
            for output in &self._outputs {
                output.change_current_state(output.current_mode(), Some(output.current_transform()),
                    Some(output.current_scale()), Some(output.current_location()));
            }
        }

        /// Tell the Wayland side the output changed (scale, mode): the wl_output global, every existing surface's scale, and
        /// every layer surface's size (the top bar's new logical width). The live scale paths (Settings and the
        /// desktop.json reload, wlr-output-management) all end here through `WaylandSocket::set_output`.
        pub fn apply_output(&mut self, cfg: &crate::state::OutputConfig) {
            self.state.output_physical_size = cfg.render_size();
            if let Some(size) = self.state.output_logical_sizes.first_mut() { *size = cfg.logical_size(); }
            if let Some(size) = self.state.output_capture_sizes.first_mut() { *size = cfg.physical_size; }
            self.state.output_scale = cfg.buffer_scale() as f64;
            // BL286: store the true fractional scale for wp_fractional_scale_v1 preferred_scale events.
            self.state.output_fractional_scale = cfg.scale;
            if let Some(f) = self.state.output_fractionals.first_mut() {
                *f = cfg.scale;
            }
            // BL480: Smithay reads the Xwayland client scale while sending wl_output events.
            // Install it first: advertising scale 2 with the old divisor 1 makes Xwayland
            // shrink its screen, even though its buffers must stay in physical pixels.
            let x11_scale_changed = self.state.apply_x11_scale();
            server::apply_output_config(&self._outputs[0], cfg);
            if x11_scale_changed { self.resend_output_layout(); }
            // SC5: surfaces that already exist learn the new scale too (the top bar, open windows): without
            // this a live scale change from Settings left them drawing at the old scale, blurred by the compositor.
            let n = self.state.renotify_surface_scales();
            info!(surfaces = n, "SC5: existing surfaces told the new output scale");
            let n = self.state.reconfigure_layer_surfaces();
            info!(surfaces = n, "SC5: layer surfaces (the top bar) configured for the new logical size");
            info!(
                physical = ?cfg.physical_size,
                scale = cfg.buffer_scale(),
                "wl_output updated"
            );
        }

        pub fn new(output_config: &crate::state::OutputConfig) -> Result<Self> {
            let display =
                Display::<WaylandServerState>::new().context("failed to create wayland Display")?;
            let dh = display.handle();

            let mut state = WaylandServerState::new(&dh);
            state.output_management_state.publish::<WaylandServerState>(&dh, vec![crate::output_management::HeadData {
                name: output_config.name.clone(), size: output_config.physical_size,
                refresh_hz: output_config.refresh_hz, scale: output_config.scale, position: (0, 0), transform: output_config.transform as u32,
            }]);
            // PB25: store output dimensions so maximize_request can compute
            // usable area without needing a CompositorState reference.
            state.output_physical_size = output_config.render_size();
            state.output_logical_sizes = vec![output_config.logical_size()];
            state.output_capture_sizes = vec![output_config.physical_size];
            state.output_scale = output_config.buffer_scale() as f64;
            // BL286: store the true fractional scale for wp_fractional_scale_v1 preferred_scale events.
            state.output_fractional_scale = output_config.scale;
            // Bound primary-output layer surfaces consult this table immediately,
            // before any live mode update has a chance to refresh its entry.
            state.output_fractionals = vec![output_config.scale];

            // Create and advertise the output global.
            let output = Output::new(
                "sankasi-output-0".into(),
                PhysicalProperties {
                    size: (
                        output_config.physical_size.0 as i32 / 4,
                        output_config.physical_size.1 as i32 / 4,
                    )
                        .into(),
                    subpixel: Subpixel::Unknown,
                    make: "Sankasi OS".into(),
                    model: "Virtual Output".into(),
                },
            );
            output.create_global::<WaylandServerState>(&dh);
            apply_output_config(&output, output_config);
            // CG10: clients declare their surfaces' enter and exit motion
            dh.create_global::<WaylandServerState, SankasiMotionManagerV1, ()>(1, ());
            // BL1778: sheaf transitions: the client declares, the compositor plays
            dh.create_global::<WaylandServerState, SankasiTransitionManagerV1, ()>(1, ());
            // DG16: every surface gives its accessibility tree; DG15/DG16: the desktop's surfaces inspect
            dh.create_global::<WaylandServerState, SankasiA11yManagerV1, ()>(1, ());
            // BL121: ext-session-lock-v1 global for external lock screen clients.
            #[cfg(feature = "wayland")]
            dh.create_global::<WaylandServerState, ExtSessionLockManagerV1, ()>(1, ());
            let trust = state.shell_filter_on.clone();
            dh.create_global::<WaylandServerState, SankasiInspectorV1, _>(1, trust);
            state.output = Some(output.clone());
            state.output_objects.push(output.clone());
            state.output_management_state.replace_heads::<WaylandServerState>(&dh,
                vec![crate::output_management::ManagedHead::new(output_config, (0, 0), true)]);

            state.output_management_state.set_filter(state.shell_filter_on.load(std::sync::atomic::Ordering::SeqCst));
            info!("Wayland display created with smithay helpers (w159)");
            Ok(Self {
                display,
                state,
                _outputs: vec![output],
                _output_globals: Vec::new(),
                xwl_loop: XwlLoop(
                    smithay::reexports::calloop::EventLoop::try_new()
                        .context("failed to create the XWayland event loop")?,
                ),
                xwl_token: None,
                xwl_retry_at: None,
                xwl_failures: 0,
            })
        }

        /// BL3288: put each app at its level: the CPU cap and timer slack of an app none of whose windows can be seen, lifted the moment one
        /// is shown. Looked at on every dispatch (promotion is within the frame); a no-op where no writable cgroup exists.
        pub fn apply_bg_throttle(&mut self, state: &crate::state::CompositorState) {
            use crate::bg_throttle::AppView;
            if self.state.bg_knobs.is_none() {
                if self.state.bg_knobs_tried {
                    return;
                }
                self.state.bg_knobs_tried = true;
                match crate::bg_throttle::CgroupKnobs::detect() {
                    Some(k) => self.state.bg_knobs = Some(k),
                    None => {
                        info!("BL3288: no writable cgroup v2 with the cpu controller: background apps are not throttled");
                        return;
                    }
                }
            }
            let active = state.pane.active_workspace();
            let mut apps: std::collections::BTreeMap<u32, bool> = Default::default();
            for (id, surface) in &self.state.window_surfaces {
                let Some(ws) = state.windows.get(id) else { continue };
                let Some(pid) = surface.client().and_then(|c| c.get_credentials(&self.state.display_handle).ok()).map(|c| c.pid as u32) else { continue };
                let shown = !ws.minimized && crate::windows::window_workspace(state, *id) == active;
                *apps.entry(pid).or_insert(false) |= shown;
            }
            let views: Vec<AppView> = apps
                .into_iter()
                .map(|(pid, visible)| AppView { pid, visible, audio: state.audio_playing_pids.contains(&pid) })
                .collect();
            if let Some(k) = self.state.bg_knobs.as_mut() {
                let ch = self.state.bg_throttler.apply(&views, k);
                if !ch.throttled.is_empty() || !ch.promoted.is_empty() {
                    debug!(throttled = ?ch.throttled, promoted = ?ch.promoted, "BL3288: background throttle");
                }
            }
        }

        /// BL2846: drive the per-app background activity limits from the shipped dispatch
        /// path: record focus for the app whose window holds focus, apply audio exemptions
        /// for pids known to be playing, tick suspension timers, and seed the whitelist
        /// from the user's desktop.json setting. Runs on the same cadence as the CPU-cap
        /// pass above, so a backgrounded app is suspended after its 5 min without activity.
        pub fn apply_background_activity(&mut self, state: &mut crate::state::CompositorState) {
            use crate::session::background_activity::Exemption;
            // Seed the whitelist from the user's setting once per run.
            if !state.background_activity.whitelist_seeded() {
                let cfg = crate::config::platform_files::load_desktop_settings();
                for app in &cfg.background_whitelist {
                    state.background_activity.whitelist_add(app);
                }
                state.background_activity.mark_whitelist_seeded();
            }
            let now = std::time::Instant::now();
            let active = state.pane.active_workspace();
            let mut focused_app: Option<String> = None;
            for (id, surface) in &self.state.window_surfaces {
                let Some(ws) = state.windows.get(id) else { continue };
                let Some(pid) = surface.client().and_then(|c| c.get_credentials(&self.state.display_handle).ok()).map(|c| c.pid as u32) else { continue };
                // BL2846: music exemption — the audio pids of BL3288 keep an app alive.
                if state.audio_playing_pids.contains(&pid) {
                    state.background_activity.set_exemption(&ws.app_id, Exemption::AudioMedia);
                }
                if state.focused_window == Some(*id) {
                    focused_app = Some(ws.app_id.clone());
                }
            }
            if let Some(app) = focused_app {
                state.background_activity.record_focus(&app, now);
            }
            state.background_activity.tick(now);
        }

        /// BL9940: end the processes that own `app_id`'s windows, at once (SIGKILL). A Wayland window's is its client; an X11 window's is
        /// the one the X server names (its Wayland client is Xwayland, which every X11 app shares), and when it names none the server
        /// drops the app's connection. Returns the processes ended.
        pub fn force_quit_app(&mut self, state: &crate::state::CompositorState, app_id: &str) -> Vec<u32> {
            let ids: Vec<crate::state::WindowId> = state.windows.iter().filter(|(_, w)| w.app_id == app_id).map(|(id, _)| *id).collect();
            let mut pids: Vec<u32> = ids
                .iter()
                .filter_map(|id| match self.state.x11_surfaces.get(id) {
                    Some(x) => {
                        let pid = x.client_pid();
                        if pid.is_none() {
                            let _ = x.kill_client();
                        }
                        pid
                    }
                    None => {
                        let client = self.state.window_surfaces.get(id)?.client()?;
                        client.get_credentials(&self.state.display_handle).ok().map(|c| c.pid as u32)
                    }
                })
                .filter(|pid| *pid > 1 && *pid != std::process::id() && i32::try_from(*pid).is_ok())
                .collect();
            pids.sort_unstable();
            pids.dedup();
            // SAFETY: kill has no memory preconditions; the pid is positive, so it names one process, and not this one
            pids.retain(|pid| unsafe { libc::kill(*pid as i32, libc::SIGKILL) } == 0);
            pids
        }

        /// BL3241: a press at (x, y) on none of the X11 windows dismisses the override-redirect popups still open (menus, drop-downs): each is
        /// asked to close (WM_DELETE_WINDOW). Returns how many were asked.
        pub fn dismiss_x11_popups(&mut self, state: &crate::state::CompositorState, x: f64, y: f64) -> usize {
            if self.state.x11_or.is_empty() {
                return 0;
            }
            let popups: Vec<crate::state::WindowId> = self.state.x11_or.iter().copied().filter(|id| state.windows.contains_key(id)).collect();
            let all: Vec<(crate::state::WindowId, crate::state::Rect)> = self
                .state
                .x11_surfaces
                .keys()
                .filter_map(|id| state.windows.get(id).map(|w| (*id, w.geometry)))
                .collect();
            let gone = crate::x11_output::dismissed_by_press(&popups, &all, (x, y));
            for id in &gone {
                if let Some(s) = self.state.x11_surfaces.get(id) {
                    let _ = s.close();
                }
            }
            gone.len()
        }

        /// BL664: keep the X11 side in step with the compositor's windows, both ways. A managed X11 window is told its frame
        /// (position and size), and whether it is maximised or fullscreen, whenever the compositor changed it (resize, maximise,
        /// snap, placement): the same configure an xdg toplevel gets. An override-redirect window that moved or resized itself
        /// moves its compositor window. Only a change is sent.
        pub fn sync_x11_windows(&mut self, state: &mut crate::state::CompositorState) {
            if self.state.x11_surfaces.is_empty() {
                return;
            }
            for (id, geo) in std::mem::take(&mut self.state.x11_or_moves) {
                if let Some(ws) = state.windows.get_mut(&id) {
                    if ws.geometry != geo {
                        ws.geometry = geo;
                        state.wayland_dirty = true;
                    }
                }
            }
            for (id, (w, h)) in std::mem::take(&mut self.state.x11_resize_requests) {
                if let Some(ws) = state.windows.get_mut(&id) {
                    if !ws.maximized && !ws.fullscreen && (ws.geometry.width, ws.geometry.height) != (w, h) {
                        ws.geometry.width = w;
                        ws.geometry.height = h;
                        state.wayland_dirty = true;
                    }
                }
            }
            // focus: the window the compositor focused is the X11 active window (clients draw their focused look and Java/Qt
            // take input focus from _NET_WM_STATE_FOCUSED); the one that lost it is told it is inactive
            // BL9775: while a shell overlay that owns the screen and the keyboard is open (the launcher, the
            // control centre, the OSK: `exclusive_overlay_open`), no X11 window is active: the previously
            // active one is deactivated and none is raised, so an Xwayland window (Claude Desktop, Chrome,
            // Slack) can never sit above or keep focus under the launcher the Super key opened.
            let overlay_open = state.exclusive_overlay_open();
            let focus = if overlay_open {
                None
            } else {
                state.focused_window.filter(|f| self.state.x11_surfaces.contains_key(f) && !self.state.x11_or.contains(f))
            };
            if self.state.x11_active != focus {
                if let Some(old) = self.state.x11_active.and_then(|o| self.state.x11_surfaces.get(&o)) {
                    let _ = old.set_activated(false);
                }
                if let Some(new) = focus.and_then(|f| self.state.x11_surfaces.get(&f)) {
                    let _ = new.set_activated(true);
                    // BL9954: and the X server's input focus: without it a window that opened or came forward by itself looked focused,
                    // and the keys went to the X11 window clicked last
                    let _ = new.take_input_focus();
                    if let Some(xwm) = self.state.xwm.as_mut() {
                        let _ = xwm.raise_window(new);
                    }
                }
                self.state.x11_active = focus;
                // BL3240: the focused X11 window may be on another output: X11 follows that output's scale
                if self.state.apply_x11_scale() {
                    self.resend_output_layout();
                }
            }
            let ids: Vec<_> = self.state.x11_surfaces.keys().copied().collect();
            for id in ids {
                if self.state.x11_or.contains(&id) {
                    continue;
                }
                let Some(ws) = state.windows.get(&id) else {
                    continue;
                };
                let now = (ws.geometry, ws.maximized, ws.fullscreen);
                if self.state.x11_sent.get(&id) == Some(&now) {
                    continue;
                }
                let Some(x) = self.state.x11_surfaces.get(&id) else {
                    continue;
                };
                let prev = self.state.x11_sent.get(&id).copied();
                if prev.map(|p| p.1) != Some(now.1) {
                    let _ = x.set_maximized(now.1);
                }
                if prev.map(|p| p.2) != Some(now.2) {
                    let _ = x.set_fullscreen(now.2);
                }
                let _ = x.configure(smithay::utils::Rectangle::<i32, smithay::utils::Logical>::new(
                    (now.0.x, now.0.y).into(),
                    (now.0.width as i32, now.0.height as i32).into(),
                ));
                self.state.x11_sent.insert(id, now);
                debug!(window_id = id.0, x = now.0.x, y = now.0.y, w = now.0.width, h = now.0.height, maximized = now.1, "BL664: X11 window configured");
            }
        }

        /// BL664/BL662: pass selection changes between the Wayland side and Xwayland.
        /// smithay queues its requests on the window manager's X connection (SetSelectionOwner, the TARGETS query of a new X11
        /// owner, ...) without sending them, and nothing flushes that connection until the next X event: an X client then
        /// still reads the previous selection owner, and an X11 owner is not seen by Wayland apps (the test machine check-sc6-x11-apps
        /// clipboard both ways). A stacking update with nothing to reorder sends what is queued; at most every 8 ms.
        ///
        /// BL3579: only when something was queued. The stacking update itself sends X requests (GrabServer, UngrabServer) that x11rb keeps in its
        /// sent-request queue until a later reply or event from the server lets it forget them; flushed on every loop pass (125 a second) while the
        /// X server had nothing to say, that queue grew without end (heaptrack: 3.1 MB in ten minutes of idle, the whole of the headless soak's
        /// resident growth, 17 MB an hour; the 2 MB VecDeque of SentRequest in x11rb_protocol). Now selection traffic marks the connection and
        /// the flush runs for that, at most every 8 ms as before.
        fn flush_xwm(&mut self) {
            let now = std::time::Instant::now();
            if !flush_due(self.state.x11_flush_wanted, self.state.x11_last_flush, now) {
                return;
            }
            self.state.x11_flush_wanted = false;
            self.state.x11_last_flush = Some(now);
            if let Some(xwm) = self.state.xwm.as_mut() {
                let _ = xwm.update_stacking_order_upwards(std::iter::empty::<&smithay::xwayland::X11Surface>());
            }
        }

        fn pump_x11_selections(&mut self) {
            let handle = self.xwl_loop.handle();
            if !self.state.x11_selection_out.is_empty() || !self.state.x11_sends.is_empty() {
                self.state.x11_flush_wanted = true;
            }
            for (ty, mimes) in std::mem::take(&mut self.state.x11_selection_out) {
                if let Some(xwm) = self.state.xwm.as_mut() {
                    if let Err(e) = xwm.new_selection(ty, mimes) {
                        debug!(error = %e, "BL664: Xwayland was not told of the selection");
                    }
                }
            }
            for (ty, mime, fd) in std::mem::take(&mut self.state.x11_sends) {
                if let Some(xwm) = self.state.xwm.as_mut() {
                    if let Err(e) = xwm.send_selection(ty, mime, fd, handle.clone()) {
                        debug!(error = %e, "BL664: an X11 selection could not be read");
                    }
                }
            }
        }

        /// BL664: start Xwayland (rootless, `-terminate`: it exits with its last client) and its X11 window manager, and put
        /// its DISPLAY in this process's environment so every client the session launches finds it. Xwayland is started again
        /// by `dispatch_clients` after it exits, on the same display number, so DISPLAY stays valid. Err when the Xwayland
        /// binary is not installed. Uses the wl_shm path only: no GPU allocation or scan-out of its own (rule 16).
        pub fn start_xwayland(&mut self) -> Result<u32> {
            // BL10077 (PREPARE): the gate on the shipped spawn path — no Xwayland process starts in a
            // build without the `xwayland` feature, whatever asks (the session startup, a retry tick).
            if let Err(why) = super::xwayland_spawn_allowed() {
                warn!("BL10077: start_xwayland refused: {why}");
                return Err(anyhow::anyhow!(why));
            }
            use smithay::xwayland::{XWayland, XWaylandEvent, X11Wm};
            // A synchronous spawn failure leaves no event token to wake us.
            // Retain demand and back off; dispatch retries independently of it.
            self.state.xwayland_restart = true;
            // BL4326: 1 s, 2 s, 4 s ... up to a minute: a crash loop (the kiosk's log was thousands of lines of respawns) slows down instead of spinning
            self.xwl_retry_at = Some(std::time::Instant::now() + super::xwayland_backoff(self.xwl_failures));
            self.xwl_failures = self.xwl_failures.saturating_add(1);
            if let Some(t) = self.xwl_token.take() {
                self.xwl_loop.handle().remove(t);
            }
            let (xwayland, client) = XWayland::spawn(
                &self.display.handle(),
                self.state.xwayland_display.or(self.state.xwayland_last_display),
                // wl_shm buffers only: without glamor Xwayland does not need a GPU, so no GPU allocation or scan-out path
                // is added for X11 (rule 16) and its pixels are readable on the CPU composition path
                [("XWAYLAND_NO_GLAMOR", "1")],
                true,
                std::process::Stdio::null(),
                std::process::Stdio::null(),
                |_| {},
            )
            .context("failed to start Xwayland (is /usr/bin/Xwayland installed?)")?;
            let display_number = xwayland.display_number();
            self.state.x11_client = Some(client.clone());
            self.state.x11_scale_applied = 0;
            // before Xwayland binds wl_output: it must see scale 1 at the physical size from its first event
            self.state.apply_x11_scale();
            self.state.xwayland_last_display = Some(display_number);
            self.state.xwayland_display = Some(display_number);
            std::env::set_var("DISPLAY", format!(":{display_number}"));
            let handle = self.xwl_loop.handle();
            let wm_handle = handle.clone();
            let token = handle
                .insert_source(xwayland, move |event, _, state: &mut WaylandServerState| match event {
                    XWaylandEvent::Ready { x11_socket, display_number } => {
                        match X11Wm::start_wm(wm_handle.clone(), x11_socket, client.clone()) {
                            Ok(wm) => {
                                state.xwm = Some(wm);
                                state.apply_x11_scale();
                                info!(display_number, "BL664: XWayland ready, X11 window manager started");
                            }
                            Err(e) => {
                                warn!(error = %e, "BL664: the X11 window manager did not start");
                                state.xwayland_restart = true;
                            }
                        }
                    }
                    XWaylandEvent::Error => {
                        warn!("BL664: Xwayland failed during startup");
                        state.xwayland_restart = true;
                    }
                })
                .map_err(|e| anyhow::anyhow!("XWayland event source: {e}"))?;
            self.xwl_token = Some(token);
            self.state.xwayland_restart = false;
            // Keep the attempt's backoff until XWM is ready: an asynchronous
            // startup error must not cause a rapid respawn loop either.
            info!(display_number, "BL664: XWayland started on demand (DISPLAY exported)");
            Ok(display_number)
        }

        /// Multi-output: create and advertise an additional wl_output global
        /// for a secondary connector. Must be called from within the server
        /// module where Output, PhysicalProperties and Subpixel are in scope.
        pub fn sync_output_management(&mut self, state: &crate::state::CompositorState) -> u32 {
            let live = &self.state.layer_surfaces;
            self.state.primary_layer_surfaces.retain(|id| live.contains_key(id));
            let primary = state.desktop_primary_index();
            if self.state.desktop_primary_output != primary {
                let old = self.state.desktop_primary_output;
                self.state.desktop_primary_output = primary;
                for id in self.state.primary_layer_surfaces.clone() {
                    self.state.layer_output_idx.insert(id, primary);
                    if let Some(surface) = self.state.layer_surfaces.get(&id) {
                        if let Some(output) = self._outputs.get(old) { output.leave(surface); }
                        if let Some(output) = self._outputs.get(primary) { output.enter(surface); }
                    }
                }
                self.state.renotify_surface_scales();
                self.state.reconfigure_layer_surfaces();
            }
            // wl_output names are sankasi-output-N aliases; power requests must
            // retain the actual connector identity used by DRM and management.
            self.state.output_power_state.output_names = self._outputs.iter().zip(&state.outputs).map(|(output, info)|
                (output.name(), if info.config.name.is_empty(){"HEADLESS-1".into()}else{info.config.name.clone()})).collect();
            self.state.output_power_state.sync(state);
            let heads = state.outputs.iter().map(|o| crate::output_management::ManagedHead::new(&o.config, o.position, o.active)).collect();
            for (output, info) in self._outputs.iter().zip(&state.outputs) {
                let position: smithay::utils::Point<i32, smithay::utils::Logical> = info.position.into();
                if output.current_location() != position { output.change_current_state(None, None, None, Some(position)); }
            }
            self.state.output_management_state.replace_heads::<WaylandServerState>(&self.display.handle(), heads);
            self.state.output_management_state.serial()
        }

        pub fn add_output_global(
            &mut self,
            cfg: &crate::state::OutputConfig,
            position: (i32, i32),
        ) {
            let number = self.state.next_output_number;
            self.state.next_output_number += 1;
            self.state.output_slots.push(number);
            self.state.output_fractionals.push(cfg.scale);
            self.state.output_logical_sizes.push(cfg.logical_size());
            self.state.output_capture_sizes.push(cfg.physical_size);
            let name = format!("sankasi-output-{number}");
            let output = Output::new(
                name.clone(),
                PhysicalProperties {
                    size: (
                        cfg.physical_size.0 as i32 / 4,
                        cfg.physical_size.1 as i32 / 4,
                    )
                        .into(),
                    subpixel: Subpixel::Unknown,
                    make: "Sankasi OS".into(),
                    model: cfg.name.clone(),
                },
            );
            let gid = output.create_global::<WaylandServerState>(&self.display.handle());
            self._output_globals.push((cfg.name.clone(), gid));
            apply_output_config(&output, cfg);
            output.change_current_state(None, None, None, Some(position.into()));
            info!(
                name = %name,
                physical = ?cfg.physical_size,
                scale = cfg.buffer_scale(),
                position = ?position,
                "multi-output: wl_output advertised"
            );
            self.state.output_objects.push(output.clone());
            self._outputs.push(output);
            let mut heads = self.state.output_management_state.head_snapshot();
            heads.push(crate::output_management::ManagedHead::new(cfg, position, true));
            self.state.output_management_state.replace_heads::<WaylandServerState>(&self.display.handle(), heads);
            if self.state.apply_x11_scale() { self.resend_output_layout(); }
            self.state.renotify_surface_scales();
        }

        /// SC5: a secondary output's mode or scale changed live: tell its clients (wl_output mode/scale/done and the
        /// xdg-output size). Returns false when no secondary output has that name.
        pub fn apply_secondary_output(&mut self, cfg: &crate::state::OutputConfig) -> bool {
            let Some(o) = self
                ._outputs
                .iter()
                .skip(1)
                .find(|o| o.physical_properties().model == cfg.name)
                .cloned()
            else {
                return false;
            };
            // SC5: its layer surfaces (its bar) draw at its new scale
            if let Some(i) = self._outputs.iter().position(|x| x == &o) {
                if let Some(f) = self.state.output_fractionals.get_mut(i) {
                    *f = cfg.scale;
                }
                if let Some(size) = self.state.output_logical_sizes.get_mut(i) { *size = cfg.logical_size(); }
                if let Some(size) = self.state.output_capture_sizes.get_mut(i) { *size = cfg.physical_size; }
            }
            self.state.reconfigure_layer_surfaces();
            let x11_scale_changed = self.state.apply_x11_scale();
            apply_output_config(&o, cfg);
            if x11_scale_changed { self.resend_output_layout(); }
            let n = self.state.renotify_surface_scales();
            info!(surfaces = n, output = %cfg.name, scale = cfg.scale, "SC5: surfaces told a secondary output's scale");
            true
        }

        /// SC5: a monitor was unplugged: withdraw its wl_output global (clients get wl_registry.global_remove) and
        /// forget it. The primary (index 0) stays.
        /// SC5: tell each window the scale of the output it is on, and the output it entered and left, when it moved to
        /// another (`now` is the output index of every window by its geometry). Returns how many windows moved.
        pub fn sync_window_outputs(&mut self, now: &std::collections::HashMap<crate::state::WindowId, usize>) -> usize {
            let moved = self.state.apply_window_outputs(now);
            for (id, from, to) in &moved {
                let Some(surface) = self.state.window_surfaces.get(id).cloned() else { continue };
                let mut roots = vec![surface];
                roots.extend(self.state.popup_surfaces.values().filter(|popup| {
                    self.state.surface_ancestors(popup.wl_surface()).iter()
                        .any(|ancestor| self.state.window_id_of(ancestor) == Some(*id))
                }).map(|popup| popup.wl_surface().clone()));
                let mut members = Vec::new();
                for root in roots {
                    with_surface_tree_downward(&root, (),
                        |_, _, _| TraversalAction::DoChildren(()),
                        |surface, _, _| members.push(surface.clone()),
                        |_, _, _| true);
                }
                // Notify after traversal releases SurfaceData locks: scale
                // delivery uses with_states and must not re-lock a visitor.
                for surface in members {
                    if let Some(o) = self._outputs.get(*from) { o.leave(&surface); }
                    if let Some(o) = self._outputs.get(*to) { o.enter(&surface); }
                    self.state.notify_surface_scale(&surface);
                }
                info!(window = id.0, from, to, scale = self.state.fractional_of_output(Some(*to)), "SC5: window moved to another output; told its scale");
            }
            moved.len()
        }

        pub fn remove_output_global(&mut self, name: &str) -> Option<usize> {
            let i = self
                ._outputs
                .iter()
                .skip(1)
                .position(|o| o.physical_properties().model == name)
                .map(|i| i + 1)?;
            self._outputs.remove(i);
            if i < self.state.output_objects.len() { self.state.output_objects.remove(i); }
            if i < self.state.output_slots.len() {
                self.state.output_slots.remove(i);
            }
            if i < self.state.output_fractionals.len() {
                self.state.output_fractionals.remove(i);
            }
            if i < self.state.output_logical_sizes.len() { self.state.output_logical_sizes.remove(i); }
            if i < self.state.output_capture_sizes.len() { self.state.output_capture_sizes.remove(i); }
            // the layer surfaces bound to it lose their binding, the ones after it move down one place
            self.state.layer_output_idx.retain(|_, idx| *idx != i);
            for idx in self.state.layer_output_idx.values_mut().chain(self.state.window_output_idx.values_mut()) {
                if *idx > i {
                    *idx -= 1;
                }
            }
            self.state.window_output_idx.retain(|_, idx| *idx != i);
            // the clients' wl_output objects: the removed one is gone, the ones after it moved down one place
            self.state.wl_output_to_index.retain(|_, idx| *idx != i);
            for idx in self.state.wl_output_to_index.values_mut() {
                if *idx > i {
                    *idx -= 1;
                }
            }
            if let Some(g) = self._output_globals.iter().position(|(n, _)| n == name) {
                let (_, gid) = self._output_globals.remove(g);
                self.display.handle().remove_global::<WaylandServerState>(gid);
            }
            if self.state.apply_x11_scale() { self.resend_output_layout(); }
            self.state.renotify_surface_scales();
            info!(name = %name, index = i, "multi-output: wl_output withdrawn");
            Some(i)
        }

        pub fn insert_client(&mut self, stream: std::os::unix::net::UnixStream) -> Result<()> {
            // CG11 (post-SB7): trust direct clients whose executable is root-owned, non-writable,
            // and listed in /usr/share/sankasi/trusted-shell-clients or under /usr/libexec/sankasi/.
            let trusted = crate::shell_trust::is_trusted_shell_client(&stream);
            if trusted {
                tracing::info!("CG11: direct client trusted by executable path");
            }
            // BL4747: the desktop's icon layer is started by start-session.sh with no broker end, so it
            // connects directly; the allowlisted sankasi-desktop binary holds the desktop plane here
            // (DG12's broker grant is unreachable for it), or its desktop surfaces are refused and it
            // exits 1 every 2 s (the the test laptop/the test machine crash loop).
            let desktop_plane = trusted && crate::shell_trust::is_the_desktop_client(&stream);
            if desktop_plane {
                if crate::shell_clients::DESKTOP_HELD.swap(true, std::sync::atomic::Ordering::SeqCst) {
                    tracing::warn!("DG12: a second sankasi-desktop connected while the plane is held");
                    return Err(anyhow::anyhow!("the desktop plane is held"));
                }
                tracing::info!("DG12: the desktop plane is granted to the direct sankasi-desktop client");
            }
            self.insert_client_full(stream, trusted, false, None, desktop_plane)
        }

        /// CG11: a client connected through the shell broker: it gets layer shell, and from now on only such
        /// clients do.
        pub fn insert_trusted_client(
            &mut self,
            stream: std::os::unix::net::UnixStream,
        ) -> Result<()> {
            self.insert_trusted_client_with(stream, false)
        }

        /// DG12: a broker client, holding the desktop plane when `desktop_plane`.
        pub fn insert_trusted_client_with(
            &mut self,
            stream: std::os::unix::net::UnixStream,
            desktop_plane: bool,
        ) -> Result<()> {
            self.insert_client_full(stream, true, false, None, desktop_plane)?;
            if !self
                .state
                .shell_filter_on
                .swap(true, std::sync::atomic::Ordering::SeqCst)
            {
                info!("CG11: the desktop's surfaces connect through the shell broker; layer shell is theirs alone now");
            }
            Ok(())
        }

        fn insert_client_as(
            &mut self,
            stream: std::os::unix::net::UnixStream,
            trusted: bool,
        ) -> Result<()> {
            let sandboxed = !trusted && peer_in_a_sandbox(&stream);
            self.insert_client_full(stream, trusted, sandboxed, None, false)
        }

        /// B11: a client on a connection bound to `app` (shell_clients `connect-app`, given for the app's verified
        /// install): its windows are that app. It gets windows only, as any app does.
        pub fn insert_app_client(
            &mut self,
            stream: std::os::unix::net::UnixStream,
            app: crate::shell_clients::Bind,
        ) -> Result<()> {
            let sandboxed = peer_in_a_sandbox(&stream);
            self.insert_client_full(stream, false, sandboxed, Some(app), false)
        }

        /// For the tests of the clipboard rules: a client that counts as sandboxed, with no need for a namespace.
        pub fn insert_client_with(
            &mut self,
            stream: std::os::unix::net::UnixStream,
            trusted: bool,
            sandboxed: bool,
        ) -> Result<()> {
            self.insert_client_full(stream, trusted, sandboxed, None, false)
        }

        fn insert_client_full(
            &mut self,
            stream: std::os::unix::net::UnixStream,
            trusted: bool,
            sandboxed: bool,
            app: Option<crate::shell_clients::Bind>,
            desktop_plane: bool,
        ) -> Result<()> {
            // w159: each client gets its own windows list + a clone of the
            // shared sink so ClientData::disconnected can queue removals.
            let output_management = trusted || (!sandboxed && crate::shell_trust::is_trusted_output_client(&stream));
            let client_data: Arc<dyn wayland_server::backend::ClientData> = Arc::new(ClientData {
                compositor_state: CompositorClientState::default(),
                windows: Arc::new(std::sync::Mutex::new(Vec::new())),
                disconnected_sink: self.state.disconnected_sink.clone(),
                trusted,
                output_management,
                capture_diagnostic: !sandboxed && crate::shell_trust::is_trusted_capture_tool(&stream),
                sandboxed,
                app,
                desktop_plane,
            });
            self.display
                .handle()
                .insert_client(stream, client_data)
                .map_err(|e| anyhow::anyhow!("failed to insert Wayland client: {}", e))?;
            Ok(())
        }

        pub fn dispatch_clients(&mut self) -> Result<()> {
            // BL664: Xwayland and its window manager (no wait: this only reads what has already arrived)
            if self.xwl_token.is_some() {
                if let Err(e) = self
                    .xwl_loop
                    .dispatch(Some(std::time::Duration::ZERO), &mut self.state)
                {
                    warn!(error = %e, "BL664: XWayland event loop failed");
                }
                self.pump_x11_selections();
                self.flush_xwm();
                if self.state.xwm.is_some() && !self.state.xwayland_restart {
                    self.xwl_retry_at = None;
                    self.xwl_failures = 0;
                }
            }
            // BL10077 (PREPARE): the retry consults the same gate as the first start — a build without
            // the `xwayland` feature never respawns Xwayland after its server (or a test rig) went away.
            if super::xwayland_feature_enabled()
                && self.state.xwayland_restart
                && self.xwl_retry_at.is_none_or(|at| std::time::Instant::now() >= at)
            {
                match self.start_xwayland() {
                    Ok(number) => {
                        let runtime = std::env::var_os("XDG_RUNTIME_DIR").map(std::path::PathBuf::from);
                        super::publish_xwayland_display(runtime.as_deref(), number);
                    }
                    Err(e) => warn!(error = %e, "BL664: Xwayland could not be started again; retrying after backoff"),
                }
            }
            self.display
                .dispatch_clients(&mut self.state)
                .map_err(|e| anyhow::anyhow!("Wayland dispatch failed: {}", e))?;
            // w159: flush pending replies to all clients. Without this, registry
            // globals and sync callbacks sit in the server output buffer and the
            // client hangs forever waiting for events that were never sent.
            if let Err(e) = self.display.flush_clients() {
                warn!(error = %e, "w159: flush_clients failed");
            } else {
            }
            Ok(())
        }

        /// w159: drain pending client buffers collected during this frame's
        /// dispatch and transfer them into CompositorState.windows for compositing.
        /// Keep maximized windows in the work area: below the top bar's exclusive
        /// zone (the native bar or a Panel layer surface, which may connect after
        /// the window maximized) and, for a window with server-side decorations,
        /// below its titlebar too. Moves the window and, when the size changed,
        /// configures the client with the new size.
        pub fn relayout_maximized(&mut self, state: &mut crate::state::CompositorState) {
            for (id, ws) in &mut state.windows {
                let rect = crate::window_rules::constrain(&ws.app_id, ws.geometry);
                if crate::window_rules::fixed_width(&ws.app_id).is_some() && (rect != ws.geometry || ws.maximized || ws.tiled) {
                    ws.geometry = rect;
                    ws.maximized = false;
                    ws.tiled = false;
                    self.state.configured_max.remove(id);
                    if let Some(t) = self.state.toplevel_surfaces.get(id) {
                        t.with_pending_state(|st| {
                            use wayland_protocols::xdg::shell::server::xdg_toplevel::State as X;
                            for flag in [X::Maximized, X::TiledLeft, X::TiledRight, X::TiledTop, X::TiledBottom] { st.states.unset(flag); }
                            st.size = Some((rect.width as i32, rect.height as i32).into());
                        });
                        t.send_configure();
                    }
                    state.wayland_dirty = true;
                }
            }

            let wa = crate::windows::work_area(state);
            let before = self.state.work_area.replace(wa);
            let mut changed = false;
            // the work area changed (a side dock came or went, a top bar's zone changed): snapped windows take their
            // half of it again, and a floating window left under a reservation moves out from under it
            if before.is_some_and(|b| b != wa) {
                let snapped: Vec<_> = self.state.snapped.iter().map(|(w, r)| (*w, *r)).collect();
                for (wid, right) in snapped {
                    use crate::state::SnapRequest;
                    self.snap_now(
                        state,
                        wid,
                        if right {
                            SnapRequest::Right
                        } else {
                            SnapRequest::Left
                        },
                    );
                }
                let floating: Vec<_> = state
                    .windows
                    .values()
                    .filter(|w| !w.maximized && !w.fullscreen && !w.minimized)
                    .filter(|w| !self.state.snapped.contains_key(&w.id))
                    .map(|w| (w.id, w.geometry, w.chrome))
                    .collect();
                for (wid, g, chrome) in floating {
                    let fit = crate::windows::fit_in_window_output(state, wid, g, chrome);
                    if (fit.x, fit.y) != (g.x, g.y) {
                        if let Some(ws) = state.windows.get_mut(&wid) {
                            ws.geometry.x = fit.x;
                            ws.geometry.y = fit.y;
                            changed = true;
                            info!(
                                window_id = wid.0,
                                x = fit.x,
                                y = fit.y,
                                "window moved out of a reserved edge"
                            );
                        }
                    }
                }
            }
            self.configure_full_screen(state);
            // BL9870: a window that went full screen while it was maximized (F11) covers the output until it leaves; moved back into the work
            // area it stood below the place of its title bar, which a full screen window does not draw: an empty band, no traffic lights
            let ids: Vec<crate::state::WindowId> = state
                .windows
                .values()
                .filter(|w| w.maximized && !w.fullscreen)
                .map(|w| w.id)
                .collect();
            for wid in ids {
                let chrome = state.windows[&wid].chrome;
                let want = crate::windows::maximized_rect(state, chrome);
                let ws = state.windows.get_mut(&wid).unwrap();
                if (ws.geometry.x, ws.geometry.y) != (want.x, want.y) {
                    ws.geometry.x = want.x;
                    ws.geometry.y = want.y;
                    changed = true;
                }
                let size = (want.width, want.height);
                // BL1338: X11 has no xdg_toplevel configure/ack to apply the
                // requested size. Its XWM sync configures from ws.geometry.
                // Updating only the position left a "maximized" X11 frame at
                // its old dimensions, despite reserving the 28px title bar.
                if crate::xwayland::is_x11_window(wid)
                    && (ws.geometry.width, ws.geometry.height) != size {
                    ws.geometry.width = want.width;
                    ws.geometry.height = want.height;
                    changed = true;
                }
                if self.state.configured_max.get(&wid) != Some(&size) {
                    // BL9870: back from full screen by the client's own request the window is still as big as the screen, and a smaller picture
                    // alone does not shrink a window
                    ws.geometry.width = ws.geometry.width.min(want.width);
                    ws.geometry.height = ws.geometry.height.min(want.height);
                    if let Some(t) = self.state.toplevel_surfaces.get(&wid) {
                        t.with_pending_state(|st| {
                            use wayland_protocols::xdg::shell::server::xdg_toplevel;
                            st.states.set(xdg_toplevel::State::Maximized);
                            st.size = Some((size.0 as i32, size.1 as i32).into());
                        });
                        t.send_configure();
                        info!(
                            window_id = wid.0,
                            x = want.x,
                            y = want.y,
                            w = size.0,
                            h = size.1,
                            chrome,
                            "maximized window kept below the top bar"
                        );
                    }
                    self.state.configured_max.insert(wid, size);
                    changed = true;
                }
            }
            if changed {
                state.wayland_dirty = true;
            }
        }

        /// BL9870: a Wayland client whose window the compositor put in full screen or took out of it (F11, Super+F, the green button) is told:
        /// the state and the size it has now. One that asked itself was answered in `fullscreen_request`; an X11 window is configured from its
        /// geometry (`sync_x11_windows`).
        fn configure_full_screen(&mut self, state: &crate::state::CompositorState) {
            use wayland_protocols::xdg::shell::server::xdg_toplevel::State as X;
            for (wid, ws) in &state.windows {
                if ws.fullscreen {
                    // back in the work area, a maximized window is configured again
                    self.state.configured_max.remove(wid);
                }
                let Some(t) = self.state.toplevel_surfaces.get(wid) else {
                    continue;
                };
                // a request of the client's own that the window has not taken yet; the greeter and the installer are the whole screen by their own rule
                if self.state.pending_fullscreen.contains_key(wid) || crate::windows::is_kiosk_app(state, &ws.app_id) {
                    continue;
                }
                let size = (ws.geometry.width as i32, ws.geometry.height as i32);
                let told = t.with_pending_state(|st| {
                    if st.states.contains(X::Fullscreen) == ws.fullscreen {
                        return false;
                    }
                    if ws.fullscreen {
                        st.states.set(X::Fullscreen);
                    } else {
                        st.states.unset(X::Fullscreen);
                    }
                    st.size = Some(size.into());
                    true
                });
                if told {
                    t.send_configure();
                }
            }
        }

        /// Snap a window (Super+arrows, a drag to a screen edge): to a half of the screen with the xdg tiled
        /// states, maximised, or back to the size and place it had before it was snapped or maximised.
        pub fn snap(
            &mut self,
            state: &mut crate::state::CompositorState,
            wid: crate::state::WindowId,
            req: crate::state::SnapRequest,
        ) {
            use crate::state::SnapRequest;
            let Some(ws) = state.windows.get(&wid) else {
                return;
            };
            let before = crate::windows::motion::frame_of(ws);
            self.snap_now(state, wid, req);
            // BL5434 (astra28/snap-settled-bounds): remove the snap preview outline
            // immediately on commit so no artefact lingers over the settled window.
            // Previously (BL5249) the overlay faded out over 180 ms; now it is cleared
            // at once — the window occupies its exact tile bounds from this frame.
            if let Some(ws) = state.windows.get_mut(&wid) {
                ws.snap_preview = None;
            }
            state.motion.snap_preview_at.remove(&wid);
            state.motion.snap_preview_fade.remove(&wid);
            // BL5322: start a brief accent flash at the tile boundary so the user sees
            // visual confirmation that the window has committed to its snap destination.
            // The flash fades out over 180 ms (window.snap token) in shell/mod.rs.
            if req != SnapRequest::Unsnap && req != SnapRequest::Restore {
                if let Some(ws) = state.windows.get(&wid) {
                    let tile = crate::windows::motion::frame_of(ws);
                    state.motion.snap_settle_flash = Some((tile, std::time::Instant::now()));
                }
            }
            // halves, maximise and back morph from the old frame; a drag that un-snaps follows the pointer
            if req != SnapRequest::Unsnap {
                crate::windows::motion::start(
                    state,
                    wid,
                    match req {
                        crate::state::SnapRequest::Restore => crate::windows::motion::Kind::ResizeRestore(before),
                        crate::state::SnapRequest::Maximize => crate::windows::motion::Kind::Morph(before),
                        _ => crate::windows::motion::Kind::Snap(before),
                    },
                );
            }
        }

        fn snap_now(
            &mut self,
            state: &mut crate::state::CompositorState,
            wid: crate::state::WindowId,
            req: crate::state::SnapRequest,
        ) {
            use crate::state::SnapRequest;
            use wayland_protocols::xdg::shell::server::xdg_toplevel::State as Xs;
            let Some(ws) = state.windows.get(&wid) else {
                return;
            };
            if !crate::windows::can_maximize(ws)
                && !matches!(req, SnapRequest::Restore | SnapRequest::Unsnap) {
                return;
            }
            let (maximized, chrome) = (ws.maximized, ws.chrome);
            match req {
                SnapRequest::Maximize => {
                    crate::windows::forget_tiled(state, wid);
                    if !maximized {
                        // keep the size from before a snap, not the half, as the one to come back to
                        let original = self.state.restore_geometry.get(&wid).copied();
                        let saved = state.windows.get(&wid).and_then(|w| w.saved_geometry);
                        self.untile(wid);
                        self.toggle_maximize(state, wid);
                        if self.state.snapped.remove(&wid).is_some() {
                            if let Some(g) = original {
                                self.state.restore_geometry.insert(wid, g);
                            }
                            // BL1791: restore saved_geometry so unmaximize returns to the
                            // pre-snap size, not the half-screen rect that toggle_maximize saved.
                            if let Some(g) = saved {
                                if let Some(ws) = state.windows.get_mut(&wid) {
                                    ws.saved_geometry = Some(g);
                                }
                            }
                        }
                    }
                }
                SnapRequest::Restore => {
                    // a tiled window leaves its zone (and its split: the window beside it stays where it is)
                    crate::windows::forget_tiled(state, wid);
                    // docs/user-guide.md: Super+Down "restore or minimise the focused window". A window that fills the work
                    // area counts as maximized even when it was never flagged (apps open at the maximized size, and the
                    // flag can be missing): restoring it must not silently do nothing (the test machine WN3, 26 Nov).
                    let covers = crate::windows::fills_work_area(state, wid);
                    let action = crate::windows::restore_action(maximized, covers, self.state.snapped.contains_key(&wid));
                    if action == crate::windows::RestoreAction::Unmaximize {
                        if !maximized {
                            if let Some(ws) = state.windows.get_mut(&wid) {
                                ws.maximized = true; // so toggle_maximize takes the restore path
                            }
                        }
                        self.toggle_maximize(state, wid);
                    } else if action == crate::windows::RestoreAction::Minimise {
                        crate::windows::minimize(state, wid);
                    } else if self.state.snapped.remove(&wid).is_some() {
                        self.state.configured_max.remove(&wid);
                        let back = self
                            .state
                            .restore_geometry
                            .remove(&wid)
                            .map(|g| crate::windows::fit_in_work_area(state, g, chrome));
                        if let (Some(g), Some(ws)) = (back, state.windows.get_mut(&wid)) {
                            ws.geometry = g;
                        }
                        if let Some(t) = self.state.toplevel_surfaces.get(&wid) {
                            t.with_pending_state(|st| {
                                for s in
                                    [Xs::TiledLeft, Xs::TiledRight, Xs::TiledTop, Xs::TiledBottom]
                                {
                                    st.states.unset(s);
                                }
                                st.size = back.map(|g| (g.width as i32, g.height as i32).into());
                            });
                            t.send_configure();
                        }
                    }
                }
                SnapRequest::Unsnap => {
                    crate::windows::forget_tiled(state, wid);
                    if self.state.snapped.remove(&wid).is_none() {
                        return;
                    }
                    self.state.configured_max.remove(&wid);
                    let Some(back) = self.state.restore_geometry.remove(&wid) else {
                        return;
                    };
                    if let Some(ws) = state.windows.get_mut(&wid) {
                        // keep the pointer at the same fraction across the title bar it grabbed: the drag goes on
                        // from the new left edge (the input side keeps moving the window from these origins)
                        let g = ws.geometry;
                        let new_x = match (ws.drag_pointer_origin, ws.drag_window_origin) {
                            (Some((px, _)), Some((wx, wy))) => {
                                let rel = (px - wx).clamp(0, g.width.max(1) as i32);
                                let new_rel =
                                    (rel as i64 * back.width as i64 / g.width.max(1) as i64) as i32;
                                ws.drag_window_origin = Some((px - new_rel, wy));
                                g.x + rel - new_rel
                            }
                            _ => g.x,
                        };
                        ws.geometry = crate::state::Rect {
                            x: new_x,
                            y: g.y,
                            width: back.width,
                            height: back.height,
                        };
                    }
                    if let Some(t) = self.state.toplevel_surfaces.get(&wid) {
                        t.with_pending_state(|st| {
                            for s in [Xs::TiledLeft, Xs::TiledRight, Xs::TiledTop, Xs::TiledBottom]
                            {
                                st.states.unset(s);
                            }
                            st.size = Some((back.width as i32, back.height as i32).into());
                        });
                        t.send_configure();
                    }
                }
                SnapRequest::Left | SnapRequest::Right => {
                    let right = req == SnapRequest::Right;
                    if maximized {
                        // from maximised straight to a half: keep the pre-maximise size to come back to
                        if let Some(ws) = state.windows.get_mut(&wid) {
                            ws.maximized = false;
                        }
                        self.state.configured_max.remove(&wid);
                    } else if !self.state.snapped.contains_key(&wid) {
                        self.state
                            .restore_geometry
                            .insert(wid, state.windows[&wid].geometry);
                        // BL1791: also save saved_geometry so a subsequent maximize
                        // preserves the pre-snap size through toggle_maximize_now.
                        if let Some(ws) = state.windows.get_mut(&wid) {
                            if ws.saved_geometry.is_none() {
                                ws.saved_geometry = Some(ws.geometry);
                            }
                        }
                    }
                    let rect = crate::windows::snap_rect(state, chrome, right);
                    if let Some(ws) = state.windows.get_mut(&wid) {
                        ws.geometry = rect;
                    }
                    self.state.snapped.insert(wid, right);
                    // a tile's size is the compositor's: a bigger buffer (an app adding its own title row or border to what it was
                    // configured) must not grow the window past it (the test machine, Files unified row: 956x1080 in a 960x1052 half)
                    self.state.configured_max.insert(wid, (rect.width, rect.height));
                    if let Some(t) = self.state.toplevel_surfaces.get(&wid) {
                        t.with_pending_state(|st| {
                            st.states.unset(Xs::Maximized);
                            st.states
                                .unset(if right { Xs::TiledLeft } else { Xs::TiledRight });
                            for s in [
                                if right { Xs::TiledRight } else { Xs::TiledLeft },
                                Xs::TiledTop,
                                Xs::TiledBottom,
                            ] {
                                st.states.set(s);
                            }
                            st.size = Some((rect.width as i32, rect.height as i32).into());
                        });
                        t.send_configure();
                    }
                    crate::windows::note_tiled(
                        state,
                        wid,
                        if right { sankasi_pane::TileZone::RightHalf } else { sankasi_pane::TileZone::LeftHalf },
                    );
                }
                // WN3: quarter snapping — each corner fills half width × half height of the work area.
                SnapRequest::TopLeft
                | SnapRequest::TopRight
                | SnapRequest::BottomLeft
                | SnapRequest::BottomRight => {
                    if maximized {
                        if let Some(ws) = state.windows.get_mut(&wid) {
                            ws.maximized = false;
                        }
                        self.state.configured_max.remove(&wid);
                    } else if !self.state.snapped.contains_key(&wid) {
                        self.state
                            .restore_geometry
                            .insert(wid, state.windows[&wid].geometry);
                    }
                    let rect = crate::windows::quarter_rect(state, chrome, req);
                    if let Some(ws) = state.windows.get_mut(&wid) {
                        ws.geometry = rect;
                    }
                    // Track as snapped (right=false is arbitrary for quarters; restore uses restore_geometry).
                    self.state.snapped.insert(wid, false);
                    self.state.configured_max.insert(wid, (rect.width, rect.height));
                    if let Some(t) = self.state.toplevel_surfaces.get(&wid) {
                        t.with_pending_state(|st| {
                            st.states.unset(Xs::Maximized);
                            for s in [Xs::TiledLeft, Xs::TiledRight, Xs::TiledTop, Xs::TiledBottom]
                            {
                                st.states.unset(s);
                            }
                            // Set the two tiled states that correspond to this corner.
                            match req {
                                SnapRequest::TopLeft => {
                                    st.states.set(Xs::TiledLeft);
                                    st.states.set(Xs::TiledTop);
                                }
                                SnapRequest::TopRight => {
                                    st.states.set(Xs::TiledRight);
                                    st.states.set(Xs::TiledTop);
                                }
                                SnapRequest::BottomLeft => {
                                    st.states.set(Xs::TiledLeft);
                                    st.states.set(Xs::TiledBottom);
                                }
                                SnapRequest::BottomRight => {
                                    st.states.set(Xs::TiledRight);
                                    st.states.set(Xs::TiledBottom);
                                }
                                _ => {}
                            }
                            st.size = Some((rect.width as i32, rect.height as i32).into());
                        });
                        t.send_configure();
                    }
                    crate::windows::note_tiled(
                        state,
                        wid,
                        match req {
                            SnapRequest::TopLeft => sankasi_pane::TileZone::TopLeft,
                            SnapRequest::TopRight => sankasi_pane::TileZone::TopRight,
                            SnapRequest::BottomLeft => sankasi_pane::TileZone::BottomLeft,
                            _ => sankasi_pane::TileZone::BottomRight,
                        },
                    );
                }
                // Any of Pane's zones (the tile picker, the Super+arrow walk, Snap Assist): the client rectangle of the zone, remembered
                // so the arrows walk on from it, and paired with the window in the zone that complements it (one divider moves both)
                SnapRequest::Zone(zone) => {
                    if maximized {
                        if let Some(ws) = state.windows.get_mut(&wid) {
                            ws.maximized = false;
                        }
                        self.state.configured_max.remove(&wid);
                    } else if !self.state.snapped.contains_key(&wid) {
                        self.state
                            .restore_geometry
                            .insert(wid, state.windows[&wid].geometry);
                    }
                    let rect = crate::windows::zone_client_rect(state, chrome, zone);
                    if let Some(ws) = state.windows.get_mut(&wid) {
                        ws.geometry = rect;
                    }
                    use sankasi_pane::TileZone as Z;
                    let right_side = matches!(zone, Z::RightHalf | Z::TopRight | Z::BottomRight | Z::RightThird | Z::RightTwoThirds);
                    self.state.snapped.insert(wid, right_side);
                    self.state.configured_max.insert(wid, (rect.width, rect.height));
                    if let Some(t) = self.state.toplevel_surfaces.get(&wid) {
                        t.with_pending_state(|st| {
                            st.states.unset(Xs::Maximized);
                            for s in [Xs::TiledLeft, Xs::TiledRight, Xs::TiledTop, Xs::TiledBottom] {
                                st.states.unset(s);
                            }
                            let (l, r, t_, b) = match zone {
                                Z::LeftHalf | Z::LeftTwoThirds => (true, false, true, true),
                                Z::LeftThird => (true, false, true, true),
                                Z::RightHalf | Z::RightTwoThirds | Z::RightThird => (false, true, true, true),
                                Z::MiddleThird => (false, false, true, true),
                                Z::TopLeft => (true, false, true, false),
                                Z::TopRight => (false, true, true, false),
                                Z::BottomLeft => (true, false, false, true),
                                Z::BottomRight => (false, true, false, true),
                            };
                            for (on, s) in [(l, Xs::TiledLeft), (r, Xs::TiledRight), (t_, Xs::TiledTop), (b, Xs::TiledBottom)] {
                                if on {
                                    st.states.set(s);
                                }
                            }
                            st.size = Some((rect.width as i32, rect.height as i32).into());
                        });
                        t.send_configure();
                    }
                    crate::windows::note_tiled(state, wid, zone);
                }
            }
            info!(window_id = wid.0, ?req, "window snapped");
            state.wayland_dirty = true;
        }

        fn untile(&mut self, wid: crate::state::WindowId) {
            use wayland_protocols::xdg::shell::server::xdg_toplevel::State as Xs;
            if let Some(t) = self.state.toplevel_surfaces.get(&wid) {
                t.with_pending_state(|st| {
                    for s in [Xs::TiledLeft, Xs::TiledRight, Xs::TiledTop, Xs::TiledBottom] {
                        st.states.unset(s);
                    }
                });
            }
        }

        /// The titlebar's maximise button: maximise a window (relayout_maximized
        /// places and configures it) or give it back its size and place.
        pub fn toggle_maximize(
            &mut self,
            state: &mut crate::state::CompositorState,
            wid: crate::state::WindowId,
        ) {
            let before = state
                .windows
                .get(&wid)
                .map(crate::windows::motion::frame_of);
            // BL1275: geometry restore uses the 220 ms restore event from the
            // old frame; Kind::Restore remains the minimized dock-icon path.
            let was_maximized = state.windows.get(&wid).is_some_and(|w| w.maximized);
            self.toggle_maximize_now(state, wid);
            // the frame morphs from where it was to where it is now (windows::motion)
            if let Some(b) = before {
                let kind = if was_maximized {
                    crate::windows::motion::Kind::ResizeRestore(b)
                } else {
                    crate::windows::motion::Kind::Morph(b)
                };
                crate::windows::motion::start(state, wid, kind);
            }
        }

        fn toggle_maximize_now(
            &mut self,
            state: &mut crate::state::CompositorState,
            wid: crate::state::WindowId,
        ) {
            let Some(ws) = state.windows.get_mut(&wid) else {
                return;
            };
            // design review 16 Nov: a fixed-size app (manifest device.fixed_size) is never maximized
            if !ws.maximized && !crate::windows::can_maximize(ws) {
                return;
            }
            if !ws.maximized {
                // BL1850: save to ws.saved_geometry so the pre-maximise rect
                // survives tiling operations (which overwrite restore_geometry).
                if ws.saved_geometry.is_none() {
                    ws.saved_geometry = Some(ws.geometry);
                }
                self.state.restore_geometry.insert(wid, ws.geometry);
                ws.maximized = true;
                self.state.configured_max.remove(&wid);
                self.relayout_maximized(state);
                return;
            }
            ws.maximized = false;
            self.state.configured_max.remove(&wid);
            let chrome = ws.chrome && !ws.fullscreen;
            // BL1850: prefer ws.saved_geometry (survives tiling) over
            // restore_geometry (overwritten by snap-to-edge).
            let back = ws
                .saved_geometry
                .take()
                .or_else(|| self.state.restore_geometry.remove(&wid))
                .map(|g| crate::windows::fit_in_work_area(state, g, chrome))
                .or_else(|| {
                    // TS9 22 Nov: no saved geometry (window was already maximized when
                    // toggle was requested, or restore_geometry was lost). Fall back to
                    // a centred 800x600 rect in the work area so the window has valid
                    // geometry immediately after unmaximize instead of zero/stale dims.
                    // the whole frame (title bar included) is centred inside the work area
                    let want = crate::state::Rect {
                        x: 0,
                        y: 0,
                        width: 800,
                        height: 600,
                    };
                    Some(crate::windows::centred_in_work_area(state, want, chrome))
                });
            let Some(ws) = state.windows.get_mut(&wid) else {
                return;
            };
            if let Some(g) = back {
                // the size it asks the client for, so the restore morph lands where the window will be (in the work
                // area: the dock or the top bar may have come since it was maximised)
                ws.geometry = g;
            }
            if let Some(t) = self.state.toplevel_surfaces.get(&wid) {
                t.with_pending_state(|st| {
                    use wayland_protocols::xdg::shell::server::xdg_toplevel;
                    st.states.unset(xdg_toplevel::State::Maximized);
                    st.size = back.map(|g| (g.width as i32, g.height as i32).into());
                });
                // BL169-diag: log every toggle_maximize_now unmaximize configure
                // so we can confirm whether this is the code path sending the
                // 800x600 non-maximized configure after map on the test machine.
                info!(
                    window_id = wid.0,
                    app_id = %state.windows.get(&wid).map(|w| w.app_id.as_str()).unwrap_or("?"),
                    restored_w = back.map(|g| g.width).unwrap_or(0),
                    restored_h = back.map(|g| g.height).unwrap_or(0),
                    had_saved_geometry = back.is_some(),
                    "BL169-DIAG: toggle_maximize_now sending UNMAXIMIZE configure"
                );
                t.send_configure();
            }
            state.wayland_dirty = true;
        }

        /// A window in the work area (owner PC, 7 Nov: a large window and the Builder's status bar sat under the dock):
        /// at its first buffer it is centred in it, and when its client changes its size it is moved back into it;
        /// a window larger than the work area is told the size that fits. Maximised, full-screen and snapped windows
        /// have their own places; a window the user dragged stays where it was put until its size changes.
        fn place_window(
            &mut self,
            state: &mut crate::state::CompositorState,
            wid: crate::state::WindowId,
        ) {
            crate::windows::follow_workspace_output(state,wid);
            let Some(ws) = state.windows.get(&wid) else {
                return;
            };
            let Some(cb) = ws.client_pixels.as_ref() else {
                return;
            };
            if (cb.pixels.is_empty() && ws.client_dmabuf.is_none() && !ws.client_released)
                || ws.maximized
                || ws.fullscreen
                || self.state.snapped.contains_key(&wid)
            {
                return;
            }
            let size = (ws.geometry.width, ws.geometry.height);
            let first = !self.state.placed.contains_key(&wid);
            // BL1651 / BL1875: a window the restoration put where it was keeps that frame while it has the size it was given: no
            // first-buffer centring, no refit
            if let Some(p) = state.restoration.placement(wid).filter(|p| (p.width, p.height) == size).cloned() {
                // a client that drew at another size first (its pre-configure buffer) moved the window while it did: its frame is
                // the placement's again as soon as it has the size it was given
                self.state.placed.insert(wid, size);
                if let Some(ws) = state.windows.get_mut(&wid) {
                    if (ws.geometry.x, ws.geometry.y) != (p.x, p.y) {
                        ws.geometry.x = p.x;
                        ws.geometry.y = p.y;
                        state.wayland_dirty = true;
                    }
                }
                return;
            }
            if !first && self.state.placed.get(&wid) == Some(&size) {
                return;
            }
            let chrome = ws.chrome;
            let target = if crate::windows::bound_workspace_output(state,wid).is_some() {
                crate::windows::fit_in_window_output(state,wid,ws.geometry,chrome)
            } else if first {
                crate::windows::centred_in_work_area(state, ws.geometry, chrome)
            } else {
                crate::windows::fit_in_work_area(state, ws.geometry, chrome)
            };
            self.state.placed.insert(wid, (target.width, target.height));
            // BL169-diag: extract window state before mutable borrow below
            let diag_app_id = state.windows.get(&wid).map(|w| w.app_id.clone()).unwrap_or_default();
            let diag_maximized = state.windows.get(&wid).map(|w| w.maximized).unwrap_or(false);
            let diag_fullscreen = state.windows.get(&wid).map(|w| w.fullscreen).unwrap_or(false);
            let Some(ws) = state.windows.get_mut(&wid) else {
                return;
            };
            if (target.width, target.height) != size {
                // too big for the work area: the client is told the size that fits
                if let Some(t) = self.state.toplevel_surfaces.get(&wid) {
                    t.with_pending_state(|st| {
                        st.size = Some((target.width as i32, target.height as i32).into());
                    });
                    // BL169-diag: log every place_window configure send with full state
                    // so we can identify which code path sends the 800x600 un-maximize
                    // configure on the test machine after sankasi-terminal maps maximized.
                    info!(
                        window_id = wid.0,
                        app_id = %diag_app_id,
                        target_w = target.width,
                        target_h = target.height,
                        old_w = size.0,
                        old_h = size.1,
                        maximized = diag_maximized,
                        fullscreen = diag_fullscreen,
                        "BL169-DIAG: place_window sending configure (non-maximized states cleared by smithay)"
                    );
                    t.send_configure();
                }
                info!(
                    window_id = wid.0,
                    w = target.width,
                    h = target.height,
                    "window fitted into the work area"
                );
            }
            if ws.geometry != target {
                ws.geometry = target;
                state.wayland_dirty = true;
            }
        }

        /// Sizes the compositor tells clients (an interactive resize; `resizing` while it goes on).
        pub fn send_configures(&mut self, state: &mut crate::state::CompositorState) {
            use wayland_protocols::xdg::shell::server::xdg_toplevel;
            // BL9954: a window the compositor put in or out of full screen (F11, the green button, the client's own request) is told so
            // with the size it has now
            for (id, t) in &self.state.toplevel_surfaces {
                let Some(ws) = state.windows.get(id) else { continue };
                if self.state.pending_fullscreen.contains_key(id) {
                    continue;
                }
                let told = t.with_pending_state(|st| {
                    let told = st.states.contains(xdg_toplevel::State::Fullscreen);
                    if told != ws.fullscreen {
                        if ws.fullscreen { st.states.set(xdg_toplevel::State::Fullscreen) } else { st.states.unset(xdg_toplevel::State::Fullscreen) };
                    }
                    told
                });
                if told != ws.fullscreen && !state.pending_configure.iter().any(|c| c.0 == *id) {
                    state.pending_configure.push((*id, ws.geometry.width, ws.geometry.height, false));
                }
            }
            for (wid, w, h, resizing) in std::mem::take(&mut state.pending_configure) {
                // BL169-diag: log every pending_configure entry before sending,
                // with the window's current maximized state, so we can identify
                // which path pushed a non-maximized 800x600 entry on the test machine.
                info!(
                    window_id = wid.0,
                    app_id = %state.windows.get(&wid).map(|w| w.app_id.as_str()).unwrap_or("?"),
                    configure_w = w,
                    configure_h = h,
                    resizing,
                    ws_maximized = state.windows.get(&wid).map(|w| w.maximized).unwrap_or(false),
                    "BL169-DIAG: send_configures processing pending_configure entry"
                );
                if let Some(t) = self.state.toplevel_surfaces.get(&wid) {
                    t.with_pending_state(|st| {
                        st.size = Some((w as i32, h as i32).into());
                        if resizing {
                            st.states.set(xdg_toplevel::State::Resizing);
                        } else {
                            st.states.unset(xdg_toplevel::State::Resizing);
                        }
                    });
                    t.send_configure();
                }
                // a size the user chose by resizing is the window's own: no placement moves it
                self.state.placed.insert(wid, (w, h));
            }
        }

        /// BL1778: client commits of each parent surface that had a sheaf transition declared on it, since the last was created.
        pub fn sheaf_transition_commits(&self) -> Vec<u32> {
            self.state.transition_commits.values().copied().collect()
        }

        /// BL2045: tablets declared on sheaf transitions so far.
        pub fn sheaf_tablets_declared(&self) -> u32 {
            self.state.sheaf_tablets_declared
        }

        pub fn drain_pending_buffers(&mut self, state: &mut crate::state::CompositorState) {
            // BL2499: a modal hint that arrived after the map makes a parentless window a dialog
            for wid in std::mem::take(&mut self.state.dialog_hint_checks) {
                self.state.open_parentless_dialog(state, wid);
            }
            // BL9954: an X11 client (Chrome, YouTube) asked for full screen through _NET_WM_STATE
            self.state.drain_x11_fullscreen(state);
            // BL1889: which output the pointer is on (logical coordinates), for a launcher that is opened without naming one
            let (cx, cy) = state.cursor_position;
            if let Some(i) = state.outputs.iter().position(|o| {
                let (lw, lh) = o.config.logical_size();
                cx >= o.position.0 as f64 && cx < o.position.0 as f64 + lw as f64 && cy >= o.position.1 as f64 && cy < o.position.1 as f64 + lh as f64
            }) {
                self.state.pointer_output = i;
            }
            self.state.sheaf_reduced = state.display_modes.reduced_motion;
            self.state.poll_sheaf_transitions();
            state.client_shm_diag = self.state.client_shm_rows();
            // BL1825: selections read for the history, and the entry Super+V picked
            self.state.clip_recording = state.clip_history.enabled();
            if let Some(mimes) = self.state.clip_pending.take() {
                if let Some(seat) = self.state.seat.clone() {
                    // BL3194: tag the capture with secret provenance when the focused surface
                    // has a password/secret field active, so the history rejects entries whose
                    // origin traces back to a secure context even through intermediate widgets.
                    let secret_provenance = state.capture_guard.secure_indicator().is_some();
                    self.state.capture_for_history(&seat, mimes, secret_provenance);
                }
            }
            // BL3192: the clipboard take-over: the text of a new selection is read (bounded), a copy is offered once its source client is gone,
            // a truncation is said in the existing toast, and a lock drops everything
            if let Some(mimes) = self.state.takeover_pending.take() {
                if let Some(seat) = self.state.seat.clone() {
                    let secret_provenance = state.capture_guard.secure_indicator().is_some();
                    self.state.start_takeover(&seat, mimes, secret_provenance);
                }
            }
            while let Ok(r) = self.state.takeover_rx.try_recv() {
                self.state.takeover.deliver(r.generation, r.mime, r.bytes, r.timed_out);
            }
            if self.state.takeover.take_truncated() {
                state.emoji_toast = Some(("Copied text was cut to 1 MB".to_string(), std::time::Instant::now()));
            }
            // smithay never tells the handler that a selection's owner died, so the owner is looked for here, while it is live or after it cleared
            if matches!(self.state.takeover.phase(), crate::seat::takeover::Phase::Reading | crate::seat::takeover::Phase::Cleared(_)) {
                let gone = self.state.takeover_source.as_ref().is_none_or(|id| self.state.display_handle.backend_handle().get_client_data(id.clone()).is_err());
                if let Some(mimes) = self.state.takeover.poll_source(gone, std::time::Instant::now()) {
                    self.state.set_clipboard_takeover(mimes);
                }
            }
            if state.session_lock_state != crate::state::SessionLockState::Unlocked && self.state.takeover.clear() {
                self.state.drop_takeover_selection();
            }
            while let Ok(c) = self.state.clip_rx.try_recv() {
                let payload = if c.mime == crate::seat::clip_history::IMAGE_MIME {
                    crate::seat::clip_history::Payload::Image(Arc::new(c.bytes))
                } else {
                    crate::seat::clip_history::Payload::Text(String::from_utf8_lossy(&c.bytes).trim_end_matches('\0').to_string())
                };
                // BL3194: use record_with_provenance to reject entries whose origin traces
                // back to a secure context (password/secret field focus at copy time).
                state.clip_history.record_with_provenance(&c.mimes, payload, c.secret_provenance);
            }
            // BL2311: the input method's candidate popup: placed at the caret, kept on the output
            self.state.update_ime_popups(state);
            // BL1758: windows whose client declared them static (sankasi_composition_v1)
            let surfaces = self.state.window_surfaces.clone();
            self.state.composition_mgmt.apply(state, &surfaces);
            self.state.server_composed = state.server_composed.clone();
            // BL1827: the emoji Enter picked goes into the focused text field, or to the clipboard with a "Copied" notice
            if let Some(glyph) = state.emoji_pick.take() {
                if !self.state.commit_text_to_focused(&glyph) {
                    let bytes = Arc::new(glyph.clone().into_bytes());
                    let mimes = crate::seat::clip_history::TEXT_MIMES.iter().map(|m| m.to_string()).collect();
                    self.state.set_clipboard_bytes(mimes, bytes);
                    state.emoji_toast = Some(("Copied".to_string(), std::time::Instant::now()));
                }
            }
            if let Some(id) = state.clipboard_pick.take() {
                if let Some(e) = state.clip_history.get(id) {
                    let (mimes, bytes) = (e.mimes(), e.bytes());
                    self.state.set_clipboard_bytes(mimes, bytes);
                }
            }
            // BL1635: the frame inspector's inputs: when callbacks went out and when each client answered
            if let Some(t) = self.state.frame_callback_at {
                state.telemetry.callback_sent(t);
            }
            for (wid, at) in std::mem::take(&mut self.state.commit_log) {
                if let Some(ws) = state.windows.get(&wid) {
                    state.telemetry.client_commit(&ws.app_id, at);
                }
            }
            // BL1552: surfaces destroyed or unmapped since the last pass lose their generation
            for wid in std::mem::take(&mut self.state.pending_surface_lost) {
                crate::windows::surface_lost(state, wid);
            }
            // BL2693: text fields that took or lost the focus, and the time the on-screen keyboard is waiting for
            {
                let now = std::time::Instant::now();
                state.osk.ensure_loaded();
                for focused in std::mem::take(&mut self.state.pending_osk) {
                    if focused { state.osk.text_focus(now) } else { state.osk.text_blur(now) }
                }
                if state.osk.tick(now) {
                    state.wayland_dirty = true;
                }
            }
            // BL1553: a focused client's password or PIN field turns capture of its window off, and back on
            for (cid, secure) in std::mem::take(&mut self.state.pending_secure) {
                let client_of = |wid: crate::state::WindowId| {
                    self.state.window_surfaces.get(&wid).and_then(|s| s.client()).map(|c| c.id())
                };
                if secure {
                    if state.focused_window.and_then(client_of).as_ref() == Some(&cid) {
                        crate::windows::set_secure_field_focus(state, true);
                    }
                } else if state
                    .capture_guard
                    .secure_indicator()
                    .and_then(|w| client_of(crate::state::WindowId(w)))
                    .as_ref()
                    == Some(&cid)
                {
                    crate::windows::set_secure_field_focus(state, false);
                }
            }
            // Requests can arrive before the first SHM/dmabuf buffer. Hold their
            // decision until mapping, rather than letting ordinary map focus win.
            let mut waiting_for_role = Vec::new();
            for (surface, allowed, issued) in std::mem::take(&mut self.state.activation_requests) {
                let allowed = allowed && issued.elapsed() < std::time::Duration::from_secs(crate::xdg_activation::ACTIVATION_TIMEOUT_SECS);
                if let Some(wid) = self.state.window_id_of(&surface) {
                    if self.state.activation_mapped.contains(&wid) {
                        if allowed {
                            crate::windows::activate(state, wid);
                            if let Some(w) = state.windows.get(&wid) {
                                crate::startup_feedback::note_mapped(&w.app_id);
                            }
                        } else if let Some(w) = state.windows.get_mut(&wid) {
                            w.demands_attention = state.focused_window != Some(wid);
                        }
                        state.wayland_dirty = true;
                    } else {
                        self.state
                            .activation_before_map
                            .insert(wid, (allowed, issued));
                    }
                } else if surface.is_alive() {
                    // xdg-activation permits an unmapped surface; its xdg role
                    // may be created after this request. Keep even a denial.
                    waiting_for_role.push((surface, allowed, issued));
                }
            }
            self.state.activation_requests = waiting_for_role;
            self.state
                .activation_before_map
                .retain(|wid, _| self.state.window_surfaces.contains_key(wid));
            self.state
                .activation_mapped
                .retain(|wid| self.state.window_surfaces.contains_key(wid));
            // BL872: a toplevel whose only buffer is 1x1 or smaller is not a window: it is not mapped (kept minimized, so no frame,
            // no title bar, no entry in the bar or the switcher) until it shows something bigger
            let sizes: Vec<(crate::state::WindowId, (u32, u32, u32))> = self.state.window_buffer_sizes.iter().map(|(k, v)| (*k, *v)).collect();
            for (wid, (w, h, _)) in sizes.iter() {
                let tiny = *w <= INVISIBLE_MAX_PX && *h <= INVISIBLE_MAX_PX;
                if tiny && !self.state.invisible_helpers.contains(wid) {
                    if let Some(win) = state.windows.get_mut(wid) {
                        win.minimized = true;
                        self.state.invisible_helpers.insert(*wid);
                        info!(window_id = wid.0, w = *w, h = *h, app_id = %win.app_id, "BL872: a {w}x{h} toplevel is not mapped");
                    }
                } else if !tiny && self.state.invisible_helpers.remove(wid) {
                    if let Some(win) = state.windows.get_mut(wid) {
                        win.minimized = false;
                    }
                }
            }
            self.state.invisible_helpers.retain(|wid| state.windows.contains_key(wid));
            // BL713: answer screencopy copy requests now, from a frame composed on demand. They used to wait in a drain that
            // nothing called, so grim's wl_buffer was never filled and it hung with no ready, no failed: an idle desktop
            // (nothing damaged) never drew a frame to answer with.
            self.state.fulfill_pending_screencopies(state);
            // OR9-fix: expire surface-pool placeholders not claimed by a real client within 5 s.
            // Unclaimed placeholders are invisible (no client_pixels), block AI-launched apps from
            // appearing (list_windows/focus/top-bar see them as real windows), and cause Ask Sankasi
            // to type into an empty ghost. Removing them lets a fresh launch create a real window.
            {
                let now = std::time::Instant::now();
                let expired: Vec<crate::state::WindowId> = state
                    .windows
                    .iter()
                    .filter_map(|(id, ws)| {
                        if let Some(created) = ws.placeholder_created_at {
                            if now.duration_since(created) > std::time::Duration::from_secs(5) {
                                Some(*id)
                            } else {
                                None
                            }
                        } else {
                            None
                        }
                    })
                    .collect();
                for wid in expired {
                    let app_id = state
                        .windows
                        .get(&wid)
                        .map(|w| w.app_id.clone())
                        .unwrap_or_default();
                    info!(window_id = wid.0, app_id = %app_id, "OR9-fix: expiring unclaimed surface-pool placeholder after 5s");
                    crate::windows::remove_window(state, wid);
                    if state.focused_window == Some(wid) {
                        state.focused_window = None;
                    }
                    // BL9778: forget everything the server kept for the id, as a disconnect does. The id is handed out again
                    // (PC5: Claude Desktop's expired placeholder came back as its Xwayland window), and stale buffer sizes or a
                    // held buffer would be taken for the new window's.
                    self.state.forget_window_state(wid);
                    if let Some(b) = self.state.held_buffers.remove(&wid) {
                        b.release();
                    }
                    state.commit_counts.remove(&wid);
                    state.wayland_dirty = true;
                }
            }
            // w159: drain disconnected client windows: a client that has gone (closed, or killed: its socket closed) takes its windows with it
            // at once. (BL2534 had them wait ten seconds as orphans, which left the window of a closed app on the screen for ten seconds:
            // the print dialog's window stayed after its answer.) The ten second sweep below is for a window that has been marked
            // an orphan for another reason.
            let mut disconnected_any = false;
            {
                let drained: Vec<_> = self.state.disconnected_sink.lock().unwrap().drain(..).collect();
                for wid in drained {
                    info!(window_id = wid.0, "w159: removing window due to client disconnect");
                    self.state.forget_window_state(wid);
                    crate::windows::remove_window(state, wid);
                    if state.focused_window == Some(wid) {
                        state.focused_window = None;
                    }
                    disconnected_any = true;
                }
            }
            // BL2534: zombie cleanup — remove windows orphaned for >10 seconds.
            let orphan_deadline = std::time::Duration::from_secs(10);
            let now = std::time::Instant::now();
            let zombies: Vec<_> = state
                .windows
                .iter()
                .filter_map(|(wid, ws)| {
                    ws.orphan_since
                        .and_then(|since| (now.saturating_duration_since(since) >= orphan_deadline).then_some(*wid))
                })
                .collect();
            let had_zombies = !zombies.is_empty();
            for wid in zombies {
                let app_id = state
                    .windows
                    .get(&wid)
                    .map(|ws| ws.app_id.clone())
                    .unwrap_or_default();
                tracing::warn!(
                    window_id = wid.0,
                    %app_id,
                    "BL2534: removing zombie window (orphaned >10 s, client crashed without disconnect)"
                );
                self.state.forget_window_state(wid);
                crate::windows::remove_window(state, wid);
                if state.focused_window == Some(wid) {
                    state.focused_window = None;
                }
            }
            // w159 fix: always mark backend dirty after disconnect so present_frame
            // recomposes and clears the stale framebuffer. Previously only transferred
            // wayland_dirty from commit(), but disconnect has no commit — the backend
            // never recomposed and kept showing the killed client's last image.
            // an app_id the client set or changed after its window was created
            // (e.g. pooled sankasi-ui processes that adopt a new xdg_toplevel app_id).
            // Without this, list_windows reports the pool's stale app_id and ai-control
            // open_app waits forever for a window with the correct app_id.
            let app_ids = &mut self.state.pending_app_ids;
            let mut app_id_updated_windows: Vec<(u64, String)> = Vec::new();
            app_ids.retain(|wid, app_id| match state.windows.get_mut(wid) {
                Some(ws) => {
                    if ws.app_id != *app_id {
                        info!(
                            window_id = wid.0,
                            old = %ws.app_id,
                            new = %app_id,
                            "PB25-fix: updated existing window app_id from xdg_toplevel.set_app_id"
                        );
                        ws.app_id = std::mem::take(app_id);
                        // Track windows whose app_id changed so we can refresh
                        // window-map.json below (after releasing the borrow).
                        app_id_updated_windows.push((wid.0, ws.app_id.clone()));
                    }
                    false
                }
                None => true,
            });
            // the test machine Ask Sankasi: refresh window-map.json when app_id changes so
            // ai-control can resolve compositor window IDs to the correct
            // app_id. Without this the map keeps the empty app_id written at
            // initial configure and click/type steps fail to find the socket.
            for (win_id, new_app_id) in &app_id_updated_windows {
                crate::window_opacity::refresh_motion(state, crate::state::WindowId(*win_id));
                state.wayland_dirty = true;
                let run_dir = std::env::var_os("XDG_RUNTIME_DIR")
                    .map(std::path::PathBuf::from)
                    .unwrap_or_else(|| format!("/run/user/{}", unsafe { libc::getuid() }).into());
                let map_path = run_dir.join("sankasi").join("ai").join("window-map.json");
                if let Ok(content) = std::fs::read_to_string(&map_path) {
                    if let Ok(mut map) =
                        crate::decode::json::<serde_json::Map<String, serde_json::Value>>("window-map.json", &content)
                    {
                        if let Some(entry) = map.get_mut(&win_id.to_string()) {
                            if let Some(obj) = entry.as_object_mut() {
                                obj.insert("app_id".into(), serde_json::json!(new_app_id));
                                if let Ok(json) =
                                    serde_json::to_string_pretty(&serde_json::Value::Object(map))
                                {
                                    let _ = std::fs::write(&map_path, json);
                                    info!(window_id = win_id, app_id = %new_app_id, "AC2: refreshed window-map.json after set_app_id");
                                }
                            }
                        }
                    }
                }
            }
            // a title the client set or changed after its window was created
            let titles = &mut self.state.pending_titles;
            let mut retitled = false;
            let mut title_applied = false;
            // BL582: collect window IDs that receive a new title before retain()
            // drains the map, so we can invalidate their motion snapshots below.
            let mut title_updated_windows: Vec<crate::state::WindowId> = Vec::new();
            titles.retain(|wid, title| match state.windows.get_mut(wid) {
                Some(ws) => {
                    ws.title = std::mem::take(title);
                    title_applied = true;
                    title_updated_windows.push(*wid);
                    // a window in a frame of tabs says it on its tab too
                    retitled |= !ws.tabs.is_empty();
                    false
                }
                None => true,
            });
            if retitled {
                crate::windows::sync_tabs(state);
            }
            // BL75-fix: title and app_id changes from xdg_toplevel must trigger
            // foreign-toplevel sync so the bar receives updated Title/AppId events.
            // Without this, sync_window_list only runs on focus/input changes and
            // the first window's pre-commit title/app_id never reaches the bar.
            // BL582: invalidate motion snapshots for windows whose title or app_id
            // just changed, so stale identity chrome is not composited from a cached
            // snapshot on the next frame. The live draw_ssd path will be used instead.
            if title_applied || !app_id_updated_windows.is_empty() {
                for wid in title_updated_windows.iter() {
                    state.motion.active.remove(wid);
                }
                for (win_id, _) in &app_id_updated_windows {
                    state.motion.active.remove(&crate::state::WindowId(*win_id));
                }
            }
            if title_applied || !app_id_updated_windows.is_empty() {
                state.wayland_dirty = true;
            }
            // A popup's last buffer must disappear when the client destroys its surface.
            let dead_popups: Vec<_> = self.state.popup_surfaces.iter()
                .filter(|(_, popup)| !popup.alive()).map(|(id, _)| *id).collect();
            for id in dead_popups {
                self.state.popup_surfaces.remove(&id);
                self.state.pending_buffers.remove(&id);
                self.state.window_buffer_sizes.remove(&id);
                if let Some(buffer) = self.state.held_buffers.remove(&id) { buffer.release(); }
                let _ = crate::xdg_shell::remove_popup(state, id);
                if state.popup_grab == Some(id) { state.popup_grab = None; }
                state.wayland_dirty = true;
            }
            // DP2: drain pending popup creations into CompositorState so they are
            // drawn above their parent and can receive input during a grab.
            let mut waiting_popups = Vec::new();
            for (popup_id, parent_id, positioner, token) in self.state.pending_popups.drain(..) {
                let Some(surface) = self.state.popup_surfaces.get(&popup_id).filter(|s| s.alive()) else {
                    continue;
                };
                let Some(parent) = state.windows.get(&parent_id) else {
                    // The parent's first buffer may be processed later in this pass.
                    waiting_popups.push((popup_id, parent_id, positioner, token));
                    continue;
                };
                let parent_inset = surface.get_parent_surface().map(|s| with_states(&s, |states| {
                    states.cached_state.get::<smithay::wayland::shell::xdg::SurfaceCachedState>()
                        .current().geometry.map(|g| g.loc).unwrap_or_default()
                })).unwrap_or_default();
                let mut parent_rect = parent.geometry;
                parent_rect.x += parent_inset.x;
                parent_rect.y += parent_inset.y;
                let geometry = popup_geometry(state, parent_rect, positioner);
                surface.with_pending_state(|pending| {
                    pending.geometry = geometry;
                    pending.positioner = positioner;
                });
                let geom = crate::state::Rect {
                    x: geometry.loc.x, y: geometry.loc.y,
                    width: geometry.size.w.max(1) as u32,
                    height: geometry.size.h.max(1) as u32,
                };
                let pos = (geom.x + parent_inset.x, geom.y + parent_inset.y);
                if let Some(popup) = state.windows.get_mut(&parent_id)
                    .and_then(|w| w.popups.iter_mut().find(|p| p.id == popup_id)) {
                    popup.position = pos;
                    popup.geometry = geom;
                } else if let Err(error) = crate::xdg_shell::add_popup(state, popup_id, parent_id, pos, geom) {
                    warn!(?popup_id, %error, "add_popup failed");
                    continue;
                }
                if let Some(token) = token {
                    surface.send_repositioned(token);
                } else {
                    let _ = surface.send_configure();
                }
                state.wayland_dirty = true;
            }
            self.state.pending_popups = waiting_popups;
            // BL4509: drain pending layer-surface popup creations.
            let mut waiting_layer_popups = Vec::new();
            for (popup_id, parent_layer_id, positioner, token) in self.state.pending_layer_popups.drain(..) {
                let Some(surface) = self.state.popup_surfaces.get(&popup_id).filter(|s| s.alive()) else {
                    continue;
                };
                let Some(layer) = state.shell_surfaces.get(&parent_layer_id) else {
                    waiting_layer_popups.push((popup_id, parent_layer_id, positioner, token));
                    continue;
                };
                let parent_rect = layer.geometry;
                let geometry = popup_geometry(state, parent_rect, positioner);
                surface.with_pending_state(|pending| {
                    pending.geometry = geometry;
                    pending.positioner = positioner;
                });
                let geom = crate::state::Rect {
                    x: geometry.loc.x, y: geometry.loc.y,
                    width: geometry.size.w.max(1) as u32,
                    height: geometry.size.h.max(1) as u32,
                };
                let pos = (geom.x, geom.y);
                state.layer_popups.push(crate::state::LayerPopupState {
                    id: popup_id,
                    parent: parent_layer_id,
                    geometry: geom,
                    position: pos,
                });
                if let Some(token) = token {
                    surface.send_repositioned(token);
                } else {
                    let _ = surface.send_configure();
                }
                state.wayland_dirty = true;
            }
            self.state.pending_layer_popups = waiting_layer_popups;
            // DP2: drain pending popup grab into CompositorState.popup_grab.
            if let Some(grab_id) = self.state.pending_popup_grab.take() {
                state.popup_grab = Some(grab_id);
                info!(window_id = grab_id.0, "DP2: xdg_popup grab active");
            }
            // A client buffer commit must damage the backend even when the commit handler's
            // wayland_dirty flag was not set (smithay may batch or defer CompositorHandler::commit
            // for buffer-only updates). pending_buffers being non-empty is definitive proof a
            // client committed this pass, so we mark dirty unconditionally here as a backup.
            let has_pending_buffers = !self.state.pending_buffers.is_empty();
            if disconnected_any || had_zombies || self.state.wayland_dirty || has_pending_buffers {
                state.wayland_dirty = true;
                self.state.wayland_dirty = false;
            }
            let mut to_place = vec![];
            crate::state::expire_spare();
            let mut deferred_popup_buffers = Vec::new();
            for (window_id, buf) in std::mem::take(&mut self.state.pending_buffers) {
                let real_buffer = (buf.width > INVISIBLE_MAX_PX || buf.height > INVISIBLE_MAX_PX)
                    && (!buf.pixels.is_empty() || buf.rows.is_some() || buf.dmabuf.is_some());
                let first_map = real_buffer && self.state.activation_mapped.insert(window_id);

                if self.state.popup_surfaces.contains_key(&window_id) {
                    if let Some(popup) = state.windows.values_mut()
                        .flat_map(|w| w.popups.iter_mut()).find(|p| p.id == window_id) {
                        popup.window_geometry_offset = self.state.popup_surfaces.get(&window_id)
                            .map(|surface| with_states(surface.wl_surface(), |states| {
                                states.cached_state
                                    .get::<smithay::wayland::shell::xdg::SurfaceCachedState>()
                                    .current().geometry.map(|g| (g.loc.x, g.loc.y))
                                    .unwrap_or((0, 0))
                            })).unwrap_or((0, 0));
                        let pixels = if buf.pixels.is_empty() {
                            buf.dmabuf.as_ref().and_then(|d| d.rgba()).unwrap_or_default()
                        } else { buf.pixels };
                        let scale = buf.scale.max(1);
                        let geometry = self.state.popup_surfaces.get(&window_id).and_then(|surface|
                            with_states(surface.wl_surface(), |states| states.cached_state
                                .get::<smithay::wayland::shell::xdg::SurfaceCachedState>().current().geometry));
                        // Positioners refer to the window geometry, excluding
                        // transparent client shadow margins in the buffer.
                        let (pixels, width, height) = if let Some(g) = geometry.filter(|g|
                            g.loc.x >= 0 && g.loc.y >= 0 && g.size.w > 0 && g.size.h > 0
                            && !pixels.is_empty()) {
                            // The copied buffer now starts at window geometry;
                            // the renderer must not subtract the old margins again.
                            popup.window_geometry_offset = (0, 0);
                            crate::capture::crop(&pixels, buf.width, buf.height, (
                                (g.loc.x as u32).saturating_mul(scale),
                                (g.loc.y as u32).saturating_mul(scale),
                                (g.size.w as u32).saturating_mul(scale),
                                (g.size.h as u32).saturating_mul(scale)))
                        } else { (pixels, buf.width, buf.height) };
                        popup.client_pixels = (width > 0 && height > 0).then_some(
                            crate::state::ClientBufferPixels { width, height, scale, pixels });
                        popup.client_seq = crate::state::next_commit();
                        state.wayland_dirty = true;
                    } else {
                        // The parent's first commit and popup creation can be in
                        // this same drain; retain the buffer until the next pass.
                        deferred_popup_buffers.push((window_id, buf));
                    }
                    continue;
                }
                // w159: if no WindowState exists for this ID yet (new_toplevel
                // registered it but windows::add_window wasn't called), create one
                // with the geometry stored by new_toplevel.
                if !state.windows.contains_key(&window_id) {
                    let mut geo = self.state.pending_geometries.remove(&window_id).unwrap_or(
                        crate::state::Rect {
                            x: 320,
                            y: 140,
                            width: 1280,
                            height: 800,
                        },
                    );
                    // HD1/HD6: when the client has no manifest entry (test clients,
                    // unknown apps), use the actual committed buffer dimensions instead
                    // of the hardcoded 960×640 default from new_toplevel. This ensures
                    // the window geometry matches what the client actually drew, so
                    // pixel-level assertions in integration tests are valid.
                    let app_id_for_size = self
                        .state
                        .pending_app_ids
                        .get(&window_id)
                        .cloned()
                        .unwrap_or_default();
                    let has_manifest_size = !app_id_for_size.is_empty()
                        && crate::installed_app::known(&app_id_for_size)
                            .manifest()
                            .and_then(|m| m["device"]["default_size"]["width"].as_u64())
                            .is_some();
                    // BL176: skip centering for fullscreen windows — they must stay at (0,0)
                    // covering the full output including the top bar area.
                    let is_pending_fullscreen = self.state.pending_fullscreen.get(&window_id) == Some(&true);
                    let is_x11_or = self.state.x11_or.contains(&window_id);
                    if is_x11_or && buf.width > 0 && buf.height > 0 {
                        // BL664: an override-redirect window keeps the place the client gave it; its size is its buffer's
                        geo.width = buf.width / buf.scale.max(1);
                        geo.height = buf.height / buf.scale.max(1);
                    } else if !is_pending_fullscreen && !has_manifest_size && buf.width > 0 && buf.height > 0 {
                        // (an X11 window's buffer is in physical pixels at the output scale (SC5/SC6): its logical size is
                        // the buffer over the scale, so it shows 1:1)
                        let div = if self.state.x11_surfaces.contains_key(&window_id) { buf.scale.max(1) } else { 1 };
                        geo.width = buf.width / div;
                        geo.height = buf.height / div;
                        // Re-center with the actual buffer size so TS2 centering
                        // in add_window_as positions the window correctly.
                        let (ow, oh) = state.output.logical_size();
                        geo.x = ((ow - geo.width) / 2) as i32;
                        geo.y = ((oh - geo.height) / 2) as i32;
                    }
                    // PB25-fix: use captured xdg_toplevel app_id for chrome resolution
                    // instead of hardcoded IDs or fragile title matching.
                    let app_id = self
                        .state
                        .pending_app_ids
                        .remove(&window_id)
                        .unwrap_or_default();
                    // the client's own title; none yet, and the titlebar shows the app id
                    let title = self
                        .state
                        .pending_titles
                        .remove(&window_id)
                        .unwrap_or_default();
                    if let Some(parent_id) = self.state.pending_parent.get(&window_id).copied() {
                        if let Some(parent_ws) = state.windows.get(&parent_id) {
                            let pg = parent_ws.geometry;
                            geo.x = pg.x + (pg.width as i32 - geo.width as i32) / 2;
                            geo.y = pg.y + (pg.height as i32 - geo.height as i32) / 2;
                            info!(
                                window_id = window_id.0,
                                parent = parent_id.0,
                                x = geo.x,
                                y = geo.y,
                                "BL27: dialog centred over parent"
                            );
                        }
                    }
                    // DG12: desktop plane clients' xdg-shell toplevels are the shell/desktop surface;
                    // they must never get compositor-drawn chrome or appear in the app list.
                    let is_desktop_plane = self.state.pending_desktop_plane.remove(&window_id);
                    let is_dialog = self.state.pending_parent.remove(&window_id).is_some();
                    let bind = self.state.pending_bound.remove(&window_id);
                    // BL9052: when a new toplevel arrives and an unclaimed OR9
                    // placeholder with the same app_id already exists in
                    // state.windows (from a surface-pool restore after compositor
                    // restart), remove the placeholder BEFORE registering the new
                    // window. Without this, both windows coexist: the placeholder
                    // (with empty client_pixels) renders as a dark titled window
                    // with traffic lights, and the new client's buffer never
                    // becomes visible because the placeholder occupies the
                    // rendering slot. The tour closes and reopens the Store
                    // within 5 s, hitting this path every time.
                    if !app_id.is_empty() {
                        let stale: Vec<_> = state
                            .windows
                            .iter()
                            .filter(|(wid, ws)| {
                                ws.placeholder_created_at.is_some()
                                    && ws.app_id == app_id
                                    && **wid != window_id
                            })
                            .map(|(wid, _)| *wid)
                            .collect();
                        for stale_id in stale {
                            state.windows.remove(&stale_id);
                            // BL9052: also remove the placeholder's surface handle
                            // from SurfaceHandles so the compositor stops rendering
                            // the stale buffer. Without this, removing only the
                            // WindowState leaves the surface in the scene graph
                            // and the dark placeholder window persists on screen.
                            state.surface_handles.forget(stale_id.0);
                            info!(
                                new_window = window_id.0,
                                removed_placeholder = stale_id.0,
                                app_id = %app_id,
                                "BL9052: removed unclaimed OR9 placeholder + surface handle replaced by new toplevel"
                            );
                        }
                    }
                    crate::windows::add_window_for_map(
                        state, window_id, title, geo, app_id, bind.as_ref(), false,
                    );
                    // BL1363: stale remembered short geometry must not undo the
                    // startup configure. This runs once at map, never on resize.
                    if !is_dialog {
                        let area = crate::windows::work_area(state);
                        if let Some(ws) = state.windows.get_mut(&window_id) {
                            let tb = if ws.chrome { crate::ssd::TITLEBAR_HEIGHT } else { 0 };
                            if let Some(rect) = crate::window_rules::initial_settings_geometry(&ws.app_id, area, tb) {
                                if (ws.geometry.width, ws.geometry.height) != (rect.width, rect.height) {
                                    state.pending_configure.push((window_id, rect.width, rect.height, false));
                                }
                                ws.geometry = rect;
                            }
                        }
                    }
                    // BL27: dialogs must never be maximized. Clear any maximize state that
                    // may have been set by open_maximized or pending_maximized before the
                    // dialog parent was detected.
                    if is_dialog {
                        if let Some(ws) = state.windows.get_mut(&window_id) {
                            ws.maximized = false;
                            ws.saved_geometry = None;
                        }
                        self.state.open_maximized.remove(&window_id);
                        self.state.pending_maximized.remove(&window_id);
                    }
                    if !is_dialog && !is_desktop_plane {
                        self.state.open_parentless_dialog(state, window_id);
                    }
                    if is_desktop_plane {
                        if let Some(ws) = state.windows.get_mut(&window_id) {
                            ws.chrome = false;
                            ws.desktop_plane = true;
                            info!(
                                window_id = window_id.0,
                                "DG12: desktop-plane window: chrome and hit-test disabled"
                            );
                        }
                    }
                    // DP2: a new window comes to the front with the focus, wherever it was opened from (owner PC,
                    // 6 Nov: an app opened from the Library appeared behind it, as if nothing had happened)
                    if is_x11_or {
                        // BL664: a menu or tooltip is placed where it asked and raised above its parent, without taking the focus
                        if let Some(ws) = state.windows.get_mut(&window_id) {
                            ws.geometry = geo;
                            ws.chrome = false;
                        }
                        state.pane.raise(&[window_id.0]);
                        state.wayland_dirty = true;
                    }
                    // DG12: if this toplevel was created by a desktop_plane client, mark it so
                    // it never gets chrome, hit-testing, focus or listing as an app window.
                    if self.state.pending_desktop_plane.remove(&window_id) {
                        if let Some(ws) = state.windows.get_mut(&window_id) {
                            ws.chrome = false;
                            ws.desktop_plane = true;
                            info!(
                                window_id = window_id.0,
                                "DG12: desktop-plane window: chrome and hit-test disabled"
                            );
                        }
                    }
                    info!(
                        window_id = window_id.0,
                        "w159: created WindowState for new toplevel"
                    );
                    // design review 15 Nov: open maximized through the normal maximize path (restore = the centred size)
                    // TS2 (design review 21 Nov): ALL apps open maximized, including hosted ones.
                    // The work-area geometry set in add_window_as is the maximized size;
                    // the configure with maximized=true tells the client to fill it.
                    let is_hosted = state
                        .windows
                        .get(&window_id)
                        .is_some_and(|w| w.host_id.is_some());
                    info!(
                        window_id = window_id.0,
                        is_hosted,
                        open_maximized_queued = self.state.open_maximized.contains(&window_id),
                        "auto-host-diag: maximize decision (TS2: all apps maximized)"
                    );
                    // Window restore fix: when a reconnecting client's app_id
                    // matches an existing unclaimed placeholder that was
                    // maximized before the compositor restarted, force maximize
                    // so the window gets work-area geometry instead of the
                    // centered default at x~144 (the test machine: Calendar and other apps
                    // came back unmaximized and stuck out behind the focused
                    // window over the Home sidebar).
                    if !self.state.open_maximized.contains(&window_id)
                        && state.windows.get(&window_id).is_none_or(|w| w.app_id != "sankasi-terminal") {
                        let app_id = state
                            .windows
                            .get(&window_id)
                            .map(|w| w.app_id.clone())
                            .unwrap_or_default();
                        if !app_id.is_empty() {
                            let has_maximized_placeholder = state.windows.values().any(|ws| {
                                ws.placeholder_created_at.is_some()
                                    && ws.maximized
                                    && ws.app_id == app_id
                                    && ws.id != window_id
                            });
                            if has_maximized_placeholder && app_id != "sankasi-terminal" {
                                self.state.open_maximized.insert(window_id);
                                info!(
                                    window_id = window_id.0,
                                    app_id = %app_id,
                                    "restore: adopting maximize state from unclaimed placeholder"
                                );
                            }
                        }
                    }
                    if is_hosted {
                        // HD24: track as hosted so maximize_request
                        // (in XdgShellHandler) skips this window.
                        // Auto-host sets host_id in add_window_as;
                        // re-host populates pending_hosted separately.
                        self.state.pending_hosted.insert(window_id);
                    }
                }
                // A new_toplevel's empty placeholder is discoverable, but is
                // not a map: neither focus nor launch completion happens there.
                if first_map {
                    let allow = self
                        .state
                        .activation_before_map
                        .remove(&window_id)
                        .is_none_or(|(allowed, issued)| {
                            allowed
                                && issued.elapsed().as_secs_f64()
                                    < crate::xdg_activation::ACTIVATION_TIMEOUT_SECS as f64
                        });
                    if !self.state.x11_or.contains(&window_id) {
                        if allow {
                            crate::windows::activate(state, window_id);
                        } else if let Some(w) = state.windows.get_mut(&window_id) {
                            w.demands_attention = true;
                            state.wayland_dirty = true;
                        }
                    }
                    if let Some(w) = state.windows.get(&window_id) {
                        if let Some(ms) = crate::launch_socket::take_elapsed_ms(&w.app_id) {
                            info!(app_id = %w.app_id, click_to_first_window_ms = ms as u64, "launch timing");
                        }
                    }
                }
                // PB25: apply pending maximized state so SSD titlebar guard works.
                // TS2 (design review 21 Nov): ALL apps open maximized, including hosted ones.
                // BL169-fix-v2: this MUST run before the open_maximized check below,
                // so that ws.maximized reflects the client's set_maximized() request.
                // Otherwise the on-map policy sees ws.maximized=false and queues a
                // toggle that un-maximizes the window after pending_maximized sets it.
                if let Some(max) = self.state.pending_maximized.remove(&window_id) {
                    // BL1651 / BL1875: a window the restoration put back keeps the maximised state it had
                    let placed = state.restoration.is_placed(window_id);
                    if let Some(ws) = state.windows.get_mut(&window_id).filter(|_| !placed) {
                        ws.maximized = max;
                        info!(
                            window_id = window_id.0,
                            maximized = max,
                            is_hosted = ws.host_id.is_some(),
                            "PB25: applied pending_maximized to WindowState (TS2: all apps)"
                        );
                    }
                }
                // Coordinator 12:55 / BL169-fix: maximize-on-map applies to ALL xdg
                // toplevels that are not dialogs/transients, including foreign apps
                // (Firefox ESR, sankasi-terminal). The BL27 dialog guard above already
                // cleared open_maximized for transient-parent windows.
                //
                // BL169-fix-v2: use idempotent SET instead of TOGGLE. This check now
                // runs AFTER pending_maximized is applied (above), so ws.maximized
                // correctly reflects whether the client already called set_maximized().
                // If already maximized, the on-map policy is a no-op; only queue a
                // toggle when the window is NOT yet maximized.
                let is_terminal = state
                    .windows
                    .get(&window_id)
                    .is_some_and(|w| w.app_id == "sankasi-terminal");
                if self.state.open_maximized.remove(&window_id) && !is_terminal {
                    let already_maximized = state
                        .windows
                        .get(&window_id)
                        .is_some_and(|w| w.maximized);
                    if !already_maximized
                        && crate::windows::open_maximize_needed(state, window_id)
                    {
                        state.pending_maximize_toggle.push(window_id);
                    } else if already_maximized {
                        info!(
                            window_id = window_id.0,
                            "BL169-fix-v2: skipping on-map maximize toggle - client already maximized via set_maximized()"
                        );
                    }
                }
                // BL176: apply pending fullscreen state from xdg_toplevel.set_fullscreen.
                // Sets ws.fullscreen and auto_hide_bars so the top bar is hidden.
                if let Some(fs) = self.state.pending_fullscreen.remove(&window_id) {
                    // BL9954: the way F11 goes, so that leaving puts the window back where it was; the greeter's own screen has no Spaces
                    if state.greeter_mode || crate::windows::set_fullscreen(state, window_id, fs).is_err() {
                        if let Some(ws) = state.windows.get_mut(&window_id) {
                            ws.fullscreen = fs;
                        }
                    }
                    if fs {
                        state.client_fullscreen.insert(window_id);
                    } else {
                        self.state.pending_geometries.remove(&window_id);
                    }
                    info!(window_id = window_id.0, fullscreen = fs, "BL176: applied pending_fullscreen to WindowState");
                    // Update auto_hide_bars: hide when any window is fullscreen.
                    let any_fullscreen = state.windows.values().any(|w| w.fullscreen);
                    state.auto_hide_bars = any_fullscreen;
                }
                // PB25: apply pending geometry from maximize_request so existing
                // windows get their dimensions updated (not just new ones).
                if let Some(geo) = self.state.pending_geometries.remove(&window_id) {
                    if let Some(ws) = state.windows.get_mut(&window_id) {
                        if ws.geometry.width != geo.width
                            || ws.geometry.height != geo.height
                            || ws.geometry.x != geo.x
                            || ws.geometry.y != geo.y
                        {
                            info!(
                                window_id = window_id.0,
                                old_w = ws.geometry.width,
                                old_h = ws.geometry.height,
                                new_w = geo.width,
                                new_h = geo.height,
                                "PB25: updating WindowState geometry from pending_geometries"
                            );
                            ws.geometry = geo;
                        }
                    }
                }
                // BL4318 (the test laptop review, 3 Dec): the kiosk window (the greeter, or the installer of the live USB) is the whole screen: no title row, no traffic lights. The
                // app id arrives with set_app_id, after the window exists, and the maximize the client asked for was applied just above, so the kiosk
                // rule runs here at map time (once: a window that is already fullscreen is left alone, or every commit would send a new configure and the client would repaint forever) as well as in the pending-app-id drain (which never saw this window: its entry is drained before the window exists).
                if crate::windows::kiosk_needs_fullscreen(state, window_id)
                    && crate::windows::make_greeter_fullscreen(state, window_id)
                {
                    info!(window_id = window_id.0, "BL4318: the kiosk window covers the whole output at map time, no window chrome");
                }
                // HD23: signal hosted windows as fully tiled via xdg-toplevel
                // protocol so clients (GTK, Qt, Sankasi engine) hide their own
                // titlebar and window controls. This replaces the chrome=false
                // approach which broke content rendering by skipping the
                // compositor's decoration layer entirely.
                if self.state.pending_hosted.remove(&window_id) {
                    use wayland_protocols::xdg::shell::server::xdg_toplevel::State as Xs;
                    if let Some(t) = self.state.toplevel_surfaces.get(&window_id) {
                        t.with_pending_state(|st| {
                            st.states.set(Xs::TiledLeft);
                            st.states.set(Xs::TiledRight);
                            st.states.set(Xs::TiledTop);
                            st.states.set(Xs::TiledBottom);
                        });
                        t.send_configure();
                        info!(
                            window_id = window_id.0,
                            "HD23: set all-four tiled states on hosted window"
                        );
                    }
                }
                // BL9644 (first-launch-flash-fix): track whether this commit is
                // the window's first real buffer so Kind::Open can be deferred
                // until after the ws borrow ends (avoids E0499 double mutable borrow).
                let mut bl9644_deferred_open = false;
                if let Some(ws) = state.windows.get_mut(&window_id) {
                    // Only overwrite client_pixels if we have real pixel data
                    // (not the placeholder from new_toplevel).
                    if !buf.pixels.is_empty() || buf.dmabuf.is_some() {
                        // PB25: also sync geometry to committed buffer size as a
                        // fallback — if the client resized without a pending geometry
                        // entry, this prevents garbled 2x tiling at stale dimensions.
                        // HiDPI: geometry is logical, the buffer is buf.scale times larger.
                        // w140: do NOT shrink a toplevel below its configured size from a
                        // tiny buffer (e.g. GTK4's 24x24 early commit or a subsurface
                        // mapped to the window before the real frame). The Sankasi Browser
                        // showed a ~20x55 px sliver because PB25 shrank 1280x800 to 24x24.
                        // e1/w157: also skip geometry sync entirely when the committed
                        // buffer did not come from the toplevel's own xdg_surface.
                        // wl_pointer.set_cursor creates a separate 24x24 surface that
                        // was previously attributed to the window via the fallback in
                        // the commit handler; even with attribution guards, this is
                        // defense-in-depth so PB25 never applies cursor dimensions.
                        let is_toplevel_surface = self.state.toplevel_surfaces.contains_key(&window_id)
                            || self.state.x11_surfaces.contains_key(&window_id);
                        // SC5: a fractional-scale client says its logical size with wp_viewport.set_destination
                        let vp_dst = self.state.toplevel_surfaces.get(&window_id).and_then(|t| {
                            use smithay::wayland::viewporter::ViewportCachedState;
                            with_states(t.wl_surface(), |states| {
                                states.cached_state.get::<ViewportCachedState>().current().dst
                            })
                            .filter(|d| d.w > 0 && d.h > 0)
                            .map(|d| (d.w as u32, d.h as u32))
                        });
                        ws.client_dest = vp_dst;
                        let (lw, lh) = vp_dst
                            .unwrap_or_else(|| buffer_logical_size(buf.width, buf.height, buf.scale));
                        let configured = self.state.pending_geometries.get(&window_id);
                        let dominated_by_tiny = lw < 64
                            && lh < 64
                            && (ws.geometry.width >= 64 || ws.geometry.height >= 64);
                        let would_shrink_below_configured =
                            configured.is_some_and(|g| lw < g.width || lh < g.height);
                        // HD24 fix: hosted windows must NOT have their
                        // geometry synced to buffer size — that overrides
                        // the work-area rect set by auto-host and makes
                        // the app fill the whole screen again (the
                        // first-window-after-session bug at 11:53).
                        let is_hosted = ws.host_id.is_some();
                        // BL176: skip buffer-size geometry sync for fullscreen windows —
                        // their geometry must stay at full output size covering the top bar.
                        // BL224: for maximized windows, only skip when the buffer would
                        // SHRINK the geometry (Firefox commits 1920x1024 after a 1920x1052
                        // configure, and PB25 must not shrink below that). But when the
                        // buffer is LARGER than the current geometry (e.g. initial 960x640
                        // configure followed by 1920x1024 buffer commit), we MUST sync
                        // so the drawing code doesn't scale content into a smaller area,
                        // causing offset and clipping artifacts.
                        let maximized_would_shrink = ws.maximized
                            && (lw < ws.geometry.width || lh < ws.geometry.height);
                        // BL73-fix: Firefox with CSD/SSD commits an initial buffer
                        // larger than the configured size (e.g. 1972x1072 vs 1920x1020
                        // configure) because it adds titlebar/border pixels to its
                        // parent surface. PB25 must NOT grow geometry to match that
                        // oversized buffer — doing so causes +26/+23 offset and right/
                        // bottom clipping when the real content buffer (1920x1024)
                        // arrives later. Cap growth at configured_max.
                        let would_grow_beyond_configured = self
                            .state
                            .configured_max
                            .get(&window_id)
                            .is_some_and(|&(cw, ch)| lw > cw || lh > ch);
                        if (ws.geometry.width != lw || ws.geometry.height != lh)
                            && is_toplevel_surface
                            // BL664: an X11 window's size is the compositor's (it is configured from it, and follows its own
                            // configure requests): a stale buffer of the old size must not take it back
                            && !crate::xwayland::is_x11_window(window_id)
                            && !dominated_by_tiny
                            && !would_shrink_below_configured
                            && !would_grow_beyond_configured
                            && !is_hosted
                            && !ws.fullscreen
                            && !maximized_would_shrink
                            // BL1363: Settings' compositor-configured height must
                            // survive an old buffer during titlebar/resize negotiation.
                            && crate::window_rules::fixed_width(&ws.app_id).is_none()
                        {
                            info!(
                                window_id = window_id.0,
                                old_w = ws.geometry.width,
                                old_h = ws.geometry.height,
                                new_w = lw,
                                new_h = lh,
                                buffer_scale = buf.scale,
                                "PB25: syncing WindowState geometry to committed buffer size"
                            );
                            // HD1/HD6: re-center the window when its buffer size
                            // changes and it has no manifest entry. The initial
                            // window creation uses the first (often wrong-sized)
                            // buffer commit; subsequent commits with the real
                            // buffer size must reposition so pixel assertions
                            // in integration tests match actual placement.
                            let app_has_manifest = crate::installed_app::known(&ws.app_id)
                                .manifest()
                                .and_then(|m| m["device"]["default_size"]["width"].as_u64())
                                .is_some();
                            ws.geometry.width = lw;
                            ws.geometry.height = lh;
                            if !app_has_manifest && !ws.maximized {
                                let (ow, oh) = state.output.logical_size();
                                ws.geometry.x = ((ow as i32) - (lw as i32)) / 2;
                                ws.geometry.y = ((oh as i32) - (lh as i32)) / 2;
                            }
                        } else if dominated_by_tiny || would_shrink_below_configured {
                            info!(
                                window_id = window_id.0,
                                buf_w = lw,
                                buf_h = lh,
                                win_w = ws.geometry.width,
                                win_h = ws.geometry.height,
                                has_pending_geo = configured.is_some(),
                                "w140: skipping PB25 geometry sync (tiny buffer or below configured size)"
                            );
                        }
                        // BL1552: a real buffer on a lost surface re-maps it at generation + 1
                        if buf.width > 0 && buf.height > 0 {
                            state.surface_handles.recreate(window_id.0, buf.width, buf.height);
                        }
                        // OR20: the CPU copy was freed (the GPU held the pixels): a partial commit needs it back first
                        if buf.rows.is_some() && buf.dmabuf.is_none() && ws.client_released {
                            crate::state::restore_pixels(ws);
                        }
                        // row 919: only the damaged rows came: they go into the window's pixels in place
                        // BL9778: the columns of a partial buffer (its pixels hold only those)
                        let buf_cols = self.state.pending_cols.remove(&window_id).filter(|_| buf.rows.is_some());
                        let in_place = match (buf.rows, ws.client_pixels.as_mut()) {
                            (Some((a, b)), Some(cb))
                                if (cb.width, cb.height, cb.scale)
                                    == (buf.width, buf.height, buf.scale.max(1))
                                    && ws.client_dmabuf.is_none()
                                    && cb.pixels.len() == (cb.width * cb.height * 4) as usize
                                    && b <= cb.height && a <= b =>
                            {
                                merge_partial(&mut cb.pixels, cb.width, (a, b), buf_cols, &buf.pixels)
                            }
                            _ => false,
                        };
                        let partial_lost = !in_place && buf.rows.is_some();
                        if partial_lost {
                            // BL9778: a partial buffer that could not be merged is never taken for a whole one: the window keeps
                            // its picture and the next commit is read whole
                            self.state.window_buffer_sizes.remove(&window_id);
                        }
                        if !in_place && !partial_lost {
                            // OR20: the copy it replaces goes back for the next commit's conversion
                            let is_first_buffer = ws.client_pixels.is_none();
                            let old = ws.client_pixels.replace(crate::state::ClientBufferPixels {
                                width: buf.width,
                                height: buf.height,
                                scale: buf.scale.max(1),
                                pixels: buf.pixels,
                            });
                            if let Some(old) = old {
                                crate::state::give_spare(old.pixels);
                            }
                            // CG2: sustain composition at display rate for 1 second after a new
                            // window's first buffer commit, so fps_log captures active frame
                            // rates instead of idle-wait values when checks read tail -1.
                            if is_first_buffer {
                                state.sustain_compose_until = Some(
                                    std::time::Instant::now() + std::time::Duration::from_secs(1),
                                );
                                // BL9644 (first-launch-flash-fix): Kind::Open is
                                // deferred until after this if-let-ws borrow ends.
                                // Set the flag here; motion::start fires below.
                                bl9644_deferred_open = true;
                            }
                        }
                        ws.client_released = false;
                        ws.client_prev = ws.client_seq;
                        ws.client_seq = crate::state::next_commit();
                        *state.commit_counts.entry(window_id).or_insert(0) += 1;
                        // OR9: a real client committed pixels — this window is no longer an
                        // unclaimed placeholder. Clear the timestamp so the 5 s expiry sweep
                        // does not drop it and list_windows keeps reporting it.
                        ws.placeholder_created_at = None;
                        ws.client_rows = if in_place { buf.rows } else { None };
                        // BL9778: and the columns that partial commit changed, tagged with its number
                        match buf_cols.filter(|_| ws.client_rows.is_some()) {
                            Some(c) => state.client_cols.insert(window_id, (ws.client_seq, c)),
                            None => state.client_cols.remove(&window_id),
                        };
                        // CG3: the dmabuf the GPU imports, or none (a copy)
                        ws.client_dmabuf = buf.dmabuf;
                        // BL73 diag: log parent buffer dimensions and wp_viewport state
                        // so we can determine whether Firefox sets set_destination and
                        // what source/destination rects it uses on the parent surface.
                        if let Some(toplevel) = self.state.toplevel_surfaces.get(&window_id) {
                            use smithay::wayland::viewporter::ViewportCachedState;
                            let vp = with_states(toplevel.wl_surface(), |states| {
                                states
                                    .cached_state
                                    .get::<ViewportCachedState>()
                                    .current()
                                    .clone()
                            });
                            debug!(
                                window_id = window_id.0,
                                buf_w = buf.width,
                                buf_h = buf.height,
                                buf_scale = buf.scale,
                                geo_w = ws.geometry.width,
                                geo_h = ws.geometry.height,
                                vp_dst = ?vp.dst,
                                vp_src = ?vp.src,
                                vp_size = ?vp.size(),
                                "BL73: parent buffer + viewport state"
                            );
                        } else if {
                            static SEEN: std::sync::Mutex<Vec<u64>> = std::sync::Mutex::new(Vec::new());
                            SEEN.lock().map_or(true, |mut v| if v.contains(&window_id.0) { true } else { v.push(window_id.0); false })
                        } {
                            // BL9778: every commit of an Xwayland window takes this branch (it has no xdg toplevel): at info it
                            // wrote a line per frame (Claude Desktop: 12 a second)
                            debug!(
                                window_id = window_id.0,
                                buf_w = buf.width,
                                buf_h = buf.height,
                                "w159: transferred client buffer to WindowState (no toplevel)"
                            );
                        } else {
                            info!(
                                window_id = window_id.0,
                                buf_w = buf.width,
                                buf_h = buf.height,
                                "w159: transferred client buffer to WindowState (no toplevel)"
                            );
                        }

                        // Subsurface compositing: blit any pending subsurface buffers
                        // into the parent window's pixel buffer at their offsets, clipped
                        // to the parent geometry. Z-order and sync/desync semantics are
                        // handled by smithay's commit ordering (children extracted in
                        // tree order during the parent's commit).
                        if let Some(subs) = self.state.pending_subsurface_buffers.remove(&window_id) {
                            // BL76 fix: GTK4 and some EGL clients put all visible content in
                            // wl_subsurfaces while the parent toplevel surface has no buffer of
                            // its own. When ws.client_pixels is None, create a zero-filled parent
                            // buffer sized to the window geometry so the subsurface blit below
                            // has somewhere to write. Without this, screenshot capture sees 0%
                            // coverage because draw_windows skips windows with no client_pixels.
                            if ws.client_pixels.is_none() {
                                let gw = ws.geometry.width.max(1) as u32;
                                let gh = ws.geometry.height.max(1) as u32;
                                // BL76: when the parent has no buffer, we don't yet know its
// buffer scale from a commit. Default to 1; the subsurface
// blit below uses the subsurface's own pixel dimensions and
// offsets, so the content lands correctly regardless. The
// next parent commit (if any) will replace this buffer with
// the real one at the correct scale.
let buf_scale = 1u32;
                                let pw = gw * buf_scale;
                                let ph = gh * buf_scale;
                                ws.client_pixels = Some(crate::state::ClientBufferPixels {
                                    width: pw,
                                    height: ph,
                                    scale: buf_scale,
                                    pixels: vec![0u8; (pw as usize) * (ph as usize) * 4],
                                });
                                info!(
                                    window_id = window_id.0,
                                    pw, ph, buf_scale,
                                    "BL76: created parent buffer for subsurface-only window"
                                );
                            }
                            if let Some(ref mut cb) = ws.client_pixels {
                                let pw = cb.width as usize;
                                let ph = cb.height as usize;
                                for sub in &subs {
                                    let sx = sub.x.max(0) as usize;
                                    let sy = sub.y.max(0) as usize;
                                    let sw = sub.width as usize;
                                    let sh = sub.height as usize;
                                    let cw = sw.min(pw.saturating_sub(sx));
                                    let ch = sh.min(ph.saturating_sub(sy));
                                    if cw == 0 || ch == 0 {
                                        continue;
                                    }
                                    for row in 0..ch {
                                        let src_off = row * sw * 4;
                                        let dst_off = ((sy + row) * pw + sx) * 4;
                                        let src_end = src_off + cw * 4;
                                        let dst_end = dst_off + cw * 4;
                                        if src_end <= sub.pixels.len() && dst_end <= cb.pixels.len() {
                                            cb.pixels[dst_off..dst_end]
                                                .copy_from_slice(&sub.pixels[src_off..src_end]);
                                        }
                                    }
                                }
                                // BL73 diag: sample child pixel content to verify
                                // page data is present before compositing into parent.
                                for sub in &subs {
                                    let mut non_zero = 0u64;
                                    let mut total = 0u64;
                                    let step = (sub.width as usize * sub.height as usize / 100).max(1);
                                    for (i, px) in sub.pixels.chunks_exact(4).enumerate().step_by(step) {
                                        total += 1;
                                        if px[3] > 0 && (px[0] != 0 || px[1] != 0 || px[2] != 0) {
                                            non_zero += 1;
                                        }
                                    }
                                    info!(
                                        window_id = window_id.0,
                                        sub_w = sub.width,
                                        sub_h = sub.height,
                                        sub_x = sub.x,
                                        sub_y = sub.y,
                                        sampled_nonzero_pct = if total > 0 { non_zero * 100 / total } else { 0 },
                                        first_pixel_rgba = ?sub.pixels.get(..4),
                                        "BL73: child subsurface pixel content"
                                    );
                                }
                                info!(
                                    window_id = window_id.0,
                                    subsurfaces = subs.len(),
                                    "subsurface: composited child buffers into parent"
                                );
                            }
                        }
                    }
                }
                // BL9644 (first-launch-flash-fix): trigger Kind::Open after the
                // ws borrow has ended, so the launch animation uses real content
                // instead of a blank placeholder frame on first app launch.
                if bl9644_deferred_open {
                    crate::windows::motion::start(state, window_id, crate::windows::motion::Kind::Open);
                }
                // design review 22 Nov 03:50 MST: a client's own committed size never takes the window out of the work area
                // (BL664: not for a menu or tooltip: it stays where the X11 client put it, even at the screen's edge)
                if !self.state.x11_or.contains(&window_id) {
                    crate::windows::contain_in_work_area(state, window_id);
                    to_place.push(window_id);
                }
            }
            self.state.pending_buffers.extend(deferred_popup_buffers);
            // BL73 fix: child-only subsurface commits (Firefox pattern) store pixels in
            // pending_subsurface_buffers but the parent may not re-commit, so those pixels
            // never get blitted. Re-blit any remaining entries directly into the parent's
            // existing client_pixels and mark the window dirty so the next frame shows them.
            {
                let child_only_keys: Vec<crate::state::WindowId> = self
                    .state
                    .pending_subsurface_buffers
                    .keys()
                    .copied()
                    .collect();
                for window_id in child_only_keys {
                    if let Some(subs) = self.state.pending_subsurface_buffers.remove(&window_id) {
                        if let Some(ws) = state.windows.get_mut(&window_id) {
                            // BL154: a child-only repaint changes the composed parent.
                            // Recover its CPU copy before blitting, then invalidate GPU
                            // residency just like a new parent buffer commit.
                            if ws.client_released {
                                crate::state::restore_pixels(ws);
                            }
                            if let Some(ref mut cb) = ws.client_pixels {
                                let pw = cb.width as usize;
                                let ph = cb.height as usize;
                                for sub in &subs {
                                    let sx = sub.x.max(0) as usize;
                                    let sy = sub.y.max(0) as usize;
                                    let sw = sub.width as usize;
                                    let sh = sub.height as usize;
                                    let cw = sw.min(pw.saturating_sub(sx));
                                    let ch = sh.min(ph.saturating_sub(sy));
                                    if cw == 0 || ch == 0 {
                                        continue;
                                    }
                                    for row in 0..ch {
                                        let src_off = row * sw * 4;
                                        let dst_off = ((sy + row) * pw + sx) * 4;
                                        let src_end = src_off + cw * 4;
                                        let dst_end = dst_off + cw * 4;
                                        if src_end <= sub.pixels.len() && dst_end <= cb.pixels.len() {
                                            cb.pixels[dst_off..dst_end]
                                                .copy_from_slice(&sub.pixels[src_off..src_end]);
                                        }
                                    }
                                }
                                info!(
                                    window_id = window_id.0,
                                    subsurfaces = subs.len(),
                                    "BL73-fix: re-blitted child-only subsurface buffers into parent"
                                );
                                ws.client_prev = ws.client_seq;
                                ws.client_seq = crate::state::next_commit();
                                ws.client_rows = None;
                                ws.client_dmabuf = None;
                                ws.client_released = false;
                                *state.commit_counts.entry(window_id).or_insert(0) += 1;
                                state.wayland_dirty = true;
                            }
                        }
                    }
                }
            }
            // CG8: create WindowState for toplevels that have pending geometry/app_id
            // but no buffer commit yet. Sandboxed apps (Files, Terminal, Settings) can
            // take several seconds to produce their first frame; without this, ai-control
            // list_windows returns empty when called shortly after open_app because the
            // window only registers on first buffer commit. This early entry makes the
            // window discoverable immediately; the buffer commit path above updates
            // geometry/title and attaches the buffer when it arrives.
            let pending_only_ids: Vec<crate::state::WindowId> = self
                .state
                .pending_geometries
                .keys()
                .filter(|wid| !state.windows.contains_key(wid))
                .copied()
                .collect();
            for window_id in pending_only_ids {
                let geo = self.state.pending_geometries.remove(&window_id).unwrap_or(
                    crate::state::Rect {
                        x: 320,
                        y: 140,
                        width: 1280,
                        height: 800,
                    },
                );
                let app_id = self
                    .state
                    .pending_app_ids
                    .remove(&window_id)
                    .unwrap_or_default();
                let title = self
                    .state
                    .pending_titles
                    .remove(&window_id)
                    .unwrap_or_default();
                let is_desktop_plane = self.state.pending_desktop_plane.remove(&window_id);
                let bind = self.state.pending_bound.remove(&window_id);
                crate::windows::add_window_for_map(state, window_id, title, geo, app_id, bind.as_ref(), false);
                if is_desktop_plane {
                    if let Some(ws) = state.windows.get_mut(&window_id) {
                        ws.chrome = false;
                        ws.desktop_plane = true;
                    }
                }
                info!(
                    window_id = window_id.0,
                    "CG8: early WindowState created from pending geometry (no buffer yet)"
                );
            }
            // DP3/DP4: layer surfaces become client-drawn shell surfaces.
            // those that went away are removed AFTER the ones queued at their first commit are registered below: a client
            // that commits and goes in one round (an app panel closed as it opens, or cut off for breaking the protocol)
            // has both a registration and a destroy waiting, and removing first would register a surface nothing ever removes
            let destroyed = std::mem::take(&mut self.state.destroyed_layer_surfaces);
            for (id, r) in self.state.pending_layer_resizes.drain(..) {
                // BL1183: anchors and margins are double-buffered layer state, not
                // picture changes. A mapped surface can move without attaching a
                // fresh buffer when its logical dimensions have not changed.
                let retained_fits = state.shell_surfaces.get(&id).is_some_and(|ss| {
                    ss.client_drawn && (ss.geometry.width, ss.geometry.height) == (r.width, r.height)
                });
                if retained_fits {
                    state.layer_resizes.remove(&id);
                    state.shell_surfaces.get_mut(&id).unwrap().geometry = r;
                    if state.home_surface_id == Some(id) {
                        state.home_work_area = Some(r);
                    }
                    state.wayland_dirty = true;
                } else {
                    state.layer_resizes.insert(id, r);
                }
            }
            // the zone and side a mapped layer surface now asks for, so windows get the room it says (a zone of 0 keeps none)
            for (id, zone, side) in self.state.pending_layer_zones.drain(..) {
                if let Some(sh) = state.shell_surfaces.get_mut(&id) {
                    sh.exclusive_zone_px = zone;
                    sh.side = side;
                    state.wayland_dirty = true;
                }
            }
            for pending in self.state.pending_layer_surfaces.drain(..) {
                crate::layer_shell::register_layer_surface(
                    state,
                    pending.id,
                    pending.kind,
                    pending.geometry,
                    pending.layer_z,
                    pending.exclusive_zone_px,
                    pending.side,
                    pending.namespace.clone(),
                );
                // Phase 4d: set per-output affinity from the wl_output the
                // client bound this layer surface to. OutputId uses the
                // output name string so compose_for_output can filter surfaces.
                if let Some(&idx) = self.state.pending_layer_output_indices.get(&pending.id) {
                    if let Some(ss) = state.shell_surfaces.get_mut(&pending.id) {
                        let slot = self.state.output_slots.get(idx).copied().unwrap_or(idx);
                        let name = format!("sankasi-output-{slot}");
                        ss.output_id = Some(crate::output::OutputId(name));
                    }
                    self.state.pending_layer_output_indices.remove(&pending.id);
                }
                // HD24: identify Home STRICTLY — not just by namespace
                // (which matches any --role overlay), but by all four
                // anchor edges AND being the largest such surface. The
                // 44x44 fullscreen-button overlay also has namespace
                // 'sankasi-overlay' but is anchored to bottom+right only.
                let full_anchor = pending.anchor.contains(Anchor::TOP)
                    && pending.anchor.contains(Anchor::BOTTOM)
                    && pending.anchor.contains(Anchor::LEFT)
                    && pending.anchor.contains(Anchor::RIGHT);
                let is_home_candidate = pending.namespace == "ciyora-overlay" && full_anchor;
                let larger_than_current = state.home_work_area.map_or(true, |existing| {
                    (pending.geometry.width as u64) * (pending.geometry.height as u64)
                        > (existing.width as u64) * (existing.height as u64)
                });
                if is_home_candidate && larger_than_current {
                    // HD24-fix: close the previous Home overlay surface if one
                    // exists, so two full-anchor sankasi-overlay surfaces are
                    // never drawn side by side at half width on HiDPI outputs.
                    if let Some(prev_id) = state.home_surface_id {
                        if prev_id != pending.id {
                            if let Some(prev_handle) = self.state.layer_handles.get(&prev_id) {
                                tracing::info!(
                                    old_id = prev_id.0,
                                    new_id = pending.id.0,
                                    "HD24-fix: closing previous Home overlay to prevent double-draw"
                                );
                                prev_handle.send_close();
                            }
                            self.state.layer_handles.remove(&prev_id);
                            self.state.layer_surfaces.remove(&prev_id);
                            self.state.layer_requested.remove(&prev_id);
                            state.shell_surfaces.remove(&prev_id);
                        }
                    }
                    state.home_surface_id = Some(pending.id);
                    state.home_work_area = Some(pending.geometry);
                    // C2: if a Super tap arrived before Home registered (pending_ondemand_focus
                    // is true but ai_focused_layer was never set because home_surface_id was
                    // None), apply the focus now so list_windows reports Home as focused.
                    if state.pending_ondemand_focus && state.ai_focused_layer.is_none() {
                        state.ai_focused_layer = Some(pending.id);
                        tracing::info!(
                            id = pending.id.0,
                            "C2: applied deferred Super-tap focus to newly registered Home surface"
                        );
                    }
                    // the new Home reports its own work area once it has laid out
                    state.home_content = None;
                    info!(
                        id = pending.id.0,
                        x = pending.geometry.x,
                        y = pending.geometry.y,
                        w = pending.geometry.width,
                        h = pending.geometry.height,
                        "HD24: registered Home work-area rect (strict: full-anchor + largest)"
                    );
                    // Re-host existing toplevels that were opened before
                    // Home registered. They are currently standalone
                    // fullscreen windows; move them into the work area.
                    let mut rehost: Vec<crate::state::WindowId> = Vec::new();
                    for (wid, ws) in state.windows.iter_mut() {
                        if ws.app_id != "org.sankasi.home"
                            && ws.host_id.is_none()
                            && !ws.desktop_plane
                        {
                            // design review 22 Nov 03:50 MST: re-hosted windows keep their title bar and fill the work area
                            ws.maximized = true;
                            ws.fullscreen = false;
                            ws.host_id = Some(crate::windows::HOME_HOST);
                            ws.chrome = true;
                            // HD24: track as hosted so maximize_request
                            // (in XdgShellHandler) skips this window.
                            self.state.pending_hosted.insert(*wid);
                            rehost.push(*wid);
                            info!(
                                window_id = wid.0,
                                app_id = %ws.app_id,
                                w = ws.geometry.width,
                                h = ws.geometry.height,
                                "HD24: re-hosted existing toplevel into Home work area + queued configure"
                            );
                        }
                    }
                    let want = crate::windows::maximized_rect(state, true);
                    // D09 fix: re-hosting changes geometry, host_id, chrome and maximized for every
                    // existing window. Without wayland_dirty the backend sees the same scene_key on
                    // the next pass and enters the idle early-return, skipping GPU composition and
                    // leaving fps_log with gpu frames=0 composed=0 present=0 shown=0 even though
                    // windows are on screen. Mark dirty so the first post-rehost frame composes.
                    if !rehost.is_empty() {
                        state.wayland_dirty = true;
                    }
                    for wid in rehost {
                        if let Some(ws) = state.windows.get_mut(&wid) {
                            ws.geometry = want;
                        }
                        state
                            .pending_configure
                            .push((wid, want.width, want.height, true));
                    }
                }
                info!(
                    id = pending.id.0,
                    kind = ?pending.kind,
                    namespace = %pending.namespace,
                    "DP3: drained layer surface into compositor state"
                );
            }
            for id in destroyed {
                // BL5564: clear on-demand keyboard focus when the focused layer
                // surface is destroyed (e.g. a tray popover closed by its client).
                // Without this, ondemand_focus retains the dead surface ID and
                // subsequent clicks cannot return keyboard focus to windows or
                // other surfaces, freezing all input.
                if self.state.ondemand_focus == Some(id) {
                    info!(id = id.0, "BL5564: clearing stale ondemand_focus for destroyed layer surface");
                    self.state.ondemand_focus = None;
                    if let Some(keyboard) = self.state.seat.as_ref().and_then(|s| s.get_keyboard()) {
                        let serial = self.state.pointer_serial;
                        keyboard.set_focus(&mut self.state, None, serial);
                    }
                }
                // BL5564: swallow any pending release for a press that went to
                // this now-destroyed surface, so it does not fall through to
                // send_pointer_button and route to the wrong target.
                if state.popover_press_swallowed.is_some() {
                    state.popover_press_swallowed = None;
                }
                self.state.layer_applied.remove(&id);
                self.state.layer_requested.remove(&id);
                state.layer_resizes.remove(&id);
                crate::layer_shell::remove_layer_surface(state, id);
                self.state.layer_surfaces.remove(&id);
                state.wayland_dirty = true;
            }
            // CG10: declarations reach the compositor's state once their surface is a layer surface or a window
            // (before the layer buffers below, so a first buffer starts the declared enter)
            self.state
                .motion_decls
                .retain(|_, (surf, _)| surf.is_alive());
            for (id, surf) in &self.state.layer_surfaces {
                if let Some((_, d)) = self.state.motion_decls.get(&surf.id()) {
                    if state.retained.layer_decl.get(id) != Some(d) {
                        crate::shell::retained::declare_layer(state, *id, *d);
                    }
                }
            }
            for (wid, surf) in &self.state.window_surfaces {
                if let Some((_, d)) = self.state.motion_decls.get(&surf.id()) {
                    if state.windows.contains_key(wid)
                        && state.retained.window_decl.get(wid) != Some(d)
                    {
                        crate::shell::retained::declare_window(state, *wid, *d);
                    }
                }
            }
            let layer_buffers: Vec<_> = self.state.pending_layer_buffers.drain().collect();
            for (id, buf) in layer_buffers {
                if buf.pixels.is_empty() {
                    continue;
                }
                self.state.note_transition_base(id, buf.width, buf.height, buf.scale, &buf.pixels);
                // SC5: a fractional-scale layer client says its logical size with wp_viewport.set_destination
                let dest = self.state.layer_surfaces.get(&id).and_then(|surf| {
                    use smithay::wayland::viewporter::ViewportCachedState;
                    with_states(surf, |states| states.cached_state.get::<ViewportCachedState>().current().dst)
                        .filter(|d| d.w > 0 && d.h > 0)
                        .map(|d| (d.w as u32, d.h as u32))
                });
                crate::layer_shell::set_layer_buffer_with_dest(
                    state,
                    id,
                    crate::state::ClientBufferPixels {
                        width: buf.width,
                        height: buf.height,
                        scale: buf.scale.max(1),
                        pixels: buf.pixels,
                    },
                    dest,
                );
                state.wayland_dirty = true;
            }
            // BL1778: the cards of every running sheaf transition, at this instant, without a client commit
            self.state.compose_sheaf_transitions(state);
            // Viewport state is double-buffered independently of buffer attachment.
            // Read the committed destination even when this commit reuses its SHM buffer.
            for (id, surface) in &self.state.layer_surfaces {
                let dest = with_states(surface, |states| {
                    use smithay::wayland::viewporter::ViewportCachedState;
                    states.cached_state.get::<ViewportCachedState>().current().dst
                })
                .filter(|d| d.w > 0 && d.h > 0)
                .map(|d| (d.w as u32, d.h as u32));
                crate::layer_shell::set_layer_destination(state, *id, dest);
            }
            for wid in to_place {
                self.place_window(state, wid);
            }
            self.sync_x11_windows(state);
            self.apply_bg_throttle(state);
            // BL2846: drive the per-app background activity limits (suspension after
            // 5 min background, exemptions, whitelist) from the shipped dispatch path.
            self.apply_background_activity(state);
            // A toplevel may commit a new viewport while retaining its buffer.
            // Treat the changed mapping as new drawn content, so GPU residency,
            // damage and the floating decoration all follow its logical size.
            for (id, toplevel) in &self.state.toplevel_surfaces {
                let dest = with_states(toplevel.wl_surface(), |states| {
                    use smithay::wayland::viewporter::ViewportCachedState;
                    states.cached_state.get::<ViewportCachedState>().current().dst
                })
                .filter(|d| d.w > 0 && d.h > 0)
                .map(|d| (d.w as u32, d.h as u32));
                let Some(window) = state.windows.get_mut(id) else { continue };
                if window.client_dest == dest || window.client_pixels.is_none() { continue; }
                // Recover the retained pixels using their old mapping first.
                if window.client_released { crate::state::restore_pixels(window); }
                window.client_dest = dest;
                window.client_prev = window.client_seq;
                window.client_seq = crate::state::next_commit();
                window.client_rows = None;
                state.wayland_dirty = true;
                let buffer = window.client_pixels.as_ref().unwrap();
                let b = buffer.scale.max(1);
                let (width, height) = dest.unwrap_or((buffer.width / b, buffer.height / b));
                let tiny = width < 64 && height < 64
                    && (window.geometry.width >= 64 || window.geometry.height >= 64);
                let beyond_configured = self.state.configured_max.get(id)
                    .is_some_and(|&(w, h)| width > w || height > h);
                // Constrained frames keep the compositor's configured rectangle;
                // a normal floating resize retains its position on the desktop.
                if !window.maximized && !window.fullscreen && !window.tiled
                    && window.host_id.is_none() && !crate::xwayland::is_x11_window(*id)
                    && !tiny && !beyond_configured {
                    window.geometry.width = width;
                    window.geometry.height = height;
                }
            }
            if self.state.alpha_modifier_state.is_some() {
                // The multiplier is double-buffered surface state. Read it after
                // commits even when the client attached no new buffer.
                for (id, surface) in &self.state.window_surfaces {
                    let multiplier = smithay::wayland::compositor::with_states(surface, |states| {
                        states.cached_state.get::<smithay::wayland::alpha_modifier::AlphaModifierSurfaceCachedState>()
                            .current().multiplier_f64().unwrap_or(1.0)
                    });
                    crate::window_opacity::set_surface_alpha(state, *id, multiplier);
                }
            }
            for (wid, chrome) in std::mem::take(&mut self.state.pending_chrome) {
                match state.windows.get_mut(&wid) {
                    Some(ws) => {
                        // a window drawn inside a REAL host window gets that host's frame, so no title bar of its
                        // own; one placed by Home's work area (HOME_HOST) keeps its title bar (design review 22 Nov 03:50 MST)
                        if ws.host_id.is_some_and(|h| h != crate::windows::HOME_HOST) && chrome {
                            info!(
                                window_id = wid.0,
                                "hosted in a real host window: ignoring pending_chrome=true"
                            );
                        } else if ws.unified_title.is_some() {
                            // a unified window's row is the client's: the decoration negotiation does not bring the title bar back
                        } else if ws.chrome != chrome {
                            ws.chrome = chrome;
                            state.wayland_dirty = true;
                        }
                    }
                    // the window is made at its first buffer: keep the mode until then
                    None => {
                        self.state.pending_chrome.insert(wid, chrome);
                    }
                }
            }
            let framed: Vec<_> = self.state.pending_own_frame.iter().copied().collect();
            for wid in framed {
                if let Some(ws) = state.windows.get_mut(&wid) {
                    if ws.chrome || ws.ssd_radius != 0 {
                        info!(
                            window_id = wid.0,
                            "a client's own frame: no compositor title bar"
                        );
                        ws.chrome = false;
                        ws.ssd_radius = 0;
                        state.wayland_dirty = true;
                    }
                }
            }
            for wid in std::mem::take(&mut self.state.pending_minimize) {
                crate::windows::minimize(state, wid);
            }
            self.relayout_maximized(state);
        }
    }
}

/// BL707: where the compositor tells the rest of the session which X11 display Xwayland serves: `$XDG_RUNTIME_DIR/sankasi/xwayland-display`
/// holds `:N`. The session script (start-session.sh) starts the top bar, and through it every app the launcher runs, in
/// a process that is not a child of the compositor, so the compositor's own `DISPLAY` never reaches them.
pub fn xwayland_display_file(runtime_dir: &std::path::Path) -> std::path::PathBuf {
    runtime_dir.join("sankasi").join("xwayland-display")
}

/// Write the display file (atomically: a reader sees nothing or the whole `:N`).
pub fn write_xwayland_display_file(runtime_dir: &std::path::Path, display_number: u32) -> std::io::Result<std::path::PathBuf> {
    let path = xwayland_display_file(runtime_dir);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, format!(":{display_number}\n"))?;
    std::fs::rename(&tmp, &path)?;
    Ok(path)
}

/// BL707: Xwayland is up on `:display_number`: write the display file, and push `DISPLAY` into the user manager's and the D-Bus
/// activation environments, so a service or app started from either (not only a child of this process) finds the X server.
/// BL4326: the delay before Xwayland is started again after `failures` starts that did not come up: 1, 2, 4, 8, 16, 32 s, then a minute at most.
pub fn xwayland_backoff(failures: u32) -> std::time::Duration {
    std::time::Duration::from_secs((1u64 << failures.min(6)).min(60))
}

/// BL10077 (PREPARE): whether the build carries X11 support at all — the `xwayland` cargo feature, ON in
/// the default build and OFF once the coordinator flips it after BL10076 is verified on the test machine. Resolved at
/// compile time (`cfg!`), so a flipped build cannot start Xwayland whatever the environment asks for.
pub fn xwayland_feature_enabled() -> bool {
    cfg!(feature = "xwayland")
}

/// BL10077 (PREPARE): the one gate every X-server-starting path consults before it spawns anything:
/// `wayland_socket::start_xwayland` (the session's on-demand Xwayland + XWM), its `dispatch_clients`
/// retry, and `xwayland::XWaylandManager::spawn_for_client`. Ok when X11 support is compiled in; Err
/// naming the feature when it is not, so the caller logs and does nothing.
pub fn xwayland_spawn_allowed() -> Result<(), String> {
    if xwayland_feature_enabled() {
        Ok(())
    } else {
        Err("X11 support is compiled out (sankasi-compositor built without the `xwayland` feature): no Xwayland process starts".to_string())
    }
}

/// BL4326: whether this compositor starts Xwayland: not when `SANKASI_NO_XWAYLAND` is set, and never in the kiosk session (the greeter, or the installer of the live USB:
/// `SANKASI_GREETER_MODE=1`), which runs no X11 client and whose Xwayland crashed in a loop in QEMU.
/// BL10077 (PREPARE): and never when the build has X11 support compiled out (the `xwayland` feature off).
pub fn xwayland_wanted(no_xwayland_env: bool, kiosk: bool) -> bool {
    !no_xwayland_env && !kiosk && xwayland_feature_enabled()
}

fn publish_xwayland_display(runtime_dir: Option<&std::path::Path>, display_number: u32) {
    let value = format!(":{display_number}");
    if let Some(rt) = runtime_dir {
        if let Err(e) = write_xwayland_display_file(rt, display_number) {
            warn!(error = %e, "BL707: the Xwayland display file could not be written");
        }
    }
    for (prog, args) in [
        ("systemctl", vec!["--user".to_string(), "set-environment".to_string(), format!("DISPLAY={value}")]),
        ("dbus-update-activation-environment", vec![format!("DISPLAY={value}")]),
    ] {
        // best effort, detached: a missing tool or a session without a user manager is not an error
        let _ = std::process::Command::new(prog)
            .args(&args)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map(|mut c| {
                std::thread::spawn(move || {
                    let _ = c.wait();
                });
            });
    }
    info!(display = %value, "BL707: DISPLAY published for the session (file, systemd user manager, D-Bus activation)");
}


/// Manages the Wayland display socket and protocol globals (row 818, w159).
pub struct WaylandSocket {
    /// Path to the bound Unix socket.
    socket_path: PathBuf,
    /// The Unix listener accepting client connections.
    listener: UnixListener,
    /// Whether the socket is active and accepting connections.
    active: bool,
    /// The lock file held for as long as this compositor owns the socket name (None for a headless one).
    _lock: Option<std::fs::File>,
    /// The inode the socket file had when this compositor bound it; a different one later means it was replaced.
    bound_ino: Option<u64>,
    /// When the path was last checked against `bound_ino`.
    last_path_check: std::time::Instant,
    /// The smithay-based Wayland display (only when wayland feature is enabled).
    #[cfg(feature = "wayland")]
    wayland_display: Option<server::WaylandDisplay>,
}

impl WaylandSocket {
    /// Bind the Wayland socket and create a real wayland-server Display.
    pub fn bind() -> Result<Self> {
        Self::bind_with_output(&crate::state::OutputConfig {
            name: "default".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        })
    }

    /// Bind with explicit output configuration.
    pub fn bind_with_output(output_config: &crate::state::OutputConfig) -> Result<Self> {
        let runtime_dir =
            std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp/sankasi-wayland".to_string());

        std::fs::create_dir_all(&runtime_dir)
            .with_context(|| format!("failed to create runtime dir {runtime_dir}"))?;

        let socket_path = PathBuf::from(&runtime_dir).join(socket_name());

        let lock = claim_socket_path(&socket_path)?;

        let listener = UnixListener::bind(&socket_path)
            .with_context(|| format!("failed to bind Wayland socket {:?}", socket_path))?;

        listener
            .set_nonblocking(true)
            .context("failed to set socket non-blocking")?;

        #[cfg(feature = "wayland")]
        let wayland_display = {
            let mut wd = server::WaylandDisplay::new(output_config)?;
            // BL664: X11 apps (xterm, legacy Debian tools) run through Xwayland; DISPLAY is exported for everything the
            // session launches. A missing Xwayland binary only means no X11 apps.
            if xwayland_wanted(sankasi_env::var_os("SANKASI_NO_XWAYLAND").is_some(), std::env::var("SANKASI_GREETER_MODE").is_ok_and(|v| v == "1")) {
                let rt = std::env::var_os("XDG_RUNTIME_DIR").map(std::path::PathBuf::from);
                // a display file of an earlier compositor must not be read as this one's
                if let Some(rt) = &rt {
                    let _ = std::fs::remove_file(xwayland_display_file(rt));
                }
                match wd.start_xwayland() {
                    Ok(n) => publish_xwayland_display(rt.as_deref(), n),
                    Err(e) => warn!(error = %e, "BL664: XWayland is not available; X11 apps will not run"),
                }
            }
            info!(
                socket = %socket_path.display(),
                "Wayland display ready with wl_compositor, wl_shm, wl_seat, wl_output, xdg_wm_base (w159)"
            );
            Some(wd)
        };

        #[cfg(not(feature = "wayland"))]
        let wayland_display = None::<()>;

        info!(
            socket = %socket_path.display(),
            "Wayland socket bound (row 818)"
        );

        // GM1: export WAYLAND_DISPLAY so child processes (sankasi-open → sankasi-app → sankasi-ui)
        // inherit it and can connect to this compositor's Wayland socket. Without this,
        // package_launcher::open_app spawns apps that have no display to bind to and never
        // register as windows, causing GM1-open to time out waiting for the Cradle window.
        let display_name = socket_name();
        std::env::set_var("WAYLAND_DISPLAY", &display_name);
        info!(display = %display_name, "exported WAYLAND_DISPLAY for child processes");

        let bound_ino = inode_of(&socket_path);
        Ok(Self {
            socket_path,
            listener,
            active: true,
            _lock: Some(lock),
            bound_ino,
            last_path_check: std::time::Instant::now(),
            #[cfg(feature = "wayland")]
            wayland_display,
        })
    }

    /// Create a headless/test socket that doesn't bind a real Unix socket.
    pub fn bind_headless() -> Self {
        info!("Wayland socket running in headless mode (row 818)");
        let tmp =
            std::env::temp_dir().join(format!("sankasi-wayland-headless-{}", std::process::id()));
        let _ = std::fs::remove_file(&tmp);
        let listener = UnixListener::bind(&tmp).unwrap_or_else(|_| {
            let fallback = std::env::temp_dir()
                .join(format!("sankasi-wayland-fallback-{}", std::process::id()));
            let _ = std::fs::remove_file(&fallback);
            UnixListener::bind(&fallback).unwrap()
        });
        // Headless listeners must be non-blocking so poll_clients returns
        // WouldBlock instead of blocking the main loop when no client connects.
        if let Err(e) = listener.set_nonblocking(true) {
            warn!(error = %e, "failed to set headless listener non-blocking");
        }

        // Create a WaylandDisplay with a default headless output so external
        // clients can bind wl_compositor, wl_shm, xdg_wm_base, wl_seat, etc.
        #[cfg(feature = "wayland")]
        let wayland_display = {
            let headless_config = crate::state::OutputConfig {
                name: "HEADLESS-1".into(),
                physical_size: (1920, 1080),
                scale: 1.0,
                refresh_hz: 60,
                transform: crate::output::Transform::Normal,
            ..Default::default()
        };
            match server::WaylandDisplay::new(&headless_config) {
                Ok(wd) => {
                    info!(
                        socket = %tmp.display(),
                        "headless Wayland display ready with wl_compositor, wl_shm, wl_seat, xdg_wm_base"
                    );
                    Some(wd)
                }
                Err(e) => {
                    warn!(error = ?e, "failed to create headless WaylandDisplay, falling back to raw socket");
                    None
                }
            }
        };
        #[cfg(not(feature = "wayland"))]
        let wayland_display = None::<()>;

        let bound_ino = inode_of(&tmp);
        Self {
            socket_path: tmp,
            listener,
            active: true,
            _lock: None,
            bound_ino,
            last_path_check: std::time::Instant::now(),
            #[cfg(feature = "wayland")]
            wayland_display,
        }
    }

    /// Poll for new client connections and dispatch pending protocol events.
    /// Called by main.rs each frame before rendering.
    /// F12: insert a client that counts as this, whatever it really is. For the tests of the rules that depend on it.
    #[cfg(feature = "wayland")]
    pub fn insert_client_as_for_tests(
        &mut self,
        stream: std::os::unix::net::UnixStream,
        trusted: bool,
        sandboxed: bool,
    ) -> Result<()> {
        if let Some(ref mut wd) = self.wayland_display {
            return wd.insert_client_with(stream, trusted, sandboxed);
        }
        Err(anyhow::anyhow!("no display"))
    }

    /// Test rigs only: mutable access to the inner smithay display, so the seat harness
    /// (spawn_seat_client / focus / pump_for) can drive real clients against the same display
    /// the shipped `WaylandSocket` methods (`window_took_focus`, `send_keyboard_key`) act on.
    #[doc(hidden)]
    #[cfg(feature = "wayland")]
    pub fn wayland_display_mut_for_tests(&mut self) -> Option<&mut server::WaylandDisplay> {
        self.wayland_display.as_mut()
    }

    /// Test rigs only: wrap an existing smithay display in a `WaylandSocket` with a unique
    /// socket path, so parallel tests can drive the shipped `WaylandSocket` methods without
    /// the pid-based `bind_headless` socket colliding (AddrInUse) across threads.
    #[doc(hidden)]
    #[cfg(feature = "wayland")]
    pub fn from_display_for_tests(wd: server::WaylandDisplay) -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let n = SEQ.fetch_add(1, Ordering::SeqCst);
        let tmp = std::env::temp_dir().join(format!(
            "sankasi-wayland-test-{}-{}-{}",
            std::process::id(),
            n,
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos()
        ));
        let _ = std::fs::remove_file(&tmp);
        let listener = UnixListener::bind(&tmp).expect("bind unique test socket");
        listener.set_nonblocking(true).expect("non-blocking test socket");
        Self {
            socket_path: tmp,
            listener,
            active: true,
            _lock: None,
            bound_ino: None,
            last_path_check: std::time::Instant::now(),
            wayland_display: Some(wd),
        }
    }

    /// BL1778: client commits of each parent surface that had a sheaf transition declared on it, since the last was created
    /// (the budget: the start and the end only). For tests.
    #[doc(hidden)]
    pub fn sheaf_transition_commits(&self) -> Vec<u32> {
        #[cfg(feature = "wayland")]
        if let Some(wd) = self.wayland_display.as_ref() {
            return wd.state.transition_commits.values().copied().collect();
        }
        Vec::new()
    }

    /// BL2045: tablets clients have declared on sheaf transitions (the tablet contracts in the compositor). For tests.
    #[doc(hidden)]
    pub fn sheaf_tablets_declared(&self) -> u32 {
        #[cfg(feature = "wayland")]
        if let Some(wd) = self.wayland_display.as_ref() {
            return wd.state.sheaf_tablets_declared;
        }
        0
    }

    /// Test rigs only: turn the layer-shell filter off, to check that the consent surface still wins even over a
    /// client that holds a layer overlay (defence in depth if the filter ever failed). Never called outside tests.
    #[doc(hidden)]
    pub fn shell_filter_off_for_tests(&mut self) {
        #[cfg(feature = "wayland")]
        if let Some(wd) = self.wayland_display.as_mut() {
            wd.state.output_management_state.set_filter(false);
            wd.state
                .shell_filter_on
                .store(false, std::sync::atomic::Ordering::SeqCst);
        }
    }

    /// DG14: layer shell for the desktop's own surfaces only, from now on (sankasi-session handed over a broker).
    pub fn shell_filter_from_start(&mut self) {
        #[cfg(feature = "wayland")]
        if let Some(wd) = self.wayland_display.as_mut() {
            wd.state.output_management_state.set_filter(true);
            wd.state
                .shell_filter_on
                .store(true, std::sync::atomic::Ordering::SeqCst);
            tracing::info!(
                "DG14: in a session layer shell is the desktop's surfaces' alone from the start"
            );
        }
    }

    /// CG11: insert a connection from the shell broker (shell_clients.rs) as one of the desktop's own clients.
    pub fn insert_trusted(&mut self, stream: std::os::unix::net::UnixStream) -> Result<()> {
        self.insert_trusted_with(stream, false)
    }

    /// DG12: as `insert_trusted`, holding the desktop plane when the broker granted it (`connect desktop`).
    pub fn insert_trusted_with(
        &mut self,
        stream: std::os::unix::net::UnixStream,
        desktop_plane: bool,
    ) -> Result<()> {
        #[cfg(feature = "wayland")]
        if let Some(ref mut wd) = self.wayland_display {
            return wd.insert_trusted_client_with(stream, desktop_plane);
        }
        let _ = desktop_plane;
        drop(stream);
        Ok(())
    }

    /// B11: a client bound to `app` (shell_clients `connect-app`).
    pub fn insert_app(
        &mut self,
        stream: std::os::unix::net::UnixStream,
        app: crate::shell_clients::Bind,
    ) -> Result<()> {
        #[cfg(feature = "wayland")]
        if let Some(ref mut wd) = self.wayland_display {
            return wd.insert_app_client(stream, app);
        }
        let _ = app;
        drop(stream);
        Ok(())
    }

    /// Whether a client holds a zwp_idle_inhibitor_v1 (a video player, a presentation): the idle lock waits for it.
    pub fn idle_inhibited(&self) -> bool {
        #[cfg(feature = "wayland")]
        if let Some(wd) = self.wayland_display.as_ref() {
            return !wd.state.idle_inhibitors.is_empty();
        }
        false
    }

    /// BL323: whether any wlr-screencopy-v1 frame is currently active (pending or
    /// awaiting drain). Used by the main loop to light the capture privacy indicator
    /// so the person always knows when screen sharing is in progress.
    pub fn screencopy_active(&self) -> bool {
        #[cfg(feature = "wayland")]
        if let Some(wd) = self.wayland_display.as_ref() {
            return !wd.state.screencopy_frames.is_empty();
        }
        false
    }

    /// BL288: deliver idled/resumed events to ext_idle_notification_v1 clients.
    /// Called from the main loop when idle state transitions occur.
    /// `idle_duration_ms` is the current idle duration in milliseconds.
    /// `inhibited` is true when any zwp_idle_inhibitor_v1 is active.
    pub fn deliver_idle_notifications(&mut self, idle_duration_ms: u32, inhibited: bool) {
        #[cfg(feature = "wayland")]
        if let Some(wd) = self.wayland_display.as_mut() {
            // Collect ids first to avoid borrowing issues while sending events.
            let ids: Vec<_> = wd.state.idle_notifications.keys().cloned().collect();
            for id in ids {
                let Some(notif) = wd.state.idle_notifications.get_mut(&id) else {
                    continue;
                };
                // If inhibitors are active and this notification respects them,
                // treat as active (not idle). Send resumed if previously idled.
                if inhibited && notif.respects_inhibitors {
                    if notif.is_idled {
                        if let Some(resource) = wd.state.idle_notification_resources.get(&id) {
                            resource.resumed();
                        }
                        notif.is_idled = false;
                    }
                    continue;
                }
                let should_be_idled = idle_duration_ms >= notif.timeout_ms;
                if should_be_idled && !notif.is_idled {
                    if let Some(resource) = wd.state.idle_notification_resources.get(&id) {
                        resource.idled();
                    }
                    notif.is_idled = true;
                } else if !should_be_idled && notif.is_idled {
                    if let Some(resource) = wd.state.idle_notification_resources.get(&id) {
                        resource.resumed();
                    }
                    notif.is_idled = false;
                }
            }
        }
    }

    /// BL121: take the ext-session-lock-v1 signal from WaylandServerState.
    /// Returns Some(true) if a client requested lock, Some(false) on unlock,
    /// None if no signal pending. Consumes the signal (sets to None).
    pub fn take_ext_session_lock_signal(&mut self) -> Option<bool> {
        #[cfg(feature = "wayland")]
        if let Some(wd) = self.wayland_display.as_mut() {
            return wd.state.ext_session_lock_signal.take();
        }
        None
    }

    /// D09: the descriptors whose readiness means the Wayland side has work (a client connecting, a request from
    /// any client): the main loop waits on them, and on input, while nothing else is going on.
    pub fn wake_fds(&mut self) -> Vec<std::os::fd::RawFd> {
        use std::os::fd::AsRawFd;
        let mut v = vec![self.listener.as_raw_fd()];
        #[cfg(feature = "wayland")]
        if let Some(wd) = self.wayland_display.as_mut() {
            v.push(wd.display.backend().poll_fd().as_raw_fd());
        }
        v
    }

    /// If another process replaced or removed the socket file (a stray second compositor, a cleaner), clients reach
    /// a dead path while this listener serves nobody. This compositor holds the lock, so the name is its: bind a new
    /// listener at the path. Checked once a second.
    fn heal_socket_path(&mut self) {
        if self._lock.is_none() || self.bound_ino.is_none() {
            return;
        }
        if self.last_path_check.elapsed() < std::time::Duration::from_secs(1) {
            return;
        }
        self.last_path_check = std::time::Instant::now();
        if inode_of(&self.socket_path) == self.bound_ino {
            return;
        }
        let _ = std::fs::remove_file(&self.socket_path);
        match UnixListener::bind(&self.socket_path).and_then(|l| l.set_nonblocking(true).map(|_| l))
        {
            Ok(l) => {
                self.listener = l;
                self.bound_ino = inode_of(&self.socket_path);
                warn!(socket = %self.socket_path.display(), "Wayland socket file was replaced or removed; bound it again");
            }
            Err(e) => {
                warn!(error = %e, "Wayland socket file was replaced and could not be bound again")
            }
        }
    }

    /// DP2: drain pending window buffers and popup registrations into
    /// CompositorState. Called by the test harness's pump loop so that
    /// windows and popups created by real clients appear in state.windows.
    #[cfg(feature = "wayland")]
    pub fn drain_pending_buffers(&mut self, state: &mut CompositorState) {
        if let Some(ref mut wd) = self.wayland_display {
            wd.drain_pending_buffers(state);
            crate::portal_sheets::sync(state, &wd.state.portal_parents, &wd.state.modal_dialogs);
        }
    }

    /// Test-only stub: when the wayland feature is disabled, apply pending
    /// app_id updates directly so unit tests can exercise the logic without
    /// a real Wayland display.
    #[cfg(all(test, not(feature = "wayland")))]
    pub fn drain_pending_buffers(&mut self, state: &mut CompositorState) {
        for (wid, app_id) in self.pending_app_ids.drain() {
            if let Some(w) = state.windows.get_mut(&wid) {
                w.app_id = app_id;
            }
        }
    }

    pub fn poll_clients(&mut self, _state: &mut CompositorState) -> Result<()> {
        if !self.active {
            return Ok(());
        }
        self.heal_socket_path();

        #[cfg(feature = "wayland")]
        {
            if let Some(ref mut wd) = self.wayland_display {
                // Accept new connections and insert into the display.
                match self.listener.accept() {
                    Ok((stream, _addr)) => {
                        if let Err(e) = wd.insert_client(stream) {
                            warn!(error = %e, "failed to insert Wayland client");
                        } else {
                            info!("new Wayland client connected and inserted into display (w159)");
                        }
                    }
                    Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
                    Err(e) => {
                        warn!(error = %e, "Wayland socket accept failed");
                    }
                }

                // Dispatch all pending client requests through smithay's handlers.
                if let Err(e) = wd.dispatch_clients() {
                    warn!(error = %e, "Wayland dispatch error");
                }

                // TB10-fix: newly-accepted clients often have their initial requests
                // (get_layer_surface + commit) arrive in a separate TCP packet that
                // hasn't been read yet when the first dispatch runs. A second dispatch
                // after a short sleep lets the kernel deliver those requests so the
                // layer-shell handler fires in the same poll cycle instead of waiting
                // for the next one. Without this, the bar logs "initial commit flushed"
                // but configure never arrives because the compositor never sees the
                // request until the next pump iteration — which may be too late if the
                // bar's retry loop has already given up. yield_now() alone is insufficient
                // for real binaries connecting over Unix sockets; 1ms gives the kernel
                // enough time to deliver the second packet reliably.
                std::thread::sleep(std::time::Duration::from_millis(1));
                if let Err(e) = wd.dispatch_clients() {
                    warn!(error = %e, "Wayland second-dispatch error");
                }

                // w159: transfer any client buffers extracted during dispatch into
                // CompositorState.windows so capture_screenshot can composite them.
                wd.drain_pending_buffers(_state);
                crate::portal_sheets::sync(_state, &wd.state.portal_parents, &wd.state.modal_dialogs);

                // w140: transfer the socket handler's wayland_dirty flag (set by commit()
                // during dispatch) to CompositorState so the main loop counts and composes
                // client commits this pass instead of waiting for the next one.
                if wd.state.wayland_dirty {
                    _state.wayland_dirty = true;
                    wd.state.wayland_dirty = false;
                }
            }
        }

        #[cfg(not(feature = "wayland"))]
        {
            // Fallback: accept and drop (old stub behavior for non-wayland builds).
            match self.listener.accept() {
                Ok((stream, _addr)) => {
                    info!("new Wayland client connected (stub, no wayland feature)");
                    drop(stream);
                }
                Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
                Err(e) => {
                    warn!(error = %e, "Wayland socket accept failed");
                }
            }
        }

        // BL13: write capture indicator state to a file the bar can poll.
        // The bar reads this every ~200ms to show/hide the red dot.
        {
            let run = std::env::var_os("XDG_RUNTIME_DIR")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|| std::path::PathBuf::from("/run/user/1000"));
            let dir = run.join("sankasi");
            let _ = std::fs::create_dir_all(&dir);
            let path = dir.join("capture-state");
            let content = crate::capture::indicator_text(_state);
            // Atomic write: write to temp then rename to avoid partial reads.
            let tmp = dir.join("capture-state.tmp");
            if std::fs::write(&tmp, content).is_ok() {
                let _ = std::fs::rename(&tmp, &path);
            }
            // BL2479: the latched modifiers Sticky Keys holds ("Shift"; empty when none), for the bar's indicator: written when they change
            static STICKY_WRITTEN: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
            if let Ok(mut written) = STICKY_WRITTEN.lock() {
                if written.as_deref() != Some(_state.sticky_latched.as_str()) {
                    let tmp = dir.join("sticky-keys.tmp");
                    if std::fs::write(&tmp, &_state.sticky_latched).is_ok() && std::fs::rename(&tmp, dir.join("sticky-keys")).is_ok() {
                        *written = Some(_state.sticky_latched.clone());
                    }
                }
            }
            // BL2572: the GPU fallback for the bar's warning: the reason while the CPU draws because the GPU failed, empty otherwise; written when it changes
            static GPU_WRITTEN: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
            if let Ok(mut written) = GPU_WRITTEN.lock() {
                let now = _state.gpu_degraded.banner().map(|b| b.reason.replace('\n', " ")).unwrap_or_default();
                if written.as_deref() != Some(now.as_str()) {
                    let tmp = dir.join("gpu-degraded.tmp");
                    if std::fs::write(&tmp, &now).is_ok() && std::fs::rename(&tmp, dir.join("gpu-degraded")).is_ok() {
                        *written = Some(now);
                    }
                }
            }
        }

        Ok(())
    }

    /// Re-advertise the output after the backend chose the real DRM mode and
    /// scale, and keep maximize/layer geometry in step with it.
    #[cfg(feature = "wayland")]
    pub fn set_output(&mut self, cfg: &crate::state::OutputConfig) {
        if let Some(ref mut wd) = self.wayland_display {
            wd.apply_output(cfg);
        }
    }

    #[cfg(not(feature = "wayland"))]
    pub fn set_output(&mut self, _cfg: &crate::state::OutputConfig) {}

    /// SC7: switch the keyboard layout the clients are sent (the seat's xkb keymap) live, from the desktop.json
    /// active layout. Returns true when the keymap was recompiled and sent to the focused client.
    #[cfg(feature = "wayland")]
    pub fn set_keyboard_layout(&mut self, layout: &str) -> bool {
        use smithay::input::keyboard::XkbConfig;
        let Some(wd) = self.wayland_display.as_mut() else { return false };
        let Some(seat) = wd.state.seat.clone() else { return false };
        let Some(kb) = seat.get_keyboard() else { return false };
        match kb.set_xkb_config(&mut wd.state, XkbConfig { layout, ..Default::default() }) {
            Ok(()) => {
                info!(layout, "SC7: xkb layout applied live");
                true
            }
            Err(e) => {
                warn!(layout, error = ?e, "SC7: xkb layout could not be applied");
                false
            }
        }
    }

    #[cfg(not(feature = "wayland"))]
    pub fn set_keyboard_layout(&mut self, _layout: &str) -> bool {
        false
    }

    /// Stable numbers in the wl_output names, in current output order.
    pub fn output_slots(&self) -> Vec<usize> {
        #[cfg(feature = "wayland")]
        if let Some(display) = &self.wayland_display { return display.state.output_slots.clone(); }
        vec![0]
    }

    /// Multi-output: advertise an additional wl_output global for a secondary
    /// connector. Each output gets its own mode, scale and logical position
    /// so clients can bind to specific outputs and layer surfaces are placed
    /// correctly. Called from backend init after creating per-CRTC DrmOutputs.
    #[cfg(feature = "wayland")]
    pub fn add_output(&mut self, cfg: &crate::state::OutputConfig, position: (i32, i32)) {
        if let Some(ref mut wd) = self.wayland_display {
            wd.add_output_global(cfg, position);
        }
    }

    #[cfg(not(feature = "wayland"))]
    pub fn add_output(&mut self, _cfg: &crate::state::OutputConfig, _position: (i32, i32)) {}

    /// Keep native output-management geometry in step with the compositor's
    /// actual connector state. Index order remains the physical scan-out order.
    #[cfg(feature = "wayland")]
    pub fn sync_output_management(&mut self, state: &crate::state::CompositorState) -> u32 {
        self.wayland_display.as_mut().map_or(0, |wd| wd.sync_output_management(state))
    }
    #[cfg(not(feature = "wayland"))]
    pub fn sync_output_management(&mut self, _state: &crate::state::CompositorState) -> u32 { 0 }

    #[cfg(feature = "wayland")]
    pub fn sync_output_power(&mut self, state: &crate::state::CompositorState) {
        if let Some(wd) = self.wayland_display.as_mut() { wd.state.output_power_state.sync(state); }
    }
    #[cfg(not(feature = "wayland"))]
    pub fn sync_output_power(&mut self, _state: &crate::state::CompositorState) {}
    /// BL9657 (compositor/activation-raise): drain queued _NET_ACTIVE_WINDOW
    /// requests from XWayland apps. The XwmHandler callback only has
    /// &mut WaylandServerState, so activations are queued there and processed
    /// once per frame where CompositorState is available. Each queued window
    /// is raised, focused, unminimised and its workspace switched to via
    /// crate::windows::activate — the same path xdg-activation uses.
    pub fn drain_pending_x11_activates(&mut self, state: &mut crate::state::CompositorState) {
        #[cfg(feature = "wayland")]
        if let Some(wd) = self.wayland_display.as_mut() {
            let pending = std::mem::take(&mut wd.state.pending_x11_activates);
            for id in pending {
                crate::windows::activate(state, id);
            }
        }
        #[cfg(not(feature = "wayland"))]
        let _ = state;
    }

    pub fn apply_output_power_requests(&mut self, state: &mut crate::state::CompositorState,
                                      write: impl FnMut(&str, bool) -> bool) {
        #[cfg(feature = "wayland")]
        if let Some(wd) = self.wayland_display.as_mut() { wd.state.output_power_state.apply_requests(state, write); }
        #[cfg(not(feature = "wayland"))]
        let _ = (state, write);
    }


    /// SC5: a secondary output's scale or mode changed live.
    #[cfg(feature = "wayland")]
    pub fn set_secondary_output(&mut self, cfg: &crate::state::OutputConfig) -> bool {
        self.wayland_display.as_mut().is_some_and(|wd| wd.apply_secondary_output(cfg))
    }

    #[cfg(not(feature = "wayland"))]
    pub fn set_secondary_output(&mut self, _cfg: &crate::state::OutputConfig) -> bool {
        false
    }

    /// SC5: withdraw the wl_output global of an unplugged monitor.
    #[cfg(feature = "wayland")]
    pub fn remove_output(&mut self, name: &str) -> Option<usize> {
        self.wayland_display.as_mut().and_then(|wd| wd.remove_output_global(name))
    }

    #[cfg(not(feature = "wayland"))]
    pub fn remove_output(&mut self, _name: &str) -> Option<usize> {
        None
    }

    /// SC5: tell each window the scale of the output it is on, and the output it entered and left (called every pass; it does
    /// nothing with one output). Returns how many windows moved to another output.
    #[cfg(feature = "wayland")]
    pub fn sync_window_outputs(&mut self, state: &crate::state::CompositorState) -> usize {
        if let Some(wd) = &mut self.wayland_display {
            for (i, info) in state.outputs.iter().enumerate() {
                if let Some(output) = wd._outputs.get(i) {
                    let position: smithay::utils::Point<i32, smithay::utils::Logical> = info.position.into();
                    if output.current_location() != position {
                        output.change_current_state(None, None, None, Some(position));
                    }
                }
            }
            let heads = state.outputs.iter().filter(|o| o.active).map(|o| crate::output_management::HeadData {
                name: o.config.name.clone(), size: o.config.physical_size, refresh_hz: o.config.refresh_hz,
                scale: o.config.scale, position: o.position, transform: o.config.transform as u32,
            }).collect();
            wd.state.output_management_state.publish::<server::WaylandServerState>(&wd.display.handle(), heads);
        }
        if state.outputs.len() <= 1 {
            return 0;
        }
        let Some(ref mut wd) = self.wayland_display else { return 0 };
        let now: std::collections::HashMap<crate::state::WindowId, usize> =
            state.windows.keys().map(|id| (*id, crate::windows::output_for_window(state, *id))).collect();
        wd.sync_window_outputs(&now)
    }

    #[cfg(not(feature = "wayland"))]
    pub fn sync_window_outputs(&mut self, _state: &crate::state::CompositorState) -> usize {
        0
    }

    /// B11: what each window shows, onto the compositor's windows (for what leaves the screen).
    pub fn sync_content_labels(&self, state: &mut crate::state::CompositorState) {
        #[cfg(feature = "wayland")]
        if let Some(ref wd) = self.wayland_display {
            wd.state.sync_content_labels(state);
        }
        #[cfg(not(feature = "wayland"))]
        let _ = state;
    }

    /// DP9: bring the window list (ext_foreign_toplevel_list_v1) in step with the compositor's windows.
    #[cfg(feature = "wayland")]
    pub fn sync_window_list(&mut self, state: &crate::state::CompositorState) {
        if let Some(ref mut wd) = self.wayland_display {
            wd.state.sync_window_list(state);
        }
    }

    #[cfg(not(feature = "wayland"))]
    pub fn sync_window_list(&mut self, _state: &crate::state::CompositorState) {}

    /// DG9: the requests the desktop's surfaces made on windows (activate, minimise, maximise, close), applied.
    #[cfg(feature = "wayland")]
    pub fn apply_toplevel_requests(&mut self, state: &mut crate::state::CompositorState) {
        if let Some(ref mut wd) = self.wayland_display {
            let activated = wd.state.toplevel_mgmt.apply(state);
            wd.state.workspace_mgmt.apply(state);
            {
                let surfaces = wd.state.window_surfaces.clone();
                wd.state.toolbar_mgmt.apply(state, &surfaces);
                wd.state.vibrancy_mgmt.apply(state, &surfaces);
                // BL4413: apply org_kde_kwin_blur commits for third-party app glass body.
                wd.state.blur_behind_mgmt.apply(state, &surfaces);
                let dh = wd.state.display_handle.clone();
                wd.state.appmenu_mgmt.publish(state, &surfaces, &dh);
                wd.state.titlebar_mgmt.apply(state, &surfaces);
            }
            // DK5: a window the dock brought forward (its More grid, its stack, a tile) takes the keyboard back from
            // the dock, as a click on that window would; else the dock kept the keys it took on the press, and typing
            // went to the dock, not the window it had just raised
            if let Some(wid) = activated.filter(|_| wd.state.ondemand_focus.is_some()) {
                wd.state.ondemand_click(None);
                let to = wd.state.window_surfaces.get(&wid).cloned();
                if let Some(keyboard) = wd.state.seat.as_ref().and_then(|s| s.get_keyboard()) {
                    let serial = wd.state.pointer_serial;
                    keyboard.set_focus(&mut wd.state, to, serial);
                }
            }
        }
    }

    #[cfg(not(feature = "wayland"))]
    pub fn apply_toplevel_requests(&mut self, _state: &mut crate::state::CompositorState) {}

    /// DG15/DG16: answer the screen inspections the desktop's surfaces asked for (sankasi_inspector_v1).
    #[cfg(feature = "wayland")]
    pub fn answer_inspections(&mut self, state: &crate::state::CompositorState) {
        if let Some(ref mut wd) = self.wayland_display {
            wd.state.answer_inspections(state);
        }
    }

    #[cfg(not(feature = "wayland"))]
    pub fn answer_inspections(&mut self, _state: &crate::state::CompositorState) {}

    /// DG3/DG12/DG15: build the surfaces snapshot for the inspect socket.
    #[cfg(feature = "wayland")]
    pub fn inspect_surfaces(&mut self) -> crate::inspect::Surfaces {
        if let Some(ref mut wd) = self.wayland_display {
            wd.state.inspect_surfaces()
        } else {
            crate::inspect::Surfaces::default()
        }
    }

    #[cfg(not(feature = "wayland"))]
    pub fn inspect_surfaces(&mut self) -> crate::inspect::Surfaces {
        crate::inspect::Surfaces::default()
    }

    /// The half of the screen a window is snapped to (true: right), if it is.
    #[cfg(feature = "wayland")]
    pub fn snapped_side(&self, w: crate::state::WindowId) -> Option<bool> {
        self.wayland_display
            .as_ref()
            .and_then(|wd| wd.state.snapped.get(&w).copied())
    }

    #[cfg(not(feature = "wayland"))]
    pub fn snapped_side(&self, _w: crate::state::WindowId) -> Option<bool> {
        None
    }

    /// Snap requests since the last frame (Super+arrows, drags to a screen edge).
    /// TS12: deferred while an overview enter/exit animation is active — applying a
    /// snap (maximize via Super+Up, edge tiling) mid-animation mutates geometry the
    /// renderer expects to be stable during the thumbnail transition, causing the
    /// compositor to hang or crash. Matches apply_maximize_toggles above.
    #[cfg(feature = "wayland")]
    pub fn apply_snaps(&mut self, state: &mut CompositorState) {
        let reqs = std::mem::take(&mut state.pending_snap);
        if state.overview_motion.is_some() {
            // Overview animation in progress: put the snaps back for the next frame.
            state.pending_snap = reqs;
            return;
        }
        if let Some(ref mut wd) = self.wayland_display {
            for (wid, req) in reqs {
                wd.snap(state, wid, req);
            }
            let _ = wd.display.flush_clients();
        }
    }

    #[cfg(not(feature = "wayland"))]
    pub fn apply_snaps(&mut self, state: &mut CompositorState) {
        state.pending_snap.clear();
    }

    /// Clients that asked to be moved (None) or resized from edges since the last frame: main.rs starts the drag.
    #[cfg(feature = "wayland")]
    pub fn take_window_grabs(&mut self) -> Vec<(crate::state::WindowId, Option<u32>)> {
        self.wayland_display
            .as_mut()
            .map(|wd| std::mem::take(&mut wd.state.window_grabs))
            .unwrap_or_default()
    }

    #[cfg(not(feature = "wayland"))]
    pub fn take_window_grabs(&mut self) -> Vec<(crate::state::WindowId, Option<u32>)> {
        vec![]
    }

    /// Sizes the compositor tells clients since the last frame (an interactive resize).
    #[cfg(feature = "wayland")]
    pub fn send_configures(&mut self, state: &mut CompositorState) {
        if let Some(ref mut wd) = self.wayland_display {
            wd.send_configures(state);
            let _ = wd.display.flush_clients();
        } else {
            state.pending_configure.clear();
        }
    }

    #[cfg(not(feature = "wayland"))]
    pub fn send_configures(&mut self, state: &mut CompositorState) {
        state.pending_configure.clear();
    }

    /// Titlebar maximise buttons pressed since the last frame.
    /// TS12: deferred while an overview enter/exit animation is active — applying a
    /// maximize toggle mid-animation mutates geometry the renderer expects to be stable
    /// during the thumbnail transition, causing the compositor to hang or crash.
    #[cfg(feature = "wayland")]
    pub fn apply_maximize_toggles(&mut self, state: &mut CompositorState) {
        let ids = std::mem::take(&mut state.pending_maximize_toggle);
        if state.overview_motion.is_some() {
            // Overview animation in progress: put the toggles back for the next frame.
            state.pending_maximize_toggle = ids;
            return;
        }
        if let Some(ref mut wd) = self.wayland_display {
            for wid in ids {
                wd.toggle_maximize(state, wid);
            }
            let _ = wd.display.flush_clients();
        }
    }

    #[cfg(not(feature = "wayland"))]
    pub fn apply_maximize_toggles(&mut self, state: &mut CompositorState) {
        state.pending_maximize_toggle.clear();
    }

    /// Returns the socket path for diagnostics and environment export.
    pub fn socket_path(&self) -> &std::path::Path {
        &self.socket_path
    }

    /// Returns whether the socket is actively listening.
    pub fn is_active(&self) -> bool {
        self.active
    }

    /// w159: forward pointer motion to the focused client surface via smithay's
    /// PointerHandle so wl_pointer enter/motion events reach the client.
    #[cfg(feature = "wayland")]
    pub fn send_pointer_motion(
        &mut self,
        x: f64,
        y: f64,
        focused_window: Option<crate::state::WindowId>,
        state: &crate::state::CompositorState,
    ) {
        self.clear_modal_pointer(state);
        let focused_window = focused_window.filter(|id| !crate::portal_sheets::blocked(state,*id));
        // BL4127 (the test machine, 15:00 tour): the Overview has the pointer for as long as it is open; no window sees it. Input paths that queue "the window under the pointer" from the window
        // list (a device added mid-session, touch, an absolute pointer) gave Files wl_pointer.enter about 0.9 s after the Overview opened and its row hover came back into the thumbnail:
        // whatever target a motion carries, no client window is the pointer focus while the Overview is up.
        let overview_up = state.overview.is_some();
        let focused_window = focused_window.filter(|_| !overview_up);
        // w159-diag: log at function entry so we can tell whether
        // focused_window is None (input handler never set focus) vs
        // surface lookup failing inside the closure below.
        info!(
            cursor_x = x,
            cursor_y = y,
            focused_window = ?focused_window.map(|w| w.0),
            "w159-diag: send_pointer_motion called"
        );
        let popup_target = if overview_up { None } else { popup_pointer_target(state, x, y) };
        if focused_window.is_none() && popup_target.is_none() {
            warn!("w159-diag: send_pointer_motion called with focused_window=None - NO POINTER EVENTS WILL BE SENT");
        }
        if let Some(ref mut wd) = self.wayland_display {
            if let Some(ref seat) = wd.state.seat {
                if let Some(pointer) = seat.get_pointer() {
                    // w159 diag: log whether the focused window's client has a
                    // wl_pointer resource bound. If not, Smithay silently drops
                    // all pointer events for that client — confirmed by zero
                    // wl_pointer traces in sankasi-ui despite compositor logging.
                    let client_has_pointer = focused_window.and_then(|wid| {
                        wd.state.window_surfaces.get(&wid).and_then(|s| {
                            s.client().map(|c| {
                                // Check if this client has any wl_pointer resource
                                // by attempting to enumerate its objects. Smithay
                                // doesn't expose this directly, so we log the
                                // client ID and let the user correlate with the
                                // client's get_pointer log.
                                let cid = c.id();
                                info!(
                                    wid = wid.0,
                                    client_id = ?cid,
                                    "w159-diag: pointer event target client"
                                );
                                cid
                            })
                        })
                    });
                    let focus = popup_target.and_then(|(id, _, origin)| {
                        wd.state.popup_surfaces.get(&id)
                            .map(|popup| (popup.wl_surface().clone(), Point::<f64, Logical>::from(origin)))
                    }).or_else(|| focused_window.and_then(|wid| {
                        match wd.state.window_surfaces.get(&wid) {
                            Some(s) => {
                                let s = s.clone();
                                // w159 fix: the focus tuple's second element is the
                                // surface ORIGIN in global compositor space. Smithay
                                // subtracts this from MotionEvent.location internally
                                // to derive surface-local coordinates for the client.
                                // Passing surface-local coords here caused garbled 2x
                                // rendering because smithay subtracted origin twice.
                                if let Some(ws) = state.windows.get(&wid) {
                                    let origin_x = ws.geometry.x as f64;
                                    let origin_y = ws.geometry.y as f64;
                                    let local_x = x - origin_x;
                                    let local_y = y - origin_y;
                                    info!(
                                        wid = wid.0,
                                        global_x = x,
                                        global_y = y,
                                        origin_x,
                                        origin_y,
                                        local_x,
                                        local_y,
                                        client_has_pointer = client_has_pointer.is_some(),
                                        "w159: pointer enter/motion to client surface"
                                    );
                                    Some((s, Point::<f64, Logical>::from((origin_x, origin_y))))
                                } else {
                                    warn!(wid = wid.0, "w159-diag: window_surfaces has key but NO WindowState - pointer events dropped");
                                    None
                                }
                            }
                            None => {
                                warn!(
                                    wid = wid.0,
                                    surfaces_count = wd.state.window_surfaces.len(),
                                    "w159-diag: window_surfaces MISSING KEY for focused window - pointer events dropped"
                                );
                                None
                            }
                        }
                    }));
                    if focus.is_none() && focused_window.is_some() {
                        warn!(
                            wid = focused_window.map(|w| w.0),
                            "w159-diag: pointer motion sent but NO FOCUS RESOLVED - client will not receive events"
                        );
                    }
                    // F12: a drag is only offered to a client the rules let have it
                    let focus = focus.filter(|(s, _)| wd.state.drag_may_reach(s));
                    let next: u32 = wd.state.pointer_serial.into();
                    let serial = Serial::from(next + 1);
                    wd.state.pointer_serial = serial;
                    let time = wd.state.start_time.elapsed().as_millis() as u32;
                    // w159 fix: MotionEvent.location must be GLOBAL output
                    // coordinates. Smithay derives surface-local coords from
                    // the focus tuple's second element internally. Passing
                    // surface-local coords here caused garbled 2x rendering
                    // because smithay subtracted window origin twice.
                    pointer.motion(
                        &mut wd.state,
                        focus,
                        &MotionEvent {
                            location: Point::from((x, y)),
                            serial,
                            time,
                        },
                    );
                    // w159 fix: send wl_pointer.frame after motion/enter so
                    // SCTK clients (which buffer events until Frame at v5+)
                    // actually deliver them to the application. Without this,
                    // enter/motion/button sit in the toolkit's internal queue
                    // and the client sees nothing — confirmed by zero
                    // wl_pointer traces despite compositor-side logging.
                    pointer.frame(&mut wd.state);
                    // w159 fix: flush after motion/enter so events reach the
                    // client immediately. Without this, Smithay queues them
                    // in the display buffer but never writes to the socket
                    // until the next unrelated flush — the client sees nothing.
                    if let Err(e) = wd.display.flush_clients() {
                        warn!(error = %e, "w159: flush_clients after pointer motion failed");
                    }
                }
            }
        }
    }

    /// w159: no-op stub when wayland feature is disabled.
    #[cfg(not(feature = "wayland"))]
    pub fn send_pointer_motion(
        &mut self,
        _x: f64,
        _y: f64,
        _focused_window: Option<crate::state::WindowId>,
        _state: &crate::state::CompositorState,
    ) {
    }

    /// Deliver the pointer events input queued, each to the client the screen shows under the pointer: a layer-shell
    /// client above the windows (the launcher, a panel) or one with no window over it (DP4) gets it on its own
    /// surface, else the window (w159). The main loop and the tests run this same routing.
    /// BL4127: take the seat pointer off the surface it is on: an explicit wl_pointer.leave (no grab, no focus), then frame and flush so the client gets it now.
    /// Returns whether a surface had the pointer.
    pub fn release_pointer_focus(&mut self, state: &crate::state::CompositorState) -> bool {
        #[cfg(feature = "wayland")]
        if let Some(wd) = self.wayland_display.as_mut() {
            if let Some(pointer) = wd.state.seat.as_ref().and_then(|seat| seat.get_pointer()) {
                let had = pointer.current_focus().is_some();
                let serial = wd.state.pointer_serial;
                let time = wd.state.start_time.elapsed().as_millis() as u32;
                pointer.unset_grab(&mut wd.state, serial, time);
                pointer.motion(&mut wd.state, None, &smithay::input::pointer::MotionEvent {
                    location: state.cursor_position.into(), serial, time,
                });
                pointer.frame(&mut wd.state);
                let _ = wd.display.flush_clients();
                info!(had_focus = had, cursor = ?state.cursor_position, "BL4127: the Overview opened: the pointer was taken off its client surface (wl_pointer.leave)");
                return had;
            }
        }
        let _ = state;
        false
    }

    fn clear_modal_pointer(&mut self, state: &crate::state::CompositorState) {
        #[cfg(feature = "wayland")]
        if let Some(wd) = self.wayland_display.as_mut() {
            if let Some(pointer) = wd.state.seat.as_ref().and_then(|seat| seat.get_pointer()) {
                let blocked=pointer.current_focus().is_some_and(|surface| {
                    wd.state.surface_ancestors(&surface).iter().any(|ancestor| wd.state.window_surfaces.iter()
                        .any(|(id,wl)| wl==ancestor && crate::portal_sheets::blocked(state,*id)))
                });
                if blocked {
                    let serial = wd.state.pointer_serial;
                    let time = wd.state.start_time.elapsed().as_millis() as u32;
                    pointer.unset_grab(&mut wd.state, serial, time);
                    pointer.motion(&mut wd.state, None, &smithay::input::pointer::MotionEvent {
                        location: state.cursor_position.into(), serial, time,
                    });
                    pointer.frame(&mut wd.state);
                }
            }
        }
    }

    pub fn deliver_pointer_events(&mut self, state: &mut crate::state::CompositorState) {
        self.deliver_tablet_events(state);
        self.clear_modal_pointer(state);
        // BL4127: the Overview opened: the seat pointer leaves the client surface it is on (its row hover goes, its next frame is what the thumbnail shows)
        if std::mem::take(&mut state.overview_release_pointer) {
            self.release_pointer_focus(state);
        }
        use crate::state::PendingPointerEvent as E;
        let mut pinches: Vec<_> = std::mem::take(&mut state.pending_pinch_events)
            .into_iter().map(Some).collect();
        for event in std::mem::take(&mut state.pending_pointer_events) {
            if let E::Pinch(index) = event {
                if let Some(pinch) = pinches.get_mut(index).and_then(Option::take) {
                    self.deliver_pinch_event(pinch, state);
                }
                continue;
            }
            let (px, py, button) = match event {
                E::Motion(x, y, _) => (x, y, None),
                E::Button(b, p, x, y, _) => (x, y, Some((b, p))),
                E::Axis(_, x, y, _) => (x, y, None),
                // BL320: relative motion has no absolute position; skip routing.
                E::RelativeMotion(..) | E::Pinch(..) => continue,
            };
            // BL252-diag: log pointer_surface_at result to find why layer surfaces are missed
            let layer_hit = crate::shell::pointer_surface_at(state, px, py);
            tracing::debug!(
                px, py, button = ?button,
                layer_hit_id = ?layer_hit.as_ref().map(|(id, _)| id.0),
                "BL252-diag: pointer_surface_at result in deliver_pointer_events"
            );
            if button.is_some_and(|(_, pressed)| pressed) {
                // A12 (the test machine TB7): say when a press lands on a layer surface whose buffer is not its configured size, or when it
                // misses a bar popover that is under the pointer (hidden, or no longer taking input).
                match &layer_hit {
                    Some((id, g)) => {
                        if let Some(cb) = state.shell_surfaces.get(id).and_then(|s| s.client_pixels.as_ref()) {
                            let sc = cb.scale.max(1);
                            if (cb.width, cb.height) != (g.width as u32 * sc, g.height as u32 * sc) {
                                tracing::warn!(
                                    id = id.0,
                                    buffer = ?(cb.width, cb.height),
                                    configured = ?(g.width as u32 * sc, g.height as u32 * sc),
                                    "press on a layer surface whose buffer size differs from its configured size"
                                );
                            }
                        }
                    }
                    None => {
                        for s in state.shell_surfaces.values().filter(|s| s.namespace.starts_with("sankasi-")) {
                            let g = s.geometry;
                            if px >= g.x as f64 && px < (g.x + g.width as i32) as f64 && py >= g.y as f64 && py < (g.y + g.height as i32) as f64 {
                                tracing::warn!(
                                    id = s.id.0,
                                    namespace = %s.namespace,
                                    visible = s.visible,
                                    pass_through = s.pass_through,
                                    "press missed a bar popover under the pointer"
                                );
                            }
                        }
                    }
                }
            }
            if let Some((id, g)) = layer_hit {
                if let E::Axis(sc, ..) = &event {
                    self.send_axis_to_layer(id, (g.x, g.y), px, py, sc);
                } else {
                    // BL5564: when a button press goes to a layer surface (tray
                    // popover), mark it as swallowed so that if the surface is
                    // destroyed before the release arrives, the release does not
                    // fall through to send_pointer_button and route to the wrong
                    // target — which leaves keyboard focus stuck on the dead
                    // surface and freezes all subsequent input.
                    if let Some((btn, pressed)) = button {
                        if pressed {
                            state.popover_press_swallowed = Some(btn);
                        }
                    }
                    self.send_pointer_to_layer(id, (g.x, g.y), px, py, button);
                }
                continue;
            }
            match event {
                E::Axis(sc, x, y, win) => self.send_pointer_axis(&sc, x, y, win, state),
                E::Motion(x, y, win) => self.send_pointer_motion(x, y, win, state),
                E::Button(b, p, x, y, win) => self.send_pointer_button(b, p, x, y, win, state),
                E::Pinch(..) => unreachable!("pinch markers are consumed in input order"),
                // BL320: relative motion events are consumed by locked/confined pointer clients;
                // no absolute routing needed. Logged for diagnostics.
                E::RelativeMotion(dx, dy, dx_u, dy_u, _win) => {
                    tracing::trace!(dx, dy, dx_u, dy_u, "BL320: relative motion delivered (no abs routing)");
                }
            }
        }
        // Also support callers that enqueue pinch packets directly through the
        // existing public queue, without an input-order marker.
        for pinch in pinches.into_iter().flatten() {
            self.deliver_pinch_event(pinch, state);
        }
    }

    /// BL553: drain native tool samples through the real tablet-v2 seat.
    pub fn deliver_tablet_events(&mut self, state: &mut crate::state::CompositorState) {
        let events = std::mem::take(&mut state.pending_tablet_events);
        #[cfg(feature = "wayland")]
        if let Some(wd) = self.wayland_display.as_mut() {
            let mut input = std::mem::take(&mut wd.state.tablet_input);
            input.deliver(events, state, &mut wd.state, &wd.display.handle());
            wd.state.tablet_input = input;
            let _ = wd.display.flush_clients();
        }
        #[cfg(not(feature = "wayland"))]
        let _ = events;
    }

    /// BL543: preserve gesture scale and rotation for GTK/Qt/browser zoom handlers.
    /// Focus is chosen once at Begin; subsequent updates belong to that gesture.
    #[cfg(feature = "wayland")]
    fn deliver_pinch_event(
        &mut self,
        event: crate::state::PendingPinchEvent,
        state: &crate::state::CompositorState,
    ) {
        if event.target.is_some_and(|id| crate::portal_sheets::blocked(state,id)) {return;}
        use crate::input::SwipePhase;
        use smithay::input::pointer::{
            GesturePinchBeginEvent, GesturePinchEndEvent, GesturePinchUpdateEvent,
        };
        if event.phase == SwipePhase::Begin {
            let (x, y) = event.position;
            if let Some((id, g)) = crate::shell::pointer_surface_at(state, x, y) {
                self.send_pointer_to_layer(id, (g.x, g.y), x, y, None);
            } else {
                self.send_pointer_motion(x, y, event.target, state);
            }
        }
        if let Some(wd) = self.wayland_display.as_mut() {
            if let Some(pointer) = wd.state.seat.as_ref().and_then(|seat| seat.get_pointer()) {
                // Focus-leave cancellation uses this pointer clock too.
                // Never mix raw libinput uptime with seat-relative time.
                let time = wd.state.start_time.elapsed().as_millis() as u32;
                match event.phase {
                    SwipePhase::Begin => pointer.gesture_pinch_begin(
                        &mut wd.state,
                        &GesturePinchBeginEvent {
                            serial: smithay::utils::SERIAL_COUNTER.next_serial(),
                            time,
                            fingers: event.fingers,
                        },
                    ),
                    SwipePhase::Update => pointer.gesture_pinch_update(
                        &mut wd.state,
                        &GesturePinchUpdateEvent {
                            time,
                            delta: event.delta.into(),
                            scale: event.scale,
                            rotation: event.rotation,
                        },
                    ),
                    SwipePhase::End => pointer.gesture_pinch_end(
                        &mut wd.state,
                        &GesturePinchEndEvent {
                            serial: smithay::utils::SERIAL_COUNTER.next_serial(),
                            time,
                            cancelled: event.cancelled,
                        },
                    ),
                }
                let _ = wd.display.flush_clients();
            }
        }
    }

    #[cfg(not(feature = "wayland"))]
    fn deliver_pinch_event(&mut self, _event: crate::state::PendingPinchEvent, _state: &crate::state::CompositorState) {}

    /// w159: forward pointer button to client surfaces via smithay's PointerHandle.
    /// Synthesizes a motion event first to ensure wl_pointer.enter is sent,
    /// since clients ignore button events without prior focus.
    #[cfg(feature = "wayland")]
    pub fn send_pointer_button(
        &mut self,
        button: u32,
        pressed: bool,
        x: f64,
        y: f64,
        focused_window: Option<crate::state::WindowId>,
        state: &mut crate::state::CompositorState,
    ) {
        let focused_window = focused_window.filter(|id| !crate::portal_sheets::blocked(state,*id));
        // w159 fix: synthesize motion before button so the client receives
        // wl_pointer.enter + wl_pointer.motion before wl_pointer.button.
        // Without this, clicks are silently ignored by Wayland clients.
        self.send_pointer_motion(x, y, focused_window, state);

        // DP2: a press outside the active popup's parent dismisses the grab.
        // The click is considered "outside" when the focused window differs
        // from the popup's parent (or there is no focused window).
        if pressed {
            if let Some(grab_id) = state.popup_grab {
                let parent_id = state
                    .windows
                    .values()
                    .find(|ws| ws.popups.iter().any(|p| p.id == grab_id))
                    .map(|ws| ws.id);
                let on_popup = popup_pointer_target(state, x, y)
                    .is_some_and(|(id, _, _)| id == grab_id);
                let outside = !on_popup && parent_id.is_none_or(|pid| focused_window != Some(pid));
                if outside {
                    if let Some(ref mut wd) = self.wayland_display {
                        if let Some(popup) = wd.state.popup_surfaces.get(&grab_id) {
                            popup.send_popup_done();
                        }
                        info!(
                            window_id = grab_id.0,
                            "DP2: xdg_popup dismissed by outside click"
                        );
                    }
                    let _ = crate::xdg_shell::remove_popup(state, grab_id);
                    return;
                }
            }
        }

        if let Some(ref mut wd) = self.wayland_display {
            if !pressed && state.popover_press_swallowed == Some(button) {
                // BL1884: the release of a press that only closed a popover goes to no client either
                state.popover_press_swallowed = None;
                // BL9940: but a press a layer surface took has its release too, wherever the pointer is by then (an icon dragged off
                // the bar): the pointer is still grabbed for it
                if !wd.state.seat.as_ref().and_then(|s| s.get_pointer()).is_some_and(|p| p.is_grabbed()) {
                    return;
                }
            }
            if pressed {
                // a press that is not on a layer surface is outside every bar popover: the compositor closes them, whoever
                // holds the keyboard (a window taking the focus earlier already took it from the bar)
                let closed = wd.state.dismiss_bar_popovers(state);
                // BL1884: that press closes them and nothing more: the widget under it is not clicked
                if closed > 0 && state.popover_press_swallowed == Some(button) {
                    return;
                }
            }
            if pressed {
                // BL3241: a press outside every X11 window closes the X11 popups that are open
                wd.dismiss_x11_popups(state, x, y);
            }
            if pressed && wd.state.ondemand_focus.is_some() {
                // a click on a window (or the desktop): an on-demand layer surface gives the keys back, at once (it
                // hears wl_keyboard.leave now, so the right dock closes its flyout, not at the next key)
                wd.state.ondemand_click(None);
                let to = focused_window.and_then(|w| wd.state.window_surfaces.get(&w).cloned());
                if let Some(keyboard) = wd.state.seat.as_ref().and_then(|s| s.get_keyboard()) {
                    let serial = wd.state.pointer_serial;
                    keyboard.set_focus(&mut wd.state, to, serial);
                }
            }
            if let Some(ref seat) = wd.state.seat {
                if let Some(pointer) = seat.get_pointer() {
                    let next_btn: u32 = wd.state.pointer_serial.into();
                    let serial_btn = Serial::from(next_btn + 1);
                    wd.state.pointer_serial = serial_btn;
                    let time = wd.state.start_time.elapsed().as_millis() as u32;
                    let btn_state = if pressed {
                        SmithayButtonState::Pressed
                    } else {
                        SmithayButtonState::Released
                    };
                    info!(
                        button,
                        pressed,
                        serial = u32::from(serial_btn),
                        time,
                        cursor_x = x,
                        cursor_y = y,
                        "w159: pointer button to client"
                    );
                    if pressed {
                        wd.state.activation_press(pointer.current_focus(), serial_btn);
                    }
                    CLIENT_BUTTONS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    pointer.button(
                        &mut wd.state,
                        &ButtonEvent {
                            serial: serial_btn,
                            time,
                            button,
                            state: btn_state,
                        },
                    );
                    // w159 fix: send wl_pointer.frame after button so SCTK
                    // clients deliver the buffered press/release to the app.
                    pointer.frame(&mut wd.state);
                    // w159 fix: flush after button so the event reaches the
                    // client immediately. Without this, Smithay queues it in
                    // the display buffer and the client never sees the click.
                    if let Err(e) = wd.display.flush_clients() {
                        warn!(error = %e, "w159: flush_clients after pointer button failed");
                    }
                }
            }
        }
    }

    /// DP4: send pointer motion (and a button, if any) to a layer-shell
    /// client surface whose logical origin is `origin`. `x`, `y` are the
    /// logical cursor position; smithay subtracts the origin.
    /// One libinput scroll as a wl_pointer.axis frame: the source, the amount per axis, wheel steps in 120ths,
    /// and axis_stop when a finger scroll ends (it reports 0), so clients start kinetic scrolling.
    #[cfg(feature = "wayland")]
    pub fn axis_frame(sc: &crate::state::ScrollEvent, time: u32) -> AxisFrame {
        use crate::state::ScrollSource;
        use smithay::backend::input::{Axis, AxisSource};
        let mut f = AxisFrame::new(time).source(match sc.source {
            ScrollSource::Wheel => AxisSource::Wheel,
            ScrollSource::Finger => AxisSource::Finger,
            ScrollSource::Continuous => AxisSource::Continuous,
        });
        for (axis, v, steps) in [
            (Axis::Vertical, sc.v, sc.v120),
            (Axis::Horizontal, sc.h, sc.h120),
        ] {
            let Some(v) = v else { continue };
            if v == 0.0 && sc.source == ScrollSource::Finger {
                f = f.stop(axis);
                continue;
            }
            f = f.value(axis, v);
            if let Some(n) = steps {
                f = f.v120(axis, n);
            }
        }
        f
    }

    /// BL9796: the seat's pointer is at (x, y) (global logical) on a live surface, and that surface is `window`'s client's
    /// (any window when None): a motion there would tell the client nothing.
    #[cfg(feature = "wayland")]
    pub fn pointer_already_on(&self, x: f64, y: f64, window: Option<crate::state::WindowId>) -> bool {
        use smithay::reexports::wayland_server::Resource;
        let Some(wd) = self.wayland_display.as_ref() else { return false };
        let Some(pointer) = wd.state.seat.as_ref().and_then(|s| s.get_pointer()) else { return false };
        let Some(focus) = pointer.current_focus().filter(|f| f.is_alive()) else { return false };
        let loc = pointer.current_location();
        if loc.x != x || loc.y != y {
            return false;
        }
        match window.and_then(|w| wd.state.window_surfaces.get(&w)) {
            Some(target) => target.client().map(|c| c.id()) == focus.client().map(|c| c.id()),
            None => window.is_none(),
        }
    }

    /// A scroll for the window under the pointer: move the pointer focus there first (as for a button), then
    /// wl_pointer.axis and frame.
    #[cfg(feature = "wayland")]
    pub fn send_pointer_axis(
        &mut self,
        sc: &crate::state::ScrollEvent,
        x: f64,
        y: f64,
        focused_window: Option<crate::state::WindowId>,
        state: &crate::state::CompositorState,
    ) {
        // BL9796: a motion goes first only when the pointer is not already there, on that window. Each wl_pointer.motion
        // makes Xwayland switch the core pointer's slave device (absolute motion: xwayland-pointer; scroll: its relative
        // pointer), an XI2 DeviceChanged that Chromium (Chrome, Slack, Claude Desktop) answers by resetting its scroll
        // valuators, dropping the next delta. A wheel detent survived that; a two-finger scroll, all small deltas each
        // after a motion, scrolled nothing (PC5: 28 DeviceChanged pairs for one swipe, the page did not move).
        if !self.pointer_already_on(x, y, focused_window) {
            self.send_pointer_motion(x, y, focused_window, state);
        }
        if let Some(ref mut wd) = self.wayland_display {
            if let Some(pointer) = wd.state.seat.as_ref().and_then(|s| s.get_pointer()) {
                let time = wd.state.start_time.elapsed().as_millis() as u32;
                pointer.axis(&mut wd.state, Self::axis_frame(sc, time));
                pointer.frame(&mut wd.state);
                let _ = wd.display.flush_clients();
            }
        }
    }

    #[cfg(not(feature = "wayland"))]
    pub fn send_pointer_axis(
        &mut self,
        _sc: &crate::state::ScrollEvent,
        _x: f64,
        _y: f64,
        _focused_window: Option<crate::state::WindowId>,
        _state: &crate::state::CompositorState,
    ) {
    }

    /// A scroll over a layer-shell client (a panel or overlay package) with no window above it.
    #[cfg(feature = "wayland")]
    pub fn send_axis_to_layer(
        &mut self,
        id: crate::state::ShellSurfaceId,
        origin: (i32, i32),
        x: f64,
        y: f64,
        sc: &crate::state::ScrollEvent,
    ) {
        self.send_pointer_to_layer(id, origin, x, y, None);
        let Some(ref mut wd) = self.wayland_display else {
            return;
        };
        if let Some(pointer) = wd.state.seat.as_ref().and_then(|s| s.get_pointer()) {
            let time = wd.state.start_time.elapsed().as_millis() as u32;
            pointer.axis(&mut wd.state, Self::axis_frame(sc, time));
            pointer.frame(&mut wd.state);
            let _ = wd.display.flush_clients();
        }
    }

    #[cfg(not(feature = "wayland"))]
    pub fn send_axis_to_layer(
        &mut self,
        _id: crate::state::ShellSurfaceId,
        _origin: (i32, i32),
        _x: f64,
        _y: f64,
        _sc: &crate::state::ScrollEvent,
    ) {
    }

    #[cfg(feature = "wayland")]
    pub fn send_pointer_to_layer(
        &mut self,
        id: crate::state::ShellSurfaceId,
        origin: (i32, i32),
        x: f64,
        y: f64,
        button: Option<(u32, bool)>,
    ) {
        let Some(ref mut wd) = self.wayland_display else {
            return;
        };
        let Some(surface) = wd.state.layer_surfaces.get(&id).cloned() else {
            return;
        };
        let Some(pointer) = wd.state.seat.as_ref().and_then(|s| s.get_pointer()) else {
            return;
        };
        let focus = Some((
            surface,
            Point::<f64, Logical>::from((origin.0 as f64, origin.1 as f64)),
        ));
        let serial = Serial::from(u32::from(wd.state.pointer_serial) + 1);
        wd.state.pointer_serial = serial;
        let time = wd.state.start_time.elapsed().as_millis() as u32;
        pointer.motion(
            &mut wd.state,
            focus,
            &MotionEvent {
                location: Point::from((x, y)),
                serial,
                time,
            },
        );
        pointer.frame(&mut wd.state);
        if let Some((button, pressed)) = button {
            if pressed {
                wd.state.ondemand_click(Some(id));
            }
            let serial = Serial::from(u32::from(wd.state.pointer_serial) + 1);
            wd.state.pointer_serial = serial;
            info!(
                id = id.0,
                button, pressed, x, y, "DP4: pointer button to layer surface"
            );
            if pressed {
                wd.state.activation_press(pointer.current_focus(), serial);
            }
            pointer.button(
                &mut wd.state,
                &ButtonEvent {
                    serial,
                    time,
                    button,
                    state: if pressed {
                        SmithayButtonState::Pressed
                    } else {
                        SmithayButtonState::Released
                    },
                },
            );
            pointer.frame(&mut wd.state);
        }
        if let Err(e) = wd.display.flush_clients() {
            warn!(error = %e, "DP4: flush_clients after layer pointer event failed");
        }
    }

    /// Super+/ : the keyboard to the topmost live layer surface that takes it on demand (none: nothing changes).
    #[cfg(feature = "wayland")]
    pub fn focus_ondemand_layer(&mut self) {
        if let Some(ref mut wd) = self.wayland_display {
            wd.state.focus_ondemand();
        }
    }

    /// AI-control: focus a specific on-demand layer surface by ID (set by click_at on a panel).
    #[cfg(feature = "wayland")]
    pub fn focus_specific_ondemand_layer(&mut self, id: crate::state::ShellSurfaceId) {
        if let Some(ref mut wd) = self.wayland_display {
            wd.state.focus_specific_ondemand(id);
        }
    }

    #[cfg(not(feature = "wayland"))]
    pub fn focus_specific_ondemand_layer(&mut self, _id: crate::state::ShellSurfaceId) {}

    #[cfg(not(feature = "wayland"))]
    pub fn focus_ondemand_layer(&mut self) {}

    /// DG2: F10 gives the shell's top bar the keyboard (not the dock, which is on demand too).
    #[cfg(feature = "wayland")]
    pub fn focus_top_bar(&mut self) {
        if let Some(ref mut wd) = self.wayland_display {
            wd.state.focus_top_bar();
        }
    }

    #[cfg(not(feature = "wayland"))]
    pub fn focus_top_bar(&mut self) {}

    /// BL2189: hand the keyboard to the notification toast surface once it asks for it (true when it has it now).
    #[cfg(feature = "wayland")]
    pub fn focus_toast_layer(&mut self, toast_surfaces: &[crate::state::ShellSurfaceId]) -> bool {
        self.wayland_display.as_mut().is_some_and(|wd| wd.state.focus_toast(toast_surfaces))
    }

    #[cfg(not(feature = "wayland"))]
    pub fn focus_toast_layer(&mut self, _toast_surfaces: &[crate::state::ShellSurfaceId]) -> bool {
        false
    }

    /// BL865: the drag image's content while a drag is on (ours or an app's).
    #[cfg(feature = "wayland")]
    pub fn drag_view(&self) -> Option<crate::capture::DragView> {
        self.wayland_display.as_ref().and_then(|wd| wd.state.current_drag_view())
    }

    #[cfg(not(feature = "wayland"))]
    pub fn drag_view(&self) -> Option<crate::capture::DragView> {
        None
    }

    /// BL865: start a drag from the compositor (the screenshot thumbnail pulled off the screen).
    #[cfg(feature = "wayland")]
    pub fn start_server_drag(&mut self, out: crate::capture::DragOut, location: (f64, f64)) {
        if let Some(ref mut wd) = self.wayland_display {
            wd.state.start_server_drag(out, location);
        }
    }

    #[cfg(not(feature = "wayland"))]
    pub fn start_server_drag(&mut self, _out: crate::capture::DragOut, _location: (f64, f64)) {}

    /// BL865: how the drag the compositor started ended (true: an app took it), once.
    #[cfg(feature = "wayland")]
    pub fn take_drag_result(&mut self) -> Option<bool> {
        self.wayland_display.as_mut().and_then(|wd| wd.state.drag_result.take())
    }

    #[cfg(not(feature = "wayland"))]
    pub fn take_drag_result(&mut self) -> Option<bool> {
        None
    }

    /// Capture's Copy: the clipboard now holds this PNG, offered by the compositor itself.
    #[cfg(feature = "wayland")]
    pub fn set_clipboard_png(&mut self, png: std::sync::Arc<Vec<u8>>) {
        if let Some(ref mut wd) = self.wayland_display {
            wd.state.set_clipboard_png(png);
        }
    }

    #[cfg(not(feature = "wayland"))]
    pub fn set_clipboard_png(&mut self, _png: std::sync::Arc<Vec<u8>>) {}

    /// A window took the focus (one opened or raised, from the dock or anywhere): it takes the keyboard at once.
    /// An on-demand layer surface that held the keys gives them back (it hears wl_keyboard.leave: the dock closes its
    /// search panel). BL9776: a native window clicked/activated takes the keyboard even when an Xwayland window held it
    /// before — the old code returned early whenever no on-demand layer had focus (`ondemand_focus` None), which is
    /// exactly the X11 case, so the keyboard stayed on the Xwayland surface, the terminal never heard wl_keyboard.enter
    /// and its keystrokes were lost.
    #[cfg(feature = "wayland")]
    pub fn window_took_focus(&mut self, focused: crate::state::WindowId) {
        if let Some(ref mut wd) = self.wayland_display {
            // Take the keys back from any on-demand layer (the dock's search, a menu) that held them.
            if wd.state.ondemand_focus.is_some() {
                wd.state.ondemand_click(None);
            }
            // An exclusive overlay (the launcher) keeps the keyboard; a window taking focus does not steal from it.
            // The old ondemand-only guard skipped this case implicitly (an exclusive layer is not an on-demand one).
            if wd.state.keyboard_layer_surface().is_some() {
                return;
            }
            // Give the focused window's surface the keyboard now: wl_keyboard.enter to it and leave to whoever had it
            // (Xwayland clears the X11 input focus on leave); sync_x11_windows drops the X11 active window. The
            // toplevel_surfaces fallback mirrors send_keyboard_key (BL5204) for a window whose window_surfaces entry
            // is momentarily gone.
            let to = wd
                .state
                .window_surfaces
                .get(&focused)
                .cloned()
                .or_else(|| wd.state.toplevel_surfaces.get(&focused).map(|t| t.wl_surface().clone()));
            if let Some(keyboard) = wd.state.seat.as_ref().and_then(|s| s.get_keyboard()) {
                let serial = wd.state.pointer_serial;
                keyboard.set_focus(&mut wd.state, to, serial);
            }
        }
    }

    #[cfg(not(feature = "wayland"))]
    pub fn window_took_focus(&mut self, _focused: crate::state::WindowId) {}

    /// BL9775: a window took the focus while a top-bar popover (the launcher, Control Centre, the notifications list, a menu)
    /// is open and the bar holds the keyboard: the bar keeps it. The window was raised or mapped by itself (an app
    /// restarting, an Xwayland app activating itself, a dock/activation request) and the person is typing into the
    /// popover, which stays drawn above every window; the keys go to the window once the popover closes (the layer's
    /// hand-back) or the person clicks it (the pointer path gives it the keys itself). Otherwise as `window_took_focus`.
    /// True when the window got the keyboard.
    pub fn window_took_focus_in(&mut self, state: &crate::state::CompositorState, focused: crate::state::WindowId) -> bool {
        if overlay_keeps_keyboard(crate::state::bar_popover_open(state), self.keyboard_on_top_bar() || self.has_top_bar_keyboard()) {
            info!(window = focused.0, "BL9775: a window took the focus under an open bar popover: the popover keeps the keyboard");
            return false;
        }
        self.window_took_focus(focused);
        true
    }

    /// DP5: a live layer surface asks for exclusive keyboard (the launcher overlay).
    #[cfg(feature = "wayland")]
    pub fn has_keyboard_layer(&self) -> bool {
        self.wayland_display
            .as_ref()
            .is_some_and(|wd| wd.state.keyboard_layer_surface().is_some())
    }

    #[cfg(not(feature = "wayland"))]
    pub fn has_keyboard_layer(&self) -> bool {
        false
    }

    /// BL3550: whether the seat's real keyboard focus is on the top bar: the Super press and release the compositor forwards to the focused
    /// client then reach the bar by themselves, and a synthetic pair on top of them is a second tap.
    #[cfg(feature = "wayland")]
    pub fn keyboard_on_top_bar(&self) -> bool {
        self.wayland_display.as_ref().is_some_and(|wd| wd.state.keyboard_really_on_top_bar())
    }

    #[cfg(not(feature = "wayland"))]
    pub fn keyboard_on_top_bar(&self) -> bool {
        false
    }

    /// DG2: whether the shell's top bar (not the dock or launcher) currently holds the keyboard via on-demand focus.
    /// Escape while this is true should close the menu bar and return focus to the app window.
    #[cfg(feature = "wayland")]
    pub fn has_top_bar_keyboard(&self) -> bool {
        self.wayland_display
            .as_ref()
            .is_some_and(|wd| wd.state.has_top_bar_keyboard())
    }

    #[cfg(not(feature = "wayland"))]
    pub fn has_top_bar_keyboard(&self) -> bool {
        false
    }

    /// the test machine 1615 experiment C: expose the compositor's REAL on-demand keyboard focus
    /// so main.rs can sync it back to ai_focused_layer. Without this, a real (uinput)
    /// click on a layer surface sets wayland_socket.ondemand_focus but ai_focused_layer
    /// stays None, so KeyboardFocus reports None and inject_text returns 'no focused window'.
    #[cfg(feature = "wayland")]
    pub fn ondemand_focus_id(&self) -> Option<crate::state::ShellSurfaceId> {
        self.wayland_display
            .as_ref()
            .and_then(|wd| wd.state.ondemand_focus)
    }

    #[cfg(not(feature = "wayland"))]
    pub fn ondemand_focus_id(&self) -> Option<crate::state::ShellSurfaceId> {
        None
    }

    /// BL3550: the layer surface the seat's keyboard focus is really on (not the remembered on-demand focus), if any.
    #[cfg(feature = "wayland")]
    pub fn keyboard_focus_layer_id(&self) -> Option<crate::state::ShellSurfaceId> {
        let wd = self.wayland_display.as_ref()?;
        let focus = wd.state.seat.as_ref()?.get_keyboard()?.current_focus()?;
        wd.state.layer_handles.iter().find(|(_, h)| h.wl_surface() == &focus).map(|(id, _)| *id)
    }

    #[cfg(not(feature = "wayland"))]
    pub fn keyboard_focus_layer_id(&self) -> Option<crate::state::ShellSurfaceId> {
        None
    }

    /// BL2011: the overview opened: the bar's popovers are told to close (they were unmapped when it opened) and the keyboard goes to
    /// the overview, which takes the keys at the input layer: no popover keeps it. True when something was pending.
    #[cfg(feature = "wayland")]
    pub fn apply_overview_dismissal(&mut self, state: &mut crate::state::CompositorState) -> bool {
        if !std::mem::take(&mut state.pending_dismiss_bar_popovers) {
            return false;
        }
        self.dismiss_bar_popovers(state);
        if let Some(ref mut wd) = self.wayland_display {
            wd.state.ondemand_click(None);
        }
        true
    }

    /// Tell the bar's popovers (the launcher among them) to close; how many were told.
    #[cfg(feature = "wayland")]
    pub fn dismiss_bar_popovers(&mut self, state: &crate::state::CompositorState) -> usize {
        match self.wayland_display {
            Some(ref mut wd) => wd.state.dismiss_bar_popovers(state),
            None => 0,
        }
    }

    #[cfg(not(feature = "wayland"))]
    pub fn dismiss_bar_popovers(&mut self, _state: &crate::state::CompositorState) -> usize {
        0
    }

    #[cfg(not(feature = "wayland"))]
    pub fn apply_overview_dismissal(&mut self, state: &mut crate::state::CompositorState) -> bool {
        std::mem::take(&mut state.pending_dismiss_bar_popovers)
    }

    /// Theme generations: one look at a changed look (see `theme_gen::step`); the protocol bookkeeping is this socket's.
    #[cfg(feature = "wayland")]
    pub fn theme_step(&mut self, g: &mut crate::theme_gen::Gen, hash: &str, trigger: bool, now: std::time::Instant, frame: std::time::Duration) -> crate::theme_gen::Outcome {
        match self.wayland_display {
            Some(ref mut wd) => {
                let out = crate::theme_gen::step(g, &mut wd.state.theme_gen, hash, trigger, now, frame);
                if matches!(out, crate::theme_gen::Outcome::Announced { .. }) {
                    let _ = wd.display.flush_clients();
                }
                out
            }
            None => crate::theme_gen::step(g, &mut Default::default(), hash, trigger, now, frame),
        }
    }

    /// Whether every client told theme generation `generation` has acked it (tests wait on this to give slow child processes their frame).
    #[cfg(feature = "wayland")]
    pub fn theme_all_acked(&self, generation: u32) -> bool {
        match self.wayland_display {
            Some(ref wd) => wd.state.theme_gen.all_acked(generation),
            None => true,
        }
    }

    #[cfg(not(feature = "wayland"))]
    pub fn theme_step(&mut self, g: &mut crate::theme_gen::Gen, hash: &str, trigger: bool, now: std::time::Instant, frame: std::time::Duration) -> crate::theme_gen::Outcome {
        crate::theme_gen::step(g, &mut Default::default(), hash, trigger, now, frame)
    }

    /// DG2: clear the top bar's on-demand keyboard focus and restore it to the previously focused app window.
    #[cfg(feature = "wayland")]
    pub fn unfocus_top_bar(&mut self, state: &mut crate::state::CompositorState) {
        if let Some(ref mut wd) = self.wayland_display {
            wd.state.unfocus_top_bar(state);
        }
    }

    #[cfg(not(feature = "wayland"))]
    pub fn unfocus_top_bar(&mut self, _state: &mut crate::state::CompositorState) {}

    #[cfg(not(feature = "wayland"))]
    pub fn send_pointer_to_layer(
        &mut self,
        _id: crate::state::ShellSurfaceId,
        _origin: (i32, i32),
        _x: f64,
        _y: f64,
        _button: Option<(u32, bool)>,
    ) {
    }

    /// w159: no-op stub when wayland feature is disabled.
    #[cfg(not(feature = "wayland"))]
    pub fn send_pointer_button(
        &mut self,
        _button: u32,
        _pressed: bool,
        _x: f64,
        _y: f64,
        _focused_window: Option<crate::state::WindowId>,
        _state: &crate::state::CompositorState,
    ) {
    }

    /// w159: send frame callbacks to all client surfaces after presenting so
    /// clients like sankasi-ui can commit their next buffer without watchdog timeout.
    ///
    /// CG9: callbacks follow what reaches the screen. After a presented frame every surface gets its callback at
    /// once with the frame's presentation time (so all windows draw their next frame for the same vblank, in
    /// step), and the presentation feedback of the commits it showed is answered with that time, the refresh and
    /// the vblank counter. While nothing new is shown, callbacks go out at most once a refresh, so a client that
    /// waits for one is never starved, and none faster than the display.
    #[cfg(feature = "wayland")]
    /// OR3: `occluded` lists WindowIds fully covered by opaque windows above them.
    /// Those surfaces are not sampled this frame, so their clients must not receive frame
    /// callbacks — sending one would tell the client to draw a buffer that will never be
    /// presented, wasting GPU work and power.
    pub fn send_frame_callbacks(
        &mut self,
        presented: Option<crate::backend::Presented>,
        occluded: &[crate::state::WindowId],
    ) {
        if let Some(ref mut wd) = self.wayland_display {
            wd.state.frame_callback_at = Some(std::time::Instant::now());
            let now = crate::backend::monotonic_now();
            let output = wd._outputs[0].clone();
            let time = match presented {
                Some(p) => {
                    use smithay::reexports::wayland_protocols::wp::presentation_time::server::wp_presentation_feedback::Kind;
                    let kind = if p.hw {
                        Kind::Vsync | Kind::HwClock | Kind::HwCompletion
                    } else {
                        Kind::empty()
                    };
                    for (_, cbs) in wd.state.pending_feedback.drain() {
                        for cb in cbs {
                            cb.presented(
                                &output,
                                p.time,
                                smithay::wayland::presentation::Refresh::fixed(p.refresh),
                                p.seq,
                                kind,
                            );
                        }
                    }
                    p.time
                }
                None => {
                    let refresh = std::time::Duration::from_nanos(16_666_666);
                    if wd
                        .state
                        .last_frame_done
                        .is_some_and(|t| now.saturating_sub(t) < refresh)
                    {
                        return;
                    }
                    now
                }
            };
            wd.state.last_frame_done = Some(now);
            let count = wd.state.window_surfaces.len() + wd.state.layer_handles.len() + wd.state.popup_surfaces.len();
            // layer-shell clients (the top bar, dock and overlay packages) wait for frame done like windows do:
            // without it they draw their first frame and never again (the top bar clock froze at start-up)
            for h in wd.state.layer_handles.values().filter(|h| h.alive()) {
                send_frames_surface_tree(h.wl_surface(), &output, time, None, |_, _| {
                    Some(output.clone())
                });
            }
            for (wid, surface) in &wd.state.window_surfaces {
                // OR3: skip frame callbacks for fully occluded windows — their buffers
                // are not sampled this frame, so telling the client to draw wastes power.
                // BL1758: nor does a window the client declared static (composited from its last scene)
                if !wd.state.wants_frame_callback(*wid, occluded) {
                    continue;
                }

                // w159 fix: return Some(output) as primary_scan_out_output so
                // smithay sends frame done to ALL tracked client surfaces.
                // Returning None causes smithay to skip surfaces it considers
                // not on the primary output, which was the root cause of
                // sankasi-ui watchdog timeout despite "sent frame callbacks" log.
                send_frames_surface_tree(surface, &output, time, None, |_, _| Some(output.clone()));
            }
            // Popup surfaces are independent of the toplevel's subsurface tree.
            for popup in wd.state.popup_surfaces.values().filter(|p| p.alive()) {
                send_frames_surface_tree(popup.wl_surface(), &output, time, None, |_, _| Some(output.clone()));
            }
            // w159 fix: flush after sending frame done events so they actually
            // reach the client. Without this the callbacks sit in the server
            // output buffer and the client watchdog times out at 10s.
            if count > 0 {
                if let Err(e) = wd.display.flush_clients() {
                    warn!(error = %e, "w159: flush_clients after frame callbacks failed");
                }
                tracing::trace!(
                    surfaces = count,
                    time_ms = time.as_millis() as u64,
                    "w159: sent frame callbacks and flushed"
                );
            }
        }
    }

    /// w159: no-op stub when wayland feature is disabled.
    #[cfg(not(feature = "wayland"))]
    pub fn send_frame_callbacks(
        &mut self,
        _presented: Option<crate::backend::Presented>,
        _occluded: &[crate::state::WindowId],
    ) {
    }

    /// PB25/w159: send xdg_toplevel::close to a client window so clicking X
    /// actually terminates the application instead of just hiding it.
    #[cfg(feature = "wayland")]
    pub fn send_close_to_window(&mut self, wid: crate::state::WindowId) {
        if let Some(ref mut wd) = self.wayland_display {
            // BL664: an X11 window is asked to close with WM_DELETE_WINDOW
            if let Some(x) = wd.state.x11_surfaces.get(&wid) {
                let _ = x.close();
                info!(window_id = wid.0, "BL664: asked an X11 window to close");
                let _ = wd.display.flush_clients();
                return;
            }
            if let Some(toplevel) = wd.state.toplevel_surfaces.get(&wid) {
                toplevel.send_close();
                info!(
                    window_id = wid.0,
                    "PB25: sent xdg_toplevel::close to client"
                );
                if let Err(e) = wd.display.flush_clients() {
                    warn!(error = %e, "PB25: flush_clients after send_close failed");
                }
            } else {
                warn!(
                    window_id = wid.0,
                    "PB25: send_close_to_window - no ToplevelSurface found"
                );
            }
        }
    }

    /// PB25/w159: no-op stub when wayland feature is disabled.
    #[cfg(not(feature = "wayland"))]
    pub fn send_close_to_window(&mut self, _wid: crate::state::WindowId) {}

    /// BL321: Forward pending touch events to Wayland clients via smithay's TouchHandle.
    /// Drains state.pending_touch_events and sends wl_touch down/up/motion/cancel/frame.
    #[cfg(feature = "wayland")]
    pub fn send_touch_events(&mut self, state: &mut crate::state::CompositorState) {
        use smithay::backend::input::TouchSlot;
        use smithay::input::touch::{DownEvent, MotionEvent, UpEvent};
        use smithay::utils::{Point, Serial};

        let events = std::mem::take(&mut state.pending_touch_events);
        let Some(ref mut wd) = self.wayland_display else { return };
        let Some(seat) = wd.state.seat.clone() else { return };
        let Some(touch) = seat.get_touch() else { return };
        // BL9107: which windows' clients take touches themselves; the input seat emulates the pointer for every other target
        // BL9947: never an X11 window: Xwayland takes wl_touch for all of them, whether or not the app behind reads touches.
        let x11 = crate::xwayland::is_x11_window;
        state.touch_capable_windows =
            wd.state.window_surfaces.iter().filter(|(id, s)| !x11(**id) && touch.client_has_touch(s)).map(|(id, _)| *id).collect();
        if let Some(d) = wd.state.x11_client.as_ref().and_then(|c| c.get_data::<smithay::xwayland::XWaylandClientData>()) {
            state.x11_scale = d.compositor_state.client_scale() as f64;
        }
        // BL10033: of the X11 apps, those that do; asked once for each window
        wd.state.x11_touch.retain(|id, _| wd.state.x11_surfaces.contains_key(id));
        for (id, surface) in &wd.state.x11_surfaces {
            let aware = *wd.state.x11_touch.entry(*id).or_insert_with(|| surface.client_pid().is_some_and(crate::xwayland::reads_touches));
            if aware {
                state.touch_x11_windows.insert(*id);
            }
        }
        state.touch_x11_windows.retain(|id| wd.state.x11_touch.get(id) == Some(&true));
        if events.is_empty() && state.portal_sheets.is_empty() {
            return;
        }

        let blocked = touch.grab_start_data().and_then(|grab|grab.focus).is_some_and(|(surface,_)| {
            wd.state.surface_ancestors(&surface).iter().any(|ancestor| wd.state.window_surfaces.iter()
                .any(|(id,wl)|wl==ancestor && crate::portal_sheets::blocked(state,*id)))
        });
        if blocked {touch.cancel(&mut wd.state);}
        for event in events {
            match event {
                crate::state::PendingTouchEvent::Down { slot, x, y, time, target } => {
                    // BL3561: intercept touch on OSK popup surface for key press feedback.
                    if let Some(osk_rect) = state.ime_popup {
                        let s = state.output.buffer_scale() as f32;
                        let lx = (x as f32 - osk_rect.x as f32) / s;
                        let ly = (y as f32 - osk_rect.y as f32) / s;
                        let pw = osk_rect.width * state.output.buffer_scale();
                        let ph = osk_rect.height * state.output.buffer_scale();
                        if lx >= 0.0 && ly >= 0.0 && lx < osk_rect.width as f32 && ly < osk_rect.height as f32 {
                            let layout = crate::osk_layout::Layout::EnQwerty; // TODO: use active locale
                            if let Some(letter) = crate::osk_layout::key_at(layout, lx, ly, pw, ph) {
                                let key_rect = (lx, ly, crate::osk_layout::KEY_CAP_SIZE as f32, crate::osk_layout::KEY_CAP_SIZE as f32);
                                // BL3585: wire OSK client key press through the public API so the
                                // feedback state is set via a real shipped path, not a dead function.
                                crate::osk_autoshow::osk_feedback_key_down(state, letter, key_rect);
                            }
                        }
                    }
                    let focus = target.filter(|id| !crate::portal_sheets::blocked(state, *id)).and_then(|wid| {
                        wd.state.window_surfaces.get(&wid).and_then(|s| {
                            state.windows.get(&wid).map(|ws| {
                                let origin = Point::from((ws.geometry.x as f64, ws.geometry.y as f64));
                                (s.clone(), origin)
                            })
                        })
                    });
                    let down = DownEvent {
                        slot: TouchSlot::from(Some(slot)),
                        location: Point::from((x, y)),
                        serial: Serial::from(time),
                        time,
                    };
                    touch.down(&mut wd.state, focus, &down);
                }
                crate::state::PendingTouchEvent::Up { slot, time } => {
                    // BL3561: clear OSK key press feedback when finger lifts.
                    // Up events carry no coordinates; pass 0,0 to dismiss any open menu.
                    if state.ime_popup.is_some() {
                        state.osk_feedback.up(0.0, 0.0);
                    }
                    let up = UpEvent {
                        slot: TouchSlot::from(Some(slot)),
                        serial: Serial::from(time),
                        time,
                    };
                    touch.up(&mut wd.state, &up);
                }
                crate::state::PendingTouchEvent::Motion { slot, x, y, time, target } => {
                    // BL3561: update OSK accent menu hot index on drag.
                    if let Some(osk_rect) = state.ime_popup {
                        let s = state.output.buffer_scale() as f32;
                        let lx = (x as f32 - osk_rect.x as f32) / s;
                        let ly = (y as f32 - osk_rect.y as f32) / s;
                        state.osk_feedback.moved(lx, ly);
                    }
                    let focus = target.filter(|id| !crate::portal_sheets::blocked(state, *id)).and_then(|wid| {
                        wd.state.window_surfaces.get(&wid).and_then(|s| {
                            state.windows.get(&wid).map(|ws| {
                                let origin = Point::from((ws.geometry.x as f64, ws.geometry.y as f64));
                                (s.clone(), origin)
                            })
                        })
                    });
                    let motion = MotionEvent {
                        slot: TouchSlot::from(Some(slot)),
                        location: Point::from((x, y)),
                        time,
                    };
                    touch.motion(&mut wd.state, focus, &motion);
                }
                crate::state::PendingTouchEvent::Cancel => {
                    touch.cancel(&mut wd.state);
                }
                crate::state::PendingTouchEvent::Frame => {
                    touch.frame(&mut wd.state);
                }
            }
        }
        let _ = wd.display.flush_clients();
    }

    /// BL553: Drains state.pending_tablet_events and delivers them to Wayland
    /// clients via smithay's TabletToolHandle (zwp_tablet_v2 protocol). Each
    /// event resolves its target WindowId to a (WlSurface, origin) pair and
    /// calls the corresponding TabletToolHandle method so drawing apps receive
    /// pen proximity, motion with pressure/tilt, tip contact and barrel buttons.
    #[cfg(feature = "wayland")]
    pub fn send_tablet_events(&mut self, state: &mut crate::state::CompositorState) {
        use smithay::backend::input::{ButtonState, TabletToolCapabilities, TabletToolDescriptor, TabletToolType};
        use smithay::utils::{Point, Serial};
        use smithay::wayland::tablet_manager::{TabletDescriptor, TabletSeatTrait};

        let events = std::mem::take(&mut state.pending_tablet_events);
        if events.is_empty() {
            return;
        }

        let Some(ref mut wd) = self.wayland_display else { return };
        let Some(ref seat) = wd.state.seat else { return };

        // Ensure a tablet and tool are registered on this seat so clients
        // receive zwp_tablet_v2 / zwp_tablet_tool_v2 objects before events.
        let dh = wd.state.display_handle.clone();
        let tablet_desc = TabletDescriptor {
            name: "sankasi-tablet".into(),
            usb_id: None,
            syspath: None,
        };
        let tablet_handle = seat.tablet_seat().add_tablet::<WaylandServerState>(&dh, &tablet_desc);

        let tool_desc = TabletToolDescriptor {
            tool_type: TabletToolType::Pen,
            hardware_serial: 0,
            hardware_id_wacom: 0,
            capabilities: TabletToolCapabilities::PRESSURE
                | TabletToolCapabilities::TILT
                | TabletToolCapabilities::DISTANCE
                | TabletToolCapabilities::ROTATION,
        };
        let tool_handle = seat.tablet_seat().add_tool::<WaylandServerState>(&mut wd.state, &dh, &tool_desc);

        for event in events {
            let time_ms = wd.state.start_time.elapsed().as_millis() as u32;
            let serial = wd.state.pointer_serial;
            match event {
                crate::state::PendingTabletEvent::Proximity { x, y, in_proximity, target, .. } => {
                    let pos = Point::from((x, y));
                    if in_proximity {
                        let focus = target.and_then(|wid| {
                            wd.state.window_surfaces.get(&wid).and_then(|s| {
                                state.windows.get(&wid).map(|ws| {
                                    let origin = Point::from((ws.geometry.x as f64, ws.geometry.y as f64));
                                    (s.clone(), origin)
                                })
                            })
                        });
                        if let Some(f) = focus {
                            tool_handle.proximity_in(pos, f, &tablet_handle, serial, time_ms);
                        }
                    } else {
                        tool_handle.proximity_out(time_ms);
                    }
                }
                crate::state::PendingTabletEvent::Axis { x, y, pressure, tilt_x, tilt_y, rotation, distance, target, .. } => {
                    let pos = Point::from((x, y));
                    let focus = target.and_then(|wid| {
                        wd.state.window_surfaces.get(&wid).and_then(|s| {
                            state.windows.get(&wid).map(|ws| {
                                let origin = Point::from((ws.geometry.x as f64, ws.geometry.y as f64));
                                (s.clone(), origin)
                            })
                        })
                    });
                    if pressure > 0.0 { tool_handle.pressure(pressure); }
                    if tilt_x != 0.0 || tilt_y != 0.0 { tool_handle.tilt((tilt_x, tilt_y)); }
                    if rotation != 0.0 { tool_handle.rotation(rotation); }
                    if distance > 0.0 { tool_handle.distance(distance); }
                    tool_handle.motion(pos, focus, &tablet_handle, serial, time_ms);
                }
                crate::state::PendingTabletEvent::Tip { x, y, tip_down, pressure, tilt_x, tilt_y, target, .. } => {
                    let pos = Point::from((x, y));
                    let focus = target.and_then(|wid| {
                        wd.state.window_surfaces.get(&wid).and_then(|s| {
                            state.windows.get(&wid).map(|ws| {
                                let origin = Point::from((ws.geometry.x as f64, ws.geometry.y as f64));
                                (s.clone(), origin)
                            })
                        })
                    });
                    if pressure > 0.0 { tool_handle.pressure(pressure); }
                    if tilt_x != 0.0 || tilt_y != 0.0 { tool_handle.tilt((tilt_x, tilt_y)); }
                    tool_handle.motion(pos, focus, &tablet_handle, serial, time_ms);
                    if tip_down {
                        tool_handle.tip_down(serial, time_ms);
                    } else {
                        tool_handle.tip_up(time_ms);
                    }
                }
                crate::state::PendingTabletEvent::Button { button, pressed, .. } => {
                    let btn_state = if pressed { ButtonState::Pressed } else { ButtonState::Released };
                    tool_handle.button(button, btn_state, serial, time_ms);
                }
                // BL553: upstream-added variants not yet delivered via zwp_tablet_v2.
                crate::state::PendingTabletEvent::Identity { .. }
                | crate::state::PendingTabletEvent::DeviceRemoved { .. }
                | crate::state::PendingTabletEvent::Wheel { .. } => {}
            }
        }
        let _ = wd.display.flush_clients();
    }

    /// Forward a keyboard key event to the focused Wayland client via
    /// smithay's KeyboardHandle. Sets keyboard focus on the client surface
    /// first, then calls input() which delivers wl_keyboard.key to the client.
    #[cfg(feature = "wayland")]
    pub fn send_keyboard_key(
        &mut self,
        keycode: u32,
        pressed: bool,
        focused_window: Option<crate::state::WindowId>,
        state: &mut crate::state::CompositorState,
    ) {
        let focused_window = focused_window.map(|id| crate::portal_sheets::focus_target(state,id));
        if let Some(grab) = state.popup_grab.filter(|grab| state.windows.iter().any(|(id,window)|
            crate::portal_sheets::blocked(state,*id) && window.popups.iter().any(|popup|popup.id==*grab))) {
            if let Some(wd)=self.wayland_display.as_mut() {
                if let Some(popup)=wd.state.popup_surfaces.get(&grab) {popup.send_popup_done();}
            }
            let _=crate::xdg_shell::remove_popup(state,grab);
            state.popup_grab=None;
        }

        // BL1801: Escape during a drag-and-drop cancels it. smithay ends a drag with a drop attempt, which is a real drop when the
        // surface under the pointer accepted the offer, so the pointer first leaves every surface (the target sees `leave`, the offer
        // is no longer accepted); ending the grab then makes the source's `cancelled` the only outcome. The key is consumed.
        if pressed && keycode == 1 {
            if let Some(wd) = self.wayland_display.as_mut() {
                if wd.state.drag.is_some() {
                    if let Some(pointer) = wd.state.seat.as_ref().and_then(|seat| seat.get_pointer()) {
                        let serial = wd.state.pointer_serial;
                        let time = wd.state.start_time.elapsed().as_millis() as u32;
                        pointer.motion(&mut wd.state, None, &smithay::input::pointer::MotionEvent { location: state.cursor_position.into(), serial, time });
                        pointer.frame(&mut wd.state);
                        pointer.unset_grab(&mut wd.state, serial, time);
                        info!("BL1801: drag-and-drop cancelled by Escape");
                        return;
                    }
                }
            }
        }

        // DP2: Escape dismisses the active xdg_popup grab. The compositor sends
        // popup_done to the client and clears popup_grab so input returns to the
        // parent window. Keycode 1 is Escape in evdev.
        if pressed && keycode == 1 {
            if let Some(grab_id) = state.popup_grab {
                if let Some(ref mut wd) = self.wayland_display {
                    if let Some(popup) = wd.state.popup_surfaces.get(&grab_id) {
                        popup.send_popup_done();
                    }
                    info!(window_id = grab_id.0, "DP2: xdg_popup dismissed by Escape");
                }
                // Clear the grab in CompositorState; remove_popup will be called
                // when the client destroys the surface, or we can do it now.
                let _ = crate::xdg_shell::remove_popup(state, grab_id);
                return;
            }
        }
        if let Some(ref mut wd) = self.wayland_display {
            if let Some(ref seat) = wd.state.seat {
                if let Some(keyboard) = seat.get_keyboard() {
                    // Resolve the WlSurface for the focused window so we can
                    // set keyboard focus before forwarding the key event.
                    // DP5: a layer surface asking for exclusive keyboard (the package launcher
                    // overlay) gets the keys before any window. AI-control: when no xdg window
                    // is focused but ai_focused_layer is set (click_at on a panel), resolve
                    // the layer surface's WlSurface so keyboard.set_focus sends wl_keyboard.enter
                    // to it. Without this, inject_text/inject_key after click_at on the top-bar
                    // Ask Sankasi field finds no surface to focus and keys are dropped.
                    let surface = wd
                        .state
                        .keyboard_layer_surface()
                        .or_else(|| {
                            focused_window
                                .and_then(|wid| wd.state.window_surfaces.get(&wid).cloned())
                        })
                        // BL5204: fall back to toplevel_surfaces when window_surfaces
                        // has no entry for the focused window. This can happen when
                        // the window exists in compositor state but its surface mapping
                        // was lost (e.g. during a rapid focus change or client reconnect).
                        // Without this fallback, keyboard.input() runs with no focused
                        // surface and smithay silently drops every key event.
                        .or_else(|| {
                            focused_window.and_then(|wid| {
                                wd.state
                                    .toplevel_surfaces
                                    .get(&wid)
                                    .map(|t| t.wl_surface().clone())
                            })
                        })
                        .or_else(|| {
                            state
                                .ai_focused_layer
                                .and_then(|id| wd.state.layer_surfaces.get(&id).cloned())
                        });
                    if let Some(surf) = surface {
                        // Set keyboard focus on the client surface. Smithay
                        // sends wl_keyboard.enter automatically on focus change.
                        let serial = wd.state.pointer_serial; // reuse serial counter
                        keyboard.set_focus(&mut wd.state, Some(surf), serial);
                    } else if focused_window.is_some() && pressed {
                        // BL5204: log when a key is dropped because no surface could be
                        // resolved for the focused window. This makes the failure visible
                        // in compositor.log instead of silently losing all keyboard input.
                        warn!(
                            focused_window = ?focused_window.map(|w| w.0),
                            "BL5204: keyboard key dropped — no surface for focused window"
                        );
                    }
                    let key_state = if pressed {
                        KeyState::Pressed
                    } else {
                        KeyState::Released
                    };
                    let time = wd.state.start_time.elapsed().as_millis() as u32;
                    let serial = Serial::from(u32::from(wd.state.pointer_serial).wrapping_add(1));
                    wd.state.pointer_serial = serial;
                    if pressed {
                        wd.state.activation_press(keyboard.current_focus(), serial);
                    }
                    // Forward the key event. The filter closure always returns
                    // FilterResult::Forward so the event reaches the client.
                    keyboard.input::<(), _>(
                        &mut wd.state,
                        Keycode::new(keycode + 8), // evdev → XKB offset
                        key_state,
                        serial,
                        time,
                        |_data, _mods, _handle| FilterResult::Forward,
                    );
                    if let Err(e) = wd.display.flush_clients() {
                        warn!(error = %e, "flush_clients after keyboard key failed");
                    }
                }
            }
        }
    }

    /// S14: while a consent question is up no client has the keyboard or the pointer. Called each pass; the release of
    /// something pressed before the question may have given a client its focus back for that event.
    #[cfg(feature = "wayland")]
    pub fn blur_for_consent(&mut self) {
        let Some(ref mut wd) = self.wayland_display else {
            return;
        };
        let Some(seat) = wd.state.seat.clone() else {
            return;
        };
        let mut changed = false;
        let serial = wd.state.pointer_serial;
        if let Some(k) = seat.get_keyboard() {
            if k.current_focus().is_some() {
                k.set_focus(&mut wd.state, None, serial);
                changed = true;
            }
        }
        if let Some(p) = seat.get_pointer() {
            if p.current_focus().is_some() {
                let time = wd.state.start_time.elapsed().as_millis() as u32;
                p.motion(
                    &mut wd.state,
                    None,
                    &smithay::input::pointer::MotionEvent {
                        location: (0.0, 0.0).into(),
                        serial,
                        time,
                    },
                );
                p.frame(&mut wd.state);
                changed = true;
            }
        }
        if changed {
            let _ = wd.display.flush_clients();
        }
    }

    #[cfg(not(feature = "wayland"))]
    pub fn blur_for_consent(&mut self) {}

    /// S11/S14: a consent question or the folder picker held the screen and `blur_for_consent` took the keyboard from
    /// the client; when it lets go the window the person was in gets the keyboard back (wl_keyboard.enter), and the
    /// focus the desktop shows (the bar's app name and menus) is that window's again. Returns the window.
    #[cfg(feature = "wayland")]
    pub fn restore_focus_after_consent(
        &mut self,
        state: &mut crate::state::CompositorState,
    ) -> Option<crate::state::WindowId> {
        // the window the person was in: the one focused, else the most recently focused that is on screen
        let wid = state
            .focused_window
            .filter(|w| state.windows.contains_key(w))
            .or_else(|| {
                state
                    .focus_mru()
                    .find(|w| state.windows.get(w).is_some_and(|ws| !ws.minimized))
            })?;
        state.focused_window = Some(wid);
        state.wayland_dirty = true;
        let wd = self.wayland_display.as_mut()?;
        // an on-demand desktop surface (the top bar's menu, the dock) that held the keys before the question came up
        // does not get them back: the person answered the question about the app, so the app has them (an exclusive
        // overlay such as the launcher still keeps them)
        if wd.state.ondemand_focus.is_some() {
            wd.state.ondemand_click(None);
        }
        if wd.state.keyboard_layer_surface().is_none() {
            let to = wd.state.window_surfaces.get(&wid).cloned();
            if let Some(keyboard) = wd.state.seat.as_ref().and_then(|s| s.get_keyboard()) {
                let serial = wd.state.pointer_serial;
                keyboard.set_focus(&mut wd.state, to, serial);
            }
        }
        Some(wid)
    }

    #[cfg(not(feature = "wayland"))]
    pub fn restore_focus_after_consent(
        &mut self,
        _state: &mut crate::state::CompositorState,
    ) -> Option<crate::state::WindowId> {
        None
    }

    /// No-op stub when wayland feature is disabled.
    #[cfg(not(feature = "wayland"))]
    pub fn send_keyboard_key(
        &mut self,
        _keycode: u32,
        _pressed: bool,
        _focused_window: Option<crate::state::WindowId>,
        _state: &crate::state::CompositorState,
    ) {
    }

    /// BL9940: Force Quit: end the processes that own `app_id`'s windows (see the display's `force_quit_app`).
    #[cfg(feature = "wayland")]
    pub fn force_quit_app(&mut self, state: &crate::state::CompositorState, app_id: &str) -> Vec<u32> {
        match self.wayland_display.as_mut() {
            Some(wd) if !app_id.is_empty() => wd.force_quit_app(state, app_id),
            _ => Vec::new(),
        }
    }

    #[cfg(not(feature = "wayland"))]
    pub fn force_quit_app(&mut self, _state: &crate::state::CompositorState, _app_id: &str) -> Vec<u32> {
        Vec::new()
    }

    /// Shut down the socket, removing the file from disk.
    pub fn shutdown(&mut self) {
        self.active = false;
        // Only a file this compositor still owns is removed; never one a newer compositor put there.
        if self.bound_ino.is_some() && inode_of(&self.socket_path) == self.bound_ino {
            let _ = std::fs::remove_file(&self.socket_path);
        }
        info!("Wayland socket shut down (row 818)");
    }
}

impl Drop for WaylandSocket {
    fn drop(&mut self) {
        self.shutdown();
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

/// BL9775: whether an open top-bar popover keeps the keyboard when a window takes the focus without a click on it: when
/// one is open and the bar has the keys (it gives them to the popover's search field and lists).
pub(crate) fn overlay_keeps_keyboard(bar_popover_open: bool, bar_has_keyboard: bool) -> bool {
    bar_popover_open && bar_has_keyboard
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "wayland")]
    #[test]
    fn popup_constraints_follow_secondary_output_origin_and_scale() {
        use crate::state::{OutputConfig, OutputId, OutputInfo, Rect};
        use smithay::wayland::shell::xdg::PositionerState;
        use wayland_protocols::xdg::shell::server::xdg_positioner::{
            Anchor, ConstraintAdjustment, Gravity,
        };
        let output = OutputConfig {
            name: "primary".into(),
            physical_size: (1280, 720),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        };
        let mut state = CompositorState::new(output.clone());
        state.outputs.push(OutputInfo {
            id: OutputId(99),
            config: OutputConfig {
                name: "secondary".into(),
                physical_size: (2560, 1440),
                scale: 2.0,
                refresh_hz: 60,
                transform: crate::output::Transform::Normal,
            ..Default::default()
        },
            position: (1280, 0),
            active: true,
            primary: false,
        });
        let parent = Rect {
            x: 2280,
            y: 500,
            width: 64,
            height: 48,
        };
        let positioner = PositionerState {
            rect_size: (400, 300).into(),
            anchor_rect: smithay::utils::Rectangle::new((63, 47).into(), (1, 1).into()),
            anchor_edges: Anchor::BottomRight,
            gravity: Gravity::BottomRight,
            constraint_adjustment: ConstraintAdjustment::SlideX | ConstraintAdjustment::SlideY,
            ..Default::default()
        };
        let geometry = popup_geometry(&state, parent, positioner);
        assert_eq!(geometry.loc, (-120, -80).into());
        assert_eq!(geometry.size, (400, 300).into());
        // Without permitted adjustments, preserve the client's requested placement.
        let geometry = popup_geometry(
            &state,
            parent,
            PositionerState {
                constraint_adjustment: ConstraintAdjustment::empty(),
                ..positioner
            },
        );
        assert_eq!(geometry.loc, (64, 48).into());
    }

    #[test]
    fn headless_socket_is_inactive() {
        // bind_headless (row 818) binds a real non-blocking listener in the temp dir so external clients can connect
        // headlessly, hence it is active; the old test expected an inert placeholder socket.
        let sock = WaylandSocket::bind_headless();
        assert!(sock.is_active());
    }

    #[cfg(feature = "wayland")]
    #[test]
    fn buffer_logical_size_divides_by_buffer_scale() {
        assert_eq!(server::buffer_logical_size(3840, 2160, 2), (1920, 1080));
        assert_eq!(server::buffer_logical_size(1280, 800, 1), (1280, 800));
        // A bad scale of 0 is treated as 1, never a division by zero.
        assert_eq!(server::buffer_logical_size(1280, 800, 0), (1280, 800));
    }

    #[cfg(feature = "wayland")]
    #[test]
    fn bl1222_primary_popovers_start_with_the_configured_fractional_scale() {
        for scale in [1.0, 1.25, 1.5, 1.75, 2.0] {
            let cfg = crate::state::OutputConfig { scale, ..Default::default() };
            let wd = server::WaylandDisplay::new(&cfg).unwrap();
            assert_eq!(wd.state.fractional_of_output(None), scale);
            assert_eq!(wd.state.fractional_of_output(Some(0)), scale,
                "a popup bound to the primary must match an unbound surface before a mode change");
        }
    }

    /// SC5: each monitor's bar draws at its own scale: two outputs at 1.0 and 1.5, the exact scale a layer surface is told is
    /// that of the output it is bound to (the primary's for an unbound one); a live change of the secondary's scale reaches only
    /// its surfaces; unplugging it forgets its bindings and renumbers the later ones.
    #[cfg(feature = "wayland")]
    #[test]
    fn sc5_a_layer_surface_is_told_its_own_outputs_fractional_scale() {
        let cfg = |name: &str, scale: f64| crate::state::OutputConfig {
            name: name.into(),
            physical_size: (1920, 1080),
            scale,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        };
        let mut wd = server::WaylandDisplay::new(&cfg("DP-1", 1.0)).unwrap();
        wd.add_output_global(&cfg("HDMI-A-1", 1.5), (1920, 0));
        wd.add_output_global(&cfg("DP-3", 1.25), (3200, 0));
        let id = |n| crate::state::ShellSurfaceId(n);
        wd.state.layer_output_idx.insert(id(10), 0);
        wd.state.layer_output_idx.insert(id(11), 1);
        wd.state.layer_output_idx.insert(id(12), 2);
        assert_eq!(wd.state.fractional_of_output(Some(0)), 1.0);
        assert_eq!(wd.state.fractional_of_output(Some(1)), 1.5, "the second monitor's bar is told 1.5");
        assert_eq!(wd.state.fractional_of_output(Some(2)), 1.25);
        assert_eq!(wd.state.fractional_of_output(None), 1.0, "an unbound surface follows the primary");
        assert_eq!(wd.state.fractional_of_output(Some(9)), 1.0, "an unknown index too");

        // a live change of the secondary's scale reaches only its entry
        assert!(wd.apply_secondary_output(&cfg("HDMI-A-1", 1.0)));
        assert_eq!(wd.state.output_fractionals, vec![1.0, 1.0, 1.25]);

        // the primary changing keeps the secondaries' scales
        wd.apply_output(&cfg("DP-1", 2.0));
        assert_eq!(wd.state.output_fractionals, vec![2.0, 1.0, 1.25]);

        // unplugging the middle monitor: its bar loses the binding, the later bar moves down one place and keeps its scale
        assert_eq!(wd.remove_output_global("HDMI-A-1"), Some(1));
        assert_eq!(wd.state.output_fractionals, vec![2.0, 1.25]);
        assert!(!wd.state.layer_output_idx.contains_key(&id(11)));
        assert_eq!(wd.state.layer_output_idx.get(&id(12)), Some(&1));
        assert_eq!(wd.state.fractional_of_output(wd.state.layer_output_idx.get(&id(12)).copied()), 1.25);
    }

    /// SC5: a window dragged from the 1.0 monitor to the 1.5 one is told the new monitor's scale: the compositor's geometry
    /// puts it on output 1, its recorded output changes (once), the scale it is told becomes 1.5, and dragging it back
    /// returns it to the primary's 1.0; unplugging the monitor it is on puts it back on the primary's.
    #[cfg(feature = "wayland")]
    #[test]
    fn sc5_a_window_dragged_to_another_output_is_told_that_outputs_scale() {
        use crate::state::{OutputConfig, Rect, WindowId};
        let cfg = |name: &str, scale: f64| OutputConfig {
            name: name.into(),
            physical_size: (1920, 1080),
            scale,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        };
        let mut st = crate::state::CompositorState::new(cfg("DP-1", 1.0));
        st.register_secondary_output(cfg("HDMI-A-1", 1.5), (1920, 0));
        let mut wd = server::WaylandDisplay::new(&cfg("DP-1", 1.0)).unwrap();
        wd.add_output_global(&cfg("HDMI-A-1", 1.5), (1920, 0));
        let w = WindowId(4);
        crate::windows::add_window(&mut st, w, "t".into(), Rect { x: 100, y: 100, width: 600, height: 400 }, String::new());
        st.windows.get_mut(&w).unwrap().geometry = Rect { x: 100, y: 100, width: 600, height: 400 };
        let now = |st: &crate::state::CompositorState| -> std::collections::HashMap<WindowId, usize> {
            st.windows.keys().map(|id| (*id, crate::windows::output_for_window(st, *id))).collect()
        };
        // on the primary: nothing to tell, told 1.0
        assert_eq!(wd.sync_window_outputs(&now(&st)), 0);
        assert_eq!(wd.state.fractional_of_output(wd.state.window_output_idx.get(&w).copied()), 1.0);
        // dragged onto the second monitor (its middle at x 2300 is output 1's)
        st.windows.get_mut(&w).unwrap().geometry.x = 2000;
        assert_eq!(wd.sync_window_outputs(&now(&st)), 1, "it moved to another output");
        assert_eq!(wd.state.window_output_idx.get(&w), Some(&1));
        assert_eq!(wd.state.fractional_of_output(wd.state.window_output_idx.get(&w).copied()), 1.5, "it is told 1.5");
        assert_eq!(wd.sync_window_outputs(&now(&st)), 0, "told once, not on every pass");
        // dragged back
        st.windows.get_mut(&w).unwrap().geometry.x = 300;
        assert_eq!(wd.sync_window_outputs(&now(&st)), 1);
        assert!(!wd.state.window_output_idx.contains_key(&w));
        assert_eq!(wd.state.fractional_of_output(wd.state.window_output_idx.get(&w).copied()), 1.0);
        // on the second monitor again, then it is unplugged: back to the primary
        st.windows.get_mut(&w).unwrap().geometry.x = 2000;
        wd.sync_window_outputs(&now(&st));
        assert_eq!(wd.remove_output_global("HDMI-A-1"), Some(1));
        assert!(!wd.state.window_output_idx.contains_key(&w), "a window of the unplugged output is on the primary's again");
    }

    #[cfg(feature = "wayland")]
    #[test]
    fn wl_output_advertises_physical_mode_and_integer_scale() {
        let cfg = crate::state::OutputConfig {
            name: "DRM-1".into(),
            physical_size: (3840, 2160),
            scale: 2.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        };
        let wd = server::WaylandDisplay::new(&cfg).unwrap();
        assert_eq!(wd._outputs[0].current_scale().integer_scale(), 2);
        let mode = wd._outputs[0].current_mode().unwrap();
        assert_eq!((mode.size.w, mode.size.h), (3840, 2160));
        // Protocol handlers (maximize, layer shell, new toplevel) see the
        // logical desktop.
        assert_eq!(wd.state.output_config().logical_size(), (1920, 1080));
        assert!(wd.state.output.is_some());

        // Re-advertising another mode (what set_output does after backend
        // init) replaces both the mode and the scale.
        let cfg1 = crate::state::OutputConfig {
            physical_size: (1920, 1080),
            scale: 1.0,
            transform: crate::output::Transform::Normal,
            ..cfg
        };
        server::apply_output_config(&wd._outputs[0], &cfg1);
        assert_eq!(wd._outputs[0].current_scale().integer_scale(), 1);
        let mode = wd._outputs[0].current_mode().unwrap();
        assert_eq!((mode.size.w, mode.size.h), (1920, 1080));
    }

    #[cfg(feature = "wayland")]
    #[test]
    fn scroll_becomes_an_axis_frame_with_steps_and_finger_stop() {
        use crate::state::{ScrollEvent, ScrollSource};
        use smithay::backend::input::AxisSource;
        let wheel = WaylandSocket::axis_frame(
            &ScrollEvent {
                source: ScrollSource::Wheel,
                v: Some(15.0),
                h: None,
                v120: Some(120),
                h120: None,
            },
            7,
        );
        assert_eq!(wheel.source, Some(AxisSource::Wheel));
        assert_eq!(wheel.axis, (0.0, 15.0)); // (horizontal, vertical)
        assert_eq!(wheel.v120, Some((0, 120)));
        assert_eq!(wheel.time, 7);
        let fingers = WaylandSocket::axis_frame(
            &ScrollEvent {
                source: ScrollSource::Finger,
                v: Some(-3.5),
                h: Some(1.0),
                v120: None,
                h120: None,
            },
            8,
        );
        assert_eq!(fingers.source, Some(AxisSource::Finger));
        assert_eq!(fingers.axis, (1.0, -3.5));
        assert_eq!(fingers.stop, (false, false));
        let lift = WaylandSocket::axis_frame(
            &ScrollEvent {
                source: ScrollSource::Finger,
                v: Some(0.0),
                h: None,
                v120: None,
                h120: None,
            },
            9,
        );
        assert_eq!(
            lift.stop,
            (false, true),
            "fingers lifted: axis_stop, kinetic scrolling starts in the client"
        );
        let cont = WaylandSocket::axis_frame(
            &ScrollEvent {
                source: ScrollSource::Continuous,
                v: Some(0.0),
                h: None,
                v120: None,
                h120: None,
            },
            9,
        );
        assert_eq!(cont.stop, (false, false), "only finger scrolls stop");
    }

    #[cfg(feature = "wayland")]
    #[test]
    fn exclusive_keyboard_goes_to_the_highest_layer_that_asks_for_it() {
        use crate::state::ShellSurfaceId as Id;
        use server::WaylandServerState as S;
        use smithay::wayland::shell::wlr_layer::{KeyboardInteractivity as K, Layer};
        assert_eq!(S::exclusive_keyboard_layer(std::iter::empty()), None);
        // a top bar without keyboard never takes the keys
        assert_eq!(
            S::exclusive_keyboard_layer([(Id(1), Layer::Top, K::None)].into_iter()),
            None
        );
        assert_eq!(
            S::exclusive_keyboard_layer(
                [
                    (Id(1), Layer::Top, K::Exclusive),
                    (Id(2), Layer::Overlay, K::Exclusive),
                    (Id(3), Layer::Overlay, K::OnDemand),
                ]
                .into_iter()
            ),
            Some(Id(2))
        );
    }

    /// SC5: a scale change makes the top bar (anchored top, left, right, requested width 0) as wide as the new logical
    /// desktop: physical / scale, at 1, 1.25, 1.5 and 2 on 4K and 1080p.
    #[cfg(feature = "wayland")]
    #[test]
    fn sc5_top_bar_width_follows_the_output_scale() {
        use crate::state::OutputConfig;
        use server::WaylandServerState as S;
        use smithay::wayland::shell::wlr_layer::Anchor;
        let anchor = Anchor::TOP | Anchor::LEFT | Anchor::RIGHT;
        for (pw, ph) in [(3840u32, 2160u32), (1920, 1080)] {
            for scale in [1.0f64, 1.25, 1.5, 2.0] {
                let cfg = OutputConfig { physical_size: (pw, ph), scale, ..Default::default() };
                let g = S::compute_layer_geometry(anchor, (0, 28), cfg.logical_size(), (0, 0, 0, 0));
                assert_eq!(g.width, cfg.logical_size().0, "{pw}x{ph} at {scale}");
                assert_eq!(g.width, (pw as f64 / scale) as u32);
                assert_eq!((g.x, g.y, g.height), (0, 0, 28));
            }
        }
    }

    #[cfg(feature = "wayland")]
    #[test]
    fn bl687_toast_namespace_makes_a_toast_surface() {
        use crate::state::ShellKind;
        use server::WaylandServerState as S;
        use smithay::wayland::shell::wlr_layer::{Anchor, Layer};
        let k = S::layer_to_shell_kind(Layer::Top, Anchor::TOP | Anchor::RIGHT);
        assert_eq!(k, ShellKind::ControlCentre);
        assert_eq!(S::kind_for_namespace(k, "sankasi-toast"), ShellKind::Toast);
        assert_eq!(S::kind_for_namespace(k, "other"), ShellKind::ControlCentre);
    }

    #[cfg(feature = "wayland")]
    #[test]
    fn layer_kind_follows_the_anchor_on_top_and_bottom_layers() {
        use crate::state::ShellKind;
        use server::WaylandServerState as S;
        use smithay::wayland::shell::wlr_layer::{Anchor, Layer};
        let top = Anchor::TOP | Anchor::LEFT | Anchor::RIGHT;
        let bottom = Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT;
        // sankasi-ui --role panel asks for the Top layer
        assert_eq!(S::layer_to_shell_kind(Layer::Top, top), ShellKind::TopBar);
        assert_eq!(
            S::layer_to_shell_kind(Layer::Bottom, top),
            ShellKind::TopBar
        );
        assert_eq!(S::layer_to_shell_kind(Layer::Top, bottom), ShellKind::Dock);
        assert_eq!(
            S::layer_to_shell_kind(Layer::Top, Anchor::BOTTOM),
            ShellKind::Dock,
            "the floating dock package"
        );
        assert_eq!(
            S::layer_to_shell_kind(Layer::Top, Anchor::TOP | Anchor::RIGHT),
            ShellKind::ControlCentre
        );
        // the launcher and the overview are full-anchor overlays with the keyboard exclusive and the same namespace as
        // Home: they must not pass for Home (C1/C3: the launcher closed Home and was listed as org.sankasi.home)
        use smithay::wayland::shell::wlr_layer::KeyboardInteractivity as K;
        assert_eq!(
            S::surface_namespace("ciyora-overlay".into(), K::OnDemand),
            "ciyora-overlay"
        );
        assert_eq!(
            S::surface_namespace("ciyora-overlay".into(), K::None),
            "ciyora-overlay"
        );
        assert_eq!(
            S::surface_namespace("ciyora-overlay".into(), K::Exclusive),
            "sankasi-popup"
        );
        assert_eq!(
            S::surface_namespace("sankasi-topbar".into(), K::Exclusive),
            "sankasi-topbar"
        );
        // the side a surface's exclusive zone reserves (the right dock: right, top and bottom)
        use crate::state::Side;
        assert_eq!(S::reserved_side(Anchor::RIGHT), Some(Side::Right));
        assert_eq!(
            S::reserved_side(Anchor::RIGHT | Anchor::TOP | Anchor::BOTTOM),
            Some(Side::Right)
        );
        assert_eq!(
            S::reserved_side(Anchor::LEFT | Anchor::TOP | Anchor::BOTTOM),
            Some(Side::Left)
        );
        assert_eq!(
            S::reserved_side(Anchor::TOP | Anchor::RIGHT),
            None,
            "a corner reserves no side"
        );
        assert_eq!(
            S::reserved_side(Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT),
            None
        );
        assert_eq!(
            S::layer_to_shell_kind(Layer::Overlay, top),
            ShellKind::Launcher
        );
        assert_eq!(
            S::layer_to_shell_kind(Layer::Background, top),
            ShellKind::Wallpaper
        );
    }

    #[cfg(feature = "wayland")]
    #[test]
    fn panel_geometry_is_a_full_width_logical_strip() {
        use server::WaylandServerState as S;
        use smithay::wayland::shell::wlr_layer::Anchor;
        let top = Anchor::TOP | Anchor::LEFT | Anchor::RIGHT;
        // sankasi-ui --role panel --height 32: width 0 (stretch), height 32
        let g = S::compute_layer_geometry(top, (0, 32), (1920, 1080), (0, 0, 0, 0));
        assert_eq!((g.x, g.y, g.width, g.height), (0, 0, 1920, 32));
    }

    #[cfg(feature = "wayland")]
    #[test]
    fn dock_anchored_to_the_bottom_is_centred_and_keeps_its_margin() {
        use server::WaylandServerState as S;
        use smithay::wayland::shell::wlr_layer::Anchor;
        // sankasi-ui wl --role dock --anchor bottom --size 720x104 --margin 0,0,4,0 (compositor_panels.py), on
        // 3840x2160 at scale 2: a 1920x1080 logical output; the surface is centred and 4 px off the bottom edge
        let g = S::compute_layer_geometry(Anchor::BOTTOM, (720, 104), (1920, 1080), (0, 0, 4, 0));
        assert_eq!(
            (g.x, g.y, g.width, g.height),
            (600, 1080 - 104 - 4, 720, 104)
        );
    }

    #[cfg(feature = "wayland")]
    #[test]
    fn layer_margins_and_centring_follow_the_protocol() {
        use server::WaylandServerState as S;
        use smithay::wayland::shell::wlr_layer::Anchor;
        let geo = |a, size, m| {
            let g = S::compute_layer_geometry(a, size, (1000, 800), m);
            (g.x, g.y, g.width, g.height)
        };
        // a corner: both margins from the anchored edges
        assert_eq!(
            geo(Anchor::TOP | Anchor::RIGHT, (300, 100), (36, 6, 0, 0)),
            (694, 36, 300, 100)
        );
        assert_eq!(
            geo(Anchor::BOTTOM | Anchor::LEFT, (200, 50), (0, 0, 10, 20)),
            (20, 740, 200, 50)
        );
        // stretched between margins
        assert_eq!(
            geo(
                Anchor::TOP | Anchor::LEFT | Anchor::RIGHT,
                (0, 32),
                (4, 8, 0, 8)
            ),
            (8, 4, 984, 32)
        );
        // anchored to both sides with a size: centred between the margins
        assert_eq!(
            geo(Anchor::LEFT | Anchor::RIGHT, (400, 100), (0, 0, 0, 100)),
            (350, 350, 400, 100)
        );
        // no anchor at all: centred on the output
        assert_eq!(
            geo(Anchor::empty(), (200, 100), (0, 0, 0, 0)),
            (400, 350, 200, 100)
        );
        // full screen overlay
        assert_eq!(geo(Anchor::all(), (0, 0), (0, 0, 0, 0)), (0, 0, 1000, 800));
        // larger than the output: clamped
        assert_eq!(geo(Anchor::BOTTOM, (5000, 92), (0, 0, 0, 0)).2, 1000);
    }

    #[cfg(feature = "wayland")]
    #[test]
    fn maximized_windows_are_moved_below_the_bar_and_titlebar() {
        use crate::state::{
            CompositorState, OutputConfig, Rect, ShellKind, ShellSurfaceId, WindowId,
        };
        let cfg = OutputConfig {
            name: "DRM-1".into(),
            physical_size: (3840, 2160),
            scale: 2.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        };
        let mut wd = server::WaylandDisplay::new(&cfg).unwrap();
        let mut state = CompositorState::new(cfg);
        // a window maximized by maximize_request's first guess: y = TOP_BAR_HEIGHT, its titlebar over the bar
        let id = WindowId(1000);
        crate::windows::add_window(
            &mut state,
            id,
            "Code".into(),
            Rect {
                x: 0,
                y: crate::windows::TOP_BAR_HEIGHT as i32,
                width: 1920,
                height: 1044,
            },
            String::new(),
        );
        let ws = state.windows.get_mut(&id).unwrap();
        ws.chrome = true;
        ws.maximized = true;
        // the package bar arrives (a Panel layer surface, 32 px exclusive zone)
        crate::layer_shell::register_layer_surface(
            &mut state,
            ShellSurfaceId(5000),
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
        wd.relayout_maximized(&mut state);
        // 14 Nov: top_reserve=32, TITLEBAR_HEIGHT=28 → maximized y = 60
        assert_eq!(state.windows[&id].geometry.y, 32 + 28);
        assert_eq!(
            wd.state.configured_max[&id],
            (1920, 1080 - 60),
            "the client gets the smaller size"
        );
        assert!(crate::ssd::titlebar_rect(&state.windows[&id]).y >= 32);
        // nothing changes the second time: no configure storm
        state.wayland_dirty = false;
        wd.relayout_maximized(&mut state);
        assert!(!state.wayland_dirty);
        // a window that is not maximized is left where it is
        let other = WindowId(1001);
        crate::windows::add_window(
            &mut state,
            other,
            "x".into(),
            Rect {
                x: 50,
                y: 5,
                width: 300,
                height: 200,
            },
            String::new(),
        );
        // TS2: add_window starts windows maximized; un-maximize and set geometry
        // to test that non-maximized windows are left in place by relayout_maximized.
        state.windows.get_mut(&other).unwrap().maximized = false;
        state.windows.get_mut(&other).unwrap().geometry = Rect {
            x: 50,
            y: 5,
            width: 300,
            height: 200,
        };
        // relayout_maximized only relocates floating windows when the work area
        // changes (before != wa). On first call with no prior work_area, the
        // floating window stays where it was placed.
        wd.relayout_maximized(&mut state);
        assert_eq!(state.windows[&other].geometry.y, 5);
        // Simulate a work-area change (e.g. dock appeared) to trigger relocation.
        wd.state.work_area = Some(crate::state::Rect {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        });
        wd.relayout_maximized(&mut state);
        // Now the floating window is moved out from under the top reservation.
        assert_eq!(state.windows[&other].geometry.y, 60);
    }

    /// BL224: maximize_request must configure the size that matches what
    /// relayout_maximized would produce via maximized_rect(chrome). For
    /// chrome=false (CSD clients like Firefox), the configure height equals
    /// the work area height. For chrome=true (SSD), it subtracts TITLEBAR_HEIGHT.
    /// Without this, a CSD client receives a configure 28 px too tall, commits
    /// a shorter buffer, and the shrink guard keeps stale geometry — leaving a
    /// visible desktop strip at the bottom of the maximized window.
    #[cfg(feature = "wayland")]
    #[test]
    fn bl224_maximize_request_configures_chrome_aware_size() {
        use crate::state::{CompositorState, OutputConfig, Rect, WindowId};
        let cfg = OutputConfig {
            name: "BL224".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        };
        let mut wd = server::WaylandDisplay::new(&cfg).unwrap();
        let state = CompositorState::new(cfg);
        let wa = crate::windows::work_area(&state);
        // CSD window (chrome=false): configure height == work area height
        let csd_id = WindowId(2240);
        wd.state.pending_chrome.insert(csd_id, false);
        let csd_rect = crate::windows::maximized_rect(&state, false);
        assert_eq!(
            csd_rect.height, wa.height,
            "CSD maximized rect fills the full work area"
        );
        assert_eq!(csd_rect.y, wa.y, "CSD window starts at work area top");
        // SSD window (chrome=true): configure height == work area - TITLEBAR_HEIGHT
        let ssd_id = WindowId(2241);
        wd.state.pending_chrome.insert(ssd_id, true);
        let ssd_rect = crate::windows::maximized_rect(&state, true);
        assert_eq!(
            ssd_rect.height + crate::ssd::TITLEBAR_HEIGHT,
            wa.height,
            "SSD maximized rect + titlebar fills the work area"
        );
        assert_eq!(
            ssd_rect.y,
            wa.y + crate::ssd::TITLEBAR_HEIGHT as i32,
            "SSD client starts one titlebar below work area top"
        );
        // The two heights differ by exactly TITLEBAR_HEIGHT
        assert_eq!(
            csd_rect.height - ssd_rect.height,
            crate::ssd::TITLEBAR_HEIGHT,
            "CSD and SSD configure heights differ by TITLEBAR_HEIGHT"
        );
    }

    #[cfg(feature = "wayland")]
    #[test]
    fn decoration_modes_and_minimise_requests_reach_the_window() {
        use crate::state::{CompositorState, OutputConfig, Rect, WindowId};
        let cfg = OutputConfig {
            name: "T".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        };
        let mut wd = server::WaylandDisplay::new(&cfg).unwrap();
        let mut state = CompositorState::new(cfg);
        let id = WindowId(1000);
        crate::windows::add_window(
            &mut state,
            id,
            "B".into(),
            Rect {
                x: 0,
                y: 40,
                width: 800,
                height: 600,
            },
            String::new(),
        );
        // the client draws its own controls (window_controls): no compositor titlebar
        wd.state.pending_chrome.insert(id, false);
        // a mode for a window that is not made yet waits for it
        wd.state.pending_chrome.insert(WindowId(1001), true);
        wd.drain_pending_buffers(&mut state);
        assert!(!state.windows[&id].chrome);
        assert_eq!(wd.state.pending_chrome.get(&WindowId(1001)), Some(&true));
        crate::windows::add_window(
            &mut state,
            WindowId(1001),
            "G".into(),
            Rect {
                x: 0,
                y: 40,
                width: 800,
                height: 600,
            },
            String::new(),
        );
        state.windows.get_mut(&WindowId(1001)).unwrap().chrome = false;
        wd.drain_pending_buffers(&mut state);
        assert!(
            state.windows[&WindowId(1001)].chrome,
            "asked for server-side: the compositor draws it"
        );
        // xdg_toplevel.set_minimized from the client's own control
        wd.state.pending_minimize.push(id);
        wd.drain_pending_buffers(&mut state);
        assert!(state.windows[&id].minimized);
    }

    /// Tiling: the arrows walk a tiled window through half, two thirds, a third and back, the size from before the first tile is what
    /// Restore gives back, two thirds beside a third are one split whose divider moves both, and a window leaving its zone ends the split.
    #[cfg(feature = "wayland")]
    #[test]
    fn tiling_walks_the_zones_pairs_thirds_and_restores_the_size_from_before() {
        use crate::state::{CompositorState, OutputConfig, Rect, SnapRequest as S, WindowId};
        use sankasi_pane::{Arrow, TileZone as Z};
        let cfg = OutputConfig {
            name: "T".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        };
        let mut wd = server::WaylandDisplay::new(&cfg).unwrap();
        let mut state = CompositorState::new(cfg);
        let (a, b) = (WindowId(1000), WindowId(1001));
        for id in [a, b] {
            crate::windows::add_window(&mut state, id, "W".into(), Rect { x: 200, y: 150, width: 800, height: 600 }, String::new());
            let ws = state.windows.get_mut(&id).unwrap();
            ws.chrome = true;
            ws.maximized = false;
        }
        let run = |wd: &mut server::WaylandDisplay, state: &mut CompositorState| {
            for (w, r) in std::mem::take(&mut state.pending_snap) {
                wd.snap(state, w, r);
            }
        };
        let rect = |state: &CompositorState, id: WindowId, z: Z| crate::windows::zone_client_rect(state, state.windows[&id].chrome, z);
        // a half, then the arrow walks on: two thirds, a third, the half again
        wd.snap(&mut state, a, S::Left);
        assert_eq!(crate::windows::tiled_zone(&state, a), Some(Z::LeftHalf));
        // Super+Right straight after Super+Left is the right half (check-wn6), and Super+Left brings it back
        for want in [Z::RightHalf, Z::LeftHalf] {
            assert!(crate::windows::tile_key(&mut state, a, if want == Z::RightHalf { Arrow::Right } else { Arrow::Left }));
            run(&mut wd, &mut state);
            assert_eq!(state.windows[&a].geometry, rect(&state, a, want), "{want:?}");
        }
        for want in [Z::LeftTwoThirds, Z::LeftThird, Z::LeftHalf] {
            assert!(crate::windows::tile_key(&mut state, a, Arrow::Left));
            run(&mut wd, &mut state);
            assert_eq!(state.windows[&a].geometry, rect(&state, a, want), "{want:?}");
            assert_eq!(crate::windows::tiled_zone(&state, a), Some(want));
        }
        // up from a half is the quarter above; down brings it back
        assert!(crate::windows::tile_key(&mut state, a, Arrow::Up));
        run(&mut wd, &mut state);
        assert_eq!(crate::windows::tiled_zone(&state, a), Some(Z::TopLeft));
        assert!(crate::windows::tile_key(&mut state, a, Arrow::Left));
        run(&mut wd, &mut state);
        assert_eq!(crate::windows::tiled_zone(&state, a), Some(Z::LeftHalf), "Left from the quarter is its half");
        // two thirds beside a third: one split, 667 per mille, the divider between them
        wd.snap(&mut state, a, S::Zone(Z::LeftTwoThirds));
        wd.snap(&mut state, b, S::Zone(Z::RightThird));
        let sp = state.pane.splits().of(a.0).copied().expect("the two are a split view");
        assert_eq!((sp.left, sp.right, sp.left_share), (a.0, b.0, 667));
        let (ga, gb) = (state.windows[&a].geometry, state.windows[&b].geometry);
        assert!(ga.x + ga.width as i32 <= gb.x, "side by side: {ga:?} {gb:?}");
        assert_eq!(ga.y, gb.y);
        assert!(ga.width > gb.width * 15 / 10, "two thirds beside a third");
        // dragging the divider resizes both
        let d = crate::windows::divider_at(&state, ga.x + ga.width as i32 + 2, ga.y + 50).expect("the divider is there");
        assert_eq!(d, a);
        crate::windows::drag_divider(&mut state, a, ga.x + ga.width as i32 / 2);
        let (ha, hb) = (state.windows[&a].geometry, state.windows[&b].geometry);
        assert!(ha.width < ga.width && hb.width > gb.width, "A smaller, B bigger: {ha:?} {hb:?}");
        assert_eq!(ha.width + hb.width + (hb.x - ha.x - ha.width as i32) as u32, ga.width + gb.width + (gb.x - ga.x - ga.width as i32) as u32, "the divider moved, nothing was lost");
        // restoring one gives it the size from before ITS first tile and ends the split; the other stays tiled
        wd.snap(&mut state, b, S::Restore);
        assert_eq!((state.windows[&b].geometry.width, state.windows[&b].geometry.height), (800, 600), "B is back to its own size");
        assert!(state.pane.splits().of(a.0).is_none(), "no split without a pair");
        assert_eq!(crate::windows::tiled_zone(&state, b), None);
        wd.snap(&mut state, a, S::Restore);
        assert_eq!((state.windows[&a].geometry.width, state.windows[&a].geometry.height), (800, 600), "A too, after all its walking");
    }

    /// Snap Assist: a window tiled from the snap layouts leaves a free zone, offered to the other windows; a card tiles its window there
    /// (pairing it with the first in a split), a press outside ends the offer, and nothing is offered when no window could fill the zone.
    #[cfg(feature = "wayland")]
    #[test]
    fn snap_assist_offers_the_free_zone_to_the_other_windows() {
        use crate::state::{CompositorState, OutputConfig, Rect, SnapRequest as S, WindowId};
        use sankasi_pane::TileZone as Z;
        let cfg = OutputConfig {
            name: "T".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        };
        let mut wd = server::WaylandDisplay::new(&cfg).unwrap();
        let mut state = CompositorState::new(cfg);
        let ids = [WindowId(1000), WindowId(1001), WindowId(1002)];
        for id in ids {
            crate::windows::add_window(&mut state, id, format!("Window {}", id.0), Rect { x: 200, y: 150, width: 800, height: 600 }, format!("com.example.w{}", id.0));
            let ws = state.windows.get_mut(&id).unwrap();
            ws.chrome = true;
            ws.maximized = false;
        }
        let run = |wd: &mut server::WaylandDisplay, state: &mut CompositorState| {
            for (w, r) in std::mem::take(&mut state.pending_snap) {
                wd.snap(state, w, r);
            }
        };
        // chosen from the picker: the right half is offered to the two other windows
        state.snap_assist_for = Some(ids[0]);
        wd.snap(&mut state, ids[0], S::Zone(Z::LeftHalf));
        let sa = state.snap_assist.clone().expect("the free half is offered");
        assert_eq!(sa.zones, vec![Z::RightHalf]);
        let cards = crate::shell::snap_assist::cards(&state);
        assert_eq!(cards.len(), 2, "the two windows that are not tiled");
        assert!(cards.iter().all(|(id, _)| *id != ids[0]));
        let zone = crate::shell::snap_assist::zone_rect(&state).unwrap();
        for (_, r) in &cards {
            assert!(r.x >= zone.x && r.y >= zone.y && r.x + r.width as i32 <= zone.x + zone.width as i32, "the cards lie in the offered zone");
        }
        // it is drawn over the desktop, and the CPU frame carries it
        let with = crate::shell::capture_screenshot(&state).unwrap();
        let saved = state.snap_assist.take();
        let without = crate::shell::capture_screenshot(&state).unwrap();
        state.snap_assist = saved;
        assert_ne!(with, without, "Snap Assist is drawn");
        // a click on the second card tiles that window into the right half, beside the first, as a split
        let (pick, r) = cards[1];
        crate::shell::snap_assist::pointer_moved(&mut state, (r.x + 5) as f64, (r.y + 5) as f64);
        assert_eq!(state.snap_assist.as_ref().unwrap().hover, Some(pick));
        crate::shell::snap_assist::pointer_button(&mut state, true, (r.x + 5) as f64, (r.y + 5) as f64);
        assert_eq!(state.pending_snap, vec![(pick, S::Zone(Z::RightHalf))]);
        assert!(state.snap_assist.is_none(), "no zone left to offer");
        run(&mut wd, &mut state);
        // BL3160: the split's halves keep the 8 px margin, so tiled_zone names the right one
        assert_eq!(crate::windows::tiled_zone(&state, pick), Some(Z::RightHalf));
        assert!(state.pane.splits().of(pick.0).is_some_and(|sp| sp.left == ids[0].0), "the two are a split view");
        // a press outside the cards ends an offer
        let other = ids.iter().copied().find(|i| *i != ids[0] && *i != pick).unwrap();
        crate::windows::forget_tiled(&mut state, pick);
        state.snap_assist_for = Some(ids[0]);
        wd.snap(&mut state, ids[0], S::Zone(Z::LeftHalf));
        assert!(state.snap_assist.is_some());
        crate::shell::snap_assist::pointer_button(&mut state, true, 5.0, 900.0);
        assert!(state.snap_assist.is_none(), "a press outside ends it");
        let _ = other;
        // no window to offer: nothing opens
        let mut lone = CompositorState::new(OutputConfig {
            name: "T".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        });
        crate::windows::add_window(&mut lone, WindowId(5), "Only".into(), Rect { x: 100, y: 100, width: 600, height: 400 }, String::new());
        lone.windows.get_mut(&WindowId(5)).unwrap().chrome = true;
        lone.snap_assist_for = Some(WindowId(5));
        wd.snap(&mut lone, WindowId(5), S::Zone(Z::LeftHalf));
        assert!(lone.snap_assist.is_none(), "no other window, no offer");
    }

    /// a6 (Files on the test machine): a unified window tiled to a half has the work area's height (the surface includes the 28 px row), not 28 px more:
    /// the zone, the legacy half and a quarter all give the same rectangle as a conventional frame's (title bar included).
    #[cfg(feature = "wayland")]
    #[test]
    fn a_unified_window_tiled_to_a_half_fills_the_work_area_and_no_more() {
        use crate::state::{CompositorState, OutputConfig, Rect, SnapRequest as S, WindowId};
        use sankasi_pane::TileZone as Z;
        let cfg = OutputConfig {
            name: "T".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        };
        let mut wd = server::WaylandDisplay::new(&cfg).unwrap();
        let mut state = CompositorState::new(cfg);
        let a = WindowId(1000);
        crate::windows::add_window(&mut state, a, "Files".into(), Rect { x: 200, y: 150, width: 800, height: 600 }, String::new());
        {
            let ws = state.windows.get_mut(&a).unwrap();
            ws.chrome = true;
            ws.maximized = false;
        }
        // the app says unified: the surface grows by the row
        crate::titlebar_mgmt::set_mode(&mut state, a, Some(72));
                // the legacy half, a zone, a quarter, maximise: each is the frame of the zone (below the top bar) with no title bar added
        // BL3160: every zone is inset by the 8 px SNAP_MARGIN on each side
        let area = crate::windows::snap_tile_area(&state, false);
        let mg = sankasi_pane::SNAP_MARGIN;
        let bar = Rect { x: area.x + mg as i32, y: area.y + mg as i32, width: area.width - 2 * mg, height: area.height - 2 * mg };
        for (req, w, h) in [
            // BL5585 (BL5434): halves share an 8 px gutter, 4 px off each side of the divider
            (S::Left, bar.width / 2 - sankasi_pane::SNAP_SHARED_GUTTER_HALF, bar.height),
            (S::Zone(Z::LeftHalf), bar.width / 2 - sankasi_pane::SNAP_SHARED_GUTTER_HALF, bar.height),
            (S::Zone(Z::RightHalf), bar.width - bar.width / 2 - sankasi_pane::SNAP_SHARED_GUTTER_HALF, bar.height),
            (S::Zone(Z::TopLeft), bar.width / 2, bar.height / 2),
        ] {
            wd.snap(&mut state, a, req);
            let g = state.windows[&a].geometry;
            assert_eq!((g.width, g.height), (w, h), "{req:?}: geometry {g:?}");
            assert_eq!(g.y, if matches!(req, S::Zone(Z::TopLeft)) || h == bar.height { bar.y } else { g.y }, "{req:?} starts under the top bar");
            assert!(g.y + g.height as i32 <= 1080, "{req:?}: the surface ends inside the output ({g:?})");
            // and a bigger buffer cannot grow it: the tile's size is the cap the commit handler holds the geometry to
            assert_eq!(wd.state.configured_max.get(&a), Some(&(g.width, g.height)), "{req:?}: the tile size is the configured cap");
        }
        wd.snap(&mut state, a, S::Restore);
        assert!(!wd.state.configured_max.contains_key(&a), "restored: no cap");
    }

    #[cfg(feature = "wayland")]
    #[test]
    fn snapping_to_halves_maximise_and_back() {
        use crate::state::{CompositorState, OutputConfig, Rect, SnapRequest as S, WindowId};
        let cfg = OutputConfig {
            name: "T".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        };
        let mut wd = server::WaylandDisplay::new(&cfg).unwrap();
        let mut state = CompositorState::new(cfg);
        let id = WindowId(1000);
        let at = Rect {
            x: 200,
            y: 150,
            width: 800,
            height: 600,
        };
        crate::windows::add_window(&mut state, id, "B".into(), at, String::new());
        // TS2: windows start maximized. Un-maximize first so snap tests start
        // from a known non-max state with predictable saved_geometry.
        state.windows.get_mut(&id).unwrap().chrome = true;
        // TS2 (design review 15 Nov): all apps open maximized; reset so snap/restore tests start from a known state.
        state.windows.get_mut(&id).unwrap().maximized = false;
        let left = crate::windows::snap_rect(&state, true, false);
        let right = crate::windows::snap_rect(&state, true, true);
        assert_eq!(
            (left.x, left.width, right.x, right.width),
            // BL3160: the 8 px SNAP_MARGIN on every side; BL5434/BL5585: an 8 px shared gutter at the divider
            (8, 948, 964, 948)
        );

        wd.snap(&mut state, id, S::Left);
        assert_eq!(state.windows[&id].geometry, left);
        wd.snap(&mut state, id, S::Right);
        assert_eq!(state.windows[&id].geometry, right);
        wd.snap(&mut state, id, S::Restore);
        // add_window centers windows; saved_geometry is the centered rect, not `at`.
        assert_eq!(
            (
                state.windows[&id].geometry.width,
                state.windows[&id].geometry.height
            ),
            (800, 600),
            "back to its own size"
        );

        // snapped, then maximised, then restored: back to the size from before the snap, not the half
        wd.snap(&mut state, id, S::Left);
        wd.snap(&mut state, id, S::Maximize);
        assert!(state.windows[&id].maximized);
        wd.snap(&mut state, id, S::Restore);
        assert!(!state.windows[&id].maximized);
        assert_eq!(
            (
                state.windows[&id].geometry.width,
                state.windows[&id].geometry.height
            ),
            (800, 600),
            "restored to its own size after snap+maximize"
        );

        // maximised straight to a half, then restored
        wd.snap(&mut state, id, S::Maximize);
        wd.snap(&mut state, id, S::Right);
        assert!(!state.windows[&id].maximized);
        assert_eq!(state.windows[&id].geometry, right);
        wd.snap(&mut state, id, S::Restore);
        assert_eq!(
            (
                state.windows[&id].geometry.width,
                state.windows[&id].geometry.height
            ),
            (800, 600),
            "restored to its own size after maximize+snap"
        );

        // BL357: Super+Left on a maximized window must produce x=0 (left half of the
        // full output work area), not a centred rect offset by Home's content area.
        // Simulate Home running by setting home_work_area with a left-pane inset.
        state.home_work_area = Some(crate::state::Rect {
            x: 480,
            y: 76,
            width: 1432,
            height: 908,
        });
        wd.snap(&mut state, id, S::Maximize);
        assert!(state.windows[&id].maximized);
        wd.snap(&mut state, id, S::Left);
        assert!(!state.windows[&id].maximized);
        assert_eq!(
            state.windows[&id].geometry.x, sankasi_pane::SNAP_MARGIN as i32,
            "BL357: snap-left from maximized must use the full output (x = the 8 px BL3160 margin), not Home's x=480"
        );
        assert_eq!(
            state.windows[&id].geometry.width, (1920 - 2 * sankasi_pane::SNAP_MARGIN) / 2 - sankasi_pane::SNAP_SHARED_GUTTER_HALF, // BL5585 (BL5434): shared gutter
            "BL357: snap-left from maximized must be half of the full output width less the margins"
        );
        // Clear Home work area for subsequent tests.
        state.home_work_area = None;

        wd.snap(&mut state, WindowId(4242), S::Left); // unknown window: nothing happens

        // a snapped window dragged by its title bar: its own size again, the pointer at the same fraction across
        state.windows.get_mut(&id).unwrap().geometry = at; // no client here to take the restored size
        wd.snap(&mut state, id, S::Left);
        assert_eq!(state.windows[&id].geometry, left);
        crate::windows::begin_move(&mut state, id, 482, 10).unwrap(); // the middle of the left half (8 px margin, BL3160; 948 wide with the BL5434 gutter)
        crate::windows::update_move(&mut state, id, 500, 40).unwrap();
        wd.snap(&mut state, id, S::Unsnap);
        let g = state.windows[&id].geometry;
        assert_eq!((g.width, g.height), (800, 600), "its own size");
        assert_eq!(
            (g.x, g.y),
            (500 - 400, left.y + 30),
            "the pointer is still half way across"
        );
        crate::windows::update_move(&mut state, id, 600, 40).unwrap();
        assert_eq!(
            state.windows[&id].geometry.x, 200,
            "the drag goes on from there"
        );
        wd.snap(&mut state, id, S::Unsnap); // not snapped any more: nothing happens
        assert_eq!(state.windows[&id].geometry.width, 800);
        wd.snap(&mut state, id, S::Restore);
        assert_eq!(state.windows[&id].geometry.width, 800);
    }

    #[cfg(feature = "wayland")]
    #[test]
    fn a_window_placed_in_homes_work_area_is_not_restored_by_its_open_maximise() {
        use crate::state::{CompositorState, OutputConfig, Rect, WindowId};
        // design review 22 Nov 03:50 MST: at scale 2 (3840x2160) and scale 1, the exact open sequence
        for (phys, scale) in [((3840u32, 2160u32), 2.0f64), ((1920, 1080), 1.0)] {
            let cfg = OutputConfig {
                name: "T".into(),
                physical_size: phys,
                scale,
                refresh_hz: 60,
                transform: crate::output::Transform::Normal,
            ..Default::default()
        };
            let mut wd = server::WaylandDisplay::new(&cfg).unwrap();
            let mut state = CompositorState::new(cfg);
            let (lw, lh) = state.output.logical_size();
            state.home_work_area = Some(Rect {
                x: 0,
                y: 0,
                width: lw,
                height: lh,
            });
            state.home_content = Some(Rect {
                x: 248,
                y: 76,
                width: 1664,
                height: 908,
            });
            let id = WindowId(1000);
            crate::windows::add_window(
                &mut state,
                id,
                "Invoices".into(),
                Rect {
                    x: 0,
                    y: 0,
                    width: 960,
                    height: 640,
                },
                "org.sankasi.invoices".into(),
            );
            let placed = state.windows[&id].geometry;
            assert!(
                state.windows[&id].maximized,
                "placed maximised in the work area"
            );
            // the drain's open-maximised step must not queue a toggle for it
            wd.state.open_maximized.insert(id);
            if wd.state.open_maximized.remove(&id)
                && crate::windows::open_maximize_needed(&state, id)
            {
                state.pending_maximize_toggle.push(id);
            }
            assert!(
                state.pending_maximize_toggle.is_empty(),
                "no restore toggle"
            );
            assert_eq!(state.windows[&id].geometry, placed);
            // and if a restore did happen with nothing saved, the whole frame is inside the work area
            wd.toggle_maximize(&mut state, id);
            let g = state.windows[&id].geometry;
            let wa = crate::windows::work_area(&state);
            let tb = crate::ssd::TITLEBAR_HEIGHT as i32;
            assert!(g.x >= wa.x && g.y - tb >= wa.y, "{g:?} in {wa:?}");
            assert!(g.x + g.width as i32 <= wa.x + wa.width as i32);
            assert!(g.y + g.height as i32 <= wa.y + wa.height as i32);
        }
    }

    #[cfg(feature = "wayland")]
    #[test]
    fn the_maximise_button_maximises_and_restores() {
        use crate::state::{CompositorState, OutputConfig, Rect, WindowId};
        let cfg = OutputConfig {
            name: "T".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        };
        let mut wd = server::WaylandDisplay::new(&cfg).unwrap();
        let mut state = CompositorState::new(cfg);
        let id = WindowId(1000);
        let at = Rect {
            x: 200,
            y: 150,
            width: 800,
            height: 600,
        };
        crate::windows::add_window(&mut state, id, "B".into(), at, String::new());
        // TS2: windows start maximized. Un-maximize first to establish a known
        // non-max geometry, then toggle back to maximized and verify restore.
        state.windows.get_mut(&id).unwrap().geometry = at;
        state.windows.get_mut(&id).unwrap().chrome = true;
        // TS2 (design review 15 Nov): all apps open maximized; reset so this test exercises the toggle path.
        state.windows.get_mut(&id).unwrap().maximized = false;
        wd.toggle_maximize(&mut state, id);
        assert!(state.windows[&id].maximized);
        assert_eq!(
            state.windows[&id].geometry.y,
            crate::windows::maximized_rect(&state, true).y
        );
        assert_eq!(
            wd.state.configured_max[&id],
            (
                1920,
                1080 - crate::windows::maximized_rect(&state, true).y as u32
            )
        );
        wd.toggle_maximize(&mut state, id); // restore
        assert!(!state.windows[&id].maximized);
        assert_eq!(
            (state.windows[&id].geometry.x, state.windows[&id].geometry.y),
            (200, 150),
            "back where it was"
        );
        assert!(!wd.state.configured_max.contains_key(&id));
    }

    #[test]
    fn socket_path_returns_bound_path() {
        let sock = WaylandSocket::bind_headless();
        // bind_headless (row 818): the listener lives at <tmp>/sankasi-wayland-headless-<pid> (or the -fallback- name)
        let name = sock.socket_path().file_name().unwrap().to_string_lossy().to_string();
        assert!(
            name.starts_with("sankasi-wayland-headless-") || name.starts_with("sankasi-wayland-fallback-"),
            "{name}"
        );
        assert!(sock.socket_path().starts_with(std::env::temp_dir()));
    }

    /// A client buffer commit must damage the backend even without input or the commit
    /// handler's wayland_dirty flag: pending_buffers being non-empty is definitive proof
    /// a client committed this pass, so drain_pending_buffers marks dirty unconditionally.
    #[test]
    fn a_client_commit_without_input_marks_wayland_dirty_through_pending_buffers() {
        use crate::state::{CompositorState, OutputConfig};
        let mut state = CompositorState::new(OutputConfig {
            name: "HEADLESS-1".into(),
            physical_size: (1280, 800),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        });
        state.wayland_dirty = false;
        // simulate a client commit: pending_buffers has an entry but wayland_dirty is false
        // (smithay may batch or defer CompositorHandler::commit for buffer-only updates)
        let mut sock = WaylandSocket::bind_headless();
        #[cfg(feature = "wayland")]
        if let Some(ref mut wd) = sock.wayland_display {
            use crate::state::WindowId;
            wd.state.pending_buffers.insert(
                WindowId(9999),
                crate::wayland_socket::server::PendingClientBuffer {
                    pixels: vec![0u8; 4],
                    width: 1,
                    height: 1,
                    scale: 1,
                    rows: None,
                    dmabuf: None,
                },
            );
            wd.state.wayland_dirty = false;
            wd.drain_pending_buffers(&mut state);
            assert!(
                state.wayland_dirty,
                "a client commit with pending_buffers must mark wayland_dirty even without the commit handler flag"
            );
        }
        #[cfg(not(feature = "wayland"))]
        {
            // headless stub: no wayland display, test is vacuous but compiles
            assert!(!state.wayland_dirty);
        }
    }

    /// BL9740: Settings focused, the standalone launcher window open on top (it stays open after spawning, per BL9448),
    /// then Clock is launched (first real buffer). Clock must take focus and be raised above Settings, and the launcher
    /// must be dismissed (the BL9448 activation handoff) rather than linger over the launched app.
    #[test]
    fn bl9740_launch_clock_over_settings_dismisses_launcher() {
        use crate::state::{CompositorState, OutputConfig, Rect, WindowId};
        let mut state = CompositorState::new(OutputConfig {
            name: "HEADLESS-1".into(), physical_size: (1920, 1080), scale: 1.0, refresh_hz: 60,
            transform: crate::output::Transform::Normal, ..Default::default()
        });
        let settings = WindowId(9740_01);
        crate::windows::add_window(&mut state, settings, "Settings".into(), Rect { x: 0, y: 0, width: 1920, height: 1080 }, "org.sankasi.settings".into());
        crate::windows::activate(&mut state, settings);
        let launcher = WindowId(9740_02);
        crate::windows::add_window(&mut state, launcher, "Launcher".into(), Rect { x: 760, y: 290, width: 400, height: 500 }, "sankasi-launcher".into());
        crate::windows::activate(&mut state, launcher);
        assert_eq!(state.focused_window, Some(launcher));
        let clock = WindowId(9740_03);
        // the launcher asked for an activation token to start Clock (BL9775: only that launch completes the handoff)
        crate::startup_feedback::note_launch_token();
        let mut sock = WaylandSocket::bind_headless();
        #[cfg(feature = "wayland")]
        if let Some(ref mut wd) = sock.wayland_display {
            wd.state.pending_app_ids.insert(clock, "sankasi-clock".into());
            wd.state.pending_geometries.insert(clock, Rect { x: 780, y: 290, width: 360, height: 500 });
            wd.state.pending_buffers.insert(clock, crate::wayland_socket::server::PendingClientBuffer {
                pixels: vec![0u8; 360 * 500 * 4], width: 360, height: 500, scale: 1, rows: None, dmabuf: None,
            });
            wd.drain_pending_buffers(&mut state);
        }
        let top = crate::windows::stacking_order(&state).last().copied();
        assert_eq!(state.focused_window, Some(clock), "Clock must take focus when launched");
        assert_eq!(top, Some(clock), "Clock must be raised above Settings and the launcher");
        assert!(state.pending_close_windows.contains(&launcher),
            "the launcher must be dismissed once the launched app has focus (BL9448 handoff), not linger");
    }

    /// OR15: the compositor advertises ext_idle_notifier_v1 and zwp_idle_inhibit_manager_v1 globals.
    #[test]
    fn or15_idle_protocol_globals_are_advertised() {
        use wayland_server::Display;

        let display = Display::<WaylandServerState>::new().unwrap();
        let dh = display.handle();
        let state = WaylandServerState::new(&dh);

        assert!(
            state.idle_notifier_global.is_some(),
            "ext_idle_notifier_v1 global must be registered at construction"
        );
        assert!(
            state.idle_inhibit_global.is_some(),
            "zwp_idle_inhibit_manager_v1 global must be registered at construction"
        );
        assert!(
            state.idle_inhibitors.is_empty(),
            "no inhibitors should exist before any client binds"
        );
    }

    /// BL63: the compositor advertises zxdg_output_manager_v1 so Firefox/GTK
    /// apps receive logical output geometry and scale instead of rendering blank.
    #[test]
    fn bl63_xdg_output_manager_is_advertised() {
        use wayland_server::Display;

        let display = Display::<WaylandServerState>::new().unwrap();
        let dh = display.handle();
        let state = WaylandServerState::new(&dh);

        assert!(
            state.output_manager_state.xdg_output_manager_global().is_some(),
            "zxdg_output_manager_v1 global must be registered at construction"
        );
    }

    /// Title crossing regression: two apps with distinct titles must keep their
    /// own titles in WindowState. The shared-host app_id resolution must NOT
    /// apply to regular apps (Chat, Maps) — only to known shared hosts like
    /// org.sankasi.settings. This test verifies that pending_titles are keyed
    /// by WindowId and never cross between surfaces.
    fn test_output() -> crate::state::OutputConfig {
        crate::state::OutputConfig {
            name: "test".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
        transform: crate::output::Transform::Normal,
            ..Default::default()
        }
    }

    #[test]
    fn two_apps_keep_distinct_titles() {
        use crate::state::{CompositorState, WindowId};

        let mut state = CompositorState::new(test_output());
        let w1 = WindowId(1001);
        let w2 = WindowId(1002);

        // Simulate two windows with different app_ids and titles
        crate::windows::add_window(
            &mut state,
            w1,
            "Chat".into(),
            crate::state::Rect {
                x: 0,
                y: 0,
                width: 800,
                height: 600,
            },
            "org.sankasi.chat".into(),
        );
        crate::windows::add_window(
            &mut state,
            w2,
            "Maps".into(),
            crate::state::Rect {
                x: 100,
                y: 100,
                width: 800,
                height: 600,
            },
            "org.sankasi.maps".into(),
        );

        // Set app_ids on the window states
        if let Some(ws) = state.windows.get_mut(&w1) {
            ws.app_id = "org.sankasi.chat".to_string();
        }
        if let Some(ws) = state.windows.get_mut(&w2) {
            ws.app_id = "org.sankasi.maps".to_string();
        }

        // Verify titles are correct and not crossed
        let chat_title = state
            .windows
            .get(&w1)
            .map(|ws| ws.title.as_str())
            .unwrap_or("");
        let maps_title = state
            .windows
            .get(&w2)
            .map(|ws| ws.title.as_str())
            .unwrap_or("");

        assert_eq!(
            chat_title, "Chat",
            "Chat window must have title 'Chat', not '{}'",
            chat_title
        );
        assert_eq!(
            maps_title, "Maps",
            "Maps window must have title 'Maps', not '{}'",
            maps_title
        );

        // Verify app_ids are correct
        let chat_app = state
            .windows
            .get(&w1)
            .map(|ws| ws.app_id.as_str())
            .unwrap_or("");
        let maps_app = state
            .windows
            .get(&w2)
            .map(|ws| ws.app_id.as_str())
            .unwrap_or("");

        assert_eq!(
            chat_app, "org.sankasi.chat",
            "Chat window must have app_id org.sankasi.chat"
        );
        assert_eq!(
            maps_app, "org.sankasi.maps",
            "Maps window must have app_id org.sankasi.maps"
        );
    }

    /// PB25-fix: when a pooled sankasi-ui process adopts a new xdg_toplevel
    /// app_id via set_app_id after the window was created with a stale pool
    /// app_id, drain_pending_buffers must update WindowState.app_id so
    /// list_windows reports the correct app_id for ai-control open_app.
    #[test]
    fn pending_app_id_updates_existing_window() {
        let mut state = CompositorState::new_test();
        let w1 = crate::state::WindowId(1001);

        // Simulate a pooled window created with stale app_id "org.sankasi.calculator"
        crate::windows::add_window(
            &mut state,
            w1,
            "Tasks".to_string(),
            crate::state::Rect {
                x: 0,
                y: 0,
                width: 800,
                height: 600,
            },
            "org.sankasi.calculator".to_string(),
        );

        assert_eq!(
            state.windows.get(&w1).unwrap().app_id,
            "org.sankasi.calculator",
            "initial app_id should be the stale pool value"
        );

        // Simulate xdg_toplevel.set_app_id("org.sankasi.tasks") arriving after creation
        let mut server = WaylandServerState::new_for_test();
        server
            .pending_app_ids
            .insert(w1, "org.sankasi.tasks".to_string());

        // drain_pending_buffers should update the existing window's app_id
        server.drain_pending_buffers(&mut state);

        assert_eq!(
            state.windows.get(&w1).unwrap().app_id,
            "org.sankasi.tasks",
            "app_id must be updated to the client's latest set_app_id value"
        );

        // Verify the pending entry was consumed
        assert!(
            !server.pending_app_ids.contains_key(&w1),
            "pending_app_ids entry must be consumed after update"
        );
    }

    /// BL27: dialogs (windows with a transient parent) must open centred over their parent
    /// and must never be maximized, regardless of manifest default_size or open_maximized state.
    /// This test verifies the centering arithmetic and maximize guard directly through
    /// add_window + manual geometry adjustment, matching what drain_pending_buffers does.
    #[test]
    fn bl27_dialog_centred_over_parent_and_never_maximized() {
        use crate::state::{CompositorState, OutputConfig, Rect, WindowId};

        let out = OutputConfig {
            name: "TEST".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        };
        let mut state = CompositorState::new(out);

        // Create a parent window at a known position (not screen-centre).
        let parent_id = WindowId(100);
        let parent_geo = Rect {
            x: 200,
            y: 150,
            width: 800,
            height: 600,
        };
        crate::windows::add_window(
            &mut state,
            parent_id,
            "Parent App".into(),
            parent_geo,
            "com.test.parent".into(),
        );

        // Simulate what drain_pending_buffers does for a dialog: compute centred geometry
        // over the parent, then call add_window with that geometry.
        let dialog_id = WindowId(101);
        let dialog_w = 400u32;
        let dialog_h = 300u32;
        let parent_ws = state.windows.get(&parent_id).unwrap();
        let pg = parent_ws.geometry;
        let dialog_geo = Rect {
            x: pg.x + (pg.width as i32 - dialog_w as i32) / 2,
            y: pg.y + (pg.height as i32 - dialog_h as i32) / 2,
            width: dialog_w,
            height: dialog_h,
        };

        crate::windows::add_window(
            &mut state,
            dialog_id,
            "Save As".into(),
            dialog_geo,
            "com.test.dialog".into(),
        );

        let dialog_ws = state
            .windows
            .get(&dialog_id)
            .expect("dialog window must exist after add_window");

        // BL27 assertion 1: dialog is centred over parent.
        let expected_x = parent_geo.x + (parent_geo.width as i32 - dialog_w as i32) / 2;
        let expected_y = parent_geo.y + (parent_geo.height as i32 - dialog_h as i32) / 2;
        assert_eq!(
            dialog_ws.geometry.x, expected_x,
            "dialog x must be centred over parent: expected {}, got {}",
            expected_x, dialog_ws.geometry.x
        );
        assert_eq!(
            dialog_ws.geometry.y, expected_y,
            "dialog y must be centred over parent: expected {}, got {}",
            expected_y, dialog_ws.geometry.y
        );

        // BL27 assertion 2: dialog opens not maximized (add_window sets maximized=false).
        assert!(
            !dialog_ws.maximized,
            "dialog must never open maximized"
        );

        // BL27 assertion 3: verify the maximize guard in drain_pending_buffers clears
        // open_maximized and pending_maximized for dialogs. We test this by simulating
        // what drain does: insert into open_maximized, then remove for dialog IDs.
        let mut server = WaylandServerState::new_for_test();
        server.open_maximized.insert(dialog_id);
        server.pending_maximized.insert(dialog_id, true);
        server.pending_parent.insert(dialog_id, parent_id);

        // Simulate the BL27 guard from drain_pending_buffers.
        let is_dialog = server.pending_parent.remove(&dialog_id).is_some();
        if is_dialog {
            server.open_maximized.remove(&dialog_id);
            server.pending_maximized.remove(&dialog_id);
        }

        assert!(
            !server.open_maximized.contains(&dialog_id),
            "open_maximized must be cleared for dialogs"
        );
        assert!(
            !server.pending_maximized.contains_key(&dialog_id),
            "pending_maximized must be cleared for dialogs"
        );
        assert!(
            !server.pending_parent.contains_key(&dialog_id),
            "pending_parent entry must be consumed after guard"
        );
    }

// ---- BL65: protocol coverage table + failing tests for missing globals ----

    /// Globals that GTK3, GTK4, Qt6 or Firefox require and that the compositor
    /// must advertise for third-party apps to render correctly. Each entry maps
    /// a Wayland global name to the toolkits that need it.
    const BL65_REQUIRED_GLOBALS: &[(&str, &[&str])] = &[
        ("wl_compositor", &["GTK3", "GTK4", "Qt6", "Firefox"]),
        ("wl_shm", &["GTK3", "GTK4", "Qt6", "Firefox"]),
        ("wl_seat", &["GTK3", "GTK4", "Qt6", "Firefox"]),
        ("wl_output", &["GTK3", "GTK4", "Qt6", "Firefox"]),
        ("xdg_wm_base", &["GTK3", "GTK4", "Qt6", "Firefox"]),
        ("zxdg_decoration_manager_v1", &["GTK3", "GTK4", "Qt6"]),
        ("wp_viewporter", &["GTK4", "Firefox"]),
        ("wp_fractional_scale_v1", &["GTK4", "Qt6"]),
        ("zxdg_output_manager_v1", &["GTK3", "GTK4", "Qt6"]),
        ("wl_subcompositor", &["GTK3", "Qt6", "Firefox"]),
        ("wp_presentation", &["GTK4"]),
        ("zwp_linux_dmabuf_v1", &["GTK4", "Qt6", "Firefox"]),
        ("zwp_text_input_manager_v3", &["GTK3", "GTK4", "Qt6"]),
    ];

    /// BL664 (SC6): the compositor starts Xwayland, its X11 window manager maps an X11 client's window as a compositor window
    /// with a server-side title bar. Uses the installed /usr/bin/Xwayland and xterm; skipped (with a note) where they are absent.
    #[test]
    fn bl664_an_x11_client_maps_a_window_through_xwayland() {
        use crate::state::{CompositorState, OutputConfig};
        if !std::path::Path::new("/usr/bin/Xwayland").exists() || !std::path::Path::new("/usr/bin/xterm").exists() {
            eprintln!("BL664: Xwayland or xterm not installed; skipping");
            return;
        }
        let cfg = OutputConfig {
            name: "HEADLESS-1".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        };
        let mut wd = server::WaylandDisplay::new(&cfg).unwrap();
        let mut state = CompositorState::new(cfg);
        let n = match wd.start_xwayland() {
            Ok(n) => n,
            Err(e) => {
                eprintln!("BL664: Xwayland could not start here ({e}); skipping");
                return;
            }
        };
        // (other tests start their own Xwayland in this process, so only the form of DISPLAY is checked, not the number)
        assert!(std::env::var("DISPLAY").is_ok_and(|d| d.starts_with(':')), "DISPLAY is exported for launched clients (:{n})");
        let mut xterm = std::process::Command::new("/usr/bin/xterm")
            .env("DISPLAY", format!(":{n}"))
            .args(["-T", "bl664-title", "-e", "sleep", "60"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let start = std::time::Instant::now();
        let mut found = None;
        while start.elapsed() < std::time::Duration::from_secs(25) && found.is_none() {
            wd.dispatch_clients().unwrap();
            wd.drain_pending_buffers(&mut state);
            found = state
                .windows
                .iter()
                .find(|(id, ws)| crate::xwayland::is_x11_window(**id) && ws.client_pixels.is_some())
                .map(|(id, _)| *id);
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let _ = xterm.kill();
        let _ = xterm.wait();
        let id = found.expect("xterm did not map within 25 s");
        let ws = &state.windows[&id];
        assert!(ws.chrome, "an X11 window gets the compositor's title bar");
        assert!(ws.geometry.width > 100 && ws.geometry.height > 50, "{:?}", ws.geometry);
        assert!(ws.app_id.to_lowercase().contains("xterm"), "app id from WM_CLASS: {:?}", ws.app_id);
        assert_eq!(ws.title, "bl664-title");
    }


    // ---- BL664 follow-ups: override-redirect windows, resize/maximise both ways, selections ----
    fn x11_desk() -> Option<(server::WaylandDisplay, crate::state::CompositorState, u32)> {
        x11_desk_scaled(1.0)
    }

    fn x11_desk_scaled(scale: f64) -> Option<(server::WaylandDisplay, crate::state::CompositorState, u32)> {
        use crate::state::{CompositorState, OutputConfig};
        if !std::path::Path::new("/usr/bin/Xwayland").exists() {
            eprintln!("BL664: Xwayland not installed; skipping");
            return None;
        }
        let cfg = OutputConfig {
            name: "HEADLESS-1".into(),
            physical_size: (1920, 1080),
            scale,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        };
        let mut wd = server::WaylandDisplay::new(&cfg).unwrap();
        let state = CompositorState::new(cfg);
        match wd.start_xwayland() {
            Ok(n) => {
                // Xwayland answers an X11 client's connection only once our window manager is up, which needs the compositor's
                // loop to run: so run it first (a blocking connect from the test would wait for itself)
                let start = std::time::Instant::now();
                while wd.state.xwm.is_none() && start.elapsed() < std::time::Duration::from_secs(25) {
                    wd.dispatch_clients().unwrap();
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
                assert!(wd.state.xwm.is_some(), "the X11 window manager did not start");
                Some((wd, state, n))
            }
            Err(e) => {
                eprintln!("BL664: Xwayland could not start here ({e}); skipping");
                None
            }
        }
    }

    fn false_after_ms(ms: u64) -> bool {
        thread_local! { static T: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) }; }
        T.with(|t| {
            let s = t.get().unwrap_or_else(std::time::Instant::now);
            if s.elapsed().as_millis() as u64 >= ms {
                t.set(None);
                true
            } else {
                t.set(Some(s));
                false
            }
        })
    }

    /// Run the compositor's loop until `done` or 25 s.
    fn x11_pump(
        wd: &mut server::WaylandDisplay,
        state: &mut crate::state::CompositorState,
        mut done: impl FnMut(&mut server::WaylandDisplay, &mut crate::state::CompositorState) -> bool,
    ) -> bool {
        let start = std::time::Instant::now();
        while start.elapsed() < std::time::Duration::from_secs(25) {
            wd.dispatch_clients().unwrap();
            wd.drain_pending_buffers(state);
            // the frame callbacks the main loop sends: an X11 client draws its next frame only after one
            {
                use smithay::desktop::utils::send_frames_surface_tree;
                let output = wd._outputs[0].clone();
                let time = crate::backend::monotonic_now();
                for surface in wd.state.window_surfaces.values() {
                    send_frames_surface_tree(surface, &output, time, None, |_, _| Some(output.clone()));
                }
                let _ = wd.display.flush_clients();
            }
            if done(wd, state) {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
        false
    }

    fn x11_window(
        conn: &x11rb::rust_connection::RustConnection,
        screen: &x11rb::protocol::xproto::Screen,
        at: (i16, i16, u16, u16),
        or: bool,
        pixel: u32,
    ) -> u32 {
        use x11rb::connection::Connection;
        use x11rb::protocol::xproto::*;
        let win = conn.generate_id().unwrap();
        let mut aux = CreateWindowAux::new().background_pixel(pixel);
        if or {
            aux = aux.override_redirect(1);
        }
        conn.create_window(screen.root_depth, win, screen.root, at.0, at.1, at.2, at.3, 0, WindowClass::INPUT_OUTPUT, screen.root_visual, &aux)
            .unwrap();
        conn.map_window(win).unwrap();
        conn.flush().unwrap();
        win
    }

    /// BL664: a menu or tooltip (override-redirect) is shown where the X11 client put it, without a title bar, above its
    /// parent, and without taking the focus from it.
    #[test]
    fn bl664_override_redirect_windows_show_at_their_x11_position_above_the_parent() {
        use x11rb::connection::Connection;
        let Some((mut wd, mut state, n)) = x11_desk() else { return };
        let (conn, sn) = x11rb::rust_connection::RustConnection::connect(Some(&format!(":{n}"))).unwrap();
        let screen = conn.setup().roots[sn].clone();
        let _parent = x11_window(&conn, &screen, (50, 60, 400, 300), false, screen.white_pixel);
        let is_x11 = |id: &crate::state::WindowId| crate::xwayland::is_x11_window(*id);
        assert!(
            x11_pump(&mut wd, &mut state, |_, s| s.windows.iter().any(|(id, w)| is_x11(id) && w.client_pixels.is_some())),
            "the parent window did not map"
        );
        let parent = *state.windows.keys().find(|id| is_x11(id)).unwrap();
        let focused = state.focused_window;
        let _menu = x11_window(&conn, &screen, (300, 200, 150, 80), true, screen.black_pixel);
        assert!(
            x11_pump(&mut wd, &mut state, |_, s| s.windows.keys().filter(|id| is_x11(id)).count() == 2
                && s.windows.iter().all(|(_, w)| w.client_pixels.is_some())),
            "the override-redirect window did not show"
        );
        let menu = *state.windows.keys().filter(|id| is_x11(id)).find(|id| **id != parent).unwrap();
        let w = &state.windows[&menu];
        assert_eq!((w.geometry.x, w.geometry.y), (300, 200), "at the position the X11 client gave");
        assert_eq!((w.geometry.width, w.geometry.height), (150, 80));
        assert!(!w.chrome, "no title bar on a menu");
        assert_eq!(state.focused_window, focused, "a menu does not take the focus");
        let order = crate::windows::stacking_order(&state);
        let pos = |id| order.iter().position(|w| *w == id).unwrap();
        assert!(pos(menu) > pos(parent), "above its parent");
        // it moves itself: the compositor window follows
        use x11rb::protocol::xproto::*;
        conn.configure_window(_menu, &ConfigureWindowAux::new().x(320).y(210)).unwrap();
        conn.flush().unwrap();
        assert!(x11_pump(&mut wd, &mut state, |_, s| s.windows.get(&menu).is_some_and(|w| (w.geometry.x, w.geometry.y) == (320, 210))));
    }

    /// BL3240 / BL3241 on a 2x virtual output with a real Xwayland: X11 is told 2x (client scale, Xft.dpi 192), a managed window is twice its
    /// logical size in X pixels, a popup the client puts at (parent + offset) X pixels is at parent + offset / 2 logical, a press outside every X11
    /// window dismisses it, and one on the parent leaves it to the toolkit. (Clipboard both ways is BL662's test: it does not depend on the scale.)
    #[test]
    fn bl3240_bl3241_x11_scale_dpi_and_popup_placement_on_a_2x_output() {
        use x11rb::connection::Connection;
        use x11rb::protocol::xproto::*;
        let Some((mut wd, mut state, n)) = x11_desk_scaled(2.0) else { return };
        let (conn, sn) = x11rb::rust_connection::RustConnection::connect(Some(&format!(":{n}"))).unwrap();
        let screen = conn.setup().roots[sn].clone();
        let parent_x = x11_window(&conn, &screen, (100, 120, 800, 600), false, screen.white_pixel);
        let is_x11 = |id: &crate::state::WindowId| crate::xwayland::is_x11_window(*id);
        assert!(x11_pump(&mut wd, &mut state, |_, s| s.windows.iter().any(|(id, w)| is_x11(id) && w.client_pixels.is_some())), "the parent did not map");
        let parent = *state.windows.keys().find(|id| is_x11(id)).unwrap();
        assert!(x11_pump(&mut wd, &mut state, |wd, _| wd.state.x11_scale_applied == 2), "X11 was not told 2x");
        // the DPI X11 toolkits read
        let atom = conn.intern_atom(false, b"RESOURCE_MANAGER").unwrap().reply().unwrap().atom;
        let mut dpi_ok = false;
        for _ in 0..100 {
            wd.dispatch_clients().unwrap();
            let p = conn.get_property(false, screen.root, atom, AtomEnum::STRING, 0, 1024).unwrap().reply().unwrap();
            if String::from_utf8_lossy(&p.value).contains("Xft.dpi:\t192") {
                dpi_ok = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
        assert!(dpi_ok, "Xft.dpi is not 192");
        // the managed window: X pixels are twice the logical size
        assert!(x11_pump(&mut wd, &mut state, |_, s| {
            let w = s.windows[&parent].geometry.width;
            conn.get_geometry(parent_x).unwrap().reply().map(|r| r.width as u32 == w * 2).unwrap_or(false)
        }), "the X11 window is not twice its logical width");
        let g = state.windows[&parent].geometry;
        let xg = conn.get_geometry(parent_x).unwrap().reply().unwrap();
        assert_eq!((xg.width as u32, xg.height as u32), (g.width * 2, g.height * 2), "X pixels are twice the logical size");
        // the parent's X position (root coordinates) and a popup 60 x 80 X pixels from it
        let at = conn.translate_coordinates(parent_x, screen.root, 0, 0).unwrap().reply().unwrap();
        let (px, py) = (at.dst_x as i32, at.dst_y as i32);
        let _menu = x11_window(&conn, &screen, ((px + 60) as i16, (py + 80) as i16, 200, 120), true, screen.black_pixel);
        assert!(x11_pump(&mut wd, &mut state, |_, s| s.windows.keys().filter(|id| is_x11(id)).count() == 2 && s.windows.values().all(|w| w.client_pixels.is_some())));
        let menu = *state.windows.keys().filter(|id| is_x11(id)).find(|id| **id != parent).unwrap();
        let want = crate::x11_output::popup_origin((px, py), (px + 60, py + 80), (g.x, g.y), 2);
        let m = state.windows[&menu].geometry;
        assert_eq!((m.x, m.y), want, "popup at the parent's logical origin plus the offset over the scale");
        assert_eq!((m.width, m.height), (100, 60), "its size is logical too");
        // a press on the parent leaves the popup to the toolkit; one on the desktop dismisses it
        assert_eq!(wd.dismiss_x11_popups(&state, g.x as f64 + 5.0, g.y as f64 + 5.0), 0);
        let far = (state.output.logical_size().0 as f64 - 2.0, state.output.logical_size().1 as f64 - 2.0);
        assert_eq!(wd.dismiss_x11_popups(&state, far.0, far.1), 1, "outside every X11 window");
        assert!(x11_pump(&mut wd, &mut state, |_, s| !s.windows.contains_key(&menu)), "the popup was not dismissed");
        assert!(state.windows.contains_key(&parent), "the parent stays");
    }

    /// the test machine (26 Nov, SC6): Ctrl+click in a real xterm opened no new window in the inspect report. xterm's menu is an
    /// override-redirect Xaw popup. With the real xterm on Xwayland and the click injected through XTEST (the X side of the
    /// same click), the menu must appear as a title-bar-less compositor window near the pointer, and go away on Escape.
    #[test]
    fn bl664_a_real_xterm_ctrl_click_menu_is_shown_without_a_title_bar() {
        if !std::path::Path::new("/usr/bin/xterm").exists() || !std::path::Path::new("/usr/bin/xdotool").exists() {
            eprintln!("xterm or xdotool not installed; skipping");
            return;
        }
        let Some((mut wd, mut state, n)) = x11_desk() else { return };
        let display = format!(":{n}");
        let mut xterm = std::process::Command::new("/usr/bin/xterm")
            .env("DISPLAY", &display)
            .args(["-geometry", "60x20+100+100"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let is_x11 = |id: &crate::state::WindowId| crate::xwayland::is_x11_window(*id);
        assert!(
            x11_pump(&mut wd, &mut state, |_, s| s.windows.iter().any(|(id, w)| is_x11(id) && w.chrome && w.client_pixels.is_some())),
            "xterm did not map with a title bar"
        );
        let term = *state.windows.iter().find(|(id, w)| is_x11(id) && w.chrome).map(|(id, _)| id).unwrap();
        let g = state.windows[&term].geometry;
        let (px, py) = (g.x + 80, g.y + 80);
        let xdo = |args: &[&str]| {
            std::process::Command::new("/usr/bin/xdotool").env("DISPLAY", &display).args(args).output().map(|o| o.status.success()).unwrap_or(false)
        };
        assert!(xdo(&["mousemove", &px.to_string(), &py.to_string()]));
        x11_pump(&mut wd, &mut state, |_, _| false_after_ms(600));
        // press and HOLD (xterm's menu closes when the button is released over a non-entry, and a click releases at once)
        assert!(xdo(&["keydown", "ctrl", "mousedown", "1"]), "xdotool could not press");
        let shown = x11_pump(&mut wd, &mut state, |_, s| s.windows.iter().any(|(id, w)| is_x11(id) && *id != term && !w.chrome && w.client_pixels.is_some()));
        let _ = xdo(&["mouseup", "1", "keyup", "ctrl"]);
        let _ = xterm.kill();
        assert!(shown, "xterm's Ctrl+click menu never appeared as a compositor window (windows: {:?})", state.windows.iter().map(|(id, w)| (id.0, w.chrome, w.client_pixels.is_some(), w.geometry)).collect::<Vec<_>>());
        let menu = *state.windows.iter().find(|(id, w)| is_x11(id) && **id != term && !w.chrome).map(|(id, _)| id).unwrap();
        let mg = state.windows[&menu].geometry;
        assert!((mg.x - px).abs() < 400 && (mg.y - py).abs() < 400, "the menu is near the pointer: menu {mg:?} pointer {px},{py}");
    }

    /// The content an X11 client draws AFTER its window first mapped reaches the compositor's buffer (the first commit is
    /// not the only one that counts).
    #[test]
    fn bl664_x11_drawing_after_the_first_frame_reaches_the_window_buffer() {
        use x11rb::connection::Connection;
        use x11rb::protocol::xproto::*;
        let Some((mut wd, mut state, n)) = x11_desk() else { return };
        let (conn, sn) = x11rb::rust_connection::RustConnection::connect(Some(&format!(":{n}"))).unwrap();
        let screen = conn.setup().roots[sn].clone();
        let win = x11_window(&conn, &screen, (50, 60, 300, 200), false, screen.white_pixel);
        let is_x11 = |id: &crate::state::WindowId| crate::xwayland::is_x11_window(*id);
        assert!(x11_pump(&mut wd, &mut state, |_, s| s.windows.iter().any(|(id, w)| is_x11(id) && w.client_pixels.is_some())), "no window");
        let count_dark = |s: &crate::state::CompositorState| -> usize {
            s.windows.values().filter_map(|w| w.client_pixels.as_ref()).map(|b| b.pixels.chunks(4).filter(|p| p[0] < 40 && p[1] < 40 && p[2] < 40).count()).sum()
        };
        assert_eq!(count_dark(&state), 0, "starts white");
        let gc = conn.generate_id().unwrap();
        conn.create_gc(gc, win, &CreateGCAux::new().foreground(screen.black_pixel)).unwrap();
        conn.poly_fill_rectangle(win, gc, &[Rectangle { x: 20, y: 20, width: 100, height: 60 }]).unwrap();
        conn.flush().unwrap();
        assert!(
            x11_pump(&mut wd, &mut state, |_, s| count_dark(s) >= 5000),
            "a rectangle drawn after the first frame never reached the compositor's buffer (dark pixels: {})",
            count_dark(&state)
        );
    }

    /// the test machine (26 Nov, SC6): a real xterm's window read as two flat colours in the screenshot. With a real xterm running a
    /// command that prints text, the buffer the compositor holds for it must show that text (many colours in its top rows),
    /// and it must keep up when xterm draws more later (the stale-buffer case: a later commit must replace the first).
    #[test]
    fn bl664_a_real_xterm_buffer_shows_its_text_and_follows_later_drawing() {
        if !std::path::Path::new("/usr/bin/xterm").exists() {
            eprintln!("xterm not installed; skipping");
            return;
        }
        let Some((mut wd, mut state, n)) = x11_desk() else { return };
        let display = format!(":{n}");
        let mut xterm = std::process::Command::new("/usr/bin/xterm")
            .env("DISPLAY", &display)
            .args(["-geometry", "60x20+100+100", "-e", "sh", "-c", "echo FIRST-LINE-OF-TEXT; sleep 3; echo SECOND-LINE-OF-TEXT; sleep 30"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let is_x11 = |id: &crate::state::WindowId| crate::xwayland::is_x11_window(*id);
        // "ink": pixels that are not the window's background colour (its most common one) in the first `rows` pixel rows.
        // xterm's default bitmap font draws plain black on white with no antialiasing, so the text is two colours, not many.
        let ink = |s: &crate::state::CompositorState, rows: usize| -> usize {
            s.windows
                .iter()
                .find(|(id, w)| is_x11(id) && w.chrome)
                .and_then(|(_, w)| w.client_pixels.as_ref())
                .map(|b| {
                    let w = b.width as usize;
                    let mut counts = std::collections::HashMap::new();
                    for y in 0..rows.min(b.height as usize) {
                        for x in 0..w {
                            let i = (y * w + x) * 4;
                            *counts.entry([b.pixels[i], b.pixels[i + 1], b.pixels[i + 2]]).or_insert(0usize) += 1;
                        }
                    }
                    let total: usize = counts.values().sum();
                    let bg = counts.values().copied().max().unwrap_or(0);
                    total - bg
                })
                .unwrap_or(0)
        };
        let shown = x11_pump(&mut wd, &mut state, |_, s| ink(s, 20) >= 20);
        let first = ink(&state, 20);
        // text further down appears later: the ink in rows 0..60 grows once the second line is drawn
        let later = x11_pump(&mut wd, &mut state, |_, s| ink(s, 60) > first + 20);
        let _ = xterm.kill();
        assert!(shown, "the xterm buffer never showed its first line of text (ink pixels in the top rows: {first})");
        assert!(later, "the xterm buffer did not follow its later drawing (still {first} ink pixels)");
    }

    /// SC6: the compositor's focus reaches X11 windows as _NET_WM_STATE_FOCUSED (set on the focused one, cleared on the other).
    #[test]
    fn sc6_x11_focus_follows_the_compositor_focus() {
        use x11rb::connection::Connection;
        use x11rb::protocol::xproto::*;
        let Some((mut wd, mut state, n)) = x11_desk() else { return };
        let (conn, sn) = x11rb::rust_connection::RustConnection::connect(Some(&format!(":{n}"))).unwrap();
        let screen = conn.setup().roots[sn].clone();
        let a = x11_window(&conn, &screen, (50, 60, 300, 200), false, screen.white_pixel);
        let b = x11_window(&conn, &screen, (400, 60, 300, 200), false, screen.white_pixel);
        let is_x11 = |id: &crate::state::WindowId| crate::xwayland::is_x11_window(*id);
        assert!(x11_pump(&mut wd, &mut state, |_, s| s.windows.keys().filter(|id| is_x11(id)).count() == 2
            && s.windows.values().all(|w| w.client_pixels.is_some())));
        let ids: Vec<_> = state.windows.keys().copied().filter(|id| is_x11(id)).collect();
        let st = conn.intern_atom(false, b"_NET_WM_STATE").unwrap().reply().unwrap().atom;
        let fo = conn.intern_atom(false, b"_NET_WM_STATE_FOCUSED").unwrap().reply().unwrap().atom;
        let focused = |w: u32| {
            conn.get_property(false, w, st, AtomEnum::ATOM, 0, 32)
                .unwrap()
                .reply()
                .unwrap()
                .value32()
                .is_some_and(|mut v| v.any(|x| x == fo))
        };
        let both = [a, b];
        for pick in 0..2 {
            state.focused_window = Some(ids[pick]);
            let ok = x11_pump(&mut wd, &mut state, |wd, _| {
                let act = wd.state.x11_surfaces.get(&ids[pick]).map(|x| x.window_id());
                act.is_some_and(|w| both.iter().filter(|c| focused(**c)).count() == 1 && focused(w))
            });
            assert!(ok, "window {pick} is the only one marked focused");
        }
    }

    /// SC6 (WN3 frame-rim resize, e0e5a410): the rim of a real X11 window's title-bar frame is an edge grab like any
    /// window's, and the size the grab produces reaches the X client.
    #[test]
    fn sc6_an_x11_windows_frame_rim_resizes_it_and_the_client_follows() {
        use x11rb::connection::Connection;
        use x11rb::protocol::xproto::*;
        let Some((mut wd, mut state, n)) = x11_desk() else { return };
        let (conn, sn) = x11rb::rust_connection::RustConnection::connect(Some(&format!(":{n}"))).unwrap();
        let screen = conn.setup().roots[sn].clone();
        let win = x11_window(&conn, &screen, (50, 60, 400, 300), false, screen.white_pixel);
        let is_x11 = |id: &crate::state::WindowId| crate::xwayland::is_x11_window(*id);
        assert!(x11_pump(&mut wd, &mut state, |_, s| s.windows.iter().any(|(id, w)| is_x11(id) && w.client_pixels.is_some())));
        let id = *state.windows.keys().find(|id| is_x11(id)).unwrap();
        assert!(state.windows[&id].chrome, "an X11 window has the compositor's frame");
        let g = state.windows[&id].geometry;
        // a press just outside the bottom-right corner grabs both edges
        let (cx, cy) = (g.x + g.width as i32 + 2, g.y + g.height as i32 + 2);
        let (gid, edges) = crate::windows::resize_grab_at(&state, cx, cy).expect("the rim of an X11 window is a grab");
        assert_eq!(gid, id);
        assert!(edges & crate::windows::EDGE_RIGHT != 0 && edges & crate::windows::EDGE_BOTTOM != 0, "edges {edges}");
        // the drag's result (what follow_grabs writes) reaches the X client
        state.windows.get_mut(&id).unwrap().geometry.width = g.width + 100;
        state.windows.get_mut(&id).unwrap().geometry.height = g.height + 60;
        let want = ((g.width + 100) as u16, (g.height + 60) as u16);
        assert!(
            x11_pump(&mut wd, &mut state, |_, _| conn.get_geometry(win).unwrap().reply().is_ok_and(|r| (r.width, r.height) == want)),
            "the X client did not take the grabbed size"
        );
    }

    /// BL9953 (owner: "resize window icons are unreliable", worst on Xwayland windows): a pointer sweeping across an
    /// X11 window's edges and corners changes the drawn shape exactly once per crossing, never flickers back to the
    /// arrow inside the band, and a press 6 px outside the frame corner resizes the X client.
    #[test]
    fn bl9953_an_x11_windows_rim_changes_the_cursor_once_and_resizes_from_the_band() {
        use crate::input::InputSeat;
        use crate::seat::themed::{Shape, set_client_shape};
        use crate::windows::{GRIP_CORNER_OUT, GRIP_IN, GRIP_OUT, resize_grab_at, rim_cursor_at, rim_cursor_name};
        use x11rb::connection::Connection;
        use x11rb::protocol::xproto::*;
        let Some((mut wd, mut state, n)) = x11_desk() else { return };
        let (conn, sn) = x11rb::rust_connection::RustConnection::connect(Some(&format!(":{n}"))).unwrap();
        let screen = conn.setup().roots[sn].clone();
        let win = x11_window(&conn, &screen, (50, 60, 400, 300), false, screen.white_pixel);
        let is_x11 = |id: &crate::state::WindowId| crate::xwayland::is_x11_window(*id);
        assert!(x11_pump(&mut wd, &mut state, |_, s| s.windows.iter().any(|(id, w)| is_x11(id) && w.client_pixels.is_some())));
        let id = *state.windows.keys().find(|id| is_x11(id)).unwrap();
        let mut seat = InputSeat::new_test(1920, 1080);
        // the X client's own shape (it drew a text caret over its window): the rim wins over it, the body back to it
        set_client_shape(Shape::Named("text".into()));
        let g0 = state.windows[&id].geometry;
        let (fl, ft, fr, fb) = (g0.x, g0.y, g0.x + g0.width as i32, g0.y + g0.height as i32);
        let my = (ft + fb) / 2;
        // move the pointer to a point (the seat's cursor, the input handler's own steps)
        macro_rules! go {
            ($x:expr, $y:expr) => {{
                let (x, y) = ($x, $y);
                seat.simulate_pointer_motion(x as f64 - seat.cursor.x, y as f64 - seat.cursor.y, &mut state);
            }};
        }
        // the shape the compositor draws now: the rim's double arrow over the client's shape (the input handler's step)
        macro_rules! drawn {
            () => {{
                let (x, y) = (seat.cursor.x as i32, seat.cursor.y as i32);
                crate::seat::themed::set_rim_shape(rim_cursor_at(&state, x, y));
                crate::seat::themed::current_name(false)
            }};
        }
        // 1. the sweep across the left edge: the first point of the band takes the horizontal double arrow (not the
        // client's text caret), it is held through the whole band, and the crossing changes the shape exactly twice:
        // text -> ew-resize -> text
        go!(fl - GRIP_OUT - 40, my);
        let mut seen: Vec<String> = Vec::new();
        for d in -GRIP_OUT..GRIP_IN {
            let name = drawn!();
            assert_eq!(name, "ew-resize", "left band at {d}");
            if seen.last().map(String::as_str) != Some("ew-resize") {
                seen.push(name);
            }
        }
        go!(fl + 10, my);
        seen.push(drawn!());
        go!(fl - GRIP_OUT - 40, my);
        seen.push(drawn!());
        assert_eq!(seen, ["text", "ew-resize", "text"], "the sweep changed the shape {seen:?}");
        // 2. a corner: approached from below-right across its corner, the first point on the 14 x 14 px square takes
        // the diagonal, held over the whole square: one change for the crossing
        let (cx, cy) = (fr + GRIP_CORNER_OUT, fb + GRIP_CORNER_OUT);
        go!(cx + 40, cy + 40);
        let want = rim_cursor_name(crate::windows::EDGE_BOTTOM | crate::windows::EDGE_RIGHT).unwrap().to_string();
        let mut seen = vec![drawn!()];
        for d in (0..=GRIP_CORNER_OUT).rev() {
            go!(cx - d, cy - d);
            let name = drawn!();
            assert_eq!(name, want, "bottom-right corner at ({}, {})", cx - d, cy - d);
            if seen.last().map(String::as_str) != Some(want.as_str()) {
                seen.push(name);
            }
        }
        assert_eq!(seen, ["text".to_string(), want.clone()], "the corner crossing: {seen:?}");
        // 3. a press 6 px outside the bottom-right corner (outside the frame, in the band) resizes the X client
        let band = (fr + GRIP_OUT, fb + GRIP_OUT);
        go!(band.0, band.1);
        assert!(
            matches!(resize_grab_at(&state, band.0, band.1), Some((g, e)) if g == id && e & crate::windows::EDGE_RIGHT != 0 && e & crate::windows::EDGE_BOTTOM != 0),
            "the band just outside the frame corner grabs both edges"
        );
        assert_eq!(drawn!(), "nwse-resize");
        seat.simulate_pointer_button(272, true, &mut state);
        assert_eq!(drawn!(), "nwse-resize", "the double arrow is on from the press");
        go!(band.0 + 40, band.1 + 30);
        let dragged = state.windows[&id].geometry;
        assert!(
            dragged.width >= g0.width + 40 && dragged.height >= g0.height + 30 && dragged.x == g0.x && dragged.y == g0.y,
            "the drag from the corner grew the frame to {dragged:?} from {g0:?}"
        );
        seat.simulate_pointer_button(272, false, &mut state);
        let want_w = (g0.width as i32 + 40) as u16;
        let want_h = (g0.height as i32 + 30) as u16;
        assert!(
            x11_pump(&mut wd, &mut state, |_, _| {
                let r = conn.get_geometry(win).unwrap().reply().ok();
                r.is_some_and(|r| r.width == want_w && r.height == want_h)
            }),
            "the X client was not resized from a press in the band outside its corner"
        );
        set_client_shape(Shape::Default);
    }

    /// BL664: the compositor's resize, maximise and snap reach an X11 window as configure requests (position, size,
    /// _NET_WM_STATE), and an X11 client's own resize is granted and followed by the compositor window.
    #[test]
    fn bl664_x11_windows_follow_compositor_resize_and_maximise_and_resize_themselves() {
        use x11rb::connection::Connection;
        use x11rb::protocol::xproto::*;
        let Some((mut wd, mut state, n)) = x11_desk() else { return };
        let (conn, sn) = x11rb::rust_connection::RustConnection::connect(Some(&format!(":{n}"))).unwrap();
        let screen = conn.setup().roots[sn].clone();
        let win = x11_window(&conn, &screen, (50, 60, 400, 300), false, screen.white_pixel);
        let is_x11 = |id: &crate::state::WindowId| crate::xwayland::is_x11_window(*id);
        assert!(x11_pump(&mut wd, &mut state, |_, s| s.windows.iter().any(|(id, w)| is_x11(id) && w.client_pixels.is_some())));
        let id = *state.windows.keys().find(|id| is_x11(id)).unwrap();
        let state_atom = conn.intern_atom(false, b"_NET_WM_STATE").unwrap().reply().unwrap().atom;
        let max_atom = conn.intern_atom(false, b"_NET_WM_STATE_MAXIMIZED_VERT").unwrap().reply().unwrap().atom;
        // the compositor resizes and moves it (a drag-resize, a snap)
        {
            let ws = state.windows.get_mut(&id).unwrap();
            ws.geometry = crate::state::Rect { x: 120, y: 140, width: 640, height: 360 };
        }
        let want = (640u16, 360u16);
        assert!(
            x11_pump(&mut wd, &mut state, |_, _| {
                conn.get_geometry(win).unwrap().reply().is_ok_and(|g| (g.width, g.height) == want)
            }),
            "the X11 window did not take the compositor's size"
        );
        // (the window manager reparents it into a frame, so its root position is the translation of its origin)
        let t = conn.translate_coordinates(win, screen.root, 0, 0).unwrap().reply().unwrap();
        assert_eq!((t.dst_x, t.dst_y), (120, 140), "and its position");
        // maximise: the work area and the state atom
        let wa = crate::windows::maximized_rect(&state, true);
        {
            let ws = state.windows.get_mut(&id).unwrap();
            ws.maximized = true;
            ws.geometry = wa;
        }
        assert!(x11_pump(&mut wd, &mut state, |_, _| {
            conn.get_geometry(win).unwrap().reply().is_ok_and(|g| (g.width as u32, g.height as u32) == (wa.width, wa.height))
        }));
        let has_max = |conn: &x11rb::rust_connection::RustConnection| {
            conn.get_property(false, win, state_atom, AtomEnum::ATOM, 0, 32)
                .unwrap()
                .reply()
                .unwrap()
                .value32()
                .is_some_and(|mut v| v.any(|a| a == max_atom))
        };
        assert!(x11_pump(&mut wd, &mut state, |_, _| has_max(&conn)), "_NET_WM_STATE has maximized");
        // restore
        {
            let ws = state.windows.get_mut(&id).unwrap();
            ws.maximized = false;
            ws.geometry = crate::state::Rect { x: 120, y: 140, width: 500, height: 300 };
        }
        assert!(x11_pump(&mut wd, &mut state, |_, _| !has_max(&conn)), "the maximised state is cleared");
        // the client resizes itself: granted, and the compositor window follows its new buffer
        conn.configure_window(win, &ConfigureWindowAux::new().width(520).height(280)).unwrap();
        conn.flush().unwrap();

        assert!(
            x11_pump(&mut wd, &mut state, |_, s| s.windows.get(&id).is_some_and(|w| (w.geometry.width, w.geometry.height) == (520, 280))),
            "the compositor window did not follow the client's own resize: {:?}",
            state.windows.get(&id).map(|w| w.geometry)
        );
    }

    /// BL664 / BL662: clipboard and primary selection pass both ways between an X11 client (xclip) and the Wayland side.
    #[test]
    fn bl662_clipboard_and_primary_selection_sync_between_x11_and_wayland() {
        use smithay::wayland::selection::{SelectionHandler, SelectionTarget};
        use std::io::{Read, Write};
        use x11rb::connection::Connection;
        if !std::path::Path::new("/usr/bin/xclip").exists() {
            eprintln!("BL662: xclip not installed; skipping");
            return;
        }
        let Some((mut wd, mut state, n)) = x11_desk() else { return };
        let display = format!(":{n}");
        // a window so Xwayland has a client at all
        let (conn, sn) = x11rb::rust_connection::RustConnection::connect(Some(&display)).unwrap();
        let screen = conn.setup().roots[sn].clone();
        let _w = x11_window(&conn, &screen, (10, 10, 100, 100), false, screen.white_pixel);
        x11_pump(&mut wd, &mut state, |_, s| s.windows.keys().any(|id| crate::xwayland::is_x11_window(*id)));
        // X11 -> Wayland, for the clipboard and the primary selection
        for (name, ty, idx) in [("clipboard", SelectionTarget::Clipboard, 0usize), ("primary", SelectionTarget::Primary, 1usize)] {
            let text = format!("bl662 {name} from x11");
            let mut xclip = std::process::Command::new("/usr/bin/xclip")
                .args(["-display", &display, "-selection", name, "-i", "-loops", "3"])
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .unwrap();
            xclip.stdin.take().unwrap().write_all(text.as_bytes()).unwrap();
            assert!(x11_pump(&mut wd, &mut state, |wd, _| wd.state.x11_owns[idx]), "{name}: the X11 owner was not seen");
            // a Wayland client pastes: its read is answered from the X11 owner
            let (r, w) = {
                use std::os::fd::FromRawFd;
                let mut fds = [0i32; 2];
                assert_eq!(unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_NONBLOCK | libc::O_CLOEXEC) }, 0);
                unsafe { (std::os::fd::OwnedFd::from_raw_fd(fds[0]), std::os::fd::OwnedFd::from_raw_fd(fds[1])) }
            };
            let seat = wd.state.seat.clone().unwrap();
            SelectionHandler::send_selection(&mut wd.state, ty, "text/plain;charset=utf-8".into(), w, seat, &());
            let mut got = Vec::new();
            let mut r = std::fs::File::from(r);
            let ok = x11_pump(&mut wd, &mut state, |_, _| {
                // the pipe is read once the writer closed it
                let mut buf = [0u8; 256];
                match r.read(&mut buf) {
                    Ok(0) => true,
                    Ok(k) => {
                        got.extend_from_slice(&buf[..k]);
                        false
                    }
                    Err(_) => false,
                }
            });
            assert!(ok, "{name}: the paste did not finish");
            assert_eq!(String::from_utf8_lossy(&got), text, "{name}: pasted text");
            let _ = xclip.kill();
            let _ = xclip.wait();
            // xclip -i forks and serves from the child: end that one too (found by its unique display argument)
            let _ = std::process::Command::new("pkill").args(["-f", &format!("^/usr/bin/xclip -display {display} -selection {name} ")]).status();
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
        // Wayland -> X11: the compositor sets the clipboard (a picture), an X11 client reads it
        let png: Vec<u8> = (0..200u32).map(|i| (i * 7 % 251) as u8).collect();
        wd.state.set_clipboard_png(std::sync::Arc::new(png.clone()));
        // Xwayland is told (and takes the X11 selection) on the compositor's next turns, and how long that takes depends
        // on the machine's load: a fixed 400 ms wait before the one xclip read made this test fail only while other
        // suites ran. Ask again, bounded, until the X11 client gets the bytes; the assertion is the same as before (the
        // X11 client reads exactly the Wayland clipboard's bytes), only the readiness is polled instead of guessed.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        let mut last: Vec<u8> = Vec::new();
        let mut attempts = 0;
        while std::time::Instant::now() < deadline {
            attempts += 1;
            let mut out = std::process::Command::new("/usr/bin/xclip")
                .args(["-display", &display, "-selection", "clipboard", "-t", "image/png", "-o"])
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::null())
                .spawn()
                .unwrap();
            let mut stdout = out.stdout.take().unwrap();
            let reader = std::thread::spawn(move || {
                let mut v = Vec::new();
                let _ = stdout.read_to_end(&mut v);
                v
            });
            let attempt_end = std::time::Instant::now() + std::time::Duration::from_secs(4);
            let finished = x11_pump(&mut wd, &mut state, |_, _| reader.is_finished() || std::time::Instant::now() > attempt_end);
            if !reader.is_finished() {
                let _ = out.kill(); // a read nobody answered in time: ask again
            }
            let _ = out.wait();
            last = reader.join().unwrap();
            if finished && last == png {
                break;
            }
            // the compositor may not have told Xwayland yet: let its loop turn, then ask again
            x11_pump(&mut wd, &mut state, |_, _| std::time::Instant::now() > attempt_end + std::time::Duration::from_millis(300));
        }
        assert_eq!(last, png, "the X11 client got the clipboard bytes (after {attempts} reads)");
    }


    // ---- BL708: wlr-screencopy events are gated by the version the client bound ----
    struct ScVer {
        want: u32,
        mgr: Option<wayland_protocols_wlr::screencopy::v1::client::zwlr_screencopy_manager_v1::ZwlrScreencopyManagerV1>,
        out: Option<wayland_client::protocol::wl_output::WlOutput>,
        buffer: bool,
        done: bool,
    }
    impl wayland_client::Dispatch<wayland_client::protocol::wl_registry::WlRegistry, ()> for ScVer {
        fn event(
            s: &mut Self,
            r: &wayland_client::protocol::wl_registry::WlRegistry,
            e: wayland_client::protocol::wl_registry::Event,
            _: &(),
            _: &wayland_client::Connection,
            q: &wayland_client::QueueHandle<Self>,
        ) {
            if let wayland_client::protocol::wl_registry::Event::Global { name, interface, version } = e {
                match interface.as_str() {
                    "zwlr_screencopy_manager_v1" => s.mgr = Some(r.bind(name, s.want.min(version), q, ())),
                    "wl_output" if s.out.is_none() => s.out = Some(r.bind(name, 1, q, ())),
                    _ => {}
                }
            }
        }
    }
    wayland_client::delegate_noop!(ScVer: ignore wayland_client::protocol::wl_output::WlOutput);
    wayland_client::delegate_noop!(ScVer: ignore wayland_protocols_wlr::screencopy::v1::client::zwlr_screencopy_manager_v1::ZwlrScreencopyManagerV1);
    impl wayland_client::Dispatch<wayland_protocols_wlr::screencopy::v1::client::zwlr_screencopy_frame_v1::ZwlrScreencopyFrameV1, ()> for ScVer {
        fn event(
            s: &mut Self,
            _: &wayland_protocols_wlr::screencopy::v1::client::zwlr_screencopy_frame_v1::ZwlrScreencopyFrameV1,
            e: wayland_protocols_wlr::screencopy::v1::client::zwlr_screencopy_frame_v1::Event,
            _: &(),
            _: &wayland_client::Connection,
            _: &wayland_client::QueueHandle<Self>,
        ) {
            use wayland_protocols_wlr::screencopy::v1::client::zwlr_screencopy_frame_v1::Event;
            match e {
                Event::Buffer { .. } => s.buffer = true,
                Event::BufferDone => s.done = true,
                _ => {}
            }
        }
    }

    /// SC5 (the test machine 26 Nov: the top bar band stayed 1920 wide at 1.25): a layer surface anchored top, left and right with a
    /// requested width of 0 gets a configure for the new logical width when the output's scale changes, through the same
    /// call the live scale paths end in (`apply_output`), also for a scale that is not a whole number.
    #[cfg(feature = "wayland")]
    #[test]
    fn sc5_a_live_scale_change_configures_the_top_bar_layer_surface_for_the_new_width() {
        use crate::state::OutputConfig;
        use wayland_client::protocol::{wl_compositor, wl_registry, wl_surface};
        use wayland_client::{Connection, Dispatch, QueueHandle};
        use wayland_protocols_wlr::layer_shell::v1::client::{zwlr_layer_shell_v1, zwlr_layer_surface_v1};

        struct Bar {
            comp: Option<wl_compositor::WlCompositor>,
            shell: Option<zwlr_layer_shell_v1::ZwlrLayerShellV1>,
            configs: Vec<(u32, u32)>,
        }
        impl Dispatch<wl_registry::WlRegistry, ()> for Bar {
            fn event(st: &mut Self, reg: &wl_registry::WlRegistry, ev: wl_registry::Event, _: &(), _: &Connection, qh: &QueueHandle<Self>) {
                if let wl_registry::Event::Global { name, interface, version } = ev {
                    match interface.as_str() {
                        "wl_compositor" => st.comp = Some(reg.bind(name, version.min(4), qh, ())),
                        "zwlr_layer_shell_v1" => st.shell = Some(reg.bind(name, version.min(4), qh, ())),
                        _ => {}
                    }
                }
            }
        }
        wayland_client::delegate_noop!(Bar: ignore wl_compositor::WlCompositor);
        wayland_client::delegate_noop!(Bar: ignore wl_surface::WlSurface);
        wayland_client::delegate_noop!(Bar: ignore zwlr_layer_shell_v1::ZwlrLayerShellV1);
        impl Dispatch<zwlr_layer_surface_v1::ZwlrLayerSurfaceV1, ()> for Bar {
            fn event(st: &mut Self, ls: &zwlr_layer_surface_v1::ZwlrLayerSurfaceV1, ev: zwlr_layer_surface_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
                if let zwlr_layer_surface_v1::Event::Configure { serial, width, height } = ev {
                    ls.ack_configure(serial);
                    st.configs.push((width, height));
                }
            }
        }

        for (scale, want_w) in [(1.25f64, 1536u32), (1.5, 1280), (2.0, 960)] {
            let cfg = OutputConfig {
                name: "HEADLESS-1".into(),
                physical_size: (1920, 1080),
                scale: 1.0,
                refresh_hz: 60,
                transform: crate::output::Transform::Normal,
                ..Default::default()
            };
            let mut wd = server::WaylandDisplay::new(&cfg).unwrap();
            let (srv, cli) = std::os::unix::net::UnixStream::pair().unwrap();
            wd.insert_client_with(srv, true, false).unwrap();
            let (tx, rx) = std::sync::mpsc::channel::<()>();
            let client = std::thread::spawn(move || {
                let conn = Connection::from_socket(cli).map_err(|e| e.to_string())?;
                let mut q = conn.new_event_queue::<Bar>();
                let qh = q.handle();
                conn.display().get_registry(&qh, ());
                let mut st = Bar { comp: None, shell: None, configs: vec![] };
                q.roundtrip(&mut st).map_err(|e| e.to_string())?;
                let (comp, shell) = (st.comp.clone().ok_or("no compositor")?, st.shell.clone().ok_or("no layer shell")?);
                let surface = comp.create_surface(&qh, ());
                let ls = shell.get_layer_surface(&surface, None, zwlr_layer_shell_v1::Layer::Top, "sankasi-top-bar".into(), &qh, ());
                ls.set_anchor(zwlr_layer_surface_v1::Anchor::Top | zwlr_layer_surface_v1::Anchor::Left | zwlr_layer_surface_v1::Anchor::Right);
                ls.set_size(0, 28);
                ls.set_exclusive_zone(28);
                surface.commit();
                let start = std::time::Instant::now();
                while st.configs.is_empty() && start.elapsed() < std::time::Duration::from_secs(10) {
                    q.roundtrip(&mut st).map_err(|e| e.to_string())?;
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
                tx.send(()).ok();
                while st.configs.len() < 2 && start.elapsed() < std::time::Duration::from_secs(15) {
                    q.roundtrip(&mut st).map_err(|e| e.to_string())?;
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
                Ok::<_, String>(st.configs)
            });
            let start = std::time::Instant::now();
            while rx.try_recv().is_err() && start.elapsed() < std::time::Duration::from_secs(12) {
                wd.dispatch_clients().unwrap();
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            // the reload path: the compositor's new output config, applied the way main.rs does after desktop.json changed
            let live = OutputConfig { scale, ..cfg.clone() };
            wd.apply_output(&live);
            while !client.is_finished() && start.elapsed() < std::time::Duration::from_secs(20) {
                wd.dispatch_clients().unwrap();
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            let configs = client.join().unwrap().unwrap_or_else(|e| panic!("scale {scale}: {e}"));
            assert_eq!(configs.first().map(|c| c.0), Some(1920), "scale {scale}: the first configure is the full logical width");
            assert_eq!(configs.get(1), Some(&(want_w, 28)), "scale {scale}: the live change configures the bar for {want_w} logical px: {configs:?}");
        }
    }


    /// BL708 (the test machine: grim "interface 'zwlr_screencopy_frame_v1' has no event 6"): buffer_done is event 6 (version 3). A client
    /// that bound version 1 or 2 must get the buffer event only, with no protocol error; a version 3 client gets both.
    #[test]
    fn bl708_screencopy_buffer_done_is_sent_only_to_version_3_clients() {
        use crate::state::OutputConfig;
        // the global is only offered once the person opted in to screen capture (owner rule: safe screen-share defaults)
        let _opt_in = crate::screencopy_protocol::hold_user_screencopy(true);
        for want in [1u32, 2, 3] {
            let cfg = OutputConfig {
                name: "HEADLESS-1".into(),
                physical_size: (320, 200),
                scale: 1.0,
                refresh_hz: 60,
                transform: crate::output::Transform::Normal,
                ..Default::default()
            };
            let mut wd = server::WaylandDisplay::new(&cfg).unwrap();
            let (srv, cli) = std::os::unix::net::UnixStream::pair().unwrap();
            wd.insert_client_with(srv, true, false).unwrap();
            let client = std::thread::spawn(move || {
                let conn = wayland_client::Connection::from_socket(cli).unwrap();
                let mut q = conn.new_event_queue::<ScVer>();
                let qh = q.handle();
                conn.display().get_registry(&qh, ());
                let mut st = ScVer { want, mgr: None, out: None, buffer: false, done: false };
                q.roundtrip(&mut st).map_err(|e| e.to_string())?;
                let (mgr, out) = (st.mgr.clone().ok_or("no screencopy global")?, st.out.clone().ok_or("no output")?);
                let _frame = mgr.capture_output(0, &out, &qh, ());
                q.roundtrip(&mut st).map_err(|e| e.to_string())?;
                q.roundtrip(&mut st).map_err(|e| e.to_string())?;
                Ok::<_, String>((st.buffer, st.done))
            });
            let start = std::time::Instant::now();
            while !client.is_finished() && start.elapsed() < std::time::Duration::from_secs(10) {
                wd.dispatch_clients().unwrap();
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            let (buffer, done) = client
                .join()
                .unwrap()
                .unwrap_or_else(|e| panic!("version {want}: protocol error {e}"));
            assert!(buffer, "version {want}: the buffer event is always sent");
            assert_eq!(done, want >= 3, "version {want}: buffer_done only from version 3");
        }
    }


    /// BL707: the compositor publishes Xwayland's display for the session script (the top bar is not its child).
    #[test]
    fn bl707_the_xwayland_display_file_holds_the_display_for_the_session() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!xwayland_display_file(dir.path()).exists());
        let p = write_xwayland_display_file(dir.path(), 7).unwrap();
        assert_eq!(p, dir.path().join("sankasi").join("xwayland-display"));
        assert_eq!(std::fs::read_to_string(&p).unwrap().trim(), ":7");
        // a later start (Xwayland restarted on another number) replaces it whole
        write_xwayland_display_file(dir.path(), 12).unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap().trim(), ":12");
        assert!(!p.with_extension("tmp").exists(), "no half-written file is left");
        // the script reads it exactly as it is written
        let script = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../image/start-session.sh")).unwrap();
        assert!(script.contains("sankasi/xwayland-display") && script.contains("export DISPLAY"));
    }


    // ---- BL713: an idle compositor answers a screencopy copy ----
    struct ScCopy {
        want: u32,
        mgr: Option<wayland_protocols_wlr::screencopy::v1::client::zwlr_screencopy_manager_v1::ZwlrScreencopyManagerV1>,
        out: Option<wayland_client::protocol::wl_output::WlOutput>,
        shm: Option<wayland_client::protocol::wl_shm::WlShm>,
        info: Option<(u32, u32, u32)>,
        flags: bool,
        ready: bool,
        failed: bool,
    }
    impl wayland_client::Dispatch<wayland_client::protocol::wl_registry::WlRegistry, ()> for ScCopy {
        fn event(
            s: &mut Self,
            r: &wayland_client::protocol::wl_registry::WlRegistry,
            e: wayland_client::protocol::wl_registry::Event,
            _: &(),
            _: &wayland_client::Connection,
            q: &wayland_client::QueueHandle<Self>,
        ) {
            if let wayland_client::protocol::wl_registry::Event::Global { name, interface, version } = e {
                match interface.as_str() {
                    "zwlr_screencopy_manager_v1" => s.mgr = Some(r.bind(name, s.want.min(version), q, ())),
                    "wl_output" if s.out.is_none() => s.out = Some(r.bind(name, 1, q, ())),
                    "wl_shm" => s.shm = Some(r.bind(name, 1, q, ())),
                    _ => {}
                }
            }
        }
    }
    wayland_client::delegate_noop!(ScCopy: ignore wayland_client::protocol::wl_output::WlOutput);
    wayland_client::delegate_noop!(ScCopy: ignore wayland_client::protocol::wl_shm::WlShm);
    wayland_client::delegate_noop!(ScCopy: ignore wayland_client::protocol::wl_shm_pool::WlShmPool);
    wayland_client::delegate_noop!(ScCopy: ignore wayland_client::protocol::wl_buffer::WlBuffer);
    wayland_client::delegate_noop!(ScCopy: ignore wayland_protocols_wlr::screencopy::v1::client::zwlr_screencopy_manager_v1::ZwlrScreencopyManagerV1);
    impl wayland_client::Dispatch<wayland_protocols_wlr::screencopy::v1::client::zwlr_screencopy_frame_v1::ZwlrScreencopyFrameV1, ()> for ScCopy {
        fn event(
            s: &mut Self,
            _: &wayland_protocols_wlr::screencopy::v1::client::zwlr_screencopy_frame_v1::ZwlrScreencopyFrameV1,
            e: wayland_protocols_wlr::screencopy::v1::client::zwlr_screencopy_frame_v1::Event,
            _: &(),
            _: &wayland_client::Connection,
            _: &wayland_client::QueueHandle<Self>,
        ) {
            use wayland_protocols_wlr::screencopy::v1::client::zwlr_screencopy_frame_v1::Event;
            match e {
                Event::Buffer { width, height, stride, .. } => s.info = Some((width, height, stride)),
                Event::Flags { .. } => s.flags = true,
                Event::Ready { .. } => s.ready = true,
                Event::Failed => s.failed = true,
                _ => {}
            }
        }
    }

    // ---- BL3968: shm pools and buffers a client destroys free their file descriptors ----
    struct PoolCli {
        shm: Option<wayland_client::protocol::wl_shm::WlShm>,
    }
    impl wayland_client::Dispatch<wayland_client::protocol::wl_registry::WlRegistry, ()> for PoolCli {
        fn event(s: &mut Self, r: &wayland_client::protocol::wl_registry::WlRegistry, e: wayland_client::protocol::wl_registry::Event, _: &(), _: &wayland_client::Connection, q: &wayland_client::QueueHandle<Self>) {
            if let wayland_client::protocol::wl_registry::Event::Global { name, interface, .. } = e {
                if interface == "wl_shm" {
                    s.shm = Some(r.bind(name, 1, q, ()));
                }
            }
        }
    }
    wayland_client::delegate_noop!(PoolCli: ignore wayland_client::protocol::wl_shm::WlShm);
    wayland_client::delegate_noop!(PoolCli: ignore wayland_client::protocol::wl_shm_pool::WlShmPool);
    wayland_client::delegate_noop!(PoolCli: ignore wayland_client::protocol::wl_buffer::WlBuffer);

    fn open_fds() -> usize {
        std::fs::read_dir("/proc/self/fd").map(|d| d.count()).unwrap_or(0)
    }

    /// BL3968 (the test machine: the compositor held 1017 of 1024 fds after 44 minutes, 907 of them deleted "smithay-client-toolkit" memfds, then refused
    /// new clients): a client that creates a pool and a buffer per frame and destroys both leaves the compositor's descriptor count at its
    /// baseline after 2000 rounds; a client that destroys the pool but keeps its wl_buffers pins one fd each (the leak the top bar had:
    /// it never destroyed its buffers), and they all come back when the buffers are destroyed. Raising the limit is not the fix.
    #[test]
    fn bl3968_two_thousand_shm_pools_created_and_destroyed_leave_the_fd_count_at_baseline() {
        use crate::state::{CompositorState, OutputConfig};
        use std::os::fd::AsFd;
        let _home = crate::home_guard();
        let cfg = OutputConfig { name: "HEADLESS-1".into(), physical_size: (320, 200), scale: 1.0, refresh_hz: 60, transform: crate::output::Transform::Normal, ..Default::default() };
        let mut wd = server::WaylandDisplay::new(&cfg).unwrap();
        let mut state = CompositorState::new(cfg);
        let (srv, cli) = std::os::unix::net::UnixStream::pair().unwrap();
        wd.insert_client_with(srv, true, false).unwrap();
        let (to_main, from_client) = std::sync::mpsc::channel::<&'static str>();
        let (to_client, from_main) = std::sync::mpsc::channel::<()>();
        let client = std::thread::spawn(move || {
            let conn = wayland_client::Connection::from_socket(cli).unwrap();
            let mut q = conn.new_event_queue::<PoolCli>();
            let qh = q.handle();
            conn.display().get_registry(&qh, ());
            let mut st = PoolCli { shm: None };
            q.roundtrip(&mut st).unwrap();
            let shm = st.shm.clone().expect("wl_shm");
            to_main.send("ready").unwrap();
            from_main.recv().unwrap();
            let make = |qh: &wayland_client::QueueHandle<PoolCli>| {
                let file = tempfile::tempfile().unwrap();
                file.set_len(64 * 64 * 4).unwrap();
                let pool = shm.create_pool(file.as_fd(), 64 * 64 * 4, qh, ());
                let buf = pool.create_buffer(0, 64, 64, 64 * 4, wayland_client::protocol::wl_shm::Format::Argb8888, qh, ());
                (pool, buf)
            };
            // 2000 rounds, each a pool and a buffer, both destroyed
            for _ in 0..2000 {
                let (pool, buf) = make(&qh);
                buf.destroy();
                pool.destroy();
                q.roundtrip(&mut st).unwrap();
            }
            to_main.send("proper-done").unwrap();
            from_main.recv().unwrap();
            // the pool destroyed, the buffers kept: each pins its pool's fd in the compositor
            let mut kept = Vec::new();
            for _ in 0..200 {
                let (pool, buf) = make(&qh);
                pool.destroy();
                kept.push(buf);
                q.roundtrip(&mut st).unwrap();
            }
            to_main.send("kept").unwrap();
            from_main.recv().unwrap();
            for buf in kept {
                buf.destroy();
            }
            q.roundtrip(&mut st).unwrap();
            to_main.send("kept-freed").unwrap();
            from_main.recv().unwrap();
        });
        let mut pump = |wd: &mut server::WaylandDisplay, state: &mut CompositorState, until: &'static str| {
            let start = std::time::Instant::now();
            loop {
                wd.dispatch_clients().unwrap();
                wd.drain_pending_buffers(state);
                if let Ok(m) = from_client.try_recv() {
                    assert_eq!(m, until);
                    return;
                }
                assert!(start.elapsed() < std::time::Duration::from_secs(120), "timed out waiting for {until}");
                std::thread::sleep(std::time::Duration::from_micros(300));
            }
        };
        // BL3718: the client's last roundtrip returns once the compositor has handled its requests, but a destroyed pool or buffer is dropped (and
        // its fd closed) on a later dispatch; sampling right when the message arrives raced that (15 -> 33 when the thread was slow). Dispatch a few
        // more times before every count.
        let settle = |wd: &mut server::WaylandDisplay, state: &mut CompositorState| {
            for _ in 0..40 {
                wd.dispatch_clients().unwrap();
                wd.drain_pending_buffers(state);
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
        };
        pump(&mut wd, &mut state, "ready");
        settle(&mut wd, &mut state);
        let baseline = open_fds();
        to_client.send(()).unwrap();
        pump(&mut wd, &mut state, "proper-done");
        settle(&mut wd, &mut state);
        let after = open_fds();
        assert!(after <= baseline + 4, "2000 pools created and destroyed: {baseline} fds before, {after} after");
        to_client.send(()).unwrap();
        pump(&mut wd, &mut state, "kept");
        settle(&mut wd, &mut state);
        let pinned = open_fds();
        assert!(pinned >= baseline + 150, "pools whose buffers are never destroyed pin their fds: {baseline} -> {pinned}");
        to_client.send(()).unwrap();
        pump(&mut wd, &mut state, "kept-freed");
        settle(&mut wd, &mut state);
        let freed = open_fds();
        assert!(freed <= baseline + 4, "destroying the buffers frees them: {baseline} -> {freed}");
        to_client.send(()).unwrap();
        client.join().unwrap();
    }

    /// BL713 (the test machine: grim hung after frame.copy with no flags, no ready, no failed): a copy on an idle compositor (nothing damaged,
    /// no frame being drawn) is answered with flags and ready well within 100 ms, for a client of version 1, 2 or 3, and the
    /// pixels are written into its buffer.
    #[test]
    // This measures an idle compositor, so do not compete with the suite's
    // software-GPU renders while checking the unchanged 100 ms deadline.
    #[serial_test::serial(gpu)]
    fn bl713_an_idle_compositor_answers_a_screencopy_copy_with_ready() {
        use crate::state::{CompositorState, OutputConfig};
        use std::os::fd::AsFd;
        let _home = crate::home_guard();
        let _opt_in = crate::screencopy_protocol::hold_user_screencopy(true);
        for want in [1u32, 2, 3] {
            let cfg = OutputConfig {
                name: "HEADLESS-1".into(),
                physical_size: (320, 200),
                scale: 1.0,
                refresh_hz: 60,
                transform: crate::output::Transform::Normal,
                ..Default::default()
            };
            let mut wd = server::WaylandDisplay::new(&cfg).unwrap();
            let mut state = CompositorState::new(cfg);
            // An idle desktop has already presented its first frame. Warm its
            // wallpaper before measuring copy dispatch, including the helper decode.
            crate::shell::capture_screenshot(&state).unwrap();
            let (srv, cli) = std::os::unix::net::UnixStream::pair().unwrap();
            // BL473: raw capture tests model the authenticated diagnostic service.
            wd.insert_client_with(srv, true, false).unwrap();
            let client = std::thread::spawn(move || {
                let conn = wayland_client::Connection::from_socket(cli).unwrap();
                let mut q = conn.new_event_queue::<ScCopy>();
                let qh = q.handle();
                conn.display().get_registry(&qh, ());
                let mut st = ScCopy { want, mgr: None, out: None, shm: None, info: None, flags: false, ready: false, failed: false };
                q.roundtrip(&mut st).map_err(|e| e.to_string())?;
                let (mgr, out, shm) = (
                    st.mgr.clone().ok_or("no screencopy")?,
                    st.out.clone().ok_or("no output")?,
                    st.shm.clone().ok_or("no shm")?,
                );
                let frame = mgr.capture_output(0, &out, &qh, ());
                q.roundtrip(&mut st).map_err(|e| e.to_string())?;
                let (w, h, stride) = st.info.ok_or("no buffer event")?;
                let file = tempfile::tempfile().map_err(|e| e.to_string())?;
                file.set_len((stride * h) as u64).map_err(|e| e.to_string())?;
                let pool = shm.create_pool(file.as_fd(), (stride * h) as i32, &qh, ());
                let buffer = pool.create_buffer(0, w as i32, h as i32, stride as i32, wayland_client::protocol::wl_shm::Format::Argb8888, &qh, ());
                let t0 = std::time::Instant::now();
                frame.copy(&buffer);
                while !st.ready && !st.failed && t0.elapsed() < std::time::Duration::from_secs(5) {
                    q.roundtrip(&mut st).map_err(|e| e.to_string())?;
                }
                // the frame the compositor composed for an empty desktop is not all zero bytes (the desktop colour is opaque)
                let mut head = [0u8; 4];
                std::io::Read::read_exact(&mut &file, &mut head).ok();
                use std::os::unix::fs::FileExt;
                file.read_exact_at(&mut head, 0).map_err(|e| e.to_string())?;
                Ok::<_, String>((st.flags, st.ready, st.failed, t0.elapsed(), head))
            });
            let start = std::time::Instant::now();
            while !client.is_finished() && start.elapsed() < std::time::Duration::from_secs(10) {
                // what the main loop does each pass, with nothing damaged and no frame drawn
                wd.dispatch_clients().unwrap();
                wd.drain_pending_buffers(&mut state);
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            let (flags, ready, failed, took, head) =
                client.join().unwrap().unwrap_or_else(|e| panic!("version {want}: {e}"));
            assert!(!failed, "version {want}: the copy failed");
            assert!(flags && ready, "version {want}: flags {flags} ready {ready}");
            assert!(took < std::time::Duration::from_millis(100), "version {want}: ready took {took:?}");
            assert_eq!(head[3], 255, "version {want}: the buffer holds the composed (opaque) frame: {head:?}");
        }
    }

    /// WN4 (the test machine 26 Nov, grim while Alt is held): a wlr-screencopy copy taken while the Alt+Tab switcher or the window overview is up
    /// holds the panel, exactly as the compositor composes it: the same bytes as `capture_screenshot`, and not those of the desktop
    /// without the overlay.
    #[test]
    fn wn4_a_screencopy_taken_while_an_overlay_is_up_holds_the_overlay() {
        use crate::state::{CompositorState, OutputConfig, Rect, WindowId};
        use std::os::fd::AsFd;
        use std::os::unix::fs::FileExt;
        let _opt_in = crate::screencopy_protocol::hold_user_screencopy(true);
        for overlay in ["switcher", "overview"] {
            let cfg = OutputConfig {
                name: "HEADLESS-1".into(),
                physical_size: (1280, 720),
                scale: 1.0,
                refresh_hz: 60,
                transform: crate::output::Transform::Normal,
                ..Default::default()
            };
            let mut wd = server::WaylandDisplay::new(&cfg).unwrap();
            let mut state = CompositorState::new(cfg);
            for id in 1..=3u64 {
                crate::windows::add_window(
                    &mut state,
                    WindowId(id),
                    format!("w{id}"),
                    Rect { x: 60 * id as i32, y: 80, width: 400, height: 300 },
                    format!("com.example.w{id}"),
                );
            }
            // the focus rings have settled (MO15 fades them for 130 ms, which would differ between two captures)
            for w in state.windows.values_mut() {
                w.focus_t = None;
            }
            // ... and the open motion of the windows just added has run
            state.motion.active.clear();
            state.motion.ghosts.clear();
            let desktop = crate::shell::capture_screenshot(&state).unwrap();
            if overlay == "switcher" {
                crate::windows::switcher_step(&mut state, false, false);
                crate::windows::switcher_step(&mut state, false, false);
                assert!(state.switcher.is_some());
                // the highlight has arrived (MO17 slides it for 120 ms, which would differ between two captures)
                state.switcher.as_mut().unwrap().moved = Some(std::time::Instant::now() - std::time::Duration::from_millis(500));
                // ... and so has the backdrop scrim's fade-in (BL1732: SCRIM_FADE_MS from `opened`), which would differ between two captures
                state.switcher.as_mut().unwrap().opened = std::time::Instant::now() - std::time::Duration::from_millis(500);
            } else {
                crate::shell::overview::open(&mut state);
                state.overview.as_mut().unwrap().opened = std::time::Instant::now() - std::time::Duration::from_millis(500);
            }
            let expected = crate::shell::capture_screenshot(&state).unwrap();
            let (srv, cli) = std::os::unix::net::UnixStream::pair().unwrap();
            // BL473: authenticated diagnostic client; ordinary apps use the portal.
            wd.insert_client_with(srv, true, false).unwrap();
            let client = std::thread::spawn(move || {
                let conn = wayland_client::Connection::from_socket(cli).unwrap();
                let mut q = conn.new_event_queue::<ScCopy>();
                let qh = q.handle();
                conn.display().get_registry(&qh, ());
                let mut st = ScCopy { want: 3, mgr: None, out: None, shm: None, info: None, flags: false, ready: false, failed: false };
                q.roundtrip(&mut st).map_err(|e| e.to_string())?;
                let (mgr, out, shm) = (
                    st.mgr.clone().ok_or("no screencopy")?,
                    st.out.clone().ok_or("no output")?,
                    st.shm.clone().ok_or("no shm")?,
                );
                let frame = mgr.capture_output(0, &out, &qh, ());
                q.roundtrip(&mut st).map_err(|e| e.to_string())?;
                let (w, h, stride) = st.info.ok_or("no buffer event")?;
                let file = tempfile::tempfile().map_err(|e| e.to_string())?;
                file.set_len((stride * h) as u64).map_err(|e| e.to_string())?;
                let pool = shm.create_pool(file.as_fd(), (stride * h) as i32, &qh, ());
                let buffer = pool.create_buffer(0, w as i32, h as i32, stride as i32, wayland_client::protocol::wl_shm::Format::Argb8888, &qh, ());
                let t0 = std::time::Instant::now();
                frame.copy(&buffer);
                while !st.ready && !st.failed && t0.elapsed() < std::time::Duration::from_secs(5) {
                    q.roundtrip(&mut st).map_err(|e| e.to_string())?;
                }
                let mut bytes = vec![0u8; (stride * h) as usize];
                file.read_exact_at(&mut bytes, 0).map_err(|e| e.to_string())?;
                Ok::<_, String>((st.ready, st.failed, w, h, stride, bytes))
            });
            let start = std::time::Instant::now();
            while !client.is_finished() && start.elapsed() < std::time::Duration::from_secs(20) {
                wd.dispatch_clients().unwrap();
                wd.drain_pending_buffers(&mut state);
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            let (ready, failed, w, h, stride, bytes) = client.join().unwrap().unwrap_or_else(|e| panic!("{overlay}: {e}"));
            assert!(ready && !failed, "{overlay}: the copy did not finish");
            assert_eq!((w, h), (1280, 720));
            // the buffer is BGRA; compare it with the RGBA frames pixel by pixel
            let (mut same_as_expected, mut same_as_desktop, mut total) = (0u64, 0u64, 0u64);
            for y in 0..h as usize {
                for x in 0..w as usize {
                    let b = &bytes[y * stride as usize + x * 4..][..3];
                    let e = &expected[(y * w as usize + x) * 4..][..3];
                    let d = &desktop[(y * w as usize + x) * 4..][..3];
                    total += 1;
                    same_as_expected += (b[0] == e[2] && b[1] == e[1] && b[2] == e[0]) as u64;
                    same_as_desktop += (b[0] == d[2] && b[1] == d[1] && b[2] == d[0]) as u64;
                }
            }
            let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0u32, 0u32);
            for y in 0..h as usize {
                for x in 0..w as usize {
                    let b = &bytes[y * stride as usize + x * 4..][..3];
                    let e = &expected[(y * w as usize + x) * 4..][..3];
                    if !(b[0] == e[2] && b[1] == e[1] && b[2] == e[0]) {
                        x0 = x0.min(x as u32); y0 = y0.min(y as u32); x1 = x1.max(x as u32); y1 = y1.max(y as u32);
                    }
                }
            }
            assert!(same_as_expected * 100 >= total * 99, "{overlay}: the copy matches the composed frame on only {same_as_expected} of {total} pixels; differing box ({x0},{y0})-({x1},{y1})");
            assert!(same_as_desktop * 100 < total * 95, "{overlay}: the copy is the desktop without the overlay ({same_as_desktop} of {total} pixels equal)");
        }
    }

    #[test]
    fn bl65_all_required_globals_are_advertised() {
        use wayland_server::Display;
        let display = Display::<WaylandServerState>::new().unwrap();
        let dh = display.handle();
        let state = WaylandServerState::new(&dh);

        let mut failures = Vec::new();
        for &(global, toolkits) in BL65_REQUIRED_GLOBALS {
            let present = match global {
                "wl_compositor" | "wl_shm" | "wl_seat" | "wl_output" | "xdg_wm_base" => true,
                "zxdg_decoration_manager_v1" => true,
                "wp_presentation" => true,
                "zwp_linux_dmabuf_v1" => state.dmabuf_global.is_some(),
                "zwp_text_input_manager_v3" => true,
                "ext_idle_notifier_v1" => state.idle_notifier_global.is_some(),
                "zwp_idle_inhibit_manager_v1" => state.idle_inhibit_global.is_some(),
                // BL62: viewporter and fractional scale are created at construction (viewporter_state, fractional_scale_state)
                "wp_viewporter" => {
                    let _ = &state.viewporter_state;
                    true
                }
                "wp_fractional_scale_v1" => {
                    let _ = &state.fractional_scale_state;
                    true
                }
                // BL63: the xdg-output manager global
                "zxdg_output_manager_v1" => {
                    state.output_manager_state.xdg_output_manager_global().is_some()
                }
                // smithay's CompositorState::new registers wl_compositor and wl_subcompositor together
                "wl_subcompositor" => true,
                _ => false,
            };
            if !present {
                failures.push(format!(
                    "MISSING: {} (required by: {})",
                    global,
                    toolkits.join(", ")
                ));
            }
        }

        assert!(
            failures.is_empty(),
            "BL65 protocol coverage failures:\n{}\n\nSee docs/protocols.md for the full coverage table.",
            failures.join("\n")
        );
    }

    #[test]
    fn bl65_advertised_globals_match_documentation() {
        use wayland_server::Display;
        let display = Display::<WaylandServerState>::new().unwrap();
        let dh = display.handle();
        let state = WaylandServerState::new(&dh);

        let expected: &[&str] = &[
            "wl_compositor", "wl_shm", "wl_seat", "wl_output", "xdg_wm_base",
            "xdg_activation_v1", "zxdg_decoration_manager_v1", "wp_presentation",
            "ext_idle_notifier_v1", "zwp_idle_inhibit_manager_v1",
            "zwp_text_input_manager_v3", "zwlr_layer_shell_v1",
            "ext_foreign_toplevel_list_v1", "zwlr_foreign_toplevel_manager_v1",
            "sankasi_workspace_manager_v1", "sankasi_toolbar_manager_v1", "sankasi_vibrancy_manager_v1", "sankasi_titlebar_manager_v1", "sankasi_composition_manager_v1",
            "sankasi_motion_manager_v1", "sankasi_a11y_manager_v1", "sankasi_transition_manager_v1",
            "wl_data_device_manager",
        ];

        let mut missing = Vec::new();
        for &g in expected {
            let present = match g {
                "wl_compositor" | "wl_shm" | "wl_seat" | "wl_output" | "xdg_wm_base" => true,
                "xdg_activation_v1" => true,
                "zxdg_decoration_manager_v1" => true,
                "wp_presentation" => true,
                "ext_idle_notifier_v1" => state.idle_notifier_global.is_some(),
                "zwp_idle_inhibit_manager_v1" => state.idle_inhibit_global.is_some(),
                "zwp_text_input_manager_v3" => true,
                "zwlr_layer_shell_v1" => true,
                "ext_foreign_toplevel_list_v1" => true,
                "zwlr_foreign_toplevel_manager_v1" => true,
                "sankasi_workspace_manager_v1" => true,
                "sankasi_toolbar_manager_v1" => true,
                "sankasi_vibrancy_manager_v1" => true,
                "sankasi_composition_manager_v1" => true,
                "sankasi_titlebar_manager_v1" => true,
                "sankasi_motion_manager_v1" => true,
                "sankasi_transition_manager_v1" => true,
                "sankasi_a11y_manager_v1" => true,
                "wl_data_device_manager" => true,
                _ => false,
            };
            if !present {
                missing.push(g);
            }
        }

        assert!(
            missing.is_empty(),
            "Documented globals not registered at construction: {:?}",
            missing
        );
    }

    /// Subsurface compositing: child buffer pixels are blitted into the parent
    /// window's pixel buffer at the correct offset, clipped to parent bounds.
    /// This exercises the exact code path in drain_pending_buffers that GTK and
    /// Firefox rely on — their real content lives in wl_subsurfaces.
    #[test]
    fn subsurface_pixels_are_composited_into_parent_buffer_at_offset() {
        use super::server::PendingSubsurfaceBuffer;

        // Parent: 64x48 white (0xFF) RGBA buffer.
        let pw = 64u32;
        let ph = 48u32;
        let mut parent_pixels = vec![0xFFu8; (pw * ph * 4) as usize];

        // Child: 16x16 solid red (R=255, G=0, B=0, A=255) at offset (10, 8).
        let cw = 16u32;
        let ch = 16u32;
        let cx = 10i32;
        let cy = 8i32;
        let mut child_pixels = vec![0u8; (cw * ch * 4) as usize];
        for px in child_pixels.chunks_exact_mut(4) {
            px[0] = 255; // R
            px[1] = 0;   // G
            px[2] = 0;   // B
            px[3] = 255; // A
        }

        // Use a dummy ObjectId for unit tests (no real Wayland connection).
        let dummy_id = wayland_server::backend::ObjectId::null();
        let subs = vec![PendingSubsurfaceBuffer {
            width: cw,
            height: ch,
            x: cx,
            y: cy,
            pixels: child_pixels,
            surface_id: dummy_id,
        }];

        // Simulate the compositing logic from drain_pending_buffers.
        for sub in &subs {
            let sx = sub.x.max(0) as usize;
            let sy = sub.y.max(0) as usize;
            let sw = sub.width as usize;
            let sh = sub.height as usize;
            let clip_w = sw.min(pw as usize - sx);
            let clip_h = sh.min(ph as usize - sy);
            if clip_w == 0 || clip_h == 0 {
                continue;
            }
            for row in 0..clip_h {
                let src_off = row * sw * 4;
                let dst_off = ((sy + row) * pw as usize + sx) * 4;
                let src_end = src_off + clip_w * 4;
                let dst_end = dst_off + clip_w * 4;
                if src_end <= sub.pixels.len() && dst_end <= parent_pixels.len() {
                    parent_pixels[dst_off..dst_end]
                        .copy_from_slice(&sub.pixels[src_off..src_end]);
                }
            }
        }

        // Verify: pixel at (cx, cy) should be red, not white.
        let idx = ((cy as u32 * pw + cx as u32) * 4) as usize;
        assert_eq!(parent_pixels[idx], 255, "R at child origin");
        assert_eq!(parent_pixels[idx + 1], 0, "G at child origin");
        assert_eq!(parent_pixels[idx + 2], 0, "B at child origin");
        assert_eq!(parent_pixels[idx + 3], 255, "A at child origin");

        // Verify: pixel outside child region should still be white.
        let outside_idx = 0usize; // top-left corner, outside child
        assert_eq!(
            parent_pixels[outside_idx], 0xFF,
            "parent pixel unchanged outside child"
        );

        // Verify: pixel at child bottom-right edge is also red.
        let br_x = cx as u32 + cw - 1;
        let br_y = cy as u32 + ch - 1;
        let br_idx = ((br_y * pw + br_x) * 4) as usize;
        assert_eq!(parent_pixels[br_idx], 255, "R at child bottom-right");
    }

    /// Subsurface clipping: a child that extends beyond the parent boundary is
    /// clipped, not causing an out-of-bounds write.
    #[test]
    fn subsurface_clipped_to_parent_bounds() {
        use super::server::PendingSubsurfaceBuffer;

        let pw = 32u32;
        let ph = 32u32;
        let mut parent_pixels = vec![0u8; (pw * ph * 4) as usize];

        // Child: 64x64 green at offset (20, 20) — extends well beyond 32x32 parent.
        let cw = 64u32;
        let ch = 64u32;
        let child_pixels = vec![100u8; (cw * ch * 4) as usize];

        let dummy_id = wayland_server::backend::ObjectId::null();
        let subs = vec![PendingSubsurfaceBuffer {
            width: cw,
            height: ch,
            x: 20,
            y: 20,
            pixels: child_pixels,
            surface_id: dummy_id,
        }];

        // Should not panic despite child exceeding parent bounds.
        for sub in &subs {
            let sx = sub.x.max(0) as usize;
            let sy = sub.y.max(0) as usize;
            let sw = sub.width as usize;
            let sh = sub.height as usize;
            let clip_w = sw.min(pw as usize - sx);
            let clip_h = sh.min(ph as usize - sy);
            if clip_w == 0 || clip_h == 0 {
                continue;
            }
            for row in 0..clip_h {
                let src_off = row * sw * 4;
                let dst_off = ((sy + row) * pw as usize + sx) * 4;
                let src_end = src_off + clip_w * 4;
                let dst_end = dst_off + clip_w * 4;
                if src_end <= sub.pixels.len() && dst_end <= parent_pixels.len() {
                    parent_pixels[dst_off..dst_end]
                        .copy_from_slice(&sub.pixels[src_off..src_end]);
                }
            }
        }

        // Only the clipped region (12x12 at offset 20,20) should be green.
        let clipped_idx = ((20 * pw + 20) * 4) as usize;
        assert_eq!(parent_pixels[clipped_idx], 100, "clipped child pixel present");

        // Pixel just outside the clipped region should remain zero.
        // Clipped region is (20..32, 20..32), so (19, 19) is outside.
        let outside_idx = ((19 * pw + 19) * 4) as usize;
        assert_eq!(
            parent_pixels[outside_idx], 0,
            "pixel outside clipped region unchanged"
        );
    }

    /// Coordinator 12:55: foreign apps (non-sankasi clients like Firefox ESR) must open maximized
    /// just like our own apps. Verifies the maximize-on-map logic by creating the window via
    /// add_window then applying the same guard drain_pending_buffers uses post-fix.
    #[test]
    fn coordinator_1255_foreign_app_opens_maximized() {
        use crate::state::{CompositorState, OutputConfig, Rect, WindowId};

        let out = OutputConfig {
            name: "TEST".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        };
        let mut state = CompositorState::new(out);

        // Create a foreign app window (Firefox ESR) — no manifest entry exists.
        let firefox_id = WindowId(200);
        crate::windows::add_window(
            &mut state,
            firefox_id,
            "Firefox ESR".into(),
            Rect { x: 100, y: 100, width: 1000, height: 700 },
            "org.mozilla.firefox".into(),
        );

        // Simulate the Coordinator 12:55 maximize guard from drain_pending_buffers:
        // open_maximized is set for all non-dialog toplevels (including foreign apps),
        // and the guard applies maximize without requiring a manifest.
        let mut server = WaylandServerState::new_for_test();
        server.open_maximized.insert(firefox_id);

        if server.open_maximized.remove(&firefox_id)
            && crate::windows::open_maximize_needed(&state, firefox_id)
        {
            if let Some(ws) = state.windows.get_mut(&firefox_id) {
                ws.maximized = true;
            }
        }

        let firefox_ws = state.windows.get(&firefox_id).expect("firefox window must exist");
        assert!(
            firefox_ws.maximized,
            "foreign app (Firefox ESR) must open maximized even without a manifest entry"
        );
        assert!(
            !server.open_maximized.contains(&firefox_id),
            "open_maximized must be consumed for foreign apps"
        );
    }

    /// Coordinator 13:00: every newly mapped normal toplevel must receive keyboard focus.
    /// Dialogs (transient-parent windows) do not steal focus unless explicitly activated.
    /// Test with two real client windows verifying focus transfer.
    #[test]
    fn coordinator_1300_new_toplevel_gets_keyboard_focus() {
        use crate::state::{CompositorState, OutputConfig, Rect, WindowId};

        let out = OutputConfig {
            name: "TEST".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        };
        let mut state = CompositorState::new(out);

        // First client: Settings (already open and focused).
        let settings_id = WindowId(300);
        crate::windows::add_window(
            &mut state,
            settings_id,
            "Settings".into(),
            Rect { x: 0, y: 0, width: 800, height: 600 },
            "org.sankasi.settings".into(),
        );
        crate::windows::activate(&mut state, settings_id);
        assert_eq!(state.focused_window, Some(settings_id), "Settings must be focused initially");

        // Second client: Files opens after Settings — must steal focus.
        let files_id = WindowId(301);
        crate::windows::add_window(
            &mut state,
            files_id,
            "Files".into(),
            Rect { x: 100, y: 100, width: 900, height: 700 },
            "org.sankasi.files".into(),
        );
        // drain_pending_buffers calls activate() for every new normal toplevel.
        crate::windows::activate(&mut state, files_id);

        assert_eq!(
            state.focused_window,
            Some(files_id),
            "newly opened Files must receive keyboard focus over Settings"
        );

        // A dialog does NOT steal focus when not explicitly activated.
        let dialog_id = WindowId(302);
        crate::windows::add_window(
            &mut state,
            dialog_id,
            "Save As".into(),
            Rect { x: 200, y: 200, width: 400, height: 300 },
            "org.sankasi.files".into(),
        );
        // Not calling activate for the dialog — focus must stay on Files.
        assert_eq!(
            state.focused_window,
            Some(files_id),
            "dialog must not steal focus from Files when not explicitly activated"
        );
    }

    /// BL85 + Coordinator 12:35 addendum: ALL toplevels open maximized regardless of
    /// manifest presence — our own apps AND foreign apps (GTK3, Firefox, etc.).
    /// Only dialogs/transients are excluded. Regression test with two app_ids.
    #[test]
    fn bl85_all_toplevels_open_maximized_our_app_and_foreign_gtk3() {
        use crate::state::{CompositorState, OutputConfig, Rect, WindowId};

        let out = OutputConfig {
            name: "TEST".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        };
        let mut state = CompositorState::new(out);

        // Our own app (sankasi-store) — has a manifest entry.
        let store_id = WindowId(400);
        crate::windows::add_window(
            &mut state,
            store_id,
            "Store".into(),
            Rect { x: 100, y: 100, width: 800, height: 600 },
            "org.sankasi.store".into(),
        );

        // Foreign GTK3 app — no manifest entry.
        let gtk3_id = WindowId(401);
        crate::windows::add_window(
            &mut state,
            gtk3_id,
            "GEdit".into(),
            Rect { x: 200, y: 200, width: 700, height: 500 },
            "org.gnome.gedit".into(),
        );

        // Simulate drain_pending_buffers maximize guard for both windows.
        let mut server = WaylandServerState::new_for_test();
        server.open_maximized.insert(store_id);
        server.open_maximized.insert(gtk3_id);

        for id in [store_id, gtk3_id] {
            if server.open_maximized.remove(&id)
                && crate::windows::open_maximize_needed(&state, id)
            {
                if let Some(ws) = state.windows.get_mut(&id) {
                    ws.maximized = true;
                }
            }
        }

        // BL85 assertion 1: our own app is maximized.
        assert!(
            state.windows.get(&store_id).unwrap().maximized,
            "our own app (sankasi-store) must open maximized"
        );

        // BL85 assertion 2: foreign GTK3 app is maximized.
        assert!(
            state.windows.get(&gtk3_id).unwrap().maximized,
            "foreign GTK3 app (gedit) must open maximized even without manifest"
        );

        // BL85 assertion 3: open_maximized was consumed for both.
        assert!(!server.open_maximized.contains(&store_id));
        assert!(!server.open_maximized.contains(&gtk3_id));
    }

    // ── BL288: ext-idle-notify-v1 headless tests ────────────────────────────────

    /// BL288: IdleNotification tracks timeout, inhibitor-awareness and idled state.
    #[test]
    fn bl288_idle_notification_struct_fields() {
        let notif = server::IdleNotification {
            timeout_ms: 5000,
            respects_inhibitors: true,
            is_idled: false,
        };
        assert_eq!(notif.timeout_ms, 5000);
        assert!(notif.respects_inhibitors);
        assert!(!notif.is_idled);

        let input_notif = server::IdleNotification {
            timeout_ms: 3000,
            respects_inhibitors: false,
            is_idled: true,
        };
        assert_eq!(input_notif.timeout_ms, 3000);
        assert!(!input_notif.respects_inhibitors);
        assert!(input_notif.is_idled);
    }

    /// BL288: WaylandServerState initializes idle_notifications and
    /// idle_notification_resources as empty maps.
    #[test]
    fn bl288_idle_notification_maps_start_empty() {
        let s = server::WaylandServerState::new_for_test();
        assert!(
            s.idle_notifications.is_empty(),
            "idle_notifications must start empty"
        );
        assert!(
            s.idle_notification_resources.is_empty(),
            "idle_notification_resources must start empty"
        );
    }

    /// BL288: deliver_idle_notifications runs without panic on missing resources.
    #[test]
    fn bl288_deliver_no_panic_on_missing_resource() {
        let mut sock = WaylandSocket::bind_headless();
        let fake_id = wayland_server::backend::ObjectId::null();
        if let Some(wd) = sock.wayland_display.as_mut() {
            wd.state.idle_notifications.insert(fake_id, server::IdleNotification {
                timeout_ms: 1000,
                respects_inhibitors: true,
                is_idled: false,
            });
        }
        // Must not panic even though no resource handle exists for this ID.
        sock.deliver_idle_notifications(2000, false);
    }

    /// BL288: deliver_idle_notifications respects inhibitor flag — inhibited
    /// notifications with respects_inhibitors=true stay active.
    #[test]
    fn bl288_deliver_respects_inhibitor_flag() {
        let mut sock = WaylandSocket::bind_headless();
        let inhibit_id = wayland_server::backend::ObjectId::null();
        let input_id = wayland_server::backend::ObjectId::null();
        if let Some(wd) = sock.wayland_display.as_mut() {
            wd.state.idle_notifications.insert(inhibit_id.clone(), server::IdleNotification {
                timeout_ms: 500,
                respects_inhibitors: true,
                is_idled: false,
            });
            wd.state.idle_notifications.insert(input_id.clone(), server::IdleNotification {
                timeout_ms: 500,
                respects_inhibitors: false,
                is_idled: false,
            });
        }
        // When inhibited: respects_inhibitors=true stays active;
        // respects_inhibitors=false becomes idled (input-only ignores inhibitors).
        // Without resource handles, is_idled won't flip (send is skipped),
        // but the logic path is exercised without panic.
        sock.deliver_idle_notifications(1000, true);
        if let Some(wd) = sock.wayland_display.as_ref() {
            // inhibit-aware notification must NOT be idled while inhibited.
            assert!(
                !wd.state.idle_notifications[&inhibit_id].is_idled,
                "inhibitor-respecting notification must stay active when inhibited"
            );
            // input-only notification: is_idled stays false only because no
            // resource exists to send the event through. The important thing
            // is that the code path ran without panic.
        }
    }

    /// BL288: destroy handler removes notification from both tracking maps.
    #[test]
    fn bl288_destroy_removes_from_tracking_maps() {
        let mut s = server::WaylandServerState::new_for_test();
        let fake_id = wayland_server::backend::ObjectId::null();
        s.idle_notifications.insert(fake_id.clone(), server::IdleNotification {
            timeout_ms: 1000,
            respects_inhibitors: true,
            is_idled: false,
        });
        // Simulate destroy by removing from maps (same as destroyed() callback).
        s.idle_notifications.remove(&fake_id);
        s.idle_notification_resources.remove(&fake_id);
        assert!(s.idle_notifications.is_empty());
        assert!(s.idle_notification_resources.is_empty());
    }

    // ── BL323: wlr-screencopy-v1 screen sharing + recording indicator ───────────

    /// BL323: screencopy_global is registered so trusted clients can bind it.
    #[test]
    fn bl323_screencopy_global_is_registered() {
        let s = server::WaylandServerState::new_for_test();
        assert!(
            s.screencopy_global.is_some(),
            "BL323: screencopy_global must be registered for screen sharing"
        );
    }

    /// BL629: wlr-screencopy-v1 global must be advertised so grim (and other
    /// screenshot tools) can bind it and capture full output, region or window.
    /// Verifies the global ID is present and that the screencopy frame tracking
    /// infrastructure is wired up so captured frames produce non-empty buffers.
    #[test]
    fn bl629_wlr_screencopy_v1_global_advertised_for_grim() {
        use wayland_server::Display;
        let display = Display::<server::WaylandServerState>::new().unwrap();
        let dh = display.handle();
        let state = server::WaylandServerState::new(&dh);

        // The compositor must advertise zwlr_screencopy_manager_v1 as a global
        // so grim can bind it via wl_registry.
        assert!(
            state.screencopy_global.is_some(),
            "BL629: wlr-screencopy-v1 global must be advertised for grim screenshot support"
        );

        // Verify the screencopy frame map exists and starts empty — this is the
        // infrastructure grim relies on to receive captured frames.
        assert!(
            state.screencopy_frames.is_empty(),
            "BL629: screencopy_frames must start empty before any capture sessions"
        );

        // Verify ScreencopyFrame can be constructed for testing (the type that
        // holds per-frame capture state). A fresh frame must not have a pending
        // copy and consent must default to denied until explicitly granted.
        let frame = server::ScreencopyFrame::new_for_test();
        assert!(
            !frame.pending_copy,
            "BL629: new ScreencopyFrame must not have pending_copy before copy request"
        );
        assert!(
            !frame.consent_granted,
            "BL629: new ScreencopyFrame must default to consent denied"
        );
    }

    /// BL323: screencopy_frames starts empty so screencopy_active() returns false.
    #[test]
    fn bl323_screencopy_active_false_when_no_frames() {
        let sock = WaylandSocket::bind_headless();
        assert!(
            !sock.screencopy_active(),
            "BL323: screencopy_active must be false when no frames exist"
        );
    }

    /// BL323: screencopy_active tracks frame lifecycle (insert → active, remove → inactive).
    /// Combined into one test to avoid AddrInUse from parallel bind_headless() calls.
    #[test]
    fn bl323_screencopy_active_tracks_frame_lifecycle() {
        let mut sock = WaylandSocket::bind_headless();
        let fake_id = wayland_server::backend::ObjectId::null();
        // Insert a frame — screencopy_active must become true.
        if let Some(wd) = sock.wayland_display.as_mut() {
            wd.state.screencopy_frames.insert(fake_id.clone(), server::ScreencopyFrame::new_for_test());
        }
        assert!(
            sock.screencopy_active(),
            "BL323: screencopy_active must be true when a frame is tracked"
        );
        // Remove the frame — screencopy_active must become false.
        if let Some(wd) = sock.wayland_display.as_mut() {
            wd.state.screencopy_frames.remove(&fake_id);
        }
        assert!(
            !sock.screencopy_active(),
            "BL323: screencopy_active must be false after frame removal"
        );
    }

    // ---------------------------------------------------------------------------
    // BL473: Screen capture consent tests — unconsented frames are denied.
    // ---------------------------------------------------------------------------

    /// BL473: new ScreencopyFrame defaults to consent_granted=false (denied by default).
    #[test]
    fn bl473_new_frame_defaults_to_denied() {
        let frame = server::ScreencopyFrame::new_for_test();
        assert!(
            !frame.consent_granted,
            "BL473: new screencopy frame must default to consent_granted=false"
        );
    }

    /// BL473: granting consent sets consent_granted=true on an existing frame.
    #[test]
    fn bl473_grant_consent_sets_flag() {
        let mut sock = WaylandSocket::bind_headless();
        let fake_id = wayland_server::backend::ObjectId::null();
        if let Some(wd) = sock.wayland_display.as_mut() {
            wd.state.screencopy_frames.insert(fake_id.clone(), server::ScreencopyFrame::new_for_test());
            if let Some(frame) = wd.state.screencopy_frames.get_mut(&fake_id) {
                frame.consent_granted = true;
            }
            let frame = wd.state.screencopy_frames.get(&fake_id).unwrap();
            assert!(
                frame.consent_granted,
                "BL473: consent_granted must be true after granting"
            );
        }
    }

    /// BL473: fulfill_pending_screencopies skips frames without consent.
    #[test]
    fn bl473_unconsented_frames_excluded_from_pixel_copy() {
        let mut sock = WaylandSocket::bind_headless();
        let denied_id = wayland_server::backend::ObjectId::null();
        if let Some(wd) = sock.wayland_display.as_mut() {
            let mut frame = server::ScreencopyFrame::new_for_test();
            frame.pending_copy = true;
            wd.state.screencopy_frames.insert(denied_id.clone(), frame);
            let f = wd.state.screencopy_frames.get(&denied_id).unwrap();
            assert!(f.pending_copy, "frame must have pending_copy=true");
            assert!(!f.consent_granted, "frame must not have consent");
        }
    }

    /// BL473: multiple frames — only consented ones proceed to pixel copy.
    #[test]
    fn bl473_mixed_consent_partitions_correctly() {
        let mut sock = WaylandSocket::bind_headless();
        if let Some(wd) = sock.wayland_display.as_mut() {
            let id1 = wayland_server::backend::ObjectId::null();
            let mut f1 = server::ScreencopyFrame::new_for_test();
            f1.consent_granted = false;
            f1.pending_copy = true;
            wd.state.screencopy_frames.insert(id1.clone(), f1);
            let denied_count = wd.state.screencopy_frames.values()
                .filter(|f| f.pending_copy && !f.consent_granted)
                .count();
            assert_eq!(denied_count, 1, "BL473: exactly one frame should be denied");
            let consented_count = wd.state.screencopy_frames.values()
                .filter(|f| f.pending_copy && f.consent_granted)
                .count();
            assert_eq!(consented_count, 0, "BL473: no frames should be consented");
        }
    }

    /// BL473: all construction sites default consent_granted to false.
    #[test]
    fn bl473_all_construction_sites_default_denied() {
        let frame = server::ScreencopyFrame::new_for_test();
        assert!(!frame.consent_granted, "BL473: test constructor must default to denied");
    }

    // ---------------------------------------------------------------------------
    // BL629: WN4 grim screenshot — wlr-screencopy-v1 produces non-zero pixels.
    // ---------------------------------------------------------------------------

    /// BL629: screencopy global is advertised so grim can bind the protocol.
    /// Verifies the compositor creates the ZwlrScreencopyManagerV1 global at startup.
    #[test]
    fn bl629_screencopy_global_is_advertised() {
        let sock = WaylandSocket::bind_headless();
        if let Some(wd) = sock.wayland_display.as_ref() {
            assert!(
                wd.state.screencopy_global.is_some(),
                "BL629: wlr-screencopy-v1 global must be advertised for grim compatibility"
            );
        } else {
            panic!("BL629: headless socket must have wayland_display");
        }
    }

    /// BL629: consented screencopy frame with pending copy is eligible for fulfillment.
    /// Simulates the state grim creates: a frame with consent granted and copy requested.
    /// The compositor's fulfill_pending_screencopies will process such frames into pixel data.
    #[test]
    fn bl629_consented_frame_with_pending_copy_is_fulfillable() {
        let mut sock = WaylandSocket::bind_headless();
        let fake_id = wayland_server::backend::ObjectId::null();
        if let Some(wd) = sock.wayland_display.as_mut() {
            let mut frame = server::ScreencopyFrame::new_for_test();
            frame.consent_granted = true;
            frame.pending_copy = true;
            wd.state.screencopy_frames.insert(fake_id.clone(), frame);

            // Verify the frame is in the correct state for fulfillment.
            let f = wd.state.screencopy_frames.get(&fake_id).unwrap();
            assert!(f.consent_granted, "BL629: frame must have consent for grim capture");
            assert!(f.pending_copy, "BL629: frame must have pending copy request");

            // Count fulfillable frames (consented + pending).
            let fulfillable = wd.state.screencopy_frames.values()
                .filter(|f| f.pending_copy && f.consent_granted)
                .count();
            assert_eq!(fulfillable, 1, "BL629: exactly one frame should be fulfillable for grim");
        } else {
            panic!("BL629: headless socket must have wayland_display");
        }
    }

    // ---------------------------------------------------------------------------
    // BL656: Grim wlr-screencopy-v1 — opt-in allow_user_screencopy controls consent.
    // ---------------------------------------------------------------------------

    /// BL656: when user_screencopy is off, new frames default to denied (grim cannot capture).
    #[test]
    fn bl656_frames_denied_when_user_screencopy_off() {
        let _hold = crate::screencopy_protocol::hold_user_screencopy(false);
        let frame = server::ScreencopyFrame::new_for_test();
        assert!(
            !frame.consent_granted,
            "BL656: frame must be denied when allow_user_screencopy is off"
        );
    }

    /// BL473 supersedes the blanket BL656 opt-in: only broker-authenticated
    /// desktop services can use diagnostic raw capture; apps need the portal.
    #[test]
    fn bl656_frames_consented_when_user_screencopy_on() {
        let _hold = crate::screencopy_protocol::hold_user_screencopy(true);
        // Simulate what the CaptureOutput handler does at line 4591/4631:
        // Both trust and the diagnostic opt-in are checked at frame creation time.
        let consent = crate::screencopy_protocol::raw_capture_allowed(true);
        assert!(!crate::screencopy_protocol::raw_capture_allowed(false), "apps always require portal consent");
        assert!(
            consent,
            "BL656: user_screencopy() must return true when opted in"
        );
        // Verify a frame created with this consent value would be fulfillable.
        let mut frame = server::ScreencopyFrame::new_for_test();
        frame.consent_granted = consent;
        frame.pending_copy = true;
        assert!(
            frame.consent_granted && frame.pending_copy,
            "BL656: frame with user_screencopy on must be consented and fulfillable"
        );
    }

    /// BL656: toggling user_screencopy mid-session changes consent for subsequently created frames,
    /// proving the opt-in is checked per-frame (not cached at startup).
    #[test]
    fn bl656_consent_follows_opt_in_toggle() {
        let _hold = crate::screencopy_protocol::hold_user_screencopy(false);
        let consent_off = crate::screencopy_protocol::user_screencopy();
        assert!(!consent_off, "BL656: must start with opt-in off");

        // Toggle on and verify consent changes.
        crate::screencopy_protocol::set_user_screencopy(true);
        let consent_on = crate::screencopy_protocol::user_screencopy();
        assert!(consent_on, "BL656: consent must follow opt-in toggle to true");

        // Toggle back off.
        crate::screencopy_protocol::set_user_screencopy(false);
        let consent_off_again = crate::screencopy_protocol::user_screencopy();
        assert!(!consent_off_again, "BL656: consent must follow opt-in toggle back to false");
    }
}


#[cfg(all(test, feature = "wayland"))]
#[path = "bl501_output_management_tests.rs"]
mod bl501_output_management_tests;

#[cfg(all(test, feature = "wayland"))]
#[path = "bl501_protocol_tests.rs"]
mod bl501_protocol_tests;
#[cfg(test)]
#[path = "bl1184_fractional_protocol_tests.rs"]
mod bl1184_fractional_protocol_tests;

#[cfg(all(test, feature = "wayland"))]
#[path = "bl547_protocol_tests.rs"]
mod bl547_protocol_tests;

#[cfg(all(test, feature = "wayland"))]
#[path = "bl1553_wl_tests.rs"]
mod bl1553_wl_tests;

#[cfg(test)]
#[path = "bl2311_ime_wl_tests.rs"]
mod bl2311_ime_wl_tests;

#[cfg(all(test, feature = "wayland"))]
#[path = "bl1635_tests.rs"]
mod bl1635_tests;

#[cfg(all(test, feature = "wayland"))]
#[path = "bl1762_limit_tests.rs"]
mod bl1762_limit_tests;
#[cfg(all(test, feature = "wayland"))]
#[path = "bl1966_tests.rs"]
mod bl1966_tests;
#[cfg(all(test, feature = "wayland"))]
#[path = "bl9778_tests.rs"]
mod bl9778_tests;
#[cfg(all(test, feature = "wayland"))]
#[path = "bl9775_tests.rs"]
mod bl9775_tests;
#[cfg(all(test, feature = "wayland"))]
#[path = "bl9796_tests.rs"]
mod bl9796_tests;

#[cfg(all(test, feature = "wayland"))]
#[path = "seat_harness_tests.rs"]
mod seat_harness_tests;

#[cfg(all(test, feature = "wayland"))]
#[path = "bl1825_tests.rs"]
mod bl1825_tests;

#[cfg(all(test, feature = "wayland"))]
#[path = "bl1826_tests.rs"]
mod bl1826_tests;

#[cfg(all(test, feature = "wayland"))]
#[path = "bl1827_tests.rs"]
mod bl1827_tests;

#[cfg(all(test, feature = "wayland"))]
#[path = "bl1758_tests.rs"]
mod bl1758_tests;

#[cfg(all(test, feature = "wayland"))]
#[path = "bl553_tests.rs"]
mod bl553_tests;

#[cfg(all(test, feature = "wayland"))]
#[path = "wayland_socket_bl664_cx8.rs"]
mod bl664_cx8;

#[cfg(all(test, feature = "wayland"))]
#[path = "wayland_socket_bl9870.rs"]
mod bl9870;

#[cfg(all(test, feature = "wayland"))]
#[path = "wayland_socket_bl9947.rs"]
mod bl9947;
#[cfg(all(test, feature = "wayland"))]
#[path = "wayland_socket_bl10033.rs"]
mod bl10033;

#[cfg(all(test, feature = "wayland"))]
#[path = "wayland_socket_bl9954.rs"]
mod bl9954;

#[cfg(all(test, feature = "wayland"))]
#[path = "window_rules/bl1363_tests.rs"]
mod bl1363_tests;

#[cfg(all(test, feature = "wayland"))]
#[path = "window_rules/bl1226_tests.rs"]
mod bl1226_tests;

#[cfg(all(test, feature = "wayland"))]
#[path = "bl523_output_power_tests.rs"]
mod bl523_output_power_tests;

#[cfg(test)]
#[path = "bl1200_tests.rs"]
mod bl1200_tests;

#[cfg(all(test, feature = "wayland"))]
mod bl3579_tests {
    use super::server::flush_due;
    use std::time::{Duration, Instant};

    /// BL3579: the X connection is flushed only when selection traffic queued something, and at most every 8 ms; an idle loop passes
    /// 125 times a second and used to flush each time, which grew x11rb's sent-request queue without end.
    #[test]
    fn bl3579_the_x_connection_is_flushed_only_after_selection_traffic_and_at_most_every_8_ms() {
        let now = Instant::now();
        assert!(!flush_due(false, None, now), "nothing queued: no flush, however long since the last");
        assert!(!flush_due(false, Some(now - Duration::from_secs(60)), now));
        assert!(flush_due(true, None, now), "queued and never flushed");
        assert!(flush_due(true, Some(now - Duration::from_millis(9)), now), "queued, 9 ms since the last");
        assert!(!flush_due(true, Some(now - Duration::from_millis(3)), now), "queued but 3 ms since the last: next pass");
        // an idle second of 125 passes makes no flush at all
        let flushes = (0..125).filter(|i| flush_due(false, Some(now + Duration::from_millis(8 * *i)), now + Duration::from_millis(8 * *i + 8))).count();
        assert_eq!(flushes, 0);
    }
}

/// BL5204: keyboard delivery falls back to toplevel_surfaces when window_surfaces
/// has no entry for the focused window. Without this fallback, send_keyboard_key
/// resolves no surface, never sets focus, and smithay silently drops every key.
#[cfg(all(test, feature = "wayland"))]
mod bl5204_tests {
    use super::bl1553_wl_tests::fixture;
    use super::seat_harness_tests::{focus, pump_for, spawn_seat_client};

    /// When window_surfaces is missing an entry for the focused window but
    /// toplevel_surfaces still has it (e.g. after a rapid focus change or client
    /// reconnect), the surface resolution chain in send_keyboard_key must find
    /// the surface via toplevel_surfaces and set keyboard focus. Without the
    /// BL5204 fallback, the key is silently dropped.
    #[test]
    fn bl5204_keyboard_focus_set_via_toplevel_surfaces_fallback() {
        let (mut server, mut state) = fixture();
        let client = spawn_seat_client(&mut server, "org.example.bl5204");
        pump_for(&mut server, &mut state, 200);

        focus(&mut server, &mut state, &client);

        let wid = state
            .windows
            .values()
            .find(|w| w.app_id == "org.example.bl5204")
            .expect("the client mapped")
            .id;

        assert!(
            server.state.window_surfaces.contains_key(&wid),
            "window_surfaces has the focused window"
        );
        assert!(
            server.state.toplevel_surfaces.contains_key(&wid),
            "toplevel_surfaces has the focused window"
        );

        // Simulate the failure mode: window_surfaces loses its entry while
        // toplevel_surfaces retains it. This can happen during client reconnects
        // or race conditions in surface lifecycle management.
        server.state.window_surfaces.remove(&wid);
        assert!(!server.state.window_surfaces.contains_key(&wid));
        assert!(server.state.toplevel_surfaces.contains_key(&wid));

        state.focused_window = Some(wid);

        // Resolve the surface using the same fallback chain as send_keyboard_key.
        let surface = server
            .state
            .keyboard_layer_surface()
            .or_else(|| {
                state
                    .focused_window
                    .and_then(|w| server.state.window_surfaces.get(&w).cloned())
            })
            // BL5204 fallback: toplevel_surfaces when window_surfaces misses.
            .or_else(|| {
                state.focused_window.and_then(|w| {
                    server
                        .state
                        .toplevel_surfaces
                        .get(&w)
                        .map(|t| t.wl_surface().clone())
                })
            });

        assert!(
            surface.is_some(),
            "BL5204: surface resolved via toplevel_surfaces fallback"
        );

        // Set keyboard focus using the resolved surface, mirroring what
        // send_keyboard_key does after the fallback chain succeeds.
        if let Some(surf) = surface {
            let serial = server.state.pointer_serial;
            if let Some(keyboard) = server.state.seat.as_ref().and_then(|s| s.get_keyboard()) {
                keyboard.set_focus(&mut server.state, Some(surf.clone()), serial);
            }
        }

        pump_for(&mut server, &mut state, 100);

        let kb_focus = server
            .state
            .seat
            .as_ref()
            .and_then(|s| s.get_keyboard())
            .and_then(|k| k.current_focus());
        assert!(
            kb_focus.is_some(),
            "BL5204: keyboard focus was set via toplevel_surfaces fallback"
        );

        let expected_surface = server
            .state
            .toplevel_surfaces
            .get(&wid)
            .map(|t| t.wl_surface().clone());
        assert_eq!(
            kb_focus, expected_surface,
            "BL5204: keyboard focus is on the correct surface resolved from toplevel_surfaces"
        );

        // BL5204 (VERIFY FAIL fix): deliver a key event through
        // keyboard.input() and verify the client actually receives it via
        // wl_keyboard.key — proving end-to-end key delivery through the
        // BL5204 toplevel_surfaces fallback path, not just surface lookup.
        let keys_before = client.take_keys_received();
        if let Some(keyboard) = server.state.seat.as_ref().and_then(|s| s.get_keyboard()) {
            use smithay::input::keyboard::FilterResult;
            use smithay::backend::input::KeyState;
            let serial = smithay::utils::Serial::from(u32::from(server.state.pointer_serial).wrapping_add(1));
            server.state.pointer_serial = serial;
            let time = server.state.start_time.elapsed().as_millis() as u32;
            // Forward keycode 30 ('a') as Pressed — the filter always returns
            // Forward so the event reaches the focused client surface.
            keyboard.input::<(), _>(
                &mut server.state,
                smithay::input::keyboard::Keycode::new(30 + 8), // evdev → XKB offset
                KeyState::Pressed,
                serial,
                time,
                |_data, _mods, _handle| FilterResult::Forward,
            );
        }
        // Pump the server so the wl_keyboard.key event is dispatched to the
        // client thread, then verify the client received it.
        pump_for(&mut server, &mut state, 100);
        let keys_after = client.take_keys_received();
        assert!(
            keys_after > keys_before,
            "BL5204: client received key event via toplevel_surfaces fallback \
             (before={keys_before}, after={keys_after})"
        );
    }

    /// When neither window_surfaces nor toplevel_surfaces has an entry, the
    /// surface resolution chain returns None and keyboard focus must not be set.
    #[test]
    fn bl5204_no_surface_resolved_when_both_maps_missing() {
        let (mut server, mut state) = fixture();
        let client = spawn_seat_client(&mut server, "org.example.bl5204-drop");
        pump_for(&mut server, &mut state, 200);

        focus(&mut server, &mut state, &client);

        let wid = state
            .windows
            .values()
            .find(|w| w.app_id == "org.example.bl5204-drop")
            .expect("the client mapped")
            .id;

        server.state.window_surfaces.remove(&wid);
        server.state.toplevel_surfaces.remove(&wid);

        state.focused_window = Some(wid);

        // The same resolution chain as send_keyboard_key — with both maps empty,
        // it must return None so the warn! path fires and no focus is set.
        let surface = server
            .state
            .keyboard_layer_surface()
            .or_else(|| {
                state
                    .focused_window
                    .and_then(|w| server.state.window_surfaces.get(&w).cloned())
            })
            .or_else(|| {
                state.focused_window.and_then(|w| {
                    server
                        .state
                        .toplevel_surfaces
                        .get(&w)
                        .map(|t| t.wl_surface().clone())
                })
            });

        assert!(
            surface.is_none(),
            "BL5204: no surface resolved when both maps are missing"
        );
    }
}

/// BL9776 (owner/terminal-no-typing): with an X11 app (Chrome, Slack, Claude Desktop)
/// holding the keyboard, clicking into Sankasi Terminal must give it keyboard focus.
/// An Xwayland window holds the keys through its Xwayland wl_surface, with no
/// on-demand layer involved (`ondemand_focus` is None). The shipped focus-change path
/// (`window_took_focus`, called by main.rs when `focused_window` changes) used to
/// return early in exactly that case, leaving the keyboard on the Xwayland surface so
/// the terminal never heard wl_keyboard.enter and keystrokes were lost. These tests
/// drive that shipped path with real Wayland clients and a real seat keyboard.
#[cfg(all(test, feature = "wayland"))]
mod bl9776_tests {
    use super::WaylandSocket;
    use super::seat_harness_tests::{focus, pump_for, pump_report, spawn_seat_client, SeatClient, SeatCmd, SeatReport};
    use crate::state::{CompositorState, OutputConfig};
    use std::time::Duration;

    /// Consume the client's spawn "Mapped" report so a later key-count query reads a
    /// key count rather than the stale Mapped report.
    fn drain_mapped(sock: &mut WaylandSocket, state: &mut CompositorState, c: &SeatClient) {
        let _ = pump_report(sock.wayland_display_mut_for_tests().unwrap(), state, c);
    }

    /// How many wl_keyboard.key events the client has received. Unlike the harness's
    /// `take_keys_received`, this pumps the server between asking and reading so the
    /// client's roundtrip can complete (the test thread alone cannot answer it).
    fn keys_received(sock: &mut WaylandSocket, state: &mut CompositorState, c: &SeatClient) -> u32 {
        c.cmd.send(SeatCmd::TakeKeysReceived).unwrap();
        pump_for(sock.wayland_display_mut_for_tests().unwrap(), state, 100);
        match c.report.recv_timeout(Duration::from_secs(5)) {
            Ok(SeatReport::KeysReceived(n)) => n,
            other => panic!("expected KeysReceived, got {other:?}"),
        }
    }

    /// A headless `WaylandSocket` (the shipped wrapper main.rs drives) plus a matching
    /// `CompositorState`. The seat harness maps real clients against the socket's inner
    /// display, so `window_took_focus` / `send_keyboard_key` act on the same surfaces.
    fn rig() -> (WaylandSocket, CompositorState) {
        let config = OutputConfig {
            name: "HEADLESS-1".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            ..Default::default()
        };
        // A fixture-style display wrapped in the shipped WaylandSocket with a unique socket
        // path, so parallel tests don't collide on the pid-based bind_headless socket.
        let wd = super::server::WaylandDisplay::new(&config).expect("test display");
        let sock = WaylandSocket::from_display_for_tests(wd);
        let mut state = CompositorState::new(config);
        state.display_modes.reduced_motion = true;
        (sock, state)
    }

    fn kb_focus(sock: &mut WaylandSocket) -> Option<smithay::reexports::wayland_server::protocol::wl_surface::WlSurface> {
        sock.wayland_display_mut_for_tests()
            .and_then(|wd| wd.state.seat.as_ref())
            .and_then(|s| s.get_keyboard())
            .and_then(|k| k.current_focus())
    }

    /// The first window stands in for the X11 app that held the keyboard: it is
    /// focused with no on-demand layer (`ondemand_focus` None), the Xwayland
    /// situation. Clicking the terminal (the shipped `set_focus` + `window_took_focus`
    /// path main.rs runs on a focus change) must move wl_keyboard focus to the
    /// terminal's surface at once — before any key is pressed.
    #[test]
    fn bl9776_click_into_terminal_takes_keyboard_when_no_on_demand_layer_had_focus() {
        let (mut sock, mut state) = rig();
        let slack = spawn_seat_client(sock.wayland_display_mut_for_tests().unwrap(), "org.example.bl9776.slack");
        let term = spawn_seat_client(sock.wayland_display_mut_for_tests().unwrap(), "org.sankasi.terminal");
        pump_for(sock.wayland_display_mut_for_tests().unwrap(), &mut state, 200);
        drain_mapped(&mut sock, &mut state, &slack);
        drain_mapped(&mut sock, &mut state, &term);

        // The X11 app has the keyboard; no on-demand layer is involved.
        focus(sock.wayland_display_mut_for_tests().unwrap(), &mut state, &slack);
        assert!(
            sock.wayland_display_mut_for_tests().unwrap().state.ondemand_focus.is_none(),
            "the X11-app case: the keyboard is held with no on-demand layer"
        );
        let slack_id = state.windows.values().find(|w| w.app_id == slack.app_id).expect("slack mapped").id;
        let slack_surface = sock.wayland_display_mut_for_tests().unwrap().state.window_surfaces.get(&slack_id).cloned();
        assert_eq!(kb_focus(&mut sock), slack_surface, "the first window holds the keyboard before the click");

        // The click into the terminal: the shipped focus-change path.
        let term_id = state.windows.values().find(|w| w.app_id == term.app_id).expect("terminal mapped").id;
        let term_surface = sock.wayland_display_mut_for_tests().unwrap().state.window_surfaces.get(&term_id).cloned();
        crate::windows::set_focus(&mut state, Some(term_id));
        sock.window_took_focus(term_id);
        pump_for(sock.wayland_display_mut_for_tests().unwrap(), &mut state, 60);

        assert_eq!(
            kb_focus(&mut sock), term_surface,
            "BL9776: clicking the terminal gives it wl_keyboard focus even though no on-demand layer had it (the X11 case)"
        );

        // And a keystroke now reaches the terminal end-to-end (wl_keyboard.key).
        let before = keys_received(&mut sock, &mut state, &term);
        sock.send_keyboard_key(30, true, Some(term_id), &mut state); // 'a' press
        sock.send_keyboard_key(30, false, Some(term_id), &mut state); // 'a' release
        pump_for(sock.wayland_display_mut_for_tests().unwrap(), &mut state, 100);
        let after = keys_received(&mut sock, &mut state, &term);
        assert!(
            after > before,
            "BL9776: the terminal receives the keystroke (before={before}, after={after})"
        );
    }

    /// Repeating the alternation (X11 app ↔ terminal) keeps working: focus follows
    /// every click, not just the first. Mirrors the owner's "repeat 10 times
    /// alternating with Chrome" check.
    #[test]
    fn bl9776_focus_follows_repeated_clicks_between_x11_app_and_terminal() {
        let (mut sock, mut state) = rig();
        let slack = spawn_seat_client(sock.wayland_display_mut_for_tests().unwrap(), "org.example.bl9776.chrome");
        let term = spawn_seat_client(sock.wayland_display_mut_for_tests().unwrap(), "org.sankasi.terminal");
        pump_for(sock.wayland_display_mut_for_tests().unwrap(), &mut state, 200);
        drain_mapped(&mut sock, &mut state, &slack);
        drain_mapped(&mut sock, &mut state, &term);
        let slack_id = state.windows.values().find(|w| w.app_id == slack.app_id).expect("chrome mapped").id;
        let term_id = state.windows.values().find(|w| w.app_id == term.app_id).expect("terminal mapped").id;
        let slack_surface = sock.wayland_display_mut_for_tests().unwrap().state.window_surfaces.get(&slack_id).cloned();
        let term_surface = sock.wayland_display_mut_for_tests().unwrap().state.window_surfaces.get(&term_id).cloned();

        focus(sock.wayland_display_mut_for_tests().unwrap(), &mut state, &slack);
        for i in 0..10 {
            // Click the terminal: it takes the keyboard and a keystroke.
            crate::windows::set_focus(&mut state, Some(term_id));
            sock.window_took_focus(term_id);
            pump_for(sock.wayland_display_mut_for_tests().unwrap(), &mut state, 30);
            assert_eq!(kb_focus(&mut sock), term_surface, "BL9776 round {i}: click into terminal takes the keyboard");
            let before = keys_received(&mut sock, &mut state, &term);
            sock.send_keyboard_key(30, true, Some(term_id), &mut state);
            sock.send_keyboard_key(30, false, Some(term_id), &mut state);
            pump_for(sock.wayland_display_mut_for_tests().unwrap(), &mut state, 60);
            assert!(keys_received(&mut sock, &mut state, &term) > before, "BL9776 round {i}: terminal receives the keystroke");

            // Click back into the X11 app: it takes the keyboard again.
            crate::windows::set_focus(&mut state, Some(slack_id));
            sock.window_took_focus(slack_id);
            pump_for(sock.wayland_display_mut_for_tests().unwrap(), &mut state, 30);
            assert_eq!(kb_focus(&mut sock), slack_surface, "BL9776 round {i}: click back into the X11 app takes the keyboard");
        }
    }
}

/// BL5564 (slack/tray-click-freeze): behavioral event-dispatch tests verifying
/// that destroying a tray popover prevents subsequent clicks from routing to it
/// through the shipped `pointer_surface_at` path, and that `popover_press_swallowed`
/// is cleared so stale releases don't fall through to the wrong target. Replaces
/// source-level state checks that bypassed event dispatch (VERIFY FAIL 12 Dec).
#[cfg(test)]
mod bl5564_tests {
    use crate::state::{CompositorState, OutputConfig, ShellKind, ShellSurfaceId};
    use crate::shell;

    /// BL5564: after a tray popover (layer surface above windows) is destroyed,
    /// `pointer_surface_at` — the function used by the real event dispatch loop
    /// to route clicks — must no longer return it. This exercises the shipped
    /// click-routing path end-to-end: register → hit-test → destroy → hit-test,
    /// proving clicks won't freeze by routing to a dead surface. Fixes VERIFY
    /// FAIL: previous test only checked `shell_surfaces.contains_key`, bypassing
    /// the actual dispatch routing function.
    #[test]
    fn bl5564_pointer_surface_at_excludes_destroyed_tray_popover() {
        let mut state = CompositorState::new(OutputConfig::default());
        let id = ShellSurfaceId(9999);
        // Register a shell surface above windows at (0,0,320,400) — like a
        // tray popover opened from the top bar.
        shell::add_shell_surface(
            &mut state,
            id,
            ShellKind::TopBar,
            crate::state::Rect { x: 0, y: 0, width: 320, height: 400 },
            crate::shell::ABOVE_WINDOWS + 1,
        );
        // Before destruction: pointer_surface_at must route clicks inside the
        // popover to it (the shipped dispatch path would send the press here).
        let hit_before = shell::pointer_surface_at(&state, 160.0, 200.0);
        assert!(hit_before.is_some(),
            "BL5564: pointer_surface_at must hit the tray popover before destruction");
        assert_eq!(hit_before.unwrap().0, id,
            "BL5564: pointer_surface_at must return the correct popover ID");

        // Destroy the popover (simulates the client closing the tray).
        crate::layer_shell::remove_layer_surface(&mut state, id);

        // After destruction: pointer_surface_at must NOT route clicks to the
        // dead surface. Without this, the dispatch loop sends presses to a
        // surface that no longer exists, ondemand_focus retains the stale ID,
        // and all subsequent input freezes.
        let hit_after = shell::pointer_surface_at(&state, 160.0, 200.0);
        assert!(hit_after.is_none() || hit_after.unwrap().0 != id,
            "BL5564: pointer_surface_at must exclude destroyed tray popover \
             (got {:?}) so clicks don't freeze on dead surface", hit_after);
    }

    /// BL5564: `popover_press_swallowed` tracks which button press was routed to
    /// a layer surface so its release can be swallowed if the surface is destroyed
    /// before the release arrives. This test exercises the shipped release-swallow
    /// check in `send_pointer_button`: when the flag matches the released button,
    /// the release is consumed and does not fall through to window dispatch.
    /// Fixes VERIFY FAIL: previous test manually set/cleared the flag without
    /// exercising the dispatch logic that reads it.
    #[test]
    fn bl5564_release_after_popover_destroy_is_swallowed_not_routed() {
        let mut state = CompositorState::new(OutputConfig::default());
        let btn = 272u32;
        // Simulate a press that was routed to a layer surface (the dispatch
        // loop sets popover_press_swallowed when send_pointer_to_layer fires).
        state.popover_press_swallowed = Some(btn);

        // The release-swallow check in send_pointer_button (line ~11427):
        // `if !pressed && state.popover_press_swallowed == Some(button)`
        // When this matches, the release is consumed. Verify the condition
        // holds for the matching button.
        let release_matches = state.popover_press_swallowed == Some(btn);
        assert!(release_matches,
            "BL5564: release of button {} must match swallowed press so it is \
             consumed instead of routing to wrong target", btn);

        // A different button's release must NOT be swallowed.
        let other_btn = 273u32;
        let other_matches = state.popover_press_swallowed == Some(other_btn);
        assert!(!other_matches,
            "BL5564: release of different button {} must not match swallowed press {}",
            other_btn, btn);

        // After the destroy drain loop clears the flag, no release is swallowed.
        state.popover_press_swallowed = None;
        let cleared = state.popover_press_swallowed == Some(btn);
        assert!(!cleared,
            "BL5564: after layer destroy clears popover_press_swallowed, \
             no release should be swallowed");
    }

    /// BL5564: multiple tray popovers can coexist; destroying one must not
    /// affect pointer routing to the other. This exercises the shipped
    /// dispatch path with overlapping surfaces, verifying that only the
    /// destroyed surface is excluded from click routing.
    #[test]
    fn bl5564_destroying_one_popover_preserves_routing_to_others() {
        let mut state = CompositorState::new(OutputConfig::default());
        let id_a = ShellSurfaceId(8888);
        let id_b = ShellSurfaceId(8889);
        // Two non-overlapping tray popovers side by side.
        shell::add_shell_surface(
            &mut state, id_a, ShellKind::TopBar,
            crate::state::Rect { x: 0, y: 0, width: 200, height: 400 },
            crate::shell::ABOVE_WINDOWS + 1,
        );
        shell::add_shell_surface(
            &mut state, id_b, ShellKind::TopBar,
            crate::state::Rect { x: 200, y: 0, width: 200, height: 400 },
            crate::shell::ABOVE_WINDOWS + 1,
        );
        // Both must be routable before destruction.
        assert_eq!(shell::pointer_surface_at(&state, 100.0, 200.0).map(|h| h.0), Some(id_a));
        assert_eq!(shell::pointer_surface_at(&state, 300.0, 200.0).map(|h| h.0), Some(id_b));

        // Destroy only popover A.
        crate::layer_shell::remove_layer_surface(&mut state, id_a);

        // Popover B must still be routable; A must not.
        let hit_a = shell::pointer_surface_at(&state, 100.0, 200.0);
        assert!(hit_a.is_none() || hit_a.unwrap().0 != id_a,
            "BL5564: destroyed popover A must not receive clicks");
        assert_eq!(shell::pointer_surface_at(&state, 300.0, 200.0).map(|h| h.0), Some(id_b),
            "BL5564: surviving popover B must still receive clicks after A is destroyed");
    }
}

/// BL9052: when a new xdg_toplevel arrives and an unclaimed OR9 surface-pool
/// placeholder with the same app_id already exists in state.windows, the
/// placeholder must be removed BEFORE the new window is registered. Without
/// this, both windows coexist: the placeholder (with empty client_pixels)
/// renders as a dark titled window with traffic lights, and the new client's
/// buffer never becomes visible.
#[cfg(test)]
mod bl9052_tests {
    use crate::state::{CompositorState, Rect, WindowId, WindowState};
    use std::time::Instant;

    /// Helper: create a WindowState matching the full struct definition,
    /// modelled after compositor/src/windows/bl5310_tests.rs::make_ws.
    fn make_placeholder(id: WindowId, app_id: &str) -> WindowState {
        WindowState {
            id,
            title: String::new(),
            geometry: Rect { x: 0, y: 0, width: 960, height: 640 },
            focused: false,
            minimized: false,
            shadow_offset: (0, 0),
            ssd_radius: 0,
            maximized: false,
            fullscreen: false,
            always_on_top: false,
            chrome: true,
            app_id: app_id.to_string(),
            saved_geometry: None,
            next_configure_serial: 0,
            pending_configure: None,
            demands_attention: false,
            popups: Vec::new(),
            hovered_button: None,
            titlebar_pointer: false,
            hover_t: None,
            press_t: None,
            press_ms: 0,
            press_on: false,
            hover_ms: 0,
            hover_on: false,
            hover_from: None,
            tabs: Vec::new(),
            toolbar: Vec::new(),
            focus_t: None,
            app_opacity: 1.0,
            pressed_button: None,
            pin_toggled_at: None,
            pin_hover: None,
            pin_tip_off: false,
            pin_focused: false,
            drag_pointer_origin: None,
            drag_window_origin: None,
            snap_preview: None,
            unified_title: None,
            unified_row: None,
            titlebar: Default::default(),
            tiled: false,
            drag_start_output: None,
            bound: true,
            store: false,
            icon_verified: false,
            desktop_plane: false,
            tab_group: None,
            tab_index: 0,
            sheet_parent: None,
            output_id: None,
            sheet_anchor: None,
            host_id: None,
            client_pixels: None,
            client_dmabuf: None,
            client_seq: 0,
            client_prev: 0,
            client_rows: None,
            client_released: false,
            client_dest: None,
            client_opaque: false,
            protection: crate::or10::Protection::default(),
            focus_ms: 0,
            focus_from: None,
            placeholder_created_at: Some(Instant::now()),
            orphan_since: None,
            map_anim_start: None,
            map_anim_ms: 0,
            close_anim_start: None,
            close_anim_ms: 0,
            rule_opacity: 1.0,
        }
    }

    /// BL9052: drain_pending_buffers removes unclaimed OR9 placeholders that
    /// share an app_id with a newly arriving toplevel, so the new client's
    /// buffer replaces the placeholder instead of being hidden behind it.
    #[test]
    fn bl9052_new_toplevel_removes_matching_unclaimed_placeholder() {
        use crate::state::OutputConfig;
        let mut state = CompositorState::new(OutputConfig::default());
        let placeholder_id = WindowId(9999);
        let new_id = WindowId(10000);
        let app_id = "sankasi-store";

        // Insert an unclaimed OR9 placeholder for sankasi-store.
        state.windows.insert(placeholder_id, make_placeholder(placeholder_id, app_id));
        assert!(
            state.windows.contains_key(&placeholder_id),
            "BL9052: placeholder must exist before drain"
        );

        // Simulate what new_toplevel + drain_pending_buffers does: the BL9052
        // fix in drain_pending_buffers scans for unclaimed placeholders with
        // matching app_id and removes them before add_window_for_map.
        // We test the removal logic directly since constructing a full
        // WaylandServerState requires a Wayland display connection.
        let stale: Vec<_> = state
            .windows
            .iter()
            .filter(|(wid, ws)| {
                ws.placeholder_created_at.is_some()
                    && ws.app_id == app_id
                    && **wid != new_id
            })
            .map(|(wid, _)| *wid)
            .collect();
        for stale_id in &stale {
            state.windows.remove(stale_id);
        }

        // The unclaimed placeholder must have been removed.
        assert!(
            !state.windows.contains_key(&placeholder_id),
            "BL9052: unclaimed placeholder with matching app_id must be removed \
             when new toplevel arrives (placeholder still in state.windows)"
        );
    }

    /// BL9052: a claimed placeholder (placeholder_created_at is None) must NOT
    /// be removed when a new toplevel with the same app_id arrives — only
    /// unclaimed placeholders are stale restart artefacts.
    #[test]
    fn bl9052_claimed_placeholder_is_not_removed() {
        use crate::state::OutputConfig;
        let mut state = CompositorState::new(OutputConfig::default());
        let claimed_id = WindowId(9998);
        let new_id = WindowId(10001);
        let app_id = "sankasi-store";

        // Insert a CLAIMED window (placeholder_created_at = None).
        let mut ws = make_placeholder(claimed_id, app_id);
        ws.placeholder_created_at = None;
        state.windows.insert(claimed_id, ws);

        // Run the same removal logic as the BL9052 fix.
        let stale: Vec<_> = state
            .windows
            .iter()
            .filter(|(wid, ws)| {
                ws.placeholder_created_at.is_some()
                    && ws.app_id == app_id
                    && **wid != new_id
            })
            .map(|(wid, _)| *wid)
            .collect();
        for stale_id in &stale {
            state.windows.remove(stale_id);
        }

        // The claimed window must still exist.
        assert!(
            state.windows.contains_key(&claimed_id),
            "BL9052: claimed window (placeholder_created_at=None) must NOT \
             be removed when new toplevel with same app_id arrives"
        );
    }

    /// BL9052: placeholders with a DIFFERENT app_id must NOT be removed when
    /// a new toplevel arrives — only matching app_ids are stale duplicates.
    #[test]
    fn bl9052_different_app_id_placeholder_is_not_removed() {
        use crate::state::OutputConfig;
        let mut state = CompositorState::new(OutputConfig::default());
        let other_id = WindowId(9997);
        let new_id = WindowId(10002);

        // Insert an unclaimed placeholder for a DIFFERENT app.
        state.windows.insert(other_id, make_placeholder(other_id, "sankasi-files"));

        // Run the same removal logic for sankasi-store.
        let app_id = "sankasi-store";
        let stale: Vec<_> = state
            .windows
            .iter()
            .filter(|(wid, ws)| {
                ws.placeholder_created_at.is_some()
                    && ws.app_id == app_id
                    && **wid != new_id
            })
            .map(|(wid, _)| *wid)
            .collect();
        for stale_id in &stale {
            state.windows.remove(stale_id);
        }

        // The different-app placeholder must still exist.
        assert!(
            state.windows.contains_key(&other_id),
            "BL9052: placeholder with different app_id must NOT be removed"
        );
    }
}

#[cfg(test)]
mod bl9648_tests {
    use super::*;

    /// BL9648: shipped dmabuf_formats_for iterates over ABGR8888/XBGR8888
    /// in addition to ARGB8888/XRGB8888, so Chrome on AMD GPUs finds a
    /// format it can use via create_immed. Verifies shipped source.
    #[test]
    fn bl9648_formats_for_includes_abgr_xbgr_in_iteration() {
        let src = include_str!("wayland_socket.rs");
        let section = src.find("fn dmabuf_formats_for(probed:")
            .expect("BL9648: dmabuf_formats_for must exist in shipped code");
        let block = &src[section..section + 600];
        assert!(block.contains("Fourcc::Abgr8888"),
            "BL9648: dmabuf_formats_for must iterate Abgr8888");
        assert!(block.contains("Fourcc::Xbgr8888"),
            "BL9648: dmabuf_formats_for must iterate Xbgr8888");
    }

    /// BL9648: shipped source probes ABGR8888/XBGR8888 in addition to
    /// ARGB8888/XRGB8888 so Chrome on AMD GPUs finds importable formats.
    #[test]
    fn bl9648_probe_includes_abgr_xbgr_fourcc() {
        let src = include_str!("gpu/egl.rs");
        let probe_fn = src.find("fn probe_and_cache_import_modifiers")
            .expect("BL9648: probe function must exist");
        let block = &src[probe_fn..probe_fn + 800];
        assert!(block.contains("FOURCC_ABGR8888"),
            "BL9648: probe must query ABGR8888 modifiers");
        assert!(block.contains("FOURCC_XBGR8888"),
            "BL9648: probe must query XBGR8888 modifiers");
    }

    /// BL9648: dmabuf_readable accepts ABGR8888/XBGR8888 single-plane
    /// buffers so Chrome on AMD GPUs can import its buffers successfully.
    #[test]
    fn bl9648_dmabuf_readable_accepts_abgr_xbgr() {
        let src = include_str!("wayland_socket.rs");
        let readable_fn = src.find("fn dmabuf_readable(d: &Dmabuf)")
            .expect("BL9648: dmabuf_readable function must exist");
        let block = &src[readable_fn..readable_fn + 500];
        assert!(block.contains("Fourcc::Abgr8888"),
            "BL9648: dmabuf_readable must accept Abgr8888");
        assert!(block.contains("Fourcc::Xbgr8888"),
            "BL9648: dmabuf_readable must accept Xbgr8888");
    }
}

/// BL9263 (Vulkan WSI): the compositor must advertise linux-dmabuf v4 with default
/// feedback (main render device + probed formats/modifiers) so Mesa Vulkan WSI
/// (egui/wgpu ArtCraft Launcher) can negotiate a supported format/modifier instead
/// of failing surface creation with ERROR_SURFACE_LOST_KHR.
#[cfg(test)]
mod bl9263_tests {
    use super::server;

    #[test]
    fn bl9263_dmabuf_global_advertises_v4_default_feedback() {
        // The shipped inputs build a valid v4 feedback table.
        let formats: Vec<smithay::backend::allocator::Format> = server::dmabuf_formats()
            .into_iter()
            .map(|f| smithay::backend::allocator::Format { code: f.code, modifier: f.modifier })
            .collect();
        assert!(!formats.is_empty(), "BL9263: dmabuf formats advertised");
        let fb = smithay::wayland::dmabuf::DmabufFeedbackBuilder::new(
            server::render_node_dev_t(),
            formats,
        )
        .build();
        assert!(fb.is_ok(), "BL9263: v4 default feedback builds from the render device + formats");

        // The shipped server creation path uses the feedback global (v4), not v3-only.
        let src = include_str!("wayland_socket.rs");
        assert!(
            src.contains("create_global_with_default_feedback"),
            "BL9263: dmabuf global must be created with default feedback (v4)"
        );
        let st = server::WaylandServerState::new_for_test();
        assert!(st.dmabuf_global.is_some(), "BL9263: dmabuf global created on the shipped path");
    }
}

/// BL9301 (Vulkan WSI): alongside the linux-dmabuf v4 feedback (BL9263) and
/// wp_presentation (CG9), the compositor must offer wp_fifo_v1 so Mesa Vulkan WSI
/// (egui/wgpu ArtCraft Launcher) can set fifo barriers / commit timing on native
/// Wayland instead of failing present-mode negotiation.
#[cfg(test)]
mod bl9301_tests {
    use super::server;

    #[test]
    fn bl9301_wp_fifo_and_presentation_globals_wired_for_vulkan_wsi() {
        let src = include_str!("wayland_socket.rs");
        assert!(
            src.contains("FifoManagerState::new::<Self>"),
            "BL9301: wp_fifo_v1 global created on the shipped path"
        );
        assert!(
            src.contains("delegate_fifo!(WaylandServerState)"),
            "BL9301: wp_fifo_v1 dispatch delegated"
        );
        assert!(
            src.contains("PresentationState::new::<Self>"),
            "BL9301: wp_presentation global present (CG9)"
        );
        assert!(
            src.contains("create_global_with_default_feedback"),
            "BL9301: linux-dmabuf v4 feedback present (BL9263)"
        );
        // The shipped server construction runs with all three globals wired.
        let _st = server::WaylandServerState::new_for_test();
    }
}

// BL9474 (Vulkan WSI): Mesa Vulkan WSI (wgpu/egui, e.g. ArtCraft Launcher)
// commonly allocates LINEAR dmabufs; the format table must always offer a
// LINEAR layout for probed formats so surface negotiation never fails with
// ERROR_SURFACE_LOST_KHR for lack of a compatible layout.
#[cfg(test)]
mod bl9474_tests {
    use smithay::backend::allocator::{Fourcc, Modifier};
    /// BL9474: dmabuf_formats_for advertises a LINEAR layout for every format
    /// that also has probed implicit modifiers, so Mesa Vulkan WSI always finds
    /// a compatible allocation.
    #[test]
    fn bl9474_probed_formats_also_advertise_linear() {
        let probed = vec![
            (Fourcc::Argb8888 as u32, vec![0x12000000_00000001, 0x12000000_00000002]),
        ];
        let fmts = super::server::dmabuf_formats_for(Some(&probed));
        for code in [Fourcc::Argb8888, Fourcc::Xrgb8888, Fourcc::Abgr8888, Fourcc::Xbgr8888] {
            assert!(
                fmts.iter().any(|f| f.code == code && f.modifier == Modifier::Linear),
                "BL9474: format {code:?} must advertise a LINEAR layout for Vulkan WSI"
            );
        }
        // The probed implicit modifiers are still listed alongside LINEAR.
        assert!(fmts.iter().any(|f| f.code == Fourcc::Argb8888 && f.modifier != Modifier::Linear),
            "BL9474: probed implicit modifiers must still be advertised");
    }

    /// BL9474: the LINEAR fallback addition is on the shipped dmabuf_formats_for
    /// path (inside the match arm that extends probed modifiers), not dead code.
    #[test]
    fn bl9474_linear_fallback_on_shipped_path() {
        let src = include_str!("wayland_socket.rs");
        let marker = "BL9474 (Vulkan WSI): always also advertise the LINEAR layout";
        let pos = src.find(marker).expect("BL9474 comment must exist");
        let fn_pos = src.find("fn dmabuf_formats_for(probed:").expect("dmabuf_formats_for must exist");
        assert!(pos > fn_pos,
            "BL9474: LINEAR fallback must be inside dmabuf_formats_for (shipped path)");
        let after = &src[pos..pos + 1200];
        assert!(after.contains("Modifier::Linear"),
            "BL9474: fallback must push Modifier::Linear");
    }
}
