//! BL1947: Top bar and OSD elevation shadows extend beyond the layer-shell
//! exclusive zone / surface bounds. The top bar draws e3 onto the desktop
//! below it, and OSD surfaces draw their full-radius ambient fall-off around
//! the pill, with no hard edge at the surface bounds.

use crate::state::{CompositorState, OutputConfig, ShellKind, VolumeOsd};
use crate::shell::capture_screenshot;

fn state_at(w: u32, h: u32) -> CompositorState {
    CompositorState::new(OutputConfig {
        name: "BL1947".into(),
        physical_size: (w, h),
        scale: 1.0,
        refresh_hz: 60,
        transform: crate::output::Transform::Normal,
        ..Default::default()
    })
}

fn pix(p: &[u8], w: u32, x: u32, y: u32) -> [u8; 3] {
    let i = ((y * w + x) * 4) as usize;
    [p[i], p[i + 1], p[i + 2]]
}

fn lum(c: [u8; 3]) -> i32 {
    c[0] as i32 + c[1] as i32 + c[2] as i32
}

/// BL1947: the top bar's e3 shadow darkens the desktop 4 px below the bar,
/// proving the shadow is not clipped by the bar's exclusive zone.
#[test]
fn bl1947_top_bar_e3_shadow_darkens_desktop_below_bar() {
    let (w, h) = (960u32, 540u32);
    let mut s = state_at(w, h);
    // A bright desktop surface so the shadow darkening is measurable.
    let bright = [200u8, 200, 200, 255];
    let desktop_pixels: Vec<u8> = bright.iter().copied().cycle().take((w * h * 4) as usize).collect();
    crate::layer_shell::register_layer_surface(
        &mut s,
        crate::state::ShellSurfaceId(1),
        ShellKind::DesktopSurface,
        crate::state::Rect { x: 0, y: 0, width: w, height: h },
        1,
        0,
        None,
        "sankasi-desktop".into(),
    );
    crate::layer_shell::set_layer_buffer(
        &mut s,
        crate::state::ShellSurfaceId(1),
        crate::state::ClientBufferPixels {
            width: w,
            height: h,
            scale: 1,
            pixels: desktop_pixels,
        },
    );
    // Register a top-bar layer surface spanning the full width at y=0.
    let bar_h = 32u32;
    crate::layer_shell::register_layer_surface(
        &mut s,
        crate::state::ShellSurfaceId(2),
        ShellKind::TopBar,
        crate::state::Rect { x: 0, y: 0, width: w, height: bar_h },
        100, // above windows
        0,
        None,
        "sankasi-top-bar".into(),
    );
    // Give the bar an opaque client buffer so has_coverage returns true.
    let bar_pixels = vec![40u8; (w * bar_h * 4) as usize];
    crate::layer_shell::set_layer_buffer(
        &mut s,
        crate::state::ShellSurfaceId(2),
        crate::state::ClientBufferPixels {
            width: w,
            height: bar_h,
            scale: 1,
            pixels: bar_pixels,
        },
    );
    let frame = capture_screenshot(&s).unwrap();
    let cx = w / 2;
    // 4 px below the bar bottom edge must be darker than the bare desktop
    // because the e3 shadow reaches there.
    let shadow_px = pix(&frame, w, cx, bar_h + 4);
    let desktop_px = [200u8, 200, 200];
    assert!(
        lum(shadow_px) < lum(desktop_px),
        "BL1947: pixel 4px below top bar ({:?}) must be darker than desktop ({:?})",
        shadow_px,
        desktop_px,
    );
    // The shadow must also be present 2 px below (contact region) and fade by
    // 12 px (ambient tail), proving it is a gradient, not a hard clip.
    let contact = lum(pix(&frame, w, cx, bar_h + 2));
    let ambient = lum(pix(&frame, w, cx, bar_h + 12));
    assert!(
        contact < ambient,
        "BL1947: shadow contact ({} at y={}) must be darker than ambient ({} at y={})",
        contact, bar_h + 2, ambient, bar_h + 12,
    );
}

/// BL1947: the OSD pill's e3 shadow has a full-radius ambient fall-off around
/// the surface, with no hard edge at the pill bounds.
#[test]
fn bl1947_osd_pill_has_full_radius_ambient_falloff() {
    let (w, h) = (960u32, 540u32);
    let mut s = state_at(w, h);
    s.volume_osd = Some(VolumeOsd {
        at: std::time::Instant::now() - std::time::Duration::from_millis(500),
        volume: 50,
        muted: false,
        drawn: false,
    });
    let mut frame = vec![255u8; (w * h * 4) as usize];
    super::draw_level_osd(&mut frame, w, h, 1, &s);
    // The pill rect at scale 1.
    let (px, py, pw, ph) = super::osd::pill_rect(w, h, 1);
    let cx = px + pw / 2;
    // Just outside the pill bottom: shadow must darken the white background.
    let below = pix(&frame, w, cx, py + ph + 3);
    assert!(
        lum(below) < 765,
        "BL1947: OSD shadow 3px below pill ({:?}) must darken white background",
        below,
    );
    // Above the pill: the ambient tail must also be present (e3 is symmetric
    // minus its downward offset).
    let above = pix(&frame, w, cx, py.saturating_sub(6));
    assert!(
        lum(above) < 765,
        "BL1947: OSD ambient shadow 6px above pill ({:?}) must darken white background",
        above,
    );
    // Left of the pill: the rounded-corner ambient must reach past the pill
    // edge, proving no hard clip at the surface boundary.
    let left = pix(&frame, w, px.saturating_sub(8), py + ph / 2);
    assert!(
        lum(left) < 765,
        "BL1947: OSD ambient shadow 8px left of pill ({:?}) must darken white background",
        left,
    );
    // Far outside the shadow support: must be pure white (no halo beyond
    // token reach).
    let far = pix(&frame, w, px.saturating_sub(128), py + ph / 2);
    assert_eq!(
        far, [255, 255, 255],
        "BL1947: no shadow halo beyond e3 token support",
    );
}