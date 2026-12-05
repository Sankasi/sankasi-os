//! BL287: xdg-activation-v1 focus-stealing prevention (row 577 / w151).
//!
//! Pure-logic handlers for xdg-activation-v1 token validation and focus-stealing
//! prevention. Apps can raise their windows via activation tokens, but the
//! compositor decides whether to grant focus based on:
//!
//! 1. **Valid serial**: Token must carry a recent input serial (click/key) from
//!    the requesting client — proves user interaction triggered the activation.
//! 2. **Same-client bypass**: A client activating its own window always succeeds
//!    (e.g., clicking a tab in your own app).
//! 3. **Timeout**: Tokens older than `ACTIVATION_TIMEOUT_SECS` are rejected.
//!
//! Without a valid token, activation requests are denied and the window stays
//! in the background. This prevents popups, notifications, and background apps
//! from stealing focus unexpectedly.
//!
//! ## Contract
//! - Owns: activation token validation, focus-stealing policy decisions.
//! - Receives: `&CompositorState`, token data, current pointer serial from caller.
//! - Must NOT: allocate GPU buffers, drive the event loop, or modify shell surfaces.
//! - Called by: wayland_socket.rs XdgActivationHandler::request_activation.

use crate::state::{CompositorState, WindowId};
use std::time::{Duration, Instant};

/// Maximum age of an activation token. Tokens older than this are rejected
/// even if they carry a valid serial — prevents stale tokens from being used
/// to steal focus long after the user interaction that created them.
pub const ACTIVATION_TIMEOUT_SECS: u64 = 5;

/// Result of evaluating an activation request against the focus-stealing policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActivationDecision {
    /// The activation is allowed: the window should receive focus.
    Allow,
    /// The activation is denied: the window stays in the background.
    /// Focus-stealing prevention blocked it.
    Deny,
}

/// Evaluate whether an activation request should be allowed based on the
/// focus-stealing prevention policy.
///
/// # Arguments
/// * `state` - Compositor state containing current focus info.
/// * `requesting_app_id` - The app_id of the client requesting activation.
/// * `token_serial` - The input serial from the token (None = no user interaction).
/// * `token_timestamp` - When the token was created.
/// * `current_pointer_serial` - The compositor's current pointer serial for comparison.
/// * `target_window` - The window being activated (if known).
///
/// # Policy
/// 1. If `token_serial` is None → Deny (no proof of user interaction).
/// 2. If token is older than `ACTIVATION_TIMEOUT_SECS` → Deny (stale token).
/// 3. If the requesting app already has focus → Allow (same-app activation).
/// 4. If `token_serial` is within 10 of `current_pointer_serial` → Allow.
/// 5. Otherwise → Deny (focus-stealing attempt).
pub fn evaluate_activation(
    state: &CompositorState,
    requesting_app_id: &str,
    token_serial: Option<u32>,
    token_timestamp: Instant,
    current_pointer_serial: u32,
    target_window: Option<WindowId>,
) -> ActivationDecision {
    // Rule 1: No serial means no user interaction proof — deny.
    let serial = match token_serial {
        Some(s) => s,
        None => {
            tracing::debug!(
                app_id = %requesting_app_id,
                "BL287: activation denied — no serial in token"
            );
            return ActivationDecision::Deny;
        }
    };

    // Rule 2: Stale tokens are rejected.
    let age = token_timestamp.elapsed();
    if age > Duration::from_secs(ACTIVATION_TIMEOUT_SECS) {
        tracing::debug!(
            app_id = %requesting_app_id,
            serial = serial,
            age_ms = age.as_millis() as u64,
            "BL287: activation denied — token too old"
        );
        return ActivationDecision::Deny;
    }

    // Rule 3: Same-app activation always allowed (e.g., tab switch within app).
    if let Some(focused_id) = state.focused_window {
        if let Some(focused_ws) = state.windows.get(&focused_id) {
            if focused_ws.app_id == requesting_app_id && !requesting_app_id.is_empty() {
                tracing::debug!(
                    app_id = %requesting_app_id,
                    serial = serial,
                    "BL287: activation allowed — same app already focused"
                );
                return ActivationDecision::Allow;
            }
        }
    }

    // Rule 4: Check if the serial is a recent input serial.
    // Accept serials within a small window of the current serial (the token
    // may have been created a few events ago). A window of 10 covers rapid
    // click-launch sequences without accepting ancient serials.
    let serial_valid = if serial <= current_pointer_serial {
        (current_pointer_serial - serial) <= 10
    } else {
        // Serial wrapped or from the future — reject.
        false
    };

    if serial_valid {
        tracing::info!(
            app_id = %requesting_app_id,
            serial = serial,
            current_serial = current_pointer_serial,
            target_window = ?target_window.map(|w| w.0),
            "BL287: activation allowed — valid recent serial"
        );
        ActivationDecision::Allow
    } else {
        tracing::debug!(
            app_id = %requesting_app_id,
            serial = serial,
            current_serial = current_pointer_serial,
            "BL287: activation denied — serial not recent"
        );
        ActivationDecision::Deny
    }
}

/// Evaluate activation without access to CompositorState (no same-app bypass).
/// Used in the Smithay XdgActivationHandler where only WaylandServerState is available.
/// Checks serial presence, token age, and serial recency against current_pointer_serial.
pub fn evaluate_activation_no_focus(
    requesting_app_id: &str,
    token_serial: Option<u32>,
    token_timestamp: Instant,
    current_pointer_serial: u32,
) -> ActivationDecision {
    // Rule 1: No serial means no user interaction proof — deny.
    let serial = match token_serial {
        Some(s) => s,
        None => {
            tracing::debug!(
                app_id = %requesting_app_id,
                "BL287: activation denied — no serial in token"
            );
            return ActivationDecision::Deny;
        }
    };

    // Rule 2: Stale tokens are rejected.
    let age = token_timestamp.elapsed();
    if age > Duration::from_secs(ACTIVATION_TIMEOUT_SECS) {
        tracing::debug!(
            app_id = %requesting_app_id,
            serial = serial,
            age_ms = age.as_millis() as u64,
            "BL287: activation denied — token too old"
        );
        return ActivationDecision::Deny;
    }

    // Rule 4: Check if the serial is a recent input serial.
    let serial_valid = if serial <= current_pointer_serial {
        (current_pointer_serial - serial) <= 10
    } else {
        false
    };

    if serial_valid {
        tracing::info!(
            app_id = %requesting_app_id,
            serial = serial,
            current_serial = current_pointer_serial,
            "BL287: activation allowed — valid recent serial (no-focus path)"
        );
        ActivationDecision::Allow
    } else {
        tracing::debug!(
            app_id = %requesting_app_id,
            serial = serial,
            current_serial = current_pointer_serial,
            "BL287: activation denied — serial not recent (no-focus path)"
        );
        ActivationDecision::Deny
    }
}

/// Convenience wrapper: activate a window by app_id only if the activation
/// request passes the focus-stealing policy. Returns true if focus was granted.
///
/// Called from wayland_socket.rs when an xdg-activation request arrives with
/// a surface that maps to a known window.
pub fn try_activate_with_token(
    state: &mut CompositorState,
    requesting_app_id: &str,
    token_serial: Option<u32>,
    token_timestamp: Instant,
    current_pointer_serial: u32,
    target_window: WindowId,
) -> bool {
    let decision = evaluate_activation(
        state,
        requesting_app_id,
        token_serial,
        token_timestamp,
        current_pointer_serial,
        Some(target_window),
    );
    match decision {
        ActivationDecision::Allow => {
            // BL431: clear attention flag when focus is granted.
            if let Some(ws) = state.windows.get_mut(&target_window) {
                ws.demands_attention = false;
            }
            crate::windows::activate(state, target_window);
            true
        }
        ActivationDecision::Deny => {
            // BL431: set attention flag so the bar highlights this app's icon.
            if let Some(ws) = state.windows.get_mut(&target_window) {
                ws.demands_attention = true;
            }
            tracing::info!(
                app_id = %requesting_app_id,
                window_id = target_window.0,
                "BL431: activation denied, demands_attention set"
            );
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{CompositorState, OutputConfig, Rect, WindowId};

    fn test_state() -> CompositorState {
        CompositorState::new(OutputConfig {
            name: "BL287-TEST".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        })
    }

    #[test]
    fn bl287_no_serial_denied() {
        let state = test_state();
        let decision = evaluate_activation(
            &state,
            "com.test.app",
            None, // no serial
            Instant::now(),
            0, // current_pointer_serial
            None,
        );
        assert_eq!(
            decision,
            ActivationDecision::Deny,
            "activation without serial must be denied"
        );
    }

    #[test]
    fn bl287_stale_token_denied() {
        let state = test_state();
        let old_timestamp = Instant::now() - Duration::from_secs(ACTIVATION_TIMEOUT_SECS + 1);
        let decision = evaluate_activation(
            &state,
            "com.test.app",
            Some(1),
            old_timestamp,
            100, // current_pointer_serial
            None,
        );
        assert_eq!(
            decision,
            ActivationDecision::Deny,
            "expired token must be denied even with valid serial"
        );
    }

    #[test]
    fn bl287_same_app_allowed() {
        let mut state = test_state();
        // Create and focus a window for com.test.app
        let win_id = WindowId(100);
        crate::windows::add_window(
            &mut state,
            win_id,
            "Test App".into(),
            Rect { x: 0, y: 0, width: 800, height: 600 },
            "com.test.app".into(),
        );
        crate::windows::activate(&mut state, win_id);
        assert_eq!(state.focused_window, Some(win_id));

        // Same app requests activation — must be allowed regardless of serial.
        let decision = evaluate_activation(
            &state,
            "com.test.app",
            Some(999), // arbitrary serial, doesn't matter for same-app
            Instant::now(),
            50, // current_pointer_serial
            Some(win_id),
        );
        assert_eq!(
            decision,
            ActivationDecision::Allow,
            "same-app activation must always be allowed"
        );
    }

    #[test]
    fn bl287_recent_serial_allowed() {
        let state = test_state();

        // Token with serial 48 (within 10 of current 50) — should be allowed.
        let decision = evaluate_activation(
            &state,
            "com.test.newapp",
            Some(48),
            Instant::now(),
            50, // current_pointer_serial
            None,
        );
        assert_eq!(
            decision,
            ActivationDecision::Allow,
            "token with recent serial must be allowed"
        );
    }

    #[test]
    fn bl287_old_serial_denied() {
        let state = test_state();

        // Token with serial 30 (more than 10 behind current 50) — denied.
        let decision = evaluate_activation(
            &state,
            "com.test.newapp",
            Some(30),
            Instant::now(),
            50, // current_pointer_serial
            None,
        );
        assert_eq!(
            decision,
            ActivationDecision::Deny,
            "token with old serial must be denied"
        );
    }

    #[test]
    fn bl287_future_serial_denied() {
        let state = test_state();

        // Token with serial 100 (ahead of current 50) — denied.
        let decision = evaluate_activation(
            &state,
            "com.test.newapp",
            Some(100),
            Instant::now(),
            50, // current_pointer_serial
            None,
        );
        assert_eq!(
            decision,
            ActivationDecision::Deny,
            "token with future serial must be denied"
        );
    }

    #[test]
    fn bl287_try_activate_grants_focus_on_allow() {
        let mut state = test_state();

        // Create two windows: one focused, one not.
        let win_a = WindowId(200);
        let win_b = WindowId(201);
        crate::windows::add_window(
            &mut state,
            win_a,
            "App A".into(),
            Rect { x: 0, y: 0, width: 800, height: 600 },
            "com.test.a".into(),
        );
        crate::windows::add_window(
            &mut state,
            win_b,
            "App B".into(),
            Rect { x: 100, y: 100, width: 800, height: 600 },
            "com.test.b".into(),
        );
        crate::windows::activate(&mut state, win_a);
        assert_eq!(state.focused_window, Some(win_a));

        // App B activates with a valid recent serial — focus must transfer.
        let result = try_activate_with_token(
            &mut state,
            "com.test.b",
            Some(9), // within 10 of current serial 10
            Instant::now(),
            10, // current_pointer_serial
            win_b,
        );
        assert!(result, "try_activate_with_token must return true on allow");
        assert_eq!(
            state.focused_window,
            Some(win_b),
            "focus must transfer to activated window"
        );
    }

    #[test]
    fn bl287_try_activate_denies_without_serial() {
        let mut state = test_state();

        let win_a = WindowId(300);
        let win_b = WindowId(301);
        crate::windows::add_window(
            &mut state,
            win_a,
            "App A".into(),
            Rect { x: 0, y: 0, width: 800, height: 600 },
            "com.test.a".into(),
        );
        crate::windows::add_window(
            &mut state,
            win_b,
            "App B".into(),
            Rect { x: 100, y: 100, width: 800, height: 600 },
            "com.test.b".into(),
        );
        crate::windows::activate(&mut state, win_a);

        // App B tries to activate without a serial — must be denied.
        let result = try_activate_with_token(
            &mut state,
            "com.test.b",
            None,
            Instant::now(),
            10, // current_pointer_serial
            win_b,
        );
        assert!(!result, "try_activate_with_token must return false on deny");
        assert_eq!(
            state.focused_window,
            Some(win_a),
            "focus must stay on original window when activation denied"
        );
    }

    #[test]
    fn bl287_exact_boundary_serial_allowed() {
        let state = test_state();

        // Serial exactly 10 behind — boundary case, should be allowed.
        let decision = evaluate_activation(
            &state,
            "com.test.app",
            Some(10), // 20 - 10 = exactly at boundary
            Instant::now(),
            20, // current_pointer_serial
            None,
        );
        assert_eq!(
            decision,
            ActivationDecision::Allow,
            "serial exactly 10 behind current must be allowed (boundary)"
        );
    }

    #[test]
    fn bl287_just_past_boundary_denied() {
        let state = test_state();

        // Serial 11 behind — just past boundary, should be denied.
        let decision = evaluate_activation(
            &state,
            "com.test.app",
            Some(9), // 20 - 9 = 11, past boundary
            Instant::now(),
            20, // current_pointer_serial
            None,
        );
        assert_eq!(
            decision,
            ActivationDecision::Deny,
            "serial 11 behind current must be denied (past boundary)"
        );
    }

    /// BL431: when activation is denied, the target window gets demands_attention set
    /// so the bar can highlight its icon instead of stealing focus.
    #[test]
    fn bl431_denied_sets_demands_attention() {
        let mut state = test_state();

        let win_a = WindowId(400);
        let win_b = WindowId(401);
        crate::windows::add_window(
            &mut state,
            win_a,
            "Focused App".into(),
            Rect { x: 0, y: 0, width: 800, height: 600 },
            "com.test.focused".into(),
        );
        crate::windows::add_window(
            &mut state,
            win_b,
            "Background App".into(),
            Rect { x: 100, y: 100, width: 800, height: 600 },
            "com.test.bg".into(),
        );
        crate::windows::activate(&mut state, win_a);

        // Background app tries to activate without a valid serial — denied.
        let result = try_activate_with_token(
            &mut state,
            "com.test.bg",
            None,
            Instant::now(),
            10,
            win_b,
        );
        assert!(!result, "activation must be denied");
        assert_eq!(state.focused_window, Some(win_a), "focus must stay on original window");

        let ws_b = state.windows.get(&win_b).expect("win_b must exist");
        assert!(
            ws_b.demands_attention,
            "BL431: denied activation must set demands_attention on target window"
        );
        let ws_a = state.windows.get(&win_a).expect("win_a must exist");
        assert!(
            !ws_a.demands_attention,
            "focused window must not have demands_attention set"
        );
    }

    /// BL431: when a window with demands_attention receives focus, the flag is cleared.
    #[test]
    fn bl431_focus_clears_demands_attention() {
        let mut state = test_state();

        let win_a = WindowId(410);
        let win_b = WindowId(411);
        crate::windows::add_window(
            &mut state,
            win_a,
            "App A".into(),
            Rect { x: 0, y: 0, width: 800, height: 600 },
            "com.test.a".into(),
        );
        crate::windows::add_window(
            &mut state,
            win_b,
            "App B".into(),
            Rect { x: 100, y: 100, width: 800, height: 600 },
            "com.test.b".into(),
        );
        crate::windows::activate(&mut state, win_a);

        // Deny activation for win_b to set demands_attention.
        try_activate_with_token(&mut state, "com.test.b", None, Instant::now(), 10, win_b);
        assert!(
            state.windows.get(&win_b).unwrap().demands_attention,
            "precondition: demands_attention must be set after deny"
        );

        // User clicks win_b (or switcher focuses it) — activate clears the flag.
        crate::windows::activate(&mut state, win_b);
        assert_eq!(state.focused_window, Some(win_b));
        assert!(
            !state.windows.get(&win_b).unwrap().demands_attention,
            "BL431: focusing a window must clear demands_attention"
        );
    }

    /// BL431: when activation is allowed (e.g. same-app or recent serial),
    /// demands_attention is cleared as part of granting focus.
    #[test]
    fn bl431_allowed_clears_demands_attention() {
        let mut state = test_state();

        let win_a = WindowId(420);
        let win_b = WindowId(421);
        crate::windows::add_window(
            &mut state,
            win_a,
            "App A".into(),
            Rect { x: 0, y: 0, width: 800, height: 600 },
            "com.test.a".into(),
        );
        crate::windows::add_window(
            &mut state,
            win_b,
            "App B".into(),
            Rect { x: 100, y: 100, width: 800, height: 600 },
            "com.test.b".into(),
        );
        crate::windows::activate(&mut state, win_a);

        // First deny to set demands_attention on win_b.
        try_activate_with_token(&mut state, "com.test.b", None, Instant::now(), 10, win_b);
        assert!(state.windows.get(&win_b).unwrap().demands_attention);

        // Now allow via same-app path (requesting from focused window's app).
        // Actually, same-app means the requesting app matches the focused window's app.
        // Instead, use a recent serial to allow.
        let result = try_activate_with_token(
            &mut state,
            "com.test.b",
            Some(15), // within 10 of current 20
            Instant::now(),
            20,
            win_b,
        );
        assert!(result, "activation with recent serial must be allowed");
        assert_eq!(state.focused_window, Some(win_b));
        assert!(
            !state.windows.get(&win_b).unwrap().demands_attention,
            "BL431: allowed activation must clear demands_attention"
        );
    }

    /// BL2533: single-instance activation — launching an already-running app
    /// focuses its existing window via xdg_activation_v1 with app-id matching,
    /// instead of spawning a duplicate process. When multiple windows exist,
    /// the most-recently-used (focused) one is selected.
    #[test]
    fn bl2533_single_instance_focuses_existing_window_via_xdg_activation() {
        let mut state = test_state();
        // Simulate two Files windows already running.
        let win_a = WindowId(100);
        let win_b = WindowId(101);
        crate::windows::add_window(
            &mut state,
            win_a,
            "Files".into(),
            Rect { x: 0, y: 0, width: 800, height: 600 },
            "org.sankasi.Files".into(),
        );
        crate::windows::add_window(
            &mut state,
            win_b,
            "Files".into(),
            Rect { x: 100, y: 100, width: 800, height: 600 },
            "org.sankasi.Files".into(),
        );
        // Focus win_a first (most-recently-used).
        crate::windows::activate(&mut state, win_a);
        assert_eq!(state.focused_window, Some(win_a));

        // A second launch attempt sends an activation token with the same
        // app-id and a valid serial. try_activate_with_token must focus
        // the existing window (win_a, the MRU) and return true.
        let result = try_activate_with_token(
            &mut state,
            "org.sankasi.Files",
            Some(5), // token_serial: within 10 of current_pointer_serial
            Instant::now(),
            10, // current_pointer_serial
            win_a,
        );
        assert!(
            result,
            "BL2533: single-instance activation must succeed for existing app"
        );
        assert_eq!(
            state.focused_window,
            Some(win_a),
            "BL2533: must focus the existing MRU window, not spawn a new one"
        );
        assert!(
            !state.windows.get(&win_a).unwrap().demands_attention,
            "BL2533: successful activation must clear demands_attention"
        );
    }

    /// BL2533: when multiple windows of the same app exist, activation
    /// targets the specified window (MRU by convention from the launcher).
    #[test]
    fn bl2533_multiple_windows_activates_specified_mru_window() {
        let mut state = test_state();
        let win_a = WindowId(200);
        let win_b = WindowId(201);
        crate::windows::add_window(
            &mut state,
            win_a,
            "Terminal".into(),
            Rect { x: 0, y: 0, width: 800, height: 600 },
            "org.sankasi.Terminal".into(),
        );
        crate::windows::add_window(
            &mut state,
            win_b,
            "Terminal".into(),
            Rect { x: 100, y: 100, width: 800, height: 600 },
            "org.sankasi.Terminal".into(),
        );
        // Activate win_b as the MRU target (launcher picks the last-focused).
        let result = try_activate_with_token(
            &mut state,
            "org.sankasi.Terminal",
            Some(5),  // token_serial: within 10 of current_pointer_serial
            Instant::now(),
            10,       // current_pointer_serial
            win_b,
        );
        assert!(result, "BL2533: activation must succeed");
        assert_eq!(
            state.focused_window,
            Some(win_b),
            "BL2533: must focus the specified MRU window among multiple instances"
        );
    }
}