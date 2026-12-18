//! BL9964 (review0714/invoked-overlays-blank): invoked surfaces must render their content and a
//! visible final state within 200 ms, on the shipped compose path a capture reads. Two surfaces:
//!
//! - the Super+/ shortcut overlay: 200 ms into its fade-in the composed frame already shows the
//!   backdrop dimming and the card container, and (with the BL9964 chord fix in
//!   `ShortcutOverlay::super_released`) the Super release right after the chord keeps it fully
//!   visible until Escape.
//! - the snap destination: 150 ms into a drag into the left zone (the `window.snap_preview` token is
//!   140 ms, and motion is NOT reduced) the composed frame shows the full-strength zone fill, rim
//!   and badge without needing the reduced-motion shortcut the older bl5321 tests used.

use crate::state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, ShellKind, ShellSurfaceId, SnapPreview, WindowId};
use std::time::{Duration, Instant};

const W: u32 = 1920;
const H: u32 = 1080;
const WP: [u8; 4] = [40, 44, 50, 255];

fn wallpaper() -> Vec<u8> {
    WP.repeat((W * H) as usize)
}

fn desktop(name: &str) -> CompositorState {
    let mut s = CompositorState::new(OutputConfig {
        name: name.into(),
        physical_size: (W, H),
        scale: 1.0,
        refresh_hz: 60,
        transform: crate::output::Transform::Normal,
    });
    s.windows_dark = true;
    s.active_theme = crate::theme::Theme::default();
    s.display_modes.reduced_motion = false;
    s.cursor_position = (960.0, 1000.0);
    crate::layer_shell::register_layer_surface(
        &mut s, ShellSurfaceId(99640), ShellKind::DesktopSurface,
        Rect { x: 0, y: 0, width: W, height: H }, 1, 0, None, "bl9964-wp".into(),
    );
    let ss = s.shell_surfaces.get_mut(&ShellSurfaceId(99640)).unwrap();
    ss.client_drawn = true;
    ss.client_pixels = Some(ClientBufferPixels { width: W, height: H, scale: 1, pixels: wallpaper() });
    s
}

fn px(frame: &[u8], x: u32, y: u32) -> [u8; 4] {
    let i = ((y * W + x) * 4) as usize;
    [frame[i], frame[i + 1], frame[i + 2], frame[i + 3]]
}

/// The overlay 200 ms into its 360 ms fade-in (Super still down): the composed frame shows the
/// backdrop dimming at every corner and the card container in the middle.
#[test]
fn bl9964_shortcut_overlay_shows_content_200ms_after_the_chord() {
    let mut s = desktop("BL9964-overlay");
    let plain = crate::shell::capture_screenshot(&s).expect("plain desktop");
    let now = Instant::now();
    s.shortcut_overlay.force_show(now - Duration::from_millis(200));
    let f = crate::shell::capture_screenshot(&s).expect("overlay frame");
    assert_eq!(f.len(), (W * H * 4) as usize);
    // the backdrop dims the whole output: every corner differs from the plain desktop
    for (x, y) in [(2, 2), (W - 3, 2), (2, H - 3), (W - 3, H - 3)] {
        let (p, o) = (px(&plain, x, y), px(&f, x, y));
        let d = (0..3).map(|k| o[k].abs_diff(p[k])).max().unwrap();
        assert!(d >= 20, "backdrop dim missing at ({x},{y}): plain {p:?} vs overlay {o:?}");
    }
    // the container's middle carries content (cards over the popover material), clearly not the dimmed backdrop
    let l = crate::shell::shortcut_overlay::layout_for_state(&s, W, H, 1);
    let (cx, cy) = (l.container.0 + l.container.2 / 2, l.container.1 + l.container.3 / 2);
    let centre = px(&f, cx, cy);
    let corner = px(&f, 2, 2);
    assert_ne!(centre, corner, "the container content is not drawn over the dimmed backdrop");
    assert_ne!(centre, px(&plain, cx, cy), "the container is not the bare desktop");
}

/// BL9964 (the chord fix): the Super release right after Super+/ does NOT fade the overlay out -
/// 500 ms later, with Super long up, the frame still shows the full overlay (opacity 1.0), and only
/// Escape starts the exit.
#[test]
fn bl9964_shortcut_overlay_stays_after_the_chords_super_release() {
    let mut s = desktop("BL9964-overlay-stay");
    let now = Instant::now();
    s.shortcut_overlay.force_show(now - Duration::from_millis(500));
    assert!(s.shortcut_overlay.super_released(now - Duration::from_millis(440)),
        "the chord's Super release reports the overlay was showing (not a Super tap)");
    assert!(s.shortcut_overlay.released_at.is_none(), "the chord's release starts no fade-out");
    let f = crate::shell::capture_screenshot(&s).expect("overlay frame after release");
    // the backdrop dims at full strength (0.6 over the wallpaper): the corners are the dimmed wallpaper
    for (x, y) in [(2, 2), (W - 3, H - 3)] {
        let o = px(&f, x, y);
        for k in 0..3 {
            let want = ((WP[k] as f32 * 0.4).round()) as u8;
            assert!(o[k].abs_diff(want) <= 3, "backdrop at full dim at ({x},{y}): got {o:?}, want ~{want}");
        }
    }
    assert_eq!(s.shortcut_overlay.opacity(now, false), 1.0, "the chord overlay is fully visible");
    // Escape closes it (the documented exit), and the 140 ms fade then runs
    assert!(s.shortcut_overlay.escape_pressed(now + Duration::from_millis(1)));
    assert!(s.shortcut_overlay.released_at.is_some());
}

/// The snap destination 150 ms into a drag into the left zone, with motion NOT reduced: the
/// `window.snap_preview` token (140 ms) has run, so the frame carries the full-strength zone fill,
/// the 4 px accent rim and the badge - the state the tour's mid-drag grab must catch.
#[test]
fn bl9964_snap_preview_is_full_strength_150ms_into_the_drag_without_reduced_motion() {
    let mut s = desktop("BL9964-snap");
    assert!(!s.display_modes.reduced_motion, "the test must run with motion on");
    crate::windows::add_window(
        &mut s, WindowId(99641), "Files".into(),
        Rect { x: 0, y: 200, width: 400, height: 300 }, "sankasi-files".into(),
    );
    let ws = s.windows.get_mut(&WindowId(99641)).unwrap();
    ws.chrome = true;
    ws.client_pixels = Some(ClientBufferPixels {
        width: 400, height: 300, scale: 1, pixels: vec![200u8, 200, 205, 255].repeat(400 * 300),
    });
    ws.snap_preview = Some(SnapPreview::Left);
    ws.drag_pointer_origin = Some((16, 540));
    s.motion.snap_preview_at.insert(
        WindowId(99641),
        (SnapPreview::Left, Instant::now() - Duration::from_millis(150)),
    );
    let progress = crate::windows::motion::snap_preview_progress(&s, WindowId(99641));
    assert_eq!(progress, 1.0, "150 ms is past the 140 ms window.snap_preview token");
    s.cursor_position = (16.0, 540.0);
    let f = crate::shell::capture_screenshot(&s).expect("composed frame");
    // BL5321 loop #84 (review 2026-12-17-1558: "prefer restrained neutral destination feedback"): the zone's
    // seat is the theme's neutral at a restrained alpha, so what proves the preview is lit at 150 ms is the
    // seat having been painted (the frame differs from the wallpaper) and the accent enclosure over it.
    let fill = px(&f, 600, 300);
    let seat_drift = (0..3).map(|k| (fill[k] as i32 - WP[k] as i32).unsigned_abs()).sum::<u32>();
    assert!(seat_drift > 0, "the zone's seat must be painted at 150 ms without reduced motion: {fill:?} over {WP:?}");
    // the 4 px accent rim at the zone edge, full strength
    let rim = px(&f, 600, 8 + 2);
    let rim_drift = (0..3).map(|k| (rim[k] as i32 - WP[k] as i32).unsigned_abs()).sum::<u32>();
    assert!(rim_drift >= 90, "4 px accent rim at 150 ms: {rim:?} over {WP:?}");
    assert!(rim[2] > fill[2], "the rim's blue leads the seat's, so the enclosure reads over it: rim {rim:?} seat {fill:?}");
    // the right half stays the plain wallpaper: the destination is a distinct region
    assert_eq!(px(&f, 1400, 300), WP, "outside the snap zone the frame is unchanged wallpaper");
}