//! Hot-plug event handling and window migration for output connect/disconnect (row 868).
//!
//! Implements the hot-plug lifecycle specified in:
//! - docs/own-shell/multi-monitor-design.md §1 (Hotplug Handling)
//! - docs/own-shell/hidpi-fractional-scale.md §5.5 (Auto-Restore on Hotplug)
//!
//! ## Contract
//! - Owns: window-to-output mapping updates on hotplug, saved arrangement restore.
//! - Receives: DRM connector add/remove events from backend.
//! - Must write: `state.outputs`, window positions after migration.
//! - Must NOT: render directly, own GPU buffers, drive the event loop.

use super::layout::{OutputLayoutState, SavedOutputConfig};
use super::{OutputId, OutputManager, OutputState};
use std::collections::HashMap;
use tracing::{debug, info};

/// Result of a hot-plug disconnect event: windows that need migration.
#[derive(Debug, Clone)]
pub struct DisconnectResult {
    /// The removed output's state (for potential reconnection matching).
    pub removed: OutputState,
    /// Window IDs that were on the removed output and need new positions.
    pub migrated_windows: Vec<u64>,
    /// The output ID that received the migrated windows (new primary if any).
    pub target_output: Option<OutputId>,
}

/// Result of a hot-plug connect event: whether a saved arrangement was restored.
#[derive(Debug, Clone)]
pub struct ConnectResult {
    /// The newly connected output's ID.
    pub output_id: OutputId,
    /// Whether a saved arrangement was found and applied.
    pub restored_arrangement: bool,
    /// Name of the restored arrangement, if any.
    pub arrangement_name: Option<String>,
}

/// Manages hot-plug events and window migration across outputs.
pub struct HotplugManager {
    /// Temporary saved state from disconnected outputs for reconnection matching.
    pending_reconnect: HashMap<String, SavedOutputConfig>,
}

impl HotplugManager {
    pub fn new() -> Self {
        Self {
            pending_reconnect: HashMap::new(),
        }
    }

    /// Handle an output disconnect event. Returns windows needing migration.
    ///
    /// Per multi-monitor-design.md §1:
    /// - Destroy output layers
    /// - Migrate windows to remaining outputs (preserve relative position)
    /// - If disconnected output was primary, promote leftmost remaining
    /// - Save current state as temporary arrangement for reconnection
    pub fn on_disconnect(
        &mut self,
        manager: &mut OutputManager,
        output_id: &OutputId,
        windows_on_output: &[u64],
    ) -> Option<DisconnectResult> {
        let removed = manager.remove_output(output_id)?;

        // Save config for potential reconnection.
        self.pending_reconnect.insert(
            removed.id.0.clone(),
            SavedOutputConfig {
                scale: removed.scale,
                x: removed.position.0,
                y: removed.position.1,
                primary: removed.primary,
                enabled: true,
            ..Default::default()
        },
        );

        // Determine migration target: new primary or first remaining output.
        let target = manager.primary().map(|p| p.id.clone());

        info!(
            removed = %removed.name,
            windows = windows_on_output.len(),
            target = ?target.as_ref().map(|t| t.0.as_str()),
            "output disconnected, windows migrated"
        );

        Some(DisconnectResult {
            removed,
            migrated_windows: windows_on_output.to_vec(),
            target_output: target,
        })
    }

    /// Handle an output connect event. Attempts to restore saved arrangement.
    ///
    /// Per hidpi-fractional-scale.md §5.5:
    /// 1. Compute EDID hash of new output
    /// 2. Search saved arrangements for matching hash
    /// 3. If found: restore scale, position, mode from saved arrangement
    /// 4. If not found: apply default position, preferred mode, scale 1.0
    pub fn on_connect(
        &mut self,
        manager: &mut OutputManager,
        mut state: OutputState,
        layout_state: &OutputLayoutState,
    ) -> ConnectResult {
        let edid_hash = state.id.0.clone();

        // Check for saved arrangement matching this output.
        let mut restored = false;
        let mut arrangement_name = None;

        // First check pending reconnect state (same session).
        if let Some(saved) = self.pending_reconnect.remove(&edid_hash) {
            state.set_scale(saved.scale);
            state.position = (saved.x, saved.y);
            state.primary = saved.primary;
            restored = true;
            arrangement_name = Some("reconnect".to_string());
            debug!(output = %state.name, "restored from pending reconnect state");
        } else {
            // Search persistent saved arrangements.
            for arr in &layout_state.arrangements {
                if let Some(config) = arr.outputs.get(&edid_hash) {
                    state.set_scale(config.scale);
                    state.position = (config.x, config.y);
                    state.primary = config.primary;
                    restored = true;
                    arrangement_name = Some(arr.name.clone());
                    debug!(
                        output = %state.name,
                        arrangement = %arr.name,
                        "restored from saved arrangement"
                    );
                    break;
                }
            }
        }

        let output_id = state.id.clone();
        let saved_position = state.position;
        let saved_primary = state.primary;
        manager.add_output(state);

        // Restore position/primary after add_output's relayout may have overwritten them.
        if restored {
            if let Some(out) = manager.outputs.get_mut(&output_id) {
                out.position = saved_position;
                out.primary = saved_primary;
            }
        }

        info!(
            output = %output_id.0,
            restored,
            arrangement = ?arrangement_name,
            "output connected"
        );

        ConnectResult {
            output_id,
            restored_arrangement: restored,
            arrangement_name,
        }
    }

    /// Clear pending reconnect state (e.g., on session save or explicit discard).
    pub fn clear_pending(&mut self) {
        self.pending_reconnect.clear();
    }

    /// Number of outputs with pending reconnect state.
    pub fn pending_count(&self) -> usize {
        self.pending_reconnect.len()
    }
}

impl Default for HotplugManager {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::output::layout::SavedArrangement;
    use crate::output::{Mode, PhysicalProperties};

    fn test_output(name: &str, w: u32, h: u32) -> OutputState {
        OutputState::new(
            OutputId(name.to_string()),
            name.to_string(),
            Mode::new(w, h, 60),
            PhysicalProperties::default(),
        )
    }

    #[test]
    fn disconnect_returns_migrated_windows() {
        let mut mgr = OutputManager::new();
        mgr.add_output(test_output("DP-1", 1920, 1080));
        mgr.add_output(test_output("HDMI-1", 2560, 1440));

        let mut hotplug = HotplugManager::new();
        let windows = vec![1, 2, 3];
        let result = hotplug.on_disconnect(&mut mgr, &OutputId("DP-1".into()), &windows);

        assert!(result.is_some());
        let r = result.unwrap();
        assert_eq!(r.removed.name, "DP-1");
        assert_eq!(r.migrated_windows, vec![1, 2, 3]);
        assert_eq!(r.target_output, Some(OutputId("HDMI-1".into())));
    }

    #[test]
    fn disconnect_unknown_output_returns_none() {
        let mut mgr = OutputManager::new();
        let mut hotplug = HotplugManager::new();
        let result = hotplug.on_disconnect(&mut mgr, &OutputId("GHOST".into()), &[]);
        assert!(result.is_none());
    }

    #[test]
    fn connect_without_saved_uses_defaults() {
        let mut mgr = OutputManager::new();
        let mut hotplug = HotplugManager::new();
        let layout = OutputLayoutState::default();

        let state = test_output("DP-1", 1920, 1080);
        let result = hotplug.on_connect(&mut mgr, state, &layout);

        assert!(!result.restored_arrangement);
        assert!(result.arrangement_name.is_none());
        assert_eq!(mgr.outputs.len(), 1);
    }

    #[test]
    fn connect_restores_from_pending_reconnect() {
        let mut mgr = OutputManager::new();
        mgr.add_output(test_output("DP-1", 1920, 1080));

        let mut hotplug = HotplugManager::new();
        let layout = OutputLayoutState::default();

        // Disconnect DP-1 (saves pending state).
        hotplug.on_disconnect(&mut mgr, &OutputId("DP-1".into()), &[]);
        assert_eq!(hotplug.pending_count(), 1);

        // Reconnect DP-1 with different default scale.
        let mut state = test_output("DP-1", 1920, 1080);
        state.set_scale(2.0); // Would be 2.0 without restore.
        let result = hotplug.on_connect(&mut mgr, state, &layout);

        assert!(result.restored_arrangement);
        assert_eq!(result.arrangement_name, Some("reconnect".to_string()));
        // Scale should be restored to original 1.0, not the 2.0 we set.
        let out = mgr.outputs.get(&OutputId("DP-1".into())).unwrap();
        assert!((out.scale - 1.0).abs() < f64::EPSILON);
        assert_eq!(hotplug.pending_count(), 0);
    }

    #[test]
    fn connect_restores_from_saved_arrangement() {
        let mut mgr = OutputManager::new();
        let mut hotplug = HotplugManager::new();

        let mut outputs = HashMap::new();
        outputs.insert(
            "HDMI-1".to_string(),
            SavedOutputConfig {
                scale: 1.5,
                x: 100,
                y: 50,
                primary: false,
                enabled: true,
            ..Default::default()
        },
        );
        let layout = OutputLayoutState {
            arrangements: vec![SavedArrangement {
                name: "work-desk".to_string(),
                outputs,
            }],
            active: Some("work-desk".to_string()),
        };

        let state = test_output("HDMI-1", 2560, 1440);
        let result = hotplug.on_connect(&mut mgr, state, &layout);

        assert!(result.restored_arrangement);
        assert_eq!(result.arrangement_name, Some("work-desk".to_string()));
        let out = mgr.outputs.get(&OutputId("HDMI-1".into())).unwrap();
        assert!((out.scale - 1.5).abs() < f64::EPSILON);
        assert_eq!(out.position, (100, 50));
    }

    #[test]
    fn clear_pending_removes_all() {
        let mut mgr = OutputManager::new();
        mgr.add_output(test_output("DP-1", 1920, 1080));
        mgr.add_output(test_output("HDMI-1", 2560, 1440));

        let mut hotplug = HotplugManager::new();
        hotplug.on_disconnect(&mut mgr, &OutputId("DP-1".into()), &[]);
        hotplug.on_disconnect(&mut mgr, &OutputId("HDMI-1".into()), &[]);
        assert_eq!(hotplug.pending_count(), 2);

        hotplug.clear_pending();
        assert_eq!(hotplug.pending_count(), 0);
    }

    #[test]
    fn disconnect_promotes_new_primary() {
        let mut mgr = OutputManager::new();
        mgr.add_output(test_output("DP-1", 1920, 1080));
        mgr.add_output(test_output("HDMI-1", 2560, 1440));

        let mut hotplug = HotplugManager::new();
        hotplug.on_disconnect(&mut mgr, &OutputId("DP-1".into()), &[]);

        // HDMI-1 should now be primary.
        let hdmi = mgr.outputs.get(&OutputId("HDMI-1".into())).unwrap();
        assert!(hdmi.primary);
    }

    /// BL1159: output hotplug updates layout without restart — disconnecting
    /// and reconnecting a display must restore the pending arrangement so
    /// windows migrate correctly and the layout survives the cycle.
    #[test]
    fn bl1159_hotplug_cycle_preserves_layout_and_migrates_windows() {
        let mut mgr = OutputManager::new();
        mgr.add_output(test_output("DP-1", 1920, 1080));
        mgr.add_output(test_output("HDMI-1", 2560, 1440));

        let mut hotplug = HotplugManager::new();
        let layout = OutputLayoutState::default();

        // Disconnect DP-1 with two windows on it.
        let windows = vec![42, 99];
        let disc = hotplug
            .on_disconnect(&mut mgr, &OutputId("DP-1".into()), &windows)
            .expect("BL1159: disconnect must return migration info");
        assert_eq!(disc.migrated_windows, windows, "BL1159: windows must migrate");
        assert_eq!(
            disc.target_output,
            Some(OutputId("HDMI-1".into())),
            "BL1159: migration target must be remaining output"
        );
        assert_eq!(hotplug.pending_count(), 1, "BL1159: pending state saved");

        // Reconnect DP-1 — must restore from pending, not use defaults.
        let state = test_output("DP-1", 1920, 1080);
        let conn = hotplug.on_connect(&mut mgr, state, &layout);
        assert!(
            conn.restored_arrangement,
            "BL1159: reconnect must restore saved arrangement"
        );
        assert_eq!(
            conn.arrangement_name.as_deref(),
            Some("reconnect"),
            "BL1159: arrangement name must indicate reconnect restore"
        );
        assert_eq!(hotplug.pending_count(), 0, "BL1159: pending cleared after restore");
        assert_eq!(mgr.outputs.len(), 2, "BL1159: both outputs present after reconnect");
    }
}
