//! BL86: xdg-desktop-portal ScreenCast service state machine.
//!
//! Models the org.freedesktop.portal.ScreenCast session lifecycle that the
//! compositor backend implements over D-Bus + PipeWire. The actual D-Bus
//! interface wiring is done in the compositor's main loop; this module
//! provides the consent-gated session state machine and PipeWire node ID
//! assignment logic, fully testable without a live bus connection.
//!
//! Protocol flow modelled here:
//! 1. CreateSession → returns a session handle
//! 2. SelectSources (output/window selection bitmask)
//! 3. Start (triggers consent check; if granted, assigns a PipeWire node ID)
//! 4. Client connects to PipeWire using the assigned node ID to receive frames
//!
//! Security: untrusted clients receive empty responses; only platform-trusted
//! clients get real stream nodes. Consent is checked via the consent surface.

use std::collections::HashMap;

/// A ScreenCast session managed by the portal.
#[derive(Debug, Clone)]
pub struct ScreenCastSession {
    /// Unique session token.
    pub token: String,
    /// Whether sources have been selected for this session.
    pub sources_selected: bool,
    /// Whether the session has been started (consent prompted).
    pub started: bool,
    /// Whether consent was granted for this session.
    pub consent_granted: bool,
    /// PipeWire stream node ID assigned to this session (if consent granted).
    pub pipewire_node_id: Option<u32>,
    /// Available source types: Monitor (1), Window (2), Virtual (4).
    pub available_source_types: u32,
    /// Selected source type bitmask.
    pub selected_source_types: u32,
}

impl ScreenCastSession {
    /// Create a new session with the given token.
    pub fn new(token: String) -> Self {
        Self {
            token,
            sources_selected: false,
            started: false,
            consent_granted: false,
            pipewire_node_id: None,
            available_source_types: 7, // Monitor | Window | Virtual
            selected_source_types: 0,
        }
    }
}

/// State for the ScreenCast portal service.
#[derive(Debug, Default)]
pub struct ScreenCastPortalState {
    /// Active sessions keyed by session object path.
    pub sessions: HashMap<String, ScreenCastSession>,
    /// Next PipeWire node ID to assign.
    pub next_node_id: u32,
}

impl ScreenCastPortalState {
    /// Create a new portal state.
    pub fn new() -> Self {
        Self::default()
    }

    /// Create a new ScreenCast session and return its object path.
    pub fn create_session(&mut self) -> String {
        let token = format!("session_{}", self.sessions.len());
        let session = ScreenCastSession::new(token.clone());
        let object_path = format!("/org/freedesktop/portal/desktop/session/{}", token);
        self.sessions.insert(object_path.clone(), session);
        object_path
    }

    /// Select sources for a session.
    pub fn select_sources(&mut self, session_path: &str, source_types: u32) -> Result<(), String> {
        let session = self.sessions.get_mut(session_path)
            .ok_or_else(|| format!("Session {} not found", session_path))?;
        session.selected_source_types = source_types;
        session.sources_selected = true;
        Ok(())
    }

    /// Start a session (triggers consent check).
    /// Returns the assigned PipeWire node ID if consent was granted, or None if denied.
    pub fn start_session(&mut self, session_path: &str, consent_granted: bool) -> Result<Option<u32>, String> {
        let session = self.sessions.get_mut(session_path)
            .ok_or_else(|| format!("Session {} not found", session_path))?;
        session.started = true;
        session.consent_granted = consent_granted;
        if consent_granted {
            self.next_node_id += 1;
            session.pipewire_node_id = Some(self.next_node_id);
            Ok(Some(self.next_node_id))
        } else {
            Ok(None)
        }
    }

    /// Get the PipeWire node ID for a session, if consent was granted.
    pub fn get_pipewire_node(&self, session_path: &str) -> Option<u32> {
        self.sessions.get(session_path)
            .and_then(|s| s.pipewire_node_id)
    }

    /// Remove a session when the client closes it.
    pub fn remove_session(&mut self, session_path: &str) {
        self.sessions.remove(session_path);
    }

    /// Check whether a session exists.
    pub fn has_session(&self, session_path: &str) -> bool {
        self.sessions.contains_key(session_path)
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    /// BL86: new portal state starts with no sessions.
    #[test]
    fn bl86_new_portal_state_is_empty() {
        let state = ScreenCastPortalState::new();
        assert!(state.sessions.is_empty());
        assert_eq!(state.next_node_id, 0);
    }

    /// BL86: create_session returns a valid object path.
    #[test]
    fn bl86_create_session_returns_path() {
        let mut state = ScreenCastPortalState::new();
        let path = state.create_session();
        assert!(path.starts_with("/org/freedesktop/portal/desktop/session/"));
        assert_eq!(state.sessions.len(), 1);
    }

    /// BL86: select_sources updates session state.
    #[test]
    fn bl86_select_sources_updates_session() {
        let mut state = ScreenCastPortalState::new();
        let path = state.create_session();
        state.select_sources(&path, 3).unwrap(); // Monitor | Window
        let session = state.sessions.get(&path).unwrap();
        assert!(session.sources_selected);
        assert_eq!(session.selected_source_types, 3);
    }

    /// BL86: start_session with consent grants a PipeWire node ID.
    #[test]
    fn bl86_start_with_consent_grants_node() {
        let mut state = ScreenCastPortalState::new();
        let path = state.create_session();
        let result = state.start_session(&path, true).unwrap();
        assert!(result.is_some());
        let node_id = result.unwrap();
        assert_eq!(node_id, 1);
        assert_eq!(state.get_pipewire_node(&path), Some(1));
    }

    /// BL86: start_session without consent returns None.
    #[test]
    fn bl86_start_without_consent_returns_none() {
        let mut state = ScreenCastPortalState::new();
        let path = state.create_session();
        let result = state.start_session(&path, false).unwrap();
        assert!(result.is_none());
        assert_eq!(state.get_pipewire_node(&path), None);
    }

    /// BL86: multiple sessions get incrementing node IDs.
    #[test]
    fn bl86_multiple_sessions_incrementing_nodes() {
        let mut state = ScreenCastPortalState::new();
        let path1 = state.create_session();
        let path2 = state.create_session();
        let node1 = state.start_session(&path1, true).unwrap().unwrap();
        let node2 = state.start_session(&path2, true).unwrap().unwrap();
        assert_eq!(node1, 1);
        assert_eq!(node2, 2);
    }

    /// BL86: select_sources rejects unknown session.
    #[test]
    fn bl86_select_sources_rejects_unknown_session() {
        let mut state = ScreenCastPortalState::new();
        let result = state.select_sources("/nonexistent", 1);
        assert!(result.is_err());
    }

    /// BL86: start_session rejects unknown session.
    #[test]
    fn bl86_start_session_rejects_unknown_session() {
        let mut state = ScreenCastPortalState::new();
        let result = state.start_session("/nonexistent", true);
        assert!(result.is_err());
    }

    /// BL86: available_source_types returns correct bitmask.
    #[test]
    fn bl86_available_source_types_bitmask() {
        let mut state = ScreenCastPortalState::new();
        let _path = state.create_session();
        // Default should be 7 (Monitor=1 | Window=2 | Virtual=4).
        let types = state.sessions.values().next().unwrap().available_source_types;
        assert_eq!(types, 7);
    }

    /// BL86: ScreenCastSession defaults are correct.
    #[test]
    fn bl86_session_defaults() {
        let session = ScreenCastSession::new("test".into());
        assert!(!session.sources_selected);
        assert!(!session.started);
        assert!(!session.consent_granted);
        assert!(session.pipewire_node_id.is_none());
        assert_eq!(session.available_source_types, 7);
        assert_eq!(session.selected_source_types, 0);
    }

    /// BL86: remove_session deletes the session.
    #[test]
    fn bl86_remove_session() {
        let mut state = ScreenCastPortalState::new();
        let path = state.create_session();
        assert!(state.has_session(&path));
        state.remove_session(&path);
        assert!(!state.has_session(&path));
        assert!(state.sessions.is_empty());
    }

    /// BL86: get_pipewire_node returns None for nonexistent session.
    #[test]
    fn bl86_get_pipewire_node_nonexistent() {
        let state = ScreenCastPortalState::new();
        assert_eq!(state.get_pipewire_node("/nonexistent"), None);
    }

    /// BL86: consent-denied session still records started=true.
    #[test]
    fn bl86_denied_session_records_started() {
        let mut state = ScreenCastPortalState::new();
        let path = state.create_session();
        state.start_session(&path, false).unwrap();
        let session = state.sessions.get(&path).unwrap();
        assert!(session.started);
        assert!(!session.consent_granted);
        assert!(session.pipewire_node_id.is_none());
    }
}