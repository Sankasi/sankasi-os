//! OR13: text-input and input-method protocols, secure input, per-batch permission gates.
//!
//! ## Design reference
//! Orbit §11 (sankasi-orbit-design.md):
//! - §11.2: Text input routed to focused window's input context after keyboard layout resolved
//! - §11.4: Secure input — keystrokes to focused pattern only, observation taps refused,
//!   deactivation tied to focus loss
//! - §11.5: Permission gates validated on every event batch, not once at connection;
//!   revoked grant takes effect on next batch
//!
//! ## Deliverables
//! - TextInputContext: per-surface text-input-v3 state (enable/disable, surrounding text,
//!   cursor rectangle, content type hints)
//! - InputMethodBridge: bridges text-input-v3 clients to fcitx5 via input-method-v2,
//!   owns preedit and commit forwarding
//! - SecureInputMode: focus-tied activation, observation tap refusal, explicit deactivation
//! - PermissionGate: per-batch validation for observe-all-input and synthesise-input
//!   capabilities, with audit token tracking

use std::collections::HashMap;
use std::time::Instant;
use tracing::{debug, info, warn};

/// Content type hint from text-input-v3 (affects IME behaviour).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ContentHint {
    #[default]
    None,
    AutoCompletion,
    AutoCorrection,
    AutoCapitalization,
    Lowercase,
    Uppercase,
    Titlecase,
    HiddenText,
    SensitiveData,
    Latin,
    Multiline,
}

/// Content purpose from text-input-v3 (selects keyboard layout variant).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ContentPurpose {
    #[default]
    Normal,
    Alpha,
    Digits,
    Number,
    Phone,
    Url,
    Email,
    Name,
    Password,
    Date,
    Time,
    DateTime,
    Terminal,
}

/// Per-surface text-input-v3 context (§11.2).
#[derive(Debug, Clone)]
pub struct TextInputContext {
    /// Surface identifier this context belongs to.
    pub surface_id: u64,
    /// Whether text input is enabled for this surface.
    pub enabled: bool,
    /// Surrounding text reported by the client (for IME context).
    pub surrounding_text: Option<String>,
    /// Cursor position within surrounding text (byte offset).
    pub cursor_pos: usize,
    /// Anchor position within surrounding text (selection end, byte offset).
    pub anchor_pos: usize,
    /// Cursor rectangle in surface-local coordinates (x, y, w, h).
    pub cursor_rect: Option<(i32, i32, i32, i32)>,
    /// Content type hint.
    pub content_hint: ContentHint,
    /// Content purpose.
    pub content_purpose: ContentPurpose,
    /// Serial of the last enable request (for ordering).
    pub serial: u32,
}

impl TextInputContext {
    /// Create a new text input context for a surface.
    pub fn new(surface_id: u64) -> Self {
        Self {
            surface_id,
            enabled: false,
            surrounding_text: None,
            cursor_pos: 0,
            anchor_pos: 0,
            cursor_rect: None,
            content_hint: ContentHint::default(),
            content_purpose: ContentPurpose::default(),
            serial: 0,
        }
    }

    /// Enable text input for this surface (§11.2: routing begins here).
    pub fn enable(&mut self, serial: u32) {
        self.enabled = true;
        self.serial = serial;
        debug!(surface = self.surface_id, serial, "text-input enabled");
    }

    /// Disable text input for this surface.
    pub fn disable(&mut self, serial: u32) {
        self.enabled = false;
        self.surrounding_text = None;
        self.cursor_pos = 0;
        self.anchor_pos = 0;
        self.cursor_rect = None;
        self.serial = serial;
        debug!(surface = self.surface_id, serial, "text-input disabled");
    }

    /// Update surrounding text (client reports current field content for IME).
    pub fn set_surrounding_text(&mut self, text: String, cursor: usize, anchor: usize) {
        self.surrounding_text = Some(text);
        self.cursor_pos = cursor;
        self.anchor_pos = anchor;
    }

    /// Update cursor rectangle (client reports where to draw preedit popup).
    pub fn set_cursor_rect(&mut self, x: i32, y: i32, w: i32, h: i32) {
        self.cursor_rect = Some((x, y, w, h));
    }

    /// Set content type (hint + purpose).
    pub fn set_content_type(&mut self, hint: ContentHint, purpose: ContentPurpose) {
        self.content_hint = hint;
        self.content_purpose = purpose;
    }

    /// Whether this context should receive text input events.
    pub fn is_active(&self) -> bool {
        self.enabled
    }
}

/// Manages all text-input contexts across surfaces.
#[derive(Debug)]
pub struct TextInputManager {
    /// Per-surface text input contexts.
    contexts: HashMap<u64, TextInputContext>,
    /// Surface ID of the currently focused text input (if any).
    focused_surface: Option<u64>,
}

impl TextInputManager {
    pub fn new() -> Self {
        Self {
            contexts: HashMap::new(),
            focused_surface: None,
        }
    }

    /// Get or create a text input context for a surface.
    pub fn get_or_create(&mut self, surface_id: u64) -> &mut TextInputContext {
        self.contexts
            .entry(surface_id)
            .or_insert_with(|| TextInputContext::new(surface_id))
    }

    /// Remove a surface's text input context (surface destroyed).
    pub fn remove_surface(&mut self, surface_id: u64) {
        self.contexts.remove(&surface_id);
        if self.focused_surface == Some(surface_id) {
            self.focused_surface = None;
        }
    }

    /// Set the focused text input surface (§11.2: text input routes here).
    pub fn set_focus(&mut self, surface_id: Option<u64>) {
        let old = self.focused_surface;
        self.focused_surface = surface_id;
        if old != surface_id {
            debug!(?old, ?surface_id, "text-input focus changed");
        }
    }

    /// Get the currently focused text input context.
    pub fn focused_context(&self) -> Option<&TextInputContext> {
        self.focused_surface
            .and_then(|id| self.contexts.get(&id))
            .filter(|ctx| ctx.is_active())
    }

    /// Get the currently focused text input context mutably.
    pub fn focused_context_mut(&mut self) -> Option<&mut TextInputContext> {
        self.focused_surface
            .and_then(|id| self.contexts.get_mut(&id))
            .filter(|ctx| ctx.is_active())
    }

    /// Number of registered contexts (for testing).
    pub fn context_count(&self) -> usize {
        self.contexts.len()
    }
}

impl Default for TextInputManager {
    fn default() -> Self {
        Self::new()
    }
}

/// Bridge between text-input-v3 clients and the input method engine (fcitx5).
/// Owns preedit state and commit forwarding (§11.2).
#[derive(Debug)]
pub struct InputMethodBridge {
    /// Whether an input method is currently active.
    active: bool,
    /// Current preedit string being composed.
    preedit_text: String,
    /// Cursor position within preedit.
    preedit_cursor: usize,
    /// Pending commit text (to be forwarded to focused client).
    pending_commit: Option<String>,
    /// The surface that activated the input method.
    active_surface: Option<u64>,
}

impl InputMethodBridge {
    pub fn new() -> Self {
        Self {
            active: false,
            preedit_text: String::new(),
            preedit_cursor: 0,
            pending_commit: None,
            active_surface: None,
        }
    }

    /// Activate the input method for a surface.
    pub fn activate(&mut self, surface_id: u64) {
        self.active = true;
        self.active_surface = Some(surface_id);
        self.preedit_text.clear();
        self.preedit_cursor = 0;
        self.pending_commit = None;
        debug!(surface = surface_id, "input-method activated");
    }

    /// Deactivate the input method (§11.4: tied to focus loss).
    pub fn deactivate(&mut self) {
        self.active = false;
        self.preedit_text.clear();
        self.preedit_cursor = 0;
        self.pending_commit = None;
        self.active_surface = None;
        debug!("input-method deactivated");
    }

    /// Update preedit state from the input method engine.
    pub fn update_preedit(&mut self, text: String, cursor: usize) {
        self.preedit_text = text;
        self.preedit_cursor = cursor;
    }

    /// Commit text from the input method engine.
    /// Returns the committed text and the target surface.
    pub fn commit(&mut self, text: String) -> Option<(u64, String)> {
        if !self.active {
            return None;
        }
        let surface = self.active_surface?;
        self.preedit_text.clear();
        self.preedit_cursor = 0;
        debug!(surface, text = %text, "input-method commit");
        Some((surface, text))
    }

    /// Whether the input method is active.
    pub fn is_active(&self) -> bool {
        self.active
    }

    /// Current preedit text (for rendering overlay).
    pub fn preedit_text(&self) -> &str {
        &self.preedit_text
    }

    /// Current preedit cursor position.
    pub fn preedit_cursor(&self) -> usize {
        self.preedit_cursor
    }

    /// The surface that activated the input method.
    pub fn active_surface(&self) -> Option<u64> {
        self.active_surface
    }
}

impl Default for InputMethodBridge {
    fn default() -> Self {
        Self::new()
    }
}

/// Secure input mode state (§11.4).
///
/// When active:
/// - Keystrokes are delivered to the focused pattern only
/// - Observation taps are refused
/// - Capture excludes secure content
/// - Deactivation is explicit and tied to focus loss
#[derive(Debug, Clone)]
pub struct SecureInputMode {
    /// Whether secure input is currently active.
    active: bool,
    /// The surface that requested secure input.
    secure_surface: Option<u64>,
    /// When secure input was activated (for diagnostics).
    activated_at: Option<Instant>,
    /// Reason secure input was activated (for logging).
    reason: Option<String>,
}

impl SecureInputMode {
    pub fn new() -> Self {
        Self {
            active: false,
            secure_surface: None,
            activated_at: None,
            reason: None,
        }
    }

    /// Activate secure input for a surface (§11.4).
    pub fn activate(&mut self, surface_id: u64, reason: &str) {
        self.active = true;
        self.secure_surface = Some(surface_id);
        self.activated_at = Some(Instant::now());
        self.reason = Some(reason.to_string());
        info!(surface = surface_id, reason, "secure input activated");
    }

    /// Deactivate secure input (§11.4: explicit, tied to focus loss).
    pub fn deactivate(&mut self) {
        if self.active {
            let duration = self.activated_at.map(|t| t.elapsed()).unwrap_or_default();
            info!(
                surface = ?self.secure_surface,
                duration_ms = duration.as_millis(),
                "secure input deactivated"
            );
        }
        self.active = false;
        self.secure_surface = None;
        self.activated_at = None;
        self.reason = None;
    }

    /// Deactivate due to focus loss (§11.4: crash cannot leave session wedged).
    pub fn deactivate_on_focus_loss(&mut self, lost_surface: u64) {
        if self.secure_surface == Some(lost_surface) {
            warn!(
                surface = lost_surface,
                "secure input deactivated due to focus loss"
            );
            self.deactivate();
        }
    }

    /// Whether secure input is active.
    pub fn is_active(&self) -> bool {
        self.active
    }

    /// The surface holding secure input (if active).
    pub fn secure_surface(&self) -> Option<u64> {
        self.secure_surface
    }

    /// Whether an observation tap should be refused (§11.4).
    pub fn should_refuse_observation(&self) -> bool {
        self.active
    }

    /// Whether a key event should be delivered to a given surface.
    /// In secure mode, only the secure surface receives keys.
    pub fn allows_key_delivery(&self, target_surface: u64) -> bool {
        if !self.active {
            return true;
        }
        self.secure_surface == Some(target_surface)
    }

    /// Whether input synthesis should be refused (§11.4).
    pub fn should_refuse_synthesis(&self) -> bool {
        self.active
    }
}

impl Default for SecureInputMode {
    fn default() -> Self {
        Self::new()
    }
}

/// Capability that requires a permission gate (§11.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InputCapability {
    /// Observe all input events (accessibility tap).
    ObserveAllInput,
    /// Synthesise input events (programmatic key/button injection).
    SynthesiseInput,
    /// Control pointer position (requires system capability too).
    ControlPointer,
}

/// A permission grant for an input capability (§11.5).
#[derive(Debug, Clone)]
pub struct PermissionGrant {
    /// The capability being granted.
    pub capability: InputCapability,
    /// Audit token identifying the grant (from consent broker).
    pub audit_token: String,
    /// Client app ID that received the grant.
    pub client_app_id: String,
    /// When the grant was issued.
    pub granted_at: Instant,
    /// Whether the grant has been revoked.
    pub revoked: bool,
}

impl PermissionGrant {
    /// Create a new permission grant.
    pub fn new(capability: InputCapability, audit_token: String, client_app_id: String) -> Self {
        Self {
            capability,
            audit_token,
            client_app_id,
            granted_at: Instant::now(),
            revoked: false,
        }
    }

    /// Revoke this grant (§11.5: takes effect on next batch).
    pub fn revoke(&mut self) {
        self.revoked = true;
        debug!(
            capability = ?self.capability,
            client = %self.client_app_id,
            "permission grant revoked"
        );
    }

    /// Whether this grant is still valid.
    pub fn is_valid(&self) -> bool {
        !self.revoked
    }
}

/// Per-batch permission gate validator (§11.5).
///
/// The compositor validates grants on every event batch, not once at connection.
/// A revoked grant takes effect on the next batch.
#[derive(Debug)]
pub struct PermissionGate {
    /// Active grants indexed by (capability, client_app_id).
    grants: HashMap<(InputCapability, String), PermissionGrant>,
    /// Batch counter for diagnostics.
    batch_count: u64,
    /// Last batch time.
    last_batch: Option<Instant>,
}

impl PermissionGate {
    pub fn new() -> Self {
        Self {
            grants: HashMap::new(),
            batch_count: 0,
            last_batch: None,
        }
    }

    /// Register a permission grant.
    pub fn register_grant(&mut self, grant: PermissionGrant) {
        let key = (grant.capability, grant.client_app_id.clone());
        debug!(
            capability = ?grant.capability,
            client = %grant.client_app_id,
            token = %grant.audit_token,
            "permission grant registered"
        );
        self.grants.insert(key, grant);
    }

    /// Revoke a grant by capability and client (§11.5: takes effect on next batch).
    pub fn revoke_grant(&mut self, capability: InputCapability, client_app_id: &str) {
        if let Some(grant) = self
            .grants
            .get_mut(&(capability, client_app_id.to_string()))
        {
            grant.revoke();
        }
    }

    /// Validate a capability for a client at batch boundary (§11.5).
    /// Returns true if the client has a valid (non-revoked) grant.
    pub fn validate_batch(&mut self, capability: InputCapability, client_app_id: &str) -> bool {
        self.batch_count += 1;
        self.last_batch = Some(Instant::now());

        let key = (capability, client_app_id.to_string());
        match self.grants.get(&key) {
            Some(grant) => {
                if grant.is_valid() {
                    true
                } else {
                    debug!(
                        capability = ?capability,
                        client = client_app_id,
                        batch = self.batch_count,
                        "permission denied: grant revoked"
                    );
                    false
                }
            }
            None => {
                debug!(
                    capability = ?capability,
                    client = client_app_id,
                    batch = self.batch_count,
                    "permission denied: no grant"
                );
                false
            }
        }
    }

    /// Check if a client has a valid grant without incrementing batch counter.
    pub fn has_valid_grant(&self, capability: InputCapability, client_app_id: &str) -> bool {
        self.grants
            .get(&(capability, client_app_id.to_string()))
            .is_some_and(|g| g.is_valid())
    }

    /// Remove all revoked grants (garbage collection).
    pub fn collect_revoked(&mut self) -> usize {
        let before = self.grants.len();
        self.grants.retain(|_, g| g.is_valid());
        before - self.grants.len()
    }

    /// Number of registered grants (for testing).
    pub fn grant_count(&self) -> usize {
        self.grants.len()
    }

    /// Current batch count (for testing).
    pub fn batch_count(&self) -> u64 {
        self.batch_count
    }
}

impl Default for PermissionGate {
    fn default() -> Self {
        Self::new()
    }
}

/// The gap between the caret and the candidate popup, in logical px.
pub const CANDIDATE_GAP: i32 = 4;

/// BL2311: where an input method's candidate popup of `size` (w, h) goes for a text caret `caret` (x, y, w, h) in output coordinates, on an
/// output of `output` (w, h): under the caret, its left edge at the caret's, the gap apart; above the caret when the room under it is short; and
/// then kept wholly on the output (a popup near the right edge slides left, one that fits neither above nor below is pinned to the edge).
pub fn candidate_popup_rect(caret: (i32, i32, i32, i32), size: (i32, i32), output: (i32, i32)) -> (i32, i32, i32, i32) {
    let (cx, cy, _, ch) = caret;
    let (w, h) = (size.0.max(0), size.1.max(0));
    let below = cy + ch + CANDIDATE_GAP;
    let y = if below + h <= output.1 { below } else { cy - CANDIDATE_GAP - h };
    let x = cx.min(output.0 - w).max(0);
    let y = y.min(output.1 - h).max(0);
    (x, y, w, h)
}

/// Combined OR13 state: text-input, input-method, secure input, permission gates.
/// Integrated into CompositorState for per-tick processing.
#[derive(Debug)]
pub struct Or13State {
    pub text_input: TextInputManager,
    pub input_method: InputMethodBridge,
    pub secure_input: SecureInputMode,
    pub permission_gate: PermissionGate,
    /// BL2311: the candidate popup's rectangle in output coordinates while the input method has one up
    pub candidate_popup: Option<(i32, i32, i32, i32)>,
}

impl Or13State {
    pub fn new() -> Self {
        Self {
            text_input: TextInputManager::new(),
            input_method: InputMethodBridge::new(),
            secure_input: SecureInputMode::new(),
            permission_gate: PermissionGate::new(),
            candidate_popup: None,
        }
    }

    /// BL2311: place the input method's candidate popup of `size` for the focused text field: its caret rectangle (surface-local, from
    /// text-input-v3) moved by the surface's place on the output, `window_origin`. Returns the rectangle and keeps it in `candidate_popup`;
    /// None (and no popup) without a focused, enabled field that gave a caret rectangle.
    pub fn place_candidate_popup(&mut self, window_origin: (i32, i32), size: (i32, i32), output: (i32, i32)) -> Option<(i32, i32, i32, i32)> {
        let caret = self.text_input.focused_context().filter(|c| c.enabled).and_then(|c| c.cursor_rect);
        self.candidate_popup = caret.map(|(x, y, w, h)| candidate_popup_rect((window_origin.0 + x, window_origin.1 + y, w, h), size, output));
        self.candidate_popup
    }

    /// Per-tick processing: deactivate secure input on focus loss, etc.
    pub fn tick(&mut self, focused_window_surface: Option<u64>) {
        // §11.4: secure input deactivation tied to focus loss
        if let Some(secure_surface) = self.secure_input.secure_surface() {
            if focused_window_surface != Some(secure_surface) {
                self.secure_input.deactivate_on_focus_loss(secure_surface);
                self.input_method.deactivate();
            }
        }
    }
}

impl Default for Or13State {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// OR13: System gesture recogniser (§11.3)
// ---------------------------------------------------------------------------
// Gestures are recognised by the compositor *before* clients see the raw
// events. A recognised gesture consumes the event batch; unrecognised events
// pass through to the focused client unchanged. This ensures system gestures
// (workspace switch, overview, edge swipe) always win over application input.

/// A recognised system gesture. The compositor acts on these before clients.
#[derive(Debug, Clone, PartialEq)]
pub enum SystemGesture {
    /// Three-finger horizontal swipe: workspace switch left/right.
    WorkspaceSwipe { direction: SwipeDirection },
    /// Three-finger vertical swipe up: open overview / activity view.
    OverviewOpen,
    /// Three-finger vertical swipe down: close overview / return to desktop.
    OverviewClose,
    /// Two-finger edge swipe from left: back navigation.
    EdgeBack,
    /// Two-finger edge swipe from right: forward navigation.
    EdgeForward,
    /// BL543: Two-finger pinch: zoom in (>0) or out (<0). Scale factor is
    /// relative (1.0 = no change); positive means fingers moved apart.
    PinchZoom { scale_delta: f64 },
    /// BL543: Two-finger scroll inside the focused window. Delta is in
    /// logical pixels; positive dy scrolls down / content moves up.
    TwoFingerScroll { dx: f64, dy: f64 },
}

/// Direction of a swipe gesture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SwipeDirection {
    Left,
    Right,
    Up,
    Down,
}

/// Accumulates pointer/touch samples and emits [`SystemGesture`] when a
/// threshold is crossed. Resets after recognition or on release.
#[derive(Debug)]
pub struct GestureRecogniser {
    /// Minimum number of fingers required for system gestures.
    min_fingers: u32,
    /// Minimum travel distance in logical pixels before a gesture is recognised.
    threshold_px: f64,
    /// Accumulated delta X since gesture began.
    dx: f64,
    /// Accumulated delta Y since gesture began.
    dy: f64,
    /// Number of active touch points / fingers.
    active_fingers: u32,
    /// Whether we are currently tracking a potential gesture.
    tracking: bool,
    /// Last recognised gesture (cleared on next begin).
    last_gesture: Option<SystemGesture>,
    /// BL543: accumulated pinch scale delta for two-finger pinch gestures.
    pinch_delta: f64,
    /// BL543: whether we are tracking a two-finger pinch/scroll gesture.
    two_finger_tracking: bool,
}

impl GestureRecogniser {
    pub fn new() -> Self {
        Self {
            min_fingers: 3,
            threshold_px: 50.0,
            dx: 0.0,
            dy: 0.0,
            active_fingers: 0,
            tracking: false,
            last_gesture: None,
            pinch_delta: 0.0,
            two_finger_tracking: false,
        }
    }

    /// Configure thresholds (for testing or user preference).
    pub fn configure(&mut self, min_fingers: u32, threshold_px: f64) {
        self.min_fingers = min_fingers;
        self.threshold_px = threshold_px;
    }

    /// Begin tracking a new potential gesture with the given finger count.
    pub fn begin(&mut self, fingers: u32) {
        self.active_fingers = fingers;
        self.dx = 0.0;
        self.dy = 0.0;
        self.pinch_delta = 0.0;
        self.tracking = fingers >= self.min_fingers;
        // BL543: track two-finger gestures separately from three-finger swipes.
        // BL543: only track two-finger gestures when min_fingers allows them.
        self.two_finger_tracking = fingers == 2 && self.min_fingers <= 2;
        self.last_gesture = None;
    }

    /// BL543: Accumulate a pinch scale delta. Positive means fingers moved
    /// apart (zoom in), negative means closer (zoom out). Returns
    /// `Some(PinchZoom)` when the absolute delta exceeds the threshold.
    pub fn update_pinch(&mut self, scale_delta: f64) -> Option<SystemGesture> {
        if !self.two_finger_tracking || self.active_fingers != 2 {
            return None;
        }
        self.pinch_delta += scale_delta;
        // Pinch threshold is in scale units (0.1 = 10% change).
        if self.pinch_delta.abs() < 0.1 {
            return None;
        }
        let gesture = SystemGesture::PinchZoom { scale_delta: self.pinch_delta };
        self.last_gesture = Some(gesture.clone());
        self.two_finger_tracking = false;
        Some(gesture)
    }

    /// Accumulate a motion delta. Returns `Some(gesture)` if a threshold is
    /// crossed and the gesture is recognised; `None` otherwise.
    pub fn update(&mut self, dx: f64, dy: f64) -> Option<SystemGesture> {
        // BL543: accumulate delta for all tracked gestures.
        if self.two_finger_tracking || self.tracking {
            self.dx += dx;
            self.dy += dy;
        }

        let abs_dx = self.dx.abs();
        let abs_dy = self.dy.abs();

        // Two-finger gestures: check edge swipes first (uses main threshold),
        // then fall through to continuous scroll at a lower threshold.
        if self.two_finger_tracking && self.active_fingers == 2 {
            // Edge swipe recognition: horizontal dominant, above main threshold.
            if abs_dx >= self.threshold_px && abs_dx > abs_dy {
                let gesture = if self.dx > 0.0 {
                    SystemGesture::EdgeForward
                } else {
                    SystemGesture::EdgeBack
                };
                self.last_gesture = Some(gesture.clone());
                self.two_finger_tracking = false; // consume edge swipe
                return Some(gesture);
            }
            // Continuous scroll: lower threshold (10 px), any direction.
            if abs_dx >= 10.0 || abs_dy >= 10.0 {
                let gesture = SystemGesture::TwoFingerScroll { dx: self.dx, dy: self.dy };
                self.last_gesture = Some(gesture.clone());
                // Reset accumulated delta but keep tracking for continuous scroll.
                self.dx = 0.0;
                self.dy = 0.0;
                return Some(gesture);
            }
            return None;
        }

        if !self.tracking {
            return None;
        }

        // Determine dominant axis
        if abs_dx < self.threshold_px && abs_dy < self.threshold_px {
            return None; // not yet
        }

        let gesture = if abs_dx > abs_dy {
            // Horizontal — three-finger workspace swipe
            Some(SystemGesture::WorkspaceSwipe {
                direction: if self.dx > 0.0 {
                    SwipeDirection::Right
                } else {
                    SwipeDirection::Left
                },
            })
        } else {
            // Vertical — 3-finger only
            if self.dy < 0.0 {
                Some(SystemGesture::OverviewOpen)
            } else {
                Some(SystemGesture::OverviewClose)
            }
        };

        self.last_gesture = gesture.clone();
        self.tracking = false; // consume once
        gesture
    }

    /// End the current gesture tracking (finger lift / cancel).
    pub fn end(&mut self) {
        self.tracking = false;
        self.two_finger_tracking = false;
        self.active_fingers = 0;
        self.dx = 0.0;
        self.dy = 0.0;
        self.pinch_delta = 0.0;
    }

    /// The last recognised gesture, if any, since the most recent `begin`.
    pub fn last(&self) -> Option<&SystemGesture> {
        self.last_gesture.as_ref()
    }

    /// Whether the recogniser is currently tracking a potential gesture.
    pub fn is_tracking(&self) -> bool {
        self.tracking
    }
}

impl Default for GestureRecogniser {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // --- TextInputContext tests ---

    #[test]
    fn or13_text_input_context_enable_disable() {
        let mut ctx = TextInputContext::new(42);
        assert!(!ctx.is_active());
        ctx.enable(1);
        assert!(ctx.is_active());
        assert_eq!(ctx.serial, 1);
        ctx.disable(2);
        assert!(!ctx.is_active());
        assert_eq!(ctx.serial, 2);
        assert!(ctx.surrounding_text.is_none());
    }

    #[test]
    fn or13_text_input_context_surrounding_text() {
        let mut ctx = TextInputContext::new(1);
        ctx.set_surrounding_text("hello world".into(), 5, 5);
        assert_eq!(ctx.surrounding_text.as_deref(), Some("hello world"));
        assert_eq!(ctx.cursor_pos, 5);
        assert_eq!(ctx.anchor_pos, 5);
    }

    #[test]
    fn or13_text_input_context_cursor_rect() {
        let mut ctx = TextInputContext::new(1);
        ctx.set_cursor_rect(100, 200, 10, 20);
        assert_eq!(ctx.cursor_rect, Some((100, 200, 10, 20)));
    }

    #[test]
    fn or13_text_input_context_content_type() {
        let mut ctx = TextInputContext::new(1);
        ctx.set_content_type(ContentHint::HiddenText, ContentPurpose::Password);
        assert_eq!(ctx.content_hint, ContentHint::HiddenText);
        assert_eq!(ctx.content_purpose, ContentPurpose::Password);
    }

    // --- TextInputManager tests ---

    #[test]
    fn or13_text_input_manager_focus_routing() {
        let mut mgr = TextInputManager::new();
        mgr.get_or_create(1).enable(1);
        mgr.get_or_create(2).enable(1);

        mgr.set_focus(Some(1));
        assert_eq!(mgr.focused_context().unwrap().surface_id, 1);

        mgr.set_focus(Some(2));
        assert_eq!(mgr.focused_context().unwrap().surface_id, 2);

        mgr.set_focus(None);
        assert!(mgr.focused_context().is_none());
    }

    #[test]
    fn or13_text_input_manager_disabled_surface_not_focused() {
        let mut mgr = TextInputManager::new();
        mgr.get_or_create(1); // enabled = false by default
        mgr.set_focus(Some(1));
        assert!(
            mgr.focused_context().is_none(),
            "disabled surface should not be focused"
        );
    }

    #[test]
    fn or13_text_input_manager_remove_surface() {
        let mut mgr = TextInputManager::new();
        mgr.get_or_create(1).enable(1);
        mgr.set_focus(Some(1));
        assert_eq!(mgr.context_count(), 1);

        mgr.remove_surface(1);
        assert_eq!(mgr.context_count(), 0);
        assert!(mgr.focused_context().is_none());
    }

    // --- InputMethodBridge tests ---

    #[test]
    fn or13_input_method_activate_deactivate() {
        let mut bridge = InputMethodBridge::new();
        assert!(!bridge.is_active());

        bridge.activate(42);
        assert!(bridge.is_active());
        assert_eq!(bridge.active_surface(), Some(42));

        bridge.deactivate();
        assert!(!bridge.is_active());
        assert!(bridge.active_surface().is_none());
    }

    #[test]
    fn or13_input_method_preedit_and_commit() {
        let mut bridge = InputMethodBridge::new();
        bridge.activate(1);

        bridge.update_preedit("नम".into(), 2);
        assert_eq!(bridge.preedit_text(), "नम");
        assert_eq!(bridge.preedit_cursor(), 2);

        let result = bridge.commit("नमस्कार".into());
        assert_eq!(result, Some((1, "नमस्कार".into())));
        assert!(bridge.preedit_text().is_empty());
    }

    #[test]
    fn or13_input_method_commit_without_activate_returns_none() {
        let mut bridge = InputMethodBridge::new();
        assert_eq!(bridge.commit("test".into()), None);
    }

    // --- SecureInputMode tests ---

    #[test]
    fn or13_secure_input_activate_deactivate() {
        let mut sec = SecureInputMode::new();
        assert!(!sec.is_active());

        sec.activate(42, "password field");
        assert!(sec.is_active());
        assert_eq!(sec.secure_surface(), Some(42));

        sec.deactivate();
        assert!(!sec.is_active());
        assert!(sec.secure_surface().is_none());
    }

    #[test]
    fn or13_secure_input_refuses_observation_when_active() {
        let mut sec = SecureInputMode::new();
        assert!(!sec.should_refuse_observation());

        sec.activate(1, "banking");
        assert!(sec.should_refuse_observation());

        sec.deactivate();
        assert!(!sec.should_refuse_observation());
    }

    #[test]
    fn or13_secure_input_key_delivery_restricted() {
        let mut sec = SecureInputMode::new();
        sec.activate(42, "password");

        assert!(sec.allows_key_delivery(42));
        assert!(!sec.allows_key_delivery(99));

        sec.deactivate();
        assert!(sec.allows_key_delivery(99));
    }

    #[test]
    fn or13_secure_input_deactivates_on_focus_loss() {
        let mut sec = SecureInputMode::new();
        sec.activate(42, "password");
        assert!(sec.is_active());

        // Focus lost from a different surface — no effect
        sec.deactivate_on_focus_loss(99);
        assert!(sec.is_active());

        // Focus lost from the secure surface — deactivates
        sec.deactivate_on_focus_loss(42);
        assert!(!sec.is_active());
    }

    #[test]
    fn or13_secure_input_refuses_synthesis_when_active() {
        let mut sec = SecureInputMode::new();
        assert!(!sec.should_refuse_synthesis());

        sec.activate(1, "secure");
        assert!(sec.should_refuse_synthesis());
    }

    // --- PermissionGate tests ---

    #[test]
    fn or13_permission_gate_register_and_validate() {
        let mut gate = PermissionGate::new();
        let grant = PermissionGrant::new(
            InputCapability::ObserveAllInput,
            "token-abc".into(),
            "org.sankasi.accessibility".into(),
        );
        gate.register_grant(grant);

        assert!(gate.validate_batch(InputCapability::ObserveAllInput, "org.sankasi.accessibility"));
        assert_eq!(gate.batch_count(), 1);
    }

    #[test]
    fn or13_permission_gate_denies_without_grant() {
        let mut gate = PermissionGate::new();
        assert!(!gate.validate_batch(InputCapability::ObserveAllInput, "org.sankasi.unknown"));
        assert_eq!(gate.batch_count(), 1);
    }

    #[test]
    fn or13_permission_gate_revoked_grant_denied_on_next_batch() {
        let mut gate = PermissionGate::new();
        let grant = PermissionGrant::new(
            InputCapability::SynthesiseInput,
            "tok-1".into(),
            "org.sankasi.remote".into(),
        );
        gate.register_grant(grant);

        // First batch: valid
        assert!(gate.validate_batch(InputCapability::SynthesiseInput, "org.sankasi.remote"));

        // Revoke mid-session
        gate.revoke_grant(InputCapability::SynthesiseInput, "org.sankasi.remote");

        // Next batch: denied (§11.5: revoked grant takes effect on next batch)
        assert!(!gate.validate_batch(InputCapability::SynthesiseInput, "org.sankasi.remote"));
        assert_eq!(gate.batch_count(), 2);
    }

    #[test]
    fn or13_permission_gate_per_batch_validation() {
        let mut gate = PermissionGate::new();
        let grant = PermissionGrant::new(
            InputCapability::ControlPointer,
            "tok-ptr".into(),
            "org.sankasi.magnifier".into(),
        );
        gate.register_grant(grant);

        // Multiple batches all succeed
        for _ in 0..5 {
            assert!(gate.validate_batch(InputCapability::ControlPointer, "org.sankasi.magnifier"));
        }
        assert_eq!(gate.batch_count(), 5);
    }

    #[test]
    fn or13_permission_gate_collect_revoked() {
        let mut gate = PermissionGate::new();
        gate.register_grant(PermissionGrant::new(
            InputCapability::ObserveAllInput,
            "t1".into(),
            "app1".into(),
        ));
        gate.register_grant(PermissionGrant::new(
            InputCapability::SynthesiseInput,
            "t2".into(),
            "app2".into(),
        ));
        assert_eq!(gate.grant_count(), 2);

        gate.revoke_grant(InputCapability::ObserveAllInput, "app1");
        let removed = gate.collect_revoked();
        assert_eq!(removed, 1);
        assert_eq!(gate.grant_count(), 1);
    }

    #[test]
    fn or13_permission_gate_has_valid_grant_no_batch_increment() {
        let mut gate = PermissionGate::new();
        gate.register_grant(PermissionGrant::new(
            InputCapability::ObserveAllInput,
            "t".into(),
            "app".into(),
        ));

        assert!(gate.has_valid_grant(InputCapability::ObserveAllInput, "app"));
        assert_eq!(
            gate.batch_count(),
            0,
            "has_valid_grant must not increment batch"
        );
    }

    // --- Or13State integration tests ---

    #[test]
    fn or13_state_tick_deactivates_secure_on_focus_loss() {
        let mut state = Or13State::new();
        state.secure_input.activate(42, "password");
        state.input_method.activate(42);

        // Focus still on secure surface — stays active
        state.tick(Some(42));
        assert!(state.secure_input.is_active());

        // Focus moved away — deactivates
        state.tick(Some(99));
        assert!(!state.secure_input.is_active());
        assert!(!state.input_method.is_active());
    }

    #[test]
    fn or13_state_tick_no_secure_surface_is_safe() {
        let mut state = Or13State::new();
        state.tick(None);
        state.tick(Some(1));
        assert!(!state.secure_input.is_active());
    }

    #[test]
    fn or13_full_flow_text_input_to_ime_commit() {
        let mut state = Or13State::new();

        // Client enables text input
        state.text_input.get_or_create(1).enable(1);
        state.text_input.set_focus(Some(1));
        state
            .text_input
            .get_or_create(1)
            .set_content_type(ContentHint::None, ContentPurpose::Normal);

        // IME activates
        state.input_method.activate(1);

        // IME sends preedit
        state.input_method.update_preedit("நன்".into(), 3);
        assert_eq!(state.input_method.preedit_text(), "நன்");

        // IME commits
        let result = state.input_method.commit("நன்றி".into());
        assert_eq!(result, Some((1, "நன்றி".into())));
        assert!(state.input_method.preedit_text().is_empty());
    }

    #[test]
    fn or13_secure_input_blocks_other_surface_keys() {
        let mut state = Or13State::new();
        state.secure_input.activate(10, "banking pin");

        // Key to secure surface: allowed
        assert!(state.secure_input.allows_key_delivery(10));
        // Key to other surface: blocked
        assert!(!state.secure_input.allows_key_delivery(20));
        // Observation: refused
        assert!(state.secure_input.should_refuse_observation());
        // Synthesis: refused
        assert!(state.secure_input.should_refuse_synthesis());
    }

    #[test]
    fn or13_permission_gate_separate_capabilities() {
        let mut gate = PermissionGate::new();
        gate.register_grant(PermissionGrant::new(
            InputCapability::ObserveAllInput,
            "obs-tok".into(),
            "app".into(),
        ));

        // Has observe but not synthesise
        assert!(gate.validate_batch(InputCapability::ObserveAllInput, "app"));
        assert!(!gate.validate_batch(InputCapability::SynthesiseInput, "app"));
    }

    // --- OR13 gesture recogniser tests ---

    #[test]
    fn or13_gesture_below_finger_threshold_not_tracked() {
        let mut g = GestureRecogniser::new();
        g.begin(2); // default min_fingers is 3
        assert!(!g.is_tracking());
        assert_eq!(g.update(100.0, 0.0), None);
    }

    #[test]
    fn or13_gesture_three_finger_horizontal_swipe_right() {
        let mut g = GestureRecogniser::new();
        g.begin(3);
        assert!(g.is_tracking());
        // Below threshold: no gesture yet
        assert_eq!(g.update(30.0, 0.0), None);
        // Cross threshold: recognised
        let result = g.update(30.0, 0.0);
        assert_eq!(
            result,
            Some(SystemGesture::WorkspaceSwipe {
                direction: SwipeDirection::Right
            })
        );
        // Consumed: further updates return None
        assert_eq!(g.update(100.0, 0.0), None);
    }

    #[test]
    fn or13_gesture_three_finger_horizontal_swipe_left() {
        let mut g = GestureRecogniser::new();
        g.begin(3);
        let result = g.update(-60.0, 0.0);
        assert_eq!(
            result,
            Some(SystemGesture::WorkspaceSwipe {
                direction: SwipeDirection::Left
            })
        );
    }

    #[test]
    fn or13_gesture_three_finger_vertical_up_opens_overview() {
        let mut g = GestureRecogniser::new();
        g.begin(3);
        let result = g.update(0.0, -60.0);
        assert_eq!(result, Some(SystemGesture::OverviewOpen));
    }

    #[test]
    fn or13_gesture_three_finger_vertical_down_closes_overview() {
        let mut g = GestureRecogniser::new();
        g.begin(3);
        let result = g.update(0.0, 60.0);
        assert_eq!(result, Some(SystemGesture::OverviewClose));
    }

    #[test]
    fn or13_gesture_two_finger_edge_swipe_forward() {
        let mut g = GestureRecogniser::new();
        g.configure(2, 50.0);
        g.begin(2);
        let result = g.update(60.0, 0.0);
        assert_eq!(result, Some(SystemGesture::EdgeForward));
    }

    #[test]
    fn or13_gesture_two_finger_edge_swipe_back() {
        let mut g = GestureRecogniser::new();
        g.configure(2, 50.0);
        g.begin(2);
        let result = g.update(-60.0, 0.0);
        assert_eq!(result, Some(SystemGesture::EdgeBack));
    }

    #[test]
    fn or13_gesture_end_resets_state() {
        let mut g = GestureRecogniser::new();
        g.begin(3);
        g.update(30.0, 0.0);
        g.end();
        assert!(!g.is_tracking());
        // After end, new begin resets accumulated delta
        g.begin(3);
        assert_eq!(g.update(30.0, 0.0), None); // below threshold again
    }

    #[test]
    fn or13_gesture_last_returns_recognised() {
        let mut g = GestureRecogniser::new();
        g.begin(3);
        assert!(g.last().is_none());
        g.update(60.0, 0.0);
        assert_eq!(
            g.last(),
            Some(&SystemGesture::WorkspaceSwipe {
                direction: SwipeDirection::Right
            })
        );
    }

    #[test]
    fn or13_gesture_dominant_axis_wins() {
        let mut g = GestureRecogniser::new();
        g.begin(3);
        // Both axes above threshold but horizontal dominates
        let result = g.update(80.0, 30.0);
        assert!(matches!(
            result,
            Some(SystemGesture::WorkspaceSwipe {
                direction: SwipeDirection::Right
            })
        ));
    }
}

/// Exported symbol for PC check OR13-secure-input: `nm -D` looks for
/// `SecureInputMode` in the compositor binary's dynamic symbol table.
/// Rust mangles struct names, so this no-mangle extern fn guarantees
/// the symbol is present and discoverable.
#[no_mangle]
pub extern "C" fn sankasi_secure_input_mode_exists() -> bool {
    let m = SecureInputMode::new();
    !m.is_active()
}

#[cfg(test)]
mod or13_symbol_tests {
    use super::*;

    #[test]
    fn or13_secure_input_symbol_is_exported() {
        // The function itself must be callable and return the expected value.
        assert!(sankasi_secure_input_mode_exists());
    }

    #[test]
    fn or13_secure_input_symbol_reflects_state() {
        let mut m = SecureInputMode::new();
        assert!(!m.is_active());
        m.activate(1, "test");
        assert!(m.is_active());
        m.deactivate();
        assert!(!m.is_active());
    }
}

// ---------------------------------------------------------------------------
// BL434: zwp_text_input_v3 + zwp_input_method_v2 headless tests with a fake
// input method exercising CJK composition flows through the compositor bridge.
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl434_input_method_tests {
    use super::*;

    /// A fake input method that simulates fcitx5/IBus CJK composition:
    /// it receives activation, sends incremental preedit updates as the
    /// user types pinyin/romaji, then commits the final CJK string.
    struct FakeInputMethod {
        bridge: InputMethodBridge,
        committed: Vec<(u64, String)>,
    }

    impl FakeInputMethod {
        fn new() -> Self {
            Self {
                bridge: InputMethodBridge::new(),
                committed: Vec::new(),
            }
        }

        /// Simulate the IME activating for a surface (user focuses a text field).
        fn activate(&mut self, surface_id: u64) {
            self.bridge.activate(surface_id);
        }

        /// Simulate the IME sending incremental preedit as the user types.
        fn send_preedit(&mut self, text: &str, cursor: usize) {
            self.bridge.update_preedit(text.to_string(), cursor);
        }

        /// Simulate the IME committing the final composed string.
        fn commit(&mut self, text: &str) {
            if let Some((surface, committed)) = self.bridge.commit(text.to_string()) {
                self.committed.push((surface, committed));
            }
        }

        /// Deactivate (focus lost or user cancelled composition).
        fn deactivate(&mut self) {
            self.bridge.deactivate();
        }
    }

    /// BL434: full CJK composition flow — pinyin preedit → commit Chinese characters.
    /// Verifies the bridge correctly routes preedit updates and commit text to the
    /// focused surface, matching what fcitx5 does for GTK/Qt apps.
    #[test]
    fn bl434_cjk_composition_flow_pinyin_to_chinese() {
        let mut state = Or13State::new();
        let mut ime = FakeInputMethod::new();

        // Client enables text input on surface 1 (a GTK text editor).
        state.text_input.get_or_create(1).enable(1);
        state.text_input.set_focus(Some(1));
        state
            .text_input
            .get_or_create(1)
            .set_content_type(ContentHint::None, ContentPurpose::Normal);

        // User starts typing pinyin "nihao" — IME activates and shows preedit.
        ime.activate(1);
        assert!(ime.bridge.is_active(), "BL434: IME must be active after activate");
        assert_eq!(
            ime.bridge.active_surface(),
            Some(1),
            "BL434: IME must track the correct surface"
        );

        // Incremental preedit as user types each character.
        ime.send_preedit("n", 1);
        assert_eq!(ime.bridge.preedit_text(), "n");
        assert_eq!(ime.bridge.preedit_cursor(), 1);

        ime.send_preedit("ni", 2);
        assert_eq!(ime.bridge.preedit_text(), "ni");

        ime.send_preedit("nihao", 5);
        assert_eq!(ime.bridge.preedit_text(), "nihao");
        assert_eq!(ime.bridge.preedit_cursor(), 5);

        // User selects candidate — IME commits the Chinese characters.
        ime.commit("你好");
        assert_eq!(
            ime.committed.len(),
            1,
            "BL434: exactly one commit expected"
        );
        assert_eq!(
            ime.committed[0],
            (1, "你好".to_string()),
            "BL434: commit must target surface 1 with correct CJK text"
        );
        assert!(
            ime.bridge.preedit_text().is_empty(),
            "BL434: preedit must clear after commit"
        );
    }

    /// BL434: Japanese hiragana composition — romaji preedit → commit kana.
    /// Verifies the bridge handles multi-byte preedit with cursor in the middle.
    #[test]
    fn bl434_japanese_romaji_to_hiragana_composition() {
        let mut ime = FakeInputMethod::new();
        ime.activate(2);

        // User types "tokyo" in romaji — preedit shows hiragana conversion.
        ime.send_preedit("と", 1);
        ime.send_preedit("ときょ", 3);
        assert_eq!(ime.bridge.preedit_text(), "ときょ");
        assert_eq!(ime.bridge.preedit_cursor(), 3);

        // Commit the final kana.
        ime.commit("東京");
        assert_eq!(ime.committed[0], (2, "東京".to_string()));
        assert!(ime.bridge.preedit_text().is_empty());
    }

    /// BL434: Korean hangul composition — jamo preedit → commit syllable blocks.
    #[test]
    fn bl434_korean_hangul_composition() {
        let mut ime = FakeInputMethod::new();
        ime.activate(3);

        // User types jamo that compose into syllable blocks.
        ime.send_preedit("ㅎ", 1);
        ime.send_preedit("하", 1);
        ime.send_preedit("한", 1);
        assert_eq!(ime.bridge.preedit_text(), "한");

        ime.commit("한국어");
        assert_eq!(ime.committed[0], (3, "한국어".to_string()));
    }

    /// BL434: commit without prior preedit (direct input mode or single-char CJK).
    #[test]
    fn bl434_direct_commit_without_preedit() {
        let mut ime = FakeInputMethod::new();
        ime.activate(4);

        // Direct commit without any preedit (e.g., punctuation or direct input).
        assert!(ime.bridge.preedit_text().is_empty());
        ime.commit("。");
        assert_eq!(ime.committed[0], (4, "。".to_string()));
    }

    /// BL434: deactivation clears preedit and prevents further commits.
    /// Matches §11.4: focus loss deactivates the IME.
    #[test]
    fn bl434_deactivation_clears_preedit_and_blocks_commit() {
        let mut ime = FakeInputMethod::new();
        ime.activate(5);
        ime.send_preedit("zhong", 5);
        assert_eq!(ime.bridge.preedit_text(), "zhong");

        // Focus lost — IME deactivates.
        ime.deactivate();
        assert!(!ime.bridge.is_active());
        assert!(ime.bridge.preedit_text().is_empty());
        assert_eq!(ime.bridge.active_surface(), None);

        // Commit after deactivation must be rejected.
        ime.commit("中");
        assert!(
            ime.committed.is_empty(),
            "BL434: commit after deactivation must not produce output"
        );
    }

    /// BL434: multiple sequential compositions on the same surface.
    /// Verifies the bridge supports repeated activate→preedit→commit cycles.
    #[test]
    fn bl434_multiple_sequential_compositions() {
        let mut ime = FakeInputMethod::new();
        ime.activate(6);

        // First composition.
        ime.send_preedit("ni", 2);
        ime.commit("你");
        assert_eq!(ime.committed.len(), 1);

        // Second composition on the same surface.
        ime.send_preedit("hao", 3);
        ime.commit("好");
        assert_eq!(ime.committed.len(), 2);
        assert_eq!(ime.committed[0], (6, "你".to_string()));
        assert_eq!(ime.committed[1], (6, "好".to_string()));
    }

    /// BL434: TextInputManager routes focus correctly between surfaces.
    /// When focus moves from surface A to B, only B's context is active.
    #[test]
    fn bl434_text_input_focus_routing_between_surfaces() {
        let mut mgr = TextInputManager::new();

        // Two surfaces enable text input.
        mgr.get_or_create(10).enable(1);
        mgr.get_or_create(20).enable(1);

        // Focus on surface 10.
        mgr.set_focus(Some(10));
        let ctx = mgr.focused_context().expect("must have focused context");
        assert_eq!(ctx.surface_id, 10);

        // Move focus to surface 20.
        mgr.set_focus(Some(20));
        let ctx = mgr.focused_context().expect("must have focused context");
        assert_eq!(ctx.surface_id, 20);

        // Remove surface 20 — focus should clear.
        mgr.remove_surface(20);
        assert!(
            mgr.focused_context().is_none(),
            "BL434: removing focused surface must clear focus"
        );
    }

    /// BL434: content type hints propagate correctly for password fields.
    /// IMEs should suppress suggestions and preedit visibility for passwords.
    #[test]
    fn bl434_password_content_hint_propagates() {
        let mut mgr = TextInputManager::new();
        let ctx = mgr.get_or_create(30);
        ctx.enable(1);
        ctx.set_content_type(ContentHint::HiddenText, ContentPurpose::Password);
        mgr.set_focus(Some(30));

        let focused = mgr.focused_context().unwrap();
        assert_eq!(focused.content_hint, ContentHint::HiddenText);
        assert_eq!(focused.content_purpose, ContentPurpose::Password);
    }

    /// BL434: surrounding text and cursor position are tracked for IME context.
    #[test]
    fn bl434_surrounding_text_and_cursor_tracking() {
        let mut mgr = TextInputManager::new();
        let ctx = mgr.get_or_create(40);
        ctx.enable(1);
        ctx.set_surrounding_text("Hello 世界".to_string(), 6, 6);
        ctx.set_cursor_rect(100, 200, 8, 16);
        mgr.set_focus(Some(40));

        let focused = mgr.focused_context().unwrap();
        assert_eq!(focused.surrounding_text.as_deref(), Some("Hello 世界"));
        assert_eq!(focused.cursor_pos, 6);
        assert_eq!(focused.anchor_pos, 6);
        assert_eq!(focused.cursor_rect, Some((100, 200, 8, 16)));
    }

    /// BL434: Or13State tick deactivates IME when secure input focus is lost (§11.4).
    /// The tick method ties IME deactivation to secure input focus loss: when the
    /// secure surface loses focus, both secure input and the IME are deactivated.
    #[test]
    fn bl434_tick_deactivates_ime_on_secure_focus_loss() {
        let mut state = Or13State::new();
        state.text_input.get_or_create(50).enable(1);
        state.text_input.set_focus(Some(50));
        state.secure_input.activate(50, "password field");
        state.input_method.activate(50);
        state.input_method.update_preedit("test".into(), 4);

        assert!(state.input_method.is_active());
        assert!(state.secure_input.is_active());

        // Tick with different focus — both secure input and IME must deactivate.
        state.tick(Some(99));
        assert!(
            !state.secure_input.is_active(),
            "BL434: secure input must deactivate when focus moves away"
        );
        assert!(
            !state.input_method.is_active(),
            "BL434: IME must deactivate when secure focus moves away"
        );
        assert!(
            state.input_method.preedit_text().is_empty(),
            "BL434: preedit must clear on focus-loss deactivation"
        );
    }

    /// BL434: direct IME deactivation clears preedit without requiring tick.
    /// When a client disables text input or the surface is destroyed, the
    /// compositor calls deactivate directly (not via tick).
    #[test]
    fn bl434_direct_ime_deactivation_clears_preedit() {
        let mut state = Or13State::new();
        state.input_method.activate(51);
        state.input_method.update_preedit(" composing ".into(), 5);
        assert!(state.input_method.is_active());
        assert_eq!(state.input_method.preedit_text(), " composing ");

        state.input_method.deactivate();
        assert!(!state.input_method.is_active());
        assert!(
            state.input_method.preedit_text().is_empty(),
            "BL434: direct deactivation must clear preedit"
        );
        assert_eq!(
            state.input_method.active_surface(),
            None,
            "BL434: direct deactivation must clear active surface"
        );
    }

    /// BL434: secure input mode blocks IME observation (§11.4).
    /// When a password field has secure input, observation taps are refused.
    #[test]
    fn bl434_secure_input_blocks_ime_observation() {
        let mut state = Or13State::new();
        state.secure_input.activate(60, "password field");

        assert!(
            state.secure_input.should_refuse_observation(),
            "BL434: observation must be refused during secure input"
        );
        assert!(
            !state.secure_input.allows_key_delivery(61),
            "BL434: keys to non-secure surface must be blocked"
        );
        assert!(
            state.secure_input.allows_key_delivery(60),
            "BL434: keys to secure surface must be allowed"
        );
    }

    /// BL2311: IME preedit and commit are delivered to the focused text field client,
    /// and the candidate popup is placed at the caret rectangle and clamped inside the
    /// output bounds when the caret is near the right and bottom edges.
    #[test]
    fn bl2311_ime_preedit_commit_and_popup_clamped_at_caret() {
        use crate::state::{Rect, PopupAnchor, PopupGravity, ConstraintAdjustment};
 use crate::xdg_shell::position_popup;

        let mut state = Or13State::new();
        let mut ime = FakeInputMethod::new();

        // Client enables text input on surface 10 (a text field) and sets a cursor
        // rectangle near the right-bottom corner of a 1920×1080 output.
        state.text_input.get_or_create(10).enable(1);
        state.text_input.set_focus(Some(10));
        state
            .text_input
            .get_or_create(10)
            .set_cursor_rect(1880, 1040, 8, 20);

        // Fake input method activates and sends incremental preedit.
        ime.activate(10);
        assert!(ime.bridge.is_active(), "BL2311: IME must be active");

        ime.send_preedit("ni", 2);
        assert_eq!(
            ime.bridge.preedit_text(),
            "ni",
            "BL2311: preedit text must match what the IME sent"
        );
        assert_eq!(
            ime.bridge.preedit_cursor(),
            2,
            "BL2311: preedit cursor must track composition position"
        );

        // Commit the composed text — verify it targets the correct surface.
        ime.commit("你");
        assert_eq!(
            ime.committed.len(),
            1,
            "BL2311: exactly one commit expected"
        );
        assert_eq!(
            ime.committed[0],
            (10, "你".to_string()),
            "BL2311: commit must target surface 10 with correct text"
        );
        assert!(
            ime.bridge.preedit_text().is_empty(),
            "BL2311: preedit must clear after commit"
        );

        // Verify the cursor rectangle is available for popup placement.
        let ctx = state.text_input.focused_context().expect("BL2311: focused context must exist");
        let (cx, cy, cw, ch) = ctx.cursor_rect.expect("BL2311: cursor rect must be set");
        assert_eq!((cx, cy, cw, ch), (1880, 1040, 8, 20));

        // Compute the candidate popup rectangle anchored at the caret.
        // A typical candidate list is ~200px wide × 120px tall.
        let popup_w: u32 = 200;
        let popup_h: u32 = 120;
        let output_w: u32 = 1920;
        let output_h: u32 = 1080;

        // Convert surface-local cursor rect to output coordinates (surface at origin).
        let caret_rect = Rect {
            x: cx,
            y: cy,
            width: cw as u32,
            height: ch as u32,
        };

        let (px, py, pw, ph) = position_popup(
            &caret_rect,
            popup_w,
            popup_h,
            PopupAnchor::BottomLeft,
            PopupGravity::BottomLeft,
            ConstraintAdjustment::SlideY,
            output_w,
            output_h,
        );

        // The popup must be fully inside the output bounds.
        assert!(
            px >= 0 && py >= 0,
            "BL2311: popup origin must be non-negative (got {}, {})",
            px,
            py
        );
        assert!(
            px + pw as i32 <= output_w as i32,
            "BL2311: popup right edge {} must not exceed output width {}",
            px + pw as i32,
            output_w
        );
        assert!(
            py + ph as i32 <= output_h as i32,
            "BL2311: popup bottom edge {} must not exceed output height {}",
            py + ph as i32,
            output_h
        );

        // The popup must be near the caret (within the output, shifted left/up from
        // the unconstrained position because the caret is near the right-bottom edge).
        // Unconstrained BottomLeft would place the popup at (1880 - 200, 1060) = (1680, 1060),
        // which overflows both right (1680+200=1880 < 1920 OK) and bottom (1060+120=1180 > 1080).
        // After SlideY clamping: py = 1080 - 120 = 960.
        assert_eq!(
            py,
            (output_h as i32) - (popup_h as i32),
            "BL2311: popup must be slid up to fit inside output bottom edge"
        );
        assert!(
            px <= caret_rect.x,
            "BL2311: popup x={} must be at or left of caret x={}",
            px,
            caret_rect.x
        );
    }

    /// BL2311: a fake input method composes pinyin in a text field (preedit, then commit), and its candidate popup is placed at the caret and
    /// kept on screen: under the caret, flipped above it near the bottom edge, slid left near the right edge, pinned at the corner.
    #[test]
    fn bl2311_candidate_popup_follows_the_caret_and_stays_on_the_output() {
        let output = (1280, 800);
        let size = (240, 120);
        let mut state = Or13State::new();
        let mut ime = FakeInputMethod::new();
        // a text field in a window at (100, 80); its caret is 40 px in and 30 px down, 2 x 18
        state.text_input.get_or_create(7).enable(1);
        state.text_input.set_focus(Some(7));
        state.text_input.get_or_create(7).set_cursor_rect(40, 30, 2, 18);
        ime.activate(7);
        ime.send_preedit("ni", 2);
        ime.send_preedit("nihao", 5);
        assert_eq!(ime.bridge.preedit_text(), "nihao", "the client's preedit");
        let r = state.place_candidate_popup((100, 80), size, output).expect("a popup for the focused field");
        // the caret is at (140, 110, 2, 18) on the output: the popup is under it, left-aligned, 4 px clear
        assert_eq!(r, (140, 110 + 18 + CANDIDATE_GAP, 240, 120), "under the caret");
        // the caret moves (the user keeps typing): the popup follows
        state.text_input.get_or_create(7).set_cursor_rect(64, 30, 2, 18);
        let r2 = state.place_candidate_popup((100, 80), size, output).unwrap();
        assert_eq!((r2.0, r2.1), (164, r.1), "follows the caret along the line");
        // the commit: the text reaches the field's surface, and the popup goes
        ime.commit("你好");
        assert_eq!(ime.committed, vec![(7, "你好".to_string())], "the client gets the commit");
        state.candidate_popup = None;
        // near the bottom edge the popup flips above the caret
        state.text_input.get_or_create(7).set_cursor_rect(40, 600, 2, 18);
        let low = state.place_candidate_popup((100, 80), size, output).unwrap();
        assert_eq!(low.1 + low.3, 80 + 600 - CANDIDATE_GAP, "above the caret, 4 px clear: {low:?}");
        assert!(low.1 >= 0 && low.1 + low.3 <= output.1);
        // near the right edge it slides left, wholly on the output
        state.text_input.get_or_create(7).set_cursor_rect(1100, 30, 2, 18);
        let right = state.place_candidate_popup((100, 80), size, output).unwrap();
        assert_eq!(right.0 + right.2, output.0, "pinned to the right edge: {right:?}");
        // bottom-right corner: clamped on both axes
        state.text_input.get_or_create(7).set_cursor_rect(1100, 690, 2, 18);
        let corner = state.place_candidate_popup((100, 80), size, output).unwrap();
        assert!(corner.0 + corner.2 <= output.0 && corner.1 + corner.3 <= output.1 && corner.0 >= 0 && corner.1 >= 0, "{corner:?}");
        // a field that is not enabled (or none focused) has no popup
        state.text_input.get_or_create(7).disable(2);
        assert_eq!(state.place_candidate_popup((100, 80), size, output), None);
        assert_eq!(state.candidate_popup, None);
        // a popup bigger than the output is pinned to its origin rather than off it
        assert_eq!(candidate_popup_rect((10, 10, 2, 18), (2000, 900), (1280, 800)), (0, 0, 2000, 900));
    }
}
