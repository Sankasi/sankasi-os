use super::*;

/// BL1023, as reopened by BL2496. The original text was: "when reduce_motion is enabled, glass surfaces skip backdrop blur entirely and
/// use a solid tinted background instead. Asserts that the GPU compositor performs zero blur passes on a frame containing a frosted overlay
/// when reduce_motion is active." Reduce motion is not Reduce transparency: the blur is a still picture, and depth-text-glass-rev1.md 4.4
/// turns the glass opaque only for Reduce transparency. So now: with Reduce motion on, the GPU frame of a frosted popover over a detailed
/// backdrop is the same frame as with Reduce motion off (the blur is still there; the counter of blur passes was 0 in this scene either way,
/// so the frames are compared); with Reduce transparency on, the GPU performs no blur pass.
fn frame_of(dark: bool, scale: u32, reduce_motion: bool, reduce_transparency: bool) -> (Vec<u8>, u64) {
    let theme = if dark { sankasi_ui::theme::Theme::dark() } else { sankasi_ui::theme::Theme::light() };
    let (w, h) = (960 * scale, 540 * scale);
    let mut renderer = gpu(w, h).expect("BL1023 requires headless EGL for glass blur coverage");
    let mut state = CompositorState::new(OutputConfig { name: "BL1023-glass".into(), physical_size: (w, h), scale: scale as f64, ..Default::default() });
    state.shell_surfaces.clear();
    state.cursor_position = (10_000.0, 10_000.0);
    state.windows_dark = dark;
    state.display_modes.reduced_motion = reduce_motion;
    state.active_theme.motion.reduce_motion = reduce_motion;
    state.display_modes.reduced_transparency = reduce_transparency;
    state.active_theme.colours.surface = format!("#{:02x}{:02x}{:02x}", theme.panel[0], theme.panel[1], theme.panel[2]);
    // a backdrop with detail: 8 px stripes, so a blur changes the frame under the popover
    let backdrop: Vec<u8> = (0..w * h).flat_map(|i| { let v = if (i % w / (8 * scale)) % 2 == 0 { 220u8 } else { 30 }; [v, v, v, 255] }).collect();
    crate::layer_shell::register_layer_surface(&mut state, ShellSurfaceId(1), ShellKind::DesktopSurface, Rect { x: 0, y: 0, width: 960, height: 540 }, 1, 0, None, "sankasi-desktop".into());
    crate::layer_shell::set_layer_buffer(&mut state, ShellSurfaceId(1), ClientBufferPixels { width: w, height: h, scale, pixels: backdrop });
    // a frosted overlay (a bar popover) that triggers a backdrop blur
    crate::layer_shell::register_layer_surface(&mut state, ShellSurfaceId(2), ShellKind::Launcher, Rect { x: 100, y: 40, width: 300, height: 200 }, 2, 0, None, "sankasi-volume-menu".into());
    let tint = theme.token("overlay").unwrap_or(theme.panel);
    crate::layer_shell::set_layer_buffer(
        &mut state,
        ShellSurfaceId(2),
        ClientBufferPixels { width: 300 * scale, height: 200 * scale, scale, pixels: [tint[0], tint[1], tint[2], 200].repeat((300 * 200 * scale * scale) as usize) },
    );
    renderer.frame(&state, true, 0).unwrap();
    (renderer.read_offscreen().unwrap(), renderer.blurs)
}

#[test]
#[serial_test::serial(gpu)]
fn bl1023_reduce_motion_keeps_glass_backdrop_blur_and_reduce_transparency_skips_it() {
    for dark in [true, false] {
        for scale in [1u32, 2] {
            // Reduce motion alone: the same frame as without it (the blur is still there)
            let (still, blurs_off) = frame_of(dark, scale, false, false);
            let (reduced, blurs_on) = frame_of(dark, scale, true, false);
            assert!(still == reduced, "Reduce motion changed the GPU frame of a frosted popover (dark={dark}, scale={scale}): it must not (BL2496)");
            assert_eq!(blurs_off, blurs_on, "Reduce motion changed the number of blur passes (dark={dark}, scale={scale})");
            // a blurred backdrop is not the stripes: the popover's interior has less detail than the stripes had
            let w = 960 * scale as usize;
            let row = (140 * scale as usize) * w * 4;
            let steps: u32 = (120 * scale as usize..360 * scale as usize).map(|x| (still[row + x * 4] as i32 - still[row + (x + 1) * 4] as i32).unsigned_abs()).sum();
            let stripes_steps = (360 - 120) as u32 * scale / (8 * scale) * 190;
            assert!(steps < stripes_steps / 4, "the stripes behind the popover are blurred (dark={dark}, scale={scale}): summed step {steps} against {stripes_steps} unblurred");
            // Reduce transparency: no blur pass at all
            let (_, blurs) = frame_of(dark, scale, false, true);
            assert_eq!(blurs, 0, "Reduce transparency: the GPU performed {blurs} blur pass(es); expected 0 (the opaque material)");
        }
    }
}
