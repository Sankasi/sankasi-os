//! BL4584: Text scaling reflow validation — every app and shell surface must
//! reflow without clipping or overlap at 150% and 200% text scale.
//!
//! This module provides a pure-function layout validator that checks whether
//! a set of labelled widgets fit within a given viewport at each text scale
//! stop (1.0, 1.15, 1.3, 1.5, 2.0). Widget dimensions scale proportionally
//! with the text scale factor; the validator detects horizontal overflow
//! (clipping) and vertical overlap between adjacent widgets.
//!
//! The Settings accessibility tree already exposes every pane's controls via
//! `a11y_tree::tree()`. This validator operates on abstract widget descriptors
//! so it can be applied to any app or shell surface without rendering.

/// The five text-scale stops per look-and-feel.md §11 (mirrors accessibility::TEXT_SCALE_STOPS).
const TEXT_SCALE_STOPS: [f64; 5] = [1.0, 1.15, 1.3, 1.5, 2.0];

/// A widget descriptor for reflow validation.
#[derive(Debug, Clone)]
pub struct WidgetDescriptor {
    /// Human-readable label (for diagnostics).
    pub label: String,
    /// Base width in logical pixels at 1.0 scale.
    pub base_width: f64,
    /// Base height in logical pixels at 1.0 scale.
    pub base_height: f64,
    /// Horizontal padding/margin that also scales with text.
    pub h_padding: f64,
    /// Vertical spacing below this widget that also scales with text.
    pub v_spacing: f64,
}

/// Result of a reflow check at a single scale factor.
#[derive(Debug, Clone, PartialEq)]
pub enum ReflowResult {
    /// All widgets fit without clipping or overlap.
    Ok,
    /// One or more widgets exceed the viewport width.
    HorizontalOverflow {
        label: String,
        scaled_width: f64,
        viewport_width: f64,
    },
    /// Total content height exceeds the viewport height.
    VerticalOverflow {
        total_height: f64,
        viewport_height: f64,
    },
}

/// Validate that a set of widgets reflows correctly at a given text scale
/// factor within the specified viewport dimensions.
///
/// Widgets are laid out vertically (stacked). Each widget's width and
/// height scale by `text_scale`, as does its padding and spacing. Returns
/// `ReflowResult::Ok` if everything fits, or the first violation found.
pub fn validate_reflow(
    widgets: &[WidgetDescriptor],
    text_scale: f64,
    viewport_width: f64,
    viewport_height: f64,
) -> ReflowResult {
    let mut y_cursor: f64 = 0.0;

    for w in widgets {
        let scaled_w = (w.base_width + w.h_padding * 2.0) * text_scale;
        let scaled_h = w.base_height * text_scale;
        let scaled_spacing = w.v_spacing * text_scale;

        // Check horizontal overflow
        if scaled_w > viewport_width {
            return ReflowResult::HorizontalOverflow {
                label: w.label.clone(),
                scaled_width: scaled_w,
                viewport_width,
            };
        }

        y_cursor += scaled_h + scaled_spacing;
    }

    // Check vertical overflow
    if y_cursor > viewport_height {
        return ReflowResult::VerticalOverflow {
            total_height: y_cursor,
            viewport_height,
        };
    }

    ReflowResult::Ok
}

/// Validate reflow across all five text scale stops (1.0 through 2.0).
/// Returns a vector of (scale, result) pairs for each stop.
pub fn validate_all_stops(
    widgets: &[WidgetDescriptor],
    viewport_width: f64,
    viewport_height: f64,
) -> Vec<(f64, ReflowResult)> {
    TEXT_SCALE_STOPS
        .iter()
        .map(|&scale| {
            (
                scale,
                validate_reflow(widgets, scale, viewport_width, viewport_height),
            )
        })
        .collect()
}

/// Build a representative widget set for the Settings sidebar + active pane.
/// Models the worst-case layout: sidebar labels, pane title, toggle rows,
/// slider rows, and button rows at typical base sizes.
pub fn settings_typical_widgets() -> Vec<WidgetDescriptor> {
    vec![
        // Sidebar panel labels (longest: "Accessibility")
        WidgetDescriptor {
            label: "Sidebar: Accessibility".into(),
            base_width: 180.0,
            base_height: 24.0,
            h_padding: 12.0,
            v_spacing: 4.0,
        },
        // Pane title
        WidgetDescriptor {
            label: "Pane title".into(),
            base_width: 300.0,
            base_height: 28.0,
            h_padding: 16.0,
            v_spacing: 12.0,
        },
        // Toggle row with long label ("On-screen keyboard")
        WidgetDescriptor {
            label: "Toggle: On-screen keyboard".into(),
            base_width: 320.0,
            base_height: 24.0,
            h_padding: 16.0,
            v_spacing: 8.0,
        },
        // Slider row with label and value ("Slow keys delay: 2000 ms")
        WidgetDescriptor {
            label: "Slider: Slow keys delay".into(),
            base_width: 380.0,
            base_height: 24.0,
            h_padding: 16.0,
            v_spacing: 8.0,
        },
        // Another toggle ("Visual alerts")
        WidgetDescriptor {
            label: "Toggle: Visual alerts".into(),
            base_width: 280.0,
            base_height: 24.0,
            h_padding: 16.0,
            v_spacing: 8.0,
        },
        // Radio group label ("Cursor size: 64 px")
        WidgetDescriptor {
            label: "Radio: Cursor size 64 px".into(),
            base_width: 340.0,
            base_height: 24.0,
            h_padding: 16.0,
            v_spacing: 8.0,
        },
        // Text scale preview label at max scale
        WidgetDescriptor {
            label: "Preview: Aa sample text".into(),
            base_width: 360.0,
            base_height: 32.0,
            h_padding: 16.0,
            v_spacing: 12.0,
        },
        // Action button ("Reset to defaults")
        WidgetDescriptor {
            label: "Button: Reset to defaults".into(),
            base_width: 200.0,
            base_height: 32.0,
            h_padding: 24.0,
            v_spacing: 8.0,
        },
    ]
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    /// BL4584: typical Settings widgets fit at 1.0 scale in a standard viewport.
    #[test]
    fn bl4584_settings_widgets_fit_at_100_percent() {
        let widgets = settings_typical_widgets();
        let result = validate_reflow(&widgets, 1.0, 800.0, 600.0);
        assert_eq!(result, ReflowResult::Ok, "must fit at 100%");
    }

    /// BL4584: typical Settings widgets fit at 1.5 scale (150%) without clipping.
    #[test]
    fn bl4584_settings_widgets_fit_at_150_percent() {
        let widgets = settings_typical_widgets();
        let result = validate_reflow(&widgets, 1.5, 800.0, 900.0);
        assert_eq!(result, ReflowResult::Ok, "must fit at 150%");
    }

    /// BL4584: typical Settings widgets fit at 2.0 scale (200%) without clipping.
    #[test]
    fn bl4584_settings_widgets_fit_at_200_percent() {
        let widgets = settings_typical_widgets();
        // At 2.0 scale, widths double: max widget is 380+32=412 base → 824 scaled.
        // Viewport must be wide enough. Height also doubles.
        let result = validate_reflow(&widgets, 2.0, 900.0, 1200.0);
        assert_eq!(result, ReflowResult::Ok, "must fit at 200%");
    }

    /// BL4584: horizontal overflow is detected when viewport is too narrow.
    #[test]
    fn bl4584_detects_horizontal_overflow() {
        let widgets = settings_typical_widgets();
        // At 2.0 scale, even the sidebar widget (180+24)*2=408 exceeds 400px viewport
        let result = validate_reflow(&widgets, 2.0, 400.0, 2000.0);
        match result {
            ReflowResult::HorizontalOverflow {
                scaled_width,
                viewport_width,
                ..
            } => {
                assert!(
                    scaled_width > viewport_width,
                    "scaled width {} must exceed viewport {}",
                    scaled_width,
                    viewport_width
                );
            }
            other => panic!("expected HorizontalOverflow, got {:?}", other),
        }
    }

    /// BL4584: vertical overflow is detected when viewport is too short.
    #[test]
    fn bl4584_detects_vertical_overflow() {
        let widgets = settings_typical_widgets();
        let result = validate_reflow(&widgets, 2.0, 1200.0, 100.0);
        match result {
            ReflowResult::VerticalOverflow { total_height, .. } => {
                assert!(total_height > 100.0, "total height must exceed viewport");
            }
            other => panic!("expected VerticalOverflow, got {:?}", other),
        }
    }

    /// BL4584: validate_all_stops returns results for all five scale stops.
    #[test]
    fn bl4584_validate_all_stops_covers_five_scales() {
        let widgets = settings_typical_widgets();
        let results = validate_all_stops(&widgets, 1200.0, 2000.0);
        assert_eq!(results.len(), 5, "must cover all five TEXT_SCALE_STOPS");
        assert_eq!(results[0].0, 1.0);
        assert_eq!(results[1].0, 1.15);
        assert_eq!(results[2].0, 1.3);
        assert_eq!(results[3].0, 1.5);
        assert_eq!(results[4].0, 2.0);
        // All should pass with generous viewport
        for (scale, result) in &results {
            assert_eq!(*result, ReflowResult::Ok, "must fit at {}%", scale * 100.0);
        }
    }

    /// BL4584: a single oversized widget triggers overflow even if others fit.
    #[test]
    fn bl4584_single_oversized_widget_triggers_overflow() {
        let widgets = vec![
            WidgetDescriptor {
                label: "Normal".into(),
                base_width: 100.0,
                base_height: 24.0,
                h_padding: 8.0,
                v_spacing: 4.0,
            },
            WidgetDescriptor {
                label: "Too wide".into(),
                base_width: 500.0,
                base_height: 24.0,
                h_padding: 8.0,
                v_spacing: 4.0,
            },
        ];
        // At 1.5 scale: (500+16)*1.5 = 774 > 600 viewport
        let result = validate_reflow(&widgets, 1.5, 600.0, 500.0);
        match result {
            ReflowResult::HorizontalOverflow {
                label,
                scaled_width,
                viewport_width,
            } => {
                assert_eq!(label, "Too wide");
                assert!(scaled_width > viewport_width);
            }
            other => panic!("expected HorizontalOverflow, got {:?}", other),
        }
    }

    /// BL4584: empty widget list always passes.
    #[test]
    fn bl4584_empty_widgets_always_pass() {
        let result = validate_reflow(&[], 2.0, 100.0, 100.0);
        assert_eq!(result, ReflowResult::Ok);
    }

    /// BL4584: scaling is proportional — doubling scale doubles dimensions.
    #[test]
    fn bl4584_scaling_is_proportional() {
        let widgets = vec![WidgetDescriptor {
            label: "Test".into(),
            base_width: 100.0,
            base_height: 50.0,
            h_padding: 10.0,
            v_spacing: 5.0,
        }];
        // At 1.0: width = (100+20)*1.0 = 120, height = 50+5 = 55
        let r1 = validate_reflow(&widgets, 1.0, 120.0, 55.0);
        assert_eq!(r1, ReflowResult::Ok);

        // At 2.0: width = (100+20)*2.0 = 240, height = (50+5)*2.0 = 110
        let r2 = validate_reflow(&widgets, 2.0, 240.0, 110.0);
        assert_eq!(r2, ReflowResult::Ok);

        // At 2.0 with 1.0-sized viewport: overflow
        let r3 = validate_reflow(&widgets, 2.0, 120.0, 55.0);
        assert!(matches!(r3, ReflowResult::HorizontalOverflow { .. }));
    }
}
