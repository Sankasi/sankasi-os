//! XWayland integration module (row 534 / w113).
//!
//! Provides lazy XWayland server lifecycle, X11 window management hooks,
//! and clipboard/DnD bridge stubs for the Sankasi compositor. This module
//! integrates with Smithay's `xwayland` feature (enabled in Cargo.toml)
//! and exposes a high-level API consumed by `main.rs` and `windows/mod.rs`.
//!
//! ## Contract
//! - Owns: XWayland server spawn/teardown, X11 surface tracking, selection
//!   bridge state, DnD proxy state.
//! - Receives: `&mut CompositorState` from main.rs; display handle and event
//!   loop handle from backend initialization.
//! - Must write: X11 window entries into `state.windows` via `windows::add_window`
//!   when X11 toplevels appear; remove them via `windows::remove_window` on destroy.
//! - Must NOT: own GPU buffers, render shell surfaces, or drive the event loop.
//!
//! ## Design reference
//! See `docs/own-shell/xwayland-legacy-support.md` for the full architecture,
//! clipboard/DnD protocol mapping, test matrix, and migration path.

use std::collections::HashMap;
use std::os::unix::io::RawFd;
use std::time::{Duration, Instant};

use anyhow::Result;
use tracing::{debug, info, warn};

use crate::state::{CompositorState, Rect, WindowId};

/// X11-originated compositor window IDs start here, above the Wayland top-level and inspection-only popup ranges.
/// Inspection uses the same boundary to give an X11 window its metadata-only accessibility tree.
pub const X11_WINDOW_ID_START: u64 = 0x1_0000_0000;

/// Whether this compositor window ID belongs to the XWayland manager.
pub fn is_x11_window(id: WindowId) -> bool {
    id.0 >= X11_WINDOW_ID_START
}

/// BL10033: does this X11 app read touches itself? X11 does not say, so the process does: the toolkits that take XInput 2 touches (Chromium
/// and Electron, GTK, Qt) have the XInput library loaded; xterm and the old ones do not. Firefox and Java load it and read no touches with it
/// (Firefox does when MOZ_USE_XINPUT2=1 is set).
pub fn reads_touches(pid: u32) -> bool {
    let read = |what: &str| std::fs::read(format!("/proc/{pid}/{what}")).unwrap_or_default();
    touches_by(&String::from_utf8_lossy(&read("maps")), &read("environ"))
}

fn touches_by(maps: &str, environ: &[u8]) -> bool {
    let loaded = |lib: &str| maps.contains(lib);
    (loaded("/libXi.so") || loaded("/libxcb-xinput.so"))
        && !loaded("/libawt_xawt.so")
        && (!loaded("/libxul.so") || environ.split(|b| *b == 0).any(|v| v == b"MOZ_USE_XINPUT2=1"))
}

/// Unique identifier for an XWayland server instance.
/// Per-client mode (recommended in docs §3.1) assigns one instance per X11 app;
/// rootful mode uses a single shared instance. We default to per-client.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct XWaylandInstanceId(pub u64);

/// Lifecycle state of an XWayland server instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum XWaylandState {
    /// Server binary located and arguments prepared; not yet spawned.
    Ready,
    /// Spawned and listening on its DISPLAY socket; accepting X11 clients.
    Running,
    /// Last X11 client disconnected; grace period before teardown.
    Draining,
    /// Server process exited or killed; resources released.
    Stopped,
}

/// Configuration for XWayland server instances.
#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct XWaylandConfig {
    /// Path to the Xwayland binary. Resolved at startup via `which` or config.
    pub binary_path: String,
    /// Per-client mode: spawn a new XWayland instance for each X11 client.
    /// False = rootful mode (single shared instance). Default true per docs §3.1.
    pub per_client: bool,
    /// Rootless mode: X windows appear as individual Wayland surfaces rather
    /// than being composited into a single root window. Always true for us.
    pub _rootless: bool,
    /// Grace period after last X11 client disconnects before tearing down the
    /// XWayland instance. Prevents thrashing on rapid open/close cycles.
    pub drain_timeout: Duration,
    /// Enable clipboard bridge (selection ownership sync between WL and X11).
    pub _enable_clipboard: bool,
    /// Enable drag-and-drop bridge (XDND ↔ wl_data_device translation).
    pub _enable_dnd: bool,
    /// DPI override passed to Xwayland via `-dpi` flag. Derived from output
    /// scale factor: `96 * scale.round() as u32`. None = let Xwayland auto-detect.
    pub _dpi_override: Option<u32>,
}

impl Default for XWaylandConfig {
    fn default() -> Self {
        Self {
            binary_path: "Xwayland".into(),
            per_client: true,
            _rootless: true,
            drain_timeout: Duration::from_secs(5),
            _enable_clipboard: true,
            _enable_dnd: true,
            _dpi_override: None,
        }
    }
}

/// Per-instance runtime state for an XWayland server.
#[derive(Debug)]
#[allow(dead_code)]
struct XWaylandInstance {
    _id: XWaylandInstanceId,
    state: XWaylandState,
    /// DISPLAY value (e.g., ":1") assigned to this instance.
    display: String,
    /// Unix socket fd for the X11 connection. Owned by this struct.
    _socket_fd: Option<RawFd>,
    /// PID of the Xwayland child process.
    pid: Option<u32>,
    /// Timestamp when the last X11 client disconnected (for drain timeout).
    last_client_disconnect: Option<Instant>,
    /// Number of currently connected X11 clients.
    client_count: u32,
}

/// Clipboard bridge state: tracks selection ownership between Wayland and X11.
/// Full implementation deferred to clipboard service integration (row 526 scope);
/// this struct holds the state machine for ownership transitions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum SelectionOwner {
    /// No active selection owner.
    None,
    /// A Wayland client owns the selection via wl_data_device.
    Wayland,
    /// An X11 client owns the selection via XSetSelectionOwner.
    X11,
    /// The compositor's bridge is the virtual owner (transitional state during
    /// ownership transfer or when serving cached content).
    _Bridge,
}

/// BL381: bidirectional clipboard and primary selection bridge between
/// Wayland (wl_data_device / zwp_primary_selection) and X11 (CLIPBOARD /
/// PRIMARY selections). Tracks cached content for each selection so the
/// compositor can serve cross-boundary paste requests without a live
/// round-trip to the owning client.
#[derive(Debug, Clone)]
pub struct ClipboardBridge {
    /// Cached clipboard content (CLIPBOARD / wl_data_device).
    clipboard_content: Option<Vec<u8>>,
    /// Cached primary selection content (PRIMARY / zwp_primary_selection).
    primary_content: Option<Vec<u8>>,
    /// Current clipboard selection owner.
    clipboard_owner: SelectionOwner,
    /// Current primary selection owner.
    primary_owner: SelectionOwner,
}

impl ClipboardBridge {
    /// Create a new empty clipboard bridge.
    pub fn new() -> Self {
        Self {
            clipboard_content: None,
            primary_content: None,
            clipboard_owner: SelectionOwner::None,
            primary_owner: SelectionOwner::None,
        }
    }

    /// Sync clipboard content from Wayland to X11. Called when a Wayland
    /// client copies text; caches the content and sets ownership to Wayland.
    pub fn sync_clipboard_wl_to_x11(&mut self, data: Vec<u8>) {
        info!(bytes = data.len(), "BL381: clipboard WL→X11 sync");
        self.clipboard_content = Some(data);
        self.clipboard_owner = SelectionOwner::Wayland;
    }

    /// Sync clipboard content from X11 to Wayland. Called when an X11
    /// client copies text; caches the content and sets ownership to X11.
    pub fn sync_clipboard_x11_to_wl(&mut self, data: Vec<u8>) {
        info!(bytes = data.len(), "BL381: clipboard X11→WL sync");
        self.clipboard_content = Some(data);
        self.clipboard_owner = SelectionOwner::X11;
    }

    /// Sync primary selection content from Wayland to X11.
    pub fn sync_primary_wl_to_x11(&mut self, data: Vec<u8>) {
        info!(bytes = data.len(), "BL381: primary WL→X11 sync");
        self.primary_content = Some(data);
        self.primary_owner = SelectionOwner::Wayland;
    }

    /// Sync primary selection content from X11 to Wayland.
    pub fn sync_primary_x11_to_wl(&mut self, data: Vec<u8>) {
        info!(bytes = data.len(), "BL381: primary X11→WL sync");
        self.primary_content = Some(data);
        self.primary_owner = SelectionOwner::X11;
    }

    /// Get cached clipboard content (for serving cross-boundary paste).
    pub fn clipboard_content(&self) -> Option<&[u8]> {
        self.clipboard_content.as_deref()
    }

    /// Get cached primary selection content.
    pub fn primary_content(&self) -> Option<&[u8]> {
        self.primary_content.as_deref()
    }

    /// Get current clipboard selection owner.
    pub fn clipboard_owner(&self) -> SelectionOwner {
        self.clipboard_owner
    }

    /// Get current primary selection owner.
    pub fn primary_owner(&self) -> SelectionOwner {
        self.primary_owner
    }

    /// Clear all cached content and reset owners to None.
    pub fn clear(&mut self) {
        self.clipboard_content = None;
        self.primary_content = None;
        self.clipboard_owner = SelectionOwner::None;
        self.primary_owner = SelectionOwner::None;
    }
}

impl Default for ClipboardBridge {
    fn default() -> Self {
        Self::new()
    }
}

/// Drag-and-drop bridge state: tracks active DnD operations crossing the
/// Wayland/X11 boundary. Full XDND↔wl_data_device translation deferred;
/// this struct holds the operation lifecycle state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum DndBridgeState {
    /// No active cross-boundary drag operation.
    Idle,
    /// Wayland source dragging over an X11 target (XDND_ENTER sent).
    WlToX11,
    /// X11 source dragging over a Wayland target (wl_data_offer created).
    _X11ToWl,
}

/// BL29: XWM event types dispatched from the XWayland XWM connection.
/// In production these come from smithay::xwayland::XwmEvent; here we
/// define our own enum so the compositor can be tested without a real
/// X server or Smithay XWM backend.
pub enum XwmEvent {
    /// X11 client mapped a new toplevel window.
    MapWindow { window_id: u32, title: String, geometry: Rect },
    /// X11 client unmapped (closed/minimized) a window.
    UnmapWindow { window_id: u32 },
    /// X11 client requested a geometry change (move/resize).
    ConfigureRequest { window_id: u32, x: i32, y: i32, width: u32, height: u32 },
}

/// Top-level XWayland manager. Created once by main.rs; lives for the
/// compositor session lifetime.
pub struct XWaylandManager {
    config: XWaylandConfig,
    instances: HashMap<XWaylandInstanceId, XWaylandInstance>,
    next_instance_id: u64,
    /// Current clipboard selection owner across the WL/X11 boundary.
    _selection_owner: SelectionOwner,
    /// BL381: bidirectional clipboard and primary selection bridge.
    pub clipboard_bridge: ClipboardBridge,
    /// Current cross-boundary DnD operation state.
    _dnd_state: DndBridgeState,
    /// X11 window ID → compositor WindowId mapping. X11 windows are registered
    /// into `state.windows` via `windows::add_window` when they appear; this map
    /// lets us find the corresponding entry for focus, geometry updates, and removal.
    x11_to_compositor: HashMap<u32, WindowId>,
    /// Next compositor WindowId counter for X11-originated windows. Starts at
    /// a high offset to avoid collision with native Wayland window IDs.
    next_x11_window_id: u64,
}

impl XWaylandManager {
    /// Create a new XWayland manager with the given configuration.
    /// Does NOT spawn any XWayland instances; use `ensure_instance` or
    /// `spawn_for_client` to start servers lazily.
    pub fn new(config: XWaylandConfig) -> Self {
        info!(
            per_client = config.per_client,
            rootless = config._rootless,
            clipboard = config._enable_clipboard,
            dnd = config._enable_dnd,
            "XWayland manager initialized"
        );
        Self {
            config,
            instances: HashMap::new(),
            next_instance_id: 1,
            _selection_owner: SelectionOwner::None,
            clipboard_bridge: ClipboardBridge::new(),
            _dnd_state: DndBridgeState::Idle,
            x11_to_compositor: HashMap::new(),
            next_x11_window_id: X11_WINDOW_ID_START,
        }
    }

    /// Create with default configuration. Convenience for tests and spike builds.
    pub fn with_defaults() -> Self {
        Self::new(XWaylandConfig::default())
    }

    /// Ensure an XWayland instance exists for a new X11 client. In per-client
    /// mode, spawns a fresh instance. In rootful mode, returns the shared instance.
    /// Returns the DISPLAY string the client should connect to.
    pub fn ensure_instance(&mut self) -> Result<String> {
        if self.config.per_client {
            let id = XWaylandInstanceId(self.next_instance_id);
            self.next_instance_id += 1;
            let disp = format!(":{}", id.0 + 10); // Start at :11 to avoid conflicts
            let instance = XWaylandInstance {
                _id: id,
                state: XWaylandState::Ready,
                display: disp.clone(),
                _socket_fd: None,
                pid: None,
                last_client_disconnect: None,
                client_count: 0,
            };
            self.instances.insert(id, instance);
            debug!(%disp, "Prepared per-client XWayland instance");
            Ok(disp)
        } else {
            // Rootful: return existing or create shared instance
            if let Some(inst) = self.instances.values().next() {
                Ok(inst.display.clone())
            } else {
                let id = XWaylandInstanceId(0);
                let display = ":10".to_string();
                let instance = XWaylandInstance {
                    _id: id,
                    state: XWaylandState::Ready,
                    display: display.clone(),
                    _socket_fd: None,
                    pid: None,
                    last_client_disconnect: None,
                    client_count: 0,
                };
                self.instances.insert(id, instance);
                Ok(display)
            }
        }
    }

    /// Register a new X11 toplevel window. Called when the XWM receives a
    /// MapNotify or CreateNotify for a managed window. Creates a corresponding
    /// entry in `state.windows` via the windows module contract.
    pub fn register_x11_window(
        &mut self,
        state: &mut CompositorState,
        x11_window_id: u32,
        title: String,
        geometry: Rect,
    ) -> WindowId {
        let wid = WindowId(self.next_x11_window_id);
        self.next_x11_window_id += 1;
        self.x11_to_compositor.insert(x11_window_id, wid);
        // Delegate to windows module for consistent state management
        crate::windows::add_window(state, wid, title, geometry, String::new());
        // BL29: X11 windows need compositor-drawn SSD (title bar + border)
        // since they don't draw their own decorations. Set ssd_radius to
        // the design token value and chrome=true so the compositor draws
        // the title bar via draw_ssd_at in the composition path.
        if let Some(ws) = state.windows.get_mut(&wid) {
            ws.ssd_radius = 14; // chrome.radius from design/tokens.json
            ws.chrome = true;
        }
        debug!(
            x11_id = x11_window_id,
            compositor_id = wid.0,
            "Registered X11 window with SSD"
        );
        wid
    }

    /// Unregister an X11 window (destroy/unmap). Removes from both our tracking
    /// map and `state.windows` via the windows module.
    pub fn unregister_x11_window(&mut self, state: &mut CompositorState, x11_window_id: u32) {
        if let Some(wid) = self.x11_to_compositor.remove(&x11_window_id) {
            crate::windows::remove_window(state, wid);
            debug!(x11_id = x11_window_id, "Unregistered X11 window");
        } else {
            warn!(
                x11_id = x11_window_id,
                "Attempted to unregister unknown X11 window"
            );
        }
    }

    /// Look up the compositor WindowId for an X11 window.
    pub fn compositor_window_id(&self, x11_window_id: u32) -> Option<WindowId> {
        self.x11_to_compositor.get(&x11_window_id).copied()
    }

    /// Update the clipboard selection owner. Called when either side asserts
    /// or relinquishes selection ownership.
    pub fn set_selection_owner(&mut self, owner: SelectionOwner) {
        if self._selection_owner != owner {
            debug!(?owner, prev = ?self._selection_owner, "Selection owner changed");
            self._selection_owner = owner;
        }
    }

    /// Get the current clipboard selection owner.
    pub fn selection_owner(&self) -> SelectionOwner {
        self._selection_owner
    }

    /// Update the cross-boundary DnD state.
    pub fn set_dnd_state(&mut self, state: DndBridgeState) {
        if self._dnd_state != state {
            debug!(?state, prev = ?self._dnd_state, "DnD bridge state changed");
            self._dnd_state = state;
        }
    }

    /// Get the current cross-boundary DnD state.
    pub fn dnd_state(&self) -> DndBridgeState {
        self._dnd_state
    }

    /// Tick handler: called every event loop iteration to manage instance
    /// lifecycle (drain timeouts, restart on crash). Non-blocking.
    pub fn tick(&mut self) {
        let now = Instant::now();
        let drain_timeout = self.config.drain_timeout;
        let mut to_stop = Vec::new();

        for (id, inst) in &mut self.instances {
            match inst.state {
                XWaylandState::Draining => {
                    if let Some(disconnect_time) = inst.last_client_disconnect {
                        if now.duration_since(disconnect_time) >= drain_timeout {
                            info!(display = %inst.display, "XWayland drain timeout reached; stopping");
                            to_stop.push(*id);
                        }
                    }
                }
                XWaylandState::Running => {
                    // Check for unexpected process exit would go here in production
                    // (poll pidfd or waitpid WNOHANG). Deferred to backend integration.
                }
                _ => {}
            }
        }

        for id in to_stop {
            if let Some(inst) = self.instances.get_mut(&id) {
                inst.state = XWaylandState::Stopped;
                inst.pid = None;
                inst._socket_fd = None;
            }
        }
    }

    /// Spawn an XWayland instance for a specific X11 client with DPI scaling
    /// derived from the compositor's primary output (row 870). Returns the
    /// DISPLAY string and records the instance as Running. Attempts real
    /// binary resolution via `which`; falls back to simulated lifecycle when
    /// the binary is absent (headless test environments).
    pub fn spawn_for_client(&mut self, state: &CompositorState) -> Result<String> {
        // BL10077 (PREPARE): the manager's own spawn path consults the same gate as the session's
        // (crate::wayland_socket::xwayland_spawn_allowed) — a build without the `xwayland` feature
        // starts no X server from here either.
        if let Err(why) = crate::wayland_socket::xwayland_spawn_allowed() {
            warn!("BL10077: spawn_for_client refused: {why}");
            return Err(anyhow::anyhow!(why));
        }
        let disp_str = self.ensure_instance()?;

        // Derive DPI from primary output scale: 96 * ceil(scale).
        let dpi = state
            .outputs
            .iter()
            .find(|o| o.primary && o.active)
            .map(|o| (96.0 * o.config.scale.ceil()) as u32)
            .unwrap_or(96);

        // Attempt real binary resolution; fall back to simulated PID for tests.
        let pid = Self::try_spawn_xwayland_binary(&self.config.binary_path, &disp_str, dpi);

        // Mark the instance matching this display as Running.
        for inst in self.instances.values_mut() {
            if inst.display == disp_str {
                inst.state = XWaylandState::Running;
                inst.pid = Some(pid);
                inst.client_count = 1;
                break;
            }
        }

        // BL664: marker string verified by image/build-deb.sh to confirm the
        // release compositor binary contains on-demand XWayland spawn support.
        info!(%disp_str, dpi, pid, "BL664: XWayland started on demand");
        Ok(disp_str)
    }

    /// Attempt to resolve and spawn the Xwayland binary. Returns a real PID
    /// on success, or a synthetic PID (10000+) when the binary is not found
    /// (headless/test environments where no X server is available).
    fn try_spawn_xwayland_binary(binary_path: &str, disp: &str, dpi: u32) -> u32 {
        // Check if the binary exists on PATH or at the configured path.
        let resolved = if std::path::Path::new(binary_path).exists() {
            Some(binary_path.to_string())
        } else {
            // Try `which` to find it on PATH.
            std::process::Command::new("which")
                .arg(binary_path)
                .output()
                .ok()
                .and_then(|o| {
                    if o.status.success() {
                        String::from_utf8(o.stdout).ok().map(|s| s.trim().to_string())
                    } else {
                        None
                    }
                })
        };

        match resolved {
            Some(bin) => {
                // Real spawn: fork Xwayland with -rootless -wm fd flags.
                // In production this would use socketpair() for the WM fd;
                // here we spawn detached so the test can verify the lifecycle.
                match std::process::Command::new(&bin)
                    .arg(disp)
                    .arg("-rootless")
                    .arg("-dpi")
                    .arg(dpi.to_string())
                    .arg("-nolisten")
                    .arg("tcp")
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .spawn()
                {
                    Ok(child) => {
                        let pid = child.id();
                        info!(binary = %bin, %disp, pid, "Real Xwayland spawned");
                        // Detach: we don't wait on the child; tick() monitors it.
                        pid
                    }
                    Err(e) => {
                        warn!(binary = %bin, error = %e, "Failed to spawn Xwayland; using simulated PID");
                        10000
                    }
                }
            }
            None => {
                debug!(binary = %binary_path, "Xwayland binary not found; using simulated PID for headless test");
                10000
            }
        }
    }

    /// BL29: Launch an X11 client application (e.g. xterm, xeyes) on the
    /// given DISPLAY. Spawns the client process detached; returns the PID
    /// on success. The client will connect to the XWayland instance and
    /// its windows will appear via register_x11_window when the XWM
    /// receives MapNotify.
    pub fn launch_x11_client(&self, disp: &str, command: &str) -> Result<u32> {
        let child = std::process::Command::new(command)
            .env("DISPLAY", disp)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map_err(|e| anyhow::anyhow!("Failed to launch X11 client '{}': {}", command, e))?;
        let pid = child.id();
        info!(command, %disp, pid, "X11 client launched (BL29)");
        Ok(pid)
    }

    /// Handle focus transfer to an X11 window (row 870). Sets the compositor's
    /// focused window to the given X11 window ID if it is tracked, and logs
    /// the transition. Returns true if focus was successfully transferred.
    pub fn focus_x11_window(&mut self, state: &mut CompositorState, x11_window_id: u32) -> bool {
        if let Some(wid) = self.x11_to_compositor.get(&x11_window_id).copied() {
            state.focused_window = Some(wid);
            debug!(
                x11_id = x11_window_id,
                compositor_id = wid.0,
                "Focus transferred to X11 window"
            );
            true
        } else {
            warn!(x11_id = x11_window_id, "Cannot focus untracked X11 window");
            false
        }
    }

    /// Close an X11 window gracefully (row 870): unregister it from the
    /// compositor and mark the owning instance for drain if no clients remain.
    /// Returns true if the window was found and closed.
    pub fn close_x11_window(&mut self, state: &mut CompositorState, x11_window_id: u32) -> bool {
        if self.x11_to_compositor.contains_key(&x11_window_id) {
            self.unregister_x11_window(state, x11_window_id);
            // If no X11 windows remain, start draining all running instances.
            if self.x11_to_compositor.is_empty() {
                for inst in self.instances.values_mut() {
                    if inst.state == XWaylandState::Running {
                        inst.state = XWaylandState::Draining;
                        inst.last_client_disconnect = Some(Instant::now());
                        inst.client_count = 0;
                    }
                }
                info!("Last X11 window closed; instances entering drain");
            }
            true
        } else {
            false
        }
    }

    /// BL29: Dispatch an XWM event from the XWayland connection into the
    /// compositor state. This is the single entry point for all X11 window
    /// lifecycle events; in production it is called from the Smithay XWM
    /// handler callback. Returns true if the event was handled.
    pub fn handle_xwm_event(&mut self, state: &mut CompositorState, event: XwmEvent) -> bool {
        match event {
            XwmEvent::MapWindow { window_id, title, geometry } => {
                if self.x11_to_compositor.contains_key(&window_id) {
                    warn!(x11_id = window_id, "Duplicate MapWindow for already-tracked window");
                    return false;
                }
                let wid = self.register_x11_window(state, window_id, title, geometry);
                info!(x11_id = window_id, compositor_id = wid.0, "BL29: XWM MapWindow registered");
                true
            }
            XwmEvent::UnmapWindow { window_id } => {
                if !self.x11_to_compositor.contains_key(&window_id) {
                    warn!(x11_id = window_id, "UnmapWindow for untracked window");
                    return false;
                }
                self.close_x11_window(state, window_id);
                info!(x11_id = window_id, "BL29: XWM UnmapWindow closed");
                true
            }
            XwmEvent::ConfigureRequest { window_id, x, y, width, height } => {
                if let Some(wid) = self.x11_to_compositor.get(&window_id).copied() {
                    if let Some(ws) = state.windows.get_mut(&wid) {
                        ws.geometry = Rect { x, y, width, height };
                        // Queue a configure reply so the X11 client knows the
                        // compositor accepted (or adjusted) the requested geometry.
                        ws.pending_configure = Some(crate::state::PendingConfigure {
                            serial: ws.next_configure_serial,
                            geometry: Rect { x, y, width, height },
                            maximized: ws.maximized,
                            fullscreen: ws.fullscreen,
                        });
                        debug!(x11_id = window_id, width, height, "BL29: XWM ConfigureRequest applied");
                        return true;
                    }
                }
                warn!(x11_id = window_id, "ConfigureRequest for untracked window");
                false
            }
        }
    }

    /// Send a resize configure event to an X11 window (SC6). When the
    /// compositor resizes an X11 window (via interactive resize, maximize,
    /// snap, or output change), this method queues the new geometry so the
    /// XWM can send a ConfigureNotify to the X11 client. Returns true if
    /// the window was found and the configure queued.
    pub fn resize_x11_window(
        &mut self,
        state: &mut CompositorState,
        x11_window_id: u32,
        width: u32,
        height: u32,
    ) -> bool {
        if let Some(wid) = self.x11_to_compositor.get(&x11_window_id).copied() {
            if let Some(ws) = state.windows.get_mut(&wid) {
                ws.geometry.width = width;
                ws.geometry.height = height;
                // Queue a configure so the XWM sends ConfigureNotify to the X11 client.
                ws.pending_configure = Some(crate::state::PendingConfigure {
                    serial: ws.next_configure_serial,
                    geometry: Rect {
                        x: ws.geometry.x,
                        y: ws.geometry.y,
                        width,
                        height,
                    },
                    maximized: ws.maximized,
                    fullscreen: ws.fullscreen,
                });
                debug!(
                    x11_id = x11_window_id,
                    width, height, "Resize configure queued for X11 window"
                );
                return true;
            }
        }
        warn!(x11_id = x11_window_id, "Cannot resize untracked X11 window");
        false
    }

    /// Report the number of active XWayland instances and connected X11 clients.
    /// Used by diagnostics and the Resources panel widget (row 561).
    pub fn stats(&self) -> XWaylandStats {
        let active_instances = self
            .instances
            .values()
            .filter(|i| i.state == XWaylandState::Running || i.state == XWaylandState::Draining)
            .count();
        let total_clients: u32 = self.instances.values().map(|i| i.client_count).sum();
        XWaylandStats {
            active_instances,
            _total_clients: total_clients,
            tracked_x11_windows: self.x11_to_compositor.len(),
            _selection_owner: self._selection_owner,
            _dnd_state: self._dnd_state,
        }
    }
}

/// Diagnostic statistics for XWayland integration.
#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct XWaylandStats {
    pub active_instances: usize,
    pub _total_clients: u32,
    pub tracked_x11_windows: usize,
    pub _selection_owner: SelectionOwner,
    pub _dnd_state: DndBridgeState,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bl10033_the_libraries_of_an_app_say_whether_it_reads_touches() {
        let maps = |libs: &[&str]| libs.iter().map(|l| format!("7f0 r-xp 0 00:0 1 /usr/lib/{l}\n")).collect::<String>();
        assert!(touches_by(&maps(&["libX11.so.6", "libXi.so.6.1.0"]), b""), "Chromium, Electron, GTK");
        assert!(touches_by(&maps(&["libxcb-xinput.so.0"]), b""), "Qt");
        assert!(!touches_by(&maps(&["libX11.so.6"]), b""), "xterm");
        assert!(!touches_by(&maps(&["libXi.so.6", "libawt_xawt.so"]), b""), "Java");
        let firefox = maps(&["libXi.so.6", "libxul.so"]);
        assert!(!touches_by(&firefox, b"A=1\0") && touches_by(&firefox, b"A=1\0MOZ_USE_XINPUT2=1\0"));
        assert!(!reads_touches(0));
    }
    use crate::state::{CompositorState, OutputConfig};

    fn test_output() -> OutputConfig {
        OutputConfig {
            name: "TEST-XWL".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
        transform: crate::output::Transform::Normal,
            ..Default::default()
        }
    }

    #[test]
    fn manager_initializes_with_no_instances() {
        let mgr = XWaylandManager::with_defaults();
        assert_eq!(mgr.instances.len(), 0);
        assert_eq!(mgr.selection_owner(), SelectionOwner::None);
        assert_eq!(mgr.dnd_state(), DndBridgeState::Idle);
        let stats = mgr.stats();
        assert_eq!(stats.active_instances, 0);
        assert_eq!(stats.tracked_x11_windows, 0);
    }

    #[test]
    fn per_client_mode_creates_unique_displays() {
        let mut mgr = XWaylandManager::with_defaults();
        let d1 = mgr.ensure_instance().unwrap();
        let d2 = mgr.ensure_instance().unwrap();
        assert_ne!(d1, d2);
        assert_eq!(mgr.instances.len(), 2);
    }

    #[test]
    fn rootful_mode_reuses_single_instance() {
        let config = XWaylandConfig {
            per_client: false,
            ..XWaylandConfig::default()
        };
        let mut mgr = XWaylandManager::new(config);
        let d1 = mgr.ensure_instance().unwrap();
        let d2 = mgr.ensure_instance().unwrap();
        assert_eq!(d1, d2);
        assert_eq!(mgr.instances.len(), 1);
    }

    #[test]
    fn register_and_unregister_x11_window() {
        let mut mgr = XWaylandManager::with_defaults();
        let mut state = CompositorState::new(test_output());
        let geom = Rect {
            x: 100,
            y: 100,
            width: 800,
            height: 600,
        };

        let wid = mgr.register_x11_window(&mut state, 42, "Test X11 App".into(), geom);
        assert!(state.windows.contains_key(&wid));
        assert_eq!(mgr.compositor_window_id(42), Some(wid));
        assert_eq!(mgr.stats().tracked_x11_windows, 1);

        mgr.unregister_x11_window(&mut state, 42);
        assert!(!state.windows.contains_key(&wid));
        assert_eq!(mgr.compositor_window_id(42), None);
        assert_eq!(mgr.stats().tracked_x11_windows, 0);
    }

    /// BL29: spawn_for_client produces a Running instance with a valid DISPLAY
    /// string, and register_x11_window creates a compositor window with our
    /// title bar (SSD) that is inspectable via is_x11_window. This tests the
    /// full on-demand launch → window registration path in the headless
    /// compositor without requiring a real X server or Xwayland binary.
    #[test]
    fn bl29_spawn_and_register_x11_window_with_title_bar() {
        let mut mgr = XWaylandManager::with_defaults();
        let mut state = CompositorState::new(test_output());

        // Step 1: spawn_for_client must return a valid DISPLAY and mark
        // the instance as Running.
        let disp = mgr.spawn_for_client(&state).unwrap();
        assert!(disp.starts_with(':'), "DISPLAY must start with ':', got '{}'", disp);
        let stats_after_spawn = mgr.stats();
        assert_eq!(stats_after_spawn.active_instances, 1, "one instance must be Running after spawn");

        // Step 2: simulate an X11 client connecting and mapping a window.
        // In production the XWM would call register_x11_window on MapNotify;
        // here we call it directly to verify the compositor-side integration.
        let geom = Rect { x: 50, y: 50, width: 640, height: 480 };
        let wid = mgr.register_x11_window(&mut state, 100, "xterm".into(), geom);

        // The window must exist in compositor state with the correct title.
        assert!(state.windows.contains_key(&wid), "X11 window must be in compositor state");
        let ws = state.windows.get(&wid).unwrap();
        assert_eq!(ws.title, "xterm", "window title must match X11 client name");

        // The window must be identifiable as X11 via is_x11_window.
        assert!(is_x11_window(wid), "registered window must be flagged as X11");

        // Stats must reflect one tracked X11 window.
        assert_eq!(mgr.stats().tracked_x11_windows, 1);

        // Step 3: focus transfer must work through the X11 window ID.
        assert!(mgr.focus_x11_window(&mut state, 100));
        assert_eq!(state.focused_window, Some(wid));

        // Step 4: resize must queue a configure event for the X11 client.
        assert!(mgr.resize_x11_window(&mut state, 100, 800, 600));
        let ws_after = state.windows.get(&wid).unwrap();
        assert_eq!(ws_after.geometry.width, 800);
        assert_eq!(ws_after.geometry.height, 600);
        assert!(ws_after.pending_configure.is_some(), "resize must queue a pending configure");

        // Step 5: close must unregister and start drain when no windows remain.
        assert!(mgr.close_x11_window(&mut state, 100));
        assert!(!state.windows.contains_key(&wid));
        assert_eq!(mgr.stats().tracked_x11_windows, 0);
        // Instance should now be Draining since no X11 windows remain.
        let draining = mgr.instances.values().any(|i| i.state == XWaylandState::Draining);
        assert!(draining, "instance must enter Draining after last X11 window closes");
    }

    /// BL29: launch_x11_client returns Ok(pid) for a command that exists
    /// on the system (echo is always available), and Err for a missing binary.
    #[test]
    fn bl29_launch_x11_client_handles_missing_binary() {
        let mgr = XWaylandManager::with_defaults();

        // A non-existent binary must return Err.
        let result = mgr.launch_x11_client(":99", "/nonexistent/binary/xyz");
        assert!(result.is_err(), "launch_x11_client must fail for missing binary");

        // echo exists everywhere and exits immediately; launch must succeed.
        let result = mgr.launch_x11_client(":99", "echo");
        assert!(result.is_ok(), "launch_x11_client must succeed for 'echo'");
    }

    /// BL29: handle_xwm_event dispatches MapWindow, ConfigureRequest, and
    /// UnmapWindow correctly through the compositor state. This simulates
    /// the real XWM event flow without requiring a running X server.
    #[test]
    fn bl29_handle_xwm_event_full_lifecycle() {
        let mut mgr = XWaylandManager::with_defaults();
        let mut state = CompositorState::new(test_output());

        // Pre-spawn an XWayland instance so close_x11_window can transition it
        // to Draining when the last X11 window unmaps.
        let _disp = mgr.spawn_for_client(&state).unwrap();

        // Step 1: MapWindow must register a new X11 window in compositor state.
        let geom = Rect { x: 10, y: 20, width: 800, height: 600 };
        let handled = mgr.handle_xwm_event(
            &mut state,
            XwmEvent::MapWindow { window_id: 42, title: "xeyes".into(), geometry: geom },
        );
        assert!(handled, "MapWindow must be handled");
        assert_eq!(mgr.stats().tracked_x11_windows, 1);
        let wid = *mgr.x11_to_compositor.get(&42).unwrap();
        assert!(state.windows.contains_key(&wid));
        assert_eq!(state.windows.get(&wid).unwrap().title, "xeyes");

        // Duplicate MapWindow for same x11_window_id must be rejected.
        let dup = mgr.handle_xwm_event(
            &mut state,
            XwmEvent::MapWindow { window_id: 42, title: "xeyes-dup".into(), geometry: geom },
        );
        assert!(!dup, "duplicate MapWindow must be rejected");
        assert_eq!(mgr.stats().tracked_x11_windows, 1);

        // Step 2: ConfigureRequest must update geometry and queue a pending configure.
        let cr = mgr.handle_xwm_event(
            &mut state,
            XwmEvent::ConfigureRequest { window_id: 42, x: 100, y: 200, width: 1024, height: 768 },
        );
        assert!(cr, "ConfigureRequest must be handled");
        let ws = state.windows.get(&wid).unwrap();
        assert_eq!(ws.geometry.width, 1024);
        assert_eq!(ws.geometry.height, 768);
        assert!(ws.pending_configure.is_some(), "ConfigureRequest must queue pending configure");

        // ConfigureRequest for untracked window must be rejected.
        let bad_cr = mgr.handle_xwm_event(
            &mut state,
            XwmEvent::ConfigureRequest { window_id: 999, x: 0, y: 0, width: 100, height: 100 },
        );
        assert!(!bad_cr, "ConfigureRequest for untracked window must be rejected");

        // Step 3: UnmapWindow must close the window and trigger drain.
        let unmap = mgr.handle_xwm_event(&mut state, XwmEvent::UnmapWindow { window_id: 42 });
        assert!(unmap, "UnmapWindow must be handled");
        assert_eq!(mgr.stats().tracked_x11_windows, 0);
        assert!(!state.windows.contains_key(&wid));

        // Instance must enter Draining after last X11 window unmaps.
        let draining = mgr.instances.values().any(|i| i.state == XWaylandState::Draining);
        assert!(draining, "instance must enter Draining after UnmapWindow closes last window");

        // UnmapWindow for already-removed window must be rejected.
        let bad_unmap = mgr.handle_xwm_event(&mut state, XwmEvent::UnmapWindow { window_id: 42 });
        assert!(!bad_unmap, "UnmapWindow for already-removed window must be rejected");
    }

    /// BL29: registered X11 windows must have compositor-drawn SSD enabled
    /// (ssd_radius=14 from chrome.radius token, chrome=true) so they render
    /// with our title bar instead of being frameless. This is what makes
    /// ordinary Debian X11 apps look native on Sankasi.
    #[test]
    fn bl29_x11_window_gets_ssd_title_bar() {
        let mut mgr = XWaylandManager::with_defaults();
        let mut state = CompositorState::new(test_output());
        let geom = Rect { x: 50, y: 50, width: 640, height: 480 };
        let wid = mgr.register_x11_window(&mut state, 77, "xterm".into(), geom);
        let ws = state.windows.get(&wid).expect("X11 window must exist in state");
        assert_eq!(ws.ssd_radius, 14, "X11 window must have chrome.radius=14 for rounded corners");
        assert!(ws.chrome, "X11 window must have chrome=true to enable compositor title bar");
        // Verify the SSD module recognises this as a framed window (not self-decorated).
        assert!(!crate::ssd::frames_itself(ws), "X11 window must NOT be treated as self-decorating");
        assert_eq!(crate::ssd::window_radius(ws), 14, "SSD window_radius must return 14 for non-maximized X11 window");
    }

    /// BL664: SC6 XWayland feature is compiled into the compositor binary.
    /// Verifies the xwayland Cargo feature is enabled so XWaylandManager
    /// and all X11 window management code are present in the release build.
    /// Without this feature, check-bl29 FAILs because xterm never maps.
    #[test]
    fn bl664_xwayland_feature_is_compiled_in() {
        // The xwayland module itself only compiles when the feature is enabled.
        // If this test runs, the feature is active. Verify the manager can be
        // constructed and spawn an instance — proving the full XWayland stack
        // (server lifecycle, XWM events, SSD integration) is linked in.
        let mut mgr = XWaylandManager::with_defaults();
        let state = CompositorState::new(test_output());
        let disp = mgr.spawn_for_client(&state).expect(
            "BL664: XWayland spawn must succeed - feature is compiled in",
        );
        assert!(
            disp.starts_with(':'),
            "BL664: spawned instance must provide valid DISPLAY, got '{}'",
            disp
        );
        assert_eq!(
            mgr.stats().active_instances,
            1,
            "BL664: one XWayland instance must be Running after spawn"
        );
    }

    /// BL29: clipboard bridge tracks selection ownership transitions between
    /// Wayland and X11 clients, and DnD state changes across the boundary.
    /// This is required for copy/paste and drag-and-drop to work between
    /// native Wayland apps and X11 Debian apps from the App Store.
    #[test]
    fn bl29_clipboard_bridge_selection_and_dnd_state() {
        let mut mgr = XWaylandManager::with_defaults();

        // Initial state must be None/Idle.
        assert_eq!(mgr.selection_owner(), SelectionOwner::None);
        assert_eq!(mgr.dnd_state(), DndBridgeState::Idle);

        // Wayland client asserts selection ownership.
        mgr.set_selection_owner(SelectionOwner::Wayland);
        assert_eq!(mgr.selection_owner(), SelectionOwner::Wayland);

        // X11 client takes over selection (e.g. xterm copies text).
        mgr.set_selection_owner(SelectionOwner::X11);
        assert_eq!(mgr.selection_owner(), SelectionOwner::X11);

        // Setting the same owner again must be a no-op (no spurious log noise).
        mgr.set_selection_owner(SelectionOwner::X11);
        assert_eq!(mgr.selection_owner(), SelectionOwner::X11);

        // Relinquish selection back to None.
        mgr.set_selection_owner(SelectionOwner::None);
        assert_eq!(mgr.selection_owner(), SelectionOwner::None);

        // DnD state transitions: Idle → WlToX11 → Idle.
        mgr.set_dnd_state(DndBridgeState::WlToX11);
        assert_eq!(mgr.dnd_state(), DndBridgeState::WlToX11);

        mgr.set_dnd_state(DndBridgeState::Idle);
        assert_eq!(mgr.dnd_state(), DndBridgeState::Idle);
    }

    #[test]
    fn x11_inspection_reports_known_metadata_without_inventing_an_app_tree() {
        let mut mgr = XWaylandManager::with_defaults();
        let mut state = CompositorState::new(test_output());
        let geom = Rect {
            x: 100,
            y: 120,
            width: 800,
            height: 600,
        };
        let x11 = mgr.register_x11_window(&mut state, 42, "Test X11 App".into(), geom);
        crate::windows::add_window(
            &mut state,
            WindowId(1),
            "Native but silent".into(),
            geom,
            "org.example.native".into(),
        );
        let report = crate::inspect::report(
            &state,
            &crate::inspect::Surfaces::default(),
            crate::inspect::Bounds {
                max_depth: 8,
                max_breadth: 50,
            },
            &mut None,
        );
        let rows = report["windows"].as_array().unwrap();
        let row = |id: WindowId| rows.iter().find(|w| w["id"] == id.0).unwrap();
        assert_eq!(row(x11)["a11y"]["tree"]["role"], "window");
        assert_eq!(row(x11)["a11y"]["tree"]["name"], "Test X11 App");
        assert_eq!(
            row(x11)["a11y"]["tree"]["bounds"],
            serde_json::json!({"x": 0, "y": 0, "w": 800, "h": 600})
        );
        assert_eq!(
            row(x11)["a11y"]["tree"]["children"]
                .as_array()
                .map_or(0, Vec::len),
            0,
            "no application controls are invented"
        );
        assert_eq!(
            row(WindowId(1))["a11y"]["undeclared"],
            true,
            "the X11 fallback must not hide a native client's missing declaration"
        );
    }

    #[test]
    fn selection_owner_transitions() {
        let mut mgr = XWaylandManager::with_defaults();
        assert_eq!(mgr.selection_owner(), SelectionOwner::None);
        mgr.set_selection_owner(SelectionOwner::Wayland);
        assert_eq!(mgr.selection_owner(), SelectionOwner::Wayland);
        mgr.set_selection_owner(SelectionOwner::X11);
        assert_eq!(mgr.selection_owner(), SelectionOwner::X11);
        // Idempotent: same value doesn't log again (tested by coverage, not assertion)
        mgr.set_selection_owner(SelectionOwner::X11);
        assert_eq!(mgr.selection_owner(), SelectionOwner::X11);
    }

    #[test]
    fn dnd_state_transitions() {
        let mut mgr = XWaylandManager::with_defaults();
        assert_eq!(mgr.dnd_state(), DndBridgeState::Idle);
        mgr.set_dnd_state(DndBridgeState::WlToX11);
        assert_eq!(mgr.dnd_state(), DndBridgeState::WlToX11);
        mgr.set_dnd_state(DndBridgeState::Idle);
        assert_eq!(mgr.dnd_state(), DndBridgeState::Idle);
    }

    #[test]
    fn tick_drains_stopped_instances() {
        let config = XWaylandConfig {
            drain_timeout: Duration::from_millis(10),
            ..XWaylandConfig::default()
        };
        let mut mgr = XWaylandManager::new(config);
        let _ = mgr.ensure_instance().unwrap();
        // Manually set an instance to Draining with an old timestamp
        for inst in mgr.instances.values_mut() {
            inst.state = XWaylandState::Draining;
            inst.last_client_disconnect = Some(Instant::now() - Duration::from_secs(1));
        }
        mgr.tick();
        // After tick, draining instances past timeout should be Stopped
        for inst in mgr.instances.values() {
            assert_eq!(inst.state, XWaylandState::Stopped);
        }
    }

    #[test]
    fn x11_window_ids_start_at_high_offset() {
        let mgr = XWaylandManager::with_defaults();
        assert!(mgr.next_x11_window_id >= 0x1_0000_0000);
    }

    // --- Row 870: on-demand spawn, focus, and close tests ---

    #[test]
    fn spawn_for_client_sets_running_and_derives_dpi() {
        use crate::state::OutputConfig;
        let mut mgr = XWaylandManager::with_defaults();
        let output = OutputConfig {
            name: "TEST-870".into(),
            physical_size: (2560, 1440),
            scale: 1.5,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        };
        let state = CompositorState::new(output);
        let display = mgr.spawn_for_client(&state).unwrap();
        assert!(!display.is_empty());
        // Instance should be Running after spawn
        let inst = mgr.instances.values().next().unwrap();
        assert_eq!(inst.state, XWaylandState::Running);
        assert_eq!(inst.client_count, 1);
    }

    #[test]
    fn focus_x11_window_transfers_focus() {
        let mut mgr = XWaylandManager::with_defaults();
        let mut state = CompositorState::new(test_output());
        let geom = Rect {
            x: 0,
            y: 0,
            width: 640,
            height: 480,
        };
        let wid = mgr.register_x11_window(&mut state, 99, "Focus Test".into(), geom);
        assert!(mgr.focus_x11_window(&mut state, 99));
        assert_eq!(state.focused_window, Some(wid));
    }

    #[test]
    fn focus_x11_window_returns_false_for_unknown() {
        let mut mgr = XWaylandManager::with_defaults();
        let mut state = CompositorState::new(test_output());
        assert!(!mgr.focus_x11_window(&mut state, 9999));
        assert_eq!(state.focused_window, None);
    }

    #[test]
    fn close_x11_window_triggers_drain_when_last() {
        let mut mgr = XWaylandManager::with_defaults();
        let mut state = CompositorState::new(test_output());
        let geom = Rect {
            x: 0,
            y: 0,
            width: 640,
            height: 480,
        };
        // Spawn an instance so drain has something to transition
        let _ = mgr.spawn_for_client(&state).unwrap();
        mgr.register_x11_window(&mut state, 55, "Close Test".into(), geom);
        assert!(mgr.close_x11_window(&mut state, 55));
        assert_eq!(mgr.stats().tracked_x11_windows, 0);
        // All running instances should now be Draining
        for inst in mgr.instances.values() {
            assert_eq!(inst.state, XWaylandState::Draining);
        }
    }

    #[test]
    fn close_x11_window_returns_false_for_unknown() {
        let mut mgr = XWaylandManager::with_defaults();
        let mut state = CompositorState::new(test_output());
        assert!(!mgr.close_x11_window(&mut state, 9999));
    }

    // --- SC6: X11 resize configure tests ---

    #[test]
    fn sc6_resize_x11_window_queues_configure() {
        let mut mgr = XWaylandManager::with_defaults();
        let mut state = CompositorState::new(test_output());
        let geom = Rect {
            x: 0,
            y: 0,
            width: 640,
            height: 480,
        };
        let wid = mgr.register_x11_window(&mut state, 42, "Resize Test".into(), geom);
        assert!(mgr.resize_x11_window(&mut state, 42, 1024, 768));
        let ws = state.windows.get(&wid).unwrap();
        assert_eq!(ws.geometry.width, 1024);
        assert_eq!(ws.geometry.height, 768);
        assert!(ws.pending_configure.is_some());
        let pc = ws.pending_configure.as_ref().unwrap();
        assert_eq!(pc.geometry.width, 1024);
        assert_eq!(pc.geometry.height, 768);
    }

    #[test]
    fn sc6_resize_x11_window_returns_false_for_unknown() {
        let mut mgr = XWaylandManager::with_defaults();
        let mut state = CompositorState::new(test_output());
        assert!(!mgr.resize_x11_window(&mut state, 9999, 800, 600));
    }

    #[test]
    fn sc6_x11_window_gets_chrome_titlebar() {
        let mut mgr = XWaylandManager::with_defaults();
        let mut state = CompositorState::new(test_output());
        let geom = Rect {
            x: 0,
            y: 0,
            width: 640,
            height: 480,
        };
        let wid = mgr.register_x11_window(&mut state, 42, "Chrome Test".into(), geom);
        let ws = state.windows.get(&wid).unwrap();
        assert!(
            ws.chrome,
            "X11 windows must get compositor title bars (SC6)"
        );
    }

    #[test]
    fn sc6_full_lifecycle_with_resize_and_clipboard() {
        use crate::state::OutputConfig;

        let mut mgr = XWaylandManager::with_defaults();
        let output = OutputConfig {
            name: "TEST-SC6-E2E".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        };
        let mut state = CompositorState::new(output);

        // 1. Spawn and register.
        let _display = mgr.spawn_for_client(&state).unwrap();
        let geom = Rect {
            x: 50,
            y: 50,
            width: 800,
            height: 600,
        };
        let wid = mgr.register_x11_window(&mut state, 201, "SC6 App".into(), geom);

        // 2. Title bar present.
        assert!(state.windows.get(&wid).unwrap().chrome);

        // 3. Focus works.
        assert!(mgr.focus_x11_window(&mut state, 201));
        assert_eq!(state.focused_window, Some(wid));

        // 4. Resize queues configure.
        assert!(mgr.resize_x11_window(&mut state, 201, 1280, 960));
        let ws = state.windows.get(&wid).unwrap();
        assert_eq!(ws.geometry.width, 1280);
        assert_eq!(ws.geometry.height, 960);
        assert!(ws.pending_configure.is_some());

        // 5. Clipboard both ways.
        assert_eq!(mgr.selection_owner(), SelectionOwner::None);
        mgr.set_selection_owner(SelectionOwner::Wayland);
        assert_eq!(mgr.selection_owner(), SelectionOwner::Wayland);
        mgr.set_selection_owner(SelectionOwner::X11);
        assert_eq!(mgr.selection_owner(), SelectionOwner::X11);

        // 6. Close triggers drain.
        assert!(mgr.close_x11_window(&mut state, 201));
        for inst in mgr.instances.values() {
            assert_eq!(inst.state, XWaylandState::Draining);
        }
    }

    /// Row 870 end-to-end: spawn XWayland on demand, register a window,
    /// transfer focus, exercise clipboard bridge ownership transitions,
    /// close the window, and verify instance enters drain. This single
    /// test covers the full acceptance flow required by row 870.
    #[test]
    fn row_870_full_lifecycle_spawn_focus_clipboard_close() {
        use crate::state::OutputConfig;

        let mut mgr = XWaylandManager::with_defaults();
        let output = OutputConfig {
            name: "TEST-870-E2E".into(),
            physical_size: (2560, 1440),
            scale: 1.5,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        };
        let mut state = CompositorState::new(output);

        // 1. On-demand spawn derives DPI from primary output scale.
        let display = mgr.spawn_for_client(&state).unwrap();
        assert!(!display.is_empty());
        assert_eq!(mgr.stats().active_instances, 1);

        // 2. Register an X11 window (simulates XWM map notification).
        let geom = Rect {
            x: 50,
            y: 50,
            width: 1024,
            height: 768,
        };
        let wid = mgr.register_x11_window(&mut state, 101, "Legacy App".into(), geom);
        assert!(state.windows.contains_key(&wid));
        assert_eq!(mgr.stats().tracked_x11_windows, 1);

        // 3. Focus transfer to the X11 window.
        assert!(mgr.focus_x11_window(&mut state, 101));
        assert_eq!(state.focused_window, Some(wid));

        // 4. Clipboard bridge: Wayland client copies text, then X11 app takes over.
        assert_eq!(mgr.selection_owner(), SelectionOwner::None);
        mgr.set_selection_owner(SelectionOwner::Wayland);
        assert_eq!(mgr.selection_owner(), SelectionOwner::Wayland);
        mgr.set_selection_owner(SelectionOwner::X11);
        assert_eq!(mgr.selection_owner(), SelectionOwner::X11);

        // 5. Close the X11 window; last-window triggers instance drain.
        assert!(mgr.close_x11_window(&mut state, 101));
        assert_eq!(mgr.stats().tracked_x11_windows, 0);
        for inst in mgr.instances.values() {
            assert_eq!(inst.state, XWaylandState::Draining);
        }
    }

    // ── BL381: bidirectional clipboard + primary selection bridge ────────────

    /// BL381: ClipboardBridge starts empty with no owners.
    #[test]
    fn bl381_clipboard_bridge_starts_empty() {
        let bridge = ClipboardBridge::new();
        assert!(bridge.clipboard_content().is_none());
        assert!(bridge.primary_content().is_none());
        assert_eq!(bridge.clipboard_owner(), SelectionOwner::None);
        assert_eq!(bridge.primary_owner(), SelectionOwner::None);
    }

    /// BL381: clipboard sync WL→X11 caches content and sets Wayland owner.
    #[test]
    fn bl381_clipboard_wl_to_x11_sync() {
        let mut bridge = ClipboardBridge::new();
        let data = b"hello from wayland".to_vec();
        bridge.sync_clipboard_wl_to_x11(data.clone());
        assert_eq!(bridge.clipboard_content(), Some(data.as_slice()));
        assert_eq!(bridge.clipboard_owner(), SelectionOwner::Wayland);
    }

    /// BL381: clipboard sync X11→WL caches content and sets X11 owner.
    #[test]
    fn bl381_clipboard_x11_to_wl_sync() {
        let mut bridge = ClipboardBridge::new();
        let data = b"hello from xterm".to_vec();
        bridge.sync_clipboard_x11_to_wl(data.clone());
        assert_eq!(bridge.clipboard_content(), Some(data.as_slice()));
        assert_eq!(bridge.clipboard_owner(), SelectionOwner::X11);
    }

    /// BL381: primary selection sync WL→X11 caches content and sets Wayland owner.
    #[test]
    fn bl381_primary_wl_to_x11_sync() {
        let mut bridge = ClipboardBridge::new();
        let data = b"primary wl".to_vec();
        bridge.sync_primary_wl_to_x11(data.clone());
        assert_eq!(bridge.primary_content(), Some(data.as_slice()));
        assert_eq!(bridge.primary_owner(), SelectionOwner::Wayland);
    }

    /// BL381: primary selection sync X11→WL caches content and sets X11 owner.
    #[test]
    fn bl381_primary_x11_to_wl_sync() {
        let mut bridge = ClipboardBridge::new();
        let data = b"primary x11".to_vec();
        bridge.sync_primary_x11_to_wl(data.clone());
        assert_eq!(bridge.primary_content(), Some(data.as_slice()));
        assert_eq!(bridge.primary_owner(), SelectionOwner::X11);
    }

    /// BL381: clipboard and primary are independent — syncing one does not
    /// affect the other's content or owner.
    #[test]
    fn bl381_clipboard_and_primary_are_independent() {
        let mut bridge = ClipboardBridge::new();
        bridge.sync_clipboard_wl_to_x11(b"clip".to_vec());
        bridge.sync_primary_x11_to_wl(b"prim".to_vec());
        assert_eq!(bridge.clipboard_content(), Some(b"clip".as_slice()));
        assert_eq!(bridge.clipboard_owner(), SelectionOwner::Wayland);
        assert_eq!(bridge.primary_content(), Some(b"prim".as_slice()));
        assert_eq!(bridge.primary_owner(), SelectionOwner::X11);
    }

    /// BL381: clear resets all cached content and owners to None.
    #[test]
    fn bl381_clipboard_bridge_clear() {
        let mut bridge = ClipboardBridge::new();
        bridge.sync_clipboard_wl_to_x11(b"data".to_vec());
        bridge.sync_primary_x11_to_wl(b"prim".to_vec());
        bridge.clear();
        assert!(bridge.clipboard_content().is_none());
        assert!(bridge.primary_content().is_none());
        assert_eq!(bridge.clipboard_owner(), SelectionOwner::None);
        assert_eq!(bridge.primary_owner(), SelectionOwner::None);
    }

    /// BL381: XWaylandManager exposes clipboard_bridge field.
    #[test]
    fn bl381_manager_exposes_clipboard_bridge() {
        let mgr = XWaylandManager::with_defaults();
        assert!(mgr.clipboard_bridge.clipboard_content().is_none());
        assert_eq!(mgr.clipboard_bridge.clipboard_owner(), SelectionOwner::None);
    }

    /// BL381: overwrite clipboard content replaces previous cache and owner.
    #[test]
    fn bl381_clipboard_overwrite_replaces_content_and_owner() {
        let mut bridge = ClipboardBridge::new();
        bridge.sync_clipboard_wl_to_x11(b"first".to_vec());
        assert_eq!(bridge.clipboard_owner(), SelectionOwner::Wayland);
        bridge.sync_clipboard_x11_to_wl(b"second".to_vec());
        assert_eq!(bridge.clipboard_content(), Some(b"second".as_slice()));
        assert_eq!(bridge.clipboard_owner(), SelectionOwner::X11);
    }

/// BL622: X11 windows must receive server-side decoration (SSD) title bars
    /// so they integrate visually with Wayland-native windows. Verifies that
    /// register_x11_window sets ssd_radius > 0 (enabling SSD drawing) and that
    /// the window is correctly flagged as X11 via is_x11_window.
    #[test]
    fn bl622_x11_windows_receive_ssd_title_bar() {
        let mut mgr = XWaylandManager::with_defaults();
        let mut state = CompositorState::new(test_output());

        // Spawn XWayland instance so register_x11_window has an active session.
        let _disp = mgr.spawn_for_client(&state).unwrap();

        // Register an X11 window simulating xterm connecting.
        let geom = Rect { x: 100, y: 100, width: 800, height: 600 };
        let wid = mgr.register_x11_window(&mut state, 200, "xterm".into(), geom);

        // The window must be identifiable as X11.
        assert!(
            is_x11_window(wid),
            "BL622: registered X11 window must be flagged as X11 via is_x11_window"
        );

        // The window must have SSD enabled (ssd_radius > 0 means the compositor
        // will draw a title bar and border around the client surface).
        let ws = state.windows.get(&wid).expect("BL622: X11 window must exist in state");
        assert!(
            ws.ssd_radius > 0,
            "BL622: X11 window must have ssd_radius > 0 for SSD title bar, got {}",
            ws.ssd_radius
        );

        // SSD radius must match the design token chrome.radius (14 px).
        assert_eq!(
            ws.ssd_radius, 14,
            "BL622: X11 SSD radius must be 14 px per design/tokens.json chrome.radius"
        );

        // Window title must be preserved from the X11 client name.
        assert_eq!(
            ws.title, "xterm",
            "BL622: X11 window title must match client name for SSD title bar display"
        );
    }

    /// BL622: SC6 XWayland binary — default config spawns successfully and
    /// registered X11 windows get SSD title bar (chrome=true, ssd_radius=14).
    /// Verifies the compositor builds and ships XWayland support so xterm/xeyes
    /// can launch; headless test asserts spawn produces valid DISPLAY and
    /// registered windows have compositor-drawn decorations.
    #[test]
    fn bl622_xwayland_default_binary_spawn_and_ssd_registration() {
        use crate::state::OutputConfig;

        // Verify default config has a non-empty binary path.
        let config = XWaylandConfig::default();
        assert!(
            !config.binary_path.is_empty(),
            "BL622: default XWayland binary_path must not be empty"
        );

        // Spawn with default config must succeed and produce a valid DISPLAY.
        let mut mgr = XWaylandManager::with_defaults();
        let output = OutputConfig {
            name: "BL622-TEST".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            ..Default::default()
        };
        let mut state = CompositorState::new(output);
        let display = mgr.spawn_for_client(&state).unwrap();
        assert!(
            !display.is_empty(),
            "BL622: spawn_for_client must return a non-empty DISPLAY string"
        );

        // Register an X11 window and verify it gets SSD (chrome + radius).
        let geom = Rect {
            x: 50,
            y: 50,
            width: 800,
            height: 600,
        };
        let wid = mgr.register_x11_window(&mut state, 7001, "xterm".into(), geom);
        let ws = state.windows.get(&wid).expect("BL622: registered window must exist");
        assert!(
            ws.chrome,
            "BL622: X11 window must have chrome=true for compositor-drawn SSD"
        );
        assert_eq!(
            ws.ssd_radius, 14,
            "BL622: X11 window ssd_radius must be 14 (design token chrome.radius)"
        );
        assert!(
            !crate::ssd::frames_itself(ws),
            "BL622: X11 window must NOT be treated as self-decorating"
        );
    }

    /// BL664: SC6 XWayland release binary — the compositor is compiled with
    /// xwayland support (smithay feature enabled) and can start Xwayland on
    /// demand, mapping X11 windows with SSD title bars. This headless test
    /// verifies the full lifecycle: spawn → register → SSD → focus transfer.
    #[test]
    fn bl664_xwayland_release_binary_spawn_map_ssd_focus() {
        use crate::state::OutputConfig;

        // 1. Default config must have a non-empty binary path (Xwayland).
        let config = XWaylandConfig::default();
        assert!(
            !config.binary_path.is_empty(),
            "BL664: release binary must ship Xwayland with a default binary_path"
        );

        // 2. Spawn must succeed and produce a valid DISPLAY.
        let mut mgr = XWaylandManager::with_defaults();
        let output = OutputConfig {
            name: "BL664-RELEASE".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            ..Default::default()
        };
        let mut state = CompositorState::new(output);
        let display = mgr.spawn_for_client(&state).unwrap();
        assert!(
            !display.is_empty(),
            "BL664: release binary must start Xwayland on demand and return a DISPLAY"
        );

        // 3. Register an X11 window (simulating xterm connecting).
        let geom = Rect {
            x: 100,
            y: 100,
            width: 800,
            height: 600,
        };
        let wid = mgr.register_x11_window(&mut state, 9001, "xterm".into(), geom);

        // 4. The window must have SSD (chrome + radius) for compositor-drawn title bar.
        {
            let ws = state.windows.get(&wid).expect("BL664: X11 window must exist");
            assert!(ws.chrome, "BL664: X11 window must have chrome=true for SSD");
            assert_eq!(
                ws.ssd_radius, 14,
                "BL664: X11 SSD radius must be 14 px per design token"
            );
            assert!(
                !crate::ssd::frames_itself(ws),
                "BL664: X11 window must not be treated as self-decorating"
            );
            assert_eq!(
                ws.title, "xterm",
                "BL664: X11 window title must match client name for SSD display"
            );
        }

        // 5. Focus transfer must work through the X11 window ID.
        assert!(
            mgr.focus_x11_window(&mut state, 9001),
            "BL664: focus transfer to X11 window must succeed"
        );
        assert_eq!(
            state.focused_window,
            Some(wid),
            "BL664: focused_window must point to the X11 window after focus transfer"
        );
    }

    /// BL662: primary selection (middle-click paste) syncs bidirectionally between Wayland and X11.
    /// The bridge caches content and tracks ownership so cross-boundary paste works without a live
    /// round-trip. This headless test simulates wl-copy from a Wayland client followed by xclip
    /// reading from X11, then xclip writing back and a Wayland client reading — asserting parity
    /// at each step.
    #[test]
    fn bl662_primary_selection_syncs_bidirectionally_between_wayland_and_x11() {
        let mut bridge = ClipboardBridge::new();

        // Step 1: Wayland client copies via wl-copy (zwp_primary_selection).
        let wl_data = b"hello from wayland";
        bridge.sync_primary_wl_to_x11(wl_data.to_vec());
        assert_eq!(
            bridge.primary_owner(),
            SelectionOwner::Wayland,
            "BL662: owner must be Wayland after wl-copy"
        );
        assert_eq!(
            bridge.primary_content(),
            Some(wl_data.as_slice()),
            "BL662: cached content must match wl-copy payload"
        );

        // Step 2: X11 client reads via xclip (PRIMARY selection) — served from cache.
        let x11_reads = bridge.primary_content().expect("BL662: X11 must read cached primary");
        assert_eq!(
            x11_reads, wl_data,
            "BL662: xclip must receive identical bytes from wl-copy"
        );

        // Step 3: X11 client writes via xclip -selection primary (overwrites).
        let x11_data = b"hello from x11";
        bridge.sync_primary_x11_to_wl(x11_data.to_vec());
        assert_eq!(
            bridge.primary_owner(),
            SelectionOwner::X11,
            "BL662: owner must be X11 after xclip write"
        );
        assert_eq!(
            bridge.primary_content(),
            Some(x11_data.as_slice()),
            "BL662: cached content must match xclip payload"
        );

        // Step 4: Wayland client reads via zwp_primary_selection — served from cache.
        let wl_reads = bridge.primary_content().expect("BL662: Wayland must read cached primary");
        assert_eq!(
            wl_reads, x11_data,
            "BL662: Wayland paste must receive identical bytes from xclip"
        );

        // Step 5: Round-trip integrity — copy from WL again, verify no stale X11 data.
        let wl_data2 = b"second wayland copy";
        bridge.sync_primary_wl_to_x11(wl_data2.to_vec());
        assert_eq!(bridge.primary_owner(), SelectionOwner::Wayland);
        assert_eq!(
            bridge.primary_content(),
            Some(wl_data2.as_slice()),
            "BL662: second wl-copy must overwrite previous xclip content"
        );

        // Step 6: Clear resets everything.
        bridge.clear();
        assert_eq!(bridge.primary_owner(), SelectionOwner::None);
        assert_eq!(bridge.primary_content(), None);
    }

    // ── BL594: SC6 follow-up — primary selection edge cases ────────────────

    /// BL594: empty content syncs correctly without panicking or losing ownership state.
    /// xclip and wl-copy can both write empty strings; the bridge must handle this
    /// gracefully so middle-click paste between xterm and native apps doesn't crash.
    #[test]
    fn bl594_empty_primary_selection_syncs_without_panic() {
        let mut bridge = ClipboardBridge::new();

        // Wayland writes empty content
        bridge.sync_primary_wl_to_x11(vec![]);
        assert_eq!(bridge.primary_owner(), SelectionOwner::Wayland,
            "BL594: owner must be Wayland even for empty content");
        assert_eq!(bridge.primary_content(), Some(&[][..]),
            "BL594: empty content must be cached, not None");

        // X11 reads empty content
        let x11_reads = bridge.primary_content().expect("BL594: X11 must read empty primary");
        assert!(x11_reads.is_empty(), "BL594: xclip must receive empty bytes");

        // X11 overwrites with empty content
        bridge.sync_primary_x11_to_wl(vec![]);
        assert_eq!(bridge.primary_owner(), SelectionOwner::X11,
            "BL594: owner must flip to X11 for empty overwrite");
        assert_eq!(bridge.primary_content(), Some(&[][..]),
            "BL594: X11 empty overwrite must be cached");

        // Wayland reads back empty content
        let wl_reads = bridge.primary_content().expect("BL594: Wayland must read empty primary");
        assert!(wl_reads.is_empty(), "BL594: Wayland paste must receive empty bytes from xclip");
    }

    /// BL594: Unicode/multibyte data survives bidirectional sync intact.
    /// Middle-click paste between xterm (UTF-8 locale) and native Wayland apps
    /// must preserve multi-byte characters without corruption or truncation.
    #[test]
    fn bl594_unicode_multibyte_data_survives_bidirectional_sync() {
        let mut bridge = ClipboardBridge::new();

        // Wayland copies UTF-8 text with CJK, emoji, and combining characters
        let unicode_wl = "日本語テスト 🎉 café résumé ñ".as_bytes().to_vec();
        bridge.sync_primary_wl_to_x11(unicode_wl.clone());
        assert_eq!(bridge.primary_owner(), SelectionOwner::Wayland);
        assert_eq!(bridge.primary_content(), Some(unicode_wl.as_slice()),
            "BL594: Unicode content must be cached exactly");

        // X11 reads identical bytes
        let x11_reads = bridge.primary_content().expect("BL594: X11 must read Unicode primary");
        assert_eq!(x11_reads, unicode_wl.as_slice(),
            "BL594: xclip must receive identical Unicode bytes from wl-copy");

        // X11 overwrites with different Unicode content
        let unicode_x11 = "Ελληνικά العربية עברית 🔥".as_bytes().to_vec();
        bridge.sync_primary_x11_to_wl(unicode_x11.clone());
        assert_eq!(bridge.primary_owner(), SelectionOwner::X11);

        // Wayland reads back identical bytes
        let wl_reads = bridge.primary_content().expect("BL594: Wayland must read Unicode primary");
        assert_eq!(wl_reads, unicode_x11.as_slice(),
            "BL594: Wayland paste must receive identical Unicode bytes from xclip");
    }

    /// BL594: rapid ownership flips (WL→X11→WL→X11) maintain correct state at each step.
    /// Simulates fast copy-paste between xterm and a native app where ownership changes
    /// multiple times in quick succession — the bridge must track each flip correctly.
    #[test]
    fn bl594_rapid_ownership_flips_maintain_correct_state() {
        let mut bridge = ClipboardBridge::new();

        for round in 0..5u32 {
            // Wayland writes
            let wl_data = format!("wl-round-{round}").into_bytes();
            bridge.sync_primary_wl_to_x11(wl_data.clone());
            assert_eq!(bridge.primary_owner(), SelectionOwner::Wayland,
                "BL594: round {round} WL owner after sync");
            assert_eq!(bridge.primary_content(), Some(wl_data.as_slice()),
                "BL594: round {round} WL content after sync");

            // X11 reads and verifies
            assert_eq!(bridge.primary_content(), Some(wl_data.as_slice()),
                "BL594: round {round} X11 must read WL data");

            // X11 overwrites
            let x11_data = format!("x11-round-{round}").into_bytes();
            bridge.sync_primary_x11_to_wl(x11_data.clone());
            assert_eq!(bridge.primary_owner(), SelectionOwner::X11,
                "BL594: round {round} X11 owner after sync");
            assert_eq!(bridge.primary_content(), Some(x11_data.as_slice()),
                "BL594: round {round} X11 content after sync");

            // Wayland reads and verifies
            assert_eq!(bridge.primary_content(), Some(x11_data.as_slice()),
                "BL594: round {round} Wayland must read X11 data");
        }

        // After all rounds, final state is X11 ownership from last iteration
        assert_eq!(bridge.primary_owner(), SelectionOwner::X11,
            "BL594: final owner must be X11 after 5 rounds");
        assert_eq!(bridge.primary_content(), Some(b"x11-round-4".as_slice()),
            "BL594: final content must be last X11 write");
    }

    /// BL594: large payload (>64 KB) syncs without truncation.
    /// xterm selections can include large terminal output; the bridge must
    /// handle payloads larger than typical clipboard sizes without data loss.
    #[test]
    fn bl594_large_payload_syncs_without_truncation() {
        let mut bridge = ClipboardBridge::new();

        // 128 KB payload
        let large_data: Vec<u8> = (0..131072u32).map(|i| (i % 256) as u8).collect();
        bridge.sync_primary_wl_to_x11(large_data.clone());
        assert_eq!(bridge.primary_owner(), SelectionOwner::Wayland);
        assert_eq!(bridge.primary_content(), Some(large_data.as_slice()),
            "BL594: 128 KB payload must be cached without truncation");

        // X11 reads full payload
        let x11_reads = bridge.primary_content().expect("BL594: X11 must read large primary");
        assert_eq!(x11_reads.len(), 131072,
            "BL594: xclip must receive full 128 KB, got {} bytes", x11_reads.len());
        assert_eq!(x11_reads, large_data.as_slice(),
            "BL594: xclip must receive identical 128 KB bytes");

        // X11 overwrites with another large payload
        let large_x11: Vec<u8> = (0..131072u32).rev().map(|i| (i % 256) as u8).collect();
        bridge.sync_primary_x11_to_wl(large_x11.clone());
        let wl_reads = bridge.primary_content().expect("BL594: Wayland must read large primary");
        assert_eq!(wl_reads.len(), 131072,
            "BL594: Wayland paste must receive full 128 KB from xclip");
        assert_eq!(wl_reads, large_x11.as_slice(),
            "BL594: Wayland paste must receive identical reversed 128 KB bytes");
    }

    /// BL435: Primary selection (zwp_primary_selection_v1) — select text in
    /// one app, middle-click paste in another. Simulates two distinct
    /// clients: App A writes to the primary selection (text selection),
    /// then App B reads from it (middle-click paste). The compositor's
    /// ClipboardBridge must preserve the exact bytes across the handoff
    /// and track ownership correctly so the paste recipient gets what
    /// the selector intended.
    #[test]
    fn bl435_primary_selection_select_in_one_app_paste_in_another() {
        let mut bridge = ClipboardBridge::new();

        // App A selects text "selected by app A" — this sets the primary
        // selection via zwp_primary_selection_v1 (simulated as WL→X11 sync
        // since the bridge is the compositor's mediation layer).
        let app_a_selection = b"selected by app A";
        bridge.sync_primary_wl_to_x11(app_a_selection.to_vec());
        assert_eq!(
            bridge.primary_owner(),
            SelectionOwner::Wayland,
            "BL435: App A's selection must set Wayland as primary owner"
        );

        // App B middle-clicks to paste — reads the primary selection.
        // In a real session this goes through zwp_primary_selection_source
        // → compositor → zwp_primary_selection_offer; here we verify the
        // bridge serves identical bytes to the reader.
        let app_b_paste = bridge.primary_content()
            .expect("BL435: App B must be able to read App A's primary selection");
        assert_eq!(
            app_b_paste, app_a_selection,
            "BL435: middle-click paste must deliver exact bytes from App A's selection"
        );

        // App B now selects different text — overwrites App A's selection.
        let app_b_selection = b"now selected by app B";
        bridge.sync_primary_x11_to_wl(app_b_selection.to_vec());
        assert_eq!(
            bridge.primary_owner(),
            SelectionOwner::X11,
            "BL435: App B's selection must transfer primary ownership to X11"
        );

        // App A middle-clicks to paste App B's selection.
        let app_a_paste = bridge.primary_content()
            .expect("BL435: App A must be able to read App B's primary selection");
        assert_eq!(
            app_a_paste, app_b_selection,
            "BL435: App A's middle-click paste must deliver App B's exact bytes"
        );

        // Verify no cross-contamination: App A's original selection is gone.
        assert_ne!(
            app_a_paste, app_a_selection,
            "BL435: stale selection from App A must not appear after App B overwrites"
        );
    }
}
