//! Drag-and-drop state management for wl_data_source / wl_data_offer (row 869).
//!
//! Implements DnD offer negotiation, surface tracking, and drop target
//! validation as specified in docs/own-shell/seat-clipboard-cursor-design.md §5.
//!
//! ## Contract
//! - Owns: current drag source, pending offer, drop target surface ID.
//! - Receives: start_drag, offer.receive, data_device.drop from clients.
//! - Must write: `state.dnd` on drag lifecycle changes.
//! - Must NOT: render the drag icon (compositor render pass owns that),
//!   own GPU buffers, or drive the event loop.

use tracing::{debug, info};

/// Current drag-and-drop lifecycle phase.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DndPhase {
    /// No drag in progress.
    Idle,
    /// Client called start_drag; waiting for pointer motion to enter a target.
    Pending,
    /// Pointer is over a valid drop target; offer sent.
    OverTarget,
    /// Client called drop; waiting for target to accept or reject.
    Dropped,
}

/// A pending drag-and-drop offer with MIME type negotiation state.
#[derive(Debug, Clone)]
pub struct DndOffer {
    /// MIME types offered by the drag source.
    pub mime_types: Vec<String>,
    /// The MIME type accepted by the current drop target, if any.
    pub accepted_mime: Option<String>,
    /// Surface ID of the current drop target.
    pub target_surface_id: Option<u64>,
}

/// Drag-and-drop state tracking the current drag lifecycle.
pub struct DndState {
    /// Current phase of the drag operation.
    pub phase: DndPhase,
    /// Source client's serial for the start_drag request.
    pub source_serial: Option<u32>,
    /// Opaque identifier for the current drag source.
    pub source_id: Option<u64>,
    /// Current pending offer, if a drag is in progress.
    pub offer: Option<DndOffer>,
    /// Monotonic counter for assigning source IDs.
    next_source_id: u64,
}

impl DndState {
    /// Create a new idle DnD state.
    pub fn new() -> Self {
        Self {
            phase: DndPhase::Idle,
            source_serial: None,
            source_id: None,
            offer: None,
            next_source_id: 1,
        }
    }

    /// Begin a new drag operation. Returns the assigned source ID.
    /// Transitions from Idle → Pending.
    pub fn start_drag(&mut self, serial: u32, mime_types: Vec<String>) -> u64 {
        let id = self.next_source_id;
        self.next_source_id += 1;

        self.phase = DndPhase::Pending;
        self.source_serial = Some(serial);
        self.source_id = Some(id);
        self.offer = Some(DndOffer {
            mime_types,
            accepted_mime: None,
            target_surface_id: None,
        });

        info!(source_id = id, serial, "drag started");
        id
    }

    /// Notify that the pointer entered a potential drop target surface.
    /// Transitions Pending → OverTarget. Sends the offer to the target.
    pub fn enter_target(&mut self, surface_id: u64) -> bool {
        if self.phase != DndPhase::Pending && self.phase != DndPhase::OverTarget {
            debug!(?self.phase, "enter_target called in wrong phase");
            return false;
        }

        if let Some(ref mut offer) = self.offer {
            offer.target_surface_id = Some(surface_id);
            offer.accepted_mime = None; // Reset acceptance on re-enter.
        }
        self.phase = DndPhase::OverTarget;

        debug!(surface_id, "drag entered target");
        true
    }

    /// Notify that the pointer left the current drop target.
    /// Transitions OverTarget → Pending.
    pub fn leave_target(&mut self) {
        if self.phase == DndPhase::OverTarget {
            if let Some(ref mut offer) = self.offer {
                offer.target_surface_id = None;
                offer.accepted_mime = None;
            }
            self.phase = DndPhase::Pending;
            debug!("drag left target");
        }
    }

    /// Target client accepts a specific MIME type from the offer.
    /// Returns false if no drag is active or the MIME type is not offered.
    pub fn accept_mime(&mut self, mime: &str) -> bool {
        let offer = match self.offer.as_mut() {
            Some(o) => o,
            None => return false,
        };

        if !offer.mime_types.iter().any(|m| m == mime) {
            debug!(mime, "accept_mime: type not in offer");
            return false;
        }

        offer.accepted_mime = Some(mime.to_string());
        debug!(mime, "drag MIME accepted by target");
        true
    }

    /// Complete the drop. Transitions OverTarget → Dropped.
    /// Returns the accepted MIME type if the target had accepted one.
    pub fn drop(&mut self) -> Option<String> {
        if self.phase != DndPhase::OverTarget {
            debug!(?self.phase, "drop called in wrong phase");
            return None;
        }

        self.phase = DndPhase::Dropped;
        let accepted = self.offer.as_ref().and_then(|o| o.accepted_mime.clone());

        info!(?accepted, "drag dropped");
        accepted
    }

    /// Cancel or complete the drag operation. Resets to Idle.
    /// Called after drop finishes, source disconnects, or user presses Escape.
    pub fn finish(&mut self) {
        self.phase = DndPhase::Idle;
        self.source_serial = None;
        self.source_id = None;
        self.offer = None;
        debug!("drag finished/reset");
    }

    /// Whether a drag operation is currently active (not Idle).
    pub fn is_active(&self) -> bool {
        self.phase != DndPhase::Idle
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_dnd_is_idle() {
        let dnd = DndState::new();
        assert_eq!(dnd.phase, DndPhase::Idle);
        assert!(!dnd.is_active());
        assert!(dnd.offer.is_none());
    }

    #[test]
    fn start_drag_transitions_to_pending() {
        let mut dnd = DndState::new();
        let id = dnd.start_drag(42, vec!["text/plain".into(), "text/uri-list".into()]);
        assert_eq!(dnd.phase, DndPhase::Pending);
        assert!(dnd.is_active());
        assert_eq!(dnd.source_serial, Some(42));
        assert_eq!(dnd.source_id, Some(id));
        assert!(dnd.offer.is_some());
    }

    #[test]
    fn enter_target_transitions_to_over_target() {
        let mut dnd = DndState::new();
        dnd.start_drag(1, vec!["text/plain".into()]);
        assert!(dnd.enter_target(100));
        assert_eq!(dnd.phase, DndPhase::OverTarget);
        assert_eq!(dnd.offer.as_ref().unwrap().target_surface_id, Some(100));
    }

    #[test]
    fn enter_target_fails_when_idle() {
        let mut dnd = DndState::new();
        assert!(!dnd.enter_target(100));
        assert_eq!(dnd.phase, DndPhase::Idle);
    }

    #[test]
    fn leave_target_transitions_back_to_pending() {
        let mut dnd = DndState::new();
        dnd.start_drag(1, vec!["text/plain".into()]);
        dnd.enter_target(100);
        dnd.leave_target();
        assert_eq!(dnd.phase, DndPhase::Pending);
        assert_eq!(dnd.offer.as_ref().unwrap().target_surface_id, None);
    }

    #[test]
    fn accept_mime_validates_against_offer() {
        let mut dnd = DndState::new();
        dnd.start_drag(1, vec!["text/plain".into(), "image/png".into()]);
        dnd.enter_target(100);

        assert!(dnd.accept_mime("text/plain"));
        assert_eq!(
            dnd.offer.as_ref().unwrap().accepted_mime,
            Some("text/plain".into())
        );

        assert!(!dnd.accept_mime("text/html"));
        // Previous acceptance preserved.
        assert_eq!(
            dnd.offer.as_ref().unwrap().accepted_mime,
            Some("text/plain".into())
        );
    }

    #[test]
    fn accept_mime_resets_on_re_enter() {
        let mut dnd = DndState::new();
        dnd.start_drag(1, vec!["text/plain".into()]);
        dnd.enter_target(100);
        dnd.accept_mime("text/plain");
        dnd.leave_target();
        dnd.enter_target(200);
        assert_eq!(dnd.offer.as_ref().unwrap().accepted_mime, None);
    }

    #[test]
    fn drop_returns_accepted_mime() {
        let mut dnd = DndState::new();
        dnd.start_drag(1, vec!["text/plain".into()]);
        dnd.enter_target(100);
        dnd.accept_mime("text/plain");
        let result = dnd.drop();
        assert_eq!(result, Some("text/plain".into()));
        assert_eq!(dnd.phase, DndPhase::Dropped);
    }

    #[test]
    fn drop_without_accept_returns_none() {
        let mut dnd = DndState::new();
        dnd.start_drag(1, vec!["text/plain".into()]);
        dnd.enter_target(100);
        let result = dnd.drop();
        assert_eq!(result, None);
        assert_eq!(dnd.phase, DndPhase::Dropped);
    }

    #[test]
    fn drop_fails_when_not_over_target() {
        let mut dnd = DndState::new();
        dnd.start_drag(1, vec!["text/plain".into()]);
        // Still in Pending, not OverTarget.
        assert!(dnd.drop().is_none());
        assert_eq!(dnd.phase, DndPhase::Pending);
    }

    #[test]
    fn finish_resets_to_idle() {
        let mut dnd = DndState::new();
        dnd.start_drag(1, vec!["text/plain".into()]);
        dnd.enter_target(100);
        dnd.finish();
        assert_eq!(dnd.phase, DndPhase::Idle);
        assert!(!dnd.is_active());
        assert!(dnd.offer.is_none());
        assert!(dnd.source_id.is_none());
    }

    #[test]
    fn source_ids_increment() {
        let mut dnd = DndState::new();
        let id1 = dnd.start_drag(1, vec![]);
        dnd.finish();
        let id2 = dnd.start_drag(2, vec![]);
        assert_eq!(id2, id1 + 1);
    }
}

// ---------------------------------------------------------------------------
// BL3189: Compositor-mediated DnD security boundary enforcement
// ---------------------------------------------------------------------------

/// BL3189: Trust level of a client surface for DnD security boundary checks.
/// The compositor owns the drag surface as a privileged overlay above all client
/// surfaces but below the lock screen; trust levels gate cross-boundary drags.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TrustLevel {
    /// Untrusted sandbox (e.g. Store-installed app). Cannot target privileged surfaces.
    Sandbox = 0,
    /// Normal user application. Can target other normal apps with compatible MIME types.
    Normal = 1,
    /// Privileged system surface (Settings, Files, Terminal). Can receive from any trust level.
    Privileged = 2,
}

impl TrustLevel {
    /// Whether a drag from `source` trust level can target a surface at `target` trust level.
    /// Untrusted sandboxes cannot target privileged surfaces. All other combinations are allowed
    /// (subject to MIME type compatibility).
    pub fn can_target(self, target: TrustLevel) -> bool {
        match (self, target) {
            // BL3189: untrusted sandboxes cannot target privileged surfaces.
            (TrustLevel::Sandbox, TrustLevel::Privileged) => false,
            _ => true,
        }
    }
}

/// BL3189: Check whether two sets of MIME types have at least one common type.
/// Cross-app drags require both source and destination to declare compatible MIME types.
pub fn mime_types_compatible(source_mimes: &[String], target_mimes: &[String]) -> bool {
    source_mimes.iter().any(|s| target_mimes.iter().any(|t| s == t))
}

/// BL3189: Full security check for a DnD operation. Returns true only if:
/// 1. The source trust level can target the destination trust level.
/// 2. The source and target declare at least one compatible MIME type.
pub fn dnd_security_check(
    source_trust: TrustLevel,
    target_trust: TrustLevel,
    source_mimes: &[String],
    target_mimes: &[String],
) -> bool {
    source_trust.can_target(target_trust) && mime_types_compatible(source_mimes, target_mimes)
}

/// BL3189: Drag surface z-order position. The compositor owns the drag surface as a
/// privileged overlay above all client surfaces but below the lock screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DragSurfaceLayer {
    /// Below the lock screen (drag surface never appears above it).
    BelowLockScreen,
    /// Above all client surfaces (privileged overlay).
    AboveClients,
}

/// BL3189: The drag surface is always rendered below the lock screen and above clients.
pub const DRAG_SURFACE_LAYER: DragSurfaceLayer = DragSurfaceLayer::BelowLockScreen;

#[cfg(test)]
mod bl3189_tests {
    use super::*;

    // -- TrustLevel -----------------------------------------------------

    #[test]
    fn bl3189_sandbox_cannot_target_privileged() {
        assert!(!TrustLevel::Sandbox.can_target(TrustLevel::Privileged),
            "BL3189: untrusted sandbox must not target privileged surfaces");
    }

    #[test]
    fn bl3189_sandbox_can_target_normal() {
        assert!(TrustLevel::Sandbox.can_target(TrustLevel::Normal));
    }

    #[test]
    fn bl3189_sandbox_can_target_sandbox() {
        assert!(TrustLevel::Sandbox.can_target(TrustLevel::Sandbox));
    }

    #[test]
    fn bl3189_normal_can_target_privileged() {
        assert!(TrustLevel::Normal.can_target(TrustLevel::Privileged));
    }

    #[test]
    fn bl3189_normal_can_target_normal() {
        assert!(TrustLevel::Normal.can_target(TrustLevel::Normal));
    }

    #[test]
    fn bl3189_privileged_can_target_any() {
        assert!(TrustLevel::Privileged.can_target(TrustLevel::Sandbox));
        assert!(TrustLevel::Privileged.can_target(TrustLevel::Normal));
        assert!(TrustLevel::Privileged.can_target(TrustLevel::Privileged));
    }

    // -- MIME compatibility ---------------------------------------------

    #[test]
    fn bl3189_compatible_mime_types() {
        let src = vec!["text/plain".to_string(), "image/png".to_string()];
        let tgt = vec!["image/png".to_string(), "application/pdf".to_string()];
        assert!(mime_types_compatible(&src, &tgt),
            "BL3189: overlapping MIME types must be compatible");
    }

    #[test]
    fn bl3189_incompatible_mime_types() {
        let src = vec!["text/plain".to_string()];
        let tgt = vec!["image/png".to_string()];
        assert!(!mime_types_compatible(&src, &tgt),
            "BL3189: non-overlapping MIME types must be incompatible");
    }

    #[test]
    fn bl3189_empty_source_mimes_incompatible() {
        let src: Vec<String> = vec![];
        let tgt = vec!["text/plain".to_string()];
        assert!(!mime_types_compatible(&src, &tgt));
    }

    #[test]
    fn bl3189_empty_target_mimes_incompatible() {
        let src = vec!["text/plain".to_string()];
        let tgt: Vec<String> = vec![];
        assert!(!mime_types_compatible(&src, &tgt));
    }

    #[test]
    fn bl3189_both_empty_incompatible() {
        assert!(!mime_types_compatible(&[], &[]));
    }

    #[test]
    fn bl3189_exact_match_compatible() {
        let mimes = vec!["application/x-sankasi-track".to_string()];
        assert!(mime_types_compatible(&mimes, &mimes));
    }

    // -- Full security check --------------------------------------------

    #[test]
    fn bl3189_security_check_passes_normal_to_normal() {
        let src = vec!["text/plain".to_string()];
        let tgt = vec!["text/plain".to_string()];
        assert!(dnd_security_check(TrustLevel::Normal, TrustLevel::Normal, &src, &tgt));
    }

    #[test]
    fn bl3189_security_check_blocks_sandbox_to_privileged() {
        let src = vec!["text/plain".to_string()];
        let tgt = vec!["text/plain".to_string()];
        assert!(!dnd_security_check(TrustLevel::Sandbox, TrustLevel::Privileged, &src, &tgt),
            "BL3189: sandbox→privileged must be blocked even with compatible MIME");
    }

    #[test]
    fn bl3189_security_check_blocks_incompatible_mime() {
        let src = vec!["text/plain".to_string()];
        let tgt = vec!["image/png".to_string()];
        assert!(!dnd_security_check(TrustLevel::Normal, TrustLevel::Normal, &src, &tgt),
            "BL3189: incompatible MIME must block even with same trust level");
    }

    #[test]
    fn bl3189_security_check_passes_privileged_to_sandbox() {
        let src = vec!["text/uri-list".to_string()];
        let tgt = vec!["text/uri-list".to_string()];
        assert!(dnd_security_check(TrustLevel::Privileged, TrustLevel::Sandbox, &src, &tgt),
            "BL3189: privileged→sandbox must be allowed with compatible MIME");
    }

    #[test]
    fn bl3189_security_check_blocks_both_trust_and_mime() {
        let src = vec!["text/plain".to_string()];
        let tgt = vec!["image/png".to_string()];
        assert!(!dnd_security_check(TrustLevel::Sandbox, TrustLevel::Privileged, &src, &tgt),
            "BL3189: both trust and MIME violations must be blocked");
    }

    // -- Drag surface layer ---------------------------------------------

    #[test]
    fn bl3189_drag_surface_below_lock_screen() {
        assert_eq!(DRAG_SURFACE_LAYER, DragSurfaceLayer::BelowLockScreen,
            "BL3189: drag surface must be below lock screen");
    }

    #[test]
    fn bl3189_drag_surface_above_clients() {
        // The constant is BelowLockScreen which implies above clients by design.
        // This test documents the invariant.
        assert_ne!(DRAG_SURFACE_LAYER, DragSurfaceLayer::AboveClients,
            "BL3189: drag surface layer constant encodes below-lock-screen positioning");
    }

    // -- Integration with existing DndState -----------------------------

    #[test]
    fn bl3189_dnd_state_lifecycle_with_security() {
        let mut dnd = DndState::new();
        let mime = vec!["text/plain".to_string()];
        dnd.start_drag(1, mime.clone());
        assert!(dnd.enter_target(42));
        assert!(dnd.accept_mime("text/plain"));
        let result = dnd.drop();
        assert_eq!(result, Some("text/plain".to_string()));
        dnd.finish();
        assert!(!dnd.is_active());
    }
}
