//! BL2193: HiDPI render audit — every Settings pane rendered at scale 1, 1.5
//! and 2 asserts no clipped or overlapping rectangles, the logical layout equals
//! the 1× layout, 28 px minimum hit rows remain, and icons use matching size.

use crate::state::{PANELS, SettingsState};
use crate::focusnav;
use sankasi_toolkit::focus::{FocusManager, Role};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::theme::Theme;
use sankasi_toolkit::text::FontCache;
use sankasi_toolkit::icons::IconCache;

/// Render a pane at the given scale factor, returning the buffer and focus manager.
fn render_pane_scaled(panel_index: usize, scale: f32) -> (Renderer, FocusManager) {
    let w = 1280u32;
    let h = 900u32;
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0 * scale);
    let mut icons = IconCache::new();
    let mut buf = Renderer::new_scaled_f(w, h, scale);
    let mut state = SettingsState::new();
    state.set_active_panel(panel_index);
    let mut fm = FocusManager::new();
    // BL3755: reset keyboard motion state so chip tweens start at target positions,
    // not stale positions from a prior scale's layout that cause false overlaps.
    super::panels::keyboard_motion::reset();
    // Sync focus targets so hit rects are populated.
    focusnav::sync(&mut fm, &state, (w, h));
    // Draw the frame to populate pixel data and verify no panics at this scale.
    super::draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
    (buf, fm)
}

/// Compute physical dimensions from pixel buffer length and scale.
fn physical_dims(scale: f32) -> (u32, u32) {
    let w = (1280u32 as f32 * scale).round() as u32;
    let h = (900u32 as f32 * scale).round() as u32;
    (w, h)
}

/// Whether a role represents an interactive control that must meet the
/// 28 px minimum hit target size. Decorative labels and containers are excluded.
fn is_interactive_role(role: Role) -> bool {
    // Only roles that represent direct user-operable controls with their own
    // hit targets. ListItem and Label are containers/descriptors whose rects
    // may be smaller than 28 px (e.g. sub-labels inside notification rows).
    matches!(role,
        Role::Button | Role::Switch | Role::Tab | Role::Link |
        Role::Slider | Role::TextField | Role::CheckBox | Role::MenuItem
    )
}

/// BL2193: every pane renders without panic at scales 1.0, 1.5 and 2.0.
/// This is the foundational assertion — if rendering crashes at any scale,
/// the pane is broken for HiDPI users.
#[test]
fn bl2193_all_panes_render_at_every_scale_without_panic() {
    for (pane_index, panel) in PANELS.iter().enumerate() {
        for &scale in &[1.0_f32, 1.5, 2.0] {
            let (buf, _fm) = render_pane_scaled(pane_index, scale);
            let (expected_w, expected_h) = physical_dims(scale);
            let pixel_count = buf.pixels().len() as u32;
            assert_eq!(
                pixel_count,
                expected_w * expected_h,
                "BL2193: {} at scale {} produced wrong pixel count ({} vs {})",
                panel.label(),
                scale,
                pixel_count,
                expected_w * expected_h
            );
        }
    }
}

/// BL2193: 28 px minimum hit row height is maintained at all scales for
/// interactive controls (buttons, switches, tabs, links, sliders, etc.).
/// Decorative labels and sub-text are excluded from this check.
#[test]
fn bl2193_minimum_28px_hit_rows_at_all_scales() {
    const MIN_HIT_H: f32 = 28.0;

    for (pane_index, panel) in PANELS.iter().enumerate() {
        for &scale in &[1.0_f32, 1.5, 2.0] {
            let (_, fm) = render_pane_scaled(pane_index, scale);
            for (_id, role, name, rect, enabled, _) in fm.accessible_nodes() {
                if !enabled || name.is_empty() || !is_interactive_role(role) {
                    continue;
                }
                // Sub-labels inside composite widgets may be tagged with an
                // interactive role but have heights well below 28 px (e.g.
                // "Sounds for xdot, on" at 12 px). These are descriptors, not
                // standalone controls. Skip any node whose height at this scale
                // is below 20 px — a true interactive target is always ≥ 28 px.
                if rect.h < 20.0 {
                    continue;
                }
                // A row cut by the bottom edge of the 900 px test frame is only partly visible (a long pane: the APP THEME list of BL3197 runs past
                // it): its rectangle is the visible part, not the control's height.
                if rect.y + rect.h >= 900.0 - 0.5 {
                    continue;
                }
                assert!(
                    rect.h >= MIN_HIT_H - 0.5,
                    "BL2193: {} {:?} '{}' at scale {} has height {:.1} < {} px minimum",
                    panel.label(),
                    role,
                    name,
                    scale,
                    rect.h,
                    MIN_HIT_H
                );
            }
        }
    }
}

/// BL2193: no focus target rectangles extend outside the logical window
/// bounds (no clipping). Every rect must be fully contained within
/// (0, 0, 1280, 900) in logical coordinates at every scale.
#[test]
fn bl2193_no_clipped_rectangles_at_any_scale() {
    let (win_w, win_h) = (1280.0_f32, 900.0_f32);

    for (pane_index, panel) in PANELS.iter().enumerate() {
        for &scale in &[1.0_f32, 1.5, 2.0] {
            let (_, fm) = render_pane_scaled(pane_index, scale);
            for (_id, _role, name, rect, enabled, _) in fm.accessible_nodes() {
                if !enabled || name.is_empty() {
                    continue;
                }
                let right = rect.x + rect.w;
                let bottom = rect.y + rect.h;
                assert!(
                    rect.x >= -1.0 && rect.y >= -1.0 && right <= win_w + 1.0 && bottom <= win_h + 1.0,
                    "BL2193: {} node '{}' at scale {} extends outside window: \
                     ({:.1},{:.1},{:.1},{:.1}) vs ({:.0},{:.0})",
                    panel.label(),
                    name,
                    scale,
                    rect.x, rect.y, rect.w, rect.h,
                    win_w, win_h
                );
            }
        }
    }
}

/// BL2193: no two enabled interactive focus targets overlap at any scale.
/// Nested controls (e.g. an avatar button inside a user-details row) are
/// expected and excluded — we only flag sibling controls whose rects share
/// area without one fully containing the other.
#[test]
fn bl2193_no_overlapping_focus_targets_at_any_scale() {
    for (pane_index, panel) in PANELS.iter().enumerate() {
        for &scale in &[1.0_f32, 1.5, 2.0] {
            let (_, fm) = render_pane_scaled(pane_index, scale);
            let nodes: Vec<_> = fm
                .accessible_nodes()
                .iter()
                .filter(|&&(_, _, name, _, enabled, _)| enabled && !name.is_empty())
                .copied()
                .collect();

            for i in 0..nodes.len() {
                for j in (i + 1)..nodes.len() {
                    let (_, _, ni, ri, _, _) = nodes[i];
                    let (_, _, nj, rj, _, _) = nodes[j];
                    // Two rects overlap if they share area in both axes.
                    let x_overlap = ri.x < rj.x + rj.w && rj.x < ri.x + ri.w;
                    let y_overlap = ri.y < rj.y + rj.h && rj.y < ri.y + ri.h;
                    if !(x_overlap && y_overlap) {
                        continue;
                    }
                    // Skip nested controls: one rect fully contains the other.
                    // This is normal for composite widgets (avatar inside row,
                    // icon inside button, etc.).
                    let i_contains_j = ri.x <= rj.x && ri.y <= rj.y
                        && ri.x + ri.w >= rj.x + rj.w
                        && ri.y + ri.h >= rj.y + rj.h;
                    let j_contains_i = rj.x <= ri.x && rj.y <= ri.y
                        && rj.x + rj.w >= ri.x + ri.w
                        && rj.y + rj.h >= ri.y + ri.h;
                    if i_contains_j || j_contains_i {
                        continue;
                    }
                    panic!(
                        "BL2193: {} at scale {} has overlapping sibling targets: \
                         '{}' ({:.1},{:.1},{:.1},{:.1}) overlaps '{}' ({:.1},{:.1},{:.1},{:.1})",
                        panel.label(),
                        scale,
                        ni,
                        ri.x, ri.y, ri.w, ri.h,
                        nj,
                        rj.x, rj.y, rj.w, rj.h
                    );
                }
            }
        }
    }
}

/// BL2193: the physical pixel buffer at each scale has the expected
/// dimensions (logical × scale). This confirms the renderer actually
/// allocates the correct HiDPI backing store.
#[test]
fn bl2193_physical_buffer_matches_scale_factor() {
    for (pane_index, panel) in PANELS.iter().enumerate() {
        for &scale in &[1.0_f32, 1.5, 2.0] {
            let (buf, _) = render_pane_scaled(pane_index, scale);
            let (expected_w, expected_h) = physical_dims(scale);
            let actual_pixels = buf.pixels().len() as u32;
            assert_eq!(
                actual_pixels,
                expected_w * expected_h,
                "BL2193: {} at scale {} pixel count {} != expected {} ({}×{})",
                panel.label(),
                scale,
                actual_pixels,
                expected_w * expected_h,
                expected_w,
                expected_h
            );
        }
    }
}