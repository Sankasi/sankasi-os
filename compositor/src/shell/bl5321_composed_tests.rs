//! BL5321 (defect/44-snap-preview, P0): the unmistakable snap destination must appear in the
//! COMPOSED frame a capture reads, not merely in the stroke/fill primitives. These tests drive the
//! shipped compose path (capture_screenshot -> compose_physical_with's live snap-preview block)
//! with an active drag preview and assert the accent-tinted zone fill, the 4 px luminous accent rim
//! and the accent-filled badge are actually present in the returned pixels. The earlier bl5433
//! tests call switcher::fill_rr/stroke_rr with hardcoded alphas, so they pass even if the shipped
//! preview block regresses; this wires the assertion to the shipped path.

#[cfg(test)]
mod tests {
    use crate::state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, ShellKind, ShellSurfaceId, SnapPreview, WindowId};

    const W: u32 = 1920;
    const H: u32 = 1080;
    const WP: [u8; 4] = [40, 44, 50, 255];

    fn wallpaper() -> Vec<u8> {
        WP.repeat((W * H) as usize)
    }

    /// A session with a wallpaper, one dragged window held in the left snap zone, and a settled
    /// (progress = 1) left-half preview — exactly the state the tour's mid-drag grab captures.
    fn drag_preview_state() -> CompositorState {
        let mut s = CompositorState::new(OutputConfig {
            name: "BL5321".into(),
            physical_size: (W, H),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
        });
        s.windows_dark = true;
        s.active_theme = crate::theme::Theme::default();
        // reduced motion settles the grow-in at once so the grab sees the full-strength preview
        s.display_modes.reduced_motion = true;
        s.cursor_position = (16.0, 540.0);
        crate::layer_shell::register_layer_surface(
            &mut s, ShellSurfaceId(53210), ShellKind::DesktopSurface,
            Rect { x: 0, y: 0, width: W, height: H }, 1, 0, None, "bl5321-wp".into(),
        );
        let ss = s.shell_surfaces.get_mut(&ShellSurfaceId(53210)).unwrap();
        ss.client_drawn = true;
        ss.client_pixels = Some(ClientBufferPixels { width: W, height: H, scale: 1, pixels: wallpaper() });
        // the dragged window follows the pointer into the left zone (it must not hide the badge)
        crate::windows::add_window(
            &mut s, WindowId(53211), "Files".into(),
            Rect { x: 0, y: 200, width: 400, height: 300 }, "sankasi-files".into(),
        );
        let ws = s.windows.get_mut(&WindowId(53211)).unwrap();
        ws.chrome = true;
        ws.client_pixels = Some(ClientBufferPixels {
            width: 400, height: 300, scale: 1, pixels: vec![200u8, 200, 205, 255].repeat(400 * 300),
        });
        ws.snap_preview = Some(SnapPreview::Left);
        ws.drag_pointer_origin = Some((16, 540));
        s.motion.snap_preview_at.insert(WindowId(53211), (SnapPreview::Left, std::time::Instant::now() - std::time::Duration::from_secs(1)));
        s
    }

    fn px(frame: &[u8], x: u32, y: u32) -> [u8; 4] {
        let i = ((y * W + x) * 4) as usize;
        [frame[i], frame[i + 1], frame[i + 2], frame[i + 3]]
    }

    /// The composed frame a grim capture reads shows the left-half destination as a coloured
    /// region: accent fill inside, a strong 4 px accent rim at the zone edge, accent badge centre.
    #[test]
    fn bl5321_composed_frame_shows_unmistakable_snap_destination() {
        let s = drag_preview_state();
        let frame = crate::shell::capture_screenshot(&s).expect("composed frame");
        assert_eq!(frame.len(), (W * H * 4) as usize);
        // zone fill: interior point away from the dragged window, tinted toward the accent blue
        let fill = px(&frame, 600, 300);
        assert!(fill[2] >= WP[2] + 15, "accent-tinted zone fill must be visible in the composed frame, got {fill:?}");
        // 4 px luminous rim: the preview rect is the zone inset by 8 px; sample its top edge band
        let rim = px(&frame, 600, 8 + 2);
        assert!(rim[2] >= WP[2] + 60, "4 px luminous accent rim must be visible at the zone edge, got {rim:?}");
        // the rim is thick: 4 px in from the edge still rim, 6 px in is fill (rim vs fill separable)
        let rim_inner = px(&frame, 600, 8 + 3);
        assert!(rim_inner[2] >= WP[2] + 60, "rim must be ~4 px thick, got {rim_inner:?} at 3 px in");
        let past_rim = px(&frame, 600, 8 + 6);
        assert!(past_rim[2] < rim[2], "beyond the rim the fill is weaker than the rim (fill {past_rim:?} vs rim {rim:?})");
        // accent-filled badge at the zone centre, strong accent (not a faint glass pill)
        let badge = px(&frame, 480, 540);
        assert!(badge[2] >= WP[2] + 90, "badge must use a strong accent fill, got {badge:?}");
        // the right half (no destination) stays the plain wallpaper: the zone is a distinct region
        let right = px(&frame, 1400, 300);
        assert_eq!(right, WP, "outside the snap zone the frame is unchanged wallpaper");
    }

    /// With no drag preview the composed frame carries no zone tint: the indicator is tied to the
    /// live preview, not painted unconditionally.
    #[test]
    fn bl5321_no_preview_no_zone_tint() {
        let mut s = drag_preview_state();
        let ws = s.windows.get_mut(&WindowId(53211)).unwrap();
        ws.snap_preview = None;
        ws.drag_pointer_origin = None;
        s.motion.snap_preview_at.clear();
        let frame = crate::shell::capture_screenshot(&s).expect("composed frame");
        assert_eq!(px(&frame, 600, 300), WP, "no preview means no zone fill");
        assert_eq!(px(&frame, 600, 10), WP, "no preview means no rim");
    }
}
