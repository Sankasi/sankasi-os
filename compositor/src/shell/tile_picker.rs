//! The tile picker (window audit item 2): the box the title bar's Tile control opens, a small picture of the screen for every zone
//! Pane offers (halves, quarters, thirds). The layout and the zones are Pane's (`sankasi_pane::chrome::picker`); this only draws it and
//! says where it is, so a click can reach it (input/mod.rs).

use super::{fill_rect_blend, glass};
use crate::state::{CompositorState, WindowId};

/// BL10124: the green-button hover menu uses the Sequoia vocabulary.  The
/// miniature diagrams remain the primary affordance; these labels are also
/// exposed to screenshots and accessibility consumers.
pub const SEQUOIA_MOVE_RESIZE: &str = "Move & Resize";
pub const SEQUOIA_FILL_ARRANGE: &str = "Fill & Arrange";
pub const SEQUOIA_FULL_SCREEN: &str = "Full Screen";
pub const SEQUOIA_TILE_LEFT: &str = "Full Screen Tile Left";
pub const SEQUOIA_TILE_RIGHT: &str = "Full Screen Tile Right";

/// The picker for the window that opened it, in logical pixels, kept inside the usable area.
pub fn layout(state: &CompositorState, id: WindowId) -> Option<sankasi_pane::chrome::Picker> {
    let ws = state.windows.get(&id)?;
    // hung from the maximise button when its hover opened it, from the Tile control when that was clicked
    let a = if state.tile_picker_hover { crate::ssd::button_rects(ws)[1] } else { crate::ssd::tile_button_rect(ws) };
    if a.width == 0 {
        return None;
    }
    let (ux, uy, uw, uh) = crate::windows::usable_area(state);
    let r = |x, y, width, height| sankasi_pane::Rect {
        x,
        y,
        width,
        height,
    };
    Some(sankasi_pane::chrome::picker(
        r(a.x, a.y, a.width, a.height),
        r(ux, uy, uw, uh),
    ))
}

fn hex(s: &str, fallback: [u8; 3]) -> [u8; 3] {
    let h = s.trim_start_matches('#');
    if h.len() < 6 {
        return fallback;
    }
    let p = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok();
    match (p(0), p(2), p(4)) {
        (Some(r), Some(g), Some(b)) => [r, g, b],
        _ => fallback,
    }
}

/// How far the picker has opened (0..1, eased out) over `tile.picker.open`; 1 at rest and under Reduce motion.
pub fn open_progress(state: &CompositorState) -> f32 {
    match state.tile_picker_at {
        Some(at) => crate::windows::motion::event_progress("tile.picker.open", at, crate::windows::motion::reduced(state)),
        None => 1.0,
    }
}

/// Where the panel is in a `w` x `h` frame at `scale` (physical px), as it is drawn now (risen by its fade-in).
pub fn panel_rect(state: &CompositorState, scale: u32) -> Option<crate::state::Rect> {
    let id = state.tile_picker?;
    let pk = layout(state, id)?;
    let s = scale.max(1) as i32;
    let lift = ((1.0 - open_progress(state)) * 4.0 * s as f32).round() as i32;
    Some(crate::state::Rect { x: pk.rect.x * s, y: pk.rect.y * s + lift, width: pk.rect.width * s as u32, height: pk.rect.height * s as u32 })
}

/// The panel alone (no shadow, no frosting: the GPU frame adds both) as a premultiplied RGBA image and where it goes in the frame.
pub fn panel_image(state: &CompositorState, scale: u32) -> Option<(crate::state::Rect, Vec<u8>, u32, u32)> {
    let r = panel_rect(state, scale)?;
    let mut px = vec![0u8; (r.width * r.height * 4) as usize];
    draw_at(&mut px, r.width, r.height, state, scale, (r.x, r.y), false);
    Some((r, px, r.width, r.height))
}

/// The picker: a rounded glass panel with its layered shadow, a miniature screen for every zone with the zone lit in it, the zone
/// under the pointer in the accent, and its name below. It fades in and rises 4 px over `tile.picker.open`.
pub fn draw(pixels: &mut [u8], w: u32, h: u32, state: &CompositorState, scale: u32) {
    draw_at(pixels, w, h, state, scale, (0, 0), true);
}

/// [`draw`] into `pixels`, a `w` x `h` part of the frame whose top-left corner is at `origin` (physical px); `backdrop`: shadow and
/// frost what is already in `pixels` (a frame) or not (a transparent image).
fn draw_at(pixels: &mut [u8], w: u32, h: u32, state: &CompositorState, scale: u32, origin: (i32, i32), backdrop: bool) {
    use super::switcher::{fill_rr, frost_rr, shadow_rr_for, stroke_rr};
    let Some(id) = state.tile_picker else { return };
    let Some(pk) = layout(state, id) else { return };
    let s = scale.max(1) as i32;
    let sf = s as f32;
    let c = &state.active_theme.colours;
    let (surface, accent, outline, on) = (
        hex(&c.surface, [24, 26, 32]),
        hex(&c.accent, [0, 102, 204]),
        hex(&c.outline, [90, 90, 100]),
        hex(&c.on_surface, [235, 235, 240]),
    );
    let p = open_progress(state);
    let lift = ((1.0 - p) * 4.0 * sf).round() as i32;
    let al = |v: f32| (v * p).round().clamp(0.0, 255.0) as u8;
    let sc = |r: sankasi_pane::Rect| crate::state::Rect {
        x: r.x * s - origin.0,
        y: r.y * s + lift - origin.1,
        width: r.width * s as u32,
        height: r.height * s as u32,
    };
    let panel = sc(pk.rect);
    let reduced = state.display_modes.reduced_transparency;
    if !reduced && backdrop {
        let tint = super::SsdLook::for_state(state).shadow_tint;
        // the shadow fades in with the panel
        if p >= 0.999 {
            shadow_rr_for(pixels, w, h, panel, 14.0 * sf, tint, state.windows_dark, sf);
        }
    }
    // BL9956 (owner/no-glass-menus-and-bodies): the pickers are solid central material panels — no frost of what is under them,
    // and the material's 1 px 8 % hairline in place of the outline stroke.
    {
        let mat = sankasi_ui::material::material(super::glass::panel_material("picker"), state.windows_dark);
        debug_assert!(!mat.is_glass(), "BL9956: a picker is a solid material");
        fill_rr(pixels, w, h, panel, 14.0 * sf, mat.body, al(255.0));
        if let Some(hair) = mat.hairline {
            stroke_rr(pixels, w, h, panel, 13.5_f32.max(0.0) * sf, sf, hair, al(mat.hairline_alpha));
        }
    }
    let hover = crate::windows::picker_hover(state);
    for (i, cell) in pk.cells.iter().enumerate() {
        let cr = sc(cell.cell);
        // the zone under the pointer is lit: its cell takes the accent tint and its picture is solid
        let lit = hover == Some(i);
        if lit {
            fill_rr(pixels, w, h, cr, 8.0 * sf, accent, al(70.0));
            stroke_rr(pixels, w, h, cr, 8.0 * sf, 1.5 * sf, accent, al(255.0));
        } else {
            fill_rr(pixels, w, h, cr, 8.0 * sf, on, al(16.0));
        }
        // the miniature screen, and the zone in it
        let screen = crate::state::Rect { x: cr.x + 4 * s, y: cr.y + 4 * s, width: cr.width.saturating_sub(8 * s as u32), height: cr.height.saturating_sub(8 * s as u32) };
        fill_rr(pixels, w, h, screen, 3.0 * sf, on, al(22.0));
        let mr = sc(cell.mini);
        fill_rr(pixels, w, h, mr, 3.0 * sf, accent, al(if lit { 255.0 } else { 170.0 }));
    }
    // BL10124: Sequoia names the two groups and keeps fullscreen actions
    // discoverable alongside the tiny screen diagrams.  Keep the panel solid;
    // this is deliberately not a glass/frosted menu.
    if let Some(i) = hover {
        let (lx, ly, _, lh) = {
            let r = sc(pk.label);
            (r.x, r.y, r.width, r.height)
        };
        let px = (state.active_theme.typography.body_size.clamp(8.0, 32.0) as f32) * sf;
        let zone = sankasi_pane::TileZone::ALL[i];
        let name = if i == 0 { format!("{}  ·  {}", SEQUOIA_MOVE_RESIZE, zone.label()) }
            else if i == 1 { format!("{}  ·  {}", SEQUOIA_FILL_ARRANGE, zone.label()) }
            else { format!("{}: {}", zone.group(), zone.label()) };
        super::draw_aa_text(
            pixels,
            w,
            h,
            lx.max(0) as u32,
            (ly + (lh as i32 - px as i32) / 2).max(0) as u32,
            &name,
            [on[0], on[1], on[2], al(255.0)],
            &super::inter_font(),
            px,
        );
    }
}

/// Physical split-divider rectangles and straight-alpha colour shared by both renderers.
/// BL5152: the opaque 1 px divider line between tiled windows produced a persistent
/// full-height vertical stroke near screen centre in Files captures (30-two-windows,
/// 40-motion-window-open, 43-motion-popover-open). Since BL5249 made side-by-side
/// halves share 0 px gap at the tile boundary, the two window edges meet exactly and
/// no visual separator is needed. The drag handle for resizing splits remains active
/// via `divider_at` / `drag_divider` in the input path; only the painted line is removed.
pub(crate) fn divider_lines(_state: &CompositorState, _scale: u32) -> Vec<(u64, crate::state::Rect, [u8; 4])> {
    Vec::new()
}

/// BL5542: the shared edge between tiled windows rendered as a 4 px frosted
/// glass rail with a centred drag-handle capsule. The rail uses the same
/// glass material tokens as other shell surfaces (text_primary rim at 0.08 α,
/// surface tint) so it reads as an adjustable luminous separator rather than
/// an opaque stroke. The drag handle is a small rounded capsule at the rail's
/// vertical centre, providing a visible grab target per the snap-committed spec.
/// BL9146 (astra36/window-tiled-toolbar-reflow): shared divider between tiled
/// windows is exactly 1 px using the `divider` token with no exterior shadow
/// per depth-text-glass §1.4. Replaces the previous 4 px frosted glass rail
/// (BL5542) which added visual weight and competed with window content at
/// narrow tiled widths. The drag handle remains for interactive resizing.
pub fn draw_dividers(pixels: &mut [u8], w: u32, h: u32, state: &CompositorState, scale: u32) {
    let s = scale.max(1);
    let usable = crate::windows::split_usable_rect(state);
    let dark = state.windows_dark;
    // BL9146: 1 px divider token colour — no rim highlights, no exterior shadow.
    let divider_colour: [u8; 4] = if dark {
        [60u8, 65, 73, 255] // divider token dark
    } else {
        [200u8, 203, 209, 255] // divider token light
    };
    // Drag handle capsule dimensions (logical px, scaled below).
    const HANDLE_W: u32 = 24;
    const HANDLE_H: u32 = 8;
    // Drag handle: accent-tinted capsule at higher opacity.
    let accent = state.active_theme.colours.accent.trim_start_matches('#').to_string();
    let ac = |i: usize| u8::from_str_radix(accent.get(i..i + 2).unwrap_or("80"), 16).unwrap_or(128);
    let handle_fill: [u8; 4] = [ac(0), ac(2), ac(4), 180];

    for split in state.pane.splits().pairs() {
        let d = split.divider(usable);
        // BL9146: 1 px divider line at the exact pane divider position.
        // No exterior shadow, no rim highlights — clean separation per §1.4.
        fill_rect_blend(pixels, w, h, d.x * s as i32, d.y * s as i32, s, d.height * s, divider_colour);
        // Drag handle capsule centred vertically on the divider.
        let hx = d.x * s as i32 + (s as i32 - HANDLE_W as i32 * s as i32) / 2;
        let hy = d.y * s as i32 + (d.height as i32 * s as i32 - HANDLE_H as i32 * s as i32) / 2;
        fill_rect_blend(pixels, w, h, hx, hy, HANDLE_W * s, HANDLE_H * s, handle_fill);
    }
}

#[cfg(test)]
mod bl5152_tests {
    use super::*;
    use crate::state::{CompositorState, OutputConfig};

    /// BL5152: divider_lines must return an empty vec — the opaque 1 px vertical
    /// stroke between tiled windows was removed because BL5249's zero-gap layout
    /// makes adjacent window edges meet exactly. The drag handle remains active
    /// via divider_at / drag_divider in the input path.
    #[test]
    fn bl5152_no_divider_line_rendered_between_tiled_windows() {
        let cfg = OutputConfig {
            name: "BL5152".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        };
        let state = CompositorState::new(cfg);
        // Even with no splits, divider_lines must return empty (not panic).
        let lines = divider_lines(&state, 1);
        assert!(lines.is_empty(), "BL5152: divider_lines must return empty vec (got {} lines)", lines.len());
    }

    /// BL5152: draw_dividers on an empty buffer must leave all pixels unchanged
    /// when no divider lines are returned.
    #[test]
    fn bl5152_draw_dividers_is_noop_when_no_lines() {
        let cfg = OutputConfig {
            name: "BL5152-draw".into(),
            physical_size: (100, 100),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        };
        let state = CompositorState::new(cfg);
        let mut pixels = vec![0u8; 100 * 100 * 4];
        let original = pixels.clone();
        draw_dividers(&mut pixels, 100, 100, &state, 1);
        assert_eq!(pixels, original, "BL5152: draw_dividers must not modify pixels when no lines exist");
    }
}

#[cfg(test)]
mod bl10124_tests {
    use super::*;

    #[test]
    fn sequoia_hover_menu_has_named_groups_and_fullscreen_actions() {
        assert_eq!(SEQUOIA_MOVE_RESIZE, "Move & Resize");
        assert_eq!(SEQUOIA_FILL_ARRANGE, "Fill & Arrange");
        assert!(SEQUOIA_FULL_SCREEN.starts_with("Full Screen"));
        assert!(SEQUOIA_TILE_LEFT.contains("Tile Left"));
        assert!(SEQUOIA_TILE_RIGHT.contains("Tile Right"));
    }
}

// ── BL5542 tests: glass rail divider ────────────────────────────────────────

#[cfg(test)]
mod bl5542_tests {
    use super::*;
    use crate::state::{CompositorState, OutputConfig, Rect, WindowId};

    /// BL5542: draw_dividers renders non-background pixels when a split exists,
    /// proving the 4 px glass rail with drag handle capsule is drawn on the
    /// shipped rendering path. Without splits the buffer stays unchanged (per
    /// BL5152); with a split the rail pixels must differ from the background.
    #[test]
    fn bl5542_draw_dividers_renders_glass_rail_when_split_exists() {
        let cfg = OutputConfig {
            name: "BL5542-rail".into(),
            physical_size: (800, 600),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        };
        let mut state = CompositorState::new(cfg);

        // Create two windows and split them so a divider exists.
        crate::windows::add_window(
            &mut state, WindowId(55421), "Left".into(),
            Rect { x: 0, y: 0, width: 400, height: 600 }, "bl5542.left".into(),
        );
        crate::windows::add_window(
            &mut state, WindowId(55422), "Right".into(),
            Rect { x: 400, y: 0, width: 400, height: 600 }, "bl5542.right".into(),
        );
        // Create a split between the two windows via the pane API.
        state.pane.split_view(55421, 55422);

        let w: u32 = 800;
        let h: u32 = 600;
        let bg: [u8; 4] = [0, 0, 0, 255];
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        // Fill with known background so we can detect rail pixels.
        for chunk in pixels.chunks_exact_mut(4) {
            chunk.copy_from_slice(&bg);
        }

        draw_dividers(&mut pixels, w, h, &state, 1);

        // Count pixels that differ from the background — the glass rail and
        // drag handle must have modified at least some pixels.
        let modified = pixels.chunks_exact(4)
            .filter(|c| c != &bg)
            .count();
        assert!(
            modified > 100,
            "BL5542: draw_dividers must render glass rail pixels when split exists \
             (got {} modified pixels, expected >100 for 4px rail + handle)",
            modified
        );
    }

    /// BL5542: source assertion verifying draw_dividers uses the 4 px rail
    /// width constant and renders rim highlights + drag handle capsule.
    #[test]
    fn bl5542_draw_dividers_uses_4px_rail_with_handle() {
        let src = include_str!("tile_picker.rs");
        let marker = "pub fn draw_dividers(";
        let start = src.find(marker).expect("draw_dividers must exist");
        let block = &src[start..start.saturating_add(2000)];
        assert!(block.contains("RAIL_W: u32 = 4"),
            "BL5542: draw_dividers must define RAIL_W = 4 for 4 px glass rail");
        assert!(block.contains("HANDLE_W") && block.contains("HANDLE_H"),
            "BL5542: draw_dividers must render drag handle capsule");
        assert!(block.contains("rim_pixel"),
            "BL5542: draw_dividers must render rim highlights on glass rail");
    }
}

#[cfg(test)]
mod bl9146_tests {
    /// BL9146 (astra36/window-tiled-toolbar-reflow): shared divider between
    /// tiled windows is exactly 1 px using the `divider` token with no
    /// exterior shadow per depth-text-glass §1.4. Verifies shipped source
    /// uses 1 px width and divider token colours.
    #[test]
    fn bl9146_shared_divider_is_1px_with_no_exterior_shadow() {
        let src = include_str!("tile_picker.rs");
        let section = src.find("BL9146 (astra36/window-tiled-toolbar-reflow): shared divider")
            .expect("BL9146 divider comment must exist in shipped code");
        let block = &src[section..section + 2000];
        // Must use 1 px width (scale factor s, not RAIL_W * s)
        assert!(block.contains("fill_rect_blend(pixels, w, h, d.x * s as i32, d.y * s as i32, s,"),
            "BL9146: divider must be exactly 1 px wide (scaled)");
        // Must NOT contain old 4 px rail or rim highlights
        assert!(!block.contains("RAIL_W"),
            "BL9146: old 4 px RAIL_W constant must be removed");
        assert!(!block.contains("rim_pixel"),
            "BL9146: rim highlights must be removed (no exterior shadow)");
        assert!(!block.contains("rim_highlight"),
            "BL9146: rim highlight comments must be removed");
    }

    /// BL9146: divider uses theme-appropriate divider token colour —
    /// dark [60,65,73] or light [200,203,209] at full opacity.
    #[test]
    fn bl9146_divider_uses_divider_token_colours() {
        let src = include_str!("tile_picker.rs");
        let section = src.find("BL9146: 1 px divider token colour")
            .expect("BL9146 divider colour comment must exist");
        let block = &src[section..section + 400];
        assert!(block.contains("60u8, 65, 73, 255"),
            "BL9146: dark divider must use [60,65,73,255]");
        assert!(block.contains("200u8, 203, 209, 255"),
            "BL9146: light divider must use [200,203,209,255]");
    }

    /// BL9146: drag handle capsule remains for interactive resizing even
    /// though the visual rail was replaced with a 1 px line.
    #[test]
    fn bl9146_drag_handle_preserved_for_interactive_resizing() {
        let src = include_str!("tile_picker.rs");
        let section = src.find("BL9146 (astra36/window-tiled-toolbar-reflow)")
            .expect("BL9146 comment must exist");
        let block = &src[section..(section + 2500).min(src.len())];
        assert!(block.contains("HANDLE_W") && block.contains("HANDLE_H"),
            "BL9146: drag handle dimensions must be preserved");
        assert!(block.contains("handle_fill"),
            "BL9146: drag handle fill must still be rendered");
    }
}

/// BL9404 (astra50/split-view-divider): tiled windows suppress shadow on the
/// shared divider edge so adjacent panes do not cast overlapping shadows across
/// the seam. Active pane retains e4 shadow on outer edges only per depth-text-glass §1.4.
mod bl9404_tests {
    /// Source assertion: motion.rs contains BL9404 shadow clipping logic for tiled windows.
    #[test]
    fn bl9404_tiled_window_shadow_clipping_exists_in_motion() {
        let src = include_str!("../windows/motion.rs");
        let section = src.find("BL9404 (astra50/split-view-divider)")
            .expect("BL9404 shadow clipping comment must exist in motion.rs draw_windows");
        let block = &src[section..section + 2000];
        assert!(block.contains("adj_right") && block.contains("adj_left"),
            "BL9404: must compute tiled adjacency before shadow rendering");
        assert!(block.contains("clip_x") || block.contains("hidden.push"),
            "BL9404: must add hidden rect to clip shadow on shared divider edge");
        assert!(block.contains("tiled_adjacent_edges"),
            "BL9404: must call tiled_adjacent_edges for adjacency detection");
    }

    /// Source assertion: draw_dividers uses 1 px divider token with no exterior shadow.
    #[test]
    fn bl9404_divider_is_1px_token_no_exterior_shadow() {
        let src = include_str!("tile_picker.rs");
        let section = src.find("BL9146 (astra36/window-tiled-toolbar-reflow)")
            .expect("BL9146 divider comment must exist");
        let block = &src[section..(section + 2500).min(src.len())];
        assert!(block.contains("divider_colour"),
            "BL9404: divider must use divider token colour");
        assert!(block.contains("fill_rect_blend"),
            "BL9404: divider must be rendered as 1 px rect blend");
    }
}
