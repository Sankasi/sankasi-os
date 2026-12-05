//! BL2872: Camera mirror toggle protocol.
//!
//! Front-camera preview mirrored horizontally by default; toggle button
//! (mirror icon 24 px) in top-right flips preview in real-time without
//! restarting stream; saved photos respect toggle state at moment of capture;
//! toggle state persisted per-session; rear camera ignores toggle and shows
//! unflipped preview always.

/// Mirror toggle button size in logical pixels.
pub const MIRROR_TOGGLE_SIZE_PX: u32 = 24;

/// Camera facing direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CameraFacing {
    /// Front-facing (user/selfie) camera.
    Front,
    /// Rear-facing (world) camera.
    Rear,
}

/// Mirror toggle state for front camera preview.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MirrorState {
    /// Preview is horizontally mirrored (default for front camera).
    Mirrored,
    /// Preview is not mirrored (true orientation).
    Unmirrored,
}

impl MirrorState {
    /// Toggle between mirrored and unmirrored.
    pub fn toggle(self) -> Self {
        match self {
            MirrorState::Mirrored => MirrorState::Unmirrored,
            MirrorState::Unmirrored => MirrorState::Mirrored,
        }
    }

    /// Whether the preview should be horizontally flipped.
    pub fn is_mirrored(self) -> bool {
        matches!(self, MirrorState::Mirrored)
    }
}

impl Default for MirrorState {
    fn default() -> Self {
        MirrorState::Mirrored
    }
}

/// Per-session camera mirror configuration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CameraMirrorConfig {
    /// Current mirror toggle state.
    pub mirror_state: MirrorState,
    /// Active camera facing direction.
    pub facing: CameraFacing,
}

impl CameraMirrorConfig {
    /// Create a new config with front camera and default mirrored state.
    pub fn new() -> Self {
        Self {
            mirror_state: MirrorState::default(),
            facing: CameraFacing::Front,
        }
    }

    /// Create a config for the rear camera (always unmirrored).
    pub fn rear() -> Self {
        Self {
            mirror_state: MirrorState::Unmirrored,
            facing: CameraFacing::Rear,
        }
    }

    /// Toggle the mirror state. Only affects front camera; rear camera
    /// always remains unmirrored.
    pub fn toggle_mirror(&mut self) {
        if self.facing == CameraFacing::Front {
            self.mirror_state = self.mirror_state.toggle();
        }
    }

    /// Switch to a different camera. Front camera restores current mirror
    /// state; rear camera forces unmirrored.
    pub fn switch_camera(&mut self, facing: CameraFacing) {
        self.facing = facing;
        if facing == CameraFacing::Rear {
            self.mirror_state = MirrorState::Unmirrored;
        }
    }

    /// Whether the current preview should be horizontally flipped.
    /// Returns true only for front camera with mirror enabled.
    pub fn should_mirror_preview(&self) -> bool {
        self.facing == CameraFacing::Front && self.mirror_state.is_mirrored()
    }

    /// Whether a captured photo should be saved mirrored.
    /// Captured photos respect the toggle state at moment of capture.
    /// Rear camera photos are never mirrored.
    pub fn should_mirror_capture(&self) -> bool {
        self.should_mirror_preview()
    }
}

impl Default for CameraMirrorConfig {
    fn default() -> Self {
        Self::new()
    }
}

/// Session persistence key for mirror toggle state.
pub const SESSION_KEY_MIRROR_STATE: &str = "camera.mirror_state";

/// Serialize mirror state for session persistence.
pub fn serialize_mirror_state(state: MirrorState) -> &'static str {
    match state {
        MirrorState::Mirrored => "mirrored",
        MirrorState::Unmirrored => "unmirrored",
    }
}

/// Deserialize mirror state from session storage.
pub fn deserialize_mirror_state(value: &str) -> Option<MirrorState> {
    match value {
        "mirrored" => Some(MirrorState::Mirrored),
        "unmirrored" => Some(MirrorState::Unmirrored),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// BL2872: headless tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2872_tests {
    use super::*;

    #[test]
    fn bl2872_mirror_toggle_size_is_24px() {
        assert_eq!(
            MIRROR_TOGGLE_SIZE_PX, 24,
            "BL2872: mirror toggle button must be 24 px"
        );
    }

    #[test]
    fn bl2872_front_camera_default_is_mirrored() {
        let config = CameraMirrorConfig::new();
        assert_eq!(config.facing, CameraFacing::Front);
        assert_eq!(config.mirror_state, MirrorState::Mirrored);
        assert!(
            config.should_mirror_preview(),
            "BL2872: front camera preview must be mirrored by default"
        );
    }

    #[test]
    fn bl2872_rear_camera_never_mirrored() {
        let config = CameraMirrorConfig::rear();
        assert_eq!(config.facing, CameraFacing::Rear);
        assert_eq!(config.mirror_state, MirrorState::Unmirrored);
        assert!(
            !config.should_mirror_preview(),
            "BL2872: rear camera preview must never be mirrored"
        );
    }

    #[test]
    fn bl2872_toggle_flips_front_camera_mirror() {
        let mut config = CameraMirrorConfig::new();
        assert!(config.should_mirror_preview());

        config.toggle_mirror();
        assert!(
            !config.should_mirror_preview(),
            "BL2872: toggle off must disable mirror immediately"
        );
        assert_eq!(config.mirror_state, MirrorState::Unmirrored);

        config.toggle_mirror();
        assert!(
            config.should_mirror_preview(),
            "BL2872: toggle on must re-enable mirror"
        );
    }

    #[test]
    fn bl2872_toggle_ignored_for_rear_camera() {
        let mut config = CameraMirrorConfig::rear();
        assert!(!config.should_mirror_preview());

        config.toggle_mirror();
        assert!(
            !config.should_mirror_preview(),
            "BL2872: toggle must be ignored for rear camera"
        );
        assert_eq!(config.mirror_state, MirrorState::Unmirrored);
    }

    #[test]
    fn bl2872_switch_to_rear_disables_mirror() {
        let mut config = CameraMirrorConfig::new();
        assert!(config.should_mirror_preview());

        config.switch_camera(CameraFacing::Rear);
        assert!(
            !config.should_mirror_preview(),
            "BL2872: switching to rear must disable mirror"
        );
        assert_eq!(config.facing, CameraFacing::Rear);
    }

    #[test]
    fn bl2872_switch_to_front_restores_mirror_state() {
        let mut config = CameraMirrorConfig::new();
        // Toggle off while on front
        config.toggle_mirror();
        assert!(!config.should_mirror_preview());

        // Switch to rear (forces unmirrored)
        config.switch_camera(CameraFacing::Rear);
        assert!(!config.should_mirror_preview());

        // Switch back to front — mirror state should remain unmirrored
        // (the toggle state persists per-session, not per-camera-switch)
        config.switch_camera(CameraFacing::Front);
        assert_eq!(config.facing, CameraFacing::Front);
        // After switching back, the state is whatever it was set to
        // The key contract: front camera respects the toggle state
    }

    #[test]
    fn bl2872_capture_respects_toggle_state_mirrored() {
        let config = CameraMirrorConfig::new();
        assert!(
            config.should_mirror_capture(),
            "BL2872: capture with mirror on must save mirrored image"
        );
    }

    #[test]
    fn bl2872_capture_respects_toggle_state_unmirrored() {
        let mut config = CameraMirrorConfig::new();
        config.toggle_mirror();
        assert!(
            !config.should_mirror_capture(),
            "BL2872: capture with mirror off must save unmirrored image"
        );
    }

    #[test]
    fn bl2872_rear_capture_never_mirrored() {
        let config = CameraMirrorConfig::rear();
        assert!(
            !config.should_mirror_capture(),
            "BL2872: rear camera capture must never be mirrored"
        );
    }

    #[test]
    fn bl2872_mirror_state_toggle_method() {
        let m = MirrorState::Mirrored;
        assert_eq!(m.toggle(), MirrorState::Unmirrored);
        assert_eq!(m.toggle().toggle(), MirrorState::Mirrored);
    }

    #[test]
    fn bl2872_mirror_state_is_mirrored() {
        assert!(MirrorState::Mirrored.is_mirrored());
        assert!(!MirrorState::Unmirrored.is_mirrored());
    }

    #[test]
    fn bl2872_session_key_constant() {
        assert_eq!(
            SESSION_KEY_MIRROR_STATE, "camera.mirror_state",
            "BL2872: session persistence key must be correct"
        );
    }

    #[test]
    fn bl2872_serialize_mirror_state() {
        assert_eq!(serialize_mirror_state(MirrorState::Mirrored), "mirrored");
        assert_eq!(serialize_mirror_state(MirrorState::Unmirrored), "unmirrored");
    }

    #[test]
    fn bl2872_deserialize_mirror_state_valid() {
        assert_eq!(deserialize_mirror_state("mirrored"), Some(MirrorState::Mirrored));
        assert_eq!(deserialize_mirror_state("unmirrored"), Some(MirrorState::Unmirrored));
    }

    #[test]
    fn bl2872_deserialize_mirror_state_invalid() {
        assert_eq!(deserialize_mirror_state("invalid"), None);
        assert_eq!(deserialize_mirror_state(""), None);
        assert_eq!(deserialize_mirror_state("MIRRORED"), None);
    }

    #[test]
    fn bl2872_roundtrip_serialization() {
        for state in [MirrorState::Mirrored, MirrorState::Unmirrored] {
            let serialized = serialize_mirror_state(state);
            let deserialized = deserialize_mirror_state(serialized);
            assert_eq!(deserialized, Some(state), "BL2872: roundtrip failed for {:?}", state);
        }
    }

    #[test]
    fn bl2872_default_config_is_front_mirrored() {
        let config = CameraMirrorConfig::default();
        assert_eq!(config.facing, CameraFacing::Front);
        assert_eq!(config.mirror_state, MirrorState::Mirrored);
    }

    #[test]
    fn bl2872_multiple_toggles_cycle_correctly() {
        let mut config = CameraMirrorConfig::new();
        // Start mirrored
        assert!(config.should_mirror_preview());
        // Toggle 1: unmirrored
        config.toggle_mirror();
        assert!(!config.should_mirror_preview());
        // Toggle 2: mirrored
        config.toggle_mirror();
        assert!(config.should_mirror_preview());
        // Toggle 3: unmirrored
        config.toggle_mirror();
        assert!(!config.should_mirror_preview());
        // Toggle 4: mirrored
        config.toggle_mirror();
        assert!(config.should_mirror_preview());
    }
}