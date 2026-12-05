//! TS25: Multi-monitor and hot-plug — recompute → renormalise → notify (§5.3 of the design).
//!
//! A display change (connect, disconnect, resolution change) follows a fixed sequence:
//! 1. **Recompute** the available area for each affected display as a single transaction.
//! 2. **Renormalise** every window placement against the new area; release any tile that is
//!    now illegal (zone gone, size below minimum).
//! 3. **Notify** consumers only after steps 1–2 are complete. Notifying first produces ghost
//!    geometry (#7 in the failure taxonomy).
//!
//! Restored windows survive monitor disconnect and resolution change: when a display
//! disappears, its windows are parked on the remaining visible display with their frames
//! clamped to the new available area. When the display reconnects, they return if their
//! origin record is still valid.

use serde::{Deserialize, Serialize};

use super::Refusal;

/// A physical display identified by a stable connector name.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DisplayId(pub String);

/// The bounds of a display in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisplayBounds {
    pub width: u32,
    pub height: u32,
}

/// A window placement before a display change, recorded so it can be restored or migrated.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WindowPlacement {
    pub window_id: u64,
    pub display: DisplayId,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    /// Whether this window was tiled (and thus needs renormalisation, not just clamping).
    pub tiled: bool,
    /// Minimum size the window requires; used to decide whether a tile is still legal.
    pub min_width: u32,
    pub min_height: u32,
}

/// The outcome of renormalising a single window after a display change.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum RenormaliseOutcome {
    /// The window's frame was clamped to fit the new available area.
    Clamped {
        window_id: u64,
        new_x: i32,
        new_y: i32,
        new_width: u32,
        new_height: u32,
    },
    /// The window's tile was released because the zone no longer exists or the window's
    /// minimum size exceeds the new available area. The window returns to free placement.
    TileReleased { window_id: u64, reason: String },
    /// The window was on a disconnected display and has been parked on the fallback display.
    Parked {
        window_id: u64,
        from_display: DisplayId,
        to_display: DisplayId,
        new_x: i32,
        new_y: i32,
        new_width: u32,
        new_height: u32,
    },
    /// The window's placement is unchanged (display did not change or frame still fits).
    Unchanged { window_id: u64 },
}

/// The result of a full hot-plug event processing: recompute + renormalise + notify payload.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HotPlugResult {
    /// The display that triggered the event.
    pub display: DisplayId,
    /// What kind of event occurred.
    pub event: HotPlugEvent,
    /// The new available area for the affected display (None if disconnected).
    pub new_available_area: Option<DisplayBounds>,
    /// Per-window renormalisation outcomes, in the order windows were processed.
    pub outcomes: Vec<RenormaliseOutcome>,
    /// Named refusals for windows that could not be placed at all (e.g. no fallback display).
    pub refusals: Vec<Refusal>,
}

/// The kind of display change event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum HotPlugEvent {
    Connected,
    Disconnected,
    ResolutionChanged,
}

/// Process a display disconnect: park all windows from the lost display onto the fallback.
///
/// This is the pure decision function — no side effects. The compositor applies the outcomes.
pub fn process_disconnect(
    lost_display: &DisplayId,
    fallback_display: &DisplayId,
    fallback_bounds: DisplayBounds,
    windows: &[WindowPlacement],
) -> HotPlugResult {
    let mut outcomes = Vec::new();
    let mut refusals = Vec::new();

    for w in windows {
        if w.display != *lost_display {
            outcomes.push(RenormaliseOutcome::Unchanged {
                window_id: w.window_id,
            });
            continue;
        }
        // Clamp to fallback display bounds.
        let new_w = w.width.min(fallback_bounds.width);
        let new_h = w.height.min(fallback_bounds.height);
        let new_x = w.x.clamp(0, fallback_bounds.width as i32 - new_w as i32);
        let new_y = w.y.clamp(0, fallback_bounds.height as i32 - new_h as i32);

        if new_w < w.min_width || new_h < w.min_height {
            // Window cannot fit even at minimum size — refuse rather than making it invisible.
            refusals.push(Refusal::new(
                "display-lost",
                format!(
                    "window {} minimum {}x{} exceeds fallback {}x{}",
                    w.window_id,
                    w.min_width,
                    w.min_height,
                    fallback_bounds.width,
                    fallback_bounds.height
                ),
                true,
            ));
            outcomes.push(RenormaliseOutcome::TileReleased {
                window_id: w.window_id,
                reason: format!(
                    "display {} disconnected; window minimum {}x{} exceeds fallback {}x{}",
                    lost_display.0,
                    w.min_width,
                    w.min_height,
                    fallback_bounds.width,
                    fallback_bounds.height
                ),
            });
        } else {
            outcomes.push(RenormaliseOutcome::Parked {
                window_id: w.window_id,
                from_display: lost_display.clone(),
                to_display: fallback_display.clone(),
                new_x,
                new_y,
                new_width: new_w,
                new_height: new_h,
            });
        }
    }

    HotPlugResult {
        display: lost_display.clone(),
        event: HotPlugEvent::Disconnected,
        new_available_area: None,
        outcomes,
        refusals,
    }
}

/// Process a resolution change: renormalise all windows on the affected display.
///
/// Tiled windows whose minimum size exceeds the new area have their tiles released.
/// Free windows are clamped to the new bounds.
pub fn process_resolution_change(
    display: &DisplayId,
    new_bounds: DisplayBounds,
    windows: &[WindowPlacement],
) -> HotPlugResult {
    let mut outcomes = Vec::new();

    for w in windows {
        if w.display != *display {
            outcomes.push(RenormaliseOutcome::Unchanged {
                window_id: w.window_id,
            });
            continue;
        }

        if w.tiled {
            // Tiled windows must satisfy minimum size in the new area.
            if new_bounds.width < w.min_width || new_bounds.height < w.min_height {
                outcomes.push(RenormaliseOutcome::TileReleased {
                    window_id: w.window_id,
                    reason: format!(
                        "resolution change on {}: new area {}x{} below window minimum {}x{}",
                        display.0, new_bounds.width, new_bounds.height, w.min_width, w.min_height
                    ),
                });
            } else {
                // Tile survives; clamp position within new bounds.
                let new_w = w.width.min(new_bounds.width);
                let new_h = w.height.min(new_bounds.height);
                let new_x = w.x.clamp(0, new_bounds.width as i32 - new_w as i32);
                let new_y = w.y.clamp(0, new_bounds.height as i32 - new_h as i32);
                outcomes.push(RenormaliseOutcome::Clamped {
                    window_id: w.window_id,
                    new_x,
                    new_y,
                    new_width: new_w,
                    new_height: new_h,
                });
            }
        } else {
            // Free windows: clamp to new bounds.
            let new_w = w.width.min(new_bounds.width);
            let new_h = w.height.min(new_bounds.height);
            let new_x = w.x.clamp(0, new_bounds.width as i32 - new_w as i32);
            let new_y = w.y.clamp(0, new_bounds.height as i32 - new_h as i32);

            if new_x == w.x && new_y == w.y && new_w == w.width && new_h == w.height {
                outcomes.push(RenormaliseOutcome::Unchanged {
                    window_id: w.window_id,
                });
            } else {
                outcomes.push(RenormaliseOutcome::Clamped {
                    window_id: w.window_id,
                    new_x,
                    new_y,
                    new_width: new_w,
                    new_height: new_h,
                });
            }
        }
    }

    HotPlugResult {
        display: display.clone(),
        event: HotPlugEvent::ResolutionChanged,
        new_available_area: Some(new_bounds),
        outcomes,
        refusals: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn display(name: &str) -> DisplayId {
        DisplayId(name.to_string())
    }

    fn placement(
        id: u64,
        disp: &str,
        x: i32,
        y: i32,
        w: u32,
        h: u32,
        tiled: bool,
    ) -> WindowPlacement {
        WindowPlacement {
            window_id: id,
            display: display(disp),
            x,
            y,
            width: w,
            height: h,
            tiled,
            min_width: 200,
            min_height: 150,
        }
    }

    #[test]
    fn ts25_disconnect_parks_windows_on_fallback() {
        let windows = vec![
            placement(1, "HDMI-A-1", 100, 50, 800, 600, false),
            placement(2, "eDP-1", 0, 0, 1920, 1080, false),
        ];
        let result = process_disconnect(
            &display("HDMI-A-1"),
            &display("eDP-1"),
            DisplayBounds {
                width: 1920,
                height: 1080,
            },
            &windows,
        );
        assert_eq!(result.event, HotPlugEvent::Disconnected);
        assert!(result.new_available_area.is_none());
        assert_eq!(result.outcomes.len(), 2);
        match &result.outcomes[0] {
            RenormaliseOutcome::Parked {
                window_id,
                from_display,
                to_display,
                new_x,
                new_y,
                new_width,
                new_height,
            } => {
                assert_eq!(*window_id, 1);
                assert_eq!(from_display.0, "HDMI-A-1");
                assert_eq!(to_display.0, "eDP-1");
                assert_eq!(*new_width, 800);
                assert_eq!(*new_height, 600);
                assert_eq!(*new_x, 100);
                assert_eq!(*new_y, 50);
            }
            other => panic!("expected Parked, got {other:?}"),
        }
        match &result.outcomes[1] {
            RenormaliseOutcome::Unchanged { window_id } => assert_eq!(*window_id, 2),
            other => panic!("expected Unchanged, got {other:?}"),
        }
        assert!(result.refusals.is_empty());
    }

    #[test]
    fn ts25_disconnect_refuses_window_too_large_for_fallback() {
        let windows = vec![WindowPlacement {
            window_id: 1,
            display: display("HDMI-A-1"),
            x: 0,
            y: 0,
            width: 300,
            height: 200,
            tiled: false,
            min_width: 2000,
            min_height: 1500,
        }];
        let result = process_disconnect(
            &display("HDMI-A-1"),
            &display("eDP-1"),
            DisplayBounds {
                width: 1920,
                height: 1080,
            },
            &windows,
        );
        assert_eq!(result.refusals.len(), 1);
        assert_eq!(result.refusals[0].name, "display-lost");
        assert!(result.refusals[0].retry_meaningful);
        match &result.outcomes[0] {
            RenormaliseOutcome::TileReleased { window_id, .. } => assert_eq!(*window_id, 1),
            other => panic!("expected TileReleased, got {other:?}"),
        }
    }

    #[test]
    fn ts25_resolution_change_clamps_free_windows() {
        let windows = vec![placement(1, "eDP-1", 1800, 900, 400, 300, false)];
        let result = process_resolution_change(
            &display("eDP-1"),
            DisplayBounds {
                width: 1920,
                height: 1080,
            },
            &windows,
        );
        assert_eq!(result.event, HotPlugEvent::ResolutionChanged);
        match &result.outcomes[0] {
            RenormaliseOutcome::Clamped {
                window_id,
                new_x,
                new_y,
                new_width,
                new_height,
            } => {
                assert_eq!(*window_id, 1);
                assert_eq!(*new_x, 1520); // clamped: 1920 - 400
                assert_eq!(*new_y, 780); // clamped: 1080 - 300
                assert_eq!(*new_width, 400);
                assert_eq!(*new_height, 300);
            }
            other => panic!("expected Clamped, got {other:?}"),
        }
    }

    #[test]
    fn ts25_resolution_change_releases_tile_below_minimum() {
        let windows = vec![WindowPlacement {
            window_id: 1,
            display: display("eDP-1"),
            x: 0,
            y: 0,
            width: 960,
            height: 1080,
            tiled: true,
            min_width: 1000,
            min_height: 800,
        }];
        let result = process_resolution_change(
            &display("eDP-1"),
            DisplayBounds {
                width: 800,
                height: 600,
            },
            &windows,
        );
        match &result.outcomes[0] {
            RenormaliseOutcome::TileReleased { window_id, reason } => {
                assert_eq!(*window_id, 1);
                assert!(reason.contains("800x600"));
                assert!(reason.contains("1000x800"));
            }
            other => panic!("expected TileReleased, got {other:?}"),
        }
    }

    #[test]
    fn ts25_resolution_change_unchanged_when_frame_still_fits() {
        let windows = vec![placement(1, "eDP-1", 100, 50, 400, 300, false)];
        let result = process_resolution_change(
            &display("eDP-1"),
            DisplayBounds {
                width: 1920,
                height: 1080,
            },
            &windows,
        );
        match &result.outcomes[0] {
            RenormaliseOutcome::Unchanged { window_id } => assert_eq!(*window_id, 1),
            other => panic!("expected Unchanged, got {other:?}"),
        }
    }

    #[test]
    fn ts25_windows_on_other_displays_are_unchanged() {
        let windows = vec![
            placement(1, "HDMI-A-1", 0, 0, 800, 600, false),
            placement(2, "eDP-1", 0, 0, 1920, 1080, false),
        ];
        let result = process_resolution_change(
            &display("eDP-1"),
            DisplayBounds {
                width: 1600,
                height: 900,
            },
            &windows,
        );
        match &result.outcomes[0] {
            RenormaliseOutcome::Unchanged { window_id } => assert_eq!(*window_id, 1),
            other => panic!("expected Unchanged for HDMI window, got {other:?}"),
        }
    }
}
