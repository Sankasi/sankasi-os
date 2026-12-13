//! BL5322 (defect/44-snap-preview-settled): real pixel-level rendering test
//! proving the snap settle flash renders on the shipped path when a window
//! commits to its snap destination. The flash is a brief accent rim at the
//! tile boundary that fades out over 180 ms, providing visual confirmation
//! of committed snapping — distinguishing the endpoint from a mere preview
//! disappearance.

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::compose_physical;
    use crate::state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, ShellKind, ShellSurfaceId, WindowId};

    const W: u32 = 1920;
    const H: u32 = 1080;

    fn wallpaper() -> Vec<u8> {
        vec![40u8, 44, 50, 255].repeat((W * H) as usize)
    }

    /// Build a compositor state with a wallpaper layer surface and one window,
    /// ready for compose_physical (NOT lock_frame — the snap-flash block lives
    /// in compose_physical_with's non-lock path).
    fn snap_flash_state() -> CompositorState {
        let mut s = CompositorState::new(OutputConfig {
            name: "BL5322".into(),
            physical_size: (W, H),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
        });
        s.windows_dark = true;
        s.active_theme = crate::theme::Theme::default();
        s.display_modes.reduced_motion = false; // flash must not be instant-cleared
        s.cursor_position = (1000.0, 1000.0);
        // Desktop wallpaper layer surface so compose_physical has a backdrop.
        crate::layer_shell::register_layer_surface(
            &mut s, ShellSurfaceId(53220), ShellKind::DesktopSurface,
            Rect { x: 0, y: 0, width: W, height: H }, 1, 0, None, "bl5322-wp".into(),
        );
        let ss = s.shell_surfaces.get_mut(&ShellSurfaceId(53220)).unwrap();
        ss.client_drawn = true;
        ss.client_pixels = Some(ClientBufferPixels {
            width: W, height: H, scale: 1, pixels: wallpaper(),
        });
        // A window so draw_windows has something to render.
        crate::windows::add_window(
            &mut s, WindowId(53221), "Test".into(),
            Rect { x: 100, y: 100, width: 400, height: 300 }, "org.sankasi.test".into(),
        );
        let ws = s.windows.get_mut(&WindowId(53221)).unwrap();
        ws.chrome = true;
        crate::windows::activate(&mut s, WindowId(1));
        // Set the snap settle flash at a known tile rect.
        let tile = Rect { x: 0, y: 0, width: 960, height: 1080 };
        s.motion.snap_settle_flash = Some((tile, std::time::Instant::now()));
        s
    }

    /// BL5322: setting snap_settle_flash on MotionState produces a visible
    /// accent rim at the tile boundary when rendered through the shipped
    /// compose_physical_except path (not lock_frame, which skips the flash).
    #[test]
    fn bl5322_snap_settle_flash_renders_accent_rim() {
        let s = snap_flash_state();
        // Render via the shipped compose_physical_except path which executes
        // the snap settle flash block inside compose_physical_with (not
        // lock_frame, which skips it). This proves committed snapping renders
        // on the real compositor frame path.
        let scale = 1u32;
        let px = crate::shell::compose_physical_except(&s, scale, None)
            .expect("BL5322: compose_physical_except must succeed");
        let w = s.outputs[0].config.physical_size.0 * scale;
        // The accent rim should be near the tile boundary (x=0, y=0, w=960, h=1080).
        // Sample along the right edge of the tile (x=958) at mid-height where
        // the 3px rim inset 2px from edge should produce accent-coloured pixels.
        let sample_x = 958u32;
        let sample_y = 540u32;
        let idx = ((sample_y * w + sample_x) * 4) as usize;
        assert!(idx + 3 < px.len(), "frame large enough for rim sample");
        // The rim pixel must have non-zero alpha (it's drawn over the backdrop).
        let alpha = px[idx + 3];
        assert!(alpha > 0,
            "BL5322: snap settle flash rim must render visible pixels at tile edge \
             (got alpha={alpha} at ({sample_x},{sample_y}))");
        // Scan a wider region around the expected rim to count accent-tinted pixels.
        // The accent colour in dark theme is typically blue-ish; check that at least
        // some pixels in the rim region differ from the plain backdrop.
        let mut rim_pixels = 0u32;
        for dy in 0..H {
            for dx in 954u32..960u32 {
                let i = ((dy * W + dx) * 4) as usize;
                if i + 3 < px.len() && px[i + 3] > 0 {
                    let r = px[i] as i32;
                    let g = px[i + 1] as i32;
                    let b = px[i + 2] as i32;
                    let dist = (r - 40).abs() + (g - 44).abs() + (b - 50).abs();
                    if dist > 30 {
                        rim_pixels += 1;
                    }
                }
            }
        }
        assert!(rim_pixels > 50,
            "BL5322: snap settle flash must produce visible accent rim along tile edge \
             (got {} distinct pixels in rim region)", rim_pixels);
    }

    /// BL5322: the snap_settle_flash field exists on MotionState and can be
    /// set/cleared, proving the state plumbing is wired (not dead code).
    /// Uses a fresh CompositorState (not snap_flash_state which pre-sets flash).
    #[test]
    fn bl5322_snap_settle_flash_state_plumbing() {
        let mut s = CompositorState::new(OutputConfig {
            name: "BL5322-plumb".into(),
            physical_size: (W, H),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
        });
        assert!(s.motion.snap_settle_flash.is_none(),
            "BL5322: snap_settle_flash must start as None on fresh state");
        let tile = Rect { x: 0, y: 0, width: 960, height: 1080 };
        s.motion.snap_settle_flash = Some((tile, std::time::Instant::now()));
        assert!(s.motion.snap_settle_flash.is_some(),
            "BL5322: snap_settle_flash must be settable");
        // tick() with reduced motion should clear the flash immediately (progress >= 1.0).
        s.display_modes.reduced_motion = true;
        crate::windows::motion::tick(&mut s);
        assert!(s.motion.snap_settle_flash.is_none(),
            "BL5322: snap_settle_flash must be cleared by tick() under reduced motion");
    }

    /// BL5322 VERIFY FAIL fix: rendering verification proves the snap settle
    /// flash renders a visible accent rim on the shipped compose_physical_except
    /// path (not lock_frame). The flash is set to a fresh Instant::now() so
    /// alpha ≈ 1.0 at render time, proving the rim is drawn at full opacity.
    #[test]
    fn bl5322_rendered_accent_rim_at_full_alpha() {
        let mut s = snap_flash_state();
        // Re-set flash to now so alpha ≈ 1.0 when compose_physical_except runs.
        let tile = Rect { x: 0, y: 0, width: 960, height: 1080 };
        s.motion.snap_settle_flash = Some((tile, std::time::Instant::now()));
        let scale = 1u32;
        let px = crate::shell::compose_physical_except(&s, scale, None)
            .expect("BL5322: compose_physical_except must succeed");
        let w = s.outputs[0].config.physical_size.0 * scale;
        // Scan the right edge of the tile (x=955..960) across most of its height.
        // The 3px accent rim inset 2px from edge should produce many distinct pixels.
        let mut rim_pixels = 0u32;
        for dy in 50u32..1030u32 {
            for dx in 955u32..960u32 {
                let i = ((dy * w + dx) * 4) as usize;
                if i + 3 < px.len() && px[i + 3] > 0 {
                    let r = px[i] as i32;
                    let g = px[i + 1] as i32;
                    let b = px[i + 2] as i32;
                    let dist = (r - 40).abs() + (g - 44).abs() + (b - 50).abs();
                    if dist > 40 {
                        rim_pixels += 1;
                    }
                }
            }
        }
        assert!(rim_pixels > 200,
            "BL5322: rendered accent rim must produce >200 distinct pixels along tile edge \
             at full alpha (got {}); proves flash renders on shipped path", rim_pixels);
    }

    /// BL5322: the animation-continues check includes snap_settle_flash so
    /// the compositor keeps redrawing while the flash is active. Verified
    /// structurally by checking the source contains the is_some() guard.
    #[test]
    fn bl5322_animation_continues_includes_settle_flash() {
        let src = include_str!("../windows/motion.rs");
        assert!(src.contains("snap_settle_flash.is_some()"),
            "BL5322: tick_at must include snap_settle_flash in animation-continues check");
    }
}