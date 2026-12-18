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
        // the window is settled on screen, not mid-map-animation: the frame is the one a capture reads
        let ws = s.windows.get_mut(&WindowId(53211)).unwrap();
        ws.map_anim_start = None;
        ws.focus_t = None;
        ws.focus_from = None;
        s.motion.active.clear();
        s.motion.ghosts.clear();
        s
    }

    fn px(frame: &[u8], x: u32, y: u32) -> [u8; 4] {
        let i = ((y * W + x) * 4) as usize;
        [frame[i], frame[i + 1], frame[i + 2], frame[i + 3]]
    }

    /// BL5321 loop #84 (review 2026-12-17-1558, 2/5: the accent destination was "visually dominant …
    /// prefer restrained neutral destination feedback"; the label "obscures table headings"): the composed
    /// frame a grim capture reads shows the destination as a NEUTRAL seat under a closed 4 px accent
    /// enclosure, with the label a compact pill in the zone's top band. The earlier version of this test
    /// demanded a solid accent wash over half the output, which is what the review scored down.
    #[test]
    fn bl5321_composed_frame_shows_unmistakable_snap_destination() {
        let s = drag_preview_state();
        let frame = crate::shell::capture_screenshot(&s).expect("composed frame");
        assert_eq!(frame.len(), (W * H * 4) as usize);
        let look = crate::shell::snap_zone_look_of(&s);
        let over = |bg: [u8; 3], fg: [u8; 3], a: u8| -> [u8; 3] {
            std::array::from_fn(|k| ((fg[k] as f32 * a as f32 + bg[k] as f32 * (255 - a) as f32) / 255.0).round() as u8)
        };
        // the seat: the theme's neutral over the wallpaper, well away from the dragged window (0,200,400,300)
        let wall = [WP[0], WP[1], WP[2]];
        let want_seat = over(wall, look.body, look.body_alpha);
        let seat = px(&frame, 700, 300);
        assert!(
            (0..3).all(|k| (seat[k] as i32 - want_seat[k] as i32).unsigned_abs() <= 2),
            "the composed frame carries the destination's neutral seat: got {seat:?}, the seat {} over {wall:?} gives {want_seat:?} (the review's restrained neutral, not an accent wash)",
            look.body_alpha
        );
        // the enclosure: the preview rect is the zone inset by 8 px, so its 4 px band is y = 8..12 and the
        // 2 px brighter line just inside it at y = 12..14 — the accent, on the zone's top edge
        let want_rim = over(over(wall, look.body, look.body_alpha), look.rim, look.rim_alpha);
        for d in 0..4 {
            let got = px(&frame, 600, 8 + d);
            assert!(
                (0..3).all(|k| (got[k] as i32 - want_rim[k] as i32).unsigned_abs() <= 2),
                "the enclosure's band, {d} px inside the zone's top edge, is the accent at {}α: got {got:?}, wanted {want_rim:?} from rim {:?} over the seat",
                look.rim_alpha, look.rim
            );
        }
        let inner = px(&frame, 600, 13);
        assert!(
            (0..3).all(|k| (inner[k] as i32 - look.highlight[k] as i32).unsigned_abs() <= 2),
            "the rim's 2 px inner line is the brighter accent: got {inner:?}, wanted {:?}",
            look.highlight
        );
        assert!(look.highlight != look.rim, "the inner line is brighter than the band, so the frame has depth");
        // the badge: a compact pill in the zone's top band, an opaque seat with contrast-checked text
        let badge = crate::shell::snap_zone_badge_at(W, H, 1, SnapPreview::Left);
        assert!(badge.height <= H / 3, "the pill is {} px of a {} px output", badge.height, H);
        let on_pill = px(&frame, (badge.x + badge.width as i32 / 2) as u32, (badge.y + 2) as u32);
        assert!(
            (0..3).all(|k| (on_pill[k] as i32 - look.badge[k] as i32).unsigned_abs() <= 2),
            "the pill is drawn in the zone's top band: got {on_pill:?}, its fill is {:?}",
            look.badge
        );
        // and nothing is painted across the zone's middle: the label no longer sits over the content
        let middle = px(&frame, (badge.x + badge.width as i32 / 2) as u32, 540);
        let want_middle = over(wall, look.body, look.body_alpha);
        assert!(
            (0..3).all(|k| (middle[k] as i32 - want_middle[k] as i32).unsigned_abs() <= 2),
            "the zone's middle carries the seat alone (the dragged window aside): got {middle:?}, wanted {want_middle:?}"
        );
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
        assert_eq!(px(&frame, 700, 300), WP, "no preview means no destination body");
        assert_eq!(px(&frame, 600, 10), WP, "no preview means no rim");
    }
}
